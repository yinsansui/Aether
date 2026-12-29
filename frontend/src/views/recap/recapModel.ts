import type {
  AnnualRecapResponse,
  RecapCost,
  RecapDailyPoint,
  RecapFamily,
  RecapModelBill,
  RecapMonthlyModels,
  RecapPeakDay,
  RecapRank,
  RecapStreak,
} from '@/api/recap'
import { DEFAULT_RECAP_YEAR, MAX_RECAP_YEAR, MIN_RECAP_YEAR } from '@/api/recap'

export type CompanionKey = 'gpt-astra' | 'gpt' | 'deepseek' | 'claude' | 'gemini'

export interface ClassicBook {
  id: string
  title: string
  shortTitle: string
  wordsLabel: string
  unit: string
  tokens: number
  spineA: string
  spineB: string
  band: string
  tier: string
}

export interface PickedClassicBook extends ClassicBook {
  count: number
  rawCount: number
}

export interface OutputBookMilestone {
  hasFullBook: boolean
  estimatedWords: number
  washiNote: string
}

export interface ModelBillDisplayItem extends RecapModelBill {
  share: number
  barPct: number
  color: string
}

export interface ModelBillDisplay {
  top: ModelBillDisplayItem[]
  others: ModelBillDisplayItem[]
  othersPaid: number
  othersOfficial: number
  othersBarPct: number
}

export interface SeasonFamilyShares {
  DeepSeek: number
  GPT: number
  Claude: number
  Gemini: number
}

export interface SeasonColumn {
  ym: string
  monthLabel: string
  totalRequests: number
  leadModel: string | null
  leadFamily: RecapFamily | null
  familyReqs: SeasonFamilyShares
  note: string
  badge: string
  badgeClass: 'badge-lake' | 'badge-apricot' | 'badge-rose' | 'badge-indigo' | 'badge-neutral'
}

export interface HeatmapCell {
  iso: string
  col: number
  row: number
  requests: number
  tokens: number
  level: 0 | 1 | 2 | 3 | 4
  isPeak: boolean
  isStreakStart: boolean
  isPadding: boolean
}

export interface HeatmapMonthLabel {
  month: number
  label: string
  col: number
}

export interface HeatmapCalendar {
  cells: HeatmapCell[]
  weeks: number
  activeSpanDays: number
  monthLabels: HeatmapMonthLabel[]
  spanTitle: string
  pitch: number
  radius: number
  startX: number
  startY: number
  svgWidth: number
  svgHeight: number
}

export interface RankDisplay {
  hasUsers: boolean
  showingExact: boolean
  primary: string
  percentileText: string
}

export interface PostcardCanvasLayout {
  width: number
  height: number
  scale: number
  isSpacious: boolean
}

export interface WheelPagerGuardOptions {
  cooldownMs?: number
  silenceUnlockMs?: number
  threshold?: number
  gestureWindowMs?: number
}

export interface WheelPagerGuard {
  consume: (
    delta: number,
    nowMs: number,
    canStep: (step: -1 | 1) => boolean
  ) => -1 | 0 | 1
  reset: () => void
}

const POSTCARD_BASE_UNIT = 180 // 900 x 540
const POSTCARD_STANDARD_UNIT = 208 // 1040 x 624
const POSTCARD_WIDE_UNIT = 216 // 1080 x 648

/**
 * 归一化 WheelEvent.deltaMode（0=px, 1=line*32, 2=page*viewportSize），
 * 确保按行/按页滚轮设备与触控板一致触发翻页。
 */
export function normalizeWheelDelta(
  delta: number,
  deltaMode: number,
  pageSize = 800
): number {
  if (!Number.isFinite(delta) || delta === 0) return 0
  if (deltaMode === 1) return delta * 32
  if (deltaMode === 2) return delta * Math.max(320, safeNonNegative(pageSize))
  return delta
}

/**
 * 滚轮翻页防惯性守卫：
 * - 触发翻页后锁定本次惯性尾流，需滚轮事件静默间隔 >= silenceUnlockMs（默认 200ms）且超过冷却期（默认 450ms）才解锁；
 * - 仅当 canStep(step) 为 true（页码实际可变更）时才进入冷却锁定，首尾边界不锁住反向翻页。
 */
export function createWheelPagerGuard(options: WheelPagerGuardOptions = {}): WheelPagerGuard {
  const cooldownMs = options.cooldownMs ?? 450
  const silenceUnlockMs = options.silenceUnlockMs ?? 200
  const threshold = options.threshold ?? 24
  const gestureWindowMs = options.gestureWindowMs ?? 160

  let locked = false
  let cooldownUntil = 0
  let lastEventAt = Number.NEGATIVE_INFINITY
  let accumDelta = 0

  return {
    consume(delta, nowMs, canStep) {
      if (!Number.isFinite(delta) || delta === 0) return 0

      const gap = nowMs - lastEventAt
      lastEventAt = nowMs

      if (locked) {
        if (gap >= silenceUnlockMs && nowMs >= cooldownUntil) {
          locked = false
          accumDelta = 0
        } else {
          accumDelta = 0
          return 0
        }
      }

      if (
        gap > gestureWindowMs
        || (accumDelta !== 0 && Math.sign(delta) !== Math.sign(accumDelta))
      ) {
        accumDelta = 0
      }

      accumDelta += delta
      if (Math.abs(accumDelta) < threshold) {
        return 0
      }

      const step: -1 | 1 = accumDelta > 0 ? 1 : -1
      accumDelta = 0

      if (!canStep(step)) {
        return 0
      }

      locked = true
      cooldownUntil = nowMs + cooldownMs
      return step
    },
    reset() {
      locked = false
      cooldownUntil = 0
      lastEventAt = Number.NEGATIVE_INFINITY
      accumDelta = 0
    },
  }
}

/**
 * 计算明信片 5:3 整数像素画布尺寸：
 * - 桌面端目标 1040×624（宽屏/高屏上限 1080×648），静止态 1:1 整数像素渲染（scale = 1）；
 * - 中等笔记本视口按 5:3 整数倍自适应收缩至不低于 900×540，依然保持 scale = 1 零模糊；
 * - 仅在小屏视口低于 900×540 可用空间时优雅降级使用 scale 缩放。
 */
export function computePostcardCanvasLayout(
  viewportWidth: number,
  viewportHeight: number
): PostcardCanvasLayout {
  const vw = Math.max(320, Math.floor(safeNonNegative(viewportWidth)))
  const vh = Math.max(320, Math.floor(safeNonNegative(viewportHeight)))

  const padX = vw < 720 ? 96 : 156
  const reserveY = 169
  const availW = Math.max(240, vw - padX)
  const availH = Math.max(180, vh - reserveY)

  const maxUnit = vw >= 1680 && vh >= 880 ? POSTCARD_WIDE_UNIT : POSTCARD_STANDARD_UNIT
  const fitUnit = Math.floor(Math.min(availW / 5, availH / 3))

  if (fitUnit >= POSTCARD_BASE_UNIT) {
    const unit = Math.min(maxUnit, fitUnit)
    const width = unit * 5
    const height = unit * 3
    return {
      width,
      height,
      scale: 1,
      isSpacious: width >= 1000,
    }
  }

  const baseW = POSTCARD_BASE_UNIT * 5
  const baseH = POSTCARD_BASE_UNIT * 3
  const scale = Math.min(1, availW / baseW, availH / baseH)
  return {
    width: baseW,
    height: baseH,
    scale,
    isSpacious: false,
  }
}

/**
 * 判断给定容器内是否存在打开的对话框或弹层（如 Card 03 其他模型弹层）。
 */
export function hasOpenRecapDialog(container: EventTarget | null): boolean {
  return (
    typeof Element !== 'undefined'
    && container instanceof Element
    && container.querySelector('[role="dialog"], .others-popover-backdrop') !== null
  )
}

/**
 * 判断滚轮事件是否应由页面弹层、管理员展开抽屉或内部可滚动容器消费，避免翻页抢占滚动条。
 */
export function canScrollableElementConsumeWheel(
  target: EventTarget | null,
  boundary: EventTarget | null,
  deltaX: number,
  deltaY: number
): boolean {
  if (hasOpenRecapDialog(boundary)) {
    return true
  }

  if (typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) {
    return false
  }
  const verticalDominant = Math.abs(deltaY) >= Math.abs(deltaX)
  let node: HTMLElement | null = target

  while (node && node !== boundary) {
    if (
      node.getAttribute('role') === 'dialog'
      || node.classList.contains('others-popover-backdrop')
      || node.classList.contains('admin-drawer')
    ) {
      return true
    }

    const style = typeof window !== 'undefined' ? window.getComputedStyle(node) : null
    if (verticalDominant && deltaY !== 0) {
      const ovY = style?.overflowY ?? ''
      const scrollableY = (ovY === 'auto' || ovY === 'scroll' || ovY === 'overlay')
        && node.scrollHeight > node.clientHeight + 1
      if (scrollableY) {
        if (deltaY > 0 && node.scrollTop + node.clientHeight < node.scrollHeight - 1) {
          return true
        }
        if (deltaY < 0 && node.scrollTop > 1) {
          return true
        }
      }
    } else if (!verticalDominant && deltaX !== 0) {
      const ovX = style?.overflowX ?? ''
      const scrollableX = (ovX === 'auto' || ovX === 'scroll' || ovX === 'overlay')
        && node.scrollWidth > node.clientWidth + 1
      if (scrollableX) {
        if (deltaX > 0 && node.scrollLeft + node.clientWidth < node.scrollWidth - 1) {
          return true
        }
        if (deltaX < 0 && node.scrollLeft > 1) {
          return true
        }
      }
    }
    node = node.parentElement
  }

  return false
}

export const CLASSICS_CATALOG: readonly ClassicBook[] = [
  {
    id: 'prince',
    title: '《小王子》',
    shortTitle: '《小王子》',
    wordsLabel: '3 万字 / 本',
    unit: '本',
    tokens: 45_000,
    spineA: '#5D9CEC',
    spineB: '#3F7BCE',
    band: '#F5D88E',
    tier: '轻巧起步',
  },
  {
    id: 'tolive',
    title: '《活着》',
    shortTitle: '《活着》',
    wordsLabel: '12 万字 / 本',
    unit: '本',
    tokens: 180_000,
    spineA: '#9B8269',
    spineB: '#7A634D',
    band: '#EFE2CD',
    tier: '经典长篇',
  },
  {
    id: 'fortress',
    title: '《围城》',
    shortTitle: '《围城》',
    wordsLabel: '23 万字 / 本',
    unit: '本',
    tokens: 345_000,
    spineA: '#548C74',
    spineB: '#3C6E58',
    band: '#E8DFC5',
    tier: '厚重名作',
  },
  {
    id: 'redchamber',
    title: '《红楼梦》',
    shortTitle: '《红楼梦》',
    wordsLabel: '73 万字 / 本',
    unit: '本',
    tokens: 1_095_000,
    spineA: '#C25E6F',
    spineB: '#9E4253',
    band: '#F4D8A8',
    tier: '传世巨著',
  },
  {
    id: 'threebody',
    title: '《三体》三部曲全集',
    shortTitle: '《三体》三部曲',
    wordsLabel: '88 万字 / 套',
    unit: '套',
    tokens: 1_320_000,
    spineA: '#3E6EA8',
    spineB: '#284E7D',
    band: '#98C4F0',
    tier: '科幻史诗',
  },
  {
    id: 'harry',
    title: '《哈利·波特》全 7 册',
    shortTitle: '《哈利·波特》全 7 册',
    wordsLabel: '180 万字 / 套',
    unit: '套',
    tokens: 2_700_000,
    spineA: '#7B5EA7',
    spineB: '#5B4085',
    band: '#F2CA74',
    tier: '七册大套',
  },
  {
    id: 'fourclassics',
    title: '《四大名著》全套',
    shortTitle: '《四大名著》全套',
    wordsLabel: '310 万字 / 套',
    unit: '套',
    tokens: 4_650_000,
    spineA: '#C2594B',
    spineB: '#9B3E32',
    band: '#F5D08A',
    tier: '镇馆合集',
  },
  {
    id: 'jinyong',
    title: '《金庸武侠全集》',
    shortTitle: '《金庸武侠全集》',
    wordsLabel: '1,000 万字 / 套',
    unit: '套',
    tokens: 15_000_000,
    spineA: '#C98A32',
    spineB: '#9E681E',
    band: '#FFF0C4',
    tier: '十五部全集',
  },
] as const

const BOOK_BY_ID: Record<string, ClassicBook> = Object.fromEntries(
  CLASSICS_CATALOG.map(book => [book.id, book])
)

export function safeNumber(value: unknown, fallback = 0): number {
  const num = typeof value === 'number' ? value : Number(value)
  return Number.isFinite(num) ? num : fallback
}

export function safeNonNegative(value: unknown): number {
  return Math.max(0, safeNumber(value, 0))
}

export function parseRecapYear(raw: unknown): number {
  if (raw === undefined || raw === null || raw === '') return DEFAULT_RECAP_YEAR
  const text = Array.isArray(raw) ? String(raw[0] ?? '') : String(raw)
  if (!/^\d{4}$/.test(text.trim())) return DEFAULT_RECAP_YEAR
  const year = Number(text.trim())
  if (year < MIN_RECAP_YEAR || year > MAX_RECAP_YEAR) return DEFAULT_RECAP_YEAR
  return year
}

export function fmtInt(n: number | null | undefined): string {
  return Math.round(safeNonNegative(n)).toLocaleString('en-US')
}

export function fmtUsd(n: number | null | undefined, decimals = 2): string {
  const val = safeNonNegative(n)
  return `$${val.toLocaleString('en-US', {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  })}`
}

export function fmtTokensShort(tokens: number | null | undefined): string {
  const t = safeNonNegative(tokens)
  if (t >= 1e9) return `${(t / 1e9).toFixed(2)}B`
  if (t >= 1e6) return `${(t / 1e6).toFixed(1)}M`
  if (t >= 1e3) return `${(t / 1e3).toFixed(1)}K`
  return String(Math.round(t))
}

export function fmtTokensHero(tokens: number | null | undefined): string {
  const t = safeNonNegative(tokens)
  if (t >= 1e8) return `${(t / 1e9).toFixed(1)}B`
  if (t >= 1e5) return `${(t / 1e6).toFixed(1)}M`
  if (t >= 1e3) return `${(t / 1e3).toFixed(1)}K`
  return String(Math.round(t))
}

export function fmtOutputTokensZh(tokens: number | null | undefined): string {
  const t = safeNonNegative(tokens)
  if (t >= 100_000_000) return `${(t / 100_000_000).toFixed(2)} 亿`
  if (t >= 10_000) return `${fmtInt(Math.round(t / 10_000))} 万`
  return fmtInt(t)
}

export function fmtReqsWan(reqs: number | null | undefined): string {
  const r = safeNonNegative(reqs)
  if (r >= 10_000) return `${Math.floor(r / 10_000).toLocaleString('en-US')} 万次`
  return `${fmtInt(r)} 次`
}

export function fmtFamilyReqsCompact(reqs: number | null | undefined): string {
  const r = safeNonNegative(reqs)
  if (r >= 10_000) return `${(r / 10_000).toFixed(1)}万次`
  return `${fmtInt(r)}次`
}

export function fmtSharePct(pct: number | null | undefined): string {
  const val = safeNonNegative(pct)
  if (val === 0) return '0%'
  if (val < 0.1) return '<0.1%'
  return `${val.toFixed(1)}%`
}

export function fmtCacheHitPct(cacheHitRate: number | null | undefined): string {
  const ratio = Math.min(1, safeNonNegative(cacheHitRate))
  return (ratio * 100).toFixed(1)
}

/**
 * 统一格式化折扣文本，防止 NaN / Infinity / 0.0 折 / >=10 折等异常展示。
 */
export function fmtDiscountZhe(
  cost: Pick<RecapCost, 'official_with_cache' | 'actual_paid' | 'discount_ratio'>,
  style: 'full' | 'short' = 'full'
): string | null {
  const official = safeNonNegative(cost.official_with_cache)
  const paid = safeNonNegative(cost.actual_paid)
  if (official <= 0) return null

  const ratio = cost.discount_ratio
  if (ratio === null || !Number.isFinite(ratio) || ratio < 0) return null
  if (paid <= 0 || ratio === 0) return style === 'full' ? '全额减免' : '全免'

  const zhe = ratio * 10
  if (!Number.isFinite(zhe) || zhe >= 9.95) return null
  if (zhe < 0.05) return style === 'full' ? '不到 0.1 折' : '<0.1 折'
  return style === 'full' ? `折合 ${zhe.toFixed(2)} 折` : `${zhe.toFixed(2)} 折`
}

export function parseIsoDateUtc(iso: string | null | undefined): number | null {
  if (!iso) return null
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso.trim())
  if (!match) return null
  const y = Number(match[1])
  const m = Number(match[2])
  const d = Number(match[3])
  const utc = Date.UTC(y, m - 1, d)
  const check = new Date(utc)
  if (
    check.getUTCFullYear() !== y
    || check.getUTCMonth() + 1 !== m
    || check.getUTCDate() !== d
  ) {
    return null
  }
  return utc
}

export function fmtIsoFromUtc(utcMs: number): string {
  const dt = new Date(utcMs)
  const y = dt.getUTCFullYear()
  const m = String(dt.getUTCMonth() + 1).padStart(2, '0')
  const d = String(dt.getUTCDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

export function fmtShortDateDot(iso: string | null | undefined): string {
  if (!iso) return ''
  const match = /^\d{4}-(\d{2})-(\d{2})/.exec(iso.trim())
  if (!match) return iso
  return `${match[1]}.${match[2]}`
}

export function fmtFullDateDot(iso: string | null | undefined): string {
  if (!iso) return ''
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso.trim())
  if (!match) return iso
  return `${match[1]}.${match[2]}.${match[3]}`
}

export function fmtDateSpan(firstDate: string | null, lastDate: string | null, year: number): string {
  if (!firstDate && !lastDate) return `${year}`
  const start = fmtFullDateDot(firstDate ?? lastDate)
  const endFull = fmtFullDateDot(lastDate ?? firstDate)
  if (!firstDate || !lastDate || firstDate === lastDate) return start
  if (firstDate.slice(0, 4) === lastDate.slice(0, 4)) {
    return `${start} — ${fmtShortDateDot(lastDate)}`
  }
  return `${start} — ${endFull}`
}

export function fmtShortDateSpan(firstDate: string | null, lastDate: string | null): string {
  if (!firstDate || !lastDate) return ''
  if (firstDate === lastDate) return fmtShortDateDot(firstDate)
  return `${fmtShortDateDot(firstDate)}–${fmtShortDateDot(lastDate)}`
}

export function calcCalendarSpanDays(firstDate: string | null, lastDate: string | null): number {
  const a = parseIsoDateUtc(firstDate)
  const b = parseIsoDateUtc(lastDate)
  if (a === null || b === null || b < a) return 0
  return Math.floor((b - a) / 86_400_000) + 1
}

export function fmtLatestLateNightHour(iso: string | null | undefined): string | null {
  if (!iso) return null
  const match = /^\d{4}-(\d{2})-(\d{2})[T\s](\d{2}):(\d{2})/.exec(iso.trim())
  if (!match) return null
  const month = match[1]
  const day = match[2]
  const hour = Number(match[3])
  if (!Number.isFinite(hour)) return null
  const period = hour < 6 ? `凌晨 ${hour} 点` : `${hour} 点`
  return `${month}-${day} ${period}`
}

export function classifyModelFamily(modelName: string | null | undefined): RecapFamily | 'Other' {
  const m = (modelName ?? '').toLowerCase()
  if (m.startsWith('gpt') || m.includes('codex')) return 'GPT'
  if (m.includes('deepseek')) return 'DeepSeek'
  if (m.includes('claude')) return 'Claude'
  if (m.includes('gemini')) return 'Gemini'
  return 'Other'
}

export function getModelDotColor(modelName: string | null | undefined): string {
  const fam = classifyModelFamily(modelName)
  switch (fam) {
    case 'DeepSeek':
      return '#4B8FB0'
    case 'Claude':
      return '#C87B68'
    case 'Gemini':
      return '#8288C8'
    case 'GPT':
      return '#D98E4E'
    default:
      return '#769484'
  }
}

export function resolveCompanionKey(
  topFamily: RecapFamily | null | undefined,
  topModel: string | null | undefined
): CompanionKey {
  const model = (topModel ?? '').toLowerCase()
  if (model.includes('astra')) return 'gpt-astra'
  switch (topFamily) {
    case 'DeepSeek':
      return 'deepseek'
    case 'Claude':
      return 'claude'
    case 'Gemini':
      return 'gemini'
    case 'GPT':
      return 'gpt'
    default:
      return 'gpt-astra'
  }
}

export function getCompanionDisplayName(key: CompanionKey): string {
  switch (key) {
    case 'gpt-astra':
      return 'GPT-Astra'
    case 'gpt':
      return 'GPT'
    case 'deepseek':
      return 'DeepSeek'
    case 'claude':
      return 'Claude'
    case 'gemini':
      return 'Gemini'
  }
}

export function getUserDisplayLabel(identity: AnnualRecapResponse['identity']): string {
  const display = identity.display_name?.trim()
  if (display) return display
  return identity.username || 'ABC 伙伴'
}

/**
 * 名著书架 8 本智能阶梯选书（按中文约 1.5 Token / 字折算）
 */
export function pickClassicsForOutput(outputTokens: number | null | undefined): PickedClassicBook[] {
  const tokens = safeNonNegative(outputTokens)
  let ids: [string, string, string]
  if (tokens >= 50_000_000) {
    ids = ['threebody', 'fourclassics', 'jinyong']
  } else if (tokens >= 8_000_000) {
    ids = ['redchamber', 'harry', 'fourclassics']
  } else if (tokens >= 2_000_000) {
    ids = ['fortress', 'redchamber', 'threebody']
  } else {
    ids = ['prince', 'tolive', 'fortress']
  }

  return ids.map((id) => {
    const book = BOOK_BY_ID[id]
    const rawCount = tokens / book.tokens
    let count: number
    if (tokens <= 0) {
      count = 0
    } else if (rawCount >= 10) {
      count = Math.floor(rawCount)
    } else if (rawCount >= 1) {
      count = Math.round(rawCount)
    } else {
      count = Number(rawCount.toFixed(1))
    }
    return { ...book, count, rawCount }
  })
}

export function formatBookCountLabel(book: PickedClassicBook): string {
  if (book.rawCount >= 1) return `≈ ${fmtInt(book.count)}`
  if (book.rawCount >= 0.1) return `≈ ${book.count.toFixed(1)}`
  return '不足 0.1'
}

/**
 * 统一产出名著里程碑摘要：低产出（不足 1 本《小王子》）明确给出字数/不足 1 本，绝不出现“写完 0 本”
 */
export function summarizeOutputBookMilestone(outputTokens: number | null | undefined): OutputBookMilestone {
  const tokens = safeNonNegative(outputTokens)
  const estimatedWords = tokens > 0 ? Math.max(1, Math.round(tokens / 1.5)) : 0
  if (tokens <= 0) {
    return {
      hasFullBook: false,
      estimatedWords: 0,
      washiNote: '不足 1 本《小王子》',
    }
  }

  const picked = pickClassicsForOutput(tokens)
  const fullBooks = picked.filter(book => book.rawCount >= 1 && book.count >= 1)
  if (fullBooks.length > 0) {
    const best = fullBooks[fullBooks.length - 1]
    return {
      hasFullBook: true,
      estimatedWords,
      washiNote: `写完 ${fmtInt(best.count)} ${best.unit}${best.shortTitle}`,
    }
  }

  return {
    hasFullBook: false,
    estimatedWords,
    washiNote: `约 ${fmtInt(estimatedWords)} 字输出`,
  }
}

export function describeMaxContext(maxContext: number | null | undefined): string | null {
  const ctx = safeNonNegative(maxContext)
  if (ctx <= 0) return null
  if (ctx >= 300_000) return '≈ 一口气读完 1 整本《围城》'
  if (ctx >= 150_000) return '≈ 一口气读完 1 整本《活着》'
  if (ctx >= 40_000) return '≈ 一口气读完 1 整本《小王子》'
  const words = Math.max(1, Math.round(ctx / 1.5))
  return `≈ 一次装下 ${fmtInt(words)} 字长文`
}

/**
 * 账单 Top 4 + 「其他 N 个模型」自适应折叠（1~4 个模型绝不出现“其他 0 个”）
 */
export function buildModelBillDisplay(bills: readonly RecapModelBill[] | null | undefined): ModelBillDisplay {
  const sanitized: RecapModelBill[] = (bills ?? [])
    .filter(item => item && typeof item.model === 'string' && item.model.trim().length > 0)
    .map(item => ({
      model: item.model,
      requests: safeNonNegative(item.requests),
      tokens: safeNonNegative(item.tokens),
      actual_paid: safeNonNegative(item.actual_paid),
      official_price: safeNonNegative(item.official_price),
    }))
    .sort((a, b) => (b.actual_paid - a.actual_paid) || (b.tokens - a.tokens) || (b.requests - a.requests))

  const totalPaid = sanitized.reduce((sum, item) => sum + item.actual_paid, 0)
  const totalTokens = sanitized.reduce((sum, item) => sum + item.tokens, 0)
  const usePaidBasis = totalPaid > 0
  const basisTotal = usePaidBasis ? totalPaid : totalTokens

  const topRaw: Array<{ item: RecapModelBill; share: number }> = []
  const othersRaw: Array<{ item: RecapModelBill; share: number }> = []

  for (const item of sanitized) {
    const metric = usePaidBasis ? item.actual_paid : item.tokens
    const share = basisTotal > 0 ? metric / basisTotal : 0
    if (
      topRaw.length < 4
      && (sanitized.length <= 4 || share >= 0.02 || topRaw.length === 0)
    ) {
      topRaw.push({ item, share })
    } else {
      othersRaw.push({ item, share })
    }
  }

  const othersPaid = othersRaw.reduce((sum, entry) => sum + entry.item.actual_paid, 0)
  const othersOfficial = othersRaw.reduce((sum, entry) => sum + entry.item.official_price, 0)
  const othersTokens = othersRaw.reduce((sum, entry) => sum + entry.item.tokens, 0)
  const othersMetric = usePaidBasis ? othersPaid : othersTokens

  const topFirstMetric = topRaw.length > 0
    ? (usePaidBasis ? topRaw[0].item.actual_paid : topRaw[0].item.tokens)
    : 0
  const maxMetric = Math.max(othersMetric, topFirstMetric, 1e-9)

  const toBarPct = (metric: number, minPct: number): number => {
    if (metric <= 0 || maxMetric <= 0) return minPct
    return Math.min(100, Math.max(minPct, (metric / maxMetric) * 100))
  }

  const top: ModelBillDisplayItem[] = topRaw.map(({ item, share }) => ({
    ...item,
    share,
    barPct: toBarPct(usePaidBasis ? item.actual_paid : item.tokens, 8),
    color: getModelDotColor(item.model),
  }))

  const others: ModelBillDisplayItem[] = othersRaw.map(({ item, share }) => ({
    ...item,
    share,
    barPct: toBarPct(usePaidBasis ? item.actual_paid : item.tokens, 6),
    color: getModelDotColor(item.model),
  }))

  return {
    top,
    others,
    othersPaid,
    othersOfficial,
    othersBarPct: others.length > 0 ? toBarPct(othersMetric, 6) : 0,
  }
}

/**
 * 动态构建模型四季月度列（完全依据真实活跃月份，处理仅 Other 月份与首月模型占比）
 */
export function buildSeasonColumns(
  monthlyModels: readonly RecapMonthlyModels[] | null | undefined,
  peakDay: RecapPeakDay | null
): SeasonColumn[] {
  const activeMonths = (monthlyModels ?? [])
    .filter(m => m && m.total_requests > 0)
    .slice()
    .sort((a, b) => a.ym.localeCompare(b.ym))

  return activeMonths.map((month, idx) => {
    const fams: SeasonFamilyShares = { DeepSeek: 0, GPT: 0, Claude: 0, Gemini: 0 }
    for (const model of month.models) {
      const fam = classifyModelFamily(model.model)
      if (fam !== 'Other') {
        fams[fam] += safeNonNegative(model.requests)
      }
    }

    const monthNum = month.ym.slice(5, 7) || month.ym
    const monthLabel = `${monthNum} 月`
    const leadFamily: RecapFamily | null = month.lead_family ?? null
    const leadModel: string | null = month.lead_model ?? null
    const leadSharePct = Math.min(100, safeNonNegative(month.lead_share_pct))
    const shareStr = `${leadSharePct.toFixed(1)}%`

    const activeFams = (Object.entries(fams) as Array<[RecapFamily, number]>).filter(([, v]) => v > 0)
    const isPeakMonth = Boolean(peakDay && peakDay.date.startsWith(month.ym))
    const isFirst = idx === 0

    let badge: string
    let note: string
    if (isPeakMonth && peakDay) {
      const peakShort = fmtShortDateDot(peakDay.date)
      badge = `${peakShort} 巅峰`
      note = peakDay.top_model && peakDay.top_model_requests > 0
        ? `${peakShort} 巅峰 ${fmtInt(peakDay.requests)} 次，单模占 ${fmtInt(peakDay.top_model_requests)} 次`
        : `${peakShort} 创下全年单日巅峰 ${fmtInt(peakDay.requests)} 次`
    } else if (!leadFamily || !leadModel) {
      badge = isFirst ? '探索起步' : '多元探索'
      note = isFirst
        ? `首月通过其他模型完成 ${fmtInt(month.total_requests)} 次探索`
        : `本月通过其他模型累计完成 ${fmtInt(month.total_requests)} 次调用`
    } else if (isFirst) {
      badge = '起步主力'
      note = `${leadModel} 轻快起步，占首月 ${shareStr} 调用`
    } else if (activeFams.length >= 3) {
      badge = '多模型磨合'
      const others = activeFams
        .filter(([f]) => f !== leadFamily)
        .slice(0, 2)
        .map(([f]) => f)
        .join(' / ')
      note = `${leadModel} 稳守主场（${shareStr}），${others} 协同登场`
    } else if (activeFams.length === 2) {
      badge = '双引擎切换'
      note = `${leadModel} 占 ${shareStr}，按场景灵活切换主力`
    } else {
      badge = '稳定主力'
      note = `${leadModel} 稳居当月主力，占比 ${shareStr}`
    }

    const badgeClass: SeasonColumn['badgeClass'] =
      leadFamily === 'DeepSeek'
        ? 'badge-lake'
        : leadFamily === 'Claude'
          ? 'badge-rose'
          : leadFamily === 'Gemini'
            ? 'badge-indigo'
            : leadFamily === 'GPT'
              ? 'badge-apricot'
              : 'badge-neutral'

    return {
      ym: month.ym,
      monthLabel,
      totalRequests: safeNonNegative(month.total_requests),
      leadModel,
      leadFamily,
      familyReqs: fams,
      note,
      badge,
      badgeClass,
    }
  })
}

/**
 * 按真实 daily_curve 动态构建锐利纯矢量 SVG 圆点热力图日历矩阵：
 * - activeSpanDays 严格为用户首末活跃日自然跨度，不计周对齐补位；
 * - 补位格（早于首活跃日、晚于末活跃日或跨出目标年份）标记 isPadding: true，不可悬停且不污染月标签。
 */
export function buildHeatmapCalendar(
  dailyCurve: readonly RecapDailyPoint[] | null | undefined,
  peakDay: RecapPeakDay | null,
  streak: RecapStreak | null,
  year: number
): HeatmapCalendar {
  const map = new Map<string, RecapDailyPoint>()
  let minUtc: number | null = null
  let maxUtc: number | null = null
  const positiveMetrics: number[] = []

  for (const pt of dailyCurve ?? []) {
    const utc = parseIsoDateUtc(pt.date)
    if (utc === null) continue
    const reqs = safeNonNegative(pt.requests)
    const toks = safeNonNegative(pt.tokens)
    map.set(pt.date, { date: pt.date, requests: reqs, tokens: toks })
    if (reqs > 0 || toks > 0) {
      if (minUtc === null || utc < minUtc) minUtc = utc
      if (maxUtc === null || utc > maxUtc) maxUtc = utc
      positiveMetrics.push(toks > 0 ? toks : reqs)
    }
  }

  const hasPoints = minUtc !== null && maxUtc !== null
  if (minUtc === null || maxUtc === null) {
    minUtc = Date.UTC(year, 8, 14)
    maxUtc = Date.UTC(year, 11, 27)
  }

  const activeSpanDays = hasPoints
    ? Math.floor((maxUtc - minUtc) / 86_400_000) + 1
    : 0

  // Align grid to Monday..Sunday while marking leading/trailing/out-of-year cells as padding
  const startDow = (new Date(minUtc).getUTCDay() + 6) % 7
  const alignedStartUtc = minUtc - startDow * 86_400_000
  const endDow = (new Date(maxUtc).getUTCDay() + 6) % 7
  const alignedEndUtc = maxUtc + (6 - endDow) * 86_400_000

  const gridDays = Math.max(7, Math.round((alignedEndUtc - alignedStartUtc) / 86_400_000) + 1)
  const weeks = Math.max(1, Math.ceil(gridDays / 7))

  const sortedMetrics = positiveMetrics.slice().sort((a, b) => a - b)
  const quantile = (q: number): number => {
    if (sortedMetrics.length === 0) return 0
    const idx = Math.min(sortedMetrics.length - 1, Math.floor((sortedMetrics.length - 1) * q))
    return sortedMetrics[idx]
  }
  const q1 = quantile(0.25)
  const q2 = quantile(0.55)
  const q3 = quantile(0.82)

  const cells: HeatmapCell[] = []
  const seenMonths = new Set<number>()
  const rawMonthLabels: HeatmapMonthLabel[] = []
  const firstMonth = new Date(minUtc).getUTCMonth() + 1
  const lastMonth = new Date(maxUtc).getUTCMonth() + 1

  const streakStartIso = streak && streak.len >= 2 ? streak.start_date : null
  const peakIso = peakDay?.date ?? null

  for (let i = 0; i < weeks * 7; i++) {
    const utc = alignedStartUtc + i * 86_400_000
    const dt = new Date(utc)
    const cellYear = dt.getUTCFullYear()
    const month = dt.getUTCMonth() + 1
    const day = dt.getUTCDate()
    const col = Math.floor(i / 7)
    const row = i % 7
    const iso = fmtIsoFromUtc(utc)

    const isPadding = !hasPoints || utc < minUtc || utc > maxUtc || cellYear !== year

    if (cellYear === year && !isPadding) {
      if (!seenMonths.has(firstMonth) && month === firstMonth) {
        seenMonths.add(firstMonth)
        rawMonthLabels.push({ month: firstMonth, label: `${firstMonth}月`, col })
      } else if (day === 1 && !seenMonths.has(month)) {
        seenMonths.add(month)
        rawMonthLabels.push({ month, label: `${month}月`, col })
      }
    }

    const rec = isPadding ? undefined : map.get(iso)
    const reqs = rec?.requests ?? 0
    const toks = rec?.tokens ?? 0
    const metric = toks > 0 ? toks : reqs

    let level: 0 | 1 | 2 | 3 | 4 = 0
    if (!isPadding && metric > 0) {
      if (sortedMetrics.length <= 2) {
        level = metric >= q3 ? 4 : 2
      } else if (metric <= q1) {
        level = 1
      } else if (metric <= q2) {
        level = 2
      } else if (metric <= q3) {
        level = 3
      } else {
        level = 4
      }
    }

    cells.push({
      iso,
      col,
      row,
      requests: reqs,
      tokens: toks,
      level,
      isPeak: !isPadding && peakIso !== null && iso === peakIso,
      isStreakStart: !isPadding && streakStartIso !== null && iso === streakStartIso,
      isPadding,
    })
  }

  let pitch = 22
  let radius = 8
  const startX = 34
  const startY = 30
  if (weeks > 36) {
    pitch = 8.4
    radius = 3.1
  } else if (weeks > 26) {
    pitch = 11
    radius = 4.2
  } else if (weeks > 20) {
    pitch = 14
    radius = 5.2
  } else if (weeks > 16) {
    pitch = 18
    radius = 6.5
  }

  const minColGap = Math.max(2, Math.ceil(28 / pitch))
  const monthLabels: HeatmapMonthLabel[] = []
  for (const item of rawMonthLabels) {
    const prev = monthLabels[monthLabels.length - 1]
    if (!prev || item.col - prev.col >= minColGap) {
      monthLabels.push(item)
    }
  }

  const svgWidth = Math.round(startX + (weeks - 1) * pitch + Math.max(14, radius + 6))
  const svgHeight = Math.round(startY + 6 * pitch + Math.max(12, radius + 4))
  const spanTitle = firstMonth === lastMonth
    ? `${year} 年度活跃热力图（${firstMonth} 月）`
    : `${year} 年度活跃热力图（${firstMonth} 月 – ${lastMonth} 月）`

  return {
    cells,
    weeks,
    activeSpanDays,
    monthLabels,
    spanTitle,
    pitch,
    radius,
    startX,
    startY,
    svgWidth,
    svgHeight,
  }
}

/**
 * 排名展示口径：仅 Top 20 返回精确名次，>20 自动展示正向超越百分比
 */
export function formatRankDisplay(rank: RecapRank, showExactRank = false): RankDisplay {
  const total = Math.round(safeNonNegative(rank.total_users))
  const pctVal = Math.min(100, safeNonNegative(rank.percentile))
  const percentileText = pctVal.toFixed(1)

  if (total <= 0) {
    return {
      hasUsers: false,
      showingExact: false,
      primary: '全新启程',
      percentileText: '0.0',
    }
  }

  const hasExact = rank.exact_rank !== null && Number.isFinite(rank.exact_rank) && rank.exact_rank > 0
  if (hasExact && showExactRank) {
    return {
      hasUsers: true,
      showingExact: true,
      primary: `#${Math.round(rank.exact_rank as number)} / ${total}`,
      percentileText,
    }
  }

  return {
    hasUsers: true,
    showingExact: false,
    primary: `超越 ${percentileText}% ABC 伙伴`,
    percentileText,
  }
}
