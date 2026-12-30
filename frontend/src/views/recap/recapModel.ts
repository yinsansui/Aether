import type {
  AnnualRecapResponse,
  RecapBlessing,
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
  monthNum: number
  monthLabel: string
  totalRequests: number
  leadModel: string | null
  leadFamily: RecapFamily | null
  familyReqs: SeasonFamilyShares
  isPeakMonth: boolean
  note: string
  badge: string
  badgeClass: 'badge-lake' | 'badge-apricot' | 'badge-rose' | 'badge-indigo' | 'badge-neutral'
}

export type SeasonDisplayMode = 'single-row' | 'two-row' | 'quarterly'

export interface SeasonQuarterMonthTrack {
  ym: string
  monthNum: number
  monthLabel: string
  totalRequests: number
  leadModel: string | null
  leadModelShort: string
  leadFamily: RecapFamily | null
  familyReqs: SeasonFamilyShares
  tooltipText: string
}

export interface SeasonQuarterCard {
  quarter: 1 | 2 | 3 | 4
  quarterTag: string
  rangeLabel: string
  totalRequests: number
  leadModel: string | null
  leadFamily: RecapFamily | null
  familyReqs: SeasonFamilyShares
  months: SeasonQuarterMonthTrack[]
  isPeakQuarter: boolean
  note: string
  badge: string
  badgeClass: SeasonColumn['badgeClass']
}

export interface SeasonDisplayModel {
  mode: SeasonDisplayMode
  activeMonthCount: number
  twoRowCols: 3 | 4
  columns: SeasonColumn[]
  quarters: SeasonQuarterCard[]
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
  isWide: boolean
  activeSpanDays: number
  monthLabels: HeatmapMonthLabel[]
  spanTitle: string
  pitch: number
  radius: number
  ringRadius: number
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

export interface CompanyOverviewKpi {
  value: string
  label: string
  sub: string
  accent: boolean
}

export interface PostcardCanvasLayout {
  width: number
  height: number
  scale: number
  /** 相对 1040×624 设计基准的原生矢量等比放大系数（用于驱动 --card-scale，零 transform 放大模糊） */
  canvasScale: number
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
const POSTCARD_MAX_UNIT = 336 // 1680 x 1008
export const POSTCARD_DESIGN_WIDTH = 1040 // 1040 x 624 design baseline for --card-scale = 1
export const MAX_BLESSING_CHARS = 20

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
 * - 桌面端上限提升至 1680×1008（4K 外接屏自然铺满），静止态 1:1 整数像素渲染（scale = 1，零模糊）；
 * - 4K 2x / 1080p（1920×1080）贴合至约 1380×828；13"/14" 笔记本平滑贴合不溢出（1280×720 总高 ≤ 720）；
 * - 仅在小屏视口低于 900×540 可用空间时优雅降级使用 scale 缩放。
 */
export function computePostcardCanvasLayout(
  viewportWidth: number,
  viewportHeight: number
): PostcardCanvasLayout {
  const vw = Math.max(320, Math.floor(safeNonNegative(viewportWidth)))
  const vh = Math.max(320, Math.floor(safeNonNegative(viewportHeight)))

  const padX = vw < 720 ? 96 : 176
  const reserveY = Math.max(175, Math.min(252, Math.round(vh * 0.2333)))
  const availW = Math.max(240, vw - padX)
  const availH = Math.max(180, vh - reserveY)

  const fitUnit = Math.floor(Math.min(availW / 5, availH / 3))

  if (fitUnit >= POSTCARD_BASE_UNIT) {
    const unit = Math.min(POSTCARD_MAX_UNIT, fitUnit)
    const width = unit * 5
    const height = unit * 3
    return {
      width,
      height,
      scale: 1,
      canvasScale: Number((width / POSTCARD_DESIGN_WIDTH).toFixed(4)),
    }
  }

  const baseW = POSTCARD_BASE_UNIT * 5
  const baseH = POSTCARD_BASE_UNIT * 3
  const scale = Math.min(1, availW / baseW, availH / baseH)
  return {
    width: baseW,
    height: baseH,
    scale,
    canvasScale: Number((baseW / POSTCARD_DESIGN_WIDTH).toFixed(4)),
  }
}

/**
 * 判断给定容器内是否存在打开的对话框或弹层（如 Card 03 其他模型弹层、Card 06 公开祝福确认层）。
 */
export function hasOpenRecapDialog(container: EventTarget | null): boolean {
  return (
    typeof Element !== 'undefined'
    && container instanceof Element
    && container.querySelector('[role="dialog"], .others-popover-backdrop, .blessing-confirm-backdrop') !== null
  )
}

/**
 * 判断当前是否处于文本输入焦点态（如 Card 06 祝福输入框），避免打字时误触翻页。
 */
export function isRecapInputFocused(doc: Document | null | undefined = typeof document !== 'undefined' ? document : null): boolean {
  const active = doc?.activeElement as HTMLElement | null | undefined
  if (!active) return false
  return (
    active.tagName === 'INPUT'
    || active.tagName === 'TEXTAREA'
    || active.tagName === 'SELECT'
    || active.isContentEditable
  )
}

/**
 * 判断滚轮事件是否应由页面弹层、输入框、管理员展开抽屉或内部可滚动容器消费，避免翻页抢占。
 */
export function canScrollableElementConsumeWheel(
  target: EventTarget | null,
  boundary: EventTarget | null,
  deltaX: number,
  deltaY: number
): boolean {
  if (hasOpenRecapDialog(boundary) || isRecapInputFocused()) {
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
      || node.classList.contains('blessing-confirm-backdrop')
      || node.classList.contains('blessing-composer')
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
  if (t >= 999.995e9) return `${(t / 1e12).toFixed(2)}T`
  if (t >= 1e9) return `${(t / 1e9).toFixed(2)}B`
  if (t >= 1e6) return `${(t / 1e6).toFixed(1)}M`
  if (t >= 1e3) return `${(t / 1e3).toFixed(1)}K`
  return String(Math.round(t))
}

export function fmtTokensHero(tokens: number | null | undefined): string {
  const t = safeNonNegative(tokens)
  if (t >= 999.95e9) return `${(t / 1e12).toFixed(2)}T`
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
  if (r >= 10_000_000) return `${Math.round(r / 10_000).toLocaleString('en-US')}万次`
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

function resolveSeasonBadgeClass(leadFamily: RecapFamily | null): SeasonColumn['badgeClass'] {
  if (leadFamily === 'DeepSeek') return 'badge-lake'
  if (leadFamily === 'Claude') return 'badge-rose'
  if (leadFamily === 'Gemini') return 'badge-indigo'
  if (leadFamily === 'GPT') return 'badge-apricot'
  return 'badge-neutral'
}

function parseYmMonthNumber(ym: string): number {
  const parsed = Number(ym.slice(5, 7))
  return Number.isFinite(parsed) && parsed >= 1 && parsed <= 12 ? parsed : 0
}

function formatMonthLabelNoZero(ym: string, withSpace = true): string {
  const num = parseYmMonthNumber(ym)
  if (num > 0) return withSpace ? `${num} 月` : `${num}月`
  return withSpace ? `${ym} 月` : `${ym}月`
}

function formatShortModelLabel(model: string | null): string {
  if (!model) return '其他模型'
  return model.replace(/-20\d{6}$/, '')
}

function formatMonthTrackTooltip(
  monthNum: number,
  totalRequests: number,
  leadModel: string | null,
  familyReqs: SeasonFamilyShares
): string {
  const parts: string[] = [
    `${monthNum > 0 ? `${monthNum} 月` : '当月'} · ${fmtInt(totalRequests)} 次`,
    `主力 ${leadModel ?? '其他模型'}`,
  ]
  const famTotal = familyReqs.DeepSeek + familyReqs.GPT + familyReqs.Claude + familyReqs.Gemini
  const denom = totalRequests > 0 ? totalRequests : famTotal
  const famParts: string[] = []
  const order: Array<keyof SeasonFamilyShares> = ['DeepSeek', 'GPT', 'Claude', 'Gemini']
  for (const fam of order) {
    const reqs = familyReqs[fam]
    if (reqs > 0 && denom > 0) {
      famParts.push(`${fam} ${((reqs / denom) * 100).toFixed(1)}%`)
    }
  }
  if (famParts.length > 0) {
    parts.push(famParts.join(' / '))
  }
  return parts.join(' · ')
}

/**
 * 动态构建模型四季月度列（完全依据真实活跃月份，统一去前导零月份标签，处理仅 Other 月份与首月模型占比）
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

    const monthNum = parseYmMonthNumber(month.ym)
    const monthLabel = formatMonthLabelNoZero(month.ym, true)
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

    return {
      ym: month.ym,
      monthNum,
      monthLabel,
      totalRequests: safeNonNegative(month.total_requests),
      leadModel,
      leadFamily,
      familyReqs: fams,
      isPeakMonth,
      note,
      badge,
      badgeClass: resolveSeasonBadgeClass(leadFamily),
    }
  })
}

/**
 * Card 02 模型四季流转三档渐进自适应视图模型：
 * - 1–4 活跃月（single-row）：单行 1–4 列舒展大卡，带 → 箭头与完整 note；
 * - 5–8 活跃月（two-row）：双行逐月精致卡（5–6 月 3 列 / 7–8 月 4 列，奇数月第二行自动居中）；
 * - 9–12 活跃月（quarterly）：Q1–Q4 四季聚合大卡（仅渲染有数据季度，每卡内嵌 1–3 条逐月微轨）。
 */
export function buildSeasonDisplayModel(
  monthlyModels: readonly RecapMonthlyModels[] | null | undefined,
  peakDay: RecapPeakDay | null
): SeasonDisplayModel {
  const columns = buildSeasonColumns(monthlyModels, peakDay)
  const activeMonthCount = columns.length

  if (activeMonthCount <= 4) {
    return {
      mode: 'single-row',
      activeMonthCount,
      twoRowCols: 3,
      columns,
      quarters: [],
    }
  }

  if (activeMonthCount <= 8) {
    return {
      mode: 'two-row',
      activeMonthCount,
      twoRowCols: activeMonthCount <= 6 ? 3 : 4,
      columns,
      quarters: [],
    }
  }

  const rawByYm = new Map(
    (monthlyModels ?? []).filter(m => m && m.total_requests > 0).map(m => [m.ym, m])
  )

  const bucketMap = new Map<1 | 2 | 3 | 4, SeasonColumn[]>()
  for (const col of columns) {
    const m = col.monthNum >= 1 && col.monthNum <= 12 ? col.monthNum : 1
    const q = (Math.floor((m - 1) / 3) + 1) as 1 | 2 | 3 | 4
    const list = bucketMap.get(q)
    if (list) {
      list.push(col)
    } else {
      bucketMap.set(q, [col])
    }
  }

  const activeQuarters = ([1, 2, 3, 4] as const).filter(q => (bucketMap.get(q)?.length ?? 0) > 0)

  const quarters: SeasonQuarterCard[] = activeQuarters.map((quarter, qIdx) => {
    const qCols = bucketMap.get(quarter) ?? []
    const totalRequests = qCols.reduce((sum, col) => sum + col.totalRequests, 0)
    const familyReqs: SeasonFamilyShares = { DeepSeek: 0, GPT: 0, Claude: 0, Gemini: 0 }
    const modelReqTotals = new Map<string, number>()

    for (const col of qCols) {
      familyReqs.DeepSeek += col.familyReqs.DeepSeek
      familyReqs.GPT += col.familyReqs.GPT
      familyReqs.Claude += col.familyReqs.Claude
      familyReqs.Gemini += col.familyReqs.Gemini
      const raw = rawByYm.get(col.ym)
      for (const item of raw?.models ?? []) {
        if (!item.model) continue
        modelReqTotals.set(item.model, (modelReqTotals.get(item.model) ?? 0) + safeNonNegative(item.requests))
      }
    }

    const sortedModels = Array.from(modelReqTotals.entries()).sort((a, b) => b[1] - a[1])

    let leadModel: string | null = sortedModels[0]?.[0] ?? null
    const leadModelReqs = sortedModels[0]?.[1] ?? 0

    let leadFamily: RecapFamily | null = null
    const classifiedLead = classifyModelFamily(leadModel)
    if (classifiedLead !== 'Other') {
      leadFamily = classifiedLead
    } else {
      const topFamEntry = (Object.entries(familyReqs) as Array<[RecapFamily, number]>)
        .filter(([, reqs]) => reqs > 0)
        .sort((a, b) => b[1] - a[1])[0]
      leadFamily = topFamEntry?.[0] ?? null
    }
    if (!leadFamily) {
      leadModel = null
    }

    const leadSharePct = totalRequests > 0 && leadModelReqs > 0
      ? Math.min(100, (leadModelReqs / totalRequests) * 100)
      : 0
    const shareStr = `${leadSharePct.toFixed(1)}%`

    const activeFams = (Object.entries(familyReqs) as Array<[RecapFamily, number]>)
      .filter(([, v]) => v > 0)
      .sort((a, b) => b[1] - a[1])

    const isPeakQuarter = qCols.some(col => col.isPeakMonth)
    const orderedLeads = qCols.map(c => c.leadModel).filter((m): m is string => Boolean(m))
    const distinctLeads = Array.from(new Set(orderedLeads))
    const firstLead = orderedLeads[0] ?? null
    const lastLead = orderedLeads[orderedLeads.length - 1] ?? null
    const hasLeadSwitch = distinctLeads.length >= 2
    const isRoundTripSwitch = hasLeadSwitch && firstLead !== null && firstLead === lastLead
    const midSwitchLead = isRoundTripSwitch
      ? (orderedLeads.find(m => m !== firstLead) ?? null)
      : null

    let badge: string
    let note: string
    if (isPeakQuarter && peakDay) {
      const peakShort = fmtShortDateDot(peakDay.date)
      badge = `${peakShort} 巅峰`
      note = peakDay.top_model && peakDay.top_model_requests > 0
        ? `${peakShort} 巅峰 ${fmtInt(peakDay.requests)} 次，${peakDay.top_model} 单日占 ${fmtInt(peakDay.top_model_requests)} 次`
        : `${peakShort} 创下全年单日巅峰 ${fmtInt(peakDay.requests)} 次`
    } else if (!leadFamily || !leadModel) {
      badge = qIdx === 0 ? '探索起步' : '多元探索'
      note = qIdx === 0
        ? `首季通过其他模型完成 ${fmtInt(totalRequests)} 次探索`
        : `本季通过其他模型累计完成 ${fmtInt(totalRequests)} 次调用`
    } else if (qIdx === 0) {
      badge = '起步主力'
      if (isRoundTripSwitch && firstLead && midSwitchLead) {
        note = `由 ${firstLead} 起步，季中试探 ${midSwitchLead} 后回切 ${firstLead}`
      } else if (hasLeadSwitch && firstLead && lastLead) {
        note = `由 ${firstLead} 轻快起步，季末流转至 ${lastLead}，稳步建立节奏`
      } else {
        note = `${leadModel} 轻快起步，占本季 ${shareStr} 调用`
      }
    } else if (isRoundTripSwitch && firstLead && midSwitchLead) {
      badge = activeFams.length >= 3 ? '多模型磨合' : '双引擎切换'
      note = leadSharePct > 0
        ? `季中试探 ${midSwitchLead} 后回切 ${firstLead}，${leadModel} 占本季 ${shareStr}`
        : `季中试探 ${midSwitchLead} 后回切 ${firstLead}，按场景灵活协同`
    } else if (hasLeadSwitch && firstLead && lastLead) {
      badge = activeFams.length >= 3 ? '多模型磨合' : '双引擎切换'
      note = leadSharePct > 0
        ? `从 ${firstLead} 切换至 ${lastLead}，${leadModel} 占本季 ${shareStr}`
        : `从 ${firstLead} 切换至 ${lastLead}，按场景灵活协同`
    } else if (activeFams.length >= 2) {
      badge = '稳定主力'
      const others = activeFams
        .filter(([f]) => f !== leadFamily)
        .slice(0, 2)
        .map(([f]) => f)
        .join(' / ')
      note = `${leadModel} 稳居本季主力（${shareStr}），辅以 ${others} 协同`
    } else {
      badge = '稳定主力'
      note = `${leadModel} 稳居本季主力，占比 ${shareStr}`
    }

    const firstM = qCols[0]?.monthNum ?? (quarter - 1) * 3 + 1
    const lastM = qCols[qCols.length - 1]?.monthNum ?? quarter * 3
    const quarterTag = `Q${quarter}`
    const rangeLabel = firstM === lastM ? `${firstM} 月` : `${firstM}–${lastM} 月`

    const months: SeasonQuarterMonthTrack[] = qCols.map(col => ({
      ym: col.ym,
      monthNum: col.monthNum,
      monthLabel: formatMonthLabelNoZero(col.ym, false),
      totalRequests: col.totalRequests,
      leadModel: col.leadModel,
      leadModelShort: formatShortModelLabel(col.leadModel),
      leadFamily: col.leadFamily,
      familyReqs: col.familyReqs,
      tooltipText: formatMonthTrackTooltip(
        col.monthNum,
        col.totalRequests,
        col.leadModel,
        col.familyReqs
      ),
    }))

    return {
      quarter,
      quarterTag,
      rangeLabel,
      totalRequests,
      leadModel,
      leadFamily,
      familyReqs,
      months,
      isPeakQuarter,
      note,
      badge,
      badgeClass: resolveSeasonBadgeClass(leadFamily),
    }
  })

  return {
    mode: 'quarterly',
    activeMonthCount,
    twoRowCols: 4,
    columns,
    quarters,
  }
}

/**
 * 按真实 daily_curve 动态构建锐利纯矢量 SVG 圆点热力图日历矩阵：
 * - weeks <= 24：左右大圆点结构；weeks > 24（isWide）：GitHub 风格全宽上下结构，保证 48–53 周零针点、高亮环不压邻点；
 * - activeSpanDays 严格为用户首末活跃日自然跨度，不计周对齐补位；
 * - 补位格（早于首活跃日、晚于末活跃日或跨出目标年份）标记 isPadding: true，不可悬停且不污染月标签；
 * - 修复首月仅占 <= 2 天且与次月同列/过近（如 2026-01-31 周六）时吞掉次月（2月）标签的问题。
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
  const isWide = weeks > 24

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
  const monthActiveDays = new Map<number, number>()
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
    const col = Math.floor(i / 7)
    const row = i % 7
    const iso = fmtIsoFromUtc(utc)

    const isPadding = !hasPoints || utc < minUtc || utc > maxUtc || cellYear !== year

    if (cellYear === year && !isPadding) {
      monthActiveDays.set(month, (monthActiveDays.get(month) ?? 0) + 1)
      if (!seenMonths.has(month)) {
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

  let startX: number
  let startY: number
  let rightPad: number
  let pitch: number
  let rawRadius: number

  if (isWide) {
    startX = 28
    startY = 28
    rightPad = 22
    const maxSpan = 890 - startX - rightPad
    pitch = Number(Math.min(22, Math.max(15.2, maxSpan / Math.max(1, weeks - 1))).toFixed(2))
    rawRadius = Number(Math.min(7.8, Math.max(5.3, pitch * 0.35)).toFixed(2))
  } else {
    startX = 34
    startY = 30
    if (weeks <= 16) {
      pitch = 22
      rawRadius = 8
    } else {
      pitch = Number(Math.min(21, Math.max(18, 412 / Math.max(1, weeks - 1))).toFixed(2))
      rawRadius = Number(Math.min(7.5, Math.max(6.4, pitch * 0.355)).toFixed(2))
    }
    rightPad = Math.max(18, Math.ceil(rawRadius + 6))
  }

  // Constrain highlight ring outer radius (ringRadius + half stroke 0.75) strictly below pitch / 2
  // so adjacent peak & streak-start cells never intersect each other or touch neighbor dots.
  const ringRadius = Number(Math.min(rawRadius + 2, pitch / 2 - 0.95).toFixed(2))
  const radius = Number(Math.min(rawRadius, ringRadius - 1.8).toFixed(2))

  const minColGap = Math.max(2, Math.ceil(28 / pitch))
  const candidateLabels = rawMonthLabels.slice()
  if (candidateLabels.length >= 2) {
    const first = candidateLabels[0]
    const second = candidateLabels[1]
    const firstMonthDays = monthActiveDays.get(first.month) ?? 0
    if (firstMonthDays <= 2 && second.col - first.col < minColGap) {
      candidateLabels.shift()
    }
  }

  const monthLabels: HeatmapMonthLabel[] = []
  for (const item of candidateLabels) {
    const prev = monthLabels[monthLabels.length - 1]
    if (!prev || item.col - prev.col >= minColGap) {
      monthLabels.push(item)
    }
  }

  const svgWidth = Math.round(startX + (weeks - 1) * pitch + rightPad)
  const svgHeight = Math.round(startY + 6 * pitch + Math.max(12, ringRadius + 4))
  const spanTitle = firstMonth === lastMonth
    ? `${year} 年度活跃热力图（${firstMonth} 月）`
    : `${year} 年度活跃热力图（${firstMonth} 月 – ${lastMonth} 月）`

  return {
    cells,
    weeks,
    isWide,
    activeSpanDays,
    monthLabels,
    spanTitle,
    pitch,
    radius,
    ringRadius,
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

/**
 * 构建 Card 05 背面顶部 3 张全司总览 KPI 卡（Vue DOM 与 1600×1000 PNG 导出共用单一事实源）：
 * - 管理员（is_admin === true）：完整保留全司总 Token、官网直连官方价、ABC 实付（含折数与全年净省）；
 * - 非管理员（!is_admin）：零全司金额字段，展示全年总消耗 Token、全年总探索对话、并肩同行的 ABC 伙伴。
 */
export function buildCompanyOverviewKpis(recap: AnnualRecapResponse): CompanyOverviewKpi[] {
  const company = recap.company
  const globalHero = fmtTokensHero(company.total_tokens)
  const companySpan = fmtShortDateSpan(company.first_date, company.last_date) || String(recap.year)

  if (recap.identity.is_admin) {
    const companyZhe = fmtDiscountZhe(company, 'short')
    return [
      {
        value: globalHero,
        label: 'ABC 总 Token',
        sub: `${fmtReqsWan(company.total_requests)}请求 · ${companySpan}`,
        accent: false,
      },
      {
        value: fmtUsd(Math.round(company.official_with_cache), 0),
        label: '官网直连官方价',
        sub: `无缓存原价 ${fmtUsd(Math.round(company.official_no_cache), 0)}`,
        accent: false,
      },
      {
        value: fmtUsd(Math.round(company.actual_paid), 0),
        label: companyZhe ? `ABC 实付（${companyZhe}）` : 'ABC 实付',
        sub: `全年净省 ${fmtUsd(Math.round(company.net_saved), 0)}`,
        accent: true,
      },
    ]
  }

  const topFamily = company.family_totals
    .filter(item => safeNonNegative(item.share_pct) > 0 || safeNonNegative(item.tokens) > 0)
    .sort((a, b) => (b.share_pct - a.share_pct) || (b.tokens - a.tokens))[0]

  const tokenSub = topFamily
    ? `主力 ${topFamily.family} 占 ${fmtSharePct(topFamily.share_pct)}`
    : '全员 AI 算力总消耗'

  return [
    {
      value: globalHero,
      label: '全年总消耗 Token',
      sub: tokenSub,
      accent: false,
    },
    {
      value: fmtReqsWan(company.total_requests),
      label: '全年总探索对话',
      sub: `统计跨度 ${companySpan}`,
      accent: true,
    },
    {
      value: `${fmtInt(company.active_users)} 位`,
      label: '并肩同行的 ABC 伙伴',
      sub: '全员共享 Aether 算力底座',
      accent: false,
    },
  ]
}

export interface BlessingValidationResult {
  valid: boolean
  trimmed: string
  length: number
  error: string | null
}

/**
 * 按 Unicode 码点严格计算真实字符数（emoji 等代理对按 1 字计）。
 */
export function countBlessingChars(raw: string): number {
  return Array.from(raw).length
}

/**
 * 对齐后端 user_me_recap_blessings.rs 的控制字符归一化规则：
 * 将 Unicode 控制字符（Cc）及 U+2028 / U+2029 替换为空格后再去除首尾空白。
 */
export function normalizeBlessingContent(raw: string): string {
  return raw
    .replace(/[\p{Cc}\u2028\u2029]/gu, ' ')
    .trim()
}

/**
 * 校验祝福语内容：按后端同口径归一化后须在 1..20 个真实 Unicode 字符内。
 */
export function validateBlessingDraft(raw: string): BlessingValidationResult {
  const trimmed = normalizeBlessingContent(raw)
  const length = countBlessingChars(trimmed)
  if (length === 0) {
    return {
      valid: false,
      trimmed,
      length: 0,
      error: '先写一句祝福再发送吧',
    }
  }
  if (length > MAX_BLESSING_CHARS) {
    return {
      valid: false,
      trimmed,
      length,
      error: `祝福最多 ${MAX_BLESSING_CHARS} 个字哦`,
    }
  }
  return {
    valid: true,
    trimmed,
    length,
    error: null,
  }
}

/**
 * 提取同事弹幕单字圆形头像字符（实名取后端 avatar_char 或姓名首字，匿名固定为「匿」）。
 */
export function extractBlessingAvatarChar(
  authorName: string | null | undefined,
  isAnonymous = false,
  explicitAvatarChar?: string | null
): string {
  if (isAnonymous) return '匿'
  const explicit = explicitAvatarChar?.trim()
  if (explicit) {
    const ch = Array.from(explicit)[0]
    if (ch) return /[a-z]/.test(ch) ? ch.toUpperCase() : ch
  }
  const name = authorName?.trim()
  if (name) {
    const ch = Array.from(name)[0]
    if (ch) return /[a-z]/.test(ch) ? ch.toUpperCase() : ch
  }
  return '伙'
}

/**
 * Card 06 底部 5 枚快选内置祝福词（岁末定稿暖心祝福，零编译/加班梗，严格 <= 20 Unicode 字符）。
 */
export function getQuickBlessingPresets(year: number): string[] {
  const nextYear = year + 1
  return [
    `告别${year}，祝ABC来年越做越好！`,
    `${year}辛苦啦，提前祝大家新岁平安喜乐`,
    `愿${nextYear}吃得好睡得香，烦恼全清零 ✨`,
    `谢谢${year}并肩同行，${nextYear}一起更精彩`,
    '愿新的一年身体健康、开心自在、万事胜意',
  ]
}

export const HUMAN_DOMINANT_BLESSING_THRESHOLD = 6
export const AI_ACCENT_EVERY_HUMAN_DEALS = 5

export interface DanmakuViewportProfile {
  laneCount: number
  laneTops: readonly number[]
  maxActive: number
  dealIntervalMs: number
  laneDurationsSec: readonly number[]
}

/**
 * 按视口宽度自适应弹幕轨道与密度：
 * - 4K / 宽屏（>= 1800px）：5 条错峰轨道，同屏上限 8 条（常态 7–8 条）；
 * - 普通桌面 / 笔记本（< 1800px）：4 条错峰轨道，同屏上限 6 条（常态 5–6 条）。
 * 同轨道采用恒定巡航时长（速度一致），配合 >=42% 视口追尾间距从物理上彻底杜绝后车追尾重叠。
 */
export function computeDanmakuViewportProfile(viewportWidth: number): DanmakuViewportProfile {
  if (safeNonNegative(viewportWidth) >= 1800) {
    return {
      laneCount: 5,
      laneTops: [4, 24, 44, 64, 84],
      maxActive: 8,
      dealIntervalMs: 1850,
      laneDurationsSec: [18.4, 19.6, 20.8, 19.0, 20.2],
    }
  }
  return {
    laneCount: 4,
    laneTops: [6, 30, 55, 80],
    maxActive: 6,
    dealIntervalMs: 2200,
    laneDurationsSec: [16.2, 17.4, 18.4, 16.8],
  }
}

export interface DanmakuDealerItem {
  id: string
}

export interface DanmakuDealerOptions {
  /** 错峰轨道数（4K 宽屏 5 轨，普通屏 4 轨） */
  laneCount?: number
  /** 同屏同时在飘硬上限（4K 宽屏 8 条，普通屏 6 条） */
  maxActive?: number
  /** 单条轨道最多同时在飘条数（默认 2 条，前后错开） */
  maxPerLane?: number
  /** 同轨道发下一条前，上一条至少已滑过的视口比例（默认 0.42，杜绝首尾碰撞） */
  minHeadwayRatio?: number
  /** 各轨道恒定巡航时长（ms），确保同轨后车速度绝不快于前车 */
  laneDurationsMs?: readonly number[]
  /** 真人弹幕达到阈值（默认 6 条）后，每发多少条真人弹幕穿插 1 条内置 AI 点缀（默认 5） */
  accentEveryN?: number
  /** 触发真人主导权重的最少真实同事弹幕条数（默认 6） */
  humanDominantThreshold?: number
}

export interface DealtDanmaku<T extends DanmakuDealerItem> {
  item: T
  lane: number
  durationMs: number
}

export interface DanmakuDealer<T extends DanmakuDealerItem> {
  configure: (options: DanmakuDealerOptions) => void
  syncPool: (items: readonly T[]) => void
  syncWeightedPool: (humans: readonly T[], accents: readonly T[]) => void
  enqueuePriority: (item: T) => boolean
  dealNext: (nowMs?: number) => DealtDanmaku<T> | null
  markFinished: (id: string) => void
  clearActive: () => void
  getActiveCount: () => number
}

/**
 * 单队列防追尾弹幕发牌机调度器：
 * - 同一时刻同一条 id 在屏幕上严格最多只存在 1 份（池子共 N 条则同屏 <= min(maxActive, N)）；
 * - 适配 4K 5 轨 7–8 条 / 普通屏 4 轨 5–6 条，允许单轨前后错开 1–2 条；
 * - 同轨道仅当上一条已滑过 >= 42% 视口宽度且后车巡航时长 >= 前车（不追尾）时才允许发牌，彻底杜绝首尾碰撞；
 * - 真实同事祝福 >= 6 条时以真人轮播为主，内置 AI 弹幕降频作为偶尔点缀（默认每 5 条真人穿插 1 条 AI）；
 * - 刚发出的自己祝福或 SSE 新收到的同事祝福优先进入下一安全轨道单独飘出 1 次，飘完离屏后再回轮播池排队。
 */
export function createDanmakuDealer<T extends DanmakuDealerItem>(
  initialOptions: DanmakuDealerOptions = {}
): DanmakuDealer<T> {
  let laneCount = Math.max(1, initialOptions.laneCount ?? 4)
  let maxActive = Math.max(1, initialOptions.maxActive ?? 6)
  let maxPerLane = Math.max(1, initialOptions.maxPerLane ?? 2)
  let minHeadwayRatio = Math.min(0.95, Math.max(0.2, initialOptions.minHeadwayRatio ?? 0.42))
  let accentEveryN = Math.max(1, initialOptions.accentEveryN ?? AI_ACCENT_EVERY_HUMAN_DEALS)
  let humanDominantThreshold = Math.max(1, initialOptions.humanDominantThreshold ?? HUMAN_DOMINANT_BLESSING_THRESHOLD)
  let laneDurationsMs: number[] = Array.from(
    { length: laneCount },
    (_, i) => Math.max(4000, initialOptions.laneDurationsMs?.[i] ?? (16_200 + (i % 4) * 900))
  )

  interface LaneFlight {
    id: string
    launchedAt: number
    durationMs: number
  }

  const byId = new Map<string, T>()
  let poolOrder: string[] = []
  let poolCursor = 0
  let accentOrder: string[] = []
  let accentCursor = 0
  let primaryDealsSinceAccent = 0
  const priorityQueue: string[] = []
  const activeIds = new Set<string>()
  let laneFlights: LaneFlight[][] = Array.from({ length: laneCount }, () => [])

  function isLaneSafe(lane: number, nowMs: number, nextDurationMs: number): boolean {
    const flights = laneFlights[lane]
    if (!flights || flights.length >= maxPerLane) return false
    if (flights.length === 0) return true
    const prev = flights[flights.length - 1]
    // Ensure trailing pill is never faster than leading pill AND leading pill has cleared >= minHeadwayRatio
    if (nextDurationMs < prev.durationMs) return false
    const elapsed = nowMs - prev.launchedAt
    return elapsed >= prev.durationMs * minHeadwayRatio
  }

  function pickSafeLane(nowMs: number): number {
    let bestLane = -1
    let bestCount = Number.POSITIVE_INFINITY
    let oldestLaunch = Number.POSITIVE_INFINITY

    for (let i = 0; i < laneCount; i++) {
      const durationMs = laneDurationsMs[i] ?? 17_000
      if (!isLaneSafe(i, nowMs, durationMs)) continue
      const flights = laneFlights[i]
      const count = flights.length
      const lastLaunch = count > 0 ? flights[count - 1].launchedAt : Number.NEGATIVE_INFINITY
      // Prefer emptier lanes first, then least-recently-launched lane
      if (count < bestCount || (count === bestCount && lastLaunch < oldestLaunch)) {
        bestCount = count
        oldestLaunch = lastLaunch
        bestLane = i
      }
    }
    return bestLane
  }

  function pickNextInactive(
    order: readonly string[],
    cursor: number
  ): { item: T; nextCursor: number } | null {
    const len = order.length
    if (len === 0) return null
    for (let step = 0; step < len; step++) {
      const idx = (cursor + step) % len
      const candidateId = order[idx]
      if (activeIds.has(candidateId)) continue
      const item = byId.get(candidateId)
      if (!item) continue
      return { item, nextCursor: (idx + 1) % len }
    }
    return null
  }

  return {
    configure(next) {
      const nextLaneCount = Math.max(1, next.laneCount ?? laneCount)
      laneCount = nextLaneCount
      maxActive = Math.max(1, next.maxActive ?? maxActive)
      maxPerLane = Math.max(1, next.maxPerLane ?? maxPerLane)
      if (next.minHeadwayRatio !== undefined) {
        minHeadwayRatio = Math.min(0.95, Math.max(0.2, next.minHeadwayRatio))
      }
      if (next.accentEveryN !== undefined) {
        accentEveryN = Math.max(1, next.accentEveryN)
      }
      if (next.humanDominantThreshold !== undefined) {
        humanDominantThreshold = Math.max(1, next.humanDominantThreshold)
      }
      laneDurationsMs = Array.from(
        { length: laneCount },
        (_, i) => Math.max(4000, next.laneDurationsMs?.[i] ?? laneDurationsMs[i] ?? (16_200 + (i % 4) * 900))
      )
      const resized: LaneFlight[][] = Array.from({ length: laneCount }, (_, i) => laneFlights[i] ?? [])
      laneFlights = resized
    },

    syncPool(items) {
      const nextOrder: string[] = []
      const seen = new Set<string>()
      for (const item of items) {
        const id = item?.id?.trim()
        if (!id || seen.has(id)) continue
        seen.add(id)
        byId.set(id, item)
        nextOrder.push(id)
      }
      poolOrder = nextOrder
      accentOrder = []
      accentCursor = 0
      primaryDealsSinceAccent = 0
      if (poolOrder.length === 0) {
        poolCursor = 0
      } else {
        poolCursor = poolCursor % poolOrder.length
      }
    },

    syncWeightedPool(humans, accents) {
      const humanIds: string[] = []
      const seen = new Set<string>()
      for (const item of humans) {
        const id = item?.id?.trim()
        if (!id || seen.has(id)) continue
        seen.add(id)
        byId.set(id, item)
        humanIds.push(id)
      }

      const accentIds: string[] = []
      for (const item of accents) {
        const id = item?.id?.trim()
        if (!id || seen.has(id)) continue
        seen.add(id)
        byId.set(id, item)
        accentIds.push(id)
      }

      if (humanIds.length >= humanDominantThreshold) {
        poolOrder = humanIds
        accentOrder = accentIds
        poolCursor = poolOrder.length > 0 ? poolCursor % poolOrder.length : 0
        accentCursor = accentOrder.length > 0 ? accentCursor % accentOrder.length : 0
        return
      }

      // Cold start (< threshold): interleave humans and built-in AI accents gently
      const interleaved: string[] = []
      const maxLen = Math.max(humanIds.length, accentIds.length)
      for (let i = 0; i < maxLen; i++) {
        if (i < humanIds.length) interleaved.push(humanIds[i])
        if (i < accentIds.length) interleaved.push(accentIds[i])
      }
      poolOrder = interleaved
      accentOrder = []
      accentCursor = 0
      primaryDealsSinceAccent = 0
      poolCursor = poolOrder.length > 0 ? poolCursor % poolOrder.length : 0
    },

    enqueuePriority(item) {
      const id = item?.id?.trim()
      if (!id) return false
      byId.set(id, item)
      if (!poolOrder.includes(id) && !accentOrder.includes(id)) {
        poolOrder.push(id)
      }
      if (activeIds.has(id) || priorityQueue.includes(id)) {
        return false
      }
      priorityQueue.push(id)
      return true
    },

    dealNext(nowMs = Date.now()) {
      if (activeIds.size >= maxActive) {
        return null
      }
      const lane = pickSafeLane(nowMs)
      if (lane === -1) {
        return null
      }
      const durationMs = laneDurationsMs[lane] ?? 17_000

      // 1. Drain priority queue first
      while (priorityQueue.length > 0) {
        const nextId = priorityQueue.shift()
        if (!nextId || activeIds.has(nextId)) continue
        const item = byId.get(nextId)
        if (!item) continue
        activeIds.add(nextId)
        laneFlights[lane].push({ id: nextId, launchedAt: nowMs, durationMs })
        if (accentOrder.length > 0 && !accentOrder.includes(nextId)) {
          primaryDealsSinceAccent += 1
        }
        return { item, lane, durationMs }
      }

      // 2. Human-dominant mode: occasionally weave in 1 built-in AI accent after every accentEveryN human deals
      if (accentOrder.length > 0 && primaryDealsSinceAccent >= accentEveryN) {
        const accentPick = pickNextInactive(accentOrder, accentCursor)
        if (accentPick) {
          accentCursor = accentPick.nextCursor
          primaryDealsSinceAccent = 0
          activeIds.add(accentPick.item.id)
          laneFlights[lane].push({ id: accentPick.item.id, launchedAt: nowMs, durationMs })
          return { item: accentPick.item, lane, durationMs }
        }
      }

      // 3. Regular primary pool rotation (strictly non-active id)
      const primaryPick = pickNextInactive(poolOrder, poolCursor)
      if (primaryPick) {
        poolCursor = primaryPick.nextCursor
        if (accentOrder.length > 0) {
          primaryDealsSinceAccent += 1
        }
        activeIds.add(primaryPick.item.id)
        laneFlights[lane].push({ id: primaryPick.item.id, launchedAt: nowMs, durationMs })
        return { item: primaryPick.item, lane, durationMs }
      }

      return null
    },

    markFinished(id) {
      activeIds.delete(id)
      for (const flights of laneFlights) {
        const idx = flights.findIndex(f => f.id === id)
        if (idx !== -1) {
          flights.splice(idx, 1)
        }
      }
    },

    clearActive() {
      activeIds.clear()
      priorityQueue.length = 0
      primaryDealsSinceAccent = 0
      laneFlights = Array.from({ length: laneCount }, () => [])
    },

    getActiveCount() {
      return activeIds.size
    },
  }
}

/**
 * 按 id 严格去重合并同事弹幕（防止 POST 返回与 SSE 广播重复飘出同一条）。
 */
export function mergeUniqueBlessings(
  existing: readonly RecapBlessing[],
  incoming: readonly RecapBlessing[]
): { list: RecapBlessing[]; added: RecapBlessing[] } {
  const seen = new Set<string>()
  const list: RecapBlessing[] = []
  for (const item of existing) {
    const id = item?.id?.trim()
    if (!id || seen.has(id)) continue
    seen.add(id)
    list.push(item)
  }

  const added: RecapBlessing[] = []
  for (const item of incoming) {
    const id = item?.id?.trim()
    if (!id || seen.has(id)) continue
    seen.add(id)
    list.push(item)
    added.push(item)
  }

  return { list, added }
}
