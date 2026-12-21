-- Lock statistics rows at commit, after the transaction has finished changing facts.
CREATE CONSTRAINT TRIGGER invalidate_stats_hourly_user_totals_from_facts
AFTER INSERT OR DELETE OR UPDATE OF created_at, user_id, status, provider_name, input_tokens,
    output_tokens, total_tokens, api_format, endpoint_api_format, cache_creation_input_tokens,
    cache_creation_input_tokens_5m, cache_creation_input_tokens_1h, cache_read_input_tokens
ON public.usage_facts DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW EXECUTE FUNCTION public.invalidate_stats_hourly_user_totals_from_usage();
