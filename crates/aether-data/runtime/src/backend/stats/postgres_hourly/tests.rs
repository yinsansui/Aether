use std::time::Duration;

use aether_data_postgres::SqlxUsageReadRepository;
use chrono::{TimeZone, Utc};
use serde_json::Value;
use sqlx::{postgres::PgPoolOptions, Connection, PgConnection};

use super::{
    backfill_stats_hourly_dashboard_breakdown_for_hour,
    mark_stats_hourly_dashboard_breakdown_aggregated,
    next_stats_hourly_dashboard_breakdown_backfill_bucket,
    perform_stats_hourly_aggregation_for_hour, TRY_LOCK_STATS_HOURLY_USER_TOTALS_SQL,
};
use crate::lifecycle::export::{
    decode_jsonl, encode_jsonl, export_postgres_jsonl, import_postgres_jsonl, DataExportManifest,
    DataExportRecord, ExportDomain,
};
use crate::repository::usage::UsageDashboardDailyBreakdownQuery;
use crate::DatabaseDriver;

#[tokio::test]
#[ignore = "requires a PostgreSQL database in AETHER_TEST_POSTGRES_URL"]
async fn live_hourly_dashboard_breakdown_marker_decodes_int4_requests() {
    let mut connection = PgConnection::connect(&std::env::var("AETHER_TEST_POSTGRES_URL").unwrap())
        .await
        .unwrap();
    let mut tx = connection.begin().await.unwrap();
    sqlx::raw_sql(
        r#"
CREATE TEMP TABLE stats_hourly (
    hour_utc timestamptz PRIMARY KEY, total_requests integer NOT NULL,
    is_complete boolean NOT NULL, dashboard_breakdown_aggregated_at timestamptz,
    updated_at timestamptz NOT NULL
);
INSERT INTO stats_hourly VALUES
    ('2026-12-01 00:00+00', 42, TRUE, NULL, '2026-12-01 00:00+00'),
    ('2026-12-01 01:00+00', 7, FALSE, NULL, '2026-12-01 01:00+00');
"#,
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let hour = |hour| Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).unwrap();
    assert_eq!(
        mark_stats_hourly_dashboard_breakdown_aggregated(&mut tx, hour(0), hour(2))
            .await
            .unwrap(),
        Some(42)
    );
    assert_eq!(
        mark_stats_hourly_dashboard_breakdown_aggregated(&mut tx, hour(1), hour(2))
            .await
            .unwrap(),
        None
    );
    tx.rollback().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a disposable migrated PostgreSQL database in AETHER_TEST_POSTGRES_URL"]
async fn live_hourly_user_totals_match_the_detail_path() {
    let database_url = std::env::var("AETHER_TEST_POSTGRES_URL").unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .unwrap();
    let repository = SqlxUsageReadRepository::new(pool.clone());
    let user_ids = vec!["rollup-test-user".to_owned()];
    let hour = |hour| Utc.with_ymd_and_hms(2026, 11, 25, hour, 0, 0).unwrap();

    sqlx::raw_sql(
        r#"
INSERT INTO users (id, username, email, email_verified, password_hash, role, is_active, created_at, updated_at)
VALUES ('rollup-test-user', 'rollup-test-user', 'rollup@example.invalid', TRUE, 'x', 'user', TRUE, now(), now()),
       ('rollup-daily-user', 'rollup-daily-user', 'daily@example.invalid', TRUE, 'x', 'user', TRUE, now(), now());

SELECT public.ensure_usage_partition_for_timestamp('2026-11-25 00:30+00');
INSERT INTO usage_facts (id, request_id, user_id, provider_name, model, api_format, status, created_at,
        input_tokens,output_tokens,total_tokens,cache_read_input_tokens,created_at_unix_ms,updated_at_unix_secs,
        billing_status,upstream_is_stream,is_stream,has_format_conversion,effective_input_tokens,
        cache_creation_input_tokens,cache_creation_input_tokens_5m,cache_creation_input_tokens_1h,
        total_input_context,total_cost_usd,actual_total_cost_usd,cache_creation_cost_usd,cache_read_cost_usd)
SELECT request_id, request_id, 'rollup-test-user', provider_name, 'model', 'openai:responses', status,
        created_at::timestamptz,input_tokens,output_tokens,input_tokens+output_tokens,cache_reads,
        (extract(epoch from created_at::timestamptz)*1000)::bigint,0,'pending',false,false,false,input_tokens-cache_reads,
        0,0,0,input_tokens,0,0,0,0
FROM (VALUES
    ('rollup-legacy', 'provider', 'completed', '2026-11-25 00:30+00', 10, 1, 0),
    ('rollup-openai', 'provider', 'completed', '2026-11-25 01:00+00', 1000, 200, 300),
    ('rollup-pending', 'provider', 'pending', '2026-11-25 01:30+00', 10, 9, 0),
    ('rollup-excluded', 'unknown', 'completed', '2026-11-25 01:45+00', 900, 900, 0),
    ('rollup-gap', 'provider', 'completed', '2026-11-25 02:00+00', 10, 2, 0),
    ('rollup-late-settlement', 'provider', 'completed', '2026-11-25 03:00+00', 10, 3, 0),
    ('rollup-zero', 'provider', 'completed', '2026-11-25 03:30+00', 0, 0, 0),
    ('rollup-tail', 'provider', 'completed', '2026-11-25 04:00+00', 10, 4, 0)
) AS sample(request_id, provider_name, status, created_at, input_tokens, output_tokens, cache_reads);

INSERT INTO stats_summary (id, cutoff_date) VALUES ('rollup-summary', '2026-11-25 00:00+00');
INSERT INTO stats_user_summary (id, user_id, cutoff_date, all_time_requests,
                                all_time_input_tokens, all_time_output_tokens, all_time_cache_read_tokens)
VALUES ('rollup-user-summary', 'rollup-test-user', '2026-11-25 00:00+00', 2, 100, 20, 30);
INSERT INTO stats_user_daily (id, user_id, date, total_requests, input_tokens)
VALUES ('rollup-daily-fallback', 'rollup-daily-user', '2026-11-24 00:00+00', 1, 27);
"#,
    )
    .execute(&pool)
    .await
    .unwrap();

    for bucket in [hour(0), hour(1), hour(3)] {
        perform_stats_hourly_aggregation_for_hour(&pool, bucket, hour(5))
            .await
            .unwrap();
    }
    sqlx::raw_sql(
        r#"
UPDATE stats_hourly SET user_totals_row_count = NULL WHERE hour_utc = '2026-11-25 00:00+00';
UPDATE stats_hourly_user SET total_tokens = NULL WHERE hour_utc = '2026-11-25 00:00+00';
"#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let hourly_tokens: i64 = sqlx::query_scalar(
        "SELECT total_tokens FROM stats_hourly_user WHERE hour_utc = $1 AND user_id = $2",
    )
    .bind(hour(1))
    .bind(&user_ids[0])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(hourly_tokens, 1200);
    let totals = repository
        .summarize_usage_totals_by_user_ids(&user_ids)
        .await
        .unwrap();
    assert_eq!((totals[0].request_count, totals[0].total_tokens), (8, 1400));
    let daily_only = repository
        .summarize_usage_totals_by_user_ids(&["rollup-daily-user".to_owned()])
        .await
        .unwrap();
    assert_eq!(
        (daily_only[0].request_count, daily_only[0].total_tokens),
        (1, 27)
    );
    sqlx::query("SET aether.hourly_user_totals = 'off'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repository
            .summarize_usage_totals_by_user_ids(&user_ids)
            .await
            .unwrap(),
        totals
    );
    sqlx::query("RESET aether.hourly_user_totals")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(
        r#"
UPDATE usage_facts SET status = 'completed' WHERE request_id = 'rollup-pending';
UPDATE usage_facts SET billing_status='settled',total_input_context=50,output_tokens=10,total_tokens=60 WHERE request_id='rollup-late-settlement';
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let marked_hours: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stats_hourly WHERE hour_utc IN ($1, $2) AND user_totals_row_count IS NOT NULL",
    )
    .bind(hour(1))
    .bind(hour(3))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(marked_hours, 0);
    let revised = repository
        .summarize_usage_totals_by_user_ids(&user_ids)
        .await
        .unwrap();
    assert_eq!(
        (revised[0].request_count, revised[0].total_tokens),
        (9, 1466)
    );

    let mut writer = PgConnection::connect(&database_url).await.unwrap();
    let mut in_flight = writer.begin().await.unwrap();
    sqlx::query("UPDATE usage_facts SET output_tokens = 9,total_tokens = input_tokens+9 WHERE request_id = 'rollup-tail'")
        .execute(&mut *in_flight)
        .await
        .unwrap();
    perform_stats_hourly_aggregation_for_hour(&pool, hour(4), hour(5))
        .await
        .unwrap();
    in_flight.commit().await.unwrap();

    let published: bool = sqlx::query_scalar(
        "SELECT user_totals_row_count IS NOT NULL FROM stats_hourly WHERE hour_utc = $1",
    )
    .bind(hour(4))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!published);
    let revised = repository
        .summarize_usage_totals_by_user_ids(&user_ids)
        .await
        .unwrap();
    assert_eq!(
        (revised[0].request_count, revised[0].total_tokens),
        (9, 1471)
    );

    perform_stats_hourly_aggregation_for_hour(&pool, hour(1), hour(6))
        .await
        .unwrap();
    assert_hourly_import_uses_destination_facts(&pool, &repository, &user_ids, hour(1)).await;

    let mut historical_aggregation = pool.begin().await.unwrap();
    assert!(
        sqlx::query_scalar::<_, bool>(TRY_LOCK_STATS_HOURLY_USER_TOTALS_SQL)
            .bind(hour(4) - chrono::Duration::hours(32))
            .fetch_one(&mut *historical_aggregation)
            .await
            .unwrap()
    );
    tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query("UPDATE usage_facts SET output_tokens = 10,total_tokens = input_tokens+10 WHERE request_id = 'rollup-tail'")
            .execute(&mut writer),
    )
    .await
    .expect("a write must not wait for a different hour's aggregation")
    .unwrap();
    historical_aggregation.rollback().await.unwrap();

    sqlx::raw_sql(
        r#"
UPDATE usage_facts SET status = 'pending' WHERE request_id = 'rollup-pending';
UPDATE usage_facts SET billing_status='settled',output_tokens=200 WHERE request_id='rollup-openai';
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    perform_stats_hourly_aggregation_for_hour(&pool, hour(1), hour(7))
        .await
        .unwrap();

    let mut purge = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM usage_audit_payloads")
        .execute(&mut *purge)
        .await
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query(
            "UPDATE usage_facts SET status = 'completed' WHERE request_id = 'rollup-pending'",
        )
        .execute(&mut writer),
    )
    .await
    .expect("purging snapshots must not lock the hourly row before deleting usage")
    .unwrap();
    sqlx::query("DELETE FROM usage_facts WHERE user_id = $1")
        .bind(&user_ids[0])
        .execute(&mut *purge)
        .await
        .unwrap();
    purge.commit().await.unwrap();
    let purged = repository
        .summarize_usage_totals_by_user_ids(&user_ids)
        .await
        .unwrap();
    assert_eq!((purged[0].request_count, purged[0].total_tokens), (2, 150));
}

async fn assert_hourly_import_uses_destination_facts(
    pool: &sqlx::PgPool,
    repository: &SqlxUsageReadRepository,
    user_ids: &[String],
    bucket: chrono::DateTime<Utc>,
) {
    let export = export_postgres_jsonl(pool, vec![ExportDomain::Auxiliary], 0)
        .await
        .unwrap();
    let mut summary = None;
    let mut user = None;
    for record in decode_jsonl(&export).unwrap() {
        let DataExportRecord::Row { payload, .. } = &record else {
            continue;
        };
        if payload["hour_utc"]
            .as_str()
            .and_then(|value| value.parse().ok())
            != Some(bucket)
        {
            continue;
        }
        match payload["__table"].as_str() {
            Some("stats_hourly") => {
                assert!(payload.get("user_totals_row_count").is_none());
                summary = Some(record);
            }
            Some("stats_hourly_user") if payload["user_id"] == user_ids[0] => {
                assert!(payload.get("total_tokens").is_none());
                user = Some(record);
            }
            _ => {}
        }
    }
    let mut summary = summary.unwrap();
    let mut user = user.unwrap();
    if let DataExportRecord::Row { payload, .. } = &mut summary {
        payload["user_totals_row_count"] = Value::from(1);
    }
    if let DataExportRecord::Row { payload, .. } = &mut user {
        payload["total_requests"] = Value::from(1);
        payload["total_tokens"] = Value::from(30);
    }

    let manifest = DataExportRecord::manifest(DataExportManifest::new(
        0,
        Some(DatabaseDriver::Postgres),
        vec![ExportDomain::Auxiliary],
    ));
    let expected = repository
        .summarize_usage_totals_by_user_ids(user_ids)
        .await
        .unwrap();
    for (imported, expected_marker) in [
        (vec![manifest.clone(), user.clone()], Some(1)),
        (vec![manifest.clone(), summary.clone(), user], None),
        (vec![manifest, summary], None),
    ] {
        import_postgres_jsonl(pool, &encode_jsonl(&imported).unwrap())
            .await
            .unwrap();
        let marker: Option<i64> = sqlx::query_scalar(
            "SELECT user_totals_row_count FROM stats_hourly WHERE hour_utc = $1",
        )
        .bind(bucket)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(marker, expected_marker);
        let totals = repository
            .summarize_usage_totals_by_user_ids(user_ids)
            .await
            .unwrap();
        assert_eq!(totals, expected);
    }
}

#[tokio::test]
#[ignore = "requires a disposable migrated PostgreSQL database in AETHER_TEST_POSTGRES_URL"]
async fn live_hourly_dashboard_breakdown_matches_raw_for_non_utc_timezone() {
    let database_url = std::env::var("AETHER_TEST_POSTGRES_URL").unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .unwrap();
    let repository = SqlxUsageReadRepository::new(pool.clone());
    let hour = |day, h| Utc.with_ymd_and_hms(2026, 12, day, h, 0, 0).unwrap();

    sqlx::raw_sql(
        r#"
INSERT INTO users (id, username, email, email_verified, password_hash, role, is_active, created_at, updated_at)
VALUES ('hb-user-1', 'hb-user-1', 'hb1@example.invalid', TRUE, 'x', 'user', TRUE, now(), now()),
       ('hb-user-2', 'hb-user-2', 'hb2@example.invalid', TRUE, 'x', 'user', TRUE, now(), now())
ON CONFLICT (id) DO NOTHING;

SELECT public.ensure_usage_partition_for_timestamp('2026-12-01 16:30+00');
INSERT INTO usage_facts(id,request_id,user_id,provider_name,model,api_format,status,created_at,
    input_tokens,output_tokens,total_tokens,total_cost_usd,actual_total_cost_usd,response_time_ms,
    created_at_unix_ms,updated_at_unix_secs,billing_status,upstream_is_stream,is_stream,has_format_conversion,
    effective_input_tokens,cache_creation_input_tokens,cache_creation_input_tokens_5m,cache_creation_input_tokens_1h,
    cache_read_input_tokens,total_input_context,cache_creation_cost_usd,cache_read_cost_usd)
SELECT id,req,uid,provider,model,api,status,ts::timestamptz,i,o,t,cost,actual,ms,
    (extract(epoch from ts::timestamptz)*1000)::bigint,0,'pending',false,false,false,i,0,0,0,0,i,0,0
FROM (VALUES
    ('hb-r1', 'hb-r1', 'hb-user-1', 'anthropic', 'claude-sonnet-4-6', 'anthropic:messages', 'completed', '2026-12-01 16:30+00', 100, 50, 150, 1.0, 0.8, 200),
    ('hb-r2', 'hb-r2', 'hb-user-2', 'anthropic', 'claude-sonnet-4-6', 'anthropic:messages', 'completed', '2026-12-02 15:30+00', 200, 100, 300, 2.0, 1.6, 400),
    ('hb-r3', 'hb-r3', 'hb-user-1', 'anthropic', 'claude-sonnet-4-6', 'anthropic:messages', 'completed', '2026-12-02 16:30+00', 300, 150, 450, 3.0, 2.4, 300),
    ('hb-r4', 'hb-r4', 'hb-user-1', 'anthropic', 'claude-sonnet-4-6', 'anthropic:messages', 'completed', '2026-12-02 17:15+00', 400, 200, 600, 4.0, 3.2, 500)
) v(id,req,uid,provider,model,api,status,ts,i,o,t,cost,actual,ms)
ON CONFLICT(created_at,id) DO NOTHING;
"#,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Aggregate the first three hours, leaving 17:00 UTC as trailing raw in the same UTC+8 day (2026-12-03).
    for bucket in [hour(1, 16), hour(2, 15), hour(2, 16)] {
        perform_stats_hourly_aggregation_for_hour(&pool, bucket, hour(2, 18))
            .await
            .unwrap();
    }

    // Clear the newest hour's marker to verify newest-first backfill order.
    sqlx::query(
        "UPDATE stats_hourly SET dashboard_breakdown_aggregated_at = NULL WHERE hour_utc IN ($1, $2)",
    )
    .bind(hour(1, 16))
    .bind(hour(2, 16))
    .execute(&pool)
    .await
    .unwrap();

    let next_backfill = next_stats_hourly_dashboard_breakdown_backfill_bucket(&pool, hour(2, 16))
        .await
        .unwrap();
    assert_eq!(next_backfill, Some(hour(2, 16)));

    assert!(
        backfill_stats_hourly_dashboard_breakdown_for_hour(&pool, hour(2, 16), hour(2, 18))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        backfill_stats_hourly_dashboard_breakdown_for_hour(&pool, hour(1, 16), hour(2, 18))
            .await
            .unwrap()
            .is_some()
    );

    let admin_rows = repository
        .list_dashboard_daily_breakdown(&UsageDashboardDailyBreakdownQuery {
            created_from_unix_secs: hour(1, 16).timestamp() as u64,
            created_until_unix_secs: hour(3, 16).timestamp() as u64,
            tz_offset_minutes: 480,
            user_id: None,
        })
        .await
        .unwrap();
    // 2026-12-02 in UTC+8 = [2026-12-01 16:00Z, 2026-12-02 16:00Z) -> hb-r1 + hb-r2 (2 requests, 450 tokens)
    // 2026-12-03 in UTC+8 = [2026-12-02 16:00Z, 2026-12-03 16:00Z) -> hb-r3 (hourly) + hb-r4 (raw trailing) merged (2 requests, 1050 tokens)
    assert_eq!(admin_rows.len(), 2);
    assert_eq!(admin_rows[0].date, "2026-12-02");
    assert_eq!(admin_rows[0].requests, 2);
    assert_eq!(admin_rows[0].total_tokens, 450);
    assert_eq!(admin_rows[1].date, "2026-12-03");
    assert_eq!(admin_rows[1].requests, 2);
    assert_eq!(admin_rows[1].total_tokens, 1050);

    let user_rows = repository
        .list_dashboard_daily_breakdown(&UsageDashboardDailyBreakdownQuery {
            created_from_unix_secs: hour(1, 16).timestamp() as u64,
            created_until_unix_secs: hour(3, 16).timestamp() as u64,
            tz_offset_minutes: 480,
            user_id: Some("hb-user-1".to_string()),
        })
        .await
        .unwrap();
    assert_eq!(user_rows.len(), 2);
    assert_eq!(user_rows[0].date, "2026-12-02");
    assert_eq!(user_rows[0].requests, 1);
    assert_eq!(user_rows[0].total_tokens, 150);
    assert_eq!(user_rows[1].date, "2026-12-03");
    assert_eq!(user_rows[1].requests, 2);
    assert_eq!(user_rows[1].total_tokens, 1050);
}
