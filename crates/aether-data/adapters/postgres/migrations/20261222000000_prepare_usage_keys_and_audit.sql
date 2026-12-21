-- The partition key alone cannot enforce global request or ID uniqueness.
CREATE TABLE IF NOT EXISTS public.usage_request_keys (
    request_id varchar(100) PRIMARY KEY,
    id varchar(36) NOT NULL UNIQUE,
    created_at timestamptz NOT NULL
);
ALTER TABLE public.usage_audit_payloads
    ADD COLUMN IF NOT EXISTS cache_creation_price_per_1m numeric(20,8),
    ADD COLUMN IF NOT EXISTS cache_read_price_per_1m numeric(20,8),
    ADD COLUMN IF NOT EXISTS price_per_request numeric(20,8);
