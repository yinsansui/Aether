-- Stage C: serve billing facts from the weekly usage projection.
CREATE INDEX IF NOT EXISTS usage_facts_id_idx ON public.usage_facts (id);
CREATE INDEX IF NOT EXISTS usage_facts_request_id_idx ON public.usage_facts (request_id);

CREATE OR REPLACE VIEW public.usage_billing_facts AS
SELECT
  f.id,
  f.request_id,
  f.user_id,
  f.api_key_id,
  u.username AS username,
  ak.name::varchar(200) AS api_key_name,
  f.provider_name,
  f.model,
  f.target_model,
  f.provider_id,
  f.provider_endpoint_id,
  f.provider_api_key_id,
  f.request_type,
  f.api_format,
  f.api_family,
  f.endpoint_kind,
  f.endpoint_api_format,
  f.provider_api_family,
  f.provider_endpoint_kind,
  f.has_format_conversion,
  f.is_stream,
  f.status_code,
  f.error_message::text AS error_message,
  f.error_category,
  f.response_time_ms,
  f.first_byte_time_ms,
  f.status,
  f.billing_status,
  f.created_at,
  f.finalized_at,
  f.input_tokens,
  f.effective_input_tokens,
  f.output_tokens,
  f.cache_creation_input_tokens,
  f.cache_creation_input_tokens_5m,
  f.cache_creation_input_tokens_1h,
  f.cache_read_input_tokens,
  f.total_tokens,
  f.total_input_context,
  0::double precision AS input_cost_usd,
  0::double precision AS output_cost_usd,
  f.cache_creation_cost_usd::double precision AS cache_creation_cost_usd,
  f.cache_read_cost_usd::double precision AS cache_read_cost_usd,
  f.total_cost_usd::double precision AS total_cost_usd,
  f.actual_total_cost_usd::double precision AS actual_total_cost_usd,
  f.output_price_per_1m::double precision AS output_price_per_1m,
  f.input_price_per_1m::double precision AS input_price_per_1m,
  NULL::double precision AS cache_creation_price_per_1m,
  NULL::double precision AS cache_read_price_per_1m,
  NULL::double precision AS price_per_request,
  NULL::varchar(50) AS billing_pricing_source,
  NULL::varchar(100) AS billing_rule_id,
  NULL::varchar(50) AS billing_rule_version,
  f.upstream_is_stream
FROM public.usage_facts AS f
LEFT JOIN public.users AS u ON u.id = f.user_id
LEFT JOIN public.api_keys AS ak ON ak.id = f.api_key_id;

COMMENT ON VIEW public.usage_billing_facts IS
  'Canonical billing read model over usage_facts and current identities, with no dependency on public.usage. Input/output cost columns are zero-valued compatibility placeholders.';
COMMENT ON COLUMN public.usage_billing_facts.upstream_is_stream IS
  'Resolved upstream stream mode materialized in usage_facts.';
COMMENT ON COLUMN public.usage_billing_facts.cache_creation_price_per_1m IS
  'Reserved for view compatibility. Read audit detail for historical pricing.';
COMMENT ON COLUMN public.usage_billing_facts.cache_read_price_per_1m IS
  'Reserved for view compatibility. Read audit detail for historical pricing.';
COMMENT ON COLUMN public.usage_billing_facts.price_per_request IS
  'Reserved for view compatibility. Read audit detail for historical pricing.';
COMMENT ON COLUMN public.usage_billing_facts.billing_pricing_source IS
  'Reserved for view compatibility. Read usage_audit_payloads for historical pricing.';
COMMENT ON COLUMN public.usage_billing_facts.billing_rule_id IS
  'Reserved for view compatibility. Read usage_audit_payloads for historical pricing.';
COMMENT ON COLUMN public.usage_billing_facts.billing_rule_version IS
  'Reserved for view compatibility. Read usage_audit_payloads for historical pricing.';
