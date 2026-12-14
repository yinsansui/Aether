SELECT
  "usage".id,
  "usage".request_id,
  "usage".user_id,
  "usage".api_key_id,
  COALESCE(u.username, legacy.username) AS username,
  COALESCE(ak.name, legacy.api_key_name) AS api_key_name,
  "usage".provider_name,
  "usage".model,
  "usage".target_model,
  "usage".provider_id,
  "usage".provider_endpoint_id,
  "usage".provider_api_key_id,
  "usage".request_type,
  "usage".api_format,
  "usage".api_family,
  "usage".endpoint_kind,
  "usage".endpoint_api_format,
  "usage".provider_api_family,
  "usage".provider_endpoint_kind,
  "usage".has_format_conversion,
  "usage".is_stream,
  "usage".input_tokens::integer AS input_tokens,
  "usage".effective_input_tokens,
  "usage".total_input_context,
  "usage".output_tokens::integer AS output_tokens,
  "usage".total_tokens::integer AS total_tokens,
  "usage".cache_creation_input_tokens::integer AS cache_creation_input_tokens,
  "usage".cache_creation_input_tokens_5m::integer AS cache_creation_ephemeral_5m_input_tokens,
  "usage".cache_creation_input_tokens_1h::integer AS cache_creation_ephemeral_1h_input_tokens,
  "usage".cache_read_input_tokens::integer AS cache_read_input_tokens,
  "usage".cache_creation_cost_usd::double precision AS cache_creation_cost_usd,
  "usage".cache_read_cost_usd::double precision AS cache_read_cost_usd,
  "usage".output_price_per_1m::double precision AS output_price_per_1m,
  "usage".total_cost_usd::double precision AS total_cost_usd,
  "usage".actual_total_cost_usd::double precision AS actual_total_cost_usd,
  "usage".status_code,
  "usage".error_message,
  "usage".error_category,
  "usage".response_time_ms,
  "usage".first_byte_time_ms,
  "usage".status,
  "usage".billing_status,
  "usage".client_family,
  COALESCE(usage_http_audits.request_headers, legacy.request_headers) AS request_headers,
  legacy.request_body,
  legacy.request_body_compressed,
  COALESCE(usage_http_audits.provider_request_headers, legacy.provider_request_headers) AS provider_request_headers,
  legacy.provider_request_body,
  legacy.provider_request_body_compressed,
  COALESCE(usage_http_audits.response_headers, legacy.response_headers) AS response_headers,
  legacy.response_body,
  legacy.response_body_compressed,
  COALESCE(usage_http_audits.client_response_headers, legacy.client_response_headers) AS client_response_headers,
  legacy.client_response_body,
  legacy.client_response_body_compressed,
  CASE
    WHEN jsonb_typeof(audit.request_metadata_ext) <> 'object' THEN audit.request_metadata_ext
    ELSE NULLIF(
      jsonb_strip_nulls(jsonb_build_object(
        'wallet_id', "usage".wallet_id,
        'wallet_balance_before', audit.wallet_balance_before,
        'wallet_balance_after', audit.wallet_balance_after,
        'wallet_recharge_balance_before', audit.wallet_recharge_balance_before,
        'wallet_recharge_balance_after', audit.wallet_recharge_balance_after,
        'wallet_gift_balance_before', audit.wallet_gift_balance_before,
        'wallet_gift_balance_after', audit.wallet_gift_balance_after,
        'provider_monthly_used_usd', audit.provider_monthly_used_usd,
        'billing_pricing_source', audit.billing_pricing_source,
        'billing_rule_id', audit.billing_rule_id,
        'billing_rule_version', audit.billing_rule_version
      )) || COALESCE(audit.request_metadata_ext, '{}'::jsonb),
      '{}'::jsonb
    )
  END AS request_metadata,
  legacy.request_metadata->'billing_snapshot' AS legacy_billing_snapshot,
  usage_http_audits.request_body_ref AS http_request_body_ref,
  usage_http_audits.request_body_state AS http_request_body_state,
  usage_http_audits.provider_request_body_ref AS http_provider_request_body_ref,
  usage_http_audits.provider_request_body_state AS http_provider_request_body_state,
  usage_http_audits.response_body_ref AS http_response_body_ref,
  usage_http_audits.response_body_state AS http_response_body_state,
  usage_http_audits.client_response_body_ref AS http_client_response_body_ref,
  usage_http_audits.client_response_body_state AS http_client_response_body_state,
  usage_routing_snapshots.candidate_id AS routing_candidate_id,
  usage_routing_snapshots.candidate_index AS routing_candidate_index,
  usage_routing_snapshots.key_name AS routing_key_name,
  usage_routing_snapshots.planner_kind AS routing_planner_kind,
  usage_routing_snapshots.route_family AS routing_route_family,
  usage_routing_snapshots.route_kind AS routing_route_kind,
  usage_routing_snapshots.execution_path AS routing_execution_path,
  usage_routing_snapshots.local_execution_runtime_miss_reason AS routing_local_execution_runtime_miss_reason,
  audit.billing_snapshot_schema_version AS settlement_billing_snapshot_schema_version,
  audit.billing_snapshot_status AS settlement_billing_snapshot_status,
  COALESCE(NULLIF(audit.rate_multiplier, 1), pricing.rate_multiplier,
           CASE WHEN audit.settlement_snapshot IS NOT NULL THEN audit.rate_multiplier END)::double precision
    AS settlement_rate_multiplier,
  audit.is_free_tier AS settlement_is_free_tier,
  "usage".input_price_per_1m::double precision AS settlement_input_price_per_1m,
  "usage".output_price_per_1m::double precision AS settlement_output_price_per_1m,
  audit.settlement_snapshot_schema_version,
  audit.settlement_snapshot,
  audit.settlement_snapshot->'resolved_variables' AS settlement_resolved_prices,
  audit.billing_dimensions AS settlement_billing_dimensions,
  COALESCE(pricing.cache_creation_price_per_1m, legacy.cache_creation_price_per_1m)::double precision AS settlement_cache_creation_price_per_1m,
  COALESCE(pricing.cache_read_price_per_1m, legacy.cache_read_price_per_1m)::double precision AS settlement_cache_read_price_per_1m,
  COALESCE(pricing.price_per_request, legacy.price_per_request)::double precision AS settlement_price_per_request,
  EXTRACT(EPOCH FROM "usage".created_at)::bigint AS created_at_unix_ms,
  COALESCE(
    NULLIF("usage".updated_at_unix_secs, 0),
    GREATEST(EXTRACT(EPOCH FROM "usage".finalized_at)::bigint, EXTRACT(EPOCH FROM "usage".created_at)::bigint)
  ) AS updated_at_unix_secs,
  EXTRACT(EPOCH FROM "usage".finalized_at)::bigint AS finalized_at_unix_secs
FROM public.usage_facts AS "usage"
LEFT JOIN public.users AS u ON u.id = "usage".user_id
LEFT JOIN public.api_keys AS ak ON ak.id = "usage".api_key_id
LEFT JOIN usage_routing_snapshots ON usage_routing_snapshots.request_id = "usage".request_id
LEFT JOIN public.usage_audit_payloads AS audit
  ON audit.created_at = "usage".created_at AND audit.request_id = "usage".request_id
LEFT JOIN usage_http_audits ON usage_http_audits.request_id = "usage".request_id
-- Historical inline bodies, the original billing JSON and standalone prices
-- are still sourced by request ID from the rollback tables.
LEFT JOIN public.usage AS legacy ON legacy.request_id = "usage".request_id
LEFT JOIN public.usage_settlement_snapshots AS pricing ON pricing.request_id = "usage".request_id
WHERE "usage".request_id = $1
LIMIT 1
