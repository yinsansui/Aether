)
SELECT page.*,
  NULLIF(jsonb_strip_nulls(jsonb_build_object(
    'end_to_end_time_ms', audit.request_metadata_ext->'end_to_end_time_ms',
    'end_to_end_first_byte_time_ms', audit.request_metadata_ext->'end_to_end_first_byte_time_ms'
  )), '{}'::jsonb) AS list_timings,
  COALESCE(NULLIF(audit.rate_multiplier, 1), pricing.rate_multiplier,
           CASE WHEN audit.settlement_snapshot IS NOT NULL THEN audit.rate_multiplier END)::double precision
    AS settlement_rate_multiplier,
  COALESCE(audit.is_free_tier, pricing.is_free_tier) AS settlement_is_free_tier,
  pricing.cache_creation_price_per_1m::double precision AS settlement_cache_creation_price_per_1m,
  pricing.cache_read_price_per_1m::double precision AS settlement_cache_read_price_per_1m,
  audit.settlement_snapshot->'resolved_variables' AS settlement_resolved_prices,
  CASE WHEN audit.settlement_snapshot #> '{pricing_snapshot,time_pricing}' IS NOT NULL
    THEN jsonb_build_object('pricing_snapshot', jsonb_build_object('time_pricing',
      audit.settlement_snapshot #> '{pricing_snapshot,time_pricing}'))
  END AS settlement_snapshot
FROM page
LEFT JOIN LATERAL (
  SELECT request_metadata_ext, settlement_snapshot, rate_multiplier, is_free_tier
  FROM public.usage_audit_payloads
  WHERE created_at = page.created_at AND request_id = page.request_id
  LIMIT 1
) AS audit ON true
LEFT JOIN LATERAL (
  SELECT rate_multiplier, is_free_tier, cache_creation_price_per_1m, cache_read_price_per_1m
  FROM public.usage_settlement_snapshots WHERE request_id = page.request_id
  LIMIT 1
) AS pricing ON true
