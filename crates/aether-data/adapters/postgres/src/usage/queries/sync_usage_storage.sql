-- Use the merged legacy row under its row lock. Token precedence follows
-- usage_billing_facts while monetary values retain their numeric precision.
WITH projection AS MATERIALIZED (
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
        u.status,
        u.status_code,
        u.error_category,
        left(u.error_message, 512) AS error_message,
        u.response_time_ms,
        u.first_byte_time_ms,
        COALESCE(s.billing_status, u.billing_status) AS billing_status,
        COALESCE(s.wallet_id, u.wallet_id) AS wallet_id,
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
        u.updated_at_unix_secs AS updated_at_unix_secs,
        CASE WHEN $2 THEN
            CASE WHEN jsonb_typeof(meta) = 'object'
                 THEN NULLIF(meta - ARRAY['settlement_snapshot', 'billing_snapshot', 'billing_dimensions'], '{}'::jsonb)
                 ELSE meta END
        END AS request_metadata_ext,
        CASE WHEN $2 THEN COALESCE(s.settlement_snapshot_schema_version,
                 left(meta->'settlement_snapshot'->>'schema_version', 20)) END AS settlement_snapshot_schema_version,
        CASE WHEN $2 THEN COALESCE(s.settlement_snapshot, NULLIF(meta->'settlement_snapshot', 'null'::jsonb),
                 NULLIF(meta->'billing_snapshot', 'null'::jsonb)) END AS settlement_snapshot,
        CASE WHEN $2 THEN COALESCE(s.billing_dimensions, NULLIF(meta->'billing_dimensions', 'null'::jsonb))
        END AS billing_dimensions,
        COALESCE(s.wallet_balance_before, u.wallet_balance_before) AS wallet_balance_before,
        COALESCE(s.wallet_balance_after, u.wallet_balance_after) AS wallet_balance_after,
        COALESCE(s.wallet_recharge_balance_before, u.wallet_recharge_balance_before) AS wallet_recharge_balance_before,
        COALESCE(s.wallet_recharge_balance_after, u.wallet_recharge_balance_after) AS wallet_recharge_balance_after,
        COALESCE(s.wallet_gift_balance_before, u.wallet_gift_balance_before) AS wallet_gift_balance_before,
        COALESCE(s.wallet_gift_balance_after, u.wallet_gift_balance_after) AS wallet_gift_balance_after,
        s.provider_monthly_used_usd,
        s.billing_snapshot_schema_version,
        s.billing_snapshot_status,
        COALESCE(s.rate_multiplier, u.rate_multiplier) AS rate_multiplier,
        s.is_free_tier,
        s.billing_pricing_source,
        s.billing_rule_id,
        s.billing_rule_version,
        statement_timestamp() AS updated_at
    FROM public.usage AS u
    LEFT JOIN public.usage_settlement_snapshots AS s ON s.request_id = u.request_id
    CROSS JOIN LATERAL (
        SELECT CASE
            WHEN u.request_metadata IS NULL THEN NULL::jsonb
            WHEN strpos(u.request_metadata::text, $nul$\u0000$nul$) = 0
                THEN u.request_metadata::jsonb
            -- Preserve pairs of escaped backslashes and remove only active NUL escapes.
            ELSE regexp_replace(u.request_metadata::text,
                                $re$(?<!\\)((?:\\\\)*)\\u0000$re$, $re$\1$re$, 'g')::jsonb
        END AS meta
    ) AS metadata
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
    WHERE u.request_id = ANY($1::text[])
),
facts_written AS (
    INSERT INTO public.usage_facts AS facts (
        id, request_id, user_id, api_key_id, provider_id, provider_name, provider_endpoint_id,
        provider_api_key_id, model, target_model, request_type, api_format, api_family,
        endpoint_kind, endpoint_api_format, provider_api_family, provider_endpoint_kind,
        client_family, websocket_mode, websocket_transport, client_ip, request_path,
        requested_reasoning_effort, provider_reasoning_effort, provider_service_tier,
        provider_actual_service_tier, client_requested_stream, upstream_is_stream, is_stream,
        has_format_conversion, usage_available, usage_pricing_available, status, status_code,
        error_category, error_message, response_time_ms, first_byte_time_ms, billing_status,
        wallet_id, input_tokens, effective_input_tokens, output_tokens,
        cache_creation_input_tokens, cache_creation_input_tokens_5m,
        cache_creation_input_tokens_1h, cache_read_input_tokens, total_tokens,
        total_input_context, input_price_per_1m, output_price_per_1m, total_cost_usd,
        actual_total_cost_usd, cache_creation_cost_usd, cache_read_cost_usd, created_at,
        finalized_at, created_at_unix_ms, updated_at_unix_secs
    )
    SELECT
        id, request_id, user_id, api_key_id, provider_id, provider_name, provider_endpoint_id,
        provider_api_key_id, model, target_model, request_type, api_format, api_family,
        endpoint_kind, endpoint_api_format, provider_api_family, provider_endpoint_kind,
        client_family, websocket_mode, websocket_transport, client_ip, request_path,
        requested_reasoning_effort, provider_reasoning_effort, provider_service_tier,
        provider_actual_service_tier, client_requested_stream, upstream_is_stream, is_stream,
        has_format_conversion, usage_available, usage_pricing_available, status, status_code,
        error_category, error_message, response_time_ms, first_byte_time_ms, billing_status,
        wallet_id, input_tokens, effective_input_tokens, output_tokens,
        cache_creation_input_tokens, cache_creation_input_tokens_5m,
        cache_creation_input_tokens_1h, cache_read_input_tokens, total_tokens,
        total_input_context, input_price_per_1m, output_price_per_1m, total_cost_usd,
        actual_total_cost_usd, cache_creation_cost_usd, cache_read_cost_usd, created_at,
        finalized_at, created_at_unix_ms, updated_at_unix_secs
    FROM projection
    ON CONFLICT (created_at, request_id) DO UPDATE SET (
        id, user_id, api_key_id, provider_id, provider_name, provider_endpoint_id,
        provider_api_key_id, model, target_model, request_type, api_format, api_family,
        endpoint_kind, endpoint_api_format, provider_api_family, provider_endpoint_kind,
        client_family, websocket_mode, websocket_transport, client_ip, request_path,
        requested_reasoning_effort, provider_reasoning_effort, provider_service_tier,
        provider_actual_service_tier, client_requested_stream, upstream_is_stream, is_stream,
        has_format_conversion, usage_available, usage_pricing_available, status, status_code,
        error_category, error_message, response_time_ms, first_byte_time_ms, billing_status,
        wallet_id, input_tokens, effective_input_tokens, output_tokens,
        cache_creation_input_tokens, cache_creation_input_tokens_5m,
        cache_creation_input_tokens_1h, cache_read_input_tokens, total_tokens,
        total_input_context, input_price_per_1m, output_price_per_1m, total_cost_usd,
        actual_total_cost_usd, cache_creation_cost_usd, cache_read_cost_usd, finalized_at,
        created_at_unix_ms, updated_at_unix_secs
    ) = (
        EXCLUDED.id, EXCLUDED.user_id, EXCLUDED.api_key_id, EXCLUDED.provider_id,
        EXCLUDED.provider_name, EXCLUDED.provider_endpoint_id, EXCLUDED.provider_api_key_id,
        EXCLUDED.model, EXCLUDED.target_model, EXCLUDED.request_type, EXCLUDED.api_format,
        EXCLUDED.api_family, EXCLUDED.endpoint_kind, EXCLUDED.endpoint_api_format,
        EXCLUDED.provider_api_family, EXCLUDED.provider_endpoint_kind, EXCLUDED.client_family,
        EXCLUDED.websocket_mode, EXCLUDED.websocket_transport, EXCLUDED.client_ip,
        EXCLUDED.request_path, EXCLUDED.requested_reasoning_effort,
        EXCLUDED.provider_reasoning_effort, EXCLUDED.provider_service_tier,
        EXCLUDED.provider_actual_service_tier, EXCLUDED.client_requested_stream,
        EXCLUDED.upstream_is_stream, EXCLUDED.is_stream, EXCLUDED.has_format_conversion,
        EXCLUDED.usage_available, EXCLUDED.usage_pricing_available, EXCLUDED.status,
        EXCLUDED.status_code, EXCLUDED.error_category, EXCLUDED.error_message,
        EXCLUDED.response_time_ms, EXCLUDED.first_byte_time_ms, EXCLUDED.billing_status,
        EXCLUDED.wallet_id, EXCLUDED.input_tokens, EXCLUDED.effective_input_tokens,
        EXCLUDED.output_tokens, EXCLUDED.cache_creation_input_tokens,
        EXCLUDED.cache_creation_input_tokens_5m, EXCLUDED.cache_creation_input_tokens_1h,
        EXCLUDED.cache_read_input_tokens, EXCLUDED.total_tokens, EXCLUDED.total_input_context,
        EXCLUDED.input_price_per_1m, EXCLUDED.output_price_per_1m, EXCLUDED.total_cost_usd,
        EXCLUDED.actual_total_cost_usd, EXCLUDED.cache_creation_cost_usd,
        EXCLUDED.cache_read_cost_usd, EXCLUDED.finalized_at, EXCLUDED.created_at_unix_ms,
        EXCLUDED.updated_at_unix_secs
    )
    WHERE (
        facts.id, facts.user_id, facts.api_key_id, facts.provider_id,
        facts.provider_name, facts.provider_endpoint_id, facts.provider_api_key_id,
        facts.model, facts.target_model, facts.request_type, facts.api_format,
        facts.api_family, facts.endpoint_kind, facts.endpoint_api_format,
        facts.provider_api_family, facts.provider_endpoint_kind, facts.client_family,
        facts.websocket_mode, facts.websocket_transport, facts.client_ip,
        facts.request_path, facts.requested_reasoning_effort,
        facts.provider_reasoning_effort, facts.provider_service_tier,
        facts.provider_actual_service_tier, facts.client_requested_stream,
        facts.upstream_is_stream, facts.is_stream, facts.has_format_conversion,
        facts.usage_available, facts.usage_pricing_available, facts.status,
        facts.status_code, facts.error_category, facts.error_message,
        facts.response_time_ms, facts.first_byte_time_ms, facts.billing_status,
        facts.wallet_id, facts.input_tokens, facts.effective_input_tokens,
        facts.output_tokens, facts.cache_creation_input_tokens,
        facts.cache_creation_input_tokens_5m, facts.cache_creation_input_tokens_1h,
        facts.cache_read_input_tokens, facts.total_tokens, facts.total_input_context,
        facts.input_price_per_1m, facts.output_price_per_1m, facts.total_cost_usd,
        facts.actual_total_cost_usd, facts.cache_creation_cost_usd,
        facts.cache_read_cost_usd, facts.finalized_at, facts.created_at_unix_ms,
        facts.updated_at_unix_secs
    ) IS DISTINCT FROM (
        EXCLUDED.id, EXCLUDED.user_id, EXCLUDED.api_key_id, EXCLUDED.provider_id,
        EXCLUDED.provider_name, EXCLUDED.provider_endpoint_id, EXCLUDED.provider_api_key_id,
        EXCLUDED.model, EXCLUDED.target_model, EXCLUDED.request_type, EXCLUDED.api_format,
        EXCLUDED.api_family, EXCLUDED.endpoint_kind, EXCLUDED.endpoint_api_format,
        EXCLUDED.provider_api_family, EXCLUDED.provider_endpoint_kind, EXCLUDED.client_family,
        EXCLUDED.websocket_mode, EXCLUDED.websocket_transport, EXCLUDED.client_ip,
        EXCLUDED.request_path, EXCLUDED.requested_reasoning_effort,
        EXCLUDED.provider_reasoning_effort, EXCLUDED.provider_service_tier,
        EXCLUDED.provider_actual_service_tier, EXCLUDED.client_requested_stream,
        EXCLUDED.upstream_is_stream, EXCLUDED.is_stream, EXCLUDED.has_format_conversion,
        EXCLUDED.usage_available, EXCLUDED.usage_pricing_available, EXCLUDED.status,
        EXCLUDED.status_code, EXCLUDED.error_category, EXCLUDED.error_message,
        EXCLUDED.response_time_ms, EXCLUDED.first_byte_time_ms, EXCLUDED.billing_status,
        EXCLUDED.wallet_id, EXCLUDED.input_tokens, EXCLUDED.effective_input_tokens,
        EXCLUDED.output_tokens, EXCLUDED.cache_creation_input_tokens,
        EXCLUDED.cache_creation_input_tokens_5m, EXCLUDED.cache_creation_input_tokens_1h,
        EXCLUDED.cache_read_input_tokens, EXCLUDED.total_tokens, EXCLUDED.total_input_context,
        EXCLUDED.input_price_per_1m, EXCLUDED.output_price_per_1m, EXCLUDED.total_cost_usd,
        EXCLUDED.actual_total_cost_usd, EXCLUDED.cache_creation_cost_usd,
        EXCLUDED.cache_read_cost_usd, EXCLUDED.finalized_at, EXCLUDED.created_at_unix_ms,
        EXCLUDED.updated_at_unix_secs
    )
)
-- Full sync only.
INSERT INTO public.usage_audit_payloads AS audit (
    created_at, request_id, request_metadata_ext, settlement_snapshot_schema_version,
    settlement_snapshot, billing_dimensions, wallet_balance_before, wallet_balance_after,
    wallet_recharge_balance_before, wallet_recharge_balance_after,
    wallet_gift_balance_before, wallet_gift_balance_after, provider_monthly_used_usd,
    billing_snapshot_schema_version, billing_snapshot_status, rate_multiplier,
    is_free_tier, billing_pricing_source, billing_rule_id, billing_rule_version,
    updated_at
)
SELECT
    created_at, request_id, request_metadata_ext, settlement_snapshot_schema_version,
    settlement_snapshot, billing_dimensions, wallet_balance_before, wallet_balance_after,
    wallet_recharge_balance_before, wallet_recharge_balance_after,
    wallet_gift_balance_before, wallet_gift_balance_after, provider_monthly_used_usd,
    billing_snapshot_schema_version, billing_snapshot_status, rate_multiplier,
    is_free_tier, billing_pricing_source, billing_rule_id, billing_rule_version,
    updated_at
FROM projection
WHERE $2
ON CONFLICT (created_at, request_id) DO UPDATE SET (
    request_metadata_ext, settlement_snapshot_schema_version, settlement_snapshot,
    billing_dimensions, wallet_balance_before, wallet_balance_after,
    wallet_recharge_balance_before, wallet_recharge_balance_after,
    wallet_gift_balance_before, wallet_gift_balance_after, provider_monthly_used_usd,
    billing_snapshot_schema_version, billing_snapshot_status, rate_multiplier,
    is_free_tier, billing_pricing_source, billing_rule_id, billing_rule_version,
    updated_at
) = (
    EXCLUDED.request_metadata_ext, EXCLUDED.settlement_snapshot_schema_version,
    EXCLUDED.settlement_snapshot, EXCLUDED.billing_dimensions,
    EXCLUDED.wallet_balance_before, EXCLUDED.wallet_balance_after,
    EXCLUDED.wallet_recharge_balance_before, EXCLUDED.wallet_recharge_balance_after,
    EXCLUDED.wallet_gift_balance_before, EXCLUDED.wallet_gift_balance_after,
    EXCLUDED.provider_monthly_used_usd, EXCLUDED.billing_snapshot_schema_version,
    EXCLUDED.billing_snapshot_status, EXCLUDED.rate_multiplier, EXCLUDED.is_free_tier,
    EXCLUDED.billing_pricing_source, EXCLUDED.billing_rule_id,
    EXCLUDED.billing_rule_version, EXCLUDED.updated_at
)
WHERE (
    audit.request_metadata_ext, audit.settlement_snapshot_schema_version,
    audit.settlement_snapshot, audit.billing_dimensions, audit.wallet_balance_before,
    audit.wallet_balance_after, audit.wallet_recharge_balance_before,
    audit.wallet_recharge_balance_after, audit.wallet_gift_balance_before,
    audit.wallet_gift_balance_after, audit.provider_monthly_used_usd,
    audit.billing_snapshot_schema_version, audit.billing_snapshot_status,
    audit.rate_multiplier, audit.is_free_tier, audit.billing_pricing_source,
    audit.billing_rule_id, audit.billing_rule_version
) IS DISTINCT FROM (
    EXCLUDED.request_metadata_ext, EXCLUDED.settlement_snapshot_schema_version,
    EXCLUDED.settlement_snapshot, EXCLUDED.billing_dimensions,
    EXCLUDED.wallet_balance_before, EXCLUDED.wallet_balance_after,
    EXCLUDED.wallet_recharge_balance_before, EXCLUDED.wallet_recharge_balance_after,
    EXCLUDED.wallet_gift_balance_before, EXCLUDED.wallet_gift_balance_after,
    EXCLUDED.provider_monthly_used_usd, EXCLUDED.billing_snapshot_schema_version,
    EXCLUDED.billing_snapshot_status, EXCLUDED.rate_multiplier, EXCLUDED.is_free_tier,
    EXCLUDED.billing_pricing_source, EXCLUDED.billing_rule_id, EXCLUDED.billing_rule_version
);
