use std::{
    collections::HashSet,
    sync::{Arc, LazyLock, OnceLock, RwLock, Weak},
};

use aether_data_contracts::repository::usage::{
    UsageStorageBackfillBatchResult, UsageStorageMigrationState,
};
use chrono::{DateTime, Datelike, Days, Utc};
use sqlx::{postgres::PgConnectOptions, PgConnection, PgPool};

use crate::{error::SqlxResultExt, DataLayerError};

#[derive(Default)]
struct ConfirmedUsageWeeks {
    pool_options: Weak<PgConnectOptions>,
    weeks: HashSet<i64>,
}

// Keep weeks for one pool at a time so isolated databases cannot share confirmations.
static CONFIRMED_USAGE_WEEKS: LazyLock<RwLock<ConfirmedUsageWeeks>> =
    LazyLock::new(RwLock::default);

const SECONDS_PER_WEEK: i64 = 7 * 24 * 60 * 60;
pub const USAGE_STORAGE_MIGRATION_KEY: &str = "usage_facts_v1";
pub(super) const BACKFILL_FIRST_PAGE_SQL: &str = include_str!("queries/backfill_first_page.sql");
pub(super) const BACKFILL_NEXT_PAGE_SQL: &str = include_str!("queries/backfill_next_page.sql");
const UPDATE_BACKFILL_STATE_SQL: &str = include_str!("queries/update_backfill_state.sql");
const SYNC_USAGE_STORAGE_SQL: &str = include_str!("queries/sync_usage_storage.sql");
static SYNC_USAGE_FACTS_SQL: LazyLock<String> = LazyLock::new(|| {
    let (facts, _) = SYNC_USAGE_STORAGE_SQL
        .split_once("\n-- Full sync only.\n")
        .expect("usage projection SQL must mark the audit insert");
    // Omit the audit target entirely so intermediate writes take no lock on it.
    format!("{facts}\nSELECT 1 WHERE FALSE")
});

#[derive(Clone, Copy)]
pub(crate) enum SyncUsageStorageScope {
    FactsOnly,
    Full,
}

fn utc_week_start(timestamp: DateTime<Utc>) -> i64 {
    (timestamp.date_naive() - Days::new(timestamp.weekday().num_days_from_monday().into()))
        .and_hms_opt(0, 0, 0)
        .expect("midnight is a valid time")
        .and_utc()
        .timestamp()
}

fn remember_confirmed_weeks(pool: &PgPool, weeks: impl IntoIterator<Item = i64>) {
    let pool_options = Arc::downgrade(&pool.connect_options());
    let mut cache = CONFIRMED_USAGE_WEEKS
        .write()
        .unwrap_or_else(|error| error.into_inner());
    if !cache.pool_options.ptr_eq(&pool_options) {
        cache.pool_options = pool_options;
        cache.weeks.clear();
    }
    cache.weeks.extend(weeks);
}

fn env_enabled(name: &str) -> bool {
    !std::env::var(name).is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        )
    })
}

fn dual_write_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_enabled("AETHER_USAGE_STORAGE_DUAL_WRITE"))
}

pub fn usage_storage_backfill_enabled() -> bool {
    dual_write_enabled() && env_enabled("AETHER_USAGE_STORAGE_BACKFILL_ENABLED")
}

fn missing_usage_weeks(
    pool: &PgPool,
    timestamps: impl IntoIterator<Item = DateTime<Utc>>,
) -> Vec<i64> {
    let pool_options = Arc::downgrade(&pool.connect_options());
    let cache = CONFIRMED_USAGE_WEEKS
        .read()
        .unwrap_or_else(|error| error.into_inner());
    let same_pool = cache.pool_options.ptr_eq(&pool_options);
    let mut weeks = timestamps
        .into_iter()
        .map(utc_week_start)
        .filter(|week| !same_pool || !cache.weeks.contains(week))
        .collect::<Vec<_>>();
    weeks.sort_unstable();
    weeks.dedup();
    weeks
}

const ENSURE_WEEKS_SQL: &str =
    "SELECT public.ensure_usage_partition_for_timestamp(to_timestamp(week_start))
     FROM unnest($1::bigint[]) AS weeks(week_start)";

pub(crate) async fn sync_usage_storage(
    connection: &mut PgConnection,
    pool: &PgPool,
    rows: &[(&str, DateTime<Utc>)],
    scope: SyncUsageStorageScope,
) -> Result<(), DataLayerError> {
    if rows.is_empty() || !dual_write_enabled() {
        return Ok(());
    }

    let missing_weeks = missing_usage_weeks(pool, rows.iter().map(|&(_, created_at)| created_at));
    if !missing_weeks.is_empty() {
        // These partitions can roll back with the business transaction.
        sqlx::query(ENSURE_WEEKS_SQL)
            .bind(&missing_weeks)
            .execute(&mut *connection)
            .await
            .map_postgres_err()?;
    }

    let request_ids = rows.iter().map(|&(id, _)| id).collect::<Vec<_>>();
    write_usage_storage_projection(connection, &request_ids, scope).await
}

async fn write_usage_storage_projection(
    connection: &mut PgConnection,
    request_ids: &[&str],
    scope: SyncUsageStorageScope,
) -> Result<(), DataLayerError> {
    let sql = match scope {
        SyncUsageStorageScope::FactsOnly => SYNC_USAGE_FACTS_SQL.as_str(),
        SyncUsageStorageScope::Full => SYNC_USAGE_STORAGE_SQL,
    };
    sqlx::query(sql)
        .bind(request_ids)
        .bind(matches!(scope, SyncUsageStorageScope::Full))
        .execute(connection)
        .await
        .map_postgres_err()?;
    Ok(())
}

type BackfillKey = (String, DateTime<Utc>, String);

pub async fn usage_storage_migration_state(
    pool: &PgPool,
) -> Result<Option<UsageStorageMigrationState>, DataLayerError> {
    let row = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<DateTime<Utc>>,
            Option<String>,
            DateTime<Utc>,
        ),
    >(
        "SELECT migration_key, status, oldest_migrated_created_at, oldest_migrated_id, updated_at
         FROM public.usage_storage_migration_state WHERE migration_key = $1",
    )
    .bind(USAGE_STORAGE_MIGRATION_KEY)
    .fetch_optional(pool)
    .await
    .map_postgres_err()?;
    Ok(row.map(
        |(migration_key, status, oldest_migrated_created_at, oldest_migrated_id, updated_at)| {
            UsageStorageMigrationState {
                migration_key,
                status,
                oldest_migrated_created_at,
                oldest_migrated_id,
                updated_at,
            }
        },
    ))
}

async fn fetch_backfill_keys(
    pool: &PgPool,
    state: &UsageStorageMigrationState,
    limit: i64,
) -> Result<Vec<BackfillKey>, DataLayerError> {
    let (created_at, id) = match (
        state.oldest_migrated_created_at,
        state.oldest_migrated_id.as_deref(),
    ) {
        (None, None) => {
            return sqlx::query_as(BACKFILL_FIRST_PAGE_SQL)
                .bind(limit)
                .fetch_all(pool)
                .await
                .map_postgres_err();
        }
        (Some(created_at), Some(id)) => (created_at, id),
        _ => {
            return Err(DataLayerError::InvalidInput(
                "usage storage migration cursor is incomplete".into(),
            ));
        }
    };

    sqlx::query_as(BACKFILL_NEXT_PAGE_SQL)
        .bind(created_at)
        .bind(id)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_postgres_err()
}

pub async fn run_usage_storage_backfill_batch(
    pool: &PgPool,
    batch_size: usize,
) -> Result<UsageStorageBackfillBatchResult, DataLayerError> {
    use UsageStorageBackfillBatchResult::{Applied, Completed, Disabled, Paused, Retry};

    if !usage_storage_backfill_enabled() {
        return Ok(Disabled);
    }
    let batch_size = batch_size.clamp(1, 5000);
    let state = match usage_storage_migration_state(pool).await? {
        Some(state) => state,
        None => {
            sqlx::query(
                "INSERT INTO public.usage_storage_migration_state (migration_key, status)
                 VALUES ($1, 'pending') ON CONFLICT (migration_key) DO NOTHING",
            )
            .bind(USAGE_STORAGE_MIGRATION_KEY)
            .execute(pool)
            .await
            .map_postgres_err()?;
            let Some(state) = usage_storage_migration_state(pool).await? else {
                return Ok(Retry);
            };
            state
        }
    };
    match state.status.as_str() {
        "completed" => return Ok(Completed),
        "paused" => return Ok(Paused),
        "pending" | "running" => {}
        status => {
            return Err(DataLayerError::InvalidInput(format!(
                "invalid usage storage migration status: {status}"
            )));
        }
    }

    let keys = fetch_backfill_keys(pool, &state, batch_size as i64).await?;
    let missing_weeks = missing_usage_weeks(pool, keys.iter().map(|key| key.1));
    if !missing_weeks.is_empty() {
        sqlx::query(ENSURE_WEEKS_SQL)
            .bind(&missing_weeks)
            .execute(pool)
            .await
            .map_postgres_err()?;
        remember_confirmed_weeks(pool, missing_weeks);
    }

    let mut tx = pool.begin().await.map_postgres_err()?;
    sqlx::query("SET LOCAL lock_timeout = '1000ms'")
        .execute(&mut *tx)
        .await
        .map_postgres_err()?;
    sqlx::query("SET LOCAL statement_timeout = '15000ms'")
        .execute(&mut *tx)
        .await
        .map_postgres_err()?;
    // Serialize batches across gateway instances without locking out operator updates.
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(1062196347, 772)")
        .fetch_one(&mut *tx)
        .await
        .map_postgres_err()?;
    if !acquired {
        tx.rollback().await.map_postgres_err()?;
        return Ok(Retry);
    }
    let mut rows = 0;
    if !keys.is_empty() {
        let ids = keys.iter().map(|key| key.0.as_str()).collect::<Vec<_>>();
        let timestamps = keys.iter().map(|key| key.1).collect::<Vec<_>>();
        let request_ids = keys.iter().map(|key| key.2.as_str()).collect::<Vec<_>>();
        let locked: Vec<String> =
            sqlx::query_scalar(include_str!("queries/lock_backfill_rows.sql"))
                .bind(ids)
                .bind(timestamps)
                .bind(request_ids)
                .fetch_all(&mut *tx)
                .await
                .map_postgres_err()?;
        rows = locked.len();
        if rows > 0 {
            let locked = locked.iter().map(String::as_str).collect::<Vec<_>>();
            // A fresh READ COMMITTED snapshot sees any writer that the source locks waited for.
            write_usage_storage_projection(&mut tx, &locked, SyncUsageStorageScope::Full).await?;
        }
    }
    // Retention may have deleted selected keys before we locked them. Advance past those keys.
    let completed = keys.len() < batch_size;
    let (created_at, id) = match keys.last() {
        Some((id, created_at, _)) => (Some(*created_at), Some(id.as_str())),
        None => (
            state.oldest_migrated_created_at,
            state.oldest_migrated_id.as_deref(),
        ),
    };
    let advanced = sqlx::query(UPDATE_BACKFILL_STATE_SQL)
        .bind(USAGE_STORAGE_MIGRATION_KEY)
        .bind(if completed { "completed" } else { "running" })
        .bind(created_at)
        .bind(id)
        .bind(&state.status)
        .bind(state.oldest_migrated_created_at)
        .bind(&state.oldest_migrated_id)
        .bind(state.updated_at)
        .execute(&mut *tx)
        .await
        .map_postgres_err()?
        .rows_affected()
        > 0;
    if !advanced {
        tx.rollback().await.map_postgres_err()?;
        return Ok(
            match usage_storage_migration_state(pool)
                .await?
                .as_ref()
                .map(|s| s.status.as_str())
            {
                Some("paused") => Paused,
                Some("completed") => Completed,
                _ => Retry,
            },
        );
    }
    tx.commit().await.map_postgres_err()?;
    Ok(Applied { rows, completed })
}

pub(crate) async fn ensure_current_usage_week(pool: &PgPool) -> Result<(), DataLayerError> {
    if !dual_write_enabled() {
        return Ok(());
    }
    let week = utc_week_start(Utc::now());
    let pool_options = Arc::downgrade(&pool.connect_options());
    {
        let cache = CONFIRMED_USAGE_WEEKS
            .read()
            .unwrap_or_else(|error| error.into_inner());
        if cache.pool_options.ptr_eq(&pool_options) && cache.weeks.contains(&week) {
            return Ok(());
        }
    }
    sqlx::query("SELECT public.ensure_usage_partition_for_timestamp(to_timestamp($1::bigint))")
        .bind(week)
        .execute(pool)
        .await
        .map_postgres_err()?;
    remember_confirmed_weeks(pool, [week]);
    Ok(())
}

pub async fn precreate_usage_partitions(pool: &PgPool) -> Result<(), DataLayerError> {
    if dual_write_enabled() {
        let first_week = utc_week_start(Utc::now());
        let last_week = first_week + 3 * SECONDS_PER_WEEK;
        sqlx::query(
            "SELECT public.ensure_usage_partitions_for_range(
                to_timestamp($1::bigint), to_timestamp($2::bigint)
            )",
        )
        .bind(first_week)
        .bind(last_week)
        .execute(pool)
        .await
        .map_postgres_err()?;
        remember_confirmed_weeks(
            pool,
            (first_week..=last_week).step_by(SECONDS_PER_WEEK as usize),
        );
    }
    Ok(())
}
