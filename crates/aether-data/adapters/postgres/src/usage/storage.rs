use std::{
    collections::HashSet,
    sync::{Arc, LazyLock, RwLock, Weak},
};

use chrono::{DateTime, Datelike, Days, Utc};
use sqlx::{postgres::PgConnectOptions, PgPool};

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

// Resolve candidate weeks before taking request/row locks. Existing keys always
// point to already-created partitions, even when an event arrives in a later week.
pub(super) async fn ensure_usage_weeks(
    pool: &PgPool,
    seconds: impl IntoIterator<Item = Option<u64>>,
) -> Result<(), DataLayerError> {
    let timestamps = seconds
        .into_iter()
        .map(|value| match value {
            None => Ok(Utc::now()),
            Some(s) => i64::try_from(s)
                .ok()
                .and_then(|v| DateTime::from_timestamp(v, 0))
                .ok_or_else(|| DataLayerError::InvalidInput("invalid usage timestamp".into())),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let weeks = missing_usage_weeks(pool, timestamps);
    if !weeks.is_empty() {
        sqlx::query(ENSURE_WEEKS_SQL)
            .bind(&weeks)
            .execute(pool)
            .await
            .map_postgres_err()?;
        remember_confirmed_weeks(pool, weeks);
    }
    Ok(())
}

/// Check once on gateway startup, after auto-prepare and before accepting writes.
pub async fn ensure_usage_cutover_ready<'e>(
    pool: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
) -> Result<(), DataLayerError> {
    let ready: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM public.usage_storage_migration_state
         WHERE migration_key='stage_d' AND status IN ('fresh','ready','retired'))",
    )
    .fetch_one(pool)
    .await
    .map_postgres_err()?;
    if !ready {
        return Err(DataLayerError::InvalidInput(
            "Stage D cutover pending. Stop all writers and run tools/usage-stage-d-cutover.sql before startup".into(),
        ));
    }
    Ok(())
}

pub async fn precreate_usage_partitions(pool: &PgPool) -> Result<(), DataLayerError> {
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
    Ok(())
}
