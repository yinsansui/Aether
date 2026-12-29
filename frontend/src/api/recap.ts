import apiClient from './client'

export type RecapFamily = 'GPT' | 'DeepSeek' | 'Claude' | 'Gemini'

export interface RecapCost {
  official_with_cache: number
  official_no_cache: number
  actual_paid: number
  net_saved: number
  /** 比值（0..1+），官网价为 0 时为 null；展示折数 = (discount_ratio * 10).toFixed(2) */
  discount_ratio: number | null
}

export interface RecapModelUsage {
  model: string
  requests: number
  tokens: number
}

export interface RecapModelBill extends RecapModelUsage {
  actual_paid: number
  official_price: number
}

export interface RecapMonthlyModels {
  ym: string
  total_requests: number
  total_tokens: number
  lead_model: string | null
  lead_family: RecapFamily | null
  /** 0..100 百分比 */
  lead_share_pct: number
  models: RecapModelUsage[]
}

export interface RecapDailyPoint {
  date: string
  requests: number
  tokens: number
}

export interface RecapPeakDay {
  date: string
  requests: number
  total_tokens: number
  output_tokens: number
  top_model: string | null
  top_model_requests: number
}

export interface RecapStreak {
  len: number
  start_date: string | null
  end_date: string | null
}

export interface RecapRank {
  total_users: number
  beat_users: number
  /** 仅 Top 20 返回精确名次，其余为 null */
  exact_rank: number | null
  /** 0..100 正向超越百分比 */
  percentile: number
}

export interface RecapHighlights {
  late_night_reqs: number
  latest_late_night_hour: string | null
  late_night_companions: number | null
  max_context: number | null
  ws_reqs: number | null
  /** 0..100 百分比，样本不足或超时为 null */
  deep_thinking_pct: number | null
  deep_thinking_samples: number
}

export interface RecapCompanyFamilyTotal {
  family: RecapFamily
  requests: number
  tokens: number
  /** 0..100 百分比 */
  share_pct: number
}

export interface RecapCompanyMonthlyShare {
  ym: string
  gpt_pct: number
  deepseek_pct: number
  claude_pct: number
  gemini_pct: number
}

export interface RecapAdminProvider {
  provider_name: string
  requests: number
  tokens: number
  actual_cost: number
}

export interface RecapAdminOnly {
  fallback_count: number
  providers: RecapAdminProvider[]
}

export interface AnnualRecapResponse {
  year: number
  computed_at: string
  has_data: boolean
  identity: {
    user_id: string
    username: string
    display_name: string | null
    is_admin: boolean
  }
  personal: {
    summary: {
      first_date: string | null
      last_date: string | null
      active_days: number
      total_requests: number
      success_requests: number
      input_tokens: number
      output_tokens: number
      cache_read_tokens: number
      total_tokens: number
      /** 比值 0..1，展示百分比需 * 100 */
      cache_hit_rate: number
    }
    top_family: RecapFamily | null
    top_model: string | null
    streak: RecapStreak
    peak_day: RecapPeakDay | null
    monthly_models: RecapMonthlyModels[]
    billing: RecapCost & {
      model_bills: RecapModelBill[]
    }
    rank: RecapRank
    daily_curve: RecapDailyPoint[]
    highlights: RecapHighlights
  }
  company: RecapCost & {
    first_date: string | null
    last_date: string | null
    active_users: number
    total_requests: number
    total_tokens: number
    family_totals: RecapCompanyFamilyTotal[]
    monthly_family_shares: RecapCompanyMonthlyShare[]
  }
  /** 仅 admin 角色返回；普通用户和 audit_admin 为 undefined/null */
  admin_only?: RecapAdminOnly | null
}

export interface RecapPreviewTarget {
  userId?: string
  username?: string
}

export const DEFAULT_RECAP_YEAR = 2026
export const MIN_RECAP_YEAR = 2024
export const MAX_RECAP_YEAR = 2030

export function normalizeRecapQueryValue(raw: unknown): string | undefined {
  const first = Array.isArray(raw) ? raw[0] : raw
  if (typeof first !== 'string') return undefined
  const trimmed = first.trim()
  return trimmed.length > 0 ? trimmed : undefined
}

export function buildRecapRequestParams(
  target?: RecapPreviewTarget
): { user_id?: string; username?: string } | undefined {
  if (!target) return undefined
  const userId = normalizeRecapQueryValue(target.userId)
  const username = normalizeRecapQueryValue(target.username)
  if (!userId && !username) return undefined
  const params: { user_id?: string; username?: string } = {}
  if (userId) params.user_id = userId
  if (username) params.username = username
  return params
}

export async function getMyAnnualRecap(
  year: number = DEFAULT_RECAP_YEAR,
  signal?: AbortSignal,
  target?: RecapPreviewTarget
): Promise<AnnualRecapResponse> {
  const params = buildRecapRequestParams(target)
  const response = await apiClient.get<AnnualRecapResponse>(
    `/api/users/me/recap/${year}`,
    params ? { signal, params } : { signal }
  )
  return response.data
}
