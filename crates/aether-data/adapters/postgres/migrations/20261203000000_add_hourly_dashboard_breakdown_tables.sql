-- Hourly (model, provider) rollups for non-UTC whole-hour dashboard daily
-- breakdowns. Populated incrementally by the hourly stats aggregation worker
-- (including newest-first paced backfill of existing completed hours) without
-- scanning `usage` during migration startup.

-- Fail fast instead of queuing behind an active stats_hourly reader and
-- blocking subsequent readers; `migrations.rs` retries SQLSTATE 55P03.
LOCK TABLE public.stats_hourly IN ACCESS EXCLUSIVE MODE NOWAIT;

CREATE TABLE IF NOT EXISTS public.stats_hourly_model_provider (
    id character varying(36) NOT NULL,
    hour_utc timestamp with time zone NOT NULL,
    model character varying(100) NOT NULL,
    provider_name character varying(100) NOT NULL,
    total_requests bigint DEFAULT 0 NOT NULL,
    total_tokens bigint DEFAULT '0'::bigint NOT NULL,
    total_cost numeric(20,8) DEFAULT '0'::double precision NOT NULL,
    actual_total_cost numeric(20,8) DEFAULT '0'::double precision NOT NULL,
    response_time_sum_ms double precision DEFAULT '0'::double precision NOT NULL,
    response_time_samples bigint DEFAULT 0 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT stats_hourly_model_provider_pkey PRIMARY KEY (id),
    CONSTRAINT uq_stats_hourly_model_provider UNIQUE (hour_utc, model, provider_name)
);

CREATE TABLE IF NOT EXISTS public.stats_hourly_user_model_provider (
    id character varying(36) NOT NULL,
    hour_utc timestamp with time zone NOT NULL,
    user_id character varying(36) NOT NULL,
    model character varying(100) NOT NULL,
    provider_name character varying(100) NOT NULL,
    total_requests bigint DEFAULT 0 NOT NULL,
    total_tokens bigint DEFAULT '0'::bigint NOT NULL,
    total_cost numeric(20,8) DEFAULT '0'::double precision NOT NULL,
    actual_total_cost numeric(20,8) DEFAULT '0'::double precision NOT NULL,
    response_time_sum_ms double precision DEFAULT '0'::double precision NOT NULL,
    response_time_samples bigint DEFAULT 0 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT stats_hourly_user_model_provider_pkey PRIMARY KEY (id),
    CONSTRAINT uq_stats_hourly_user_model_provider UNIQUE (hour_utc, user_id, model, provider_name)
);

CREATE INDEX IF NOT EXISTS idx_stats_hourly_user_model_provider_user_hour
    ON public.stats_hourly_user_model_provider USING btree (user_id, hour_utc);

ALTER TABLE public.stats_hourly
    ADD COLUMN IF NOT EXISTS dashboard_breakdown_aggregated_at timestamp with time zone;
