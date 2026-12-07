use std::{
    collections::HashSet,
    sync::{Arc, LazyLock, OnceLock, RwLock, Weak},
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

fn dual_write_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !std::env::var("AETHER_USAGE_STORAGE_DUAL_WRITE").is_ok_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off" | "no"
            )
        })
    })
}

pub(crate) async fn sync_usage_storage(
    connection: &mut PgConnection,
    pool: &PgPool,
    rows: &[(&str, DateTime<Utc>)],
    scope: SyncUsageStorageScope,
) -> Result<(), DataLayerError> {
    if rows.is_empty() || !dual_write_enabled() {
        return Ok(());
    }

    let pool_options = Arc::downgrade(&pool.connect_options());
    let missing_weeks = {
        let cache = CONFIRMED_USAGE_WEEKS
            .read()
            .unwrap_or_else(|error| error.into_inner());
        let same_pool = cache.pool_options.ptr_eq(&pool_options);
        rows.iter()
            .map(|&(_, created_at)| utc_week_start(created_at))
            .filter(|week| !same_pool || !cache.weeks.contains(week))
            .collect::<HashSet<_>>()
    };
    if !missing_weeks.is_empty() {
        let mut missing_weeks = missing_weeks.into_iter().collect::<Vec<_>>();
        missing_weeks.sort_unstable();
        // These partitions can roll back with the business transaction.
        sqlx::query(
            "SELECT public.ensure_usage_partition_for_timestamp(to_timestamp(week_start))
             FROM unnest($1::bigint[]) AS weeks(week_start)",
        )
        .bind(&missing_weeks)
        .execute(&mut *connection)
        .await
        .map_postgres_err()?;
    }

    let request_ids = rows.iter().map(|&(id, _)| id).collect::<Vec<_>>();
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
