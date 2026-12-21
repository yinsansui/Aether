    DO UPDATE SET
  user_id = COALESCE(EXCLUDED.user_id, "usage".user_id),
  api_key_id = COALESCE(EXCLUDED.api_key_id, "usage".api_key_id),
  provider_name = EXCLUDED.provider_name,
  model = EXCLUDED.model,
  target_model = COALESCE(EXCLUDED.target_model, "usage".target_model),
  provider_id = COALESCE(EXCLUDED.provider_id, "usage".provider_id),
  provider_endpoint_id = COALESCE(EXCLUDED.provider_endpoint_id, "usage".provider_endpoint_id),
  provider_api_key_id = COALESCE(EXCLUDED.provider_api_key_id, "usage".provider_api_key_id),
  request_type = COALESCE(EXCLUDED.request_type, "usage".request_type),
  api_format = COALESCE(EXCLUDED.api_format, "usage".api_format),
  api_family = COALESCE(EXCLUDED.api_family, "usage".api_family),
  endpoint_kind = COALESCE(EXCLUDED.endpoint_kind, "usage".endpoint_kind),
  endpoint_api_format = COALESCE(EXCLUDED.endpoint_api_format, "usage".endpoint_api_format),
  provider_api_family = COALESCE(EXCLUDED.provider_api_family, "usage".provider_api_family),
  provider_endpoint_kind = COALESCE(EXCLUDED.provider_endpoint_kind, "usage".provider_endpoint_kind),
  has_format_conversion = CASE WHEN $2 THEN EXCLUDED.has_format_conversion ELSE "usage".has_format_conversion END,
  is_stream = TRUE,
  upstream_is_stream = CASE WHEN (SELECT metadata->>'upstream_is_stream' FROM input WHERE request_id=EXCLUDED.request_id) IN ('true','false')
      THEN EXCLUDED.upstream_is_stream ELSE "usage".upstream_is_stream END,
  status_code = COALESCE(EXCLUDED.status_code, "usage".status_code),
  response_time_ms = CASE
    WHEN EXCLUDED.response_time_ms IS NULL OR EXCLUDED.response_time_ms = 0
      THEN "usage".response_time_ms
    ELSE EXCLUDED.response_time_ms
  END,
  first_byte_time_ms = CASE
    WHEN "usage".first_byte_time_ms IS NOT NULL AND "usage".first_byte_time_ms <> 0
      THEN "usage".first_byte_time_ms
    WHEN EXCLUDED.first_byte_time_ms IS NULL OR EXCLUDED.first_byte_time_ms = 0
      THEN "usage".first_byte_time_ms
    ELSE EXCLUDED.first_byte_time_ms
  END,
  status = 'streaming',
  updated_at_unix_secs = GREATEST(
    COALESCE(NULLIF("usage".updated_at_unix_secs, 0), 0),
    COALESCE(NULLIF(EXCLUDED.updated_at_unix_secs, 0), 0),
    CAST(EXTRACT(EPOCH FROM "usage".created_at) AS BIGINT)
  )
WHERE "usage".billing_status = 'pending'
  AND ("usage".user_id IS NULL OR "usage".user_id = EXCLUDED.user_id)
  AND "usage".status IN ('pending', 'streaming')
  AND "usage".finalized_at IS NULL
  AND EXCLUDED.updated_at_unix_secs >= COALESCE(
    NULLIF("usage".updated_at_unix_secs, 0),
    CAST(EXTRACT(EPOCH FROM "usage".created_at) AS BIGINT)
  )
