-- Convert v1/v2 JSON in memory. No legacy relations or wallet side effects.
WITH projection AS (
    SELECT
        u.id,
        u.request_id,
        u.user_id,
        u.api_key_id,
        u.provider_id,
        u.provider_name,
        u.provider_endpoint_id,
        u.provider_api_key_id,
        u.model,
        u.target_model,
        u.request_type,
        u.api_format,
        u.api_family,
        u.endpoint_kind,
        u.endpoint_api_format,
        u.provider_api_family,
        u.provider_endpoint_kind,
        left(COALESCE(NULLIF(btrim(meta->'client_session_affinity'->>'client_family'), ''),
                      NULLIF(btrim(meta->>'client_family'), '')), 100) AS client_family,
        CASE WHEN meta->>'websocket_mode' IN ('true', 'false')
             THEN (meta->>'websocket_mode')::boolean END AS websocket_mode,
        left(NULLIF(btrim(meta->>'websocket_transport'), ''), 100) AS websocket_transport,
        left(NULLIF(btrim(meta->>'client_ip'), ''), 64) AS client_ip,
        left(NULLIF(btrim(meta->>'request_path'), ''), 1024) AS request_path,
        left(NULLIF(btrim(meta->>'requested_reasoning_effort'), ''), 64) AS requested_reasoning_effort,
        left(NULLIF(btrim(meta->>'provider_reasoning_effort'), ''), 64) AS provider_reasoning_effort,
        left(NULLIF(btrim(meta->>'provider_service_tier'), ''), 64) AS provider_service_tier,
        left(NULLIF(btrim(meta->>'provider_actual_service_tier'), ''), 64) AS provider_actual_service_tier,
        CASE WHEN meta->>'client_requested_stream' IN ('true', 'false')
             THEN (meta->>'client_requested_stream')::boolean END AS client_requested_stream,
        COALESCE(u.upstream_is_stream, u.is_stream, FALSE) AS upstream_is_stream,
        COALESCE(u.is_stream, FALSE) AS is_stream,
        COALESCE(u.has_format_conversion, FALSE) AS has_format_conversion,
        CASE WHEN meta->>'usage_available' IN ('true', 'false')
             THEN (meta->>'usage_available')::boolean END AS usage_available,
        CASE WHEN meta->>'usage_pricing_available' IN ('true', 'false')
             THEN (meta->>'usage_pricing_available')::boolean END AS usage_pricing_available,
        COALESCE(u.status,'pending') AS status,
        u.status_code,
        u.error_category,
        left(u.error_message, 512) AS error_message,
        u.response_time_ms,
        u.first_byte_time_ms,
        COALESCE(s.billing_status,u.billing_status,'pending') AS billing_status,
        COALESCE(s.wallet_id,u.wallet_id) AS wallet_id,
        GREATEST(COALESCE(s.billing_input_tokens, u.input_tokens, 0), 0)::bigint AS input_tokens,
        GREATEST(COALESCE(s.billing_effective_input_tokens, legacy_effective_input), 0)::bigint
            AS effective_input_tokens,
        billed_output::bigint AS output_tokens,
        billed_cache_creation::bigint AS cache_creation_input_tokens,
        GREATEST(COALESCE(s.billing_cache_creation_5m_tokens, u.cache_creation_input_tokens_5m, 0), 0)::bigint
            AS cache_creation_input_tokens_5m,
        GREATEST(COALESCE(s.billing_cache_creation_1h_tokens, u.cache_creation_input_tokens_1h, 0), 0)::bigint
            AS cache_creation_input_tokens_1h,
        billed_cache_read::bigint AS cache_read_input_tokens,
        GREATEST(COALESCE(
            snapshot_input_context + billed_output,
            CASE WHEN s.billing_total_input_context IS NOT NULL
                 THEN GREATEST(s.billing_total_input_context, 0) + billed_output END,
            NULLIF(GREATEST(COALESCE(u.total_tokens, 0), 0), 0),
            raw_input + raw_output + CASE
                WHEN family IN ('openai', 'gemini', 'google') THEN 0
                ELSE GREATEST(raw_cache_creation, 0) + raw_cache_read
            END
        ), 0)::bigint AS total_tokens,
        GREATEST(COALESCE(
            snapshot_input_context,
            s.billing_total_input_context,
            CASE
                WHEN family = 'openai'
                    THEN legacy_effective_input + GREATEST(raw_cache_creation, 0) + raw_cache_read
                WHEN family IN ('gemini', 'google') THEN legacy_effective_input + raw_cache_read
                ELSE raw_input + raw_cache_creation + raw_cache_read
            END
        ), 0)::bigint AS total_input_context,
        COALESCE(s.input_price_per_1m, u.input_price_per_1m) AS input_price_per_1m,
        COALESCE(s.output_price_per_1m, u.output_price_per_1m) AS output_price_per_1m,
        COALESCE(s.billing_total_cost_usd, u.total_cost_usd, 0) AS total_cost_usd,
        COALESCE(s.billing_actual_total_cost_usd, u.actual_total_cost_usd, 0) AS actual_total_cost_usd,
        COALESCE(s.billing_cache_creation_cost_usd, u.cache_creation_cost_usd, 0) AS cache_creation_cost_usd,
        COALESCE(s.billing_cache_read_cost_usd, u.cache_read_cost_usd, 0) AS cache_read_cost_usd,
        u.created_at,
        COALESCE(s.finalized_at, u.finalized_at) AS finalized_at,
        floor(EXTRACT(EPOCH FROM u.created_at) * 1000)::bigint AS created_at_unix_ms,
        COALESCE(u.updated_at_unix_secs,0) AS updated_at_unix_secs,
        CASE WHEN jsonb_typeof(meta) = 'object'
                 THEN NULLIF(meta - ARRAY['settlement_snapshot', 'billing_dimensions'], '{}'::jsonb)
                 ELSE meta END AS request_metadata_ext,
        COALESCE(s.settlement_snapshot_schema_version,
                 left(meta->'settlement_snapshot'->>'schema_version', 20)) AS settlement_snapshot_schema_version,
        COALESCE(s.settlement_snapshot, NULLIF(meta->'settlement_snapshot', 'null'::jsonb),
                 NULLIF(meta->'billing_snapshot', 'null'::jsonb)) AS settlement_snapshot,
        COALESCE(s.billing_dimensions, NULLIF(meta->'billing_dimensions', 'null'::jsonb))
        AS billing_dimensions,
        COALESCE(s.wallet_balance_before, old.wallet_balance_before) AS wallet_balance_before,
        COALESCE(s.wallet_balance_after, old.wallet_balance_after) AS wallet_balance_after,
        COALESCE(s.wallet_recharge_balance_before, old.wallet_recharge_balance_before) AS wallet_recharge_balance_before,
        COALESCE(s.wallet_recharge_balance_after, old.wallet_recharge_balance_after) AS wallet_recharge_balance_after,
        COALESCE(s.wallet_gift_balance_before, old.wallet_gift_balance_before) AS wallet_gift_balance_before,
        COALESCE(s.wallet_gift_balance_after, old.wallet_gift_balance_after) AS wallet_gift_balance_after,
        s.provider_monthly_used_usd,
        s.billing_snapshot_schema_version,
        s.billing_snapshot_status,
        COALESCE(s.rate_multiplier, old.rate_multiplier) AS rate_multiplier,
        s.is_free_tier,
        s.billing_pricing_source,
        s.billing_rule_id,
        s.billing_rule_version,
        COALESCE(s.cache_creation_price_per_1m,($1::jsonb->>'cache_creation_price_per_1m')::numeric) AS cache_creation_price_per_1m,
        COALESCE(s.cache_read_price_per_1m,($1::jsonb->>'cache_read_price_per_1m')::numeric) AS cache_read_price_per_1m,
        COALESCE(s.price_per_request,($1::jsonb->>'price_per_request')::numeric) AS price_per_request,
        statement_timestamp() AS updated_at
    FROM jsonb_populate_record(NULL::public.usage_facts,$1::jsonb) u
    CROSS JOIN LATERAL jsonb_populate_record(NULL::public.usage_audit_payloads,$1::jsonb) old
    CROSS JOIN LATERAL jsonb_to_record($2::jsonb) AS s(
        billing_status text,
        wallet_id text,
        billing_input_tokens bigint,
        billing_effective_input_tokens bigint,
        billing_cache_creation_5m_tokens bigint,
        billing_cache_creation_1h_tokens bigint,
        billing_total_input_context bigint,
        input_price_per_1m numeric,
        output_price_per_1m numeric,
        billing_total_cost_usd numeric,
        billing_actual_total_cost_usd numeric,
        billing_cache_creation_cost_usd numeric,
        billing_cache_read_cost_usd numeric,
        finalized_at timestamptz,
        settlement_snapshot_schema_version text,
        settlement_snapshot jsonb,
        billing_dimensions jsonb,
        wallet_balance_before numeric,
        wallet_balance_after numeric,
        wallet_recharge_balance_before numeric,
        wallet_recharge_balance_after numeric,
        wallet_gift_balance_before numeric,
        wallet_gift_balance_after numeric,
        provider_monthly_used_usd numeric,
        billing_snapshot_schema_version text,
        billing_snapshot_status text,
        rate_multiplier numeric,
        is_free_tier boolean,
        billing_pricing_source text,
        billing_rule_id text,
        billing_rule_version text,
        billing_output_tokens bigint,
        billing_cache_creation_tokens bigint,
        billing_cache_read_tokens bigint,
        price_per_request numeric,
        cache_read_price_per_1m numeric,
        cache_creation_price_per_1m numeric
    )
    CROSS JOIN LATERAL (SELECT NULLIF($1::jsonb->'request_metadata','null') AS meta) m
    CROSS JOIN LATERAL (
        SELECT
            split_part(lower(COALESCE(u.endpoint_api_format, u.api_format, '')), ':', 1) AS family,
            GREATEST(COALESCE(u.input_tokens, 0), 0) AS raw_input,
            GREATEST(COALESCE(u.output_tokens, 0), 0) AS raw_output,
            GREATEST(COALESCE(u.cache_read_input_tokens, 0), 0) AS raw_cache_read,
            CASE
                WHEN COALESCE(u.cache_creation_input_tokens, 0) = 0
                     AND COALESCE(u.cache_creation_input_tokens_5m, 0)
                         + COALESCE(u.cache_creation_input_tokens_1h, 0) > 0
                THEN COALESCE(u.cache_creation_input_tokens_5m, 0)
                     + COALESCE(u.cache_creation_input_tokens_1h, 0)
                ELSE COALESCE(u.cache_creation_input_tokens, 0)
            END AS raw_cache_creation
    ) AS legacy_tokens
    CROSS JOIN LATERAL (
        SELECT
            CASE
                WHEN raw_input <= 0 THEN 0
                WHEN family = 'openai'
                    THEN GREATEST(raw_input - GREATEST(raw_cache_creation, 0) - raw_cache_read, 0)
                WHEN family IN ('gemini', 'google') THEN GREATEST(raw_input - raw_cache_read, 0)
                ELSE raw_input
            END AS legacy_effective_input,
            GREATEST(COALESCE(s.billing_output_tokens, u.output_tokens, 0), 0) AS billed_output,
            GREATEST(COALESCE(
                s.billing_cache_creation_tokens,
                CASE WHEN s.billing_cache_creation_5m_tokens IS NOT NULL
                         OR s.billing_cache_creation_1h_tokens IS NOT NULL
                     THEN COALESCE(s.billing_cache_creation_5m_tokens, 0)
                          + COALESCE(s.billing_cache_creation_1h_tokens, 0)
                END,
                raw_cache_creation
            ), 0) AS billed_cache_creation,
            GREATEST(COALESCE(s.billing_cache_read_tokens, u.cache_read_input_tokens, 0), 0) AS billed_cache_read
    ) AS billing_tokens
    CROSS JOIN LATERAL (
        SELECT CASE WHEN s.billing_effective_input_tokens IS NOT NULL
                    THEN GREATEST(s.billing_effective_input_tokens, 0) + billed_cache_creation + billed_cache_read
               END AS snapshot_input_context
    ) AS snapshot_tokens
)
SELECT to_jsonb(f) || jsonb_build_object('__audit',to_jsonb(a))
FROM projection p
CROSS JOIN LATERAL jsonb_populate_record(NULL::public.usage_facts,to_jsonb(p)) f
CROSS JOIN LATERAL jsonb_populate_record(NULL::public.usage_audit_payloads,to_jsonb(p)) a
