-- $1 is a typed batch of sanitized events. Never encode HTTP bodies in it.
-- Strip active NUL escapes before decoding JSONB, preserving literal backslashes.
WITH input AS MATERIALIZED (
    SELECT k.id,k.created_at,k.request_id,NULLIF(payload->'metadata','null'::jsonb) AS metadata,
           payload AS data
    FROM jsonb_array_elements(
        regexp_replace($1::text,$re$(?<!\\)((?:\\\\)*)\\u0000$re$,$re$\1$re$,'g')::jsonb
    ) AS batch(payload)
    JOIN public.usage_request_keys k ON k.request_id=payload->>'request_id'
), written AS (
    INSERT INTO public.usage_facts AS "usage" (
        id, created_at, request_id, created_at_unix_ms, finalized_at,
        user_id, api_key_id, provider_id, provider_name,
        provider_endpoint_id, provider_api_key_id, model, target_model,
        request_type, api_format, api_family, endpoint_kind,
        endpoint_api_format, provider_api_family, provider_endpoint_kind, status,
        status_code, error_category, error_message, response_time_ms,
        first_byte_time_ms, billing_status, input_tokens, effective_input_tokens,
        output_tokens, cache_creation_input_tokens, cache_creation_input_tokens_5m, cache_creation_input_tokens_1h,
        cache_read_input_tokens, total_tokens, total_input_context, input_price_per_1m,
        output_price_per_1m, total_cost_usd, actual_total_cost_usd, cache_creation_cost_usd,
        cache_read_cost_usd, updated_at_unix_secs,
        client_family, websocket_mode, websocket_transport, client_ip,
        request_path, requested_reasoning_effort, provider_reasoning_effort, provider_service_tier,
        provider_actual_service_tier, client_requested_stream, upstream_is_stream, is_stream,
        has_format_conversion, usage_available, usage_pricing_available
    )
    SELECT i.id, i.created_at, i.request_id, floor(extract(epoch FROM i.created_at)*1000)::bigint,
        to_timestamp((i.data->>'finalized_at_unix_secs')::float8),
        event.user_id, event.api_key_id, event.provider_id,
        event.provider_name, event.provider_endpoint_id, event.provider_api_key_id,
        event.model, event.target_model, event.request_type,
        event.api_format, event.api_family, event.endpoint_kind,
        event.endpoint_api_format, event.provider_api_family, event.provider_endpoint_kind,
        event.status, event.status_code, event.error_category,
        left(event.error_message,512), event.response_time_ms, event.first_byte_time_ms,
        event.billing_status, event.input_tokens, event.effective_input_tokens,
        event.output_tokens, event.cache_creation_input_tokens, event.cache_creation_input_tokens_5m,
        event.cache_creation_input_tokens_1h, event.cache_read_input_tokens, event.total_tokens,
        event.total_input_context, event.input_price_per_1m, event.output_price_per_1m,
        event.total_cost_usd, event.actual_total_cost_usd, event.cache_creation_cost_usd,
        event.cache_read_cost_usd, event.updated_at_unix_secs,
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
        CASE WHEN meta->>'upstream_is_stream' IN ('true','false')
             THEN (meta->>'upstream_is_stream')::boolean ELSE COALESCE(event.is_stream,false) END AS upstream_is_stream,
        COALESCE(event.is_stream, FALSE) AS is_stream,
        COALESCE(event.has_format_conversion, FALSE) AS has_format_conversion,
        CASE WHEN meta->>'usage_available' IN ('true', 'false')
             THEN (meta->>'usage_available')::boolean END AS usage_available,
        CASE WHEN meta->>'usage_pricing_available' IN ('true', 'false')
             THEN (meta->>'usage_pricing_available')::boolean END AS usage_pricing_available
    FROM input i
    CROSS JOIN LATERAL jsonb_populate_record(NULL::public.usage_facts,i.data) AS event
    CROSS JOIN LATERAL (SELECT i.metadata AS meta) m
    ON CONFLICT (created_at,request_id)
