import apiClient from './client'
import { getClientDeviceId } from '@/utils/deviceId'
import { getApiUrl } from '@/utils/url'

export type RecapFamily = 'GPT' | 'DeepSeek' | 'Claude' | 'Gemini'

export interface RecapBlessing {
  id: string
  year: number
  user_id?: string | null
  author_name: string
  avatar_char: string
  is_anonymous: boolean
  content: string
  created_at: string
}

export interface RecapBlessingListResponse {
  items: RecapBlessing[]
}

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

export async function getRecapBlessings(
  year: number = DEFAULT_RECAP_YEAR,
  signal?: AbortSignal
): Promise<RecapBlessing[]> {
  const response = await apiClient.get<RecapBlessingListResponse>(
    `/api/users/me/recap/${year}/blessings`,
    { signal }
  )
  if (!Array.isArray(response.data?.items)) return []
  return response.data.items
    .map(item => normalizeRecapBlessing(item))
    .filter((item): item is RecapBlessing => item !== null)
}

export async function createRecapBlessing(
  year: number = DEFAULT_RECAP_YEAR,
  content: string,
  isAnonymous = false,
  signal?: AbortSignal
): Promise<RecapBlessing> {
  const response = await apiClient.post<RecapBlessing>(
    `/api/users/me/recap/${year}/blessings`,
    { content, is_anonymous: isAnonymous },
    { signal }
  )
  const normalized = normalizeRecapBlessing(response.data)
  if (!normalized) {
    throw new Error('Invalid recap blessing response')
  }
  return normalized
}

function resolveFirstChar(text: unknown, fallback: string): string {
  if (typeof text !== 'string') return fallback
  const trimmed = text.trim()
  if (!trimmed) return fallback
  const first = Array.from(trimmed)[0]
  if (!first) return fallback
  return /[a-z]/.test(first) ? first.toUpperCase() : first
}

function normalizeRecapBlessing(value: unknown): RecapBlessing | null {
  if (!value || typeof value !== 'object') return null
  const rec = value as Record<string, unknown>
  const id = typeof rec.id === 'string' ? rec.id.trim() : ''
  const content = typeof rec.content === 'string' ? rec.content.trim() : ''
  if (!id || !content) return null

  const isAnonymous = Boolean(rec.is_anonymous)
  const rawAuthor = typeof rec.author_name === 'string' ? rec.author_name.trim() : ''
  const authorName = isAnonymous ? (rawAuthor || '匿名伙伴') : rawAuthor
  if (!isAnonymous && !authorName) return null

  const avatarChar = isAnonymous
    ? '匿'
    : resolveFirstChar(rec.avatar_char, resolveFirstChar(authorName, '伙'))

  const userId = typeof rec.user_id === 'string' && rec.user_id.trim().length > 0
    ? rec.user_id.trim()
    : null
  const year = typeof rec.year === 'number' && Number.isFinite(rec.year)
    ? rec.year
    : DEFAULT_RECAP_YEAR
  const createdAt = typeof rec.created_at === 'string' ? rec.created_at : ''

  return {
    id,
    year,
    user_id: userId,
    author_name: authorName,
    avatar_char: avatarChar,
    is_anonymous: isAnonymous,
    content,
    created_at: createdAt,
  }
}

/**
 * 解析单条 SSE 事件块，仅提取合法的 blessing 事件载荷；忽略心跳/注释/无关事件。
 */
export function parseRecapBlessingSseEvent(rawBlock: string): RecapBlessing | null {
  const normalized = rawBlock.replace(/\r\n/g, '\n').trim()
  if (!normalized) return null

  let eventName = ''
  const dataLines: string[] = []

  for (const line of normalized.split('\n')) {
    if (!line || line.startsWith(':')) continue
    const colonIdx = line.indexOf(':')
    const field = colonIdx === -1 ? line : line.slice(0, colonIdx)
    let value = colonIdx === -1 ? '' : line.slice(colonIdx + 1)
    if (value.startsWith(' ')) value = value.slice(1)

    if (field === 'event') {
      eventName = value.trim()
    } else if (field === 'data') {
      dataLines.push(value)
    }
  }

  if (eventName && eventName !== 'blessing' && eventName !== 'message') {
    return null
  }
  if (dataLines.length === 0) return null

  try {
    const parsed: unknown = JSON.parse(dataLines.join('\n'))
    return normalizeRecapBlessing(parsed)
  } catch {
    return null
  }
}

export interface StreamRecapBlessingsOptions {
  year?: number
  signal: AbortSignal
  onBlessing: (blessing: RecapBlessing) => void
  /** SSE 连接首次建立或每次断线重连就绪时触发，用于补拉列表按 id 去重合并 */
  onReady?: () => void
  fetchImpl?: typeof fetch
  getToken?: () => string | null
  restoreSession?: () => Promise<string>
  reconnectDelayMs?: number
}

function sleepAbortable(ms: number, signal: AbortSignal): Promise<void> {
  if (signal.aborted || ms <= 0) return Promise.resolve()
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort)
      resolve()
    }, ms)
    const onAbort = () => {
      clearTimeout(timer)
      signal.removeEventListener('abort', onAbort)
      resolve()
    }
    signal.addEventListener('abort', onAbort, { once: true })
  })
}

/**
 * 使用 fetch() + ReadableStream 订阅 Card 06 实时祝福 SSE 流：
 * - 携带内存态 Bearer Token 与 X-Client-Device-Id（原生 EventSource 无法附带自定义 Header）；
 * - 404/403/405/501 时静默停止并降级内置弹幕；断线时指数退避重连，signal.abort() 立即释放连接。
 */
export async function streamRecapBlessings(options: StreamRecapBlessingsOptions): Promise<void> {
  const {
    year = DEFAULT_RECAP_YEAR,
    signal,
    onBlessing,
    onReady,
    fetchImpl = fetch,
    getToken = () => apiClient.getToken(),
    restoreSession = () => apiClient.restoreSession(),
    reconnectDelayMs = 2000,
  } = options

  const url = getApiUrl(`/api/users/me/recap/${year}/blessings/stream`)
  let attempt = 0
  let authRefreshed = false

  while (!signal.aborted) {
    let reader: ReadableStreamDefaultReader<Uint8Array> | null = null
    try {
      const headers: Record<string, string> = {
        Accept: 'text/event-stream',
        'Cache-Control': 'no-cache',
        'X-Client-Device-Id': getClientDeviceId(),
      }
      const token = getToken()
      if (token) {
        headers.Authorization = `Bearer ${token}`
      }

      const response = await fetchImpl(url, {
        method: 'GET',
        headers,
        credentials: 'include',
        signal,
      })

      if (signal.aborted) return

      if (response.status === 401 && !authRefreshed) {
        authRefreshed = true
        try {
          await restoreSession()
          continue
        } catch {
          return
        }
      }

      if (
        response.status === 404
        || response.status === 403
        || response.status === 405
        || response.status === 501
      ) {
        return
      }

      if (!response.ok || !response.body) {
        attempt += 1
        const delay = Math.min(15_000, reconnectDelayMs * (2 ** Math.min(attempt - 1, 3)))
        await sleepAbortable(delay, signal)
        continue
      }

      attempt = 0
      authRefreshed = false
      onReady?.()
      reader = response.body.getReader()
      const decoder = new TextDecoder('utf-8')
      let buffer = ''

      while (!signal.aborted) {
        const { value, done } = await reader.read()
        if (done) break
        buffer += decoder.decode(value, { stream: true })
        const normalized = buffer.replace(/\r\n/g, '\n')
        const blocks = normalized.split('\n\n')
        buffer = blocks.pop() ?? ''

        for (const block of blocks) {
          const blessing = parseRecapBlessingSseEvent(block)
          if (blessing) {
            onBlessing(blessing)
          }
        }
      }

      if (!signal.aborted && buffer.trim()) {
        const trailing = parseRecapBlessingSseEvent(buffer)
        if (trailing) onBlessing(trailing)
      }
    } catch {
      if (signal.aborted) return
    } finally {
      if (reader) {
        try {
          await reader.cancel()
        } catch {
          // Ignore stream cancellation error on teardown
        }
      }
    }

    if (signal.aborted) return
    attempt += 1
    const delay = Math.min(15_000, reconnectDelayMs * (2 ** Math.min(attempt - 1, 3)))
    await sleepAbortable(delay, signal)
  }
}
