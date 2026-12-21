    RETURNING request_id, provider_api_key_id, created_at
), audited AS (
    INSERT INTO public.usage_audit_payloads AS a (
        created_at, request_id, request_metadata_ext, updated_at,
        settlement_snapshot_schema_version, settlement_snapshot, billing_dimensions,
        billing_snapshot_schema_version, billing_snapshot_status, rate_multiplier,
        is_free_tier, billing_pricing_source, billing_rule_id,
        billing_rule_version, cache_creation_price_per_1m, cache_read_price_per_1m,
        price_per_request
    )
    SELECT w.created_at, w.request_id,
        CASE WHEN jsonb_typeof(i.metadata)='object'
             THEN NULLIF(i.metadata - ARRAY['settlement_snapshot','billing_dimensions'],'{}'::jsonb)
             ELSE i.metadata END, statement_timestamp(),
        v.settlement_snapshot_schema_version, v.settlement_snapshot, v.billing_dimensions,
        v.billing_snapshot_schema_version, v.billing_snapshot_status, v.rate_multiplier,
        v.is_free_tier, v.billing_pricing_source, v.billing_rule_id,
        v.billing_rule_version, v.cache_creation_price_per_1m, v.cache_read_price_per_1m,
        v.price_per_request
    FROM written w JOIN input i USING(request_id,created_at)
    CROSS JOIN LATERAL jsonb_populate_record(NULL::public.usage_audit_payloads,i.data) v
    ON CONFLICT (created_at,request_id) DO UPDATE SET
        updated_at = EXCLUDED.updated_at,
        request_metadata_ext = CASE WHEN $4 THEN COALESCE(a.request_metadata_ext, EXCLUDED.request_metadata_ext)
            WHEN $3 THEN EXCLUDED.request_metadata_ext ELSE a.request_metadata_ext END,
        settlement_snapshot_schema_version = CASE WHEN $5 THEN EXCLUDED.settlement_snapshot_schema_version ELSE COALESCE(EXCLUDED.settlement_snapshot_schema_version,a.settlement_snapshot_schema_version) END,
        settlement_snapshot = CASE WHEN $5 THEN EXCLUDED.settlement_snapshot ELSE COALESCE(EXCLUDED.settlement_snapshot,a.settlement_snapshot) END,
        billing_dimensions = CASE WHEN $5 THEN EXCLUDED.billing_dimensions ELSE COALESCE(EXCLUDED.billing_dimensions,a.billing_dimensions) END,
        billing_snapshot_schema_version = CASE WHEN $5 THEN EXCLUDED.billing_snapshot_schema_version ELSE COALESCE(EXCLUDED.billing_snapshot_schema_version,a.billing_snapshot_schema_version) END,
        billing_snapshot_status = CASE WHEN $5 THEN EXCLUDED.billing_snapshot_status ELSE COALESCE(EXCLUDED.billing_snapshot_status,a.billing_snapshot_status) END,
        rate_multiplier = CASE WHEN $5 THEN EXCLUDED.rate_multiplier ELSE COALESCE(EXCLUDED.rate_multiplier,a.rate_multiplier) END,
        is_free_tier = CASE WHEN $5 THEN EXCLUDED.is_free_tier ELSE COALESCE(EXCLUDED.is_free_tier,a.is_free_tier) END,
        billing_pricing_source = CASE WHEN $5 THEN EXCLUDED.billing_pricing_source ELSE COALESCE(EXCLUDED.billing_pricing_source,a.billing_pricing_source) END,
        billing_rule_id = CASE WHEN $5 THEN EXCLUDED.billing_rule_id ELSE COALESCE(EXCLUDED.billing_rule_id,a.billing_rule_id) END,
        billing_rule_version = CASE WHEN $5 THEN EXCLUDED.billing_rule_version ELSE COALESCE(EXCLUDED.billing_rule_version,a.billing_rule_version) END,
        cache_creation_price_per_1m = CASE WHEN $5 THEN EXCLUDED.cache_creation_price_per_1m ELSE COALESCE(EXCLUDED.cache_creation_price_per_1m,a.cache_creation_price_per_1m) END,
        cache_read_price_per_1m = CASE WHEN $5 THEN EXCLUDED.cache_read_price_per_1m ELSE COALESCE(EXCLUDED.cache_read_price_per_1m,a.cache_read_price_per_1m) END,
        price_per_request = CASE WHEN $5 THEN EXCLUDED.price_per_request ELSE COALESCE(EXCLUDED.price_per_request,a.price_per_request) END
    WHERE ($2 OR $4) AND (NOT $4 OR (a.request_metadata_ext IS NULL AND EXCLUDED.request_metadata_ext IS NOT NULL))
)
SELECT request_id, provider_api_key_id, created_at,
       CAST(EXTRACT(EPOCH FROM created_at) AS BIGINT) AS created_at_unix_secs
FROM written
