UPDATE public.usage_facts
SET
  billing_status = 'pending',
  finalized_at = NULL
WHERE request_id = $1 AND created_at = (SELECT created_at FROM public.usage_request_keys WHERE request_id=$1)
  AND billing_status = 'void'
  AND status IN ('failed', 'cancelled')
