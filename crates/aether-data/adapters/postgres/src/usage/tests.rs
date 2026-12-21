use chrono::{TimeZone, Utc};
use serde_json::json;
use sqlx::{Postgres, QueryBuilder, Row};
use std::sync::Arc;

use super::{
    attach_usage_http_audit_body_refs, attach_usage_routing_snapshot_metadata,
    attach_usage_settlement_pricing_snapshot_metadata, clear_previous_request_body_facts,
    inflate_usage_json_value, prepare_request_metadata_for_body_storage,
    prepare_usage_body_storage, prepare_usage_upsert_context, push_postgres_usage_websocket_filter,
    request_body_capture_replaces_derived_facts, resolved_read_usage_body_ref,
    resolved_write_usage_body_ref, split_dashboard_daily_aggregate_range,
    split_dashboard_hourly_aggregate_range, usage_body_capture_state_for_storage, usage_body_ref,
    usage_capture_update_allowed, usage_effective_input_tokens, usage_http_audit_body_refs,
    usage_http_audit_capture_mode, usage_routing_snapshot_from_usage,
    usage_settlement_pricing_snapshot_from_usage, usage_total_input_context, AggregateRangeSplit,
    SqlxUsageReadRepository, UsageHttpAuditRefs, UsageRoutingSnapshot,
    UsageSettlementPricingSnapshot, SELECT_STALE_PENDING_USAGE_BATCH_SQL,
};
use crate::{PostgresPoolConfig, PostgresPoolFactory};
use aether_data_contracts::repository::usage::{
    UpsertUsageRecord, UsageAuditAggregationGroupBy, UsageAuditAggregationQuery,
    UsageAuditListQuery, UsageBodyCaptureState, UsageBodyField, UsageCacheAffinityIntervalQuery,
    UsageCostSavingsSummaryQuery, UsageDashboardDailyBreakdownQuery, UsageDashboardSummaryQuery,
    UsageProviderPerformanceQuery, UsageTimeSeriesGranularity, UsageWriteRepository,
};
include!("../../../../tests/usage_fixtures.rs");
fn normalize_newlines(value: &str) -> String {
    value.replace("\r\n", "\n")
}

// R1 retains both relations. The same runtime tests also run after manual retirement.
async fn assert_no_legacy_write(pool: &sqlx::PgPool, request: &str) {
    for table in ["public.usage", "public.usage_settlement_snapshots"] {
        let exists: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
            .bind(table)
            .fetch_one(pool)
            .await
            .unwrap();
        if exists {
            let count: i64 =
                sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE request_id=$1"))
                    .bind(request)
                    .fetch_one(pool)
                    .await
                    .unwrap();
            assert_eq!(count, 0, "unexpected write to {table}");
        }
    }
}

async fn stage_c_postgres_16_pool() -> sqlx::PgPool {
    let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let version: i32 = sqlx::query_scalar("SELECT current_setting('server_version_num')::int")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version / 10_000, 16);
    crate::run_migrations(&pool).await.unwrap();
    pool
}

#[tokio::test]
#[ignore = "requires an empty, isolated PostgreSQL 16 database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_c_billing_view_preserves_legacy_column_contract_and_billing_values() {
    let pool = stage_c_postgres_16_pool().await;
    let legacy_migration =
        include_str!("../../migrations/20260716000000_fix_usage_billing_facts_total_tokens.sql");
    let legacy_view = legacy_migration.split_once(";\n").unwrap().0.replace(
        "CREATE OR REPLACE VIEW public.usage_billing_facts",
        "CREATE OR REPLACE VIEW public.stage_c_legacy_billing_facts",
    );
    sqlx::raw_sql(&legacy_view).execute(&pool).await.unwrap();
    let columns_sql = "SELECT attname::text, format_type(atttypid, atttypmod)
                       FROM pg_attribute WHERE attrelid = $1::regclass AND attnum > 0
                       ORDER BY attnum";
    let legacy_columns: Vec<(String, String)> = sqlx::query_as(columns_sql)
        .bind("public.stage_c_legacy_billing_facts")
        .fetch_all(&pool)
        .await
        .unwrap();
    let stage_c_columns: Vec<(String, String)> = sqlx::query_as(columns_sql)
        .bind("public.usage_billing_facts")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stage_c_columns, legacy_columns);
    sqlx::raw_sql(
        r#"
INSERT INTO users (id, username, email_verified) VALUES ('c-user', 'Stage C User', false);
INSERT INTO api_keys (id, user_id, key_hash, name) VALUES ('c-key', 'c-user', 'c-key-hash', 'Stage C Key');
INSERT INTO usage (
    id, request_id, user_id, api_key_id, username, api_key_name, provider_name, model,
    api_format, input_tokens, output_tokens, cache_read_input_tokens,
    cache_creation_input_tokens_5m, input_cost_usd, output_cost_usd, total_cost_usd, created_at
) VALUES
    ('c-legacy', 'c-legacy', 'c-user', 'c-key', 'Old User', 'Old Key', 'Provider', 'Model',
     'openai:chat', 100, 5, 30, 10, 0.1, 0.2, 0.3, '2001-01-02 12:00:00+00'),
    ('c-settled', 'c-settled', 'c-user', 'c-key', 'Stage C User', 'Stage C Key', 'Provider', 'Model',
     'anthropic:messages', 90, 10, 0, 0, 0.4, 0.5, 0.9, '2001-01-09 12:00:00+00');
INSERT INTO usage_settlement_snapshots (
    request_id, billing_status, finalized_at, billing_input_tokens, billing_effective_input_tokens,
    billing_output_tokens, billing_cache_creation_5m_tokens, billing_cache_read_tokens,
    billing_total_cost_usd, billing_actual_total_cost_usd, input_price_per_1m, output_price_per_1m,
    price_per_request, billing_pricing_source, billing_rule_id, billing_rule_version
) VALUES (
    'c-settled', 'settled', '2001-01-09 12:00:01+00', 80, 60, 20, 15, 5, 0.12345678, 0.1,
    2, 7, 0.01, 'rule', 'c-rule', 'v1'
);
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    project_legacy_usage_fixtures(&pool).await;

    let columns = "ARRAY['username', 'api_key_name', 'input_cost_usd', 'output_cost_usd',
                         'cache_creation_price_per_1m', 'cache_read_price_per_1m',
                         'price_per_request', 'billing_pricing_source',
                         'billing_rule_id', 'billing_rule_version']";
    let comparison = format!(
        "SELECT count(*) FROM stage_c_legacy_billing_facts AS legacy
         FULL JOIN usage_billing_facts AS current USING (request_id)
         WHERE (to_jsonb(legacy) - {columns}) IS DISTINCT FROM (to_jsonb(current) - {columns})"
    );
    let differences: i64 = sqlx::query_scalar(&comparison)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(differences, 0);
    let placeholder_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM usage_billing_facts
         WHERE username = 'Stage C User' AND api_key_name = 'Stage C Key'
           AND input_cost_usd = 0 AND output_cost_usd = 0
           AND cache_creation_price_per_1m IS NULL AND cache_read_price_per_1m IS NULL
           AND price_per_request IS NULL AND billing_pricing_source IS NULL
           AND billing_rule_id IS NULL AND billing_rule_version IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(placeholder_count, 2);

    let plan: serde_json::Value = sqlx::query_scalar(
        "EXPLAIN (VERBOSE, FORMAT JSON)
         SELECT username, api_key_name, input_cost_usd, output_cost_usd, total_tokens
         FROM public.usage_billing_facts
         WHERE created_at >= '2001-01-09 UTC' AND created_at < '2001-01-10 UTC'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let plan = plan.to_string();
    assert!(
        plan.contains(r#""Relation Name":"usage_facts_20010108""#),
        "{plan}"
    );
    assert!(!plan.contains(r#""Relation Name":"usage""#), "{plan}");
    assert!(
        !plan.contains(r#""Relation Name":"usage_audit_payloads""#),
        "{plan}"
    );
}

#[tokio::test]
#[ignore = "requires an empty, isolated PostgreSQL 16 database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_c_usage_lists_details_monitoring_and_partition_plans() {
    use aether_data_contracts::repository::usage::{
        UsageAuditKeywordSearchQuery, UsageErrorDistributionQuery, UsageMonitoringErrorCountQuery,
        UsageMonitoringErrorListQuery, UsagePerformancePercentilesQuery,
    };

    let pool = stage_c_postgres_16_pool().await;
    let from = Utc.with_ymd_and_hms(2001, 1, 2, 0, 0, 0).unwrap();
    let until = from + chrono::Duration::days(1);
    sqlx::raw_sql(
        r#"
INSERT INTO users (id, username, email_verified) VALUES ('c-user', 'Stage C User', false);
INSERT INTO api_keys (id, user_id, key_hash, name) VALUES ('c-key', 'c-user', 'c-key-hash', 'Stage C Key');
INSERT INTO usage (
    id, request_id, user_id, api_key_id, provider_name, model, api_format,
    input_tokens, output_tokens, status, status_code, error_category, response_time_ms,
    first_byte_time_ms, request_body, request_metadata, created_at
)
SELECT 'c-id-' || n, 'c-request-' || n, 'c-user', 'c-key', 'Provider', 'Model', 'openai:chat',
    50, 10, CASE WHEN n = 0 THEN 'failed' ELSE 'completed' END,
    CASE WHEN n = 0 THEN 502 ELSE 200 END, CASE WHEN n = 0 THEN 'upstream_error' END,
    n * 10, n * 5, NULL,
    '{"client_session_affinity":{"client_family":"Codex"},
      "client_ip":"203.0.113.1","request_path":"/v1/responses","requested_reasoning_effort":"high",
      "websocket_mode":true,"websocket_transport":"websocket","usage_available":true,
      "usage_pricing_available":false,"realtime_session":{"input_audio_tokens":7},
      "end_to_end_time_ms":123,"end_to_end_first_byte_time_ms":45,
      "billing_snapshot":{"resolved_variables":{"price_per_request":0.02}}}',
    '2001-01-02 12:00:00+00'::timestamptz + n * interval '1 second'
FROM generate_series(0, 10) AS series(n);
INSERT INTO usage_settlement_snapshots (
    request_id, billing_status, billing_input_tokens, billing_effective_input_tokens,
    billing_total_cost_usd, billing_actual_total_cost_usd, output_price_per_1m,
    price_per_request, cache_creation_price_per_1m, cache_read_price_per_1m,
    settlement_snapshot, billing_dimensions, wallet_balance_before, wallet_balance_after, rate_multiplier
) VALUES ('c-request-1', 'settled', 60, 50, 0.25, 0.125, 4, 0.02, 0.03, 0.04,
          '{"schema_version":"v3","pricing_snapshot":{"time_pricing":{"price_multiplier":1.5}}}',
          '{"dimensions":{"input_tokens":60}}', 50, 49.875, 0.5);
UPDATE usage SET input_tokens = 106972, cache_read_input_tokens = 106496, output_tokens = 58
WHERE request_id = 'c-request-2';
INSERT INTO usage_settlement_snapshots (
    request_id, billing_status, billing_input_tokens, billing_effective_input_tokens,
    billing_cache_read_tokens, billing_output_tokens, input_price_per_1m
) VALUES ('c-request-2', 'settled', 476, 476, 106496, 58, 0.051515);
SELECT public.ensure_usage_partition_for_timestamp('2001-01-09 12:00:00+00');
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    project_legacy_usage_fixtures(&pool).await;
    // A fact-only row proves monitoring and counts no longer read the legacy tables.
    sqlx::raw_sql(
        r#"
INSERT INTO usage_facts
SELECT (jsonb_populate_record(NULL::usage_facts, to_jsonb(f) ||
        '{"id":"c-fact-only","request_id":"c-fact-only"}'::jsonb)).*
FROM usage_facts AS f WHERE request_id = 'c-request-0';
INSERT INTO usage_audit_payloads (created_at, request_id, settlement_snapshot, updated_at)
SELECT created_at, request_id,
       '{"resolved_variables":{"price_per_request":0.03,"cache_read_price_per_1m":0.05}}',
       statement_timestamp()
FROM usage_facts WHERE request_id = 'c-fact-only';
-- Populate every child so the point-lookup test exercises realistic planner costs.
INSERT INTO usage_facts
SELECT (jsonb_populate_record(NULL::usage_facts, to_jsonb(f) ||
         jsonb_build_object('id', 'filler-' || p.oid || '-' || n,
                            'request_id', 'filler-' || p.oid || '-' || n,
                            'created_at', bounds.start_at, 'user_id', NULL,
                            'api_key_id', NULL))).*
FROM usage_facts AS f
CROSS JOIN pg_partition_tree('usage_facts') AS tree
JOIN pg_class AS p ON p.oid = tree.relid
CROSS JOIN LATERAL (
    SELECT split_part(pg_get_expr(p.relpartbound, p.oid), '''', 2)::timestamptz AS start_at
) AS bounds
CROSS JOIN generate_series(1, 700) AS series(n)
WHERE f.request_id = 'c-request-1' AND tree.isleaf;
INSERT INTO usage_audit_payloads (created_at, request_id, updated_at)
SELECT created_at, request_id, statement_timestamp()
FROM usage_facts WHERE request_id LIKE 'filler-%';
INSERT INTO usage_request_keys(request_id,id,created_at) SELECT request_id,id,created_at FROM usage_facts ON CONFLICT DO NOTHING;
ANALYZE usage_request_keys;
ANALYZE usage_facts;
ANALYZE usage_audit_payloads;
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxUsageReadRepository::new(pool.clone());
    let from_secs = from.timestamp() as u64;
    let until_secs = until.timestamp() as u64;
    let filter = UsageAuditListQuery {
        created_from_unix_secs: Some(from_secs),
        created_until_unix_secs: Some(until_secs),
        user_id: Some("c-user".into()),
        client_family: Some(" codex ".into()),
        is_websocket: Some(true),
        newest_first: true,
        ..Default::default()
    };
    assert_eq!(repository.count_usage_audits(&filter).await.unwrap(), 12);
    let listed = repository.list_usage_audits(&filter).await.unwrap();
    assert_eq!(listed.len(), 12);
    let priced = listed.iter().find(|row| row.id == "c-id-1").unwrap();
    assert_eq!(priced.settlement_rate_multiplier(), Some(0.5));
    assert_eq!(priced.settlement_cache_creation_price_per_1m(), Some(0.03));
    assert_eq!(priced.settlement_cache_read_price_per_1m(), Some(0.04));
    assert_eq!(
        priced.request_metadata.as_ref().unwrap()["settlement_snapshot"]["pricing_snapshot"]
            ["time_pricing"]["price_multiplier"],
        1.5
    );
    let cached = listed.iter().find(|row| row.id == "c-id-2").unwrap();
    assert_eq!(cached.settlement_input_price_per_1m(), Some(0.051515));
    let detail = repository.find_by_id("c-id-2").await.unwrap().unwrap();
    let by_request = repository
        .find_by_request_id("c-request-2")
        .await
        .unwrap()
        .unwrap();
    let batch = repository.list_by_ids(&["c-id-2".into()]).await.unwrap();
    for row in [cached, &detail, &by_request, &batch[0]] {
        assert_eq!(row.input_tokens, 106972);
        assert_eq!(row.effective_input_tokens, Some(476));
        assert_eq!(row.total_input_context, Some(106972));
        assert_eq!(row.total_tokens, 107030);
    }
    assert_eq!(listed[0].username.as_deref(), Some("Stage C User"));
    assert_eq!(listed[0].api_key_name.as_deref(), Some("Stage C Key"));
    assert_eq!(
        listed[0].request_metadata,
        Some(json!({
            "client_ip": "203.0.113.1",
            "request_path": "/v1/responses",
            "requested_reasoning_effort": "high",
            "websocket_mode": true,
            "websocket_transport": "websocket",
            "usage_available": true,
            "usage_pricing_available": false,
            "end_to_end_time_ms": 123,
            "end_to_end_first_byte_time_ms": 45,
            "rate_multiplier": 1.0,
            "price_per_request": 0.02,
        }))
    );
    assert_eq!(listed[0].created_at_unix_ms, from_secs + 12 * 3600 + 10);
    assert_eq!(
        repository
            .list_recent_usage_audits(Some("c-user"), 1)
            .await
            .unwrap()[0]
            .id,
        listed[0].id
    );

    let search = UsageAuditKeywordSearchQuery {
        created_from_unix_secs: Some(from_secs),
        created_until_unix_secs: Some(until_secs),
        keywords: vec!["stage c key".into()],
        username_keyword: Some("stage c user".into()),
        is_websocket: Some(true),
        ..Default::default()
    };
    assert_eq!(
        repository
            .count_usage_audits_by_keyword_search(&search)
            .await
            .unwrap(),
        12
    );
    assert_eq!(
        repository
            .list_usage_audits_by_keyword_search(&search)
            .await
            .unwrap()
            .len(),
        12
    );

    let by_ids = repository
        .list_by_ids(&[
            "c-fact-only".to_string(),
            "c-id-1".to_string(),
            "c-id-1".to_string(),
            "c-missing".to_string(),
        ])
        .await
        .unwrap();
    assert_eq!(by_ids.len(), 2);
    assert_eq!(by_ids[0].id, "c-id-1");
    assert_eq!(by_ids[1].id, "c-fact-only");
    assert!(by_ids[0].request_body.is_none());
    let metadata = by_ids[0].request_metadata.as_ref().unwrap();
    assert_eq!(metadata["end_to_end_time_ms"], 123);
    assert_eq!(metadata["end_to_end_first_byte_time_ms"], 45);

    let batch_plan: Vec<String> =
        sqlx::query_scalar(&format!("EXPLAIN (ANALYZE) {}", super::LIST_BY_IDS_SQL))
            .bind(["c-fact-only", "c-id-1"])
            .fetch_all(&pool)
            .await
            .unwrap();
    let batch_plan = batch_plan.join("\n");
    assert!(
        batch_plan.contains("usage_request_keys") && batch_plan.contains("usage_facts_20010101"),
        "{batch_plan}"
    );
    assert!(
        !batch_plan.contains("Seq Scan on usage_facts_"),
        "{batch_plan}"
    );
    assert!(
        batch_plan.lines().any(|line| {
            line.contains("on usage_audit_payloads_20010101") && line.contains("actual time")
        }),
        "{batch_plan}"
    );
    assert!(
        batch_plan
            .lines()
            .filter(|line| {
                line.contains("on usage_audit_payloads_")
                    && !line.contains("on usage_audit_payloads_20010101")
            })
            .all(|line| line.contains("(never executed)")),
        "{batch_plan}"
    );

    for detail in [
        repository.find_by_id("c-id-1").await.unwrap().unwrap(),
        repository
            .find_by_request_id("c-request-1")
            .await
            .unwrap()
            .unwrap(),
    ] {
        assert_eq!(detail.input_tokens, 60);
        assert_eq!(detail.total_tokens, 60);
        assert_eq!(detail.actual_total_cost_usd, 0.125);
        assert!(detail.request_body.is_none());
        assert_eq!(detail.output_price_per_1m, Some(4.0));
        assert_eq!(detail.settlement_rate_multiplier(), Some(0.5));
        assert_eq!(detail.settlement_cache_creation_price_per_1m(), Some(0.03));
        assert_eq!(detail.settlement_cache_read_price_per_1m(), Some(0.04));
        assert_eq!(detail.settlement_price_per_request(), Some(0.02));
        let metadata = detail.request_metadata.unwrap();
        assert_eq!(metadata["settlement_snapshot"]["schema_version"], "v3");
        assert_eq!(
            metadata["billing_dimensions"]["dimensions"]["input_tokens"],
            60
        );
        assert_eq!(metadata["wallet_balance_before"].as_f64(), Some(50.0));
        assert_eq!(metadata["wallet_balance_after"].as_f64(), Some(49.875));
        assert_eq!(metadata["realtime_session"]["input_audio_tokens"], 7);
    }
    let shallow = repository
        .find_by_request_id_shallow("c-request-1")
        .await
        .unwrap()
        .unwrap();
    assert!(shallow.request_body.is_none());
    let fact_only = repository
        .find_by_request_id("c-fact-only")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fact_only.settlement_price_per_request(), Some(0.03));
    assert_eq!(fact_only.settlement_cache_read_price_per_1m(), Some(0.05));

    assert_eq!(
        repository
            .count_monitoring_usage_errors(&UsageMonitoringErrorCountQuery {
                created_from_unix_secs: from_secs,
                created_until_unix_secs: until_secs,
            })
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        repository
            .list_monitoring_usage_errors(&UsageMonitoringErrorListQuery {
                created_from_unix_secs: from_secs,
                created_until_unix_secs: until_secs,
                limit: None,
            })
            .await
            .unwrap()
            .len(),
        2
    );
    let monitoring_count_sql = format!(
        "{}{}",
        super::MONITORING_USAGE_ERRORS_COUNT_PREFIX,
        super::MONITORING_USAGE_ERRORS_WHERE
    );
    let monitoring_list_sql = format!(
        "{}{}{}",
        super::LIST_USAGE_AUDITS_PREFIX,
        super::MONITORING_USAGE_ERRORS_WHERE,
        super::MONITORING_USAGE_ERRORS_LIST_SUFFIX
    );
    let error_indexes: Vec<String> = sqlx::query_scalar(
        "SELECT relname::text FROM pg_inherits JOIN pg_class ON oid = inhrelid
         WHERE inhparent = 'usage_facts_errors_idx'::regclass",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for (sql, list) in [(&monitoring_count_sql, false), (&monitoring_list_sql, true)] {
        let explain = format!("EXPLAIN (ANALYZE) {sql}");
        let mut query = sqlx::query_scalar(&explain)
            .bind(from_secs as f64)
            .bind(until_secs as f64);
        if list {
            query = query.bind(10_i64);
        }
        let plan: Vec<String> = query.fetch_all(&pool).await.unwrap();
        let plan = plan.join("\n");
        assert!(
            error_indexes.iter().any(|index| plan.contains(index)),
            "{plan}"
        );
        assert!(plan.contains("usage_facts_20010101"), "{plan}");
        assert!(!plan.contains("usage_facts_20010108"), "{plan}");
    }
    let errors = repository
        .summarize_usage_error_distribution_raw(&UsageErrorDistributionQuery {
            created_from_unix_secs: from_secs,
            created_until_unix_secs: until_secs,
            tz_offset_minutes: 0,
        })
        .await
        .unwrap();
    assert_eq!(errors[0].count, 2);
    let percentiles = repository
        .summarize_usage_performance_percentiles(&UsagePerformancePercentilesQuery {
            created_from_unix_secs: from_secs,
            created_until_unix_secs: until_secs,
            tz_offset_minutes: 0,
        })
        .await
        .unwrap();
    assert_eq!(percentiles[0].p50_response_time_ms, Some(55));
    assert_eq!(percentiles[0].p90_response_time_ms, Some(91));

    let range_plan_sql = format!(
        r#"EXPLAIN (ANALYZE) {} WHERE "usage".created_at >= $1 AND "usage".created_at < $2"#,
        super::LIST_USAGE_AUDITS_PREFIX
    );
    let range_plan: Vec<String> = sqlx::query_scalar(&range_plan_sql)
        .bind(from)
        .bind(until)
        .fetch_all(&pool)
        .await
        .unwrap();
    let range_plan = range_plan.join("\n");
    assert!(range_plan.contains("usage_facts_20010101"), "{range_plan}");
    assert!(!range_plan.contains("usage_facts_20010108"), "{range_plan}");
    assert!(!range_plan.contains("usage_audit_payloads"), "{range_plan}");
    let recent_plan_sql = format!(
        r#"EXPLAIN (ANALYZE) {} WHERE "usage".user_id = $1
        ORDER BY "usage".created_at DESC, "usage".id ASC LIMIT $2"#,
        super::LIST_RECENT_USAGE_AUDITS_PREFIX
    );
    let recent_plan: Vec<String> = sqlx::query_scalar(&recent_plan_sql)
        .bind("c-user")
        .bind(1_i64)
        .fetch_all(&pool)
        .await
        .unwrap();
    let recent_plan = recent_plan.join("\n");
    assert!(
        !recent_plan.contains("usage_audit_payloads"),
        "{recent_plan}"
    );
    for (sql, lookup, parent) in [
        (super::FIND_BY_ID_SQL, "c-id-1", "usage_facts_id_idx"),
        (
            super::FIND_BY_REQUEST_ID_SQL,
            "c-request-1",
            "usage_facts_request_id_idx",
        ),
    ] {
        let indexes: Vec<String> = sqlx::query_scalar(
            "SELECT relname::text FROM pg_inherits JOIN pg_class ON oid = inhrelid
             WHERE inhparent = $1::regclass",
        )
        .bind(parent)
        .fetch_all(&pool)
        .await
        .unwrap();
        let point_plan: Vec<String> = sqlx::query_scalar(&format!("EXPLAIN (ANALYZE) {sql}"))
            .bind(lookup)
            .fetch_all(&pool)
            .await
            .unwrap();
        let point_plan = point_plan.join("\n");
        assert!(indexes.len() >= 2);
        assert!(
            indexes
                .iter()
                .any(|idx| point_plan.contains(&format!("Index Scan using {idx}"))),
            "{parent}\n{point_plan}"
        );
        assert!(
            !point_plan.contains("Seq Scan on usage_facts_"),
            "{point_plan}"
        );
        assert!(
            point_plan.lines().any(|line| {
                line.contains("usage_audit_payloads_20010101") && line.contains("actual time")
            }),
            "{point_plan}"
        );
        assert!(
            point_plan
                .lines()
                .filter(|line| {
                    line.contains("on usage_audit_payloads_")
                        && !line.contains("on usage_audit_payloads_20010101")
                })
                .all(|line| line.contains("(never executed)")),
            "{point_plan}"
        );
    }
}

#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_a_usage_storage_projects_the_lifecycle() {
    use aether_data_contracts::repository::settlement::{
        SettlementWriteRepository, UsageSettlementInput,
    };

    let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    crate::run_migrations(&pool).await.unwrap();
    let usage = SqlxUsageReadRepository::new(pool.clone());
    let settlement = crate::SqlxSettlementRepository::new(pool.clone());
    let prefix = uuid::Uuid::new_v4();
    let pending_id = format!("{prefix}-pending");
    let stale_id = format!("{prefix}-stale");
    // Sunday/Monday UTC boundary, deliberately outside the precreated window.
    let sunday = 978_307_199;
    let monday = sunday + 1;
    let event = |id: &str, time, terminal| {
        fast_clear_usage_record(
            id,
            "Stage A",
            time,
            terminal,
            UsageBodyCaptureState::None,
            None,
        )
    };
    let audit_version = |request_id: String| {
        let pool = &pool;
        async move {
            sqlx::query_as::<_, (String, chrono::DateTime<Utc>)>(
                "SELECT ctid::text, updated_at FROM usage_audit_payloads WHERE request_id = $1",
            )
            .bind(request_id)
            .fetch_optional(pool)
            .await
            .unwrap()
        }
    };

    usage
        .upsert_pending_many(vec![
            event(&pending_id, monday, false),
            event(&stale_id, sunday, false),
        ])
        .await
        .unwrap();
    let pending_facts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM usage_facts WHERE request_id = ANY($1) AND status = 'pending'",
    )
    .bind([pending_id.as_str(), stale_id.as_str()].as_slice())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pending_facts, 2);
    assert!(audit_version(pending_id.clone()).await.is_some());
    assert!(audit_version(stale_id.clone()).await.is_some());

    usage
        .upsert_first_byte(first_byte_usage_record(
            &pending_id,
            "Stage A",
            monday,
            None,
        ))
        .await
        .unwrap();
    usage
        .upsert_first_byte_many(vec![first_byte_usage_record(
            &stale_id, "Stage A", sunday, None,
        )])
        .await
        .unwrap();
    let streaming: Vec<(String, String, Option<i32>)> = sqlx::query_as(
        "SELECT tableoid::regclass::text, status, first_byte_time_ms
         FROM usage_facts WHERE request_id = ANY($1) ORDER BY created_at",
    )
    .bind([&stale_id, &pending_id].map(String::as_str).as_slice())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(streaming.len(), 2);
    assert!(streaming[0].0.ends_with("20001225"));
    assert!(streaming[1].0.ends_with("20010101"));
    assert!(streaming
        .iter()
        .all(|row| row.1 == "streaming" && row.2 == Some(12)));
    assert!(audit_version(pending_id.clone()).await.is_some());
    assert!(audit_version(stale_id.clone()).await.is_some());

    let mut terminal = event(&pending_id, monday + 1, true);
    terminal.request_metadata = Some(json!({
        "client_session_affinity": {"client_family": "codex"},
        "websocket_mode": true,
        "request_path": "/v1/responses",
        "usage_available": true,
        "trace_id": "stage-a",
        "billing_snapshot": {"schema_version": "legacy"},
        "settlement_snapshot": {"schema_version": "v1"},
        "billing_dimensions": {"input_tokens": 7, "output_tokens": 3}
    }));
    usage.upsert(terminal).await.unwrap();
    assert!(audit_version(pending_id.clone()).await.is_some());
    let result = settlement
        .settle_usage(UsageSettlementInput {
            request_id: pending_id.clone(),
            user_id: None,
            api_key_id: None,
            api_key_is_standalone: false,
            provider_id: None,
            status: "completed".into(),
            billing_status: "pending".into(),
            total_cost_usd: 0.0,
            actual_total_cost_usd: 0.0,
            finalized_at_unix_secs: Some(monday + 2),
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.billing_status, "settled");
    let projected = sqlx::query(
        "SELECT f.billing_status, f.client_family, f.websocket_mode, f.usage_available,
                f.total_tokens, length(f.error_message) AS error_len,
                a.request_metadata_ext, a.settlement_snapshot, a.billing_dimensions
         FROM usage_facts f
         JOIN usage_audit_payloads a USING (created_at, request_id)
         JOIN usage_request_keys k USING(created_at,request_id,id)
         WHERE f.request_id=$1",
    )
    .bind(&pending_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(projected.get::<String, _>("billing_status"), "settled");
    assert_eq!(projected.get::<String, _>("client_family"), "codex");
    assert!(projected.get::<bool, _>("websocket_mode"));
    assert!(projected.get::<bool, _>("usage_available"));
    assert_eq!(projected.get::<i64, _>("total_tokens"), 10);
    assert_no_legacy_write(&pool, &pending_id).await;
    let metadata: serde_json::Value = projected.get("request_metadata_ext");
    assert_eq!(metadata["trace_id"], "stage-a");
    for key in ["settlement_snapshot", "billing_dimensions"] {
        assert!(metadata.get(key).is_none());
    }
    assert_eq!(
        projected.get::<serde_json::Value, _>("settlement_snapshot")["schema_version"],
        "v1"
    );
    assert_eq!(
        projected.get::<serde_json::Value, _>("billing_dimensions")["input_tokens"],
        7
    );

    usage
        .cleanup_stale_pending_requests(monday, monday + 3, 1, 64)
        .await
        .unwrap();
    let stale: (String, String) =
        sqlx::query_as("SELECT status, billing_status FROM usage_facts WHERE request_id = $1")
            .bind(&stale_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stale, ("failed".into(), "void".into()));
    assert!(audit_version(stale_id).await.is_some());
}

pub(super) fn fast_clear_usage_record(
    request_id: &str,
    provider_name: &str,
    now_unix_secs: u64,
    terminal: bool,
    terminal_state: UsageBodyCaptureState,
    terminal_service_tier: Option<&str>,
) -> UpsertUsageRecord {
    UpsertUsageRecord {
        request_id: request_id.to_string(),
        user_id: None,
        api_key_id: None,
        username: None,
        api_key_name: None,
        provider_name: provider_name.to_string(),
        model: "gpt-5".to_string(),
        target_model: Some("gpt-5".to_string()),
        provider_id: None,
        provider_endpoint_id: None,
        provider_api_key_id: None,
        request_type: Some("chat".to_string()),
        api_format: Some("openai:chat".to_string()),
        api_family: Some("openai".to_string()),
        endpoint_kind: Some("chat".to_string()),
        endpoint_api_format: Some("openai:chat".to_string()),
        provider_api_family: Some("openai".to_string()),
        provider_endpoint_kind: Some("chat".to_string()),
        has_format_conversion: Some(false),
        is_stream: Some(false),
        input_tokens: terminal.then_some(1),
        output_tokens: terminal.then_some(1),
        total_tokens: terminal.then_some(2),
        cache_creation_input_tokens: None,
        cache_creation_ephemeral_5m_input_tokens: None,
        cache_creation_ephemeral_1h_input_tokens: None,
        cache_read_input_tokens: None,
        cache_creation_cost_usd: None,
        cache_read_cost_usd: None,
        output_price_per_1m: None,
        total_cost_usd: None,
        actual_total_cost_usd: None,
        status_code: terminal.then_some(200),
        error_message: None,
        error_category: None,
        response_time_ms: terminal.then_some(10),
        first_byte_time_ms: None,
        status: if terminal { "completed" } else { "pending" }.to_string(),
        billing_status: "pending".to_string(),
        request_headers: None,
        request_body: None,
        request_body_ref: None,
        request_body_state: None,
        provider_request_headers: None,
        provider_request_body: (!terminal).then(|| {
            json!({
                "model": "gpt-5",
                "service_tier": "priority"
            })
        }),
        provider_request_body_ref: None,
        provider_request_body_state: Some(if terminal {
            terminal_state
        } else {
            UsageBodyCaptureState::Inline
        }),
        response_headers: None,
        response_body: None,
        response_body_ref: None,
        response_body_state: None,
        client_response_headers: None,
        client_response_body: None,
        client_response_body_ref: None,
        client_response_body_state: None,
        candidate_id: None,
        candidate_index: None,
        key_name: None,
        planner_kind: None,
        route_family: None,
        route_kind: None,
        execution_path: None,
        local_execution_runtime_miss_reason: None,
        request_metadata: if terminal {
            terminal_service_tier.map(|tier| json!({"provider_service_tier": tier}))
        } else {
            Some(json!({"provider_service_tier": "priority"}))
        },
        finalized_at_unix_secs: terminal.then_some(now_unix_secs + 1),
        created_at_unix_ms: Some(now_unix_secs),
        updated_at_unix_secs: now_unix_secs + u64::from(terminal),
    }
}

fn first_byte_usage_record(
    request_id: &str,
    provider_name: &str,
    now_unix_secs: u64,
    request_metadata: Option<serde_json::Value>,
) -> UpsertUsageRecord {
    let mut record = fast_clear_usage_record(
        request_id,
        provider_name,
        now_unix_secs,
        false,
        UsageBodyCaptureState::Inline,
        None,
    );
    record.status = "streaming".to_string();
    record.is_stream = Some(true);
    record.status_code = Some(200);
    record.response_time_ms = Some(14);
    record.first_byte_time_ms = Some(12);
    record.provider_request_body = None;
    record.provider_request_body_state = None;
    record.request_metadata = request_metadata;
    record
}

fn lazy_usage_repository() -> SqlxUsageReadRepository {
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url: "postgresql://postgres:postgres@127.0.0.1:1/aether".to_string(),
        min_connections: 0,
        max_connections: 1,
        acquire_timeout_ms: 100,
        idle_timeout_ms: 100,
        max_lifetime_ms: 100,
        statement_cache_capacity: 8,
        require_ssl: false,
    })
    .expect("factory should build");
    SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"))
}

#[tokio::test]
async fn pending_batch_is_opt_in_and_rejects_non_pending_before_connecting() {
    let repository = lazy_usage_repository();
    assert!(UsageWriteRepository::supports_pending_usage_batch(
        &repository
    ));

    let mut streaming = fast_clear_usage_record(
        "req-invalid-pending-batch",
        "provider-invalid-pending-batch",
        1_700_000_000,
        false,
        UsageBodyCaptureState::Inline,
        None,
    );
    streaming.status = "streaming".to_string();
    let err = repository
        .upsert_pending_many(vec![streaming])
        .await
        .expect_err("non-pending lifecycle rows must be rejected before database access");
    assert!(err
        .to_string()
        .contains("pending usage batch requires pending status"));
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_full_http_capture_round_trips_for_direct_and_batch_writes() {
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url: std::env::var("AETHER_TEST_DATABASE_URL").unwrap(),
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .unwrap();
    let repository = SqlxUsageReadRepository::new(factory.connect_lazy().unwrap());
    crate::run_migrations(repository.pool()).await.unwrap();

    for batch in [false, true] {
        let request_id = format!("req-full-capture-{}", uuid::Uuid::new_v4().simple());
        let now_unix_secs = Utc::now().timestamp() as u64;
        let mut pending = fast_clear_usage_record(
            &request_id,
            "full-capture-test",
            now_unix_secs,
            false,
            UsageBodyCaptureState::Inline,
            None,
        );
        pending.request_headers =
            Some(json!({"content-type": "application/json", "authorization": "Bearer private"}));
        pending.request_body =
            Some(json!({"messages": [{"role": "user", "content": "original request"}]}));
        pending.request_body_state = Some(UsageBodyCaptureState::Inline);
        pending.provider_request_body = Some(json!({"input": "provider request"}));
        pending.response_body = Some(json!("pending response"));
        pending.response_body_state = Some(UsageBodyCaptureState::Inline);
        pending.client_response_body = Some(json!("pending client response"));
        pending.client_response_body_state = Some(UsageBodyCaptureState::Inline);
        if batch {
            repository
                .upsert_pending_many(vec![pending.clone()])
                .await
                .unwrap();
        } else {
            repository.upsert(pending.clone()).await.unwrap();
        }
        for (field, expected) in [
            (UsageBodyField::RequestBody, pending.request_body.as_ref()),
            (
                UsageBodyField::ProviderRequestBody,
                pending.provider_request_body.as_ref(),
            ),
            (UsageBodyField::ResponseBody, pending.response_body.as_ref()),
            (
                UsageBodyField::ClientResponseBody,
                pending.client_response_body.as_ref(),
            ),
        ] {
            assert_eq!(
                repository
                    .resolve_body_ref(&usage_body_ref(&request_id, field))
                    .await
                    .unwrap()
                    .as_ref(),
                expected,
                "batch={batch}, field={field:?}"
            );
        }

        let mut terminal = fast_clear_usage_record(
            &request_id,
            "full-capture-test",
            now_unix_secs,
            true,
            UsageBodyCaptureState::None,
            None,
        );
        terminal.provider_request_body_state = None;
        terminal.response_headers =
            Some(json!({"content-type": "text/event-stream", "set-cookie": "private"}));
        terminal.response_body = Some(json!(format!(
            "data: {}\n\ndata: [DONE]\n\n",
            "streamed text".repeat(8192)
        )));
        terminal.response_body_state = Some(UsageBodyCaptureState::Inline);
        terminal.client_response_body = Some(json!({"output": "final response"}));
        terminal.client_response_body_state = Some(UsageBodyCaptureState::Inline);
        repository.upsert(terminal.clone()).await.unwrap();

        let stored = repository
            .find_by_request_id_shallow(&request_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.request_headers,
            Some(json!({"content-type": "application/json", "authorization": "Bearer private"}))
        );
        assert_eq!(
            stored.response_headers,
            Some(json!({"content-type": "text/event-stream", "set-cookie": "private"}))
        );
        for (field, expected) in [
            (UsageBodyField::RequestBody, pending.request_body.as_ref()),
            (
                UsageBodyField::ProviderRequestBody,
                pending.provider_request_body.as_ref(),
            ),
            (
                UsageBodyField::ResponseBody,
                terminal.response_body.as_ref(),
            ),
            (
                UsageBodyField::ClientResponseBody,
                terminal.client_response_body.as_ref(),
            ),
        ] {
            assert_eq!(
                stored.body_state(field),
                Some(UsageBodyCaptureState::Reference)
            );
            assert_eq!(
                stored.body_ref(field),
                Some(usage_body_ref(&request_id, field).as_str())
            );
            assert_eq!(
                repository
                    .resolve_body_ref(stored.body_ref(field).unwrap())
                    .await
                    .unwrap()
                    .as_ref(),
                expected,
                "batch={batch}, field={field:?}"
            );
        }
        assert_no_legacy_write(repository.pool(), &request_id).await;
    }
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_stale_terminal_event_is_a_full_transaction_noop() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let request_id = format!("req-stale-terminal-{suffix}");
    let provider_name = format!("stale-provider-{suffix}");
    let now_unix_secs = Utc::now().timestamp().max(2) as u64;
    let mut newer = fast_clear_usage_record(
        &request_id,
        &provider_name,
        now_unix_secs,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    newer.candidate_id = Some("candidate-new".to_string());
    newer.route_kind = Some("route-new".to_string());
    newer.total_cost_usd = Some(0.5);
    newer.actual_total_cost_usd = Some(0.4);
    repository
        .upsert(newer)
        .await
        .expect("newer terminal usage should upsert");

    let counter_rows_before: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM usage_counter_deltas WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("counter rows should count");
    let routing_before = sqlx::query(
        "SELECT candidate_id, route_kind FROM usage_routing_snapshots WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("routing snapshot should load");
    let routing_before = (
        routing_before
            .try_get::<Option<String>, _>("candidate_id")
            .unwrap(),
        routing_before
            .try_get::<Option<String>, _>("route_kind")
            .unwrap(),
    );
    let settlement_before = sqlx::query(
        "SELECT billing_status, total_cost_usd::DOUBLE PRECISION AS billing_total_cost_usd FROM usage_facts WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("settlement snapshot should load");
    let settlement_before = (
        settlement_before
            .try_get::<String, _>("billing_status")
            .unwrap(),
        settlement_before
            .try_get::<Option<f64>, _>("billing_total_cost_usd")
            .unwrap(),
    );

    let mut stale = fast_clear_usage_record(
        &request_id,
        &provider_name,
        now_unix_secs - 2,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    stale.status = "failed".to_string();
    stale.billing_status = "void".to_string();
    stale.status_code = Some(503);
    stale.total_cost_usd = Some(99.0);
    stale.actual_total_cost_usd = Some(98.0);
    stale.candidate_id = Some("candidate-stale".to_string());
    stale.route_kind = Some("route-stale".to_string());
    let stored = repository
        .upsert(stale)
        .await
        .expect("stale terminal usage should be ignored");

    assert_eq!(stored.status, "completed");
    assert_eq!(stored.billing_status, "pending");
    assert_eq!(stored.status_code, Some(200));
    assert_eq!(stored.total_cost_usd, 0.5);
    assert_eq!(stored.routing_candidate_id(), Some("candidate-new"));
    assert_eq!(stored.routing_route_kind(), Some("route-new"));

    let counter_rows_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM usage_counter_deltas WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("counter rows should count");
    let routing_after = sqlx::query(
        "SELECT candidate_id, route_kind FROM usage_routing_snapshots WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("routing snapshot should load");
    let routing_after = (
        routing_after
            .try_get::<Option<String>, _>("candidate_id")
            .unwrap(),
        routing_after
            .try_get::<Option<String>, _>("route_kind")
            .unwrap(),
    );
    let settlement_after = sqlx::query(
        "SELECT billing_status, total_cost_usd::DOUBLE PRECISION AS billing_total_cost_usd FROM usage_facts WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("settlement snapshot should load");
    let settlement_after = (
        settlement_after
            .try_get::<String, _>("billing_status")
            .unwrap(),
        settlement_after
            .try_get::<Option<f64>, _>("billing_total_cost_usd")
            .unwrap(),
    );
    assert_eq!(counter_rows_after, counter_rows_before);
    assert_eq!(routing_after, routing_before);
    assert_eq!(settlement_after, settlement_before);
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_pending_batch_persists_auxiliary_state_and_preserves_terminal_conflicts() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let rich_request_id = format!("req-pending-batch-rich-{suffix}");
    let simple_request_id = format!("req-pending-batch-simple-{suffix}");
    let terminal_request_id = format!("req-pending-batch-terminal-{suffix}");
    let streaming_request_id = format!("req-pending-batch-streaming-{suffix}");
    let provider_name = format!("pending-batch-provider-{suffix}");
    let user_id = uuid::Uuid::new_v4().to_string();
    let api_key_id = uuid::Uuid::new_v4().to_string();
    let provider_id = uuid::Uuid::new_v4().to_string();
    let provider_endpoint_id = uuid::Uuid::new_v4().to_string();
    let provider_key_id = uuid::Uuid::new_v4().to_string();
    let now_unix_secs = Utc::now().timestamp().max(0) as u64;

    let mut terminal = fast_clear_usage_record(
        &terminal_request_id,
        &provider_name,
        now_unix_secs,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    terminal.candidate_id = Some("terminal-candidate".to_string());
    terminal.request_metadata = Some(json!({"terminal": true}));
    repository
        .upsert(terminal)
        .await
        .expect("terminal conflict seed should persist");
    repository
        .upsert(first_byte_usage_record(
            &streaming_request_id,
            &provider_name,
            now_unix_secs,
            Some(json!({"streaming": true})),
        ))
        .await
        .expect("streaming conflict seed should persist");

    let mut rich = fast_clear_usage_record(
        &rich_request_id,
        &provider_name,
        now_unix_secs,
        false,
        UsageBodyCaptureState::Inline,
        None,
    );
    rich.user_id = Some(user_id);
    rich.api_key_id = Some(api_key_id);
    rich.provider_id = Some(provider_id);
    rich.provider_endpoint_id = Some(provider_endpoint_id);
    rich.provider_api_key_id = Some(provider_key_id.clone());
    rich.request_headers = Some(json!({"x-request": "request-value"}));
    rich.request_body = Some(json!({"messages": [{"role": "user", "content": "hello"}]}));
    rich.request_body_state = Some(UsageBodyCaptureState::Inline);
    rich.provider_request_headers = Some(json!({"x-provider": "provider-value"}));
    rich.provider_request_body = Some(json!({"model": "gpt-5", "input": "hello"}));
    rich.provider_request_body_state = Some(UsageBodyCaptureState::Inline);
    rich.response_headers = Some(json!({"x-upstream": "upstream-value"}));
    rich.response_body = Some(json!({"phase": "pending"}));
    rich.response_body_state = Some(UsageBodyCaptureState::Inline);
    rich.client_response_headers = Some(json!({"x-client": "client-value"}));
    rich.client_response_body = Some(json!({"phase": "pending-client"}));
    rich.client_response_body_state = Some(UsageBodyCaptureState::Inline);
    rich.candidate_id = Some("rich-candidate".to_string());
    rich.candidate_index = Some(7);
    rich.key_name = Some("rich-key".to_string());
    rich.planner_kind = Some("rich-planner".to_string());
    rich.route_family = Some("rich-family".to_string());
    rich.route_kind = Some("rich-route".to_string());
    rich.execution_path = Some("rich-path".to_string());
    rich.local_execution_runtime_miss_reason = Some("rich-miss".to_string());
    rich.request_metadata = Some(json!({
        "trace_id": "rich-trace",
        "rate_multiplier": 0.75,
        "billing_snapshot_schema_version": "billing-v1",
        "settlement_snapshot": {"schema_version": "settlement-v1", "status": "pending"}
    }));

    let simple = fast_clear_usage_record(
        &simple_request_id,
        &provider_name,
        now_unix_secs,
        false,
        UsageBodyCaptureState::Inline,
        None,
    );
    let mut late_pending = fast_clear_usage_record(
        &terminal_request_id,
        "late-pending-provider",
        now_unix_secs + 1,
        false,
        UsageBodyCaptureState::Inline,
        None,
    );
    late_pending.candidate_id = Some("late-pending-candidate".to_string());
    late_pending.request_metadata = Some(json!({"late_pending": true}));
    let mut late_streaming_pending = fast_clear_usage_record(
        &streaming_request_id,
        "late-streaming-pending-provider",
        now_unix_secs + 1,
        false,
        UsageBodyCaptureState::Inline,
        None,
    );
    late_streaming_pending.status_code = None;
    late_streaming_pending.first_byte_time_ms = None;

    repository
        .upsert_pending_many(vec![rich, simple, late_pending, late_streaming_pending])
        .await
        .expect("pending usage batch should persist");

    let base_rows = sqlx::query(
        "SELECT request_id, status, billing_status, provider_name, status_code, first_byte_time_ms, request_metadata_ext AS request_metadata FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = ANY($1)",
    )
    .bind(vec![
        rich_request_id.clone(),
        simple_request_id.clone(),
        terminal_request_id.clone(),
        streaming_request_id.clone(),
    ])
    .fetch_all(repository.pool())
    .await
    .expect("pending batch base rows should be readable");
    assert_eq!(base_rows.len(), 4);
    let rich_base = base_rows
        .iter()
        .find(|row| row.try_get::<String, _>("request_id").unwrap() == rich_request_id)
        .expect("rich base row should exist");
    assert_eq!(rich_base.try_get::<String, _>("status").unwrap(), "pending");
    assert_eq!(
        rich_base.try_get::<String, _>("billing_status").unwrap(),
        "pending"
    );
    assert_eq!(
        rich_base
            .try_get::<serde_json::Value, _>("request_metadata")
            .unwrap()
            .get("trace_id"),
        Some(&json!("rich-trace"))
    );
    let terminal_base = base_rows
        .iter()
        .find(|row| row.try_get::<String, _>("request_id").unwrap() == terminal_request_id)
        .expect("terminal base row should exist");
    assert_eq!(
        terminal_base.try_get::<String, _>("status").unwrap(),
        "completed"
    );
    assert_eq!(
        terminal_base.try_get::<String, _>("provider_name").unwrap(),
        provider_name,
        "late pending must not replace terminal provider state"
    );
    let streaming_base = base_rows
        .iter()
        .find(|row| row.try_get::<String, _>("request_id").unwrap() == streaming_request_id)
        .expect("streaming base row should exist");
    assert_eq!(
        streaming_base.try_get::<String, _>("status").unwrap(),
        "streaming"
    );
    assert_eq!(
        streaming_base
            .try_get::<Option<i32>, _>("status_code")
            .unwrap(),
        Some(200),
        "late pending must not clear the streaming response status"
    );
    assert_eq!(
        streaming_base
            .try_get::<Option<i32>, _>("first_byte_time_ms")
            .unwrap(),
        Some(12),
        "late pending must not clear the first-byte observation"
    );

    let http_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM usage_http_audits WHERE request_id = $1",
    )
    .bind(&rich_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("HTTP audit count should be readable");
    assert_eq!(http_count, 1);
    let blob_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM usage_body_blobs WHERE request_id = $1",
    )
    .bind(&rich_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("body blob count should be readable");
    assert_eq!(blob_count, 4);
    let captured = repository
        .find_by_request_id_shallow(&rich_request_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        captured.request_headers,
        Some(json!({"x-request": "request-value"}))
    );
    assert_eq!(
        repository
            .resolve_body_ref(captured.body_ref(UsageBodyField::RequestBody).unwrap())
            .await
            .unwrap(),
        Some(json!({"messages": [{"role": "user", "content": "hello"}]}))
    );

    let routing = sqlx::query(
        "SELECT candidate_id, candidate_index, selected_provider_api_key_id FROM usage_routing_snapshots WHERE request_id = $1",
    )
    .bind(&rich_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("rich routing snapshot should exist");
    assert_eq!(
        routing
            .try_get::<Option<String>, _>("candidate_id")
            .unwrap()
            .as_deref(),
        Some("rich-candidate")
    );
    assert_eq!(
        routing
            .try_get::<Option<i32>, _>("candidate_index")
            .unwrap(),
        Some(7)
    );
    assert_eq!(
        routing
            .try_get::<Option<String>, _>("selected_provider_api_key_id")
            .unwrap()
            .as_deref(),
        Some(provider_key_id.as_str())
    );

    let settlement = sqlx::query(
        "SELECT billing_status, CAST(rate_multiplier AS DOUBLE PRECISION) AS rate_multiplier, settlement_snapshot FROM usage_facts JOIN usage_audit_payloads USING(created_at,request_id) WHERE request_id = $1",
    )
    .bind(&rich_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("rich settlement snapshot should exist");
    assert_eq!(
        settlement.try_get::<String, _>("billing_status").unwrap(),
        "pending"
    );
    assert_eq!(
        settlement
            .try_get::<Option<f64>, _>("rate_multiplier")
            .unwrap(),
        Some(0.75)
    );
    assert!(settlement
        .try_get::<Option<serde_json::Value>, _>("settlement_snapshot")
        .unwrap()
        .is_some());

    let counter = sqlx::query(
        "SELECT request_count_delta, target_id, candidate_last_used_at_unix_secs, usage_created_at_unix_secs FROM usage_counter_deltas WHERE request_id = $1 AND kind = 'provider_api_key' AND processed_at IS NULL",
    )
    .bind(&rich_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("pending provider counter delta should exist");
    assert_eq!(counter.try_get::<i64, _>("request_count_delta").unwrap(), 1);
    assert_eq!(
        counter.try_get::<String, _>("target_id").unwrap(),
        provider_key_id
    );
    assert_eq!(
        counter
            .try_get::<Option<i64>, _>("candidate_last_used_at_unix_secs")
            .unwrap(),
        counter
            .try_get::<Option<i64>, _>("usage_created_at_unix_secs")
            .unwrap()
    );

    let request_ids = vec![
        rich_request_id,
        simple_request_id,
        terminal_request_id,
        streaming_request_id,
    ];
    sqlx::query("DELETE FROM usage_counter_deltas WHERE request_id = ANY($1)")
        .bind(&request_ids)
        .execute(repository.pool())
        .await
        .expect("pending batch counter deltas should be removed");
    sqlx::query("DELETE FROM usage_facts WHERE request_id = ANY($1)")
        .bind(&request_ids)
        .execute(repository.pool())
        .await
        .expect("pending batch usage rows should be removed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_pending_batch_and_terminal_upserts_count_each_provider_request_once() {
    const REQUESTS: usize = 32;

    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 16,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let provider_name = format!("pending-terminal-race-provider-{suffix}");
    let provider_key_id = uuid::Uuid::new_v4().to_string();
    let now_unix_secs = Utc::now().timestamp().max(0) as u64;
    let request_ids = (0..REQUESTS)
        .map(|index| format!("req-pending-terminal-race-{index}-{suffix}"))
        .collect::<Vec<_>>();
    let pending_rows = request_ids
        .iter()
        .map(|request_id| {
            let mut row = fast_clear_usage_record(
                request_id,
                &provider_name,
                now_unix_secs,
                false,
                UsageBodyCaptureState::Inline,
                None,
            );
            row.provider_api_key_id = Some(provider_key_id.clone());
            row
        })
        .collect::<Vec<_>>();
    let terminal_rows = request_ids
        .iter()
        .map(|request_id| {
            let mut row = fast_clear_usage_record(
                request_id,
                &provider_name,
                now_unix_secs + 1,
                true,
                UsageBodyCaptureState::None,
                None,
            );
            row.provider_api_key_id = Some(provider_key_id.clone());
            row
        })
        .collect::<Vec<_>>();

    let start = Arc::new(tokio::sync::Barrier::new(3));
    let pending_repository = repository.clone();
    let pending_start = Arc::clone(&start);
    let pending = tokio::spawn(async move {
        pending_start.wait().await;
        pending_repository.upsert_pending_many(pending_rows).await
    });
    let terminal_repository = repository.clone();
    let terminal_start = Arc::clone(&start);
    let terminal = tokio::spawn(async move {
        terminal_start.wait().await;
        let mut writes = tokio::task::JoinSet::new();
        for row in terminal_rows {
            let repository = terminal_repository.clone();
            writes.spawn(async move { repository.upsert(row).await });
        }
        while let Some(result) = writes.join_next().await {
            result.expect("terminal upsert task should not panic")?;
        }
        Ok::<(), aether_data_contracts::DataLayerError>(())
    });
    start.wait().await;
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        pending
            .await
            .expect("pending batch task should not panic")
            .expect("pending batch should commit");
        terminal
            .await
            .expect("terminal tasks should not panic")
            .expect("terminal upserts should commit");
    })
    .await
    .expect("stable request locks must avoid deadlock");

    let rows = sqlx::query(
        r#"SELECT request_id, COALESCE(SUM(request_count_delta), 0)::BIGINT AS request_count
           FROM usage_counter_deltas
           WHERE request_id = ANY($1) AND kind = 'provider_api_key' AND target_id = $2
           GROUP BY request_id"#,
    )
    .bind(&request_ids)
    .bind(&provider_key_id)
    .fetch_all(repository.pool())
    .await
    .expect("provider request contributions should be readable");
    assert_eq!(rows.len(), REQUESTS);
    for row in rows {
        assert_eq!(row.try_get::<i64, _>("request_count").unwrap(), 1);
    }

    sqlx::query("DELETE FROM usage_counter_deltas WHERE request_id = ANY($1)")
        .bind(&request_ids)
        .execute(repository.pool())
        .await
        .expect("race counter deltas should be removed");
    sqlx::query("DELETE FROM usage_facts WHERE request_id = ANY($1)")
        .bind(&request_ids)
        .execute(repository.pool())
        .await
        .expect("race usage rows should be removed");
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_first_byte_fast_path_is_atomic_and_preserves_terminal_state() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let missing_request_id = format!("req-first-byte-missing-{suffix}");
    let existing_request_id = format!("req-first-byte-existing-{suffix}");
    let metadata_fill_request_id = format!("req-first-byte-metadata-fill-{suffix}");
    let provider_name = format!("first-byte-fast-{suffix}");
    let missing_provider_key_id = uuid::Uuid::new_v4().to_string();
    let now_unix_secs = Utc::now().timestamp().max(0) as u64;

    let mut missing_first_byte = first_byte_usage_record(
        &missing_request_id,
        &provider_name,
        now_unix_secs,
        Some(json!({
            "trace_id": "missing-row-trace",
            "upstream_is_stream": false
        })),
    );
    missing_first_byte.provider_api_key_id = Some(missing_provider_key_id.clone());
    repository
        .upsert_first_byte(missing_first_byte)
        .await
        .expect("first-byte fast path should insert a missing row");
    let missing = sqlx::query(
        "SELECT status, billing_status, first_byte_time_ms, upstream_is_stream, request_metadata_ext AS request_metadata FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = $1",
    )
    .bind(&missing_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("inserted first-byte row should be readable");
    assert_eq!(
        missing
            .try_get::<String, _>("status")
            .expect("status should decode"),
        "streaming"
    );
    assert_eq!(
        missing
            .try_get::<String, _>("billing_status")
            .expect("billing status should decode"),
        "pending"
    );
    assert_eq!(
        missing
            .try_get::<Option<i32>, _>("first_byte_time_ms")
            .expect("first-byte time should decode"),
        Some(12)
    );
    assert!(!missing
        .try_get::<bool, _>("upstream_is_stream")
        .expect("upstream stream mode should decode"));
    assert_eq!(
        missing
            .try_get::<Option<serde_json::Value>, _>("request_metadata")
            .expect("metadata should decode"),
        Some(json!({
            "trace_id": "missing-row-trace",
            "upstream_is_stream": false
        }))
    );
    let missing_provider_request_count = sqlx::query_scalar::<_, i64>(
        r#"SELECT COALESCE(SUM(request_count_delta), 0)::BIGINT
           FROM usage_counter_deltas
           WHERE request_id = $1 AND kind = 'provider_api_key' AND target_id = $2"#,
    )
    .bind(&missing_request_id)
    .bind(&missing_provider_key_id)
    .fetch_one(repository.pool())
    .await
    .expect("missing first-byte provider contribution should be readable");
    assert_eq!(
        missing_provider_request_count, 1,
        "a first-byte insert must create the initial provider request contribution"
    );

    let mut pending = first_byte_usage_record(
        &existing_request_id,
        &provider_name,
        now_unix_secs,
        Some(json!({"trace_id": "pending-trace"})),
    );
    pending.status = "pending".to_string();
    pending.status_code = None;
    pending.response_time_ms = None;
    pending.first_byte_time_ms = None;
    repository
        .upsert(pending)
        .await
        .expect("pending usage should be inserted");

    repository
        .upsert_first_byte(first_byte_usage_record(
            &existing_request_id,
            &provider_name,
            now_unix_secs + 1,
            Some(json!({"trace_id": "incoming-first-byte-trace"})),
        ))
        .await
        .expect("first-byte fast path should advance pending usage");
    let streaming = sqlx::query(
        "SELECT status, first_byte_time_ms, request_metadata_ext AS request_metadata FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = $1",
    )
    .bind(&existing_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("streaming usage should be readable");
    assert_eq!(
        streaming
            .try_get::<String, _>("status")
            .expect("status should decode"),
        "streaming"
    );
    assert_eq!(
        streaming
            .try_get::<Option<serde_json::Value>, _>("request_metadata")
            .expect("metadata should decode"),
        Some(json!({"trace_id": "pending-trace"})),
        "the single-row fast path must not replace metadata already captured by pending usage"
    );

    let mut replay = first_byte_usage_record(
        &existing_request_id,
        &provider_name,
        now_unix_secs + 2,
        Some(json!({"trace_id": "replayed-first-byte-trace"})),
    );
    replay.first_byte_time_ms = Some(3);
    repository
        .upsert_first_byte(replay)
        .await
        .expect("replayed first-byte write should succeed");
    let replayed_first_byte_time = sqlx::query_scalar::<_, Option<i32>>(
        "SELECT first_byte_time_ms FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = $1",
    )
    .bind(&existing_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("replayed first-byte time should be readable");
    assert_eq!(
        replayed_first_byte_time,
        Some(12),
        "a replay must preserve the first non-zero TTFB"
    );

    let mut metadata_pending = first_byte_usage_record(
        &metadata_fill_request_id,
        &provider_name,
        now_unix_secs,
        None,
    );
    metadata_pending.status = "pending".to_string();
    metadata_pending.status_code = None;
    metadata_pending.response_time_ms = None;
    metadata_pending.first_byte_time_ms = None;
    repository
        .upsert(metadata_pending)
        .await
        .expect("metadata-fill pending usage should be inserted");
    repository
        .upsert_first_byte(first_byte_usage_record(
            &metadata_fill_request_id,
            &provider_name,
            now_unix_secs + 1,
            Some(json!({"trace_id": "filled-first-byte-trace"})),
        ))
        .await
        .expect("first-byte metadata should fill a missing pending snapshot");
    let filled_metadata = sqlx::query_scalar::<_, Option<serde_json::Value>>(
        "SELECT request_metadata_ext AS request_metadata FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = $1",
    )
    .bind(&metadata_fill_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("filled first-byte metadata should be readable");
    assert_eq!(
        filled_metadata,
        Some(json!({"trace_id": "filled-first-byte-trace"}))
    );

    let mut terminal = fast_clear_usage_record(
        &existing_request_id,
        &provider_name,
        now_unix_secs + 3,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    terminal.is_stream = Some(true);
    terminal.first_byte_time_ms = Some(44);
    terminal.request_metadata = Some(json!({"trace_id": "terminal-trace"}));
    repository
        .upsert(terminal)
        .await
        .expect("terminal usage should be persisted");

    let mut late_first_byte = first_byte_usage_record(
        &existing_request_id,
        &provider_name,
        now_unix_secs + 4,
        Some(json!({"trace_id": "late-first-byte-trace"})),
    );
    late_first_byte.first_byte_time_ms = Some(3);
    repository
        .upsert_first_byte(late_first_byte)
        .await
        .expect("late first-byte write should be ignored without failing");
    let terminal = sqlx::query(
        "SELECT status, billing_status, first_byte_time_ms, request_metadata_ext AS request_metadata, finalized_at FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = $1",
    )
    .bind(&existing_request_id)
    .fetch_one(repository.pool())
    .await
    .expect("terminal usage should be readable");
    assert_eq!(
        terminal
            .try_get::<String, _>("status")
            .expect("status should decode"),
        "completed"
    );
    assert_eq!(
        terminal
            .try_get::<Option<i32>, _>("first_byte_time_ms")
            .expect("first-byte time should decode"),
        Some(44)
    );
    assert_eq!(
        terminal
            .try_get::<Option<serde_json::Value>, _>("request_metadata")
            .expect("metadata should decode"),
        Some(json!({"trace_id": "terminal-trace"}))
    );
    assert!(terminal
        .try_get::<Option<chrono::DateTime<Utc>>, _>("finalized_at")
        .expect("finalized timestamp should decode")
        .is_some());

    sqlx::query("DELETE FROM usage_facts WHERE request_id = ANY($1)")
        .bind(vec![
            missing_request_id.clone(),
            existing_request_id,
            metadata_fill_request_id,
        ])
        .execute(repository.pool())
        .await
        .expect("first-byte test rows should be removed");
    sqlx::query("DELETE FROM usage_counter_deltas WHERE request_id = $1")
        .bind(missing_request_id)
        .execute(repository.pool())
        .await
        .expect("first-byte provider delta should be removed");
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_first_byte_reads_provider_contribution_after_waiting_for_canonical_lock() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 4,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let request_id = format!("req-first-byte-lock-snapshot-{suffix}");
    let provider_name = format!("first-byte-lock-snapshot-{suffix}");
    let provider_key_id = uuid::Uuid::new_v4().to_string();
    let now_unix_secs = Utc::now().timestamp().max(0) as u64;
    let mut pending = first_byte_usage_record(
        &request_id,
        &provider_name,
        now_unix_secs,
        Some(json!({"phase": "pending"})),
    );
    pending.status = "pending".to_string();
    pending.status_code = None;
    pending.response_time_ms = None;
    pending.first_byte_time_ms = None;
    pending.provider_api_key_id = None;
    repository
        .upsert(pending)
        .await
        .expect("pending row without a provider key should be inserted");

    let mut canonical = repository
        .pool()
        .begin()
        .await
        .expect("canonical transaction should begin");
    sqlx::query(super::LOCK_USAGE_REQUEST_ID_SQL)
        .bind(&request_id)
        .execute(&mut *canonical)
        .await
        .expect("canonical writer should hold the request advisory lock");
    sqlx::query("UPDATE usage_facts SET provider_api_key_id = $2 WHERE request_id = $1")
        .bind(&request_id)
        .bind(&provider_key_id)
        .execute(&mut *canonical)
        .await
        .expect("canonical writer should attach the provider key");
    sqlx::query(
        r#"INSERT INTO usage_counter_deltas
           (id, request_id, kind, target_id, request_count_delta)
           VALUES ($1, $2, 'provider_api_key', $3, 1)"#,
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&request_id)
    .bind(&provider_key_id)
    .execute(&mut *canonical)
    .await
    .expect("canonical writer should enqueue the provider contribution");

    let mut first_byte = first_byte_usage_record(
        &request_id,
        &provider_name,
        now_unix_secs + 1,
        Some(json!({"phase": "first-byte"})),
    );
    first_byte.provider_api_key_id = Some(provider_key_id.clone());
    let first_byte_repository = repository.clone();
    let first_byte_task =
        tokio::spawn(async move { first_byte_repository.upsert_first_byte(first_byte).await });

    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting = sqlx::query_scalar::<_, bool>(
                r#"SELECT EXISTS (
                     SELECT 1
                     FROM pg_locks
                     WHERE locktype = 'advisory'
                       AND database = (SELECT oid FROM pg_database WHERE datname = current_database())
                       AND NOT granted
                   )"#,
            )
            .fetch_one(repository.pool())
            .await
            .expect("advisory lock wait should be observable");
            if waiting {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("first-byte writer should block behind the canonical lock");

    canonical
        .commit()
        .await
        .expect("canonical provider contribution should commit");
    tokio::time::timeout(std::time::Duration::from_secs(5), first_byte_task)
        .await
        .expect("first-byte writer should resume after canonical commit")
        .expect("first-byte task should not panic")
        .expect("first-byte write should succeed");

    let provider_request_count = sqlx::query_scalar::<_, i64>(
        r#"SELECT COALESCE(SUM(request_count_delta), 0)::BIGINT
           FROM usage_counter_deltas
           WHERE request_id = $1 AND kind = 'provider_api_key' AND target_id = $2"#,
    )
    .bind(&request_id)
    .bind(&provider_key_id)
    .fetch_one(repository.pool())
    .await
    .expect("provider contribution should be readable");
    assert_eq!(
        provider_request_count, 1,
        "the post-lock fresh snapshot must prevent a duplicate provider contribution"
    );

    sqlx::query("DELETE FROM usage_facts WHERE request_id = $1")
        .bind(&request_id)
        .execute(repository.pool())
        .await
        .expect("lock snapshot usage row should be removed");
    sqlx::query("DELETE FROM usage_counter_deltas WHERE request_id = $1")
        .bind(request_id)
        .execute(repository.pool())
        .await
        .expect("lock snapshot counter rows should be removed");
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_first_byte_batch_preserves_duplicate_order_and_terminal_guards() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let provider_name = format!("first-byte-batch-{suffix}");
    let request_a = format!("req-first-byte-batch-a-{suffix}");
    let request_b = format!("req-first-byte-batch-b-{suffix}");
    let request_missing = format!("req-first-byte-batch-missing-{suffix}");
    let request_terminal = format!("req-first-byte-batch-terminal-{suffix}");
    let missing_provider_key_id = uuid::Uuid::new_v4().to_string();
    let now_unix_secs = Utc::now().timestamp().max(0) as u64;

    let mut pending_a = first_byte_usage_record(
        &request_a,
        &provider_name,
        now_unix_secs,
        Some(json!({"trace_id": "seed-a"})),
    );
    pending_a.status = "pending".to_string();
    pending_a.first_byte_time_ms = None;
    pending_a.status_code = None;
    pending_a.response_time_ms = None;
    pending_a.has_format_conversion = Some(true);

    let mut pending_b = first_byte_usage_record(&request_b, &provider_name, now_unix_secs, None);
    pending_b.status = "pending".to_string();
    pending_b.first_byte_time_ms = None;
    pending_b.status_code = None;
    pending_b.response_time_ms = None;
    pending_b.has_format_conversion = Some(false);

    let mut terminal = fast_clear_usage_record(
        &request_terminal,
        &provider_name,
        now_unix_secs,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    terminal.is_stream = Some(true);
    terminal.first_byte_time_ms = Some(44);
    terminal.request_metadata = Some(json!({"trace_id": "terminal"}));

    repository
        .upsert(pending_a)
        .await
        .expect("pending A should be inserted");
    repository
        .upsert(pending_b)
        .await
        .expect("pending B should be inserted");
    repository
        .upsert(terminal)
        .await
        .expect("terminal row should be inserted");

    let mut first_a = first_byte_usage_record(
        &request_a,
        &provider_name,
        now_unix_secs + 1,
        Some(json!({"trace_id": "incoming-a"})),
    );
    first_a.first_byte_time_ms = Some(30);
    first_a.has_format_conversion = None;
    let mut replay_a = first_a.clone();
    replay_a.first_byte_time_ms = Some(7);
    replay_a.response_time_ms = Some(99);

    let mut first_b = first_byte_usage_record(
        &request_b,
        &provider_name,
        now_unix_secs + 1,
        Some(json!({"trace_id": "incoming-b"})),
    );
    first_b.has_format_conversion = Some(true);

    let mut late_terminal = first_byte_usage_record(
        &request_terminal,
        &provider_name,
        now_unix_secs + 2,
        Some(json!({"trace_id": "late"})),
    );
    late_terminal.first_byte_time_ms = Some(3);
    late_terminal.has_format_conversion = None;
    let mut first_missing = first_byte_usage_record(
        &request_missing,
        &provider_name,
        now_unix_secs + 1,
        Some(json!({"trace_id": "incoming-missing"})),
    );
    first_missing.provider_api_key_id = Some(missing_provider_key_id.clone());

    repository
        .upsert_first_byte_many(vec![
            first_a,
            first_b,
            late_terminal,
            replay_a,
            first_missing,
        ])
        .await
        .expect("first-byte batch should commit");

    let rows = sqlx::query(
        "SELECT request_id, status, response_time_ms, first_byte_time_ms, has_format_conversion, request_metadata_ext AS request_metadata, finalized_at FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = ANY($1) ORDER BY request_id",
    )
    .bind(vec![
        request_a.clone(),
        request_b.clone(),
        request_missing.clone(),
        request_terminal.clone(),
    ])
    .fetch_all(repository.pool())
    .await
    .expect("batch rows should be readable");
    assert_eq!(rows.len(), 4);

    let row_a = rows
        .iter()
        .find(|row| row.try_get::<String, _>("request_id").unwrap() == request_a)
        .expect("row A should exist");
    assert_eq!(row_a.try_get::<String, _>("status").unwrap(), "streaming");
    assert_eq!(
        row_a
            .try_get::<Option<i32>, _>("first_byte_time_ms")
            .unwrap(),
        Some(30),
        "duplicate request IDs must keep the first non-zero TTFB in caller order"
    );
    assert_eq!(
        row_a.try_get::<Option<i32>, _>("response_time_ms").unwrap(),
        Some(99),
        "later duplicate fields must still merge with single-row semantics"
    );
    assert_eq!(
        row_a
            .try_get::<Option<bool>, _>("has_format_conversion")
            .unwrap(),
        Some(true),
        "a None conversion flag must not overwrite an existing true value"
    );
    assert_eq!(
        row_a
            .try_get::<Option<serde_json::Value>, _>("request_metadata")
            .unwrap(),
        Some(json!({"trace_id": "seed-a"})),
        "existing metadata remains authoritative"
    );

    let row_b = rows
        .iter()
        .find(|row| row.try_get::<String, _>("request_id").unwrap() == request_b)
        .expect("row B should exist");
    assert_eq!(row_b.try_get::<String, _>("status").unwrap(), "streaming");
    assert_eq!(
        row_b
            .try_get::<Option<bool>, _>("has_format_conversion")
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        row_b
            .try_get::<Option<serde_json::Value>, _>("request_metadata")
            .unwrap(),
        Some(json!({"trace_id": "incoming-b"}))
    );

    let row_terminal = rows
        .iter()
        .find(|row| row.try_get::<String, _>("request_id").unwrap() == request_terminal)
        .expect("terminal row should exist");
    assert_eq!(
        row_terminal.try_get::<String, _>("status").unwrap(),
        "completed",
        "a late first-byte batch must not regress a terminal row"
    );
    assert_eq!(
        row_terminal
            .try_get::<Option<i32>, _>("first_byte_time_ms")
            .unwrap(),
        Some(44)
    );
    assert!(row_terminal
        .try_get::<Option<chrono::DateTime<Utc>>, _>("finalized_at")
        .unwrap()
        .is_some());

    let missing_provider_request_count = sqlx::query_scalar::<_, i64>(
        r#"SELECT COALESCE(SUM(request_count_delta), 0)::BIGINT
           FROM usage_counter_deltas
           WHERE request_id = $1 AND kind = 'provider_api_key' AND target_id = $2"#,
    )
    .bind(&request_missing)
    .bind(&missing_provider_key_id)
    .fetch_one(repository.pool())
    .await
    .expect("batch first-byte provider contribution should be readable");
    assert_eq!(missing_provider_request_count, 1);

    sqlx::query("DELETE FROM usage_facts WHERE request_id = ANY($1)")
        .bind(vec![
            request_a,
            request_b,
            request_missing.clone(),
            request_terminal,
        ])
        .execute(repository.pool())
        .await
        .expect("batch test rows should be removed");
    sqlx::query("DELETE FROM usage_counter_deltas WHERE request_id = $1")
        .bind(request_missing)
        .execute(repository.pool())
        .await
        .expect("batch first-byte provider delta should be removed");
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_terminal_none_capture_clears_fast_from_detail_and_lightweight_lists() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    crate::run_migrations(repository.pool())
        .await
        .expect("test database migrations should succeed");

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let request_id = format!("req-fast-clear-{suffix}");
    let provider_name = format!("fast-clear-{suffix}");
    let now_unix_secs = Utc::now().timestamp().max(0) as u64;

    let mut pending_record = fast_clear_usage_record(
        &request_id,
        &provider_name,
        now_unix_secs,
        false,
        UsageBodyCaptureState::Inline,
        Some("priority"),
    );
    pending_record.candidate_id = Some("candidate-a".to_string());
    pending_record.candidate_index = Some(1);
    pending_record.key_name = Some("key-a".to_string());
    pending_record.planner_kind = Some("planner-a".to_string());
    pending_record.route_family = Some("route-family-a".to_string());
    pending_record.route_kind = Some("route-kind-a".to_string());
    pending_record.execution_path = Some("path-a".to_string());
    pending_record.local_execution_runtime_miss_reason = Some("miss-a".to_string());
    pending_record.request_metadata = Some(json!({
        "trace_id": "trace-a",
        "provider_service_tier": "priority",
        "provider_actual_service_tier": "priority",
        "billing_snapshot": {
            "schema_version": "2.0",
            "status": "complete",
            "resolved_variables": {
                "input_price_per_1m": 30.0,
                "output_price_per_1m": 150.0
            }
        },
        "settlement_snapshot": {
            "schema_version": "2.0",
            "pricing_snapshot": {
                "pricing_source": "processing_tier",
                "service_tier": "priority"
            },
            "billing_plan_snapshot": {
                "rule_id": "fast-rule",
                "rule_version": "1"
            }
        },
        "billing_dimensions": {"service_tier": "priority"},
        "rate_multiplier": 2.0,
        "input_price_per_1m": 30.0,
        "output_price_per_1m": 150.0
    }));
    let pending = repository
        .upsert(pending_record)
        .await
        .expect("pending usage should persist");
    assert_eq!(pending.provider_service_tier().as_deref(), Some("priority"));

    let mut terminal_record = fast_clear_usage_record(
        &request_id,
        &provider_name,
        now_unix_secs,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    terminal_record.provider_id = Some("final-provider-id".to_string());
    terminal_record.provider_endpoint_id = Some("final-endpoint-id".to_string());
    terminal_record.provider_api_key_id = Some("final-key-id".to_string());
    terminal_record.target_model = None;
    let terminal = repository
        .upsert(terminal_record)
        .await
        .expect("terminal usage should persist");
    assert_eq!(terminal.provider_service_tier(), None);

    let stored = repository
        .find_by_request_id(&request_id)
        .await
        .expect("detail lookup should succeed")
        .expect("usage should exist");
    assert_eq!(
        stored.provider_request_body_state,
        Some(UsageBodyCaptureState::None)
    );
    assert_eq!(stored.provider_service_tier(), None);
    assert_eq!(stored.provider_actual_service_tier(), None);
    let stored_metadata = stored
        .request_metadata
        .as_ref()
        .and_then(serde_json::Value::as_object)
        .expect("terminal audit metadata should remain");
    assert_eq!(
        stored_metadata
            .get("trace_id")
            .and_then(serde_json::Value::as_str),
        Some("trace-a")
    );
    for stale_key in [
        "provider_actual_service_tier",
        "billing_snapshot",
        "settlement_snapshot",
        "billing_dimensions",
        "rate_multiplier",
        "input_price_per_1m",
        "output_price_per_1m",
        "candidate_id",
    ] {
        assert!(
            stored_metadata.get(stale_key).is_none(),
            "terminal metadata retained stale key {stale_key}"
        );
    }
    assert_eq!(stored.settlement_rate_multiplier(), None);
    assert_eq!(stored.settlement_input_price_per_1m(), None);
    assert_eq!(stored.settlement_output_price_per_1m(), None);

    let settlement_row = sqlx::query(
        "SELECT settlement_snapshot, billing_dimensions, CAST(rate_multiplier AS DOUBLE PRECISION) AS rate_multiplier, CAST(input_price_per_1m AS DOUBLE PRECISION) AS input_price_per_1m, CAST(output_price_per_1m AS DOUBLE PRECISION) AS output_price_per_1m FROM usage_facts JOIN usage_audit_payloads USING(created_at,request_id) WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("settlement snapshot row should be readable");
    assert!(settlement_row
        .try_get::<Option<serde_json::Value>, _>("settlement_snapshot")
        .expect("settlement snapshot should decode")
        .is_none());
    assert!(settlement_row
        .try_get::<Option<serde_json::Value>, _>("billing_dimensions")
        .expect("billing dimensions should decode")
        .is_none());
    assert!(settlement_row
        .try_get::<Option<f64>, _>("rate_multiplier")
        .expect("rate multiplier should decode")
        .is_none());
    assert!(settlement_row
        .try_get::<Option<f64>, _>("input_price_per_1m")
        .expect("input price should decode")
        .is_none());
    assert!(settlement_row
        .try_get::<Option<f64>, _>("output_price_per_1m")
        .expect("output price should decode")
        .is_none());

    let physical_metadata = sqlx::query_scalar::<_, Option<serde_json::Value>>(
        "SELECT request_metadata_ext AS request_metadata FROM usage_facts JOIN usage_audit_payloads USING (created_at,request_id) WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("physical metadata should be readable")
    .expect("clear tombstone should be stored");
    assert!(physical_metadata.get("provider_service_tier").is_none());

    let blobs:i64=sqlx::query_scalar("SELECT COUNT(*) FROM public.usage_body_blobs WHERE request_id=$1 AND body_field='provider_request_body'")
        .bind(&request_id).fetch_one(repository.pool()).await.unwrap();
    assert_eq!(blobs, 0);
    let physical_http = sqlx::query(
        "SELECT provider_request_body_ref, provider_request_body_state FROM usage_http_audits WHERE request_id = $1",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("HTTP audit row should be readable");
    assert!(physical_http
        .try_get::<Option<String>, _>("provider_request_body_ref")
        .expect("provider body ref should decode")
        .is_none());
    assert_eq!(
        physical_http
            .try_get::<Option<String>, _>("provider_request_body_state")
            .expect("provider body state should decode")
            .as_deref(),
        Some("none")
    );
    let physical_blob_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM usage_body_blobs WHERE request_id = $1 AND body_field = 'provider_request_body'",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("provider body blob count should be readable");
    assert_eq!(physical_blob_count, 0);

    // A late pending candidate must not resurrect the terminal capture, metadata, or detached
    // blob after the final state has been written.
    let mut late_record = fast_clear_usage_record(
        &request_id,
        "late-provider",
        now_unix_secs + 2,
        false,
        UsageBodyCaptureState::Inline,
        Some("priority"),
    );
    late_record.model = "late-model".to_string();
    late_record.target_model = Some("late-target".to_string());
    late_record.provider_id = Some("late-provider-id".to_string());
    late_record.provider_endpoint_id = Some("late-endpoint-id".to_string());
    late_record.provider_api_key_id = Some("late-key-id".to_string());
    late_record.endpoint_api_format = Some("late:format".to_string());
    late_record.candidate_id = Some("late-candidate".to_string());
    let late = repository
        .upsert(late_record)
        .await
        .expect("late pending usage should be accepted without regressing capture");
    assert_eq!(late.provider_service_tier(), None);
    assert_eq!(late.provider_name, provider_name);
    assert_eq!(late.model, "gpt-5");
    assert_eq!(late.target_model, None);
    assert_eq!(late.provider_id.as_deref(), Some("final-provider-id"));
    assert_eq!(
        late.provider_endpoint_id.as_deref(),
        Some("final-endpoint-id")
    );
    assert_eq!(late.provider_api_key_id.as_deref(), Some("final-key-id"));
    assert_eq!(late.endpoint_api_format.as_deref(), Some("openai:chat"));
    assert_eq!(late.candidate_id, None);
    let late_blob_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM usage_body_blobs WHERE request_id = $1 AND body_field = 'provider_request_body'",
    )
    .bind(&request_id)
    .fetch_one(repository.pool())
    .await
    .expect("late provider body blob count should be readable");
    assert_eq!(late_blob_count, 0);

    let list_item = repository
        .list_usage_audits(&UsageAuditListQuery {
            provider_name: Some(provider_name.clone()),
            limit: Some(10),
            newest_first: true,
            ..UsageAuditListQuery::default()
        })
        .await
        .expect("usage list should succeed")
        .into_iter()
        .find(|item| item.request_id == request_id)
        .expect("usage list should contain the test row");
    assert_eq!(list_item.provider_request_body_state, None);
    assert_eq!(list_item.provider_service_tier(), None);
    assert_eq!(list_item.target_model, None);
    assert_eq!(list_item.candidate_id, None);
    assert_eq!(list_item.candidate_index, None);
    assert_eq!(list_item.key_name, None);
    assert_eq!(list_item.planner_kind, None);
    assert_eq!(list_item.route_family, None);
    assert_eq!(list_item.route_kind, None);
    assert_eq!(list_item.execution_path, None);
    assert_eq!(list_item.local_execution_runtime_miss_reason, None);

    let recent_item = repository
        .list_recent_usage_audits(None, 20)
        .await
        .expect("recent usage list should succeed")
        .into_iter()
        .find(|item| item.request_id == request_id)
        .expect("recent usage list should contain the test row");
    assert_eq!(recent_item.provider_request_body_state, None);
    assert_eq!(recent_item.provider_service_tier(), None);

    sqlx::query("DELETE FROM usage_facts WHERE request_id = $1")
        .bind(&request_id)
        .execute(repository.pool())
        .await
        .expect("test usage should be removed");

    for (index, state, incoming_tier, expected_tier) in [
        ("disabled", UsageBodyCaptureState::Disabled, None, None),
        ("truncated", UsageBodyCaptureState::Truncated, None, None),
        (
            "unavailable",
            UsageBodyCaptureState::Unavailable,
            None,
            None,
        ),
        (
            "none-stale-metadata",
            UsageBodyCaptureState::None,
            Some("priority"),
            None,
        ),
        (
            "disabled-preserved",
            UsageBodyCaptureState::Disabled,
            Some("priority"),
            Some("priority"),
        ),
        (
            "truncated-preserved",
            UsageBodyCaptureState::Truncated,
            Some("priority"),
            Some("priority"),
        ),
    ] {
        let request_id = format!("req-fast-clear-{suffix}-{index}");
        let provider_name = format!("fast-clear-{suffix}-{index}");
        repository
            .upsert(fast_clear_usage_record(
                &request_id,
                &provider_name,
                now_unix_secs,
                false,
                UsageBodyCaptureState::Inline,
                Some("priority"),
            ))
            .await
            .expect("typed-state pending usage should persist");
        let terminal = repository
            .upsert(fast_clear_usage_record(
                &request_id,
                &provider_name,
                now_unix_secs + 1,
                true,
                state,
                incoming_tier,
            ))
            .await
            .expect("typed-state terminal usage should persist");
        assert_eq!(
            terminal.provider_service_tier().as_deref(),
            expected_tier,
            "state={state:?} should use only same-source metadata"
        );
        let list_item = repository
            .list_usage_audits(&UsageAuditListQuery {
                provider_name: Some(provider_name.clone()),
                limit: Some(10),
                newest_first: true,
                ..UsageAuditListQuery::default()
            })
            .await
            .expect("typed-state list should succeed")
            .into_iter()
            .find(|item| item.request_id == request_id)
            .expect("typed-state row should be listed");
        assert_eq!(list_item.provider_service_tier().as_deref(), expected_tier);
        sqlx::query("DELETE FROM usage_facts WHERE request_id = $1")
            .bind(&request_id)
            .execute(repository.pool())
            .await
            .expect("typed-state test usage should be removed");
    }
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and a populated PostgreSQL database"]
async fn live_dashboard_combined_summary_matches_separate_queries() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 4,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    let until = Utc::now().timestamp().max(0) as u64;
    let query = UsageDashboardSummaryQuery {
        created_from_unix_secs: until.saturating_sub(7 * 24 * 60 * 60),
        created_until_unix_secs: until,
        user_id: None,
    };

    let combined_started = std::time::Instant::now();
    let combined = repository
        .summarize_dashboard_stats(&query)
        .await
        .expect("combined dashboard summary should succeed");
    let combined_elapsed = combined_started.elapsed();
    let separate_started = std::time::Instant::now();
    let usage = repository
        .summarize_dashboard_usage(&query)
        .await
        .expect("standalone usage summary should succeed");
    let cost_savings = repository
        .summarize_usage_cost_savings(&UsageCostSavingsSummaryQuery {
            created_from_unix_secs: query.created_from_unix_secs,
            created_until_unix_secs: query.created_until_unix_secs,
            user_id: None,
            provider_name: None,
            model: None,
        })
        .await
        .expect("standalone cost-savings summary should succeed");
    let separate_elapsed = separate_started.elapsed();

    eprintln!("combined={combined_elapsed:?} separate={separate_elapsed:?}",);

    assert_eq!(combined.usage, usage);
    assert_eq!(
        combined.cost_savings.cache_read_tokens,
        cost_savings.cache_read_tokens
    );
    assert!(
        (combined.cost_savings.cache_read_cost_usd - cost_savings.cache_read_cost_usd).abs() < 1e-9
    );
    assert!(
        (combined.cost_savings.cache_creation_cost_usd - cost_savings.cache_creation_cost_usd)
            .abs()
            < 1e-9
    );
    assert!(
        (combined.cost_savings.estimated_full_cost_usd - cost_savings.estimated_full_cost_usd)
            .abs()
            < 1e-9
    );
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and a populated PostgreSQL database"]
async fn live_provider_performance_grouping_sets_matches_separate_queries() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 4,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    let until = Utc::now().timestamp().max(0) as u64;
    let query = UsageProviderPerformanceQuery {
        created_from_unix_secs: until.saturating_sub(24 * 60 * 60),
        created_until_unix_secs: until,
        granularity: UsageTimeSeriesGranularity::Hour,
        tz_offset_minutes: 480,
        limit: 8,
        provider_id: None,
        model: None,
        api_format: None,
        endpoint_kind: None,
        is_stream: None,
        has_format_conversion: None,
        slow_threshold_ms: 10_000,
        include_timeline: false,
    };

    let expected_summary = repository
        .summarize_usage_provider_performance_summary(&query)
        .await
        .expect("standalone provider summary should succeed");
    let (_, expected_providers) = repository
        .summarize_usage_provider_performance_groups(&query, false)
        .await
        .expect("standalone provider ranking should succeed");
    let actual = repository
        .summarize_usage_provider_performance(&query)
        .await
        .expect("combined provider performance should succeed");

    assert_eq!(actual.summary.request_count, expected_summary.request_count);
    assert_eq!(actual.summary.success_count, expected_summary.success_count);
    assert_eq!(
        actual.summary.p90_response_time_ms,
        expected_summary.p90_response_time_ms
    );
    assert_eq!(
        actual.summary.p99_response_time_ms,
        expected_summary.p99_response_time_ms
    );
    assert_eq!(
        actual.summary.p90_first_byte_time_ms,
        expected_summary.p90_first_byte_time_ms
    );
    assert_eq!(
        actual.summary.p99_first_byte_time_ms,
        expected_summary.p99_first_byte_time_ms
    );
    assert_eq!(
        actual.summary.tps_sample_count,
        expected_summary.tps_sample_count
    );
    assert_eq!(
        actual.summary.response_time_sample_count,
        expected_summary.response_time_sample_count
    );
    assert_eq!(
        actual.summary.first_byte_sample_count,
        expected_summary.first_byte_sample_count
    );
    assert_eq!(
        actual.summary.slow_request_count,
        expected_summary.slow_request_count
    );
    let assert_optional_f64_close = |actual_value: Option<f64>, expected_value: Option<f64>| match (
        actual_value,
        expected_value,
    ) {
        (Some(actual_value), Some(expected_value)) => {
            assert!((actual_value - expected_value).abs() < 1e-9)
        }
        (None, None) => {}
        values => panic!("average presence differs: {values:?}"),
    };
    for (actual_value, expected_value) in [
        (
            actual.summary.avg_output_tps,
            expected_summary.avg_output_tps,
        ),
        (
            actual.summary.avg_first_byte_time_ms,
            expected_summary.avg_first_byte_time_ms,
        ),
        (
            actual.summary.avg_response_time_ms,
            expected_summary.avg_response_time_ms,
        ),
    ] {
        assert_optional_f64_close(actual_value, expected_value);
    }

    assert_eq!(
        actual.providers.len(),
        expected_providers.len().min(query.limit)
    );
    for (actual_provider, expected_provider) in actual.providers.iter().zip(&expected_providers) {
        assert_eq!(actual_provider.provider_id, expected_provider.provider_id);
        assert_eq!(actual_provider.provider, expected_provider.provider);
        assert_eq!(
            actual_provider.request_count,
            expected_provider.request_count
        );
        assert_eq!(
            actual_provider.success_count,
            expected_provider.success_count
        );
        assert_eq!(
            actual_provider.output_tokens,
            expected_provider.output_tokens
        );
        assert_eq!(
            actual_provider.p90_response_time_ms,
            expected_provider.p90_response_time_ms
        );
        assert_eq!(
            actual_provider.p99_response_time_ms,
            expected_provider.p99_response_time_ms
        );
        assert_eq!(
            actual_provider.p90_first_byte_time_ms,
            expected_provider.p90_first_byte_time_ms
        );
        assert_eq!(
            actual_provider.p99_first_byte_time_ms,
            expected_provider.p99_first_byte_time_ms
        );
        assert_eq!(
            actual_provider.tps_sample_count,
            expected_provider.tps_sample_count
        );
        assert_eq!(
            actual_provider.response_time_sample_count,
            expected_provider.response_time_sample_count
        );
        assert_eq!(
            actual_provider.first_byte_sample_count,
            expected_provider.first_byte_sample_count
        );
        assert_eq!(
            actual_provider.slow_request_count,
            expected_provider.slow_request_count
        );
        for (actual_value, expected_value) in [
            (
                actual_provider.avg_output_tps,
                expected_provider.avg_output_tps,
            ),
            (
                actual_provider.avg_first_byte_time_ms,
                expected_provider.avg_first_byte_time_ms,
            ),
            (
                actual_provider.avg_response_time_ms,
                expected_provider.avg_response_time_ms,
            ),
        ] {
            assert_optional_f64_close(actual_value, expected_value);
        }
    }
    assert!(actual.timeline.is_empty());
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and PostgreSQL migrations"]
async fn live_dashboard_daily_breakdown_uses_canonical_covering_read_path() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 1,
        max_connections: 2,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    let until = Utc::now().timestamp().max(0) as u64;
    crate::run_migrations(repository.pool()).await.unwrap();
    let request_id = format!("daily-breakdown-{}", uuid::Uuid::new_v4().simple());
    let provider_name = format!("daily-provider-{}", uuid::Uuid::new_v4().simple());
    repository
        .upsert(fast_clear_usage_record(
            &request_id,
            &provider_name,
            until.saturating_sub(60),
            true,
            UsageBodyCaptureState::None,
            None,
        ))
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let rows = repository
        .list_dashboard_daily_breakdown(&UsageDashboardDailyBreakdownQuery {
            created_from_unix_secs: until.saturating_sub(7 * 24 * 60 * 60),
            created_until_unix_secs: until,
            tz_offset_minutes: 480,
            user_id: None,
        })
        .await
        .expect("daily breakdown should succeed");
    eprintln!(
        "daily_breakdown={:?} rows={}",
        started.elapsed(),
        rows.len()
    );
    let seeded = rows
        .iter()
        .find(|row| row.provider == provider_name)
        .unwrap();
    assert_eq!(seeded.requests, 1);
    assert_eq!(seeded.total_tokens, 2);
    sqlx::query("DELETE FROM usage_facts WHERE request_id = $1")
        .bind(&request_id)
        .execute(repository.pool())
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires AETHER_TEST_DATABASE_URL and a populated PostgreSQL database"]
async fn live_dashboard_admin_hot_path_uses_two_parallel_scans_instead_of_four_serial_scans() {
    let database_url = std::env::var("AETHER_TEST_DATABASE_URL")
        .expect("AETHER_TEST_DATABASE_URL must point at the test database");
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url,
        min_connections: 2,
        max_connections: 4,
        acquire_timeout_ms: 10_000,
        idle_timeout_ms: 30_000,
        max_lifetime_ms: 60_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");
    let repository =
        SqlxUsageReadRepository::new(factory.connect_lazy().expect("lazy pool should build"));
    let until = Utc::now().timestamp().max(0) as u64;
    let period = UsageDashboardSummaryQuery {
        created_from_unix_secs: until.saturating_sub(30 * 24 * 60 * 60),
        created_until_unix_secs: until,
        user_id: None,
    };
    let today = UsageDashboardSummaryQuery {
        created_from_unix_secs: until.saturating_sub(24 * 60 * 60),
        created_until_unix_secs: until,
        user_id: None,
    };

    let _ = tokio::join!(
        repository.summarize_dashboard_stats(&period),
        repository.summarize_dashboard_stats(&today),
    );
    let optimized_started = std::time::Instant::now();
    let (period_combined, today_combined) = tokio::join!(
        repository.summarize_dashboard_stats(&period),
        repository.summarize_dashboard_stats(&today),
    );
    let optimized_elapsed = optimized_started.elapsed();
    let period_combined = period_combined.expect("period combined summary should succeed");
    let today_combined = today_combined.expect("today combined summary should succeed");

    let legacy_started = std::time::Instant::now();
    let period_usage = repository
        .summarize_dashboard_usage(&period)
        .await
        .expect("period usage summary should succeed");
    let today_usage = repository
        .summarize_dashboard_usage(&today)
        .await
        .expect("today usage summary should succeed");
    let today_savings = repository
        .summarize_usage_cost_savings(&UsageCostSavingsSummaryQuery {
            created_from_unix_secs: today.created_from_unix_secs,
            created_until_unix_secs: today.created_until_unix_secs,
            user_id: None,
            provider_name: None,
            model: None,
        })
        .await
        .expect("today savings summary should succeed");
    let period_savings = repository
        .summarize_usage_cost_savings(&UsageCostSavingsSummaryQuery {
            created_from_unix_secs: period.created_from_unix_secs,
            created_until_unix_secs: period.created_until_unix_secs,
            user_id: None,
            provider_name: None,
            model: None,
        })
        .await
        .expect("period savings summary should succeed");
    let legacy_elapsed = legacy_started.elapsed();

    assert_eq!(period_combined.usage, period_usage);
    assert_eq!(today_combined.usage, today_usage);
    assert_eq!(
        period_combined.cost_savings.cache_read_tokens,
        period_savings.cache_read_tokens
    );
    assert_eq!(
        today_combined.cost_savings.cache_read_tokens,
        today_savings.cache_read_tokens
    );
    eprintln!("optimized={optimized_elapsed:?} legacy={legacy_elapsed:?}");
}

#[tokio::test]
async fn repository_constructs_from_lazy_pool() {
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url: "postgres://localhost/aether".to_string(),
        min_connections: 1,
        max_connections: 4,
        acquire_timeout_ms: 1_000,
        idle_timeout_ms: 5_000,
        max_lifetime_ms: 30_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");

    let pool = factory.connect_lazy().expect("pool should build");
    let repository = SqlxUsageReadRepository::new(pool);
    let _ = repository.pool();
    let _ = repository.transaction_runner();
}

#[test]
fn api_key_leaderboard_user_filter_keeps_aggregates_with_historical_identity_evidence() {
    let source = include_str!("mod.rs");
    let aggregate_path = source
        .split("async fn summarize_usage_leaderboard_from_daily_aggregates")
        .nth(1)
        .and_then(|tail| {
            tail.split("pub async fn summarize_usage_leaderboard")
                .next()
        })
        .expect("daily aggregate leaderboard path should be present");

    assert!(aggregate_path.contains("api_keys.user_id = "));
    assert!(aggregate_path.contains("api_keys.id IS NULL"));
    assert!(aggregate_path.contains("stats_daily_api_key.api_key_id IN ("));
    assert!(aggregate_path.contains("FROM public.usage_facts AS identity_usage"));
    assert!(aggregate_path.contains("identity_usage.user_id = "));
    assert!(aggregate_path.contains("GROUP BY identity_usage.api_key_id"));
}

#[tokio::test]
async fn validates_upsert_before_hitting_database() {
    let factory = PostgresPoolFactory::new(PostgresPoolConfig {
        database_url: "postgres://localhost/aether".to_string(),
        min_connections: 1,
        max_connections: 4,
        acquire_timeout_ms: 1_000,
        idle_timeout_ms: 5_000,
        max_lifetime_ms: 30_000,
        statement_cache_capacity: 64,
        require_ssl: false,
    })
    .expect("factory should build");

    let pool = factory.connect_lazy().expect("pool should build");
    let repository = SqlxUsageReadRepository::new(pool);
    let result = repository
        .upsert(UpsertUsageRecord {
            request_id: "".to_string(),
            user_id: None,
            api_key_id: None,
            username: None,
            api_key_name: None,
            provider_name: "openai".to_string(),
            model: "gpt-5".to_string(),
            target_model: None,
            provider_id: None,
            provider_endpoint_id: None,
            provider_api_key_id: None,
            request_type: Some("chat".to_string()),
            api_format: Some("openai:chat".to_string()),
            api_family: Some("openai".to_string()),
            endpoint_kind: Some("chat".to_string()),
            endpoint_api_format: Some("openai:chat".to_string()),
            provider_api_family: Some("openai".to_string()),
            provider_endpoint_kind: Some("chat".to_string()),
            has_format_conversion: Some(false),
            is_stream: Some(false),
            input_tokens: Some(10),
            output_tokens: Some(20),
            total_tokens: Some(30),
            cache_creation_input_tokens: None,
            cache_creation_ephemeral_5m_input_tokens: None,
            cache_creation_ephemeral_1h_input_tokens: None,
            cache_read_input_tokens: None,
            cache_creation_cost_usd: None,
            cache_read_cost_usd: None,
            output_price_per_1m: None,
            total_cost_usd: None,
            actual_total_cost_usd: None,
            status_code: Some(200),
            error_message: None,
            error_category: None,
            response_time_ms: Some(100),
            first_byte_time_ms: None,
            status: "completed".to_string(),
            billing_status: "pending".to_string(),
            request_headers: None,
            request_body: None,
            request_body_ref: None,
            provider_request_headers: None,
            provider_request_body: None,
            provider_request_body_ref: None,
            response_headers: None,
            response_body: None,
            response_body_ref: None,
            client_response_headers: None,
            client_response_body: None,
            client_response_body_ref: None,
            request_body_state: None,
            provider_request_body_state: None,
            response_body_state: None,
            client_response_body_state: None,
            candidate_id: None,
            candidate_index: None,
            key_name: None,
            planner_kind: None,
            route_family: None,
            route_kind: None,
            execution_path: None,
            local_execution_runtime_miss_reason: None,
            request_metadata: None,
            finalized_at_unix_secs: None,
            created_at_unix_ms: Some(100),
            updated_at_unix_secs: 101,
        })
        .await;

    assert!(result.is_err());
}

#[test]
fn dashboard_daily_aggregate_split_keeps_partial_days_raw() {
    let start_utc = Utc
        .with_ymd_and_hms(2026, 4, 20, 13, 15, 0)
        .single()
        .unwrap();
    let end_utc = Utc
        .with_ymd_and_hms(2026, 4, 23, 4, 45, 0)
        .single()
        .unwrap();
    let cutoff_utc = Utc.with_ymd_and_hms(2026, 4, 23, 0, 0, 0).single().unwrap();

    let split = split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc);

    assert_eq!(
        split,
        AggregateRangeSplit {
            raw_leading: Some((
                Utc.with_ymd_and_hms(2026, 4, 20, 13, 15, 0)
                    .single()
                    .unwrap(),
                Utc.with_ymd_and_hms(2026, 4, 21, 0, 0, 0).single().unwrap(),
            )),
            aggregate: Some((
                Utc.with_ymd_and_hms(2026, 4, 21, 0, 0, 0).single().unwrap(),
                Utc.with_ymd_and_hms(2026, 4, 23, 0, 0, 0).single().unwrap(),
            )),
            raw_trailing: Some((
                Utc.with_ymd_and_hms(2026, 4, 23, 0, 0, 0).single().unwrap(),
                Utc.with_ymd_and_hms(2026, 4, 23, 4, 45, 0)
                    .single()
                    .unwrap(),
            )),
        }
    );
}

#[test]
fn dashboard_hourly_aggregate_split_keeps_partial_hours_raw() {
    let start_utc = Utc
        .with_ymd_and_hms(2026, 4, 20, 10, 15, 0)
        .single()
        .unwrap();
    let end_utc = Utc
        .with_ymd_and_hms(2026, 4, 20, 15, 30, 0)
        .single()
        .unwrap();
    let cutoff_utc = Utc
        .with_ymd_and_hms(2026, 4, 20, 15, 0, 0)
        .single()
        .unwrap();

    let split = split_dashboard_hourly_aggregate_range(start_utc, end_utc, cutoff_utc);

    assert_eq!(
        split,
        AggregateRangeSplit {
            raw_leading: Some((
                Utc.with_ymd_and_hms(2026, 4, 20, 10, 15, 0)
                    .single()
                    .unwrap(),
                Utc.with_ymd_and_hms(2026, 4, 20, 11, 0, 0)
                    .single()
                    .unwrap(),
            )),
            aggregate: Some((
                Utc.with_ymd_and_hms(2026, 4, 20, 11, 0, 0)
                    .single()
                    .unwrap(),
                Utc.with_ymd_and_hms(2026, 4, 20, 15, 0, 0)
                    .single()
                    .unwrap(),
            )),
            raw_trailing: Some((
                Utc.with_ymd_and_hms(2026, 4, 20, 15, 0, 0)
                    .single()
                    .unwrap(),
                Utc.with_ymd_and_hms(2026, 4, 20, 15, 30, 0)
                    .single()
                    .unwrap(),
            )),
        }
    );
}

#[test]
fn usage_sql_does_not_require_updated_at_column() {
    assert!(!super::FIND_BY_REQUEST_ID_SQL.contains("COALESCE(updated_at, created_at)"));
    assert!(!super::LIST_USAGE_AUDITS_PREFIX.contains("COALESCE(updated_at, created_at)"));
    assert!(!super::UPSERT_SQL.contains("\n  updated_at\n"));
    assert!(!super::UPSERT_SQL.contains("updated_at = CASE"));
}

#[test]
fn usage_sql_preserves_nonzero_lifecycle_updated_revision() {
    for sql in [
        super::FIND_BY_REQUEST_ID_SQL,
        super::FIND_BY_ID_SQL,
        super::LIST_USAGE_AUDITS_PREFIX,
        super::LIST_RECENT_USAGE_AUDITS_PREFIX,
    ] {
        assert!(sql
            .contains("COALESCE(\n    NULLIF(\"usage\".updated_at_unix_secs, 0),\n    GREATEST("));
        assert!(
            !sql.contains("GREATEST(\n    COALESCE(NULLIF(\"usage\".updated_at_unix_secs, 0), 0),")
        );
    }
}

#[test]
fn usage_sql_summarizes_tokens_by_api_key_ids_in_database() {
    let sql = super::SUMMARIZE_TOTAL_TOKENS_BY_API_KEY_IDS_SQL;
    assert!(sql.contains("GROUP BY api_key_id"));
    assert!(sql.contains("ANY($1::TEXT[])"));
    assert!(sql.contains("GREATEST(COALESCE(total_tokens, 0), 0)"));
    assert!(sql.contains(")::BIGINT AS total_tokens"));
    assert!(!sql.contains("COALESCE(input_tokens, 0) + COALESCE(output_tokens, 0)"));

    let source = include_str!("mod.rs");
    let implementation = source
        .split("pub async fn summarize_total_tokens_by_api_key_ids")
        .nth(1)
        .and_then(|tail| {
            tail.split("pub async fn summarize_usage_totals_by_user_ids")
                .next()
        })
        .expect("API-key total-token summary implementation should be present");
    assert!(implementation.contains("SUM(GREATEST(COALESCE(total_tokens, 0), 0))"));
    assert!(implementation.contains(")::BIGINT AS total_tokens"));
    assert!(!implementation.contains("COALESCE(input_tokens, 0) + COALESCE(output_tokens, 0)"));
}

#[test]
fn usage_sql_summarizes_usage_by_provider_api_key_ids_in_database() {
    assert!(super::SUMMARIZE_USAGE_BY_PROVIDER_API_KEY_IDS_SQL.contains("FROM provider_api_keys"));
    assert!(super::SUMMARIZE_USAGE_BY_PROVIDER_API_KEY_IDS_SQL
        .contains("COALESCE(request_count, 0) > 0"));
    assert!(super::SUMMARIZE_USAGE_BY_PROVIDER_API_KEY_IDS_SQL.contains("ANY($1::TEXT[])"));
}

#[test]
fn usage_sql_rebuilds_provider_key_window_usage_into_status_snapshot() {
    assert!(super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL
        .contains("UPDATE provider_api_keys AS keys"));
    assert!(super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL
        .contains("usage_billing_facts"));
    assert!(super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL
        .contains("provider_type', ''))) = 'codex'"));
    assert!(
        super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL.contains("'{quota,windows}'")
    );
    assert!(super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL.contains("'{usage}'"));
    assert!(
        super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL.contains("WHEN '5h' THEN 300")
    );
    assert!(super::REBUILD_PROVIDER_API_KEY_CODEX_WINDOW_USAGE_STATS_SQL
        .contains("WHEN 'weekly' THEN 10080"));
}

#[test]
fn usage_sql_serializes_request_id_upserts_before_reading_previous_usage() {
    assert!(super::LOCK_USAGE_REQUEST_ID_SQL.contains("pg_advisory_xact_lock"));
    assert!(super::LOCK_USAGE_REQUEST_ID_SQL.contains("hashtext($1)::BIGINT"));
    assert!(include_str!("mod.rs")
        .contains("lock_usage_request_id_in_tx(tx, &usage.request_id).await?;"));
}

#[test]
fn usage_sql_moves_shared_counter_updates_behind_outbox() {
    let source = include_str!("mod.rs");
    assert!(super::INSERT_USAGE_COUNTER_DELTA_SQL.contains("usage_counter_deltas"));
    assert!(super::CLAIM_USAGE_COUNTER_DELTAS_SQL.contains("FOR UPDATE SKIP LOCKED"));
    assert!(super::MARK_USAGE_COUNTER_DELTAS_PROCESSED_SQL.contains("processed_at = NOW()"));
    assert!(super::TRY_LOCK_USAGE_COUNTER_FLUSH_SQL.contains("pg_try_advisory_xact_lock"));
    assert!(source.contains("enqueue_api_key_usage_delta_in_tx("));
    assert!(source.contains("enqueue_provider_api_key_usage_delta_in_tx("));
    assert!(source.contains("enqueue_model_usage_delta_in_tx("));
    assert!(source.contains("apply_provider_api_key_main_usage_delta_in_tx("));
    assert!(source.contains("USAGE_COUNTER_KIND_PROVIDER_MONTHLY"));
    assert!(source.contains("apply_provider_monthly_usage_delta_in_tx("));
}

#[test]
fn usage_sql_exposes_counter_outbox_health() {
    assert!(super::READ_USAGE_COUNTER_HEALTH_SQL.contains("pending_rows"));
    assert!(super::READ_USAGE_COUNTER_HEALTH_SQL.contains("oldest_pending_created_at_unix_secs"));
    assert!(super::READ_USAGE_COUNTER_HEALTH_SQL.contains("latest_processed_at_unix_secs"));
    assert!(super::READ_PENDING_USAGE_COUNTER_DELTAS_BY_KIND_SQL.contains("GROUP BY kind"));
}

#[test]
fn usage_counter_pending_health_does_not_scan_processed_history() {
    let sql = super::READ_USAGE_COUNTER_PENDING_HEALTH_SQL;
    assert!(sql.contains("COUNT(*)::BIGINT AS pending_rows"));
    assert!(sql.contains("MIN(created_at)"));
    assert!(sql.contains("WHERE processed_at IS NULL"));
    assert!(sql.contains("GROUP BY kind"));
    assert!(!sql.contains("processed_at IS NOT NULL"));
}

#[test]
fn usage_sql_rebuild_matches_online_api_key_usage_semantics() {
    let sql = normalize_newlines(super::REBUILD_API_KEY_USAGE_STATS_SQL);
    assert!(sql.contains("COUNT(*)::BIGINT"));
    assert!(sql.contains("GREATEST(\n        COALESCE(total_tokens, 0),"));
    assert!(!sql.contains("COALESCE(input_tokens, 0) + COALESCE(output_tokens, 0)"));
    assert!(sql.contains("AND BTRIM(api_key_id) <> ''"));
    assert!(sql.contains("AND status NOT IN ('pending', 'streaming')"));
}

#[test]
fn usage_sql_rebuild_matches_online_provider_key_usage_semantics() {
    let sql = normalize_newlines(super::REBUILD_PROVIDER_API_KEY_USAGE_STATS_SQL);
    assert!(sql.contains("COUNT(*)::BIGINT"));
    assert!(sql.contains("NULLIF(BTRIM(error_message), '') IS NULL"));
    assert!(sql.contains("GREATEST(\n          COALESCE(total_tokens, 0),"));
    assert!(!sql.contains("COALESCE(input_tokens, 0) + COALESCE(output_tokens, 0)"));
    assert!(sql.contains("AND BTRIM(provider_api_key_id) <> ''"));
    assert!(sql.contains("WHEN status NOT IN ('pending', 'streaming')"));
    assert!(sql.contains("WHEN status IN ('pending', 'streaming') THEN 0"));
}

#[test]
fn usage_sql_cache_affinity_interval_query_coalesces_nullable_model_values() {
    assert!(include_str!("mod.rs").contains("COALESCE(selected.model, '') AS model"));
}

#[test]
fn usage_sql_cache_affinity_interval_query_casts_interval_minutes_to_double_precision() {
    assert!(include_str!("mod.rs").contains("AS DOUBLE PRECISION) AS interval_minutes"));
}

#[test]
fn usage_sql_summarize_usage_audits_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_audits_from_daily_aggregates"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("cache_creation_ephemeral_5m_tokens"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_cache_hit_summary_supports_global_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_cache_hit_summary_from_daily_aggregates"));
    assert!(source.contains("summarize_usage_cache_hit_summary_from_hourly_aggregates"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_hourly"));
    assert!(
        source.contains("split_dashboard_hourly_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_cache_affinity_hit_summary_supports_global_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_cache_affinity_hit_summary_from_daily_aggregates"));
    assert!(source.contains("summarize_usage_cache_affinity_hit_summary_from_hourly_aggregates"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_hourly"));
    assert!(source.contains("completed_total_requests"));
    assert!(
        source.contains("split_dashboard_hourly_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_settled_cost_supports_user_and_global_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_settled_cost_from_daily_aggregates"));
    assert!(source.contains("summarize_usage_settled_cost_from_hourly_aggregates"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("FROM stats_hourly"));
    assert!(source.contains("FROM stats_hourly_user"));
    assert!(source.contains("settled_total_cost"));
    assert!(
        source.contains("split_dashboard_hourly_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_error_distribution_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_error_distribution_from_daily_aggregates"));
    assert!(source.contains("FROM stats_daily_error"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_performance_percentiles_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_performance_percentiles_from_daily_aggregates"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("p50_response_time_ms"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_cost_savings_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_cost_savings_from_daily_aggregates"));
    assert!(source.contains("FROM stats_daily_cost_savings"));
    assert!(source.contains("FROM stats_daily_cost_savings_model_provider"));
    assert!(source.contains("FROM stats_user_daily_cost_savings"));
    assert!(source.contains("FROM stats_user_daily_cost_savings_model_provider"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_time_series_supports_global_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_time_series_from_daily_aggregates"));
    assert!(source.contains("summarize_usage_time_series_from_hourly_aggregates"));
    assert!(source.contains("FROM stats_hourly"));
    assert!(
        source.contains("split_dashboard_hourly_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_summarize_usage_daily_heatmap_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_daily_heatmap_from_daily_aggregates"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("total_requests::BIGINT AS total_requests"));
    assert!(source.contains("total_cost::DOUBLE PRECISION AS total_cost"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_daily_cutoff_falls_back_to_imported_stats_daily() {
    let source = super::READ_STATS_DAILY_CUTOFF_SQL;
    assert!(source.contains("FROM stats_summary"));
    assert!(source.contains("SELECT MAX(date) + INTERVAL '24 hours'"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("FROM stats_daily_api_key"));
}

#[test]
fn usage_sql_dashboard_daily_breakdown_falls_back_to_daily_totals() {
    let source = include_str!("mod.rs");
    assert!(source.contains("list_dashboard_daily_breakdown_from_daily_totals"));
    assert!(source.contains("'aggregate'::TEXT AS model"));
    assert!(source.contains("FROM stats_daily"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("detailed_dates.contains(&item.date)"));
    assert!(source.contains("query.tz_offset_minutes != 0"));
    assert!(source.contains("return self.list_dashboard_daily_breakdown_raw(query).await;"));
    assert!(!source.contains("aggregate_dates.insert(item.date.clone())"));
}

#[test]
fn usage_sql_dashboard_daily_breakdown_keeps_all_local_day_model_provider_rows() {
    let source = include_str!("mod.rs");
    let raw_breakdown = source
        .split("async fn list_dashboard_daily_breakdown_raw")
        .nth(1)
        .and_then(|tail| {
            tail.split("pub async fn list_dashboard_daily_breakdown")
                .next()
        })
        .expect("raw daily breakdown function should be present");
    assert!(raw_breakdown.contains("GROUP BY date, \"usage\".model, \"usage\".provider_name"));
    assert!(raw_breakdown.contains("ORDER BY date ASC, total_cost_usd DESC"));
    assert!(raw_breakdown.contains("(\"usage\".created_at AT TIME ZONE 'UTC')"));
    assert!(raw_breakdown.contains("SUM(\"usage\".total_tokens)"));
    assert!(
        !raw_breakdown.contains("split_part(lower("),
        "raw daily breakdown should aggregate the canonical total_tokens projection"
    );
    assert!(!raw_breakdown.contains("date_trunc('day', \"usage\".created_at +"));
    assert!(!source.contains("if aggregate_dates.insert(item.date.clone())"));
}

#[test]
fn usage_sql_summarize_usage_leaderboard_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("summarize_usage_leaderboard_from_daily_aggregates"));
    assert!(source.contains("FROM stats_daily_model"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("FROM stats_daily_api_key"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_aggregate_reads_use_materialized_total_tokens_only_when_available() {
    fn select_projections_before_table<'a>(source: &'a str, table: &str) -> Vec<&'a str> {
        let marker = format!("FROM {table}\n");
        let mut remaining = source;
        let mut projections = Vec::new();
        while let Some((before_table, after_table)) = remaining.split_once(marker.as_str()) {
            projections.push(
                before_table
                    .rsplit_once("SELECT")
                    .map(|(_, projection)| projection)
                    .unwrap_or_else(|| panic!("SELECT projection for {table} should be present")),
            );
            remaining = after_table;
        }
        projections
    }

    let source = normalize_newlines(include_str!("mod.rs"));
    let breakdown = source
        .split("async fn summarize_usage_breakdown_from_daily_aggregates")
        .nth(1)
        .and_then(|tail| tail.split("async fn summarize_usage_breakdown_raw").next())
        .expect("daily aggregate usage breakdown query should be present");
    for table in [
        "stats_user_daily_model",
        "stats_user_daily_provider",
        "stats_user_daily_api_format",
    ] {
        assert!(breakdown.contains(table));
    }
    assert!(breakdown.contains("COALESCE(SUM(total_tokens), 0)::BIGINT AS total_tokens"));
    assert!(!breakdown.contains(
        "SUM(effective_input_tokens + output_tokens + cache_creation_tokens + cache_read_tokens)"
    ));

    let leaderboard = source
        .split("async fn summarize_usage_leaderboard_from_daily_aggregates")
        .nth(1)
        .and_then(|tail| {
            tail.split("pub async fn summarize_usage_leaderboard")
                .next()
        })
        .expect("daily aggregate usage leaderboard queries should be present");
    for (table, expected_queries) in [
        ("stats_user_daily_provider", 1),
        ("stats_user_daily_model", 2),
    ] {
        let projections = select_projections_before_table(leaderboard, table);
        assert_eq!(
            projections.len(),
            expected_queries,
            "unexpected {table} query count"
        );
        assert!(projections.iter().all(|projection| projection
            .contains("COALESCE(SUM(total_tokens), 0)::BIGINT AS total_tokens")));
    }

    for (table, component_expression) in [
        (
            "stats_user_daily",
            "SUM(effective_input_tokens + output_tokens + cache_creation_tokens + cache_read_tokens)",
        ),
        (
            "stats_daily_model",
            "SUM(input_tokens + output_tokens + cache_creation_tokens + cache_read_tokens)",
        ),
        ("stats_daily_api_key", "stats_daily_api_key.input_tokens"),
    ] {
        let projections = select_projections_before_table(leaderboard, table);
        assert_eq!(projections.len(), 1, "unexpected {table} query count");
        assert!(projections[0].contains(component_expression));
        assert!(!projections[0].contains("SUM(total_tokens)"));
    }
}

#[test]
fn usage_sql_aggregate_reads_project_billed_cost_next_to_standard_price() {
    let source = normalize_newlines(include_str!("mod.rs"));

    // Raw fact reads feeding the time series, leaderboard and daily breakdown
    // decoders must expose the billed amount without dropping the standard price.
    for (start, end, label) in [
        (
            "async fn summarize_usage_time_series_raw",
            "async fn summarize_usage_time_series_from_daily_aggregates",
            "time series raw",
        ),
        (
            "async fn summarize_usage_leaderboard_raw",
            "async fn summarize_usage_leaderboard_from_daily_aggregates",
            "usage leaderboard raw",
        ),
        (
            "async fn list_dashboard_daily_breakdown_raw",
            "pub async fn list_dashboard_daily_breakdown",
            "daily breakdown raw",
        ),
    ] {
        let body = source
            .split(start)
            .nth(1)
            .and_then(|tail| tail.split(end).next())
            .unwrap_or_else(|| panic!("{label} query should be present"));
        assert!(
            body.contains("AS total_cost_usd"),
            "{label} should still project the standard price"
        );
        assert!(
            body.contains("AS actual_total_cost_usd"),
            "{label} should project the billed amount"
        );
    }

    // Rollup reads take the billed mirror from the aggregate tables rather than
    // re-deriving it from `usage_billing_facts`.
    assert!(source.contains(
        "COALESCE(SUM(actual_total_cost), 0)::DOUBLE PRECISION AS actual_total_cost_usd"
    ));
    assert!(source.contains("CAST(actual_total_cost AS DOUBLE PRECISION) AS actual_total_cost_usd"));
    assert!(source.contains(
        "COALESCE(SUM(CAST(actual_total_cost AS DOUBLE PRECISION)), 0) AS actual_total_cost_usd"
    ));
    assert!(source.contains(
        "CAST(COALESCE(SUM(actual_total_cost), 0) AS DOUBLE PRECISION) AS actual_total_cost_usd"
    ));
    assert!(source.contains(
        "CAST(COALESCE(SUM(stats_daily_api_key.actual_total_cost), 0) AS DOUBLE PRECISION)"
    ));
}

#[test]
fn usage_sql_aggregate_usage_audits_supports_daily_model_and_provider_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("aggregate_usage_audits_from_daily_aggregates"));
    assert!(source.contains("stats_user_daily_model"));
    assert!(source.contains("stats_user_daily_provider"));
    assert!(source.contains("stats_user_daily_api_format"));
    assert!(source.contains("absorb_usage_audit_aggregation_rows"));
    assert!(
        source.contains("split_dashboard_daily_aggregate_range(start_utc, end_utc, cutoff_utc)")
    );
}

#[test]
fn usage_sql_provider_aggregation_excludes_unknown_provider_labels() {
    let source = normalize_newlines(include_str!("mod.rs"));
    assert!(source.contains("const USAGE_PROVIDER_IDENTITY_FILTER_SQL"));
    assert!(source.contains("const USAGE_PROVIDER_IDENTITY_SOURCE_SQL"));
    assert!(source.contains(r#"BTRIM(COALESCE("usage".provider_id, '')) <> ''"#));
    assert!(source.contains(r#"BTRIM(COALESCE("usage".provider_name, '')) <> ''"#));
    assert!(source.contains("LEFT JOIN providers AS provider_by_id"));
    assert!(source.contains("provider_by_id.id = BTRIM(\"usage\".provider_id)"));
    assert!(source.contains("COALESCE(\n      provider_by_id.id,\n      CASE"));
    assert!(
        source.contains(
            "ELSE BTRIM(\"usage\".provider_id)\n      END,\n      CASE\n        WHEN BTRIM(COALESCE(\"usage\".provider_name, ''))"
        )
    );
    assert!(source.contains("COALESCE(\n      provider_by_id.name,"));
    assert!(!source.contains("provider_by_name.name = BTRIM(\"usage\".provider_name)"));
    assert!(source.contains("secondary_name_expr: USAGE_PROVIDER_IDENTITY_SOURCE_SQL"));
    assert!(source
        .contains("COUNT(*) FILTER (WHERE secondary_name = 'provider_id') > 0 THEN 'provider_id'"));
    assert!(source
        .contains("UsageAuditAggregationGroupBy::User | UsageAuditAggregationGroupBy::Provider"));
    assert!(source.contains(r#"raw_group_columns: "provider_id, provider_name""#));
    let (raw, resolved) = source
        .split_once("GROUP BY {raw_group_columns}")
        .expect("raw grouping must precede provider resolution");
    let raw = raw.rsplit("WITH raw_groups").next().unwrap();
    assert!(raw.contains("FROM usage_billing_facts"));
    assert!(!raw.contains("{provider_identity_join}"));
    assert!(resolved.contains("FROM raw_groups AS \"usage\"\n{provider_identity_join}"));
    assert!(source.contains("SUM(response_time_sum_ms)::DOUBLE PRECISION / SUM(request_count)"));
    assert!(source.contains("exclude_reserved_provider_labels"));
    assert!(source.contains(
        r#"lower(BTRIM(COALESCE(provider_name, ''))) NOT IN ('unknown', 'unknow', 'pending')"#
    ));
    assert!(source.contains("MAX(display_name)"));
    assert!(!source.contains("COALESCE(MAX(NULLIF(display_name, 'Unknown')), 'Unknown')"));
}

#[tokio::test]
#[ignore = "requires an isolated PostgreSQL 16 database in AETHER_TEST_DATABASE_URL"]
async fn live_usage_cards_and_interval_timeline_preserve_query_semantics() {
    let pool = stage_c_postgres_16_pool().await;
    let repo = SqlxUsageReadRepository::new(pool.clone());
    let start = Utc
        .with_ymd_and_hms(2026, 12, 1, 0, 0, 0)
        .unwrap()
        .timestamp() as u64;
    let day = 86_400;
    sqlx::raw_sql(
        r#"
INSERT INTO providers (id, name) VALUES ('perf-provider', 'z-Renamed');
INSERT INTO users (id, username, email_verified) VALUES ('perf-user', 'Timeline User', false);
INSERT INTO usage (
    id, request_id, user_id, provider_id, provider_name, model, api_format, status,
    status_code, response_time_ms, output_tokens, total_cost_usd, created_at
)
SELECT id, id, user_id, provider_id, provider_name, 'perf-model', api_format, status,
       status_code, response_time_ms, offset_minutes, offset_minutes * 0.5,
       '2026-12-01 00:00:00+00'::timestamptz + offset_minutes * interval '1 minute'
FROM (VALUES
    ('perf-1', 'perf-user', 'perf-provider', 'old', NULL, 'completed', 200, 90, 1),
    ('perf-2', 'perf-user', 'perf-provider', 'old', 'unknown', 'completed', 429, NULL, 2),
    ('perf-3', 'perf-user', ' perf-provider ', 'Unknown', NULL, 'completed', 200, 30, 3),
    ('perf-4', NULL, NULL, 'perf-provider', 'unknown', 'completed', 200, 40, 4),
    ('perf-5', NULL, NULL, ' Pending ', NULL, 'completed', 200, 99, 5),
    ('perf-6', 'perf-user', NULL, 'other', NULL, 'streaming', 200, 99, 6),
    ('perf-7', 'perf-user', NULL, 'other', 'other:chat', 'completed', 200, 80, 1441),
    ('perf-8', 'perf-user', NULL, 'other', 'other:chat', 'completed', 200, 100, 1442),
    ('perf-9', 'perf-user', NULL, 'other', 'other:chat', 'completed', 200, 100, 2881),
    ('perf-10', 'perf-user', NULL, 'other', 'other:chat', 'completed', 200, 100, 4321),
    ('perf-11', 'perf-user', NULL, 'other', 'other:chat', 'completed', 200, 100, 5761),
    ('perf-12', 'perf-user', NULL, 'other', 'other:chat', 'completed', 200, 100, 7201)
) AS fixture(id, user_id, provider_id, provider_name, api_format, status,
             status_code, response_time_ms, offset_minutes);
"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    project_legacy_usage_fixtures(&pool).await;

    let cards = UsageAuditAggregationQuery {
        created_from_unix_secs: start,
        created_until_unix_secs: start + day,
        group_by: UsageAuditAggregationGroupBy::Provider,
        limit: 10,
        exclude_reserved_provider_labels: true,
    };
    let rows = repo.aggregate_usage_audits(&cards).await.unwrap();
    assert_eq!(rows.len(), 1);
    let provider = &rows[0];
    assert_eq!(provider.group_key, "perf-provider");
    assert_eq!(provider.display_name.as_deref(), Some("z-Renamed"));
    assert_eq!(provider.secondary_name.as_deref(), Some("provider_id"));
    assert_eq!(provider.request_count, 4);
    assert_eq!(provider.output_tokens, 10);
    assert_eq!(provider.total_cost_usd, 5.0);
    assert_eq!(provider.success_count, Some(3));
    assert_eq!(provider.avg_response_time_ms, Some(40.0));

    for group_by in [
        UsageAuditAggregationGroupBy::ApiFormat,
        UsageAuditAggregationGroupBy::Model,
        UsageAuditAggregationGroupBy::User,
    ] {
        let rows = repo
            .aggregate_usage_audits(&UsageAuditAggregationQuery { group_by, ..cards })
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        if group_by == UsageAuditAggregationGroupBy::ApiFormat {
            assert_eq!(rows[0].group_key, "unknown");
            assert_eq!(rows[0].avg_response_time_ms, Some(40.0));
        }
        assert_eq!(
            rows[0].request_count,
            if group_by == UsageAuditAggregationGroupBy::User {
                3
            } else {
                4
            }
        );
    }

    let mut timeline = UsageCacheAffinityIntervalQuery {
        created_from_unix_secs: start,
        created_until_unix_secs: start + 30 * day,
        max_points: Some(2),
        ..Default::default()
    };
    let sampled = repo
        .list_usage_cache_affinity_intervals(&timeline)
        .await
        .unwrap();
    assert_eq!(
        sampled
            .iter()
            .map(|row| row.created_at_unix_secs)
            .collect::<Vec<_>>(),
        [start + 120, start + day + 120]
    );
    assert!(
        sampled
            .iter()
            .all(|row| row.interval_minutes == 1.0
                && row.username.as_deref() == Some("Timeline User"))
    );

    timeline.max_points = None;
    let full = repo
        .list_usage_cache_affinity_intervals(&timeline)
        .await
        .unwrap();
    assert_eq!(full.len(), 8);
    assert_eq!(full[2].interval_minutes, 1438.0);
    timeline.max_points = Some(100);
    assert_eq!(
        repo.list_usage_cache_affinity_intervals(&timeline)
            .await
            .unwrap(),
        full
    );
    timeline.user_id = Some("perf-user".to_string());
    timeline.max_points = Some(3);
    assert_eq!(
        repo.list_usage_cache_affinity_intervals(&timeline)
            .await
            .unwrap(),
        full[..3]
    );
    timeline.user_id = None;
    timeline.max_points = Some(2);
    timeline.created_until_unix_secs = start + day;
    assert_eq!(
        repo.list_usage_cache_affinity_intervals(&timeline)
            .await
            .unwrap(),
        full[..2]
    );
    timeline.max_points = Some(0);
    assert!(repo
        .list_usage_cache_affinity_intervals(&timeline)
        .await
        .unwrap()
        .is_empty());
}

#[test]
fn usage_sql_summarize_total_tokens_by_api_key_ids_supports_daily_aggregates() {
    let source = include_str!("mod.rs");
    assert!(source.contains("FROM stats_daily_api_key"));
    assert!(source.contains("read_stats_daily_cutoff_date().await?"));
}

#[test]
fn dashboard_aggregate_schema_mismatch_detector_matches_legacy_schema_failures() {
    assert!(super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: error occurred while decoding column \"cutoff_date\": \
         mismatched types; Rust type `chrono::DateTime<Utc>` (as SQL type `TIMESTAMPTZ`) \
         is not compatible with SQL type `INT8`"
    ));
    assert!(super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: db error: ERROR: relation \"stats_daily_model_provider\" does not exist"
    ));
    assert!(super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: db error: ERROR: relation \"stats_hourly_model_provider\" does not exist"
    ));
    assert!(super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: db error: ERROR: relation \"stats_hourly_user_model_provider\" does not exist"
    ));
    assert!(super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: db error: ERROR: column \"dashboard_breakdown_aggregated_at\" does not exist"
    ));
    assert!(super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: db error: ERROR: column \"effective_input_tokens\" does not exist"
    ));
    assert!(!super::dashboard_aggregate_schema_mismatch_message(
        "postgres error: db error: ERROR: permission denied for relation stats_daily"
    ));
}

#[test]
fn split_dashboard_hourly_breakdown_range_handles_full_partial_and_unbackfilled_coverage() {
    let ts = |day, hour, min| Utc.with_ymd_and_hms(2026, 12, day, hour, min, 0).unwrap();

    // Full coverage for completed hours + trailing current in-progress hour.
    let full = super::split_dashboard_hourly_breakdown_range(
        ts(1, 16, 0),
        ts(3, 16, 0),
        super::StatsHourlyDashboardBreakdownCoverage {
            hourly_cutoff_utc: Some(ts(3, 5, 0)),
            latest_missing_hour_in_range: None,
            has_any_breakdown_hour: true,
        },
    );
    assert_eq!(full.raw_leading, None);
    assert_eq!(full.aggregate, Some((ts(1, 16, 0), ts(3, 5, 0))));
    assert_eq!(full.raw_trailing, Some((ts(3, 5, 0), ts(3, 16, 0))));

    // Partial newest-first backfill: hours up to Dec 2 19:00 are missing, Dec 2 20:00..Dec 3 05:00 are ready.
    let partial = super::split_dashboard_hourly_breakdown_range(
        ts(1, 16, 0),
        ts(3, 16, 0),
        super::StatsHourlyDashboardBreakdownCoverage {
            hourly_cutoff_utc: Some(ts(3, 5, 0)),
            latest_missing_hour_in_range: Some(ts(2, 19, 0)),
            has_any_breakdown_hour: true,
        },
    );
    assert_eq!(partial.raw_leading, Some((ts(1, 16, 0), ts(2, 20, 0))));
    assert_eq!(partial.aggregate, Some((ts(2, 20, 0), ts(3, 5, 0))));
    assert_eq!(partial.raw_trailing, Some((ts(3, 5, 0), ts(3, 16, 0))));

    // No completed breakdown hours yet -> fall back to a single raw range.
    let unbackfilled = super::split_dashboard_hourly_breakdown_range(
        ts(1, 16, 0),
        ts(3, 16, 0),
        super::StatsHourlyDashboardBreakdownCoverage {
            hourly_cutoff_utc: Some(ts(3, 5, 0)),
            latest_missing_hour_in_range: Some(ts(3, 4, 0)),
            has_any_breakdown_hour: false,
        },
    );
    assert_eq!(unbackfilled.raw_leading, Some((ts(1, 16, 0), ts(3, 16, 0))));
    assert_eq!(unbackfilled.aggregate, None);
    assert_eq!(unbackfilled.raw_trailing, None);

    // Non-hour-aligned start/end splits cleanly without gaps or overlap.
    let unaligned = super::split_dashboard_hourly_breakdown_range(
        ts(1, 16, 30),
        ts(2, 18, 15),
        super::StatsHourlyDashboardBreakdownCoverage {
            hourly_cutoff_utc: Some(ts(3, 5, 0)),
            latest_missing_hour_in_range: None,
            has_any_breakdown_hour: true,
        },
    );
    assert_eq!(unaligned.raw_leading, Some((ts(1, 16, 30), ts(1, 17, 0))));
    assert_eq!(unaligned.aggregate, Some((ts(1, 17, 0), ts(2, 18, 0))));
    assert_eq!(unaligned.raw_trailing, Some((ts(2, 18, 0), ts(2, 18, 15))));

    // Empty range produces no sub-ranges.
    let empty = super::split_dashboard_hourly_breakdown_range(
        ts(2, 0, 0),
        ts(2, 0, 0),
        super::StatsHourlyDashboardBreakdownCoverage {
            hourly_cutoff_utc: Some(ts(3, 5, 0)),
            latest_missing_hour_in_range: None,
            has_any_breakdown_hour: true,
        },
    );
    assert_eq!(empty, super::AggregateRangeSplit::default());
}

#[test]
fn finalize_dashboard_daily_breakdown_rows_merges_split_day_rows_and_sorts() {
    let rows = super::finalize_dashboard_daily_breakdown_rows(vec![
        super::StoredUsageDashboardDailyBreakdownRow {
            date: "2026-12-03".to_string(),
            model: "claude-sonnet-4-6".to_string(),
            provider: "anthropic".to_string(),
            requests: 100,
            total_tokens: 50_000,
            total_cost_usd: 1.5,
            actual_total_cost_usd: 1.2,
            response_time_sum_ms: 12_000.0,
            response_time_samples: 95,
        },
        super::StoredUsageDashboardDailyBreakdownRow {
            date: "2026-12-03".to_string(),
            model: "gpt-5.4".to_string(),
            provider: "openai".to_string(),
            requests: 10,
            total_tokens: 8_000,
            total_cost_usd: 2.0,
            actual_total_cost_usd: 1.8,
            response_time_sum_ms: 4_000.0,
            response_time_samples: 10,
        },
        super::StoredUsageDashboardDailyBreakdownRow {
            date: "2026-12-03".to_string(),
            model: "claude-sonnet-4-6".to_string(),
            provider: "anthropic".to_string(),
            requests: 25,
            total_tokens: 15_000,
            total_cost_usd: 1.0,
            actual_total_cost_usd: 0.8,
            response_time_sum_ms: 3_000.0,
            response_time_samples: 25,
        },
    ]);

    assert_eq!(rows.len(), 2);
    // After merging, claude-sonnet-4-6 has total_cost_usd = 2.5 > gpt-5.4's 2.0, so it sorts first.
    assert_eq!(rows[0].model, "claude-sonnet-4-6");
    assert_eq!(rows[0].requests, 125);
    assert_eq!(rows[0].total_tokens, 65_000);
    assert!((rows[0].total_cost_usd - 2.5).abs() < 1e-9);
    assert!((rows[0].actual_total_cost_usd - 2.0).abs() < 1e-9);
    assert!((rows[0].response_time_sum_ms - 15_000.0).abs() < 1e-9);
    assert_eq!(rows[0].response_time_samples, 120);
    assert_eq!(rows[1].model, "gpt-5.4");
}

#[test]
fn usage_sql_dashboard_daily_breakdown_uses_hourly_aggregates_for_whole_hour_non_utc_offsets() {
    let source = include_str!("mod.rs");
    assert!(source.contains("query.tz_offset_minutes % 60 != 0"));
    assert!(source.contains("list_dashboard_daily_breakdown_via_hourly_aggregates"));
    assert!(source.contains("list_dashboard_daily_breakdown_from_hourly_aggregates"));
    assert!(source.contains("FROM stats_hourly_model_provider"));
    assert!(source.contains("FROM stats_hourly_user_model_provider"));
    assert!(source.contains("dashboard_breakdown_aggregated_at"));
    assert!(source.contains(
        "date_trunc('day', (hour_utc AT TIME ZONE 'UTC') + ($1::integer * INTERVAL '1 minute'))"
    ));
}

#[test]
fn dashboard_aggregate_reads_fallback_to_raw_on_schema_mismatch() {
    let source = include_str!("mod.rs");
    assert!(source.contains("dashboard_should_fallback_to_raw_on_aggregate_error"));
    assert!(
        source.contains("Err(err) if dashboard_should_fallback_to_raw_on_aggregate_error(&err)")
    );
    assert!(source.contains("return self.list_dashboard_daily_breakdown_raw(query).await;"));
}

#[test]
fn usage_sql_summarize_usage_totals_by_user_ids_supports_user_summary_aggregates() {
    let source = super::SUMMARIZE_USAGE_TOTALS_BY_USER_IDS_SQL;
    assert!(source.contains("FROM stats_user_summary"));
    assert!(source.contains("all_time_input_tokens"));
    assert!(source.contains("FROM stats_user_daily"));
    assert!(source.contains("date < (SELECT cutoff_date FROM daily_cutoff)"));
    assert!(source.contains("SELECT user_id::TEXT FROM summary_totals"));
}

#[test]
fn usage_sql_raw_aggregates_use_canonical_billing_facts() {
    let source = include_str!("mod.rs");
    assert!(source.contains("FROM usage_billing_facts AS \"usage\""));
    assert!(
        super::REBUILD_API_KEY_USAGE_STATS_SQL.contains("FROM usage_billing_facts AS \"usage\"")
    );
    assert!(super::REBUILD_PROVIDER_API_KEY_USAGE_STATS_SQL
        .contains("FROM usage_billing_facts AS \"usage\""));
    assert!(super::SUMMARIZE_TOTAL_TOKENS_BY_API_KEY_IDS_SQL
        .contains("FROM usage_billing_facts AS \"usage\""));
    assert!(super::SUMMARIZE_USAGE_TOTALS_BY_USER_IDS_SQL
        .contains("FROM usage_billing_facts AS \"usage\""));
    assert!(!source.contains("apply_provider_api_key_codex_window_usage_delta_in_tx"));
}

#[test]
fn usage_sql_raw_token_aggregates_do_not_renormalize_canonical_billing_facts() {
    let source = include_str!("mod.rs");
    for (start, end, label) in [
        (
            "async fn summarize_usage_audits_raw",
            "pub async fn summarize_usage_audits",
            "usage audit summary",
        ),
        (
            "async fn summarize_usage_cache_affinity_hit_summary_raw",
            "async fn summarize_usage_cache_affinity_hit_summary_from_daily_aggregates",
            "cache affinity",
        ),
        (
            "async fn summarize_usage_breakdown_raw",
            "pub async fn summarize_usage_breakdown",
            "usage breakdown",
        ),
        (
            "async fn summarize_usage_leaderboard_raw",
            "async fn summarize_usage_leaderboard_from_daily_aggregates",
            "usage leaderboard",
        ),
        (
            "async fn aggregate_usage_audits_raw",
            "pub async fn aggregate_usage_audits",
            "usage audit aggregation",
        ),
        (
            "async fn summarize_usage_daily_heatmap_raw_from_range",
            "async fn summarize_usage_daily_heatmap_from_daily_aggregates",
            "usage daily heatmap",
        ),
    ] {
        let body = source
            .split(start)
            .nth(1)
            .and_then(|tail| tail.split(end).next())
            .unwrap_or_else(|| panic!("{label} raw query should be present"));
        assert!(body.contains("FROM usage_billing_facts"));
        assert!(
            !body.contains("split_part(lower("),
            "{label} must not normalize canonical billing facts by API format"
        );
        assert!(
            !body.contains("input_tokens - cache_"),
            "{label} must not subtract cache tokens from canonical input tokens"
        );
    }

    let cache_affinity = source
        .split("async fn summarize_usage_cache_affinity_hit_summary_raw")
        .nth(1)
        .and_then(|tail| {
            tail.split("async fn summarize_usage_cache_affinity_hit_summary_from_daily_aggregates")
                .next()
        })
        .expect("cache affinity raw query should be present");
    assert!(cache_affinity.contains("\"usage\".input_tokens"));
    assert!(!cache_affinity.contains("\"usage\".effective_input_tokens"));
    assert!(cache_affinity.contains("\"usage\".total_input_context"));

    let audit_summary = source
        .split("async fn summarize_usage_audits_raw")
        .nth(1)
        .and_then(|tail| tail.split("pub async fn summarize_usage_audits").next())
        .expect("usage audit summary raw query should be present");
    assert!(audit_summary.contains("SUM(GREATEST(COALESCE(\"usage\".cache_creation_input_tokens"));
    assert!(!audit_summary.contains("WHEN COALESCE(\"usage\".cache_creation_input_tokens, 0) = 0"));

    for (start, end, label) in [
        (
            "async fn summarize_usage_breakdown_raw",
            "pub async fn summarize_usage_breakdown",
            "usage breakdown",
        ),
        (
            "async fn aggregate_usage_audits_raw",
            "pub async fn aggregate_usage_audits",
            "usage audit aggregation",
        ),
    ] {
        let body = source
            .split(start)
            .nth(1)
            .and_then(|tail| tail.split(end).next())
            .unwrap_or_else(|| panic!("{label} raw query should be present"));
        assert!(body.contains("\"usage\".effective_input_tokens"));
        assert!(body.contains("\"usage\".total_input_context"));
    }

    let leaderboard = source
        .split("async fn summarize_usage_leaderboard_raw")
        .nth(1)
        .and_then(|tail| {
            tail.split("async fn summarize_usage_leaderboard_from_daily_aggregates")
                .next()
        })
        .expect("usage leaderboard raw query should be present");
    assert!(leaderboard.contains("SUM(GREATEST(COALESCE(\"usage\".total_tokens"));

    let daily_heatmap = source
        .split("async fn summarize_usage_daily_heatmap_raw_from_range")
        .nth(1)
        .and_then(|tail| {
            tail.split("async fn summarize_usage_daily_heatmap_from_daily_aggregates")
                .next()
        })
        .expect("usage daily heatmap raw query should be present");
    assert!(daily_heatmap.contains("SUM(GREATEST(COALESCE(\"usage\".total_tokens"));
    assert!(!daily_heatmap.contains("\"usage\".input_tokens + \"usage\".output_tokens"));
}

#[test]
fn usage_sql_canonical_openai_cache_case_preserves_effective_and_total_tokens() {
    let upstream_input_tokens = 166_103_i64;
    let effective_input_tokens = 1_495_i64;
    let cache_creation_tokens = 0_i64;
    let cache_read_tokens = 164_608_i64;
    let output_tokens = 94_i64;
    let total_input_context = 166_103_i64;
    let total_tokens = 166_197_i64;

    assert_eq!(
        effective_input_tokens + cache_creation_tokens + cache_read_tokens,
        total_input_context
    );
    assert_eq!(total_input_context, upstream_input_tokens);
    assert_eq!(
        effective_input_tokens + cache_creation_tokens + cache_read_tokens + output_tokens,
        total_tokens
    );

    let source = include_str!("mod.rs");
    assert!(source.contains("\"usage\".effective_input_tokens"));
    assert!(source.contains("\"usage\".total_input_context"));
    assert!(!source.contains("split_part(lower("));

    let aggregate_audit_summary = source
        .split("async fn summarize_usage_audits_from_daily_aggregates")
        .nth(1)
        .and_then(|tail| tail.split("async fn summarize_usage_audits_raw").next())
        .expect("daily aggregate usage audit summary should be present");
    assert_eq!(
        aggregate_audit_summary
            .matches("WHEN effective_input_tokens = 0 AND total_input_context = 0")
            .count(),
        2
    );
    assert_eq!(
        aggregate_audit_summary
            .matches("+ output_tokens + cache_creation_tokens + cache_read_tokens")
            .count(),
        2
    );
    assert!(!aggregate_audit_summary.contains("SUM(input_tokens + output_tokens)"));

    let raw_audit_summary = source
        .split("async fn summarize_usage_audits_raw")
        .nth(1)
        .and_then(|tail| tail.split("pub async fn summarize_usage_audits").next())
        .expect("raw usage audit summary should be present");
    assert!(raw_audit_summary.contains("SUM(GREATEST(COALESCE(\"usage\".total_tokens, 0), 0))"));
}

#[test]
fn usage_openai_total_input_context_includes_cache_creation_tokens() {
    let effective_input_tokens =
        usage_effective_input_tokens(Some(1_000), Some(100), Some(400), "openai");
    assert_eq!(effective_input_tokens, Some(500));
    assert_eq!(
        usage_total_input_context(
            Some(1_000),
            effective_input_tokens,
            Some(100),
            Some(400),
            "openai",
        ),
        Some(1_000)
    );
}

#[test]
fn dashboard_covering_index_keeps_canonical_billing_reads_heap_light() {
    let migration = include_str!(
        "../../migrations/20260715130000_add_usage_settlement_dashboard_covering_index.sql"
    );
    assert!(migration.starts_with("-- no-transaction"));
    assert!(migration.contains("CREATE INDEX CONCURRENTLY IF NOT EXISTS"));
    assert!(migration.contains("idx_usage_settlement_dashboard_cover"));
    for column in [
        "billing_input_tokens",
        "billing_effective_input_tokens",
        "billing_output_tokens",
        "billing_cache_creation_tokens",
        "billing_cache_read_tokens",
        "billing_total_input_context",
        "billing_cache_creation_cost_usd",
        "billing_cache_read_cost_usd",
        "billing_total_cost_usd",
        "billing_actual_total_cost_usd",
        "input_price_per_1m",
    ] {
        assert!(
            migration.contains(column),
            "missing covering column {column}"
        );
    }
}

#[test]
fn stale_pending_cleanup_index_matches_the_batch_filter_and_order() {
    let migration = include_str!("../../migrations/20261207000000_expand_usage_storage.sql");
    assert!(migration.contains("usage_facts_pending_idx"));
    assert!(migration.contains("ON public.usage_facts (created_at, request_id)"));

    let active_predicate = "status IN ('pending', 'streaming')";
    assert!(migration.contains(active_predicate));
    assert!(SELECT_STALE_PENDING_USAGE_BATCH_SQL.contains(active_predicate));
    assert!(SELECT_STALE_PENDING_USAGE_BATCH_SQL
        .contains("ORDER BY usage.created_at ASC, usage.request_id ASC"));
}

#[test]
fn dashboard_combined_summary_scans_each_raw_window_once() {
    let source = include_str!("mod.rs");
    let combined = source
        .split("async fn summarize_dashboard_stats_raw")
        .nth(1)
        .and_then(|tail| tail.split("async fn summarize_dashboard_usage_raw").next())
        .expect("combined raw summary function should be present");
    assert_eq!(combined.matches("FROM usage_billing_facts").count(), 1);
    assert!(combined.contains("dashboard_eligible"));
    assert!(combined.contains("savings_estimated_full_cost_usd"));
    assert!(combined.contains("FILTER (WHERE \"usage\".dashboard_eligible)"));
    for canonical_column in [
        "effective_input_tokens",
        "total_tokens",
        "cache_creation_input_tokens",
        "total_input_context",
    ] {
        assert!(
            combined.contains(&format!("SUM(\"usage\".{canonical_column})")),
            "dashboard summary should aggregate the canonical {canonical_column} projection"
        );
    }
    assert!(
        !combined.contains("split_part(lower("),
        "dashboard summary should not recompute canonical token fields for every row"
    );
}

#[test]
fn usage_sql_provider_performance_reads_upstream_stream_from_billing_facts() {
    let source = include_str!("mod.rs");
    assert!(source.contains("\"usage\".upstream_is_stream"));
    assert!(
        !source.contains("usage_base.request_metadata->>'upstream_is_stream'"),
        "provider performance queries should not rejoin public.usage to resolve upstream stream mode"
    );
    assert!(
        !source.contains("LEFT JOIN public.usage AS usage_base"),
        "provider performance queries should stay on usage_billing_facts to avoid an extra usage scan"
    );
}

#[test]
fn usage_provider_performance_combines_summary_and_ranking_without_timeline() {
    let source = include_str!("mod.rs");
    let grouped_query = source
        .split("async fn summarize_usage_provider_performance_groups(")
        .nth(1)
        .and_then(|tail| {
            tail.split("async fn summarize_usage_provider_performance_timeline")
                .next()
        })
        .expect("provider performance grouped query should be present");
    let implementation = source
        .split("pub async fn summarize_usage_provider_performance(")
        .nth(1)
        .and_then(|tail| {
            tail.split("async fn summarize_usage_cost_savings_raw_from_range")
                .next()
        })
        .expect("provider performance implementation should be present");

    assert_eq!(grouped_query.matches("FROM usage_billing_facts").count(), 1);
    assert!(grouped_query.contains("GROUP BY GROUPING SETS ((provider_id), ())"));
    assert!(grouped_query.contains("GROUPING(provider_id)::INTEGER AS is_summary"));
    assert!(implementation.contains("if !query.include_timeline"));
    assert!(implementation.contains("summarize_usage_provider_performance_groups(query, true)"));
    assert!(implementation.contains("summary: summary.unwrap_or_default()"));
    assert!(implementation.contains("timeline: Vec::new()"));
}

#[test]
fn usage_provider_performance_parallelizes_timeline_query_chains() {
    let source = include_str!("mod.rs");
    let implementation = source
        .split("pub async fn summarize_usage_provider_performance(")
        .nth(1)
        .and_then(|tail| {
            tail.split("async fn summarize_usage_cost_savings_raw_from_range")
                .next()
        })
        .expect("provider performance implementation should be present");

    assert!(implementation.contains("let summary_future ="));
    assert!(implementation.contains("let providers_and_timeline_future = async"));
    assert!(implementation.contains("try_join(summary_future, providers_and_timeline_future)"));
    assert!(implementation.contains("let timeline = if query.include_timeline"));
    assert!(
        implementation
            .find("summarize_usage_provider_performance_groups(query, false)")
            .expect("provider ranking query should be present")
            < implementation
                .find("summarize_usage_provider_performance_timeline")
                .expect("provider timeline query should be present"),
        "timeline must keep running after provider ranking supplies its provider IDs"
    );
}

#[test]
fn usage_billing_facts_projects_upstream_stream_mode() {
    let migration = include_str!(
        "../../migrations/20260505130000_project_upstream_stream_in_usage_billing_facts.sql"
    );

    assert!(migration.contains("AS upstream_is_stream"));
    assert!(migration.contains("COALESCE(usage_rows.upstream_is_stream"));
    assert!(migration.contains("COALESCE(usage_rows.is_stream, FALSE)"));
    assert!(migration.contains("ADD COLUMN IF NOT EXISTS upstream_is_stream boolean"));
    assert!(
        !migration.contains("request_metadata->>'upstream_is_stream'"),
        "migration should avoid backfilling historical usage rows from request metadata"
    );
}

#[test]
fn usage_billing_facts_total_tokens_uses_canonical_effective_input() {
    let migration =
        include_str!("../../migrations/20260716000000_fix_usage_billing_facts_total_tokens.sql");
    let bootstrap =
        include_str!("../../../../runtime/schema/bootstrap/postgres/100_usage_capture.sql");

    for sql in [migration, bootstrap] {
        assert!(sql.contains("WHEN settlement.billing_effective_input_tokens IS NOT NULL"));
        assert!(sql.contains("GREATEST(settlement.billing_effective_input_tokens, 0)"));
        assert!(sql.contains("WHEN settlement.billing_total_input_context IS NOT NULL"));
        assert!(sql.contains("NULLIF(GREATEST(COALESCE(usage_rows.total_tokens, 0), 0), 0)"));
        assert!(!sql.contains("THEN COALESCE(settlement.billing_input_tokens, 0)"));
    }
}

#[test]
fn usage_sql_reads_http_audits_for_single_record_fetches() {
    assert!(super::FIND_BY_REQUEST_ID_SQL.contains("LEFT JOIN usage_http_audits"));
    assert!(super::FIND_BY_ID_SQL.contains("LEFT JOIN usage_http_audits"));
    assert!(super::FIND_BY_REQUEST_ID_SQL.contains("http_request_body_ref"));
    assert!(super::FIND_BY_ID_SQL.contains("http_client_response_body_ref"));
}

#[test]
fn usage_sql_single_record_fetches_preserve_full_request_metadata() {
    for sql in [
        super::FIND_BY_REQUEST_ID_SQL,
        super::FIND_BY_ID_SQL,
        super::LIST_BY_IDS_SQL,
    ] {
        assert!(sql.contains("public.usage_request_keys AS k"));
        assert!(sql.contains("LEFT JOIN public.usage_audit_payloads AS audit"));
        assert!(sql.contains(
            r#"audit.created_at = "usage".created_at AND audit.request_id = "usage".request_id"#
        ));
        assert!(sql.contains("audit.request_metadata_ext"));
        assert!(sql.contains("audit.settlement_snapshot"));
        assert!(sql.contains("audit.billing_dimensions AS settlement_billing_dimensions"));
        assert!(sql.contains("audit.wallet_balance_before"));
        assert!(sql.contains("settlement_price_per_request"));
        assert!(sql.contains("LEFT JOIN usage_routing_snapshots"));
        assert!(sql.contains("routing_candidate_id"));
        assert!(sql.contains("routing_local_execution_runtime_miss_reason"));
    }
    assert!(super::FIND_BY_REQUEST_ID_SQL.contains("WHERE k.request_id = $1"));
    assert!(super::FIND_BY_ID_SQL.contains("WHERE k.id = $1"));
    assert!(super::LIST_BY_IDS_SQL.contains("WHERE k.id = requested.id"));
}

#[test]
fn usage_sql_omits_legacy_inline_body_columns() {
    for sql in [
        super::FIND_BY_ID_SQL,
        super::FIND_BY_REQUEST_ID_SQL,
        super::LIST_USAGE_AUDITS_PREFIX,
        super::LIST_RECENT_USAGE_AUDITS_PREFIX,
    ] {
        for body in [
            "request_body",
            "provider_request_body",
            "response_body",
            "client_response_body",
        ] {
            assert!(!sql.contains(&format!("NULL::json AS {body},")));
            assert!(!sql.contains(&format!("NULL::bytea AS {body}_compressed")));
        }
    }
}

#[test]
fn usage_sql_lists_project_metadata_from_fact_columns_only() {
    for sql in [
        super::LIST_USAGE_AUDITS_PREFIX,
        super::LIST_RECENT_USAGE_AUDITS_PREFIX,
    ] {
        assert!(sql.contains(r#"FROM public.usage_facts AS "usage""#));
        assert!(!sql.contains("usage_audit_payloads"));
        assert!(!sql.contains("usage_settlement_snapshots"));
        assert!(!sql.contains(r#""usage".request_metadata"#));
        assert!(sql.contains("NULL::json AS request_headers"));
        assert!(sql.contains("usage_routing_snapshots.candidate_index"));
        assert!(sql.contains(r#""usage".client_family"#));
        assert!(sql.contains(r#""usage".total_tokens::integer AS total_tokens"#));
        assert!(
            sql.contains(r#""usage".output_price_per_1m::double precision AS output_price_per_1m"#)
        );
        for key in [
            "client_ip",
            "request_path",
            "requested_reasoning_effort",
            "provider_reasoning_effort",
            "provider_service_tier",
            "provider_actual_service_tier",
            "client_requested_stream",
            "websocket_mode",
            "websocket_transport",
            "usage_available",
            "usage_pricing_available",
        ] {
            assert!(sql.contains(&format!(r#"'{key}', "usage".{key}"#)));
        }
    }
}

#[test]
fn usage_sql_admin_record_filters_are_pushed_into_postgres_queries() {
    let source = include_str!("mod.rs");
    assert!(source.contains("push_postgres_usage_client_family_filter"));
    assert!(source.contains(r#"LOWER(\"usage\".client_family) = "#));
    assert!(source.contains("exclude_unknown_model_or_provider"));
    assert!(source.contains("NOT IN ('unknown', 'unknow')"));
    assert_eq!(
        source
            .matches("push_postgres_usage_websocket_filter(")
            .count(),
        5,
        "the WebSocket filter must cover list/count and keyword list/count"
    );
}

#[test]
fn usage_sql_websocket_filter_compares_materialized_boolean() {
    let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM usage_facts");
    let mut has_where = false;
    push_postgres_usage_websocket_filter(&mut builder, &mut has_where, Some(true));

    assert!(has_where);
    assert!(builder
        .sql()
        .contains(r#"COALESCE("usage".websocket_mode, FALSE) = $1"#));
}

#[test]
fn usage_sql_keyword_search_error_filter_keeps_where_state_before_keywords() {
    let source = include_str!("mod.rs");
    let function = source
        .split("pub async fn list_usage_audits_by_keyword_search")
        .nth(1)
        .and_then(|tail| tail.split("pub async fn count_usage_audits").next())
        .expect("keyword search function should be present");
    let error_filter = function
        .split("if query.error_only")
        .nth(1)
        .and_then(|tail| tail.split("for (index, keyword)").next())
        .expect("error filter should precede keyword loop");

    assert!(error_filter.contains("has_where = true;"));
}

#[test]
fn usage_writes_use_exact_partition_keys_and_authoritative_prices() {
    for sql in [
        super::UPSERT_SQL,
        super::UPSERT_FIRST_BYTE_SQL,
        super::INSERT_PENDING_USAGE_SQL,
    ] {
        assert!(sql.contains("JOIN public.usage_request_keys"));
        assert!(sql.contains("ON CONFLICT (created_at,request_id)"));
        assert!(sql.contains("INSERT INTO public.usage_audit_payloads"));
        assert!(sql.contains("INSERT INTO public.usage_facts"));
        assert!(sql.contains("cache_creation_price_per_1m"));
        assert!(!sql.contains("usage_settlement_snapshots"));
    }
}

#[test]
fn usage_sql_upsert_recovers_missing_provider_links_after_billing_finalizes() {
    for assignment in [
        "provider_id = CASE WHEN (\"usage\".billing_status = 'pending' AND $2) OR (\"usage\".billing_status <> 'pending' AND \"usage\".provider_id IS NULL AND (\"usage\".provider_endpoint_id IS NULL OR \"usage\".provider_endpoint_id = EXCLUDED.provider_endpoint_id) AND (\"usage\".provider_api_key_id IS NULL OR \"usage\".provider_api_key_id = EXCLUDED.provider_api_key_id)) THEN COALESCE(EXCLUDED.provider_id, \"usage\".provider_id) ELSE \"usage\".provider_id END",
        "provider_endpoint_id = CASE WHEN (\"usage\".billing_status = 'pending' AND $2) OR (\"usage\".billing_status <> 'pending' AND \"usage\".provider_endpoint_id IS NULL AND (\"usage\".provider_id IS NULL OR \"usage\".provider_id = EXCLUDED.provider_id) AND (\"usage\".provider_api_key_id IS NULL OR \"usage\".provider_api_key_id = EXCLUDED.provider_api_key_id)) THEN COALESCE(EXCLUDED.provider_endpoint_id, \"usage\".provider_endpoint_id) ELSE \"usage\".provider_endpoint_id END",
        "provider_api_key_id = CASE WHEN (\"usage\".billing_status = 'pending' AND $2) OR (\"usage\".billing_status <> 'pending' AND \"usage\".provider_api_key_id IS NULL AND (\"usage\".provider_id IS NULL OR \"usage\".provider_id = EXCLUDED.provider_id) AND (\"usage\".provider_endpoint_id IS NULL OR \"usage\".provider_endpoint_id = EXCLUDED.provider_endpoint_id)) THEN COALESCE(EXCLUDED.provider_api_key_id, \"usage\".provider_api_key_id) ELSE \"usage\".provider_api_key_id END",
    ] {
        assert!(
            super::UPSERT_SQL.contains(assignment),
            "missing provider link recovery assignment: {assignment}"
        );
    }
}

#[test]
fn usage_sql_capture_guard_covers_bodies_metadata_and_http_ref_tombstones() {
    assert!(super::UPSERT_SQL.contains("WHEN $3 THEN EXCLUDED.request_metadata_ext"));
    for assignment in [
        "WHEN EXCLUDED.request_body_state = 'none' THEN NULL",
        "WHEN EXCLUDED.provider_request_body_state = 'none' THEN NULL",
        "WHEN EXCLUDED.response_body_state = 'none' THEN NULL",
        "WHEN EXCLUDED.client_response_body_state = 'none' THEN NULL",
    ] {
        assert!(
            super::UPSERT_USAGE_HTTP_AUDIT_SQL.contains(assignment),
            "missing HTTP ref tombstone: {assignment}"
        );
    }
    let source = include_str!("mod.rs");
    assert!(source.contains("capture_update_allowed"));
    assert!(source.contains("if capture_update_allowed {"));
}

#[test]
fn usage_sql_terminal_snapshots_replace_sparse_routing_and_settlement_facts() {
    assert!(super::UPSERT_SQL.contains(
        "target_model = CASE WHEN \"usage\".billing_status = 'pending' AND $2 THEN CASE WHEN EXCLUDED.status IN ('completed', 'failed', 'cancelled') THEN EXCLUDED.target_model"
    ));
    let routing = super::UPSERT_USAGE_ROUTING_SNAPSHOT_SQL;
    assert!(routing.contains("candidate_id = CASE WHEN $14 THEN EXCLUDED.candidate_id"));
    assert!(
        routing.contains("selected_provider_id = CASE WHEN $14 THEN EXCLUDED.selected_provider_id")
    );
    let settlement = super::UPSERT_SQL;
    assert!(
        settlement.contains("settlement_snapshot = CASE WHEN $5 THEN EXCLUDED.settlement_snapshot")
    );
    assert!(
        settlement.contains("billing_dimensions = CASE WHEN $5 THEN EXCLUDED.billing_dimensions")
    );
    assert!(settlement.contains("rate_multiplier = CASE WHEN $5 THEN EXCLUDED.rate_multiplier"));
    assert!(include_str!("mod.rs").contains(".bind(replace_existing)"));
}

#[test]
fn usage_sql_clears_stale_failure_fields_for_non_failed_status_updates() {
    assert!(super::UPSERT_SQL.contains(
            "WHEN EXCLUDED.status IN ('pending', 'streaming', 'completed', 'cancelled') AND EXCLUDED.status_code IS NULL THEN NULL"
        ));
    assert!(super::UPSERT_SQL.contains(
            "WHEN EXCLUDED.status IN ('pending', 'streaming', 'completed', 'cancelled') THEN EXCLUDED.error_message"
        ));
    assert!(super::UPSERT_SQL.contains(
            "WHEN EXCLUDED.status IN ('pending', 'streaming', 'completed', 'cancelled') THEN EXCLUDED.error_category"
        ));
}

#[test]
fn stale_cleanup_failed_candidate_sql_orders_by_effective_timestamp() {
    let sql = super::SELECT_LATEST_FAILED_CANDIDATE_FOR_STALE_REQUESTS_SQL;
    assert!(sql.contains("COALESCE(finished_at, started_at, created_at) DESC"));
    assert!(!sql.contains("error_message"));
    assert!(!sql.contains("finished_at DESC NULLS LAST"));
    assert!(!sql.contains("started_at DESC NULLS LAST"));
}

#[test]
fn usage_sql_does_not_allow_streaming_to_regress_back_to_pending() {
    assert!(super::UPSERT_SQL.contains(
            "WHEN \"usage\".status = 'streaming' AND EXCLUDED.status = 'pending' THEN \"usage\".status_code"
        ));
    assert!(super::UPSERT_SQL.contains(
            "WHEN \"usage\".status = 'streaming' AND EXCLUDED.status = 'streaming' AND EXCLUDED.status_code IS NULL THEN \"usage\".status_code"
        ));
    assert!(super::UPSERT_SQL.contains(
            "WHEN \"usage\".status = 'streaming' AND EXCLUDED.status = 'pending' THEN \"usage\".error_message"
        ));
    assert!(super::UPSERT_SQL.contains(
        "WHEN \"usage\".status = 'streaming' AND EXCLUDED.status = 'pending' THEN \"usage\".status"
    ));
}

#[test]
fn first_byte_upsert_sql_is_single_row_guarded_and_preserves_existing_metadata() {
    let sql = normalize_newlines(super::UPSERT_FIRST_BYTE_SQL);
    let revision_guard = r#"AND EXCLUDED.updated_at_unix_secs >= COALESCE(
    NULLIF("usage".updated_at_unix_secs, 0),
    CAST(EXTRACT(EPOCH FROM "usage".created_at) AS BIGINT)
  )"#;
    assert_eq!(sql.matches("INSERT INTO").count(), 2);
    assert!(!sql.contains("usage_http_audits"));
    assert!(!sql.contains("usage_routing_snapshots"));
    assert!(!sql.contains("usage_settlement_snapshots"));
    assert!(!sql.contains("usage_counter_deltas"));
    assert!(sql.contains("'streaming'"));
    assert!(sql.contains("'pending'"));
    assert!(sql.contains("WHERE \"usage\".billing_status = 'pending'"));
    assert!(sql.contains("\"usage\".status IN ('pending', 'streaming')"));
    assert!(sql.contains("\"usage\".finalized_at IS NULL"));
    assert!(sql.contains(revision_guard));
    assert!(sql.contains("metadata->>\x27upstream_is_stream\x27"));
    assert!(sql.contains("\"usage\".upstream_is_stream"));

    let update_clause = sql
        .split_once("DO UPDATE SET")
        .map(|(_, update)| update)
        .expect("first-byte SQL should have an update clause");
    assert!(
        update_clause.contains("COALESCE(a.request_metadata_ext, EXCLUDED.request_metadata_ext)")
    );
    assert!(update_clause.contains(
        "WHEN \"usage\".first_byte_time_ms IS NOT NULL AND \"usage\".first_byte_time_ms <> 0"
    ));
    assert!(sql.contains("RETURNING request_id, provider_api_key_id"));
}

#[test]
fn first_byte_batch_partition_preserves_duplicate_input_order_and_fields() {
    let mut first_a = first_byte_usage_record(
        "req-first-byte-partition-a",
        "provider-first-byte-partition",
        100,
        Some(json!({"sequence": "a-first"})),
    );
    first_a.first_byte_time_ms = Some(30);
    first_a.response_time_ms = Some(31);

    let mut unique = first_byte_usage_record(
        "req-first-byte-partition-unique",
        "provider-first-byte-partition",
        101,
        Some(json!({"sequence": "unique"})),
    );
    unique.first_byte_time_ms = Some(40);
    unique.response_time_ms = Some(41);

    let mut replay_a = first_a.clone();
    replay_a.first_byte_time_ms = Some(7);
    replay_a.response_time_ms = Some(99);
    replay_a.request_metadata = Some(json!({"sequence": "a-replay"}));

    let mut first_c = first_byte_usage_record(
        "req-first-byte-partition-c",
        "provider-first-byte-partition",
        102,
        Some(json!({"sequence": "c-first"})),
    );
    first_c.first_byte_time_ms = Some(50);
    first_c.response_time_ms = Some(51);
    let mut replay_c = first_c.clone();
    replay_c.first_byte_time_ms = Some(5);
    replay_c.response_time_ms = Some(52);
    replay_c.request_metadata = Some(json!({"sequence": "c-replay"}));

    let (batch, fallback) =
        super::partition_first_byte_usages(vec![first_a, unique, replay_a, first_c, replay_c])
            .expect("valid first-byte rows should partition");

    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].usage.request_id, "req-first-byte-partition-unique");
    assert_eq!(batch[0].usage.first_byte_time_ms, Some(40));
    assert_eq!(batch[0].usage.response_time_ms, Some(41));
    let duplicate_fields = fallback
        .iter()
        .map(|(sequence, usage)| {
            (
                *sequence,
                usage.request_id.as_str(),
                usage.first_byte_time_ms,
                usage.response_time_ms,
                usage.request_metadata.clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        duplicate_fields,
        vec![
            (
                0,
                "req-first-byte-partition-a",
                Some(30),
                Some(31),
                Some(json!({"sequence": "a-first"})),
            ),
            (
                2,
                "req-first-byte-partition-a",
                Some(7),
                Some(99),
                Some(json!({"sequence": "a-replay"})),
            ),
            (
                3,
                "req-first-byte-partition-c",
                Some(50),
                Some(51),
                Some(json!({"sequence": "c-first"})),
            ),
            (
                4,
                "req-first-byte-partition-c",
                Some(5),
                Some(52),
                Some(json!({"sequence": "c-replay"})),
            ),
        ]
    );
}

#[test]
fn first_byte_provider_counter_transitions_cover_key_changes_and_same_key_noops() {
    let usage = |request_id: &str, key_id: Option<&str>, created_at_unix_secs: u64| {
        super::InsertedPendingUsage {
            request_id: request_id.to_string(),
            provider_api_key_id: key_id.map(ToOwned::to_owned),
            created_at: Utc.timestamp_opt(created_at_unix_secs as i64, 0).unwrap(),
            created_at_unix_secs,
        }
    };

    let missing_after = usage("req-missing", Some("key-new"), 10);
    let missing = super::first_byte_provider_contribution_transitions(None, &missing_after);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].key_id, "key-new");
    assert_eq!(missing[0].delta.request_count, 1);
    assert_eq!(missing[0].delta.candidate_last_used_at_unix_secs, Some(10));
    assert_eq!(missing[0].delta.usage_created_at_unix_secs, Some(10));

    let no_key_before = usage("req-no-key", None, 11);
    let no_key_after = usage("req-no-key", Some("key-added"), 11);
    let no_key =
        super::first_byte_provider_contribution_transitions(Some(&no_key_before), &no_key_after);
    assert_eq!(no_key.len(), 1);
    assert_eq!(no_key[0].key_id, "key-added");
    assert_eq!(no_key[0].delta.request_count, 1);

    let changed_before = usage("req-changed", Some("key-a"), 12);
    let changed_after = usage("req-changed", Some("key-b"), 12);
    let changed =
        super::first_byte_provider_contribution_transitions(Some(&changed_before), &changed_after);
    assert_eq!(changed.len(), 2);
    assert_eq!(changed[0].key_id, "key-a");
    assert_eq!(changed[0].delta.request_count, -1);
    assert_eq!(changed[0].delta.removed_last_used_at_unix_secs, Some(12));
    assert_eq!(changed[1].key_id, "key-b");
    assert_eq!(changed[1].delta.request_count, 1);
    assert_eq!(changed[1].delta.candidate_last_used_at_unix_secs, Some(12));

    let same_before = usage("req-same", Some("key-same"), 13);
    let same_after = usage("req-same", Some("key-same"), 13);
    assert!(
        super::first_byte_provider_contribution_transitions(Some(&same_before), &same_after,)
            .is_empty()
    );

    let newer_after = usage("req-same", Some("key-same"), 14);
    let newer =
        super::first_byte_provider_contribution_transitions(Some(&same_before), &newer_after);
    assert_eq!(newer.len(), 1);
    assert_eq!(newer[0].key_id, "key-same");
    assert_eq!(newer[0].delta.request_count, 0);
    assert_eq!(newer[0].delta.candidate_last_used_at_unix_secs, Some(14));
}

#[test]
fn first_byte_provider_counter_batch_prepares_all_columns_before_query_building() {
    let input = super::UsageCounterDeltaInsert {
        request_id: "  req-counter-prepared  ",
        kind: "provider_api_key",
        target_id: "  key-counter-prepared  ",
        target_tunnel_generation: None,
        request_count_delta: 1,
        total_requests_delta: 2,
        success_count_delta: 3,
        error_count_delta: 4,
        dns_failures_delta: 5,
        stream_errors_delta: 6,
        total_tokens_delta: 7,
        total_cost_usd_delta: f64::NAN,
        total_response_time_ms_delta: 8,
        last_used_at_unix_secs: Some(9),
        last_used_ip: Some("  127.0.0.1  "),
        candidate_last_used_at_unix_secs: Some(10),
        removed_last_used_at_unix_secs: Some(11),
        usage_created_at_unix_secs: Some(12),
    };
    let prepared = super::prepare_usage_counter_delta_insert(input)
        .expect("counter row should prepare")
        .expect("non-empty counter row should remain");

    assert!(!prepared.id.is_empty());
    assert_eq!(prepared.request_id, "req-counter-prepared");
    assert_eq!(prepared.kind, "provider_api_key");
    assert_eq!(prepared.target_id, "key-counter-prepared");
    assert_eq!(prepared.request_count_delta, 1);
    assert_eq!(prepared.total_requests_delta, 2);
    assert_eq!(prepared.success_count_delta, 3);
    assert_eq!(prepared.error_count_delta, 4);
    assert_eq!(prepared.dns_failures_delta, 5);
    assert_eq!(prepared.stream_errors_delta, 6);
    assert_eq!(prepared.total_tokens_delta, 7);
    assert_eq!(prepared.total_cost_usd_delta, 0.0);
    assert_eq!(prepared.total_response_time_ms_delta, 8);
    assert_eq!(prepared.last_used_at_unix_secs, Some(9));
    assert_eq!(prepared.last_used_ip.as_deref(), Some("127.0.0.1"));
    assert_eq!(prepared.candidate_last_used_at_unix_secs, Some(10));
    assert_eq!(prepared.removed_last_used_at_unix_secs, Some(11));
    assert_eq!(prepared.usage_created_at_unix_secs, Some(12));
    const { assert!(super::USAGE_COUNTER_DELTA_INSERT_BATCH_SIZE >= 1_024) };
    assert!(
        super::USAGE_COUNTER_DELTA_INSERT_BATCH_SIZE
            * super::USAGE_COUNTER_DELTA_INSERT_BINDS_PER_ROW
            <= u16::MAX as usize
    );
    assert!(
        (super::USAGE_COUNTER_DELTA_INSERT_BATCH_SIZE + 1)
            * super::USAGE_COUNTER_DELTA_INSERT_BINDS_PER_ROW
            > u16::MAX as usize
    );

    let out_of_range = super::UsageCounterDeltaInsert {
        request_id: "req-counter-out-of-range",
        kind: "provider_api_key",
        target_id: "key-counter-out-of-range",
        target_tunnel_generation: None,
        request_count_delta: 0,
        total_requests_delta: 0,
        success_count_delta: 0,
        error_count_delta: 0,
        dns_failures_delta: 0,
        stream_errors_delta: 0,
        total_tokens_delta: 0,
        total_cost_usd_delta: 0.0,
        total_response_time_ms_delta: 0,
        last_used_at_unix_secs: None,
        last_used_ip: None,
        candidate_last_used_at_unix_secs: Some(u64::MAX),
        removed_last_used_at_unix_secs: None,
        usage_created_at_unix_secs: None,
    };
    assert!(super::prepare_usage_counter_delta_insert(out_of_range).is_err());
}

#[test]
fn first_byte_contribution_read_uses_a_fresh_statement_after_canonical_locks() {
    assert!(super::LOCK_USAGE_REQUEST_IDS_SQL.contains("pg_advisory_xact_lock"));
    assert!(super::FIND_USAGE_PROVIDER_CONTRIBUTIONS_SQL.contains("JOIN public.usage_facts AS u"));
    assert!(!super::FIND_USAGE_PROVIDER_CONTRIBUTIONS_SQL.contains("pg_advisory_xact_lock"));
    assert!(!super::FIND_USAGE_PROVIDER_CONTRIBUTIONS_SQL.contains("MATERIALIZED"));

    let source = include_str!("mod.rs");
    let implementation = source
        .split("async fn lock_and_find_usage_provider_contributions_in_tx")
        .nth(1)
        .and_then(|tail| {
            tail.split("fn pending_provider_api_key_contribution")
                .next()
        })
        .expect("lock-and-find implementation should be present");
    let lock_position = implementation
        .find("lock_usage_request_ids_in_tx(tx, request_ids).await?")
        .expect("canonical lock statement should run first");
    let read_position = implementation
        .find("sqlx::query(FIND_USAGE_PROVIDER_CONTRIBUTIONS_SQL)")
        .expect("provider contributions should be read in a later statement");
    assert!(lock_position < read_position);
}

#[test]
fn first_byte_batch_writes_provider_counter_transitions_in_bulk() {
    let source = include_str!("mod.rs");
    let implementation = source
        .split("pub async fn upsert_first_byte_many")
        .nth(1)
        .and_then(|tail| tail.split("async fn execute_first_byte_batch").next())
        .expect("first-byte batch implementation should be present");
    assert!(implementation.contains("prepare_first_byte_provider_contribution_transitions"));
    assert!(implementation.contains("insert_usage_counter_deltas_batch_in_tx"));
    assert!(!implementation.contains("enqueue_first_byte_provider_contribution_transition_in_tx"));
    const { assert!(super::USAGE_COUNTER_DELTA_INSERT_BATCH_SIZE > 512 * 2) };
}

#[test]
fn usage_batch_advisory_locks_share_the_canonical_key_and_stable_order() {
    assert!(super::LOCK_USAGE_REQUEST_ID_SQL.contains("hashtext($1)::BIGINT"));
    assert!(super::LOCK_USAGE_REQUEST_IDS_SQL
        .contains("SELECT DISTINCT hashtext(request_id)::BIGINT AS lock_id"));
    assert!(super::LOCK_USAGE_REQUEST_IDS_SQL.contains("UNNEST($1::TEXT[])"));
    assert!(super::LOCK_USAGE_REQUEST_IDS_SQL.contains("ORDER BY lock_id"));
}

#[test]
fn usage_sql_recovers_void_failures_before_upsert_and_settlement() {
    assert!(super::RESET_STALE_VOID_USAGE_SQL.contains("UPDATE public.usage_facts"));
    assert!(super::RESET_STALE_VOID_USAGE_SQL.contains("billing_status = 'pending'"));
    assert!(super::RESET_STALE_VOID_USAGE_SQL.contains("finalized_at = NULL"));
    assert!(super::RESET_STALE_VOID_USAGE_SQL.contains("status IN ('failed', 'cancelled')"));
    assert!(super::RESET_STALE_VOID_USAGE_SQL.contains("usage_request_keys"));
}

#[test]
fn prepare_usage_body_storage_detaches_small_payloads_into_blob_storage() {
    let payload = json!({"message": "hello"});
    let storage = prepare_usage_body_storage(Some(&payload)).expect("storage should serialize");

    let compressed = storage
        .detached_blob_bytes
        .as_deref()
        .expect("small payload should now be ref-backed");
    assert_eq!(
        inflate_usage_json_value(compressed).expect("payload should inflate"),
        payload
    );
}

#[tokio::test(flavor = "current_thread")]
async fn usage_body_decode_does_not_block_the_async_runtime_thread() {
    let runtime_thread = std::thread::current().id();
    let payload = json!({"message": "background decoding"});
    let compressed = prepare_usage_body_storage(Some(&payload))
        .expect("body should compress")
        .detached_blob_bytes
        .expect("body should be detached");

    let decoded = super::decode_usage_body_in_background(move || {
        assert_ne!(std::thread::current().id(), runtime_thread);
        inflate_usage_json_value(&compressed).map(Some)
    })
    .await
    .expect("body should decode");

    assert_eq!(decoded, Some(payload));
}

#[tokio::test]
async fn usage_body_decode_preserves_storage_decode_errors() {
    let error = super::decode_usage_body_in_background(|| {
        inflate_usage_json_value(b"invalid gzip").map(Some)
    })
    .await
    .expect_err("corrupt bodies should fail");

    assert!(error
        .to_string()
        .contains("failed to decompress usage json:"));
}

#[test]
fn prepare_usage_body_storage_compresses_large_payloads() {
    let payload = json!({
        "content": "x".repeat(128)
    });
    let storage = prepare_usage_body_storage(Some(&payload)).expect("storage should serialize");

    let compressed = storage
        .detached_blob_bytes
        .as_deref()
        .expect("large payload should be compressed");
    assert_eq!(
        inflate_usage_json_value(compressed).expect("payload should inflate"),
        payload
    );
}

#[test]
fn usage_body_capture_state_for_storage_marks_detached_bodies_as_reference() {
    let payload = json!({"message": "hello"});
    let storage = prepare_usage_body_storage(Some(&payload)).expect("storage should serialize");

    assert!(storage.has_detached_blob());
    assert_eq!(
        usage_body_capture_state_for_storage(Some(UsageBodyCaptureState::Inline), &storage, None,),
        Some(UsageBodyCaptureState::Reference)
    );
    assert_eq!(
        usage_body_capture_state_for_storage(None, &storage, None),
        Some(UsageBodyCaptureState::Reference)
    );
}

#[test]
fn usage_body_capture_state_for_storage_preserves_unavailable_states() {
    let payload = json!({"message": "hello"});
    let storage = prepare_usage_body_storage(Some(&payload)).expect("storage should serialize");

    assert_eq!(
        usage_body_capture_state_for_storage(
            Some(UsageBodyCaptureState::Disabled),
            &storage,
            Some("usage://request/req-1/request_body"),
        ),
        Some(UsageBodyCaptureState::Disabled)
    );
    assert_eq!(
        usage_body_capture_state_for_storage(
            Some(UsageBodyCaptureState::Unavailable),
            &storage,
            Some("usage://request/req-1/request_body"),
        ),
        Some(UsageBodyCaptureState::Unavailable)
    );
}

#[test]
fn explicit_none_capture_replaces_stale_request_body_facts_even_with_a_residual_body() {
    let stale_body = json!({
        "reasoning_effort": "xhigh",
        "service_tier": "priority"
    });

    assert!(request_body_capture_replaces_derived_facts(
        Some(&stale_body),
        Some(UsageBodyCaptureState::None),
    ));
    assert!(request_body_capture_replaces_derived_facts(
        Some(&stale_body),
        None,
    ));
    assert!(request_body_capture_replaces_derived_facts(
        Some(&stale_body),
        Some(UsageBodyCaptureState::Disabled),
    ));
    assert!(request_body_capture_replaces_derived_facts(
        None,
        Some(UsageBodyCaptureState::Truncated),
    ));
    assert!(!request_body_capture_replaces_derived_facts(None, None,));
}

#[test]
fn explicit_none_capture_drops_residual_body_ref_and_incoming_fast_metadata_before_storage() {
    let mut usage = fast_clear_usage_record(
        "req-none-residual",
        "none-residual",
        100,
        true,
        UsageBodyCaptureState::None,
        Some("priority"),
    );
    usage.provider_request_body = Some(json!({
        "model": "gpt-5",
        "service_tier": "priority"
    }));
    usage.provider_request_body_ref =
        Some("usage://request/req-none-residual/provider_request_body".to_string());
    usage.request_metadata = Some(json!({
        "trace_id": "trace-1",
        "provider_service_tier": "priority",
        "provider_reasoning_effort": "high",
        "provider_cache_ttl_minutes": 30,
        "provider_request_body_ref": "usage://request/req-none-residual/provider_request_body"
    }));

    let prepared = prepare_usage_upsert_context(&usage).expect("usage should prepare");
    assert!(prepared.clear_provider_request_body);
    assert!(!prepared.provider_request_body_storage.has_detached_blob());
    assert_eq!(prepared.http_audit_refs.provider_request_body_ref, None);
    assert_eq!(
        prepared.request_metadata_value,
        Some(json!({"trace_id": "trace-1"}))
    );
}

#[test]
fn request_body_fact_clear_keeps_unrelated_metadata_and_emits_an_empty_tombstone() {
    let previous = json!({
        "trace_id": "trace-1",
        "requested_reasoning_effort": "xhigh",
        "provider_reasoning_effort": "max",
        "provider_service_tier": "priority",
        "provider_cache_ttl_minutes": 30,
        "provider_actual_service_tier": "default"
    });

    assert_eq!(
        clear_previous_request_body_facts(Some(&previous), true, true),
        json!({
            "trace_id": "trace-1",
            "provider_actual_service_tier": "default"
        })
    );
    assert_eq!(
        clear_previous_request_body_facts(
            Some(&json!({"provider_service_tier": "priority"})),
            false,
            true,
        ),
        json!({})
    );
}

#[test]
fn terminal_capture_rejects_late_non_terminal_updates() {
    assert!(usage_capture_update_allowed(None, "pending"));
    assert!(usage_capture_update_allowed(
        Some(("pending", "pending")),
        "streaming",
    ));
    assert!(usage_capture_update_allowed(
        Some(("failed", "pending")),
        "completed",
    ));
    assert!(!usage_capture_update_allowed(
        Some(("completed", "pending")),
        "pending",
    ));
    assert!(!usage_capture_update_allowed(
        Some(("failed", "pending")),
        "streaming",
    ));
    assert!(!usage_capture_update_allowed(
        Some(("streaming", "pending")),
        "pending",
    ));
    assert!(!usage_capture_update_allowed(
        Some(("completed", "settled")),
        "completed",
    ));
}

#[test]
fn prepare_request_metadata_for_body_storage_strips_body_ref_compatibility_keys() {
    let detached = prepare_usage_body_storage(Some(&json!({
        "content": "x".repeat(32)
    })))
    .expect("detached storage should build");
    let inline =
        prepare_usage_body_storage(Some(&json!({"message": "inline"}))).expect("inline body");

    let metadata = prepare_request_metadata_for_body_storage(
        Some(json!({
            "trace_id": "trace-1",
            "request_body_ref": "blob://old-request",
            "provider_request_body_ref": "blob://old-provider"
        })),
        [
            (
                UsageBodyField::RequestBody,
                &detached,
                Some(&json!({"request": true})),
                Some("usage://request/req-123/request_body"),
            ),
            (
                UsageBodyField::ProviderRequestBody,
                &inline,
                Some(&json!({"provider": true})),
                None,
            ),
        ],
    )
    .expect("metadata should be present");

    assert_eq!(
        metadata,
        json!({
            "trace_id": "trace-1"
        })
    );
}

#[test]
fn usage_http_audit_body_refs_extracts_only_non_empty_values() {
    let refs = usage_http_audit_body_refs(Some(&json!({
        "request_body_ref": "usage://request/req-123/request_body",
        "provider_request_body_ref": "  ",
        "response_body_ref": "usage://request/req-123/response_body"
    })));

    assert_eq!(
        refs,
        UsageHttpAuditRefs {
            request_body_ref: Some("usage://request/req-123/request_body".to_string()),
            provider_request_body_ref: None,
            response_body_ref: Some("usage://request/req-123/response_body".to_string()),
            client_response_body_ref: None,
        }
    );
}

#[test]
fn resolved_read_usage_body_ref_checks_identity_and_uses_metadata_fallback() {
    let request = UsageBodyField::RequestBody;
    let canonical = usage_body_ref("req-123", request);
    let metadata = json!({"request_body_ref":canonical});
    let resolve =
        |id| resolved_read_usage_body_ref(metadata.as_object(), id, request, Some("invalid"));
    assert_eq!(resolve("req-123"), Some(canonical.clone()));
    assert_eq!(resolve("other"), None);
    assert_eq!(
        resolved_read_usage_body_ref(None, "req-123", request, Some(&canonical)),
        Some(canonical)
    );
}

#[test]
fn resolved_write_usage_body_ref_ignores_metadata_compatibility_keys() {
    assert_eq!(
        resolved_write_usage_body_ref(None, "req-123", UsageBodyField::RequestBody, false, None,),
        None
    );
    assert_eq!(
        resolved_write_usage_body_ref(
            Some("usage://request/req-123/request_body"),
            "req-123",
            UsageBodyField::RequestBody,
            true,
            Some("usage://request/req-123/request_body"),
        ),
        Some("usage://request/req-123/request_body".to_string())
    );
    assert_eq!(
        resolved_write_usage_body_ref(
            None,
            "req-123",
            UsageBodyField::ResponseBody,
            true,
            Some("usage://request/req-123/response_body"),
        ),
        Some(usage_body_ref("req-123", UsageBodyField::ResponseBody))
    );
    assert_eq!(
        resolved_write_usage_body_ref(
            None,
            "req-123",
            UsageBodyField::ClientResponseBody,
            false,
            Some("usage://request/req-123/client_response_body"),
        ),
        Some("usage://request/req-123/client_response_body".to_string())
    );
    assert_eq!(
        resolved_write_usage_body_ref(
            Some("usage://request/req-other/request_body"),
            "req-123",
            UsageBodyField::RequestBody,
            false,
            Some("usage://request/req-123/request_body"),
        ),
        Some(usage_body_ref("req-123", UsageBodyField::RequestBody))
    );
    assert_eq!(
        resolved_write_usage_body_ref(
            Some("usage://request/req-123/response_body"),
            "req-123",
            UsageBodyField::RequestBody,
            false,
            Some("usage://request/req-other/request_body"),
        ),
        None
    );
}

#[test]
fn usage_http_audit_capture_mode_prefers_refs_over_inline_legacy() {
    let refs = UsageHttpAuditRefs {
        request_body_ref: Some("usage://request/req-123/request_body".to_string()),
        ..UsageHttpAuditRefs::default()
    };
    assert_eq!(
        usage_http_audit_capture_mode(&refs, [Some(&json!({"request": true})), None, None, None]),
        "ref_backed"
    );
    assert_eq!(
        usage_http_audit_capture_mode(
            &UsageHttpAuditRefs::default(),
            [Some(&json!({"request": true})), None, None, None]
        ),
        "inline_legacy"
    );
    assert_eq!(
        usage_http_audit_capture_mode(&UsageHttpAuditRefs::default(), [None, None, None, None]),
        "none"
    );
}

#[test]
fn attach_usage_http_audit_body_refs_adds_missing_metadata_without_overwriting_existing_keys() {
    let metadata = attach_usage_http_audit_body_refs(
        Some(json!({
            "candidate_id": "cand-1",
            "request_body_ref": "blob://existing"
        })),
        &UsageHttpAuditRefs {
            request_body_ref: Some("usage://request/req-123/request_body".to_string()),
            provider_request_body_ref: Some(
                "usage://request/req-123/provider_request_body".to_string(),
            ),
            response_body_ref: None,
            client_response_body_ref: Some(
                "usage://request/req-123/client_response_body".to_string(),
            ),
        },
    )
    .expect("metadata should remain");

    assert_eq!(
        metadata,
        json!({
            "candidate_id": "cand-1",
            "request_body_ref": "blob://existing",
            "provider_request_body_ref": "usage://request/req-123/provider_request_body",
            "client_response_body_ref": "usage://request/req-123/client_response_body"
        })
    );
}

#[test]
fn usage_routing_snapshot_from_usage_only_activates_for_routing_metadata() {
    let snapshot = usage_routing_snapshot_from_usage(
        &UpsertUsageRecord {
            request_id: "req-123".to_string(),
            user_id: None,
            api_key_id: None,
            username: None,
            api_key_name: None,
            provider_name: "openai".to_string(),
            model: "gpt-5".to_string(),
            target_model: None,
            provider_id: Some("provider-1".to_string()),
            provider_endpoint_id: Some("endpoint-1".to_string()),
            provider_api_key_id: Some("provider-key-1".to_string()),
            request_type: Some("chat".to_string()),
            api_format: Some("openai:chat".to_string()),
            api_family: Some("openai".to_string()),
            endpoint_kind: Some("chat".to_string()),
            endpoint_api_format: Some("openai:chat".to_string()),
            provider_api_family: Some("openai".to_string()),
            provider_endpoint_kind: Some("chat".to_string()),
            has_format_conversion: Some(false),
            is_stream: Some(false),
            input_tokens: Some(1),
            output_tokens: Some(2),
            total_tokens: Some(3),
            cache_creation_input_tokens: None,
            cache_creation_ephemeral_5m_input_tokens: None,
            cache_creation_ephemeral_1h_input_tokens: None,
            cache_read_input_tokens: None,
            cache_creation_cost_usd: None,
            cache_read_cost_usd: None,
            output_price_per_1m: None,
            total_cost_usd: None,
            actual_total_cost_usd: None,
            status_code: Some(200),
            error_message: None,
            error_category: None,
            response_time_ms: Some(100),
            first_byte_time_ms: None,
            status: "completed".to_string(),
            billing_status: "pending".to_string(),
            request_headers: None,
            request_body: None,
            request_body_ref: None,
            provider_request_headers: None,
            provider_request_body: None,
            provider_request_body_ref: None,
            response_headers: None,
            response_body: None,
            response_body_ref: None,
            client_response_headers: None,
            client_response_body: None,
            client_response_body_ref: None,
            request_body_state: None,
            provider_request_body_state: None,
            response_body_state: None,
            client_response_body_state: None,
            candidate_id: None,
            candidate_index: None,
            key_name: None,
            planner_kind: None,
            route_family: None,
            route_kind: None,
            execution_path: None,
            local_execution_runtime_miss_reason: None,
            request_metadata: None,
            finalized_at_unix_secs: None,
            created_at_unix_ms: Some(100),
            updated_at_unix_secs: 100,
        },
        Some(&json!({
            "candidate_id": "cand-1",
            "key_name": "primary",
            "planner_kind": "claude_cli_sync",
            "route_family": "claude",
            "route_kind": "cli",
            "execution_path": "local_execution_runtime_miss",
            "local_execution_runtime_miss_reason": "all_candidates_skipped"
        })),
    );

    assert_eq!(
        snapshot,
        UsageRoutingSnapshot {
            candidate_id: Some("cand-1".to_string()),
            candidate_index: None,
            key_name: Some("primary".to_string()),
            planner_kind: Some("claude_cli_sync".to_string()),
            route_family: Some("claude".to_string()),
            route_kind: Some("cli".to_string()),
            execution_path: Some("local_execution_runtime_miss".to_string()),
            local_execution_runtime_miss_reason: Some("all_candidates_skipped".to_string()),
            selected_provider_id: Some("provider-1".to_string()),
            selected_endpoint_id: Some("endpoint-1".to_string()),
            selected_provider_api_key_id: Some("provider-key-1".to_string()),
            has_format_conversion: Some(false),
        }
    );

    let empty_snapshot = usage_routing_snapshot_from_usage(
        &UpsertUsageRecord {
            request_id: "req-124".to_string(),
            user_id: None,
            api_key_id: None,
            username: None,
            api_key_name: None,
            provider_name: "openai".to_string(),
            model: "gpt-5".to_string(),
            target_model: None,
            provider_id: Some("provider-2".to_string()),
            provider_endpoint_id: Some("endpoint-2".to_string()),
            provider_api_key_id: Some("provider-key-2".to_string()),
            request_type: Some("chat".to_string()),
            api_format: Some("openai:chat".to_string()),
            api_family: Some("openai".to_string()),
            endpoint_kind: Some("chat".to_string()),
            endpoint_api_format: Some("openai:chat".to_string()),
            provider_api_family: Some("openai".to_string()),
            provider_endpoint_kind: Some("chat".to_string()),
            has_format_conversion: Some(true),
            is_stream: Some(false),
            input_tokens: Some(1),
            output_tokens: Some(2),
            total_tokens: Some(3),
            cache_creation_input_tokens: None,
            cache_creation_ephemeral_5m_input_tokens: None,
            cache_creation_ephemeral_1h_input_tokens: None,
            cache_read_input_tokens: None,
            cache_creation_cost_usd: None,
            cache_read_cost_usd: None,
            output_price_per_1m: None,
            total_cost_usd: None,
            actual_total_cost_usd: None,
            status_code: Some(200),
            error_message: None,
            error_category: None,
            response_time_ms: Some(100),
            first_byte_time_ms: None,
            status: "completed".to_string(),
            billing_status: "pending".to_string(),
            request_headers: None,
            request_body: None,
            request_body_ref: None,
            provider_request_headers: None,
            provider_request_body: None,
            provider_request_body_ref: None,
            response_headers: None,
            response_body: None,
            response_body_ref: None,
            client_response_headers: None,
            client_response_body: None,
            client_response_body_ref: None,
            request_body_state: None,
            provider_request_body_state: None,
            response_body_state: None,
            client_response_body_state: None,
            candidate_id: None,
            candidate_index: None,
            key_name: None,
            planner_kind: None,
            route_family: None,
            route_kind: None,
            execution_path: None,
            local_execution_runtime_miss_reason: None,
            request_metadata: None,
            finalized_at_unix_secs: None,
            created_at_unix_ms: Some(100),
            updated_at_unix_secs: 100,
        },
        Some(&json!({"trace_id": "trace-1"})),
    );

    assert_eq!(empty_snapshot, UsageRoutingSnapshot::default());
}

#[test]
fn usage_routing_snapshot_from_usage_prefers_typed_routing_fields_without_metadata() {
    let snapshot = usage_routing_snapshot_from_usage(
        &UpsertUsageRecord {
            request_id: "req-typed-routing-1".to_string(),
            user_id: None,
            api_key_id: None,
            username: None,
            api_key_name: None,
            provider_name: "openai".to_string(),
            model: "gpt-5".to_string(),
            target_model: None,
            provider_id: Some("provider-1".to_string()),
            provider_endpoint_id: Some("endpoint-1".to_string()),
            provider_api_key_id: Some("provider-key-1".to_string()),
            request_type: Some("chat".to_string()),
            api_format: Some("openai:chat".to_string()),
            api_family: Some("openai".to_string()),
            endpoint_kind: Some("chat".to_string()),
            endpoint_api_format: Some("openai:chat".to_string()),
            provider_api_family: Some("openai".to_string()),
            provider_endpoint_kind: Some("chat".to_string()),
            has_format_conversion: Some(true),
            is_stream: Some(false),
            input_tokens: Some(1),
            output_tokens: Some(2),
            total_tokens: Some(3),
            cache_creation_input_tokens: None,
            cache_creation_ephemeral_5m_input_tokens: None,
            cache_creation_ephemeral_1h_input_tokens: None,
            cache_read_input_tokens: None,
            cache_creation_cost_usd: None,
            cache_read_cost_usd: None,
            output_price_per_1m: None,
            total_cost_usd: None,
            actual_total_cost_usd: None,
            status_code: Some(200),
            error_message: None,
            error_category: None,
            response_time_ms: Some(100),
            first_byte_time_ms: None,
            status: "completed".to_string(),
            billing_status: "pending".to_string(),
            request_headers: None,
            request_body: None,
            request_body_ref: None,
            provider_request_headers: None,
            provider_request_body: None,
            provider_request_body_ref: None,
            response_headers: None,
            response_body: None,
            response_body_ref: None,
            client_response_headers: None,
            client_response_body: None,
            client_response_body_ref: None,
            request_body_state: None,
            provider_request_body_state: None,
            response_body_state: None,
            client_response_body_state: None,
            candidate_id: Some("cand-typed".to_string()),
            candidate_index: Some(2),
            key_name: Some("primary".to_string()),
            planner_kind: Some("claude_cli_sync".to_string()),
            route_family: Some("claude".to_string()),
            route_kind: Some("cli".to_string()),
            execution_path: Some("local_execution_runtime_miss".to_string()),
            local_execution_runtime_miss_reason: Some("all_candidates_skipped".to_string()),
            request_metadata: Some(json!({
                "trace_id": "trace-1"
            })),
            finalized_at_unix_secs: None,
            created_at_unix_ms: Some(100),
            updated_at_unix_secs: 100,
        },
        None,
    );

    assert_eq!(
        snapshot,
        UsageRoutingSnapshot {
            candidate_id: Some("cand-typed".to_string()),
            candidate_index: Some(2),
            key_name: Some("primary".to_string()),
            planner_kind: Some("claude_cli_sync".to_string()),
            route_family: Some("claude".to_string()),
            route_kind: Some("cli".to_string()),
            execution_path: Some("local_execution_runtime_miss".to_string()),
            local_execution_runtime_miss_reason: Some("all_candidates_skipped".to_string()),
            selected_provider_id: Some("provider-1".to_string()),
            selected_endpoint_id: Some("endpoint-1".to_string()),
            selected_provider_api_key_id: Some("provider-key-1".to_string()),
            has_format_conversion: Some(true),
        }
    );
}

#[test]
fn attach_usage_routing_snapshot_metadata_adds_missing_keys_without_overwriting_existing_values() {
    let metadata = attach_usage_routing_snapshot_metadata(
        Some(json!({
            "candidate_id": "cand-existing",
            "route_kind": "cli"
        })),
        &UsageRoutingSnapshot {
            candidate_id: Some("cand-1".to_string()),
            candidate_index: Some(2),
            key_name: Some("primary".to_string()),
            planner_kind: Some("claude_cli_sync".to_string()),
            route_family: Some("claude".to_string()),
            route_kind: Some("chat".to_string()),
            execution_path: Some("local_execution_runtime_miss".to_string()),
            local_execution_runtime_miss_reason: Some("all_candidates_skipped".to_string()),
            selected_provider_id: None,
            selected_endpoint_id: None,
            selected_provider_api_key_id: None,
            has_format_conversion: None,
        },
    )
    .expect("metadata should remain");

    assert_eq!(
        metadata,
        json!({
            "candidate_id": "cand-existing",
            "key_name": "primary",
            "planner_kind": "claude_cli_sync",
            "route_family": "claude",
            "route_kind": "cli",
            "execution_path": "local_execution_runtime_miss",
            "local_execution_runtime_miss_reason": "all_candidates_skipped"
        })
    );
}

#[test]
fn usage_settlement_pricing_snapshot_from_usage_extracts_typed_billing_fields() {
    let snapshot = usage_settlement_pricing_snapshot_from_usage(
        &UpsertUsageRecord {
            request_id: "req-125".to_string(),
            user_id: None,
            api_key_id: None,
            username: None,
            api_key_name: None,
            provider_name: "openai".to_string(),
            model: "gpt-5".to_string(),
            target_model: None,
            provider_id: Some("provider-1".to_string()),
            provider_endpoint_id: Some("endpoint-1".to_string()),
            provider_api_key_id: Some("provider-key-1".to_string()),
            request_type: Some("chat".to_string()),
            api_format: Some("openai:chat".to_string()),
            api_family: Some("openai".to_string()),
            endpoint_kind: Some("chat".to_string()),
            endpoint_api_format: Some("openai:chat".to_string()),
            provider_api_family: Some("openai".to_string()),
            provider_endpoint_kind: Some("chat".to_string()),
            has_format_conversion: Some(false),
            is_stream: Some(false),
            input_tokens: Some(1),
            output_tokens: Some(2),
            total_tokens: Some(3),
            cache_creation_input_tokens: None,
            cache_creation_ephemeral_5m_input_tokens: None,
            cache_creation_ephemeral_1h_input_tokens: None,
            cache_read_input_tokens: None,
            cache_creation_cost_usd: None,
            cache_read_cost_usd: None,
            output_price_per_1m: Some(15.0),
            total_cost_usd: None,
            actual_total_cost_usd: None,
            status_code: Some(200),
            error_message: None,
            error_category: None,
            response_time_ms: Some(100),
            first_byte_time_ms: None,
            status: "completed".to_string(),
            billing_status: "pending".to_string(),
            request_headers: None,
            request_body: None,
            request_body_ref: None,
            provider_request_headers: None,
            provider_request_body: None,
            provider_request_body_ref: None,
            response_headers: None,
            response_body: None,
            response_body_ref: None,
            client_response_headers: None,
            client_response_body: None,
            client_response_body_ref: None,
            request_body_state: None,
            provider_request_body_state: None,
            response_body_state: None,
            client_response_body_state: None,
            candidate_id: None,
            candidate_index: None,
            key_name: None,
            planner_kind: None,
            route_family: None,
            route_kind: None,
            execution_path: None,
            local_execution_runtime_miss_reason: None,
            request_metadata: None,
            finalized_at_unix_secs: None,
            created_at_unix_ms: Some(100),
            updated_at_unix_secs: 100,
        },
        Some(&json!({
            "rate_multiplier": 0.5,
            "is_free_tier": false,
            "billing_snapshot": {
                "schema_version": "2.0",
                "status": "complete",
                "resolved_variables": {
                    "input_price_per_1m": 3.0,
                    "output_price_per_1m": 15.0,
                    "cache_creation_price_per_1m": 3.75,
                    "cache_read_price_per_1m": 0.30,
                    "price_per_request": 0.02
                }
            }
        })),
    )
    .expect("snapshot should build");

    assert_eq!(
        snapshot,
        UsageSettlementPricingSnapshot {
            billing_snapshot_schema_version: Some("2.0".to_string()),
            billing_snapshot_status: Some("complete".to_string()),
            billing_input_tokens: Some(1),
            billing_effective_input_tokens: Some(1),
            billing_output_tokens: Some(2),
            billing_total_input_context: Some(1),
            rate_multiplier: Some(0.5),
            is_free_tier: Some(false),
            input_price_per_1m: Some(3.0),
            output_price_per_1m: Some(15.0),
            cache_creation_price_per_1m: Some(3.75),
            cache_read_price_per_1m: Some(0.30),
            price_per_request: Some(0.02),
            ..UsageSettlementPricingSnapshot::default()
        }
    );
}

#[test]
fn empty_pricing_snapshot_does_not_create_read_metadata() {
    assert!(!UsageSettlementPricingSnapshot::default().any_present());
}

#[test]
fn attach_usage_settlement_pricing_snapshot_metadata_adds_missing_values_without_overwriting() {
    let metadata = attach_usage_settlement_pricing_snapshot_metadata(
        Some(json!({
            "rate_multiplier": 1.0,
            "billing_snapshot_status": "complete"
        })),
        &UsageSettlementPricingSnapshot {
            billing_snapshot_schema_version: Some("2.0".to_string()),
            billing_snapshot_status: Some("incomplete".to_string()),
            rate_multiplier: Some(0.5),
            is_free_tier: Some(false),
            input_price_per_1m: Some(3.0),
            output_price_per_1m: Some(15.0),
            cache_creation_price_per_1m: Some(3.75),
            cache_read_price_per_1m: Some(0.30),
            price_per_request: Some(0.02),
            ..UsageSettlementPricingSnapshot::default()
        },
    )
    .expect("metadata should remain");

    assert_eq!(
        metadata,
        json!({
            "rate_multiplier": 1.0,
            "billing_snapshot_status": "complete",
            "billing_snapshot_schema_version": "2.0",
            "is_free_tier": false,
            "input_price_per_1m": 3.0,
            "output_price_per_1m": 15.0,
            "cache_creation_price_per_1m": 3.75,
            "cache_read_price_per_1m": 0.30,
            "price_per_request": 0.02
        })
    );
}

#[tokio::test]
#[ignore = "requires an isolated migrated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_d_concurrent_settlement_debits_once_after_week_boundary() {
    use aether_data_contracts::repository::settlement::{
        SettlementWriteRepository, UsageSettlementInput,
    };
    let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = uuid::Uuid::new_v4().to_string();
    let request = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO users(id,username,email_verified) VALUES($1,$1,false)")
        .bind(&user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO wallets(id,user_id,balance,gift_balance,total_consumed,created_at,updated_at) VALUES($1,$1,10,0,0,now(),now())",
    )
    .bind(&user)
    .execute(&pool)
    .await
    .unwrap();
    let usage = SqlxUsageReadRepository::new(pool.clone());
    let settlement = crate::SqlxSettlementRepository::new(pool.clone());
    let start = 978_307_199;
    let mut pending = fast_clear_usage_record(
        &request,
        "stage-d",
        start,
        false,
        UsageBodyCaptureState::None,
        None,
    );
    pending.user_id = Some(user.clone());
    usage.upsert_pending_many(vec![pending]).await.unwrap();
    let mut terminal = fast_clear_usage_record(
        &request,
        "stage-d",
        start + 2,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    terminal.user_id = Some(user.clone());
    terminal.provider_id = Some("stage-d-provider".into());
    terminal.total_cost_usd = Some(2.0);
    terminal.actual_total_cost_usd = Some(1.25);
    let result = usage.upsert(terminal).await.unwrap();
    assert_eq!(result.created_at_unix_ms, start);
    let input = || UsageSettlementInput {
        request_id: request.clone(),
        user_id: Some(user.clone()),
        api_key_id: None,
        api_key_is_standalone: false,
        provider_id: Some("stage-d-provider".into()),
        status: "completed".into(),
        billing_status: "pending".into(),
        total_cost_usd: 2.0,
        actual_total_cost_usd: 1.25,
        finalized_at_unix_secs: Some(start + 3),
    };
    let (a, b) = tokio::join!(
        settlement.settle_usage(input()),
        settlement.settle_usage(input())
    );
    for result in [a, b] {
        let row = result.unwrap().unwrap();
        assert_eq!(row.billing_status, "settled");
        assert_eq!(row.wallet_balance_before, Some(10.0));
        assert_eq!(row.wallet_balance_after, Some(8.75));
        assert_eq!(row.finalized_at_unix_secs, Some(start + 3));
    }
    let totals:(f64,f64,i64,i64)=sqlx::query_as("SELECT balance::float8,total_consumed::float8,
        (SELECT count(*) FROM public.usage_counter_deltas WHERE request_id=$2 AND kind='provider_monthly'),
        (SELECT count(*) FROM public.usage_facts WHERE request_id=$2)
        FROM wallets WHERE user_id=$1").bind(&user).bind(&request).fetch_one(&pool).await.unwrap();
    assert_eq!(totals, (8.75, 1.25, 1, 1));
}

#[tokio::test]
#[ignore = "requires a disposable migrated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_d_settlement_uses_latest_locked_terminal_event() {
    use aether_data_contracts::repository::settlement::{
        SettlementWriteRepository, UsageSettlementInput,
    };
    let url = std::env::var("AETHER_TEST_DATABASE_URL").unwrap();
    let a = sqlx::PgPool::connect(&url).await.unwrap();
    let b = sqlx::PgPool::connect(&url).await.unwrap();
    let writer = SqlxUsageReadRepository::new(a.clone());
    let correction = SqlxUsageReadRepository::new(b.clone());
    let settlement = crate::SqlxSettlementRepository::new(a.clone());
    for status in ["completed", "failed"] {
        let user = uuid::Uuid::new_v4().to_string();
        let request = uuid::Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO users(id,username,email_verified) VALUES($1,$1,false)")
            .bind(&user)
            .execute(&a)
            .await
            .unwrap();
        sqlx::query("INSERT INTO wallets(id,user_id,balance,created_at,updated_at) VALUES($1,$1,10,now(),now())")
            .bind(&user).execute(&a).await.unwrap();
        let mut event = fast_clear_usage_record(
            &request,
            "test",
            978307200,
            true,
            UsageBodyCaptureState::None,
            None,
        );
        event.status = status.into();
        event.user_id = Some(user.clone());
        event.provider_id = Some("old".into());
        event.total_cost_usd = Some(1.0);
        event.actual_total_cost_usd = Some(1.0);
        let old = writer.upsert(event.clone()).await.unwrap();
        let stale = UsageSettlementInput {
            request_id: request.clone(),
            user_id: old.user_id,
            api_key_id: None,
            api_key_is_standalone: false,
            provider_id: old.provider_id,
            status: old.status,
            billing_status: old.billing_status,
            total_cost_usd: old.total_cost_usd,
            actual_total_cost_usd: old.actual_total_cost_usd,
            finalized_at_unix_secs: old.finalized_at_unix_secs,
        };
        event.status = "completed".into();
        event.updated_at_unix_secs += 5;
        event.finalized_at_unix_secs = Some(event.updated_at_unix_secs);
        event.provider_id = Some("new".into());
        event.total_cost_usd = Some(2.0);
        event.actual_total_cost_usd = Some(2.0);
        correction.upsert(event).await.unwrap();
        let result = settlement
            .settle_usage(stale.clone())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.billing_status, "settled");
        assert_eq!(result.wallet_balance_after, Some(8.0));
        assert_eq!(result.finalized_at_unix_secs, Some(978307206));
        assert_eq!(
            settlement.settle_usage(stale).await.unwrap().unwrap(),
            result
        );
        let values:(String,String,f64,f64,i64,f64)=sqlx::query_as(
            "SELECT f.status,f.billing_status,f.actual_total_cost_usd::float8,w.balance::float8,
             (SELECT count(*) FROM usage_counter_deltas WHERE request_id=$1 AND kind='provider_monthly'),
             (SELECT sum(total_cost_usd_delta)::float8 FROM usage_counter_deltas
              WHERE request_id=$1 AND kind='provider_monthly' AND target_id='new')
             FROM usage_facts f JOIN wallets w ON f.wallet_id=w.id WHERE f.request_id=$1")
            .bind(&request).fetch_one(&b).await.unwrap();
        assert_eq!(
            values,
            ("completed".into(), "settled".into(), 2.0, 8.0, 1, 2.0)
        );
    }
}

#[tokio::test]
#[ignore = "requires a disposable migrated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_d_sparse_terminal_preserves_missing_but_honors_zero_and_false() {
    let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let repo = SqlxUsageReadRepository::new(pool.clone());
    let request = uuid::Uuid::new_v4().to_string();
    let mut r = fast_clear_usage_record(
        &request,
        "test",
        978307200,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    r.input_tokens = Some(100);
    r.output_tokens = Some(9);
    r.cache_read_input_tokens = Some(30);
    r.is_stream = Some(true);
    r.has_format_conversion = Some(true);
    r.request_metadata = Some(json!({"upstream_is_stream":true,"price_per_request":0.75}));
    repo.upsert(r.clone()).await.unwrap();
    r.updated_at_unix_secs += 1;
    r.input_tokens = Some(110);
    r.output_tokens = None;
    r.cache_read_input_tokens = None;
    r.is_stream = None;
    r.has_format_conversion = None;
    r.request_metadata = None;
    repo.upsert(r.clone()).await.unwrap();
    let select="SELECT input_tokens,effective_input_tokens,output_tokens,cache_read_input_tokens,total_tokens,
        is_stream,upstream_is_stream,has_format_conversion,a.price_per_request IS NULL
        FROM usage_facts JOIN usage_audit_payloads a USING(request_id,created_at) WHERE request_id=$1";
    type Dimensions = (i64, i64, i64, i64, i64, bool, bool, bool, bool);
    let dims: Dimensions = sqlx::query_as(select)
        .bind(&request)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(dims, (110, 80, 9, 30, 119, true, true, true, true));
    r.updated_at_unix_secs += 1;
    r.output_tokens = Some(0);
    r.cache_read_input_tokens = Some(0);
    r.is_stream = Some(false);
    r.has_format_conversion = Some(false);
    r.request_metadata = Some(json!({"upstream_is_stream":false}));
    repo.upsert(r).await.unwrap();
    let dims: Dimensions = sqlx::query_as(select)
        .bind(&request)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(dims, (110, 110, 0, 0, 110, false, false, false, true));
}

#[tokio::test]
#[ignore = "requires an isolated migrated PostgreSQL database in AETHER_TEST_DATABASE_URL"]
async fn live_stage_d_stale_cursor_skips_locked_first_request() {
    let pool = sqlx::PgPool::connect(&std::env::var("AETHER_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let repo = SqlxUsageReadRepository::new(pool.clone());
    for (i, id) in ["locked", "later"].iter().enumerate() {
        repo.upsert(fast_clear_usage_record(
            id,
            "test",
            978307200 + i as u64,
            false,
            UsageBodyCaptureState::None,
            None,
        ))
        .await
        .unwrap();
    }
    let mut guard = pool.begin().await.unwrap();
    super::lock_usage_request_id_in_tx(&mut guard, "locked")
        .await
        .unwrap();
    let first = repo
        .cleanup_stale_pending_requests(978307300, 978307400, 1, 1)
        .await
        .unwrap();
    assert_eq!(first.failed, 1);
    guard.rollback().await.unwrap();
    let second = repo
        .cleanup_stale_pending_requests(978307300, 978307400, 1, 1)
        .await
        .unwrap();
    assert_eq!(second.failed, 1);
    let event = fast_clear_usage_record(
        "later",
        "test",
        978307500,
        true,
        UsageBodyCaptureState::None,
        None,
    );
    assert_eq!(repo.upsert(event).await.unwrap().status, "completed");
}
