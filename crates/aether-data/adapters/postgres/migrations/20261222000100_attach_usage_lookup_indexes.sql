-- On large databases prebuild matching leaf indexes concurrently before prepare.
CREATE INDEX IF NOT EXISTS usage_facts_api_key_terminal_time_idx
    ON public.usage_facts (api_key_id, created_at DESC)
    WHERE status NOT IN ('pending', 'streaming');
CREATE INDEX IF NOT EXISTS usage_facts_wallet_present_idx
    ON public.usage_facts (wallet_id) WHERE wallet_id IS NOT NULL;
