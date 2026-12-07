-- Stage A: create the empty usage projections and their UTC partitions.
CREATE TABLE IF NOT EXISTS public.usage_facts (
    id varchar(36) NOT NULL,
    request_id varchar(100) NOT NULL,
    user_id varchar(36),
    api_key_id varchar(36),
    provider_id varchar(36),
    provider_name varchar(100) NOT NULL,
    provider_endpoint_id varchar(36),
    provider_api_key_id varchar(36),
    model varchar(100) NOT NULL,
    target_model varchar(100),
    request_type varchar(50),
    api_format varchar(50),
    api_family varchar(50),
    endpoint_kind varchar(50),
    endpoint_api_format varchar(50),
    provider_api_family varchar(50),
    provider_endpoint_kind varchar(50),
    client_family varchar(100),
    websocket_mode boolean,
    websocket_transport varchar(100),
    client_ip varchar(64),
    request_path varchar(1024),
    requested_reasoning_effort varchar(64),
    provider_reasoning_effort varchar(64),
    provider_service_tier varchar(64),
    provider_actual_service_tier varchar(64),
    client_requested_stream boolean,
    upstream_is_stream boolean NOT NULL,
    is_stream boolean NOT NULL,
    has_format_conversion boolean NOT NULL,
    usage_available boolean,
    usage_pricing_available boolean,
    status varchar(20) NOT NULL,
    status_code integer,
    error_category varchar(50),
    error_message varchar(512),
    response_time_ms integer,
    first_byte_time_ms integer,
    billing_status varchar(20) NOT NULL,
    wallet_id varchar(36),
    input_tokens bigint NOT NULL,
    effective_input_tokens bigint NOT NULL,
    output_tokens bigint NOT NULL,
    cache_creation_input_tokens bigint NOT NULL,
    cache_creation_input_tokens_5m bigint NOT NULL,
    cache_creation_input_tokens_1h bigint NOT NULL,
    cache_read_input_tokens bigint NOT NULL,
    total_tokens bigint NOT NULL,
    total_input_context bigint NOT NULL,
    input_price_per_1m numeric(20,8),
    output_price_per_1m numeric(20,8),
    total_cost_usd numeric(20,8) NOT NULL,
    actual_total_cost_usd numeric(20,8) NOT NULL,
    cache_creation_cost_usd numeric(20,8) NOT NULL,
    cache_read_cost_usd numeric(20,8) NOT NULL,
    created_at timestamptz NOT NULL,
    finalized_at timestamptz,
    created_at_unix_ms bigint NOT NULL,
    updated_at_unix_secs bigint NOT NULL,
    PRIMARY KEY (created_at, id),
    UNIQUE (created_at, request_id)
) PARTITION BY RANGE (created_at);

CREATE INDEX IF NOT EXISTS usage_facts_recent_idx
    ON public.usage_facts (created_at DESC, id);
CREATE INDEX IF NOT EXISTS usage_facts_user_recent_idx
    ON public.usage_facts (user_id, created_at DESC, id);
CREATE INDEX IF NOT EXISTS usage_facts_status_recent_idx
    ON public.usage_facts (status, created_at DESC, id);
CREATE INDEX IF NOT EXISTS usage_facts_provider_key_time_idx
    ON public.usage_facts (provider_api_key_id, created_at);
CREATE INDEX IF NOT EXISTS usage_facts_pending_idx
    ON public.usage_facts (created_at, request_id) WHERE status IN ('pending', 'streaming');
CREATE INDEX IF NOT EXISTS usage_facts_errors_idx
    ON public.usage_facts (created_at DESC, id)
    WHERE status IN ('failed', 'error') OR COALESCE(status_code, 0) >= 400
          OR error_message IS NOT NULL OR error_category IS NOT NULL;
CREATE INDEX IF NOT EXISTS usage_facts_settled_wallet_idx
    ON public.usage_facts (finalized_at, wallet_id)
    WHERE billing_status = 'settled' AND wallet_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.usage_audit_payloads (
    created_at timestamptz NOT NULL,
    request_id varchar(100) NOT NULL,
    request_metadata_ext jsonb,
    settlement_snapshot_schema_version varchar(20),
    settlement_snapshot jsonb,
    billing_dimensions jsonb,
    wallet_balance_before numeric(20,8),
    wallet_balance_after numeric(20,8),
    wallet_recharge_balance_before numeric(20,8),
    wallet_recharge_balance_after numeric(20,8),
    wallet_gift_balance_before numeric(20,8),
    wallet_gift_balance_after numeric(20,8),
    provider_monthly_used_usd numeric(20,8),
    billing_snapshot_schema_version varchar(20),
    billing_snapshot_status varchar(20),
    rate_multiplier numeric(10,6),
    is_free_tier boolean,
    billing_pricing_source varchar(50),
    billing_rule_id varchar(100),
    billing_rule_version varchar(50),
    updated_at timestamptz NOT NULL,
    PRIMARY KEY (created_at, request_id)
) PARTITION BY RANGE (created_at);

CREATE TABLE IF NOT EXISTS public.usage_storage_migration_state (
    migration_key text PRIMARY KEY,
    status text NOT NULL,
    oldest_migrated_created_at timestamptz,
    oldest_migrated_id varchar(36),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION public.ensure_usage_partition_for_timestamp(at_time timestamptz)
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, public
AS $function$
DECLARE
    week_start timestamp := date_trunc('week', at_time AT TIME ZONE 'UTC');
    range_start timestamptz := week_start AT TIME ZONE 'UTC';
    range_end timestamptz := (week_start + interval '7 days') AT TIME ZONE 'UTC';
    parent_name text;
    child_name text;
    missing_parents text[];
BEGIN
    -- Check parentage as well as names. Established partitions take no advisory or DDL lock.
    SELECT array_agg(parent ORDER BY parent) INTO missing_parents
    FROM unnest(ARRAY['usage_audit_payloads', 'usage_facts']) AS names(parent)
    WHERE NOT EXISTS (
        SELECT 1
        FROM pg_inherits
        WHERE inhparent = to_regclass(format('public.%I', parent))
          AND inhrelid = to_regclass(format(
              'public.%I', parent || '_' || to_char(week_start, 'YYYYMMDD')
          ))
    );

    IF missing_parents IS NULL THEN
        RETURN;
    END IF;

    -- Serialize only partition DDL. ATTACH permits concurrent writes to the parents.
    PERFORM pg_advisory_xact_lock(1062196347, 771);
    FOREACH parent_name IN ARRAY missing_parents LOOP
        child_name := parent_name || '_' || to_char(week_start, 'YYYYMMDD');
        IF EXISTS (
            SELECT 1 FROM pg_inherits
            WHERE inhparent = to_regclass(format('public.%I', parent_name))
              AND inhrelid = to_regclass(format('public.%I', child_name))
        ) THEN
            CONTINUE;
        END IF;

        EXECUTE format(
            'CREATE TABLE public.%I (LIKE public.%I INCLUDING CONSTRAINTS INCLUDING INDEXES)',
            child_name, parent_name
        );
        EXECUTE format(
            'ALTER TABLE public.%I ATTACH PARTITION public.%I FOR VALUES FROM (%L) TO (%L)',
            parent_name, child_name, range_start, range_end
        );
    END LOOP;
END;
$function$;

CREATE OR REPLACE FUNCTION public.ensure_usage_partitions_for_range(
    start_time timestamptz, end_time timestamptz
)
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, public
AS $function$
BEGIN
    IF end_time < start_time THEN
        RAISE EXCEPTION 'usage partition range ends before it starts';
    END IF;
    PERFORM public.ensure_usage_partition_for_timestamp(week_start AT TIME ZONE 'UTC')
    FROM generate_series(
        date_trunc('week', start_time AT TIME ZONE 'UTC'),
        date_trunc('week', end_time AT TIME ZONE 'UTC'),
        interval '7 days'
    ) AS weeks(week_start);
END;
$function$;

SELECT public.ensure_usage_partitions_for_range(now(), now() + interval '504 hours');
