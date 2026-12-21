    DO UPDATE SET
  user_id = CASE WHEN "usage".billing_status = 'pending' THEN COALESCE(EXCLUDED.user_id, "usage".user_id) ELSE "usage".user_id END,
  api_key_id = CASE WHEN "usage".billing_status = 'pending' THEN COALESCE(EXCLUDED.api_key_id, "usage".api_key_id) ELSE "usage".api_key_id END,
  provider_name = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.provider_name, "usage".provider_name) ELSE "usage".provider_name END,
  model = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.model, "usage".model) ELSE "usage".model END,
  target_model = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN CASE WHEN EXCLUDED.status IN ('completed', 'failed', 'cancelled') THEN EXCLUDED.target_model ELSE COALESCE(EXCLUDED.target_model, "usage".target_model) END ELSE "usage".target_model END,
  provider_id = CASE WHEN ("usage".billing_status = 'pending' AND $2) OR ("usage".billing_status <> 'pending' AND "usage".provider_id IS NULL AND ("usage".provider_endpoint_id IS NULL OR "usage".provider_endpoint_id = EXCLUDED.provider_endpoint_id) AND ("usage".provider_api_key_id IS NULL OR "usage".provider_api_key_id = EXCLUDED.provider_api_key_id)) THEN COALESCE(EXCLUDED.provider_id, "usage".provider_id) ELSE "usage".provider_id END,
  provider_endpoint_id = CASE WHEN ("usage".billing_status = 'pending' AND $2) OR ("usage".billing_status <> 'pending' AND "usage".provider_endpoint_id IS NULL AND ("usage".provider_id IS NULL OR "usage".provider_id = EXCLUDED.provider_id) AND ("usage".provider_api_key_id IS NULL OR "usage".provider_api_key_id = EXCLUDED.provider_api_key_id)) THEN COALESCE(EXCLUDED.provider_endpoint_id, "usage".provider_endpoint_id) ELSE "usage".provider_endpoint_id END,
  provider_api_key_id = CASE WHEN ("usage".billing_status = 'pending' AND $2) OR ("usage".billing_status <> 'pending' AND "usage".provider_api_key_id IS NULL AND ("usage".provider_id IS NULL OR "usage".provider_id = EXCLUDED.provider_id) AND ("usage".provider_endpoint_id IS NULL OR "usage".provider_endpoint_id = EXCLUDED.provider_endpoint_id)) THEN COALESCE(EXCLUDED.provider_api_key_id, "usage".provider_api_key_id) ELSE "usage".provider_api_key_id END,
  request_type = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.request_type, "usage".request_type) ELSE "usage".request_type END,
  api_format = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.api_format, "usage".api_format) ELSE "usage".api_format END,
  api_family = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.api_family, "usage".api_family) ELSE "usage".api_family END,
  endpoint_kind = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.endpoint_kind, "usage".endpoint_kind) ELSE "usage".endpoint_kind END,
  endpoint_api_format = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.endpoint_api_format, "usage".endpoint_api_format) ELSE "usage".endpoint_api_format END,
  provider_api_family = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.provider_api_family, "usage".provider_api_family) ELSE "usage".provider_api_family END,
  provider_endpoint_kind = CASE WHEN "usage".billing_status = 'pending' AND $2 THEN COALESCE(EXCLUDED.provider_endpoint_kind, "usage".provider_endpoint_kind) ELSE "usage".provider_endpoint_kind END,
  has_format_conversion = CASE WHEN "usage".billing_status = 'pending' AND $2
      AND (SELECT data->>'has_format_conversion' IS NOT NULL FROM input)
      THEN EXCLUDED.has_format_conversion ELSE "usage".has_format_conversion END,
  is_stream = CASE WHEN "usage".billing_status = 'pending' AND $2
      AND (SELECT data->>'is_stream' IS NOT NULL FROM input)
      THEN EXCLUDED.is_stream ELSE "usage".is_stream END,
  upstream_is_stream = CASE WHEN "usage".billing_status = 'pending' AND $2
      AND (SELECT metadata->>'upstream_is_stream' IN ('true','false') FROM input)
      THEN EXCLUDED.upstream_is_stream ELSE "usage".upstream_is_stream END,
  input_tokens = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.input_tokens ELSE "usage".input_tokens END,
  effective_input_tokens = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.effective_input_tokens ELSE "usage".effective_input_tokens END,
  output_tokens = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.output_tokens ELSE "usage".output_tokens END,
  cache_creation_input_tokens = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.cache_creation_input_tokens ELSE "usage".cache_creation_input_tokens END,
  cache_creation_input_tokens_5m = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.cache_creation_input_tokens_5m ELSE "usage".cache_creation_input_tokens_5m END,
  cache_creation_input_tokens_1h = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.cache_creation_input_tokens_1h ELSE "usage".cache_creation_input_tokens_1h END,
  cache_read_input_tokens = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.cache_read_input_tokens ELSE "usage".cache_read_input_tokens END,
  total_tokens = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.total_tokens ELSE "usage".total_tokens END,
  total_input_context = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.total_input_context ELSE "usage".total_input_context END,
  input_price_per_1m = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.input_price_per_1m ELSE "usage".input_price_per_1m END,
  output_price_per_1m = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.output_price_per_1m ELSE "usage".output_price_per_1m END,
  total_cost_usd = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.total_cost_usd ELSE "usage".total_cost_usd END,
  actual_total_cost_usd = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.actual_total_cost_usd ELSE "usage".actual_total_cost_usd END,
  cache_creation_cost_usd = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.cache_creation_cost_usd ELSE "usage".cache_creation_cost_usd END,
  cache_read_cost_usd = CASE WHEN "usage".billing_status = 'pending' AND EXCLUDED.status IN ('completed','failed','cancelled') THEN EXCLUDED.cache_read_cost_usd ELSE "usage".cache_read_cost_usd END,
  client_family = CASE WHEN $2 AND $3 THEN EXCLUDED.client_family ELSE "usage".client_family END,
  websocket_mode = CASE WHEN $2 AND $3 THEN EXCLUDED.websocket_mode ELSE "usage".websocket_mode END,
  websocket_transport = CASE WHEN $2 AND $3 THEN EXCLUDED.websocket_transport ELSE "usage".websocket_transport END,
  client_ip = CASE WHEN $2 AND $3 THEN EXCLUDED.client_ip ELSE "usage".client_ip END,
  request_path = CASE WHEN $2 AND $3 THEN EXCLUDED.request_path ELSE "usage".request_path END,
  requested_reasoning_effort = CASE WHEN $2 AND $3 THEN EXCLUDED.requested_reasoning_effort ELSE "usage".requested_reasoning_effort END,
  provider_reasoning_effort = CASE WHEN $2 AND $3 THEN EXCLUDED.provider_reasoning_effort ELSE "usage".provider_reasoning_effort END,
  provider_service_tier = CASE WHEN $2 AND $3 THEN EXCLUDED.provider_service_tier ELSE "usage".provider_service_tier END,
  provider_actual_service_tier = CASE WHEN $2 AND $3 THEN EXCLUDED.provider_actual_service_tier ELSE "usage".provider_actual_service_tier END,
  client_requested_stream = CASE WHEN $2 AND $3 THEN EXCLUDED.client_requested_stream ELSE "usage".client_requested_stream END,
  usage_available = CASE WHEN $2 AND $3 THEN EXCLUDED.usage_available ELSE "usage".usage_available END,
  usage_pricing_available = CASE WHEN $2 AND $3 THEN EXCLUDED.usage_pricing_available ELSE "usage".usage_pricing_available END,
  status_code = CASE WHEN "usage".billing_status = 'pending' THEN CASE
    WHEN "usage".status IN ('completed', 'failed', 'cancelled') AND EXCLUDED.status IN ('pending', 'streaming') THEN "usage".status_code
    WHEN "usage".status = 'streaming' AND EXCLUDED.status = 'pending' THEN "usage".status_code
    WHEN "usage".status = 'streaming' AND EXCLUDED.status = 'streaming' AND EXCLUDED.status_code IS NULL THEN "usage".status_code
    WHEN EXCLUDED.status IN ('pending', 'streaming', 'completed', 'cancelled') AND EXCLUDED.status_code IS NULL THEN NULL
    ELSE COALESCE(EXCLUDED.status_code, "usage".status_code)
  END ELSE "usage".status_code END,
  error_message = CASE WHEN "usage".billing_status = 'pending' THEN CASE
    WHEN "usage".status IN ('completed', 'failed', 'cancelled') AND EXCLUDED.status IN ('pending', 'streaming') THEN "usage".error_message
    WHEN "usage".status = 'streaming' AND EXCLUDED.status = 'pending' THEN "usage".error_message
    WHEN EXCLUDED.status IN ('pending', 'streaming', 'completed', 'cancelled') THEN EXCLUDED.error_message
    ELSE COALESCE(EXCLUDED.error_message, "usage".error_message)
  END ELSE "usage".error_message END,
  error_category = CASE WHEN "usage".billing_status = 'pending' THEN CASE
    WHEN "usage".status IN ('completed', 'failed', 'cancelled') AND EXCLUDED.status IN ('pending', 'streaming') THEN "usage".error_category
    WHEN "usage".status = 'streaming' AND EXCLUDED.status = 'pending' THEN "usage".error_category
    WHEN EXCLUDED.status IN ('pending', 'streaming', 'completed', 'cancelled') THEN EXCLUDED.error_category
    ELSE COALESCE(EXCLUDED.error_category, "usage".error_category)
  END ELSE "usage".error_category END,
  response_time_ms = CASE WHEN "usage".billing_status = 'pending' THEN CASE
    WHEN "usage".status IN ('completed', 'failed', 'cancelled') AND EXCLUDED.status IN ('pending', 'streaming') THEN "usage".response_time_ms
    WHEN EXCLUDED.response_time_ms IS NULL OR EXCLUDED.response_time_ms = 0 THEN COALESCE("usage".response_time_ms, EXCLUDED.response_time_ms)
    ELSE EXCLUDED.response_time_ms
  END ELSE "usage".response_time_ms END,
  first_byte_time_ms = CASE WHEN "usage".billing_status = 'pending' THEN CASE
    WHEN "usage".status IN ('completed', 'failed', 'cancelled') AND EXCLUDED.status IN ('pending', 'streaming') THEN "usage".first_byte_time_ms
    WHEN EXCLUDED.first_byte_time_ms IS NULL OR EXCLUDED.first_byte_time_ms = 0 THEN COALESCE("usage".first_byte_time_ms, EXCLUDED.first_byte_time_ms)
    ELSE EXCLUDED.first_byte_time_ms
  END ELSE "usage".first_byte_time_ms END,
  status = CASE WHEN "usage".billing_status = 'pending' THEN CASE
    WHEN "usage".status IN ('completed', 'failed', 'cancelled') AND EXCLUDED.status IN ('pending', 'streaming') THEN "usage".status
    WHEN "usage".status = 'streaming' AND EXCLUDED.status = 'pending' THEN "usage".status
    ELSE EXCLUDED.status
  END ELSE "usage".status END,
  billing_status = CASE WHEN "usage".billing_status = 'pending' THEN EXCLUDED.billing_status ELSE "usage".billing_status END,
  finalized_at = CASE WHEN "usage".billing_status = 'pending' THEN COALESCE(EXCLUDED.finalized_at, "usage".finalized_at) ELSE "usage".finalized_at END,
  updated_at_unix_secs = CASE WHEN "usage".billing_status = 'pending' THEN
    GREATEST(
      COALESCE(NULLIF("usage".updated_at_unix_secs, 0), 0),
      COALESCE(NULLIF(EXCLUDED.updated_at_unix_secs, 0), 0),
      CAST(EXTRACT(EPOCH FROM "usage".created_at) AS BIGINT)
    )
  ELSE "usage".updated_at_unix_secs END
