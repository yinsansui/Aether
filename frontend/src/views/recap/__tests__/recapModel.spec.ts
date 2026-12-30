import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, nextTick, type App } from 'vue'
import {
  buildRecapRequestParams,
  normalizeRecapQueryValue,
  parseRecapBlessingSseEvent,
  type AnnualRecapResponse,
  type RecapBlessing,
  type RecapModelBill,
} from '@/api/recap'
import {
  buildBuiltinAiDanmaku,
  buildRecapFigurineCycles,
  NEWYEAR_CREW,
  orderNewYearCrewForPrimary,
} from '@/views/recap/recapAssets'
import { exportKeepsakePng, truncateCanvasText } from '@/views/recap/recapExport'
import {
  buildHeatmapCalendar,
  buildModelBillDisplay,
  buildSeasonColumns,
  buildSeasonDisplayModel,
  canScrollableElementConsumeWheel,
  computeDanmakuViewportProfile,
  computePostcardCanvasLayout,
  countBlessingChars,
  createDanmakuDealer,
  createWheelPagerGuard,
  describeMaxContext,
  extractBlessingAvatarChar,
  fmtCacheHitPct,
  fmtDiscountZhe,
  fmtFamilyReqsCompact,
  fmtLatestLateNightHour,
  fmtOutputTokensZh,
  fmtTokensHero,
  fmtTokensShort,
  fmtUsd,
  formatBookCountLabel,
  formatRankDisplay,
  getQuickBlessingPresets,
  hasOpenRecapDialog,
  isRecapInputFocused,
  MAX_BLESSING_CHARS,
  mergeUniqueBlessings,
  normalizeBlessingContent,
  normalizeWheelDelta,
  parseRecapYear,
  pickClassicsForOutput,
  resolveCompanionKey,
  summarizeOutputBookMilestone,
  validateBlessingDraft,
} from '@/views/recap/recapModel'
import AnnualRecapView from '@/views/recap/AnnualRecapView.vue'
import Card02Seasons from '@/views/recap/components/Card02Seasons.vue'
import Card03Bill from '@/views/recap/components/Card03Bill.vue'
import Card05Keepsake from '@/views/recap/components/Card05Keepsake.vue'
import Card06Gratitude from '@/views/recap/components/Card06Gratitude.vue'

const {
  mockGetMyAnnualRecap,
  mockGetRecapBlessings,
  mockCreateRecapBlessing,
  mockStreamRecapBlessings,
} = vi.hoisted(() => ({
  mockGetMyAnnualRecap: vi.fn(),
  mockGetRecapBlessings: vi.fn(),
  mockCreateRecapBlessing: vi.fn(),
  mockStreamRecapBlessings: vi.fn(),
}))

vi.mock('vue-router', () => ({
  useRoute: () => ({ params: { year: '2026' }, query: {} }),
}))

vi.mock('@/stores/auth', () => ({
  useAuthStore: () => ({
    canAccessAdmin: false,
    user: { id: 'u1', username: 'alice', display_name: 'Alice', role: 'user' },
  }),
}))

vi.mock('@/api/recap', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/recap')>()
  return {
    ...actual,
    getMyAnnualRecap: (...args: unknown[]) => mockGetMyAnnualRecap(...args),
    getRecapBlessings: (...args: unknown[]) => mockGetRecapBlessings(...args),
    createRecapBlessing: (...args: unknown[]) => mockCreateRecapBlessing(...args),
    streamRecapBlessings: (...args: unknown[]) => mockStreamRecapBlessings(...args),
  }
})

const mountedApps: Array<{ app: App; root: HTMLElement }> = []

afterEach(() => {
  vi.useRealTimers()
  for (const { app, root } of mountedApps.splice(0)) {
    app.unmount()
    root.remove()
  }
  mockGetRecapBlessings.mockReset()
  mockCreateRecapBlessing.mockReset()
  mockStreamRecapBlessings.mockReset()
})

function makeSampleRecap(overrides?: Partial<AnnualRecapResponse>): AnnualRecapResponse {
  return {
    year: 2026,
    computed_at: '2026-12-29T00:00:00Z',
    has_data: true,
    identity: { user_id: 'u1', username: 'alice', display_name: 'Alice', is_admin: true },
    personal: {
      summary: {
        first_date: '2026-09-18',
        last_date: '2026-12-27',
        active_days: 93,
        total_requests: 3000,
        success_requests: 2980,
        input_tokens: 1_000_000,
        output_tokens: 1_200_000,
        cache_read_tokens: 9_000_000,
        total_tokens: 11_200_000,
        cache_hit_rate: 0.9,
      },
      top_family: 'GPT',
      top_model: 'gpt-6.3-astra',
      streak: { len: 10, start_date: '2026-12-18', end_date: '2026-12-27' },
      peak_day: {
        date: '2026-11-26',
        requests: 500,
        total_tokens: 2_000_000,
        output_tokens: 200_000,
        top_model: 'gpt-6.2-sol',
        top_model_requests: 420,
      },
      monthly_models: [],
      billing: {
        official_with_cache: 500,
        official_no_cache: 2000,
        actual_paid: 25,
        net_saved: 475,
        discount_ratio: 0.05,
        model_bills: [],
      },
      rank: { total_users: 142, beat_users: 139, exact_rank: 3, percentile: 97.9 },
      daily_curve: [
        { date: '2026-09-18', requests: 100, tokens: 1_000_000 },
        { date: '2026-11-26', requests: 500, tokens: 2_000_000 },
        { date: '2026-12-27', requests: 200, tokens: 1_500_000 },
      ],
      highlights: {
        late_night_reqs: 12,
        latest_late_night_hour: '2026-12-27T04:00:00+08:00',
        late_night_companions: 2,
        max_context: 359_980,
        ws_reqs: null,
        deep_thinking_pct: 80.5,
        deep_thinking_samples: 120,
      },
    },
    company: {
      first_date: '2026-09-17',
      last_date: '2026-12-27',
      active_users: 142,
      total_requests: 100_000,
      total_tokens: 10_000_000_000,
      official_with_cache: 50000,
      official_no_cache: 200000,
      actual_paid: 2500,
      net_saved: 47500,
      discount_ratio: 0.05,
      family_totals: [
        { family: 'GPT', requests: 60_000, tokens: 6_000_000_000, share_pct: 60 },
        { family: 'DeepSeek', requests: 35_000, tokens: 3_500_000_000, share_pct: 35 },
        { family: 'Claude', requests: 4_000, tokens: 400_000_000, share_pct: 4 },
        { family: 'Gemini', requests: 1_000, tokens: 100_000_000, share_pct: 1 },
      ],
      monthly_family_shares: [
        { ym: '2026-09', gpt_pct: 40, deepseek_pct: 55, claude_pct: 4, gemini_pct: 1 },
        { ym: '2026-12', gpt_pct: 80, deepseek_pct: 15, claude_pct: 4, gemini_pct: 1 },
      ],
    },
    admin_only: {
      fallback_count: 18,
      providers: [
        { provider_name: 'Primary-OpenAI', requests: 80_000, tokens: 8_000_000_000, actual_cost: 2100 },
      ],
    },
    ...overrides,
  }
}

describe('recapModel — classics bookshelf tier selection & low-output copy', () => {
  it('picks light tier books for < 2M output tokens', () => {
    const books = pickClassicsForOutput(1_200_000)
    expect(books.map(b => b.id)).toEqual(['prince', 'tolive', 'fortress'])
    expect(books[0].count).toBe(26)
    expect(books[1].count).toBe(7)
    expect(books[2].count).toBe(3)
  })

  it('picks mid-low tier books for 2M..8M output tokens', () => {
    const books = pickClassicsForOutput(4_500_000)
    expect(books.map(b => b.id)).toEqual(['fortress', 'redchamber', 'threebody'])
    expect(books[0].count).toBe(13)
  })

  it('picks medium tier books for 8M..50M output tokens', () => {
    const books = pickClassicsForOutput(12_800_000)
    expect(books.map(b => b.id)).toEqual(['redchamber', 'harry', 'fourclassics'])
    expect(books[0].count).toBe(11)
    expect(books[1].count).toBe(5)
    expect(books[2].count).toBe(3)
  })

  it('picks heavyweight tier books for >= 50M output tokens', () => {
    const books = pickClassicsForOutput(119_942_101)
    expect(books.map(b => b.id)).toEqual(['threebody', 'fourclassics', 'jinyong'])
    expect(books[0].count).toBe(90)
    expect(books[1].count).toBe(25)
    expect(books[2].count).toBe(8)
  })

  it('never displays "写完 0 本" or "≈ 0" for low output (< 1 copy of 《小王子》)', () => {
    const lowTokens = 12_000 // ~8,000 Chinese chars (< 30,000 chars of 《小王子》)
    const books = pickClassicsForOutput(lowTokens)
    expect(formatBookCountLabel(books[0])).toBe('≈ 0.3')
    expect(formatBookCountLabel(books[1])).toBe('不足 0.1')
    expect(formatBookCountLabel(books[2])).toBe('不足 0.1')

    const milestone = summarizeOutputBookMilestone(lowTokens)
    expect(milestone.hasFullBook).toBe(false)
    expect(milestone.washiNote).not.toContain('0 本')

    const zeroMilestone = summarizeOutputBookMilestone(0)
    expect(zeroMilestone.hasFullBook).toBe(false)
    expect(zeroMilestone.washiNote).toBe('不足 1 本《小王子》')

    const recap = makeSampleRecap()
    recap.personal.summary.output_tokens = lowTokens
    const cycles = buildRecapFigurineCycles(recap)
    expect(cycles.c4Primary[0].note).not.toContain('0 本')

    expect(fmtOutputTokensZh(Number.NaN)).toBe('0')
    expect(describeMaxContext(359_980)).toContain('《围城》')
    expect(describeMaxContext(null)).toBeNull()
  })
})

describe('recapModel — adaptive model bill breakdown', () => {
  it('never produces an "others 0 models" row for 1-4 models', () => {
    const oneModel: RecapModelBill[] = [
      { model: 'gpt-6.3-astra', requests: 120, tokens: 5_000_000, actual_paid: 12.5, official_price: 120 },
    ]
    const res1 = buildModelBillDisplay(oneModel)
    expect(res1.top).toHaveLength(1)
    expect(res1.others).toHaveLength(0)

    const twoModels: RecapModelBill[] = [
      ...oneModel,
      { model: 'deepseek-flash', requests: 40, tokens: 1_000_000, actual_paid: 0.1, official_price: 2.0 },
    ]
    const res2 = buildModelBillDisplay(twoModels)
    expect(res2.top).toHaveLength(2)
    expect(res2.others).toHaveLength(0)
  })

  it('folds remaining models beyond Top 4 into others with accurate totals', () => {
    const bills: RecapModelBill[] = [
      { model: 'gpt-6.3-astra', requests: 78032, tokens: 8_119_434_310, actual_paid: 78.88, official_price: 7111.51 },
      { model: 'gpt-6.2-sol', requests: 71311, tokens: 11_135_017_334, actual_paid: 64.43, official_price: 1979.8 },
      { model: 'deepseek-flash', requests: 65600, tokens: 8_415_070_173, actual_paid: 52.25, official_price: 196.64 },
      { model: 'gpt-6.1-sol', requests: 32882, tokens: 5_088_875_802, actual_paid: 34.27, official_price: 1002.88 },
      { model: 'claude-sonnet-5-5', requests: 278, tokens: 58_522_742, actual_paid: 9.42, official_price: 13.17 },
      { model: 'gpt-6-sol', requests: 4960, tokens: 564_750_496, actual_paid: 9.21, official_price: 188.24 },
    ]
    const res = buildModelBillDisplay(bills)
    expect(res.top.map(item => item.model)).toEqual([
      'gpt-6.3-astra',
      'gpt-6.2-sol',
      'deepseek-flash',
      'gpt-6.1-sol',
    ])
    expect(res.others).toHaveLength(2)
    expect(res.othersPaid).toBeCloseTo(18.63, 2)
    expect(res.othersOfficial).toBeCloseTo(201.41, 2)
    expect(res.top[0].barPct).toBe(100)
    expect(res.othersBarPct).toBeGreaterThan(0)
  })

  it('falls back to token basis when all actual_paid are 0 without NaN bars', () => {
    const freeBills: RecapModelBill[] = [
      { model: 'deepseek-flash', requests: 100, tokens: 500_000, actual_paid: 0, official_price: 0 },
      { model: 'gemini-4-flash', requests: 50, tokens: 200_000, actual_paid: 0, official_price: 0 },
    ]
    const res = buildModelBillDisplay(freeBills)
    expect(res.top).toHaveLength(2)
    expect(Number.isFinite(res.top[0].barPct)).toBe(true)
    expect(res.top[0].barPct).toBe(100)
  })
})

describe('recapModel — zero official price, NaN/Infinity guards & privacy detection', () => {
  it('never formats NaN, Infinity, or 0.0 折 for edge costs', () => {
    expect(fmtDiscountZhe({ official_with_cache: 0, actual_paid: 0, discount_ratio: null }, 'full')).toBeNull()
    expect(fmtDiscountZhe({ official_with_cache: 100, actual_paid: 0, discount_ratio: 0 }, 'full')).toBe('全额减免')
    expect(fmtDiscountZhe({ official_with_cache: 100, actual_paid: 0, discount_ratio: 0 }, 'short')).toBe('全免')
    expect(fmtDiscountZhe({ official_with_cache: 1000, actual_paid: 1, discount_ratio: 0.001 }, 'full')).toBe('不到 0.1 折')
    expect(fmtDiscountZhe({ official_with_cache: 10859.61, actual_paid: 262.13, discount_ratio: 262.13 / 10859.61 }, 'full')).toBe('折合 0.24 折')
    expect(fmtDiscountZhe({ official_with_cache: 100, actual_paid: 100, discount_ratio: 1 }, 'full')).toBeNull()
    expect(fmtDiscountZhe({ official_with_cache: 100, actual_paid: 10, discount_ratio: Number.POSITIVE_INFINITY }, 'full')).toBeNull()
    expect(fmtUsd(Number.NaN)).toBe('$0.00')
    expect(fmtCacheHitPct(Number.POSITIVE_INFINITY)).toBe('0.0')
    expect(fmtCacheHitPct(0.9624)).toBe('96.2')
    expect(fmtLatestLateNightHour('2026-12-28T04:00:00+08:00')).toBe('12-28 凌晨 4 点')
  })

  it('computes 5:3 integer desktop postcard canvas dimensions up to 1680x1008 (4K) with zero vertical overflow at 1280x720 and 1040x624', () => {
    // 4K external monitor logical viewports -> 1680x1008 max cap at 1:1 scale
    expect(computePostcardCanvasLayout(2560, 1440)).toEqual({
      width: 1680,
      height: 1008,
      scale: 1,
      canvasScale: 1.6154,
    })
    expect(computePostcardCanvasLayout(3008, 1692)).toEqual({
      width: 1680,
      height: 1008,
      scale: 1,
      canvasScale: 1.6154,
    })

    // 4K default 2x / 1080p (1920x1080) -> fits cleanly to 1380x828 at 1:1 scale
    const fhd = computePostcardCanvasLayout(1920, 1080)
    expect(fhd).toEqual({
      width: 1380,
      height: 828,
      scale: 1,
      canvasScale: 1.3269,
    })
    expect(fhd.height + 175).toBeLessThanOrEqual(1080)

    // 14" laptop (1440x900) -> smoothly fits without overflow at 1:1 scale
    const laptop14 = computePostcardCanvasLayout(1440, 900)
    expect(laptop14.scale).toBe(1)
    expect(laptop14.width).toBe(1150)
    expect(laptop14.height).toBe(690)
    expect(laptop14.height + 175).toBeLessThanOrEqual(900)

    // Tighter 1280x720 laptop -> integer 5:3 that fits strictly within 720px (reserveY=175) at scale=1
    const tight = computePostcardCanvasLayout(1280, 720)
    expect(tight).toEqual({
      width: 905,
      height: 543,
      scale: 1,
      canvasScale: 0.8702,
    })
    expect(tight.height + 175).toBeLessThanOrEqual(720)

    // Compact 1040x624 viewport -> graceful scale fallback that fits strictly within 624px (reserveY=175)
    const compact = computePostcardCanvasLayout(1040, 624)
    expect(compact.width).toBe(900)
    expect(compact.height).toBe(540)
    expect(compact.scale).toBeLessThan(1)
    expect(Math.round(compact.height * compact.scale) + 175).toBeLessThanOrEqual(624)

    // Small viewport -> graceful scale fallback on 900x540 base
    const small = computePostcardCanvasLayout(640, 500)
    expect(small.width).toBe(900)
    expect(small.height).toBe(540)
    expect(small.scale).toBeLessThan(1)
  })

  it('normalizes WheelEvent.deltaMode across pixel, line, and page modes', () => {
    expect(normalizeWheelDelta(30, 0, 900)).toBe(30)
    expect(normalizeWheelDelta(1, 1, 900)).toBe(32)
    expect(normalizeWheelDelta(-2, 1, 900)).toBe(-64)
    expect(normalizeWheelDelta(1, 2, 900)).toBe(900)
    expect(normalizeWheelDelta(-1, 2, 720)).toBe(-720)
    expect(normalizeWheelDelta(0, 1, 900)).toBe(0)
  })

  it('prevents trackpad inertia double-flip across cooldown and avoids locking reverse at boundaries', () => {
    const guard = createWheelPagerGuard({
      cooldownMs: 450,
      silenceUnlockMs: 200,
      threshold: 24,
      gestureWindowMs: 160,
    })

    let idx = 0
    const canStep = (step: -1 | 1) => {
      const next = idx + step
      return next >= 0 && next < 6
    }

    // At first card (idx=0): scrolling up does NOT flip and does NOT lock reverse direction
    expect(guard.consume(-40, 0, canStep)).toBe(0)
    expect(guard.consume(40, 16, canStep)).toBe(1)
    idx = 1

    // Continuous MacBook inertia tail every 48ms through 592ms (past 450ms cooldown!) must NOT double-flip
    for (let t = 64; t <= 640; t += 48) {
      expect(guard.consume(28, t, canStep)).toBe(0)
    }

    // Only 150ms silence (< 200ms) still stays locked
    expect(guard.consume(36, 790, canStep)).toBe(0)

    // After >= 200ms silence gap (790 + 210 = 1000) and past cooldown -> cleanly unlocks and flips
    expect(guard.consume(36, 1000, canStep)).toBe(1)
    idx = 2

    // Jump to last card (idx=5) after silence: scrolling down does NOT lock immediate reverse scroll up
    idx = 5
    expect(guard.consume(40, 1500, canStep)).toBe(0)
    expect(guard.consume(-40, 1516, canStep)).toBe(-1)
  })

  it('does not hijack wheel events inside scrollable containers, admin drawer, or when any dialog is open', () => {
    const boundary = document.createElement('main')
    const list = document.createElement('div')
    list.style.overflowY = 'auto'
    const item = document.createElement('div')
    list.appendChild(item)
    boundary.appendChild(list)

    const outsideCard = document.createElement('div')
    boundary.appendChild(outsideCard)

    const adminDrawer = document.createElement('div')
    adminDrawer.className = 'admin-drawer'
    const adminHeader = document.createElement('div')
    adminDrawer.appendChild(adminHeader)
    boundary.appendChild(adminDrawer)

    document.body.appendChild(boundary)

    Object.defineProperty(list, 'scrollHeight', { value: 400, configurable: true })
    Object.defineProperty(list, 'clientHeight', { value: 200, configurable: true })
    list.scrollTop = 50

    // Middle of scrollable list -> consumes both down and up wheel
    expect(canScrollableElementConsumeWheel(item, boundary, 0, 40)).toBe(true)
    expect(canScrollableElementConsumeWheel(item, boundary, 0, -40)).toBe(true)

    // At top -> up wheel passes through, down wheel stays inside
    list.scrollTop = 0
    expect(canScrollableElementConsumeWheel(item, boundary, 0, -40)).toBe(false)
    expect(canScrollableElementConsumeWheel(item, boundary, 0, 40)).toBe(true)

    // At bottom -> down wheel passes through, up wheel stays inside
    list.scrollTop = 200
    expect(canScrollableElementConsumeWheel(item, boundary, 0, 40)).toBe(false)
    expect(canScrollableElementConsumeWheel(item, boundary, 0, -40)).toBe(true)

    // Card 05 admin drawer protects entire drawer area even on non-scrollable header
    expect(canScrollableElementConsumeWheel(adminHeader, boundary, 0, 60)).toBe(true)
    expect(canScrollableElementConsumeWheel(outsideCard, boundary, 0, 60)).toBe(false)

    // Open dialog blocks page-wide wheel flipping whether pointer is inside OR outside the dialog
    const dialog = document.createElement('div')
    dialog.setAttribute('role', 'dialog')
    const inner = document.createElement('span')
    dialog.appendChild(inner)
    boundary.appendChild(dialog)
    expect(canScrollableElementConsumeWheel(inner, boundary, 0, 60)).toBe(true)
    expect(canScrollableElementConsumeWheel(outsideCard, boundary, 0, 60)).toBe(true)

    boundary.remove()
  })

  it('parses route year safely with fallback to 2026', () => {
    expect(parseRecapYear(undefined)).toBe(2026)
    expect(parseRecapYear('2026')).toBe(2026)
    expect(parseRecapYear('2024')).toBe(2024)
    expect(parseRecapYear('2030')).toBe(2030)
    expect(parseRecapYear('2023')).toBe(2026)
    expect(parseRecapYear('2031')).toBe(2026)
    expect(parseRecapYear('abc')).toBe(2026)
  })

  it('normalizes preview query params and omits blank values', () => {
    expect(normalizeRecapQueryValue('  changzhenhao  ')).toBe('changzhenhao')
    expect(normalizeRecapQueryValue(['  u-123  ', 'u-456'])).toBe('u-123')
    expect(normalizeRecapQueryValue([null, 'u-456'])).toBeUndefined()
    expect(normalizeRecapQueryValue('   ')).toBeUndefined()
    expect(normalizeRecapQueryValue(undefined)).toBeUndefined()

    expect(buildRecapRequestParams(undefined)).toBeUndefined()
    expect(buildRecapRequestParams({ userId: '  ', username: '' })).toBeUndefined()
    expect(buildRecapRequestParams({ username: ' changzhenhao ' })).toEqual({
      username: 'changzhenhao',
    })
    expect(buildRecapRequestParams({ userId: ' u-1 ', username: '  ' })).toEqual({
      user_id: 'u-1',
    })
    expect(buildRecapRequestParams({ userId: 'u-1', username: 'changzhenhao' })).toEqual({
      user_id: 'u-1',
      username: 'changzhenhao',
    })
  })
})

describe('recapModel — dynamic heatmap calendar, padding separation & year boundary', () => {
  it('separates activeSpanDays from week-aligned padding and marks leading padding cells', () => {
    const cal = buildHeatmapCalendar(
      [
        { date: '2026-09-18', requests: 2541, tokens: 299_561_995 },
        { date: '2026-10-20', requests: 5198, tokens: 697_773_416 },
        { date: '2026-11-09', requests: 2115, tokens: 244_958_883 },
        { date: '2026-11-26', requests: 9709, tokens: 1_515_363_783 },
        { date: '2026-12-27', requests: 1879, tokens: 171_000_650 },
      ],
      {
        date: '2026-11-26',
        requests: 9709,
        total_tokens: 1_515_363_783,
        output_tokens: 3_281_253,
        top_model: 'gpt-6.2-sol',
        top_model_requests: 9335,
      },
      { len: 49, start_date: '2026-11-09', end_date: '2026-12-27' },
      2026
    )

    expect(cal.weeks).toBe(15)
    expect(cal.activeSpanDays).toBe(101) // 2026-09-18..2026-12-27 inclusive, NOT 105!
    expect(cal.monthLabels.map(m => m.label)).toEqual(['9月', '10月', '11月', '12月'])

    // Leading Mon-Thu (2026-09-14..17) before first active day must be padding
    const leadingPadding = cal.cells.slice(0, 4)
    expect(leadingPadding.every(c => c.isPadding)).toBe(true)

    const firstActive = cal.cells.find(c => c.iso === '2026-09-18')
    expect(firstActive?.isPadding).toBe(false)

    const peakCell = cal.cells.find(c => c.iso === '2026-11-26')
    expect(peakCell?.isPeak).toBe(true)
    expect(peakCell?.level).toBe(4)

    const streakCell = cal.cells.find(c => c.iso === '2026-11-09')
    expect(streakCell?.isStreakStart).toBe(true)
  })

  it('marks next-year overflow cells (2027-01-01..03) as padding and omits bogus Jan label', () => {
    const cal = buildHeatmapCalendar(
      [
        { date: '2026-12-01', requests: 20, tokens: 100_000 },
        { date: '2026-12-31', requests: 50, tokens: 300_000 },
      ],
      null,
      { len: 1, start_date: '2026-12-31', end_date: '2026-12-31' },
      2026
    )

    expect(cal.activeSpanDays).toBe(31)
    expect(cal.monthLabels.map(m => m.label)).toEqual(['12月'])

    const overflow2027 = cal.cells.filter(c => c.iso.startsWith('2027-'))
    expect(overflow2027).toHaveLength(3) // 2027-01-01, 02, 03 (Fri, Sat, Sun)
    expect(overflow2027.every(c => c.isPadding)).toBe(true)
  })
})

describe('recapModel — seasons neutral Other-only month, rank & canvas truncation', () => {
  it('uses neutral copy when lead_family/lead_model are null and names concrete model in first month', () => {
    const cols = buildSeasonColumns(
      [
        {
          ym: '2026-03',
          total_requests: 80,
          total_tokens: 500_000,
          lead_model: null,
          lead_family: null,
          lead_share_pct: 0,
          models: [],
        },
        {
          ym: '2026-04',
          total_requests: 200,
          total_tokens: 2_000_000,
          lead_model: 'deepseek-flash',
          lead_family: 'DeepSeek',
          lead_share_pct: 80.3,
          models: [{ model: 'deepseek-flash', requests: 161, tokens: 1_600_000 }],
        },
      ],
      null
    )

    expect(cols[0].leadFamily).toBeNull()
    expect(cols[0].leadModel).toBeNull()
    expect(cols[0].badgeClass).toBe('badge-neutral')
    expect(cols[0].note).not.toContain('GPT')
    expect(cols[0].note).toContain('其他模型')

    expect(cols[1].note).toContain('deepseek-flash')
    expect(cols[1].note).toContain('80.3%')
  })

  it('shows exact rank when opted in for Top 20 and defaults to ABC partner percentile', () => {
    const top20 = { total_users: 142, beat_users: 139, exact_rank: 3, percentile: 97.887 }
    expect(formatRankDisplay(top20, true)).toMatchObject({
      showingExact: true,
      primary: '#3 / 142',
    })
    expect(formatRankDisplay(top20, false)).toMatchObject({
      showingExact: false,
      primary: '超越 97.9% ABC 伙伴',
    })

    const outsideTop20 = { total_users: 142, beat_users: 90, exact_rank: null, percentile: 63.38 }
    expect(formatRankDisplay(outsideTop20, true)).toMatchObject({
      showingExact: false,
      primary: '超越 63.4% ABC 伙伴',
    })
  })

  it('resolves companion sprite key and truncates long display names for canvas export', () => {
    expect(resolveCompanionKey('GPT', 'gpt-6.3-astra')).toBe('gpt-astra')
    expect(resolveCompanionKey('DeepSeek', 'deepseek-flash')).toBe('deepseek')
    expect(resolveCompanionKey(null, null)).toBe('gpt-astra')

    const mockCtx = {
      measureText: (text: string) => ({ width: text.length * 10 }) as TextMetrics,
    }
    expect(truncateCanvasText(mockCtx, 'Alice', 100)).toBe('Alice')
    const truncated = truncateCanvasText(mockCtx, 'VeryLongDisplayNameThatWouldCollideWithRightFigurines', 120)
    expect(truncated.endsWith('…')).toBe(true)
    expect(mockCtx.measureText(truncated).width).toBeLessThanOrEqual(120)
  })
})

describe('Card05Keepsake — locked warm cream paper, ABC copy, tooltip avoidance & figurine cycling', () => {
  it('locks warm cream paper, keeps front privacy-friendly, and brands back with ABC copy', () => {
    const recap = makeSampleRecap()
    const cycles = buildRecapFigurineCycles(recap)
    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap,
        cycles,
        flipped: false,
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })

    // Locked warm cream paper only
    expect(root.querySelectorAll('.paper-cream')).toHaveLength(2)
    expect(root.querySelectorAll('.paper-charcoal')).toHaveLength(0)

    // Front face: total Token + ABC partner percentile, ZERO dollar amounts, ZERO exact rank, ZERO Fallback
    const frontText = root.querySelector('.flip-front')?.textContent ?? ''
    expect(frontText).toContain('超越 97.9% ABC 伙伴')
    expect(frontText).toContain('ABC · AETHER')
    expect(frontText).not.toContain('$')
    expect(frontText).not.toContain('#3')
    expect(frontText).not.toContain('Fallback')
    expect(frontText).not.toContain('ABCer')

    // Back face: ABC branding, pure-typography corporate stamp, company totals, admin Fallback drawer
    const backText = root.querySelector('.flip-back')?.textContent ?? ''
    expect(backText).toContain('ABC · STATE OF AI')
    expect(backText).toContain('ABC 总 Token')
    expect(backText).toContain('ABC 实付')
    expect(backText).toContain('ABC 9 → 12 月主力份额迁徙')
    expect(backText).toContain('ABC')
    expect(backText).toContain('AETHER')
    expect(backText).toContain('2026')
    expect(backText).toContain('$50,000')
    expect(backText).toContain('$2,500')
    expect(backText).toContain('超越 97.9% ABC 伙伴')
    expect(backText).toContain('Fallback 容灾切换')
    expect(backText).not.toContain('ABCer')
  })

  it('positions heatmap tooltip accurately across 900x540, 1040x624, 1380x828 and 1680x1008 canvas scales', async () => {
    const recap = makeSampleRecap()
    // 2026-09-21 is Monday (row 0), 2026-09-22 is Tuesday (row 1), 2026-09-23 is Wednesday (row 2)
    recap.personal.daily_curve = [
      { date: '2026-09-21', requests: 30, tokens: 300_000 },
      { date: '2026-09-22', requests: 40, tokens: 400_000 },
      { date: '2026-09-23', requests: 50, tokens: 500_000 },
    ]
    const cycles = buildRecapFigurineCycles(recap)

    for (const width of [900, 1040, 1380, 1680]) {
      const canvasScale = Number((width / 1040).toFixed(4))
      const root = document.createElement('div')
      document.body.appendChild(root)

      const app = createApp({
        setup: () => () => h(Card05Keepsake, {
          recap,
          cycles,
          canvasScale,
          flipped: false,
        }),
      })
      app.mount(root)
      mountedApps.push({ app, root })

      const dots = root.querySelectorAll<SVGCircleElement>('.hm-svg-dot')
      expect(dots.length).toBeGreaterThanOrEqual(3)

      const panel = root.querySelector<HTMLElement>('.dot-hm-panel')!
      const panelWidth = Math.round(656 * canvasScale)
      Object.defineProperty(panel, 'offsetWidth', { value: panelWidth, configurable: true })

      dots[0].dispatchEvent(new MouseEvent('mouseenter'))
      await nextTick()
      const tipEl = root.querySelector<HTMLElement>('.hm-paper-tip')!
      expect(tipEl.classList.contains('is-below')).toBe(true)
      const tipWidth = Math.round(310 * canvasScale)
      Object.defineProperty(tipEl, 'offsetWidth', { value: tipWidth, configurable: true })

      dots[0].dispatchEvent(new MouseEvent('mouseenter'))
      await nextTick()
      await nextTick()
      const leftPx = parseFloat(tipEl.style.left)
      expect(leftPx).toBeGreaterThanOrEqual(Math.ceil(tipWidth / 2))
      expect(leftPx).toBeLessThanOrEqual(panelWidth - Math.ceil(tipWidth / 2))

      // Hover Tuesday (row 1) -> flips below
      dots[1].dispatchEvent(new MouseEvent('mouseenter'))
      await nextTick()
      expect(root.querySelector('.hm-paper-tip')?.classList.contains('is-below')).toBe(true)

      // Hover Wednesday (row 2) -> stays above
      dots[2].dispatchEvent(new MouseEvent('mouseenter'))
      await nextTick()
      expect(root.querySelector('.hm-paper-tip')?.classList.contains('is-below')).toBe(false)
    }
  })

  it('cycles DeepSeek figurine poses smoothly on repeated clicks without resetting index', async () => {
    const recap = makeSampleRecap()
    const cycles = buildRecapFigurineCycles(recap)
    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap,
        cycles,
        flipped: false,
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })

    const dsImg = root.querySelector<HTMLImageElement>('img[alt="DeepSeek 伙伴"]')
    const noteEl = root.querySelector('.flip-front .washi-note')
    expect(dsImg).not.toBeNull()
    const initialSrc = dsImg!.getAttribute('src')
    expect(initialSrc).toBe(cycles.c5Ds[0].src)

    // 1st click -> advances to index 1
    dsImg!.click()
    await nextTick()
    expect(dsImg!.getAttribute('src')).toBe(cycles.c5Ds[1].src)
    expect(noteEl?.textContent?.trim()).toBe(cycles.c5Ds[1].note)

    // 2nd click -> advances to index 2 (does NOT jump back to index 0!)
    dsImg!.click()
    await nextTick()
    expect(dsImg!.getAttribute('src')).toBe(cycles.c5Ds[2].src)
    expect(noteEl?.textContent?.trim()).toBe(cycles.c5Ds[2].note)
  })
})

describe('recapModel & api/recap — blessing 20-char Unicode validation, single-queue dealer, anonymous & SSE stream', () => {
  it('enforces 20 Unicode character limit with backend control-char normalization and verifies finalized copy without hardcoded 2027', () => {
    expect(MAX_BLESSING_CHARS).toBe(20)
    expect(countBlessingChars('🎉'.repeat(20))).toBe(20)
    expect(normalizeBlessingContent(' \r新\n年\u2028好\t ')).toBe('新 年 好')
    expect(normalizeBlessingContent('\n \0\t')).toBe('')
    expect(validateBlessingDraft('   ').valid).toBe(false)
    expect(validateBlessingDraft('\n \0\t').valid).toBe(false)
    expect(validateBlessingDraft(`  ${'🎉'.repeat(20)}  `)).toEqual({
      valid: true,
      trimmed: '🎉'.repeat(20),
      length: 20,
      error: null,
    })
    expect(validateBlessingDraft('🎉'.repeat(21)).valid).toBe(false)
    expect(validateBlessingDraft('祝各位伙伴新年快乐万事胜意一路绿灯零告警冲').valid).toBe(false)

    const forbidden = /编译|加班|下班|P0|告警|ABCer|Grok|Kimi|GLM/i

    const presets = getQuickBlessingPresets(2026)
    expect(presets).toEqual([
      '告别2026，祝ABC来年越做越好！',
      '2026辛苦啦，提前祝大家新岁平安喜乐',
      '愿2027吃得好睡得香，烦恼全清零 ✨',
      '谢谢2026并肩同行，2027一起更精彩',
      '愿新的一年身体健康、开心自在、万事胜意',
    ])
    for (const preset of presets) {
      expect(countBlessingChars(preset)).toBeLessThanOrEqual(MAX_BLESSING_CHARS)
      expect(validateBlessingDraft(preset).valid).toBe(true)
      expect(preset).not.toMatch(forbidden)
    }

    const aiDanmaku = buildBuiltinAiDanmaku(2026)
    expect(aiDanmaku).toHaveLength(4)
    expect(aiDanmaku.map(item => item.family)).toEqual(['GPT', 'DeepSeek', 'Claude', 'Gemini'])
    expect(aiDanmaku.map(item => item.content)).toEqual([
      '2026辛苦啦，愿ABC来年越做越好！',
      '告别2026，愿你来年好好吃饭、睡个好觉',
      '2026辛苦啦，愿来年常有微风和好天气',
      '谢谢2026相伴，愿2027闪闪发光 ✨',
    ])
    for (const item of aiDanmaku) {
      expect(countBlessingChars(item.content)).toBeLessThanOrEqual(MAX_BLESSING_CHARS)
      expect(validateBlessingDraft(item.content).valid).toBe(true)
      expect(item.content).not.toMatch(forbidden)
      expect(item.content).not.toMatch(/^(GPT|DeepSeek|Claude|Gemini|Aether)[：:]/)
    }
    expect(buildBuiltinAiDanmaku(2027)[3].content).toBe('谢谢2027相伴，愿2028闪闪发光 ✨')

    for (const member of NEWYEAR_CREW) {
      expect(member.wish).not.toMatch(forbidden)
      expect(member.wish).not.toContain('2027')
    }
    const crew2026 = orderNewYearCrewForPrimary('GPT', 2026)
    expect(crew2026.map(member => member.wish)).toEqual([
      '2026 完美收官，愿 2027 的每一天都顺心自在 ✨',
      '岁末啦，愿新的一年吃得好、睡得香、笑口常开！',
      '告别忙碌的 2026，愿 2027 多几个看晚霞的傍晚',
      '把 2026 的疲惫留在今年，2027 好运和惊喜常伴 ✨',
    ])
    const crew2027 = orderNewYearCrewForPrimary('GPT', 2027)
    expect(crew2027[0].wish).toBe('2027 完美收官，愿 2028 的每一天都顺心自在 ✨')
    expect(crew2027[2].wish).toBe('告别忙碌的 2027，愿 2028 多几个看晚霞的傍晚')
    expect(crew2027[3].wish).toBe('把 2027 的疲惫留在今年，2028 好运和惊喜常伴 ✨')

    // Avatar char extraction for named & anonymous users
    expect(extractBlessingAvatarChar('尹啸扬', false)).toBe('尹')
    expect(extractBlessingAvatarChar('尹啸扬', false, '章')).toBe('章')
    expect(extractBlessingAvatarChar('alice', false)).toBe('A')
    expect(extractBlessingAvatarChar('尹啸扬', true)).toBe('匿')
    expect(extractBlessingAvatarChar('', false)).toBe('伙')
  })

  it('adaptive single-queue dealer enforces 4K 5-lane 8-cap / normal 4-lane 6-cap, strict per-id uniqueness, and >=42% anti-rear-end headway', () => {
    const profile4k = computeDanmakuViewportProfile(2560)
    expect(profile4k.laneCount).toBe(5)
    expect(profile4k.maxActive).toBe(8)

    const profileStd = computeDanmakuViewportProfile(1440)
    expect(profileStd.laneCount).toBe(4)
    expect(profileStd.maxActive).toBe(6)

    // Tiny pool of 1 item: dealing twice must NEVER spawn a 2nd copy while active!
    const dealer = createDanmakuDealer<{ id: string }>({
      laneCount: 4,
      maxActive: 6,
      maxPerLane: 2,
      minHeadwayRatio: 0.42,
      laneDurationsMs: [16_000, 17_000, 18_000, 16_500],
    })
    dealer.syncPool([{ id: 'only_one' }])
    expect(dealer.dealNext(0)?.item.id).toBe('only_one')
    expect(dealer.dealNext(1000)).toBeNull()
    expect(dealer.enqueuePriority({ id: 'only_one' })).toBe(false)
    expect(dealer.getActiveCount()).toBe(1)

    dealer.markFinished('only_one')
    expect(dealer.getActiveCount()).toBe(0)
    expect(dealer.dealNext(2000)?.item.id).toBe('only_one')
    dealer.clearActive()

    // Anti-rear-end physics on 4-lane standard profile:
    // Launch 4 items across 4 distinct lanes at t=0..300ms
    const largePool = Array.from({ length: 40 }, (_, i) => ({ id: `colleague_${i + 1}` }))
    dealer.syncPool(largePool)

    const initialLanes = [
      dealer.dealNext(0),
      dealer.dealNext(100),
      dealer.dealNext(200),
      dealer.dealNext(300),
    ]
    expect(new Set(initialLanes.map(d => d?.lane)).size).toBe(4)
    expect(dealer.getActiveCount()).toBe(4)

    // At t=4000ms (< 42% of 16,000ms = 6,720ms): NO lane has cleared safe headway -> blocked!
    expect(dealer.dealNext(4000)).toBeNull()

    // At t=7500ms (>= 42% of lane 0's 16,000ms AND lane 3's 16,500ms): safe to launch 5th & 6th without collision
    const fifth = dealer.dealNext(7500)
    const sixth = dealer.dealNext(7600)
    expect(fifth).not.toBeNull()
    expect(sixth).not.toBeNull()
    expect(dealer.getActiveCount()).toBe(6)

    // 7th is strictly blocked by maxActive=6 even after headway clears!
    expect(dealer.dealNext(9000)).toBeNull()

    // Switch to 4K 5-lane 8-cap dynamically -> allows up to 8 simultaneous without ever duplicating an active id
    dealer.configure({
      laneCount: 5,
      maxActive: 8,
      maxPerLane: 2,
      minHeadwayRatio: 0.42,
      laneDurationsMs: [18_000, 19_000, 20_000, 18_500, 19_500],
    })
    const seventh = dealer.dealNext(9500)
    const eighth = dealer.dealNext(9600)
    expect(seventh).not.toBeNull()
    expect(eighth).not.toBeNull()
    expect(dealer.getActiveCount()).toBe(8)
    expect(dealer.dealNext(12_000)).toBeNull()
  })

  it('weights real colleague blessings ahead of 4 built-in AI accents once >= 6 real blessings exist', () => {
    type Tagged = { id: string; kind: 'human' | 'ai' }
    const ais: Tagged[] = [
      { id: 'ai_gpt', kind: 'ai' },
      { id: 'ai_ds', kind: 'ai' },
      { id: 'ai_claude', kind: 'ai' },
      { id: 'ai_gemini', kind: 'ai' },
    ]

    // Cold start (< 6 humans): 0 humans -> only 4 unique AI items can float simultaneously (never repeats active id)
    const coldDealer = createDanmakuDealer<Tagged>({
      laneCount: 4,
      maxActive: 6,
      maxPerLane: 2,
      minHeadwayRatio: 0.42,
      laneDurationsMs: [16_000, 17_000, 18_000, 16_500],
    })
    coldDealer.syncWeightedPool([], ais)
    const coldInitial = [0, 100, 200, 300].map(t => coldDealer.dealNext(t)?.item.id)
    expect(coldInitial).toEqual(['ai_gpt', 'ai_ds', 'ai_claude', 'ai_gemini'])
    expect(coldDealer.dealNext(8000)).toBeNull()

    // Human-dominant (>= 6 humans): 5 humans per 1 AI accent, rotating through all 4 AIs across rounds
    const humans: Tagged[] = Array.from({ length: 8 }, (_, i) => ({
      id: `human_${i + 1}`,
      kind: 'human',
    }))
    const weightedDealer = createDanmakuDealer<Tagged>({
      laneCount: 4,
      maxActive: 6,
      maxPerLane: 2,
      minHeadwayRatio: 0.42,
      laneDurationsMs: [10_000, 10_000, 10_000, 10_000],
    })
    weightedDealer.syncWeightedPool(humans, ais)

    const dealtSeq: Tagged[] = []
    let now = 0
    for (let i = 0; i < 24; i++) {
      const dealt = weightedDealer.dealNext(now)
      expect(dealt).not.toBeNull()
      dealtSeq.push(dealt!.item)
      weightedDealer.markFinished(dealt!.item.id)
      now += 100
    }

    const humanDeals = dealtSeq.filter(item => item.kind === 'human')
    const aiDeals = dealtSeq.filter(item => item.kind === 'ai')
    expect(humanDeals).toHaveLength(20)
    expect(aiDeals.map(item => item.id)).toEqual(['ai_gpt', 'ai_ds', 'ai_claude', 'ai_gemini'])
    // First 5 deals must be real colleagues before the first AI accent appears on deal #6
    expect(dealtSeq.slice(0, 5).every(item => item.kind === 'human')).toBe(true)
    expect(dealtSeq[5].kind).toBe('ai')
  })

  it('deduplicates blessings strictly by id across POST response and SSE broadcast', () => {
    const b1: RecapBlessing = {
      id: 'bl_1',
      year: 2026,
      user_id: 'u1',
      author_name: '尹啸扬',
      avatar_char: '尹',
      is_anonymous: false,
      content: '2027 新年快乐，平安喜乐！',
      created_at: '2026-12-29T10:00:00Z',
    }
    const b2: RecapBlessing = {
      id: 'bl_2',
      year: 2026,
      user_id: null,
      author_name: '匿名伙伴',
      avatar_char: '匿',
      is_anonymous: true,
      content: '祝 ABC 越做越好！',
      created_at: '2026-12-29T10:01:00Z',
    }

    const first = mergeUniqueBlessings([], [b1, b1])
    expect(first.list).toHaveLength(1)
    expect(first.added).toHaveLength(1)

    // SSE echoes bl_1 and sends new bl_2 -> only bl_2 is added
    const second = mergeUniqueBlessings(first.list, [b1, b2])
    expect(second.list.map(x => x.id)).toEqual(['bl_1', 'bl_2'])
    expect(second.added.map(x => x.id)).toEqual(['bl_2'])
  })

  it('parses named & anonymous blessing SSE blocks and streams via fetch with Bearer auth + graceful 404 stop', async () => {
    const valid = parseRecapBlessingSseEvent(
      'event: blessing\ndata: {"id":"b9","year":2026,"user_id":"u9","author_name":"陈晨","avatar_char":"陈","is_anonymous":false,"content":"平安喜乐","created_at":"2026-12-29T12:00:00Z"}'
    )
    expect(valid).toMatchObject({ id: 'b9', avatar_char: '陈', is_anonymous: false })

    const validAnon = parseRecapBlessingSseEvent(
      'event: blessing\ndata: {"id":"b10","year":2026,"user_id":null,"author_name":"","avatar_char":"匿","is_anonymous":true,"content":"万事胜意","created_at":"2026-12-29T12:00:01Z"}'
    )
    expect(validAnon).toMatchObject({ id: 'b10', author_name: '匿名伙伴', avatar_char: '匿', is_anonymous: true, user_id: null })

    expect(parseRecapBlessingSseEvent(': keepalive')).toBeNull()
    expect(parseRecapBlessingSseEvent('event: ping\ndata: {}')).toBeNull()
    expect(parseRecapBlessingSseEvent('event: blessing\ndata: not-json')).toBeNull()

    // Test real fetch-based stream with Authorization header
    const received: RecapBlessing[] = []
    const controller = new AbortController()
    const encoder = new TextEncoder()
    const stream = new ReadableStream<Uint8Array>({
      start(ctrl) {
        ctrl.enqueue(encoder.encode(
          'event: blessing\ndata: {"id":"sse_1","year":2026,"user_id":"u2","author_name":"尹啸扬","avatar_char":"尹","is_anonymous":false,"content":"2027 新年快乐","created_at":"2026-12-29T12:00:00Z"}\n\n'
        ))
        ctrl.close()
      },
    })

    let capturedAuth: string | undefined
    const fakeFetch = vi.fn(async (_url: RequestInfo | URL, init?: RequestInit) => {
      capturedAuth = (init?.headers as Record<string, string> | undefined)?.Authorization
      setTimeout(() => controller.abort(), 5)
      return new Response(stream, {
        status: 200,
        headers: { 'Content-Type': 'text/event-stream' },
      })
    }) as unknown as typeof fetch

    const { streamRecapBlessings: realStreamRecapBlessings } =
      await vi.importActual<typeof import('@/api/recap')>('@/api/recap')

    const onReady = vi.fn()
    await realStreamRecapBlessings({
      year: 2026,
      signal: controller.signal,
      onReady,
      onBlessing: b => received.push(b),
      fetchImpl: fakeFetch,
      getToken: () => 'test-bearer-token',
      reconnectDelayMs: 5,
    })

    expect(capturedAuth).toBe('Bearer test-bearer-token')
    expect(onReady).toHaveBeenCalledTimes(1)
    expect(received).toHaveLength(1)
    expect(received[0].author_name).toBe('尹啸扬')
    expect(received[0].avatar_char).toBe('尹')

    // 404 gracefully stops without throwing or retrying
    const controller404 = new AbortController()
    const fetch404 = vi.fn(async () => new Response('Not Found', { status: 404 })) as unknown as typeof fetch
    await realStreamRecapBlessings({
      year: 2026,
      signal: controller404.signal,
      onBlessing: vi.fn(),
      fetchImpl: fetch404,
      getToken: () => 'token',
      reconnectDelayMs: 5,
    })
    expect(fetch404).toHaveBeenCalledTimes(1)
  })
})

describe('Card06Gratitude — restored figurine unboxing, full-sky danmaku layering, single-queue dealing & anonymous confirm', () => {
  it('restores 4-figurine 2027 blessing unboxing with 4/4 progress, delays first sky danmaku by 1.5s, and toggles danmaku on/off', async () => {
    vi.useFakeTimers()
    const recap = makeSampleRecap()
    recap.personal.top_family = 'DeepSeek'

    mockGetRecapBlessings.mockResolvedValueOnce([])
    mockStreamRecapBlessings.mockImplementationOnce(() => new Promise(() => {}))

    expect(orderNewYearCrewForPrimary('DeepSeek')[0].family).toBe('DeepSeek')

    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(Card06Gratitude, {
        recap,
        currentUserName: '尹啸扬',
        currentUserId: 'u1',
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })
    await nextTick()

    // Finalized year-end gratitude letter copy + layered structure (paper-bg + full-viewport danmaku-sky)
    const text = root.textContent ?? ''
    expect(text).toContain('这一年，辛苦了')
    expect(text).toContain('谢谢你认真打磨的每一次交付、迎难而上的一次次坚持，以及把无数想法落地的每一个瞬间。')
    expect(text).toContain('2026 年，ABC 的 142 位伙伴一起在 Aether 留下了 10 万次 探索的足迹。工具只负责把路铺平，真正把事情做成的人，一直都是你。')
    expect(text).toContain('新的一年，愿所行皆坦途、所遇皆温柔，也愿你一直保持那份热爱与好奇。')
    expect(text).toContain('—— 致每一位认真工作的 ABC 伙伴 · Aether 2026 岁末')
    expect(text).toContain('轻点小伙伴，拆开 2027 新年祝福')
    expect(text).toContain('已点亮 0 / 4')
    expect(text).not.toContain('ABCer')
    expect(root.querySelector('.card06-paper-bg')).not.toBeNull()
    expect(root.querySelector('.card06-danmaku-sky')).not.toBeNull()
    expect(root.querySelector('.thanks-letter-block')).not.toBeNull()
    expect(root.querySelector('.thanks-letter-veil')).toBeNull()

    // Input removes native maxlength so 20 emojis (40 UTF-16 units) are accepted cleanly
    const inputEl = root.querySelector<HTMLInputElement>('.blessing-input')!
    expect(inputEl.getAttribute('maxlength')).toBeNull()
    inputEl.value = '🎉'.repeat(20)
    inputEl.dispatchEvent(new Event('input'))
    await nextTick()
    expect(root.querySelector('.blessing-counter')?.textContent?.trim()).toBe('20 / 20')
    expect(root.querySelector<HTMLButtonElement>('.blessing-send-btn')?.disabled).toBe(false)

    // 1. Restored figurine unboxing: primary model wears clickable breathing guide bubble
    const pets = root.querySelectorAll<HTMLButtonElement>('.party-pet')
    expect(pets).toHaveLength(4)
    expect(pets[0].textContent).toContain('DeepSeek')
    const guideBubble = pets[0].querySelector<HTMLElement>('.party-guide-bubble')
    expect(guideBubble?.textContent?.trim()).toBe('点我拆 2027 祝福 ✨')

    guideBubble!.click()
    await nextTick()
    expect(root.querySelector('.party-guide-bubble')).toBeNull()
    expect(pets[0].querySelector('.party-wish-note.show')?.textContent?.trim()).toBe('岁末啦，愿新的一年吃得好、睡得香、笑口常开！')
    expect(root.querySelectorAll('.pet-progress-dot.lit')).toHaveLength(1)
    expect(root.querySelector('.pet-progress-text')?.textContent?.trim()).toBe('已点亮 1 / 4')

    pets[1].click()
    pets[2].click()
    pets[3].click()
    await nextTick()
    expect(root.querySelectorAll('.pet-progress-dot.lit')).toHaveLength(4)
    expect(root.querySelector('.pet-progress-text')?.textContent?.trim()).toBe('已点亮 4 / 4 ✨')

    // 2. Danmaku starts gently after 1.8s delay (0 pills at t=0ms, 1st AI avatar pill at t=1800ms)
    expect(root.querySelectorAll('.danmaku-pill')).toHaveLength(0)
    vi.advanceTimersByTime(1800)
    await nextTick()
    const firstPills = root.querySelectorAll<HTMLElement>('.danmaku-pill.is-ai')
    expect(firstPills).toHaveLength(1)
    expect(firstPills[0].querySelector('.dm-avatar-ai img')).not.toBeNull()
    expect(firstPills[0].textContent?.trim()).not.toMatch(/^(GPT|DeepSeek|Claude|Gemini|Aether)[：:]/)

    // 3. Top-right "弹幕 开 / 关" toggle switches to quiet mode and clears flying pills
    const toggleBtn = root.querySelector<HTMLButtonElement>('.danmaku-toggle-btn')!
    expect(toggleBtn.textContent?.trim()).toContain('弹幕 开')
    toggleBtn.click()
    await nextTick()
    expect(toggleBtn.textContent?.trim()).toContain('弹幕 关')
    expect(root.querySelector('.card06-danmaku-sky')).toBeNull()

    toggleBtn.click()
    await nextTick()
    expect(toggleBtn.textContent?.trim()).toContain('弹幕 开')
    expect(root.querySelectorAll('.danmaku-pill')).toHaveLength(1)
  })

  it('manages confirm focus, refetches on SSE ready, handles anonymous toggle, and leaves zero ghost timers when unmounted mid-POST', async () => {
    vi.useFakeTimers()
    const recap = makeSampleRecap()
    const sseCapture: {
      onBlessing?: (b: RecapBlessing) => void
      onReady?: () => void
      signal?: AbortSignal
    } = {}

    mockGetRecapBlessings.mockResolvedValue([])
    mockStreamRecapBlessings.mockImplementationOnce((opts: {
      signal: AbortSignal
      onReady?: () => void
      onBlessing: (b: RecapBlessing) => void
    }) => {
      sseCapture.signal = opts.signal
      sseCapture.onReady = opts.onReady
      sseCapture.onBlessing = opts.onBlessing
      return new Promise(() => {})
    })

    const createdAnon: RecapBlessing = {
      id: 'bl_anon_1',
      year: 2026,
      user_id: null,
      author_name: '匿名伙伴',
      avatar_char: '匿',
      is_anonymous: true,
      content: '告别2026，祝ABC来年越做越好！',
      created_at: '2026-12-29T12:00:00Z',
    }
    mockCreateRecapBlessing.mockResolvedValueOnce(createdAnon)

    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(Card06Gratitude, {
        recap,
        currentUserName: '尹啸扬',
        currentUserId: 'u1',
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })
    await Promise.resolve()
    await nextTick()

    // SSE onReady refetches list to close connect/reconnect gap windows
    expect(mockGetRecapBlessings).toHaveBeenCalledTimes(1)
    sseCapture.onReady?.()
    await Promise.resolve()
    expect(mockGetRecapBlessings).toHaveBeenCalledTimes(2)

    // 1. Clicking preset chip opens confirm dialog (never sends directly) and moves focus into confirm button
    const presetBtn = root.querySelector<HTMLButtonElement>('.blessing-preset-chip')!
    presetBtn.focus()
    presetBtn.click()
    await nextTick()
    await nextTick()

    expect(mockCreateRecapBlessing).not.toHaveBeenCalled()
    const dialog = root.querySelector<HTMLElement>('[role="dialog"]')!
    expect(dialog).not.toBeNull()
    const confirmPrimary = dialog.querySelector<HTMLButtonElement>('.confirm-btn.primary')!
    expect(document.activeElement).toBe(confirmPrimary)
    expect(dialog.querySelector('.confirm-preview-pill .dm-avatar-human')?.textContent?.trim()).toBe('尹')
    expect(dialog.querySelector('.confirm-preview-pill .dm-text')?.textContent?.trim()).toBe('告别2026，祝ABC来年越做越好！')
    expect(dialog.textContent).toContain('发送后将以你的姓氏头像向 ABC 全体伙伴实时展示。')

    // 2. Check "匿名发送" -> switches preview immediately to [匿] and updates privacy notice
    const anonCheckbox = dialog.querySelector<HTMLInputElement>('.confirm-anon-checkbox')!
    expect(anonCheckbox.checked).toBe(false)
    anonCheckbox.checked = true
    anonCheckbox.dispatchEvent(new Event('change'))
    await nextTick()

    expect(dialog.querySelector('.confirm-preview-pill .dm-avatar-anon')?.textContent?.trim()).toBe('匿')
    expect(dialog.textContent).toContain('发送后将以匿名头像向 ABC 全体伙伴实时展示（不公开你的身份）。')

    // Confirm sends with is_anonymous = true + AbortSignal and launches exactly 1 anonymous pill
    confirmPrimary.click()
    await Promise.resolve()
    await nextTick()

    expect(mockCreateRecapBlessing).toHaveBeenCalledTimes(1)
    expect(mockCreateRecapBlessing.mock.calls[0].slice(0, 3)).toEqual([2026, '告别2026，祝ABC来年越做越好！', true])
    expect(mockCreateRecapBlessing.mock.calls[0][3]).toBeInstanceOf(AbortSignal)
    const anonPills = root.querySelectorAll<HTMLElement>('.danmaku-pill.is-anon')
    expect(anonPills).toHaveLength(1)
    expect(anonPills[0].getAttribute('title')).toBe('匿名伙伴')
    expect(anonPills[0].querySelector('.dm-avatar-anon')?.textContent?.trim()).toBe('匿')
    expect(anonPills[0].querySelector('.dm-text')?.textContent?.trim()).toBe('告别2026，祝ABC来年越做越好！')

    // 3. SSE echoes the exact same id -> strictly deduplicated (still 1 pill!)
    sseCapture.onBlessing?.(createdAnon)
    await nextTick()
    expect(root.querySelectorAll('.danmaku-pill.is-anon')).toHaveLength(1)

    // Named colleague blessing arriving via SSE shows single-char coral avatar (no full name inside pill), full name in title
    const namedSse: RecapBlessing = {
      id: 'bl_named_2',
      year: 2026,
      user_id: 'u2',
      author_name: '章思远',
      avatar_char: '章',
      is_anonymous: false,
      content: '祝 ABC 越做越好！',
      created_at: '2026-12-29T12:00:05Z',
    }
    sseCapture.onBlessing?.(namedSse)
    vi.advanceTimersByTime(1900)
    await nextTick()

    const humanPills = root.querySelectorAll<HTMLElement>('.danmaku-pill.is-human')
    expect(humanPills).toHaveLength(1)
    expect(humanPills[0].getAttribute('title')).toBe('章思远')
    expect(humanPills[0].querySelector('.dm-avatar-human')?.textContent?.trim()).toBe('章')
    expect(humanPills[0].textContent).not.toContain('章思远')
    expect(humanPills[0].querySelector('.dm-text')?.textContent?.trim()).toBe('祝 ABC 越做越好！')

    // 4. Late POST resolving AFTER unmount must abort signal and create ZERO ghost timers!
    let resolveLatePost!: (v: RecapBlessing) => void
    let capturedPostSignal: AbortSignal | undefined
    mockCreateRecapBlessing.mockImplementationOnce((_y: number, _c: string, _a: boolean, sig?: AbortSignal) => {
      capturedPostSignal = sig
      return new Promise<RecapBlessing>((resolve) => {
        resolveLatePost = resolve
      })
    })
    presetBtn.click()
    await nextTick()
    root.querySelector<HTMLButtonElement>('.confirm-btn.primary')!.click()
    await nextTick()

    expect(sseCapture.signal?.aborted).toBe(false)
    expect(capturedPostSignal?.aborted).toBe(false)
    const setTimeoutSpy = vi.spyOn(globalThis, 'setTimeout')
    const setIntervalSpy = vi.spyOn(globalThis, 'setInterval')
    app.unmount()
    root.remove()
    mountedApps.pop()
    expect(sseCapture.signal?.aborted).toBe(true)
    expect(capturedPostSignal?.aborted).toBe(true)
    vi.advanceTimersByTime(0)
    expect(vi.getTimerCount()).toBe(0)

    const timersBeforeLateResolve = setTimeoutSpy.mock.calls.length + setIntervalSpy.mock.calls.length
    resolveLatePost({
      id: 'bl_late_ghost',
      year: 2026,
      user_id: 'u1',
      author_name: '尹啸扬',
      avatar_char: '尹',
      is_anonymous: false,
      content: '迟到响应',
      created_at: '2026-12-29T12:01:00Z',
    })
    await Promise.resolve()
    await nextTick()
    expect(setTimeoutSpy.mock.calls.length + setIntervalSpy.mock.calls.length).toBe(timersBeforeLateResolve)
    expect(vi.getTimerCount()).toBe(0)
    setTimeoutSpy.mockRestore()
    setIntervalSpy.mockRestore()
  })
})

describe('AnnualRecapView — minimalist topbar, Card 03 dialog nav lock & Card 05 symmetrical actions', () => {
  it('omits topbar 01/06 counter, blocks keyboard/arrow flipping while Card 03 dialog is open, and renders 2 symmetrical Card 05 buttons', async () => {
    const recap = makeSampleRecap()
    recap.personal.billing.model_bills = [
      { model: 'gpt-6.3-astra', requests: 1200, tokens: 4_000_000, actual_paid: 12, official_price: 200 },
      { model: 'gpt-6.2-sol', requests: 900, tokens: 3_000_000, actual_paid: 8, official_price: 150 },
      { model: 'deepseek-flash', requests: 600, tokens: 2_000_000, actual_paid: 3, official_price: 60 },
      { model: 'claude-sonnet-5-5', requests: 200, tokens: 1_000_000, actual_paid: 1.5, official_price: 40 },
      { model: 'gemini-4-flash', requests: 100, tokens: 500_000, actual_paid: 0.5, official_price: 20 },
    ]
    mockGetMyAnnualRecap.mockResolvedValueOnce(recap)

    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(AnnualRecapView),
    })
    app.component('RouterLink', defineComponent({
      props: { to: { type: String, default: '' } },
      setup(_, { slots }) {
        return () => h('a', {}, slots.default?.())
      },
    }))
    app.mount(root)
    mountedApps.push({ app, root })

    // Wait for async loadRecap to settle
    await new Promise(resolve => setTimeout(resolve, 0))
    await nextTick()

    // 1. Topbar has NO 01 / 06 counter
    expect(root.querySelector('.card-counter')).toBeNull()
    expect(root.querySelector('.top-bar')?.textContent).not.toContain('01 / 06')
    expect(root.querySelector('.pc-cover')).not.toBeNull()

    // 2. Navigate to Card 03 via ArrowRight twice
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await nextTick()
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await nextTick()
    expect(root.querySelector('.pc-bill')).not.toBeNull()

    // Open Card 03 "other models" dialog
    const othersBtn = root.querySelector<HTMLButtonElement>('.mb-others-row')
    expect(othersBtn).not.toBeNull()
    othersBtn!.click()
    await nextTick()
    expect(root.querySelector('[role="dialog"]')).not.toBeNull()
    expect(hasOpenRecapDialog(root.querySelector('.card-viewport'))).toBe(true)

    // Keyboard ArrowRight / ArrowLeft must NOT flip card while dialog is open
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await nextTick()
    expect(root.querySelector('.pc-bill')).not.toBeNull()
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }))
    await nextTick()
    expect(root.querySelector('.pc-bill')).not.toBeNull()

    // Outer left/right nav arrows must NOT flip card while dialog is open
    const [prevArrow, nextArrow] = Array.from(root.querySelectorAll<HTMLButtonElement>('.nav-arrow'))
    nextArrow.click()
    await nextTick()
    expect(root.querySelector('.pc-bill')).not.toBeNull()
    prevArrow.click()
    await nextTick()
    expect(root.querySelector('.pc-bill')).not.toBeNull()

    // Escape closes dialog and restores navigation immediately
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await nextTick()
    expect(root.querySelector('[role="dialog"]')).toBeNull()
    expect(hasOpenRecapDialog(root.querySelector('.card-viewport'))).toBe(false)

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await nextTick()
    expect(root.querySelector('.pc-bookshelf')).not.toBeNull()

    // 3. Navigate to Card 05 and verify 2 clean symmetrical buttons (no primary solid black, no emoji, no copy caption)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await nextTick()
    const topbarBtns = Array.from(root.querySelectorAll<HTMLButtonElement>('.card05-topbar .ctrl-action'))
    expect(topbarBtns).toHaveLength(2)
    expect(topbarBtns.every(btn => !btn.classList.contains('primary'))).toBe(true)
    expect(topbarBtns.every(btn => btn.querySelector('svg.ctrl-action-icon') !== null)).toBe(true)
    expect(topbarBtns[0].textContent?.trim()).toBe('查看 ABC 年度总览')
    expect(topbarBtns[1].textContent?.trim()).toBe('导出高清明信片 PNG')
    expect(root.querySelector('.card05-topbar')?.textContent).not.toContain('复制配文')
    expect(root.querySelector('.card05-topbar')?.textContent).not.toContain('🔄')

    // Clicking toggle button switches label to "返回个人纪念卡"
    topbarBtns[0].click()
    await nextTick()
    expect(topbarBtns[0].textContent?.trim()).toBe('返回个人纪念卡')

    // 4. Navigate to Card 06 and verify teleported 100vw sky outside card-scale-box, input focus & confirm dialog nav lock
    mockGetRecapBlessings.mockResolvedValueOnce([])
    mockStreamRecapBlessings.mockImplementationOnce(() => new Promise(() => {}))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await nextTick()
    await nextTick()
    expect(root.querySelector('.pc-thanks')).not.toBeNull()
    const teleportedSky = root.querySelector('.recap-page > .card06-danmaku-sky.is-teleported')
    expect(teleportedSky).not.toBeNull()
    expect(root.querySelector('.card-scale-box .card06-danmaku-sky')).toBeNull()

    const blessingInput = root.querySelector<HTMLInputElement>('.blessing-input')!
    blessingInput.focus()
    expect(isRecapInputFocused()).toBe(true)
    expect(canScrollableElementConsumeWheel(blessingInput, root, 0, -40)).toBe(true)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }))
    await nextTick()
    expect(root.querySelector('.pc-thanks')).not.toBeNull()
    blessingInput.blur()

    // Open Card 06 public confirm dialog via preset click -> blocks ArrowLeft, nav arrow, and wheel
    root.querySelector<HTMLButtonElement>('.blessing-preset-chip')!.click()
    await nextTick()
    expect(hasOpenRecapDialog(root.querySelector('.card-viewport'))).toBe(true)
    expect(canScrollableElementConsumeWheel(root.querySelector('.pc-thanks'), root, 0, -40)).toBe(true)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }))
    await nextTick()
    expect(root.querySelector('.pc-thanks')).not.toBeNull()
    const [prevArrowOn06] = Array.from(root.querySelectorAll<HTMLButtonElement>('.nav-arrow'))
    prevArrowOn06.click()
    await nextTick()
    expect(root.querySelector('.pc-thanks')).not.toBeNull()

    // Escape closes confirm dialog and restores navigation back to Card 05
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await nextTick()
    expect(hasOpenRecapDialog(root.querySelector('.card-viewport'))).toBe(false)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }))
    await nextTick()
    expect(root.querySelector('.pc-keepsake')).not.toBeNull()
  })
})

function makeMonthlyModelSeries(monthNums: number[]) {
  return monthNums.map((m, idx) => {
    const ym = `2026-${String(m).padStart(2, '0')}`
    const isDsLead = idx % 3 === 1
    const leadModel = isDsLead ? 'deepseek-flash' : (m >= 10 ? 'gpt-6.3-astra' : `gpt-5.${(m % 4) + 1}`)
    const leadFamily = isDsLead ? 'DeepSeek' as const : 'GPT' as const
    const totalRequests = 5_000 + m * 1_200
    const leadReqs = Math.round(totalRequests * 0.65)
    const secReqs = Math.round(totalRequests * 0.25)
    const claudeReqs = totalRequests - leadReqs - secReqs
    return {
      ym,
      total_requests: totalRequests,
      total_tokens: totalRequests * 120_000,
      lead_model: leadModel,
      lead_family: leadFamily,
      lead_share_pct: 65,
      models: [
        { model: leadModel, requests: leadReqs, tokens: leadReqs * 120_000 },
        { model: isDsLead ? 'gpt-6.2-sol' : 'deepseek-flash', requests: secReqs, tokens: secReqs * 100_000 },
        { model: 'claude-sonnet-5-5', requests: claudeReqs, tokens: claudeReqs * 110_000 },
      ],
    }
  })
}

function makeDailyCurveRange(startIso: string, endIso: string) {
  const start = Date.parse(`${startIso}T00:00:00Z`)
  const end = Date.parse(`${endIso}T00:00:00Z`)
  const points: Array<{ date: string; requests: number; tokens: number }> = []
  let dayIdx = 0
  for (let ts = start; ts <= end; ts += 86_400_000) {
    const dt = new Date(ts)
    const iso = `${dt.getUTCFullYear()}-${String(dt.getUTCMonth() + 1).padStart(2, '0')}-${String(dt.getUTCDate()).padStart(2, '0')}`
    const reqs = iso === '2026-11-26' ? 9_709 : 120 + (dayIdx % 9) * 45
    points.push({ date: iso, requests: reqs, tokens: reqs * 140_000 })
    dayIdx += 1
  }
  return points
}

describe('12-month / 48-53w multi-span adaptive layout, formatting & PNG export regressions', () => {
  it('formats trillion T tier without 1000.0B rounding glitches and keeps 10M+ compact family requests crisp', () => {
    expect(fmtTokensHero(999_940_000_000)).toBe('999.9B')
    expect(fmtTokensHero(999_950_000_000)).toBe('1.00T')
    expect(fmtTokensHero(1_324_300_000_000)).toBe('1.32T')

    expect(fmtTokensShort(999_994_000_000)).toBe('999.99B')
    expect(fmtTokensShort(999_995_000_000)).toBe('1.00T')
    expect(fmtTokensShort(1_324_300_000_000)).toBe('1.32T')

    expect(fmtFamilyReqsCompact(9_500)).toBe('9,500次')
    expect(fmtFamilyReqsCompact(6_742_000)).toBe('674.2万次')
    expect(fmtFamilyReqsCompact(10_984_321)).toBe('1,098万次')
  })

  it('adapts Card 02 across 1-4m single-row, 5-8m two-row (3/4 cols), and 9-12m Q1-Q4 quarterly cards with no-leading-zero month labels', () => {
    const peak = {
      date: '2026-11-26',
      requests: 9709,
      total_tokens: 1_500_000_000,
      output_tokens: 3_000_000,
      top_model: 'gpt-6.3-astra',
      top_model_requests: 8200,
    }

    // Tier 1: 1-4 months -> single-row, no leading zero ("1 月")
    const tier1 = buildSeasonDisplayModel(makeMonthlyModelSeries([1, 2, 3]), null)
    expect(tier1.mode).toBe('single-row')
    expect(tier1.columns.map(c => c.monthLabel)).toEqual(['1 月', '2 月', '3 月'])

    // Tier 2: 5-6 months -> two-row 3 cols; 7-8 months -> two-row 4 cols
    const tier2a = buildSeasonDisplayModel(makeMonthlyModelSeries([7, 8, 9, 10, 11, 12]), peak)
    expect(tier2a.mode).toBe('two-row')
    expect(tier2a.twoRowCols).toBe(3)
    expect(tier2a.columns.find(c => c.ym === '2026-11')?.isPeakMonth).toBe(true)

    const tier2b = buildSeasonDisplayModel(makeMonthlyModelSeries([5, 6, 7, 8, 9, 10, 11]), peak)
    expect(tier2b.mode).toBe('two-row')
    expect(tier2b.twoRowCols).toBe(4)

    // Tier 3: 9-12 months -> Q1-Q4 quarterly cards (only active quarters rendered, with embedded monthly micro-tracks)
    const tier3Partial = buildSeasonDisplayModel(makeMonthlyModelSeries([4, 5, 6, 7, 8, 9, 10, 11, 12]), peak)
    expect(tier3Partial.mode).toBe('quarterly')
    expect(tier3Partial.quarters.map(q => q.quarterTag)).toEqual(['Q2', 'Q3', 'Q4'])

    const tier3Full = buildSeasonDisplayModel(makeMonthlyModelSeries([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]), peak)
    expect(tier3Full.mode).toBe('quarterly')
    expect(tier3Full.quarters.map(q => `${q.quarterTag}:${q.rangeLabel}`)).toEqual([
      'Q1:1–3 月',
      'Q2:4–6 月',
      'Q3:7–9 月',
      'Q4:10–12 月',
    ])
    expect(tier3Full.quarters[0].months.map(m => m.monthLabel)).toEqual(['1月', '2月', '3月'])
    expect(tier3Full.quarters[0].months[0].tooltipText).toContain('1 月')
    expect(tier3Full.quarters[0].months[0].tooltipText).toContain('gpt-5.2')
    expect(tier3Full.quarters[3].isPeakQuarter).toBe(true)
    expect(tier3Full.quarters[3].badge).toBe('11.26 巅峰')

    // Chronological quarterly narrative: distinguish steady A, A->B switch, and A->B->A round-trip
    const makeMonthWithLead = (m: number, model: string, family: 'GPT' | 'DeepSeek') => ({
      ym: `2026-${String(m).padStart(2, '0')}`,
      total_requests: 5_000,
      total_tokens: 500_000_000,
      lead_model: model,
      lead_family: family,
      lead_share_pct: 70,
      models: [
        { model, requests: 3_500, tokens: 350_000_000 },
        { model: family === 'GPT' ? 'deepseek-flash' : 'gpt-5.4', requests: 1_500, tokens: 150_000_000 },
      ],
    })
    const roundTripSeries = [
      // Q1: A -> B -> A round-trip (must NOT report switching to B at quarter end)
      makeMonthWithLead(1, 'gpt-5.4', 'GPT'),
      makeMonthWithLead(2, 'deepseek-flash', 'DeepSeek'),
      makeMonthWithLead(3, 'gpt-5.4', 'GPT'),
      // Q2: steady A all quarter
      makeMonthWithLead(4, 'gpt-6.2-sol', 'GPT'),
      makeMonthWithLead(5, 'gpt-6.2-sol', 'GPT'),
      makeMonthWithLead(6, 'gpt-6.2-sol', 'GPT'),
      // Q3: A -> B -> A round-trip in non-Q1 quarter
      makeMonthWithLead(7, 'gpt-6.2-sol', 'GPT'),
      makeMonthWithLead(8, 'deepseek-flash', 'DeepSeek'),
      makeMonthWithLead(9, 'gpt-6.2-sol', 'GPT'),
      // Q4: A -> B switch
      makeMonthWithLead(10, 'gpt-6.2-sol', 'GPT'),
      makeMonthWithLead(11, 'gpt-6.3-astra', 'GPT'),
      makeMonthWithLead(12, 'gpt-6.3-astra', 'GPT'),
    ]
    const narrativeModel = buildSeasonDisplayModel(roundTripSeries, null)
    expect(narrativeModel.mode).toBe('quarterly')
    expect(narrativeModel.quarters[0].note).toContain('试探 deepseek-flash 后回切 gpt-5.4')
    expect(narrativeModel.quarters[0].note).not.toContain('流转至 deepseek-flash')
    expect(narrativeModel.quarters[1].badge).toBe('稳定主力')
    expect(narrativeModel.quarters[1].note).toBe('gpt-6.2-sol 稳居本季主力（70.0%），辅以 DeepSeek 协同')
    expect(narrativeModel.quarters[1].badge).not.toContain('切换')
    expect(narrativeModel.quarters[1].note).not.toContain('切换')
    expect(narrativeModel.quarters[1].note).not.toContain('回切')
    expect(narrativeModel.quarters[2].note).toContain('试探 deepseek-flash 后回切 gpt-6.2-sol')
    expect(narrativeModel.quarters[2].note).not.toContain('切换至 deepseek-flash')
    expect(narrativeModel.quarters[3].note).toContain('从 gpt-6.2-sol 切换至 gpt-6.3-astra')

    // Mount Card02Seasons for 12 months and 6 months to verify DOM classes & structure
    const recap12 = makeSampleRecap()
    recap12.personal.monthly_models = makeMonthlyModelSeries([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12])
    recap12.personal.peak_day = peak
    const root12 = document.createElement('div')
    document.body.appendChild(root12)
    const app12 = createApp({
      setup: () => () => h(Card02Seasons, {
        recap: recap12,
        cycles: buildRecapFigurineCycles(recap12),
      }),
    })
    app12.mount(root12)
    mountedApps.push({ app: app12, root: root12 })
    expect(root12.querySelector('.seasons-grid.is-quarterly.show-arrows')).not.toBeNull()
    expect(root12.querySelectorAll('.season-col.is-quarter')).toHaveLength(4)
    expect(root12.querySelectorAll('.q-track-row')).toHaveLength(12)
    expect(root12.querySelector('.season-col.is-quarter.is-peak')).not.toBeNull()

    const recap6 = makeSampleRecap()
    recap6.personal.monthly_models = makeMonthlyModelSeries([7, 8, 9, 10, 11, 12])
    recap6.personal.peak_day = peak
    const root6 = document.createElement('div')
    document.body.appendChild(root6)
    const app6 = createApp({
      setup: () => () => h(Card02Seasons, {
        recap: recap6,
        cycles: buildRecapFigurineCycles(recap6),
      }),
    })
    app6.mount(root6)
    mountedApps.push({ app: app6, root: root6 })
    expect(root6.querySelector('.seasons-grid.is-two-row.cols-3')).not.toBeNull()
    expect(root6.querySelector('.seasons-grid.show-arrows')).toBeNull()
    expect(root6.querySelectorAll('.season-col.is-mid')).toHaveLength(6)
    expect(root6.querySelectorAll('.season-note.is-clamp-1')).toHaveLength(6)
  })

  it('switches heatmap to wide layout above 24w, prevents adjacent ring intersection across 15w..53w, and fixes 2026-01-31 missing 2月 bug', () => {
    const scenarios = [
      { name: '15w', start: '2026-09-18', end: '2026-12-27', expectWide: false },
      { name: '22w', start: '2026-07-29', end: '2026-12-27', expectWide: false },
      { name: '24w', start: '2026-07-15', end: '2026-12-27', expectWide: false },
      { name: '25w', start: '2026-07-08', end: '2026-12-27', expectWide: true },
      { name: '30w', start: '2026-06-03', end: '2026-12-27', expectWide: true },
      { name: '48w', start: '2026-02-02', end: '2026-12-30', expectWide: true },
      { name: '49w-jan31', start: '2026-01-31', end: '2026-12-30', expectWide: true },
      { name: '53w-full', start: '2026-01-01', end: '2026-12-31', expectWide: true },
    ] as const

    for (const sc of scenarios) {
      const curve = makeDailyCurveRange(sc.start, sc.end)
      const cal = buildHeatmapCalendar(
        curve,
        {
          date: '2026-11-26',
          requests: 9709,
          total_tokens: 1_500_000_000,
          output_tokens: 3_000_000,
          top_model: 'gpt-6.3-astra',
          top_model_requests: 8200,
        },
        { len: 68, start_date: '2026-10-20', end_date: '2026-12-26' },
        2026
      )
      expect(cal.isWide, sc.name).toBe(sc.expectWide)
      // Highlight ring outer radius (ringRadius + half stroke 0.75) must stay strictly below BOTH
      // pitch / 2 (so adjacent highlighted days never intersect) AND pitch - radius (never touch neighbor dots)
      const ringOuter = cal.ringRadius + 0.75
      expect(ringOuter, sc.name).toBeLessThan(cal.pitch / 2)
      expect(ringOuter, sc.name).toBeLessThan(cal.pitch - cal.radius)

      if (sc.name === '49w-jan31') {
        expect(cal.weeks).toBe(49)
        expect(cal.spanTitle).toBe('2026 年度活跃热力图（1 月 – 12 月）')
        // 2026-01-31 (Sat) shares col 0 with 2026-02-01 (Sun): X axis starts cleanly at 2月..12月 (never drops 2月!)
        expect(cal.monthLabels.map(m => m.label)).toEqual([
          '2月', '3月', '4月', '5月', '6月', '7月', '8月', '9月', '10月', '11月', '12月',
        ])
      }
      if (sc.name === '53w-full') {
        expect(cal.weeks).toBe(53)
        expect(cal.monthLabels.map(m => m.label)).toEqual([
          '1月', '2月', '3月', '4月', '5月', '6月', '7月', '8月', '9月', '10月', '11月', '12月',
        ])
      }
    }
  })

  it('clamps wide 48w heatmap tooltips at col=0 and final col without clipping and renders all 12 months on Card 05 back', async () => {
    const recap = makeSampleRecap()
    recap.personal.daily_curve = makeDailyCurveRange('2026-01-31', '2026-12-30')
    recap.company.total_tokens = 1_324_300_000_000
    recap.company.total_requests = 10_984_321
    recap.company.monthly_family_shares = Array.from({ length: 12 }, (_, idx) => ({
      ym: `2026-${String(idx + 1).padStart(2, '0')}`,
      gpt_pct: 40 + idx * 3,
      deepseek_pct: 50 - idx * 3,
      claude_pct: 7,
      gemini_pct: 3,
    }))

    const root = document.createElement('div')
    document.body.appendChild(root)
    const app = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap,
        cycles: buildRecapFigurineCycles(recap),
        canvasScale: 1,
        flipped: false,
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })

    // Front wide mode checks + tooltip clamping at first and last active dot
    const panel = root.querySelector<HTMLElement>('.dot-hm-panel')!
    expect(panel.classList.contains('is-wide')).toBe(true)
    const panelWidth = 952
    Object.defineProperty(panel, 'offsetWidth', { value: panelWidth, configurable: true })

    const dots = root.querySelectorAll<SVGCircleElement>('.hm-svg-dot')
    expect(dots.length).toBeGreaterThanOrEqual(330)

    // First active dot (2026-01-31, col=0, row=5 -> above, left-clamped)
    dots[0].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    const tipEl = root.querySelector<HTMLElement>('.hm-paper-tip')!
    Object.defineProperty(tipEl, 'offsetWidth', { value: 300, configurable: true })
    dots[0].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    await nextTick()
    expect(parseFloat(tipEl.style.left)).toBeGreaterThanOrEqual(160)
    expect(tipEl.classList.contains('is-below')).toBe(false)

    // Last active dot (2026-12-30, last col -> right-clamped)
    dots[dots.length - 1].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    await nextTick()
    expect(parseFloat(tipEl.style.left)).toBeLessThanOrEqual(panelWidth - 160)

    // Back face: renders ALL 12 months without .slice(-6), enables .is-dense, formats 1.32T
    const back = root.querySelector('.flip-back')!
    expect(back.querySelector('.migration-box.is-dense')).not.toBeNull()
    const migMonths = Array.from(back.querySelectorAll('.mig-mo')).map(el => el.textContent?.trim())
    expect(migMonths).toEqual([
      '1月', '2月', '3月', '4月', '5月', '6月', '7月', '8月', '9月', '10月', '11月', '12月',
    ])
    expect(back.textContent).toContain('ABC 1 → 12 月主力份额迁徙')
    expect(back.textContent).toContain('1.32T')
  })

  it('rounds Card 03 stamp dollars >= $1,000 to integer USD and toggles scroll hint strictly by real overflow', async () => {
    const recap = makeSampleRecap()
    recap.personal.billing.actual_paid = 10_234.56
    recap.personal.billing.model_bills = Array.from({ length: 14 }, (_, i) => ({
      model: `model-${i + 1}`,
      requests: 1_000 - i * 40,
      tokens: 1_000_000 * (14 - i),
      actual_paid: 1_000 - i * 50,
      official_price: 5_000 - i * 200,
    }))

    const root = document.createElement('div')
    document.body.appendChild(root)
    const app = createApp({
      setup: () => () => h(Card03Bill, {
        recap,
        cycles: buildRecapFigurineCycles(recap),
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })

    // Stamp drops cents for >= $1,000 so it never overflows the 56px stamp box
    expect(root.querySelector('.stamp-val')?.textContent?.trim()).toBe('$10,235')

    // Open others popover: when list does not overflow (JSDOM default 0/0), hint stays hidden
    root.querySelector<HTMLButtonElement>('.mb-others-row')!.click()
    await nextTick()
    expect(root.querySelector('.op-scroll-hint')).toBeNull()

    // Simulate genuine vertical overflow -> hint appears, then hides once scrolled to bottom
    const opList = root.querySelector<HTMLElement>('.op-list')!
    Object.defineProperty(opList, 'scrollHeight', { value: 420, configurable: true })
    Object.defineProperty(opList, 'clientHeight', { value: 240, configurable: true })
    opList.scrollTop = 0
    opList.dispatchEvent(new Event('scroll'))
    await nextTick()
    expect(root.querySelector('.op-scroll-hint')?.textContent).toContain('向下滚动查看更多模型')

    opList.scrollTop = 180
    opList.dispatchEvent(new Event('scroll'))
    await nextTick()
    expect(root.querySelector('.op-scroll-hint')).toBeNull()
  })

  it('exports 1600x1000 PNG cleanly with safe divider/ring geometry across 25w/30w/48w/49w/53w front and 12m dense back', async () => {
    const drawnTexts: string[] = []
    interface RecordedCircle { x: number; y: number; r: number; lineWidth: number; kind: 'fill' | 'stroke' }
    const circles: RecordedCircle[] = []
    let lastArc: { x: number; y: number; r: number } | null = null

    const fakeCtx = {
      createLinearGradient: () => ({ addColorStop: vi.fn() }),
      createRadialGradient: () => ({ addColorStop: vi.fn() }),
      beginPath: () => { lastArc = null },
      moveTo: vi.fn(),
      lineTo: vi.fn(),
      arcTo: vi.fn(),
      arc: (x: number, y: number, r: number) => { lastArc = { x, y, r } },
      ellipse: vi.fn(),
      quadraticCurveTo: vi.fn(),
      closePath: vi.fn(),
      fill(this: { lineWidth: number }) {
        if (lastArc) circles.push({ ...lastArc, lineWidth: this.lineWidth, kind: 'fill' })
      },
      stroke(this: { lineWidth: number }) {
        if (lastArc) circles.push({ ...lastArc, lineWidth: this.lineWidth, kind: 'stroke' })
      },
      fillRect: vi.fn(),
      strokeRect: vi.fn(),
      clip: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      rotate: vi.fn(),
      setLineDash: vi.fn(),
      drawImage: vi.fn(),
      measureText: (text: string) => ({ width: text.length * 10 }) as TextMetrics,
      fillText: (text: string) => { drawnTexts.push(text) },
      fillStyle: '',
      strokeStyle: '',
      lineWidth: 1,
      font: '',
      textAlign: 'left',
      globalAlpha: 1,
      shadowColor: '',
      shadowBlur: 0,
      shadowOffsetY: 0,
    } as unknown as CanvasRenderingContext2D

    const getContextSpy = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(fakeCtx)
    const toDataUrlSpy = vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue('data:image/png;base64,AAAA')
    const anchorClickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    const OriginalImage = globalThis.Image
    class ImmediateErrorImage {
      crossOrigin = ''
      naturalWidth = 0
      naturalHeight = 0
      onload: (() => void) | null = null
      onerror: (() => void) | null = null
      set src(_val: string) {
        queueMicrotask(() => this.onerror?.())
      }
    }
    vi.stubGlobal('Image', ImmediateErrorImage)

    try {
      const wideFrontCases = [
        { name: '25w', start: '2026-07-08', end: '2026-12-27' },
        { name: '30w', start: '2026-06-03', end: '2026-12-27' },
        { name: '48w', start: '2026-02-02', end: '2026-12-30' },
        { name: '49w-jan31', start: '2026-01-31', end: '2026-12-30' },
        { name: '53w-full', start: '2026-01-01', end: '2026-12-31' },
      ] as const

      for (const tc of wideFrontCases) {
        const recapWide = makeSampleRecap()
        recapWide.personal.daily_curve = makeDailyCurveRange(tc.start, tc.end)
        recapWide.personal.peak_day = {
          date: '2026-11-26',
          requests: 9709,
          total_tokens: 1_500_000_000,
          output_tokens: 3_000_000,
          top_model: 'gpt-6.3-astra',
          top_model_requests: 8200,
        }
        recapWide.personal.streak = { len: 30, start_date: '2026-11-25', end_date: '2026-12-24' }
        drawnTexts.length = 0
        circles.length = 0

        const file = await exportKeepsakePng({ recap: recapWide, isBack: false })
        expect(file).toBe('abc-aether-2026-keepsake.png')

        // Heatmap grid dots live in y in [320..520]; divider 1 is at y = 214 + 298 = 512 (top edge 511)
        const gridDots = circles.filter(c => c.kind === 'fill' && c.y >= 320 && c.y <= 520)
        const gridRings = circles.filter(c => c.kind === 'stroke' && c.y >= 320 && c.y <= 520)
        expect(gridDots.length, tc.name).toBeGreaterThan(100)
        expect(gridRings.length, tc.name).toBe(2)

        const uniqueRowYs = Array.from(new Set(gridDots.map(c => c.y))).sort((a, b) => a - b)
        expect(uniqueRowYs.length, tc.name).toBe(7)
        const canvasPitch = uniqueRowYs[1] - uniqueRowYs[0]
        expect(canvasPitch, tc.name).toBeLessThanOrEqual(27)

        // Bottom-most dot & ring must stay cleanly above divider line y = 512 (>= 6px safety margin)
        const maxDotBottom = Math.max(...gridDots.map(c => c.y + c.r))
        const maxRingBottom = Math.max(...gridRings.map(c => c.y + c.r + c.lineWidth / 2))
        expect(maxDotBottom, tc.name).toBeLessThanOrEqual(504)
        expect(maxRingBottom, tc.name).toBeLessThanOrEqual(506)

        // Highlight ring outer radius must remain strictly < pitch / 2 so adjacent rings never intersect
        for (const ring of gridRings) {
          expect(ring.r + ring.lineWidth / 2, tc.name).toBeLessThan(canvasPitch / 2)
        }

        if (tc.name === '49w-jan31') {
          expect(drawnTexts).toContain('2月')
          expect(drawnTexts).toContain('12月')
          expect(drawnTexts).toContain('2026 年度活跃热力图（1 月 – 12 月）')
        }
        if (tc.name === '53w-full') {
          expect(drawnTexts).toContain('1月')
          expect(drawnTexts).toContain('12月')
        }
      }

      // 12-month back dense export (admin: includes company cost KPIs; non-admin: zero company dollar figures)
      const recapBack = makeSampleRecap()
      recapBack.company.total_tokens = 1_324_300_000_000
      recapBack.company.total_requests = 10_984_321
      recapBack.company.monthly_family_shares = Array.from({ length: 12 }, (_, idx) => ({
        ym: `2026-${String(idx + 1).padStart(2, '0')}`,
        gpt_pct: 50,
        deepseek_pct: 35,
        claude_pct: 10,
        gemini_pct: 5,
      }))
      drawnTexts.length = 0
      const fileBackAdmin = await exportKeepsakePng({ recap: recapBack, isBack: true })
      expect(fileBackAdmin).toBe('abc-aether-2026-state-of-ai.png')
      expect(drawnTexts).toContain('ABC 1 → 12 月主力份额迁徙')
      expect(drawnTexts).toContain('1.32T')
      expect(drawnTexts).toContain('官网直连官方价')
      expect(drawnTexts.some(t => t.includes('ABC 实付'))).toBe(true)
      expect(drawnTexts).toContain('$50,000')
      expect(drawnTexts).toContain('$2,500')
      for (let m = 1; m <= 12; m++) {
        expect(drawnTexts).toContain(`${m}月`)
      }

      const recapBackNonAdmin = makeSampleRecap({
        identity: { user_id: 'u2', username: 'bob', display_name: 'Bob', is_admin: false },
        admin_only: null,
      })
      recapBackNonAdmin.company.total_tokens = 1_324_300_000_000
      recapBackNonAdmin.company.total_requests = 10_984_321
      recapBackNonAdmin.company.monthly_family_shares = recapBack.company.monthly_family_shares
      drawnTexts.length = 0
      const fileBackUser = await exportKeepsakePng({ recap: recapBackNonAdmin, isBack: true })
      expect(fileBackUser).toBe('abc-aether-2026-state-of-ai.png')
      expect(drawnTexts).toContain('1.32T')
      expect(drawnTexts).toContain('全年总消耗 Token')
      expect(drawnTexts).toContain('1,098 万次')
      expect(drawnTexts).toContain('全年总探索对话')
      expect(drawnTexts).toContain('142 位')
      expect(drawnTexts).toContain('并肩同行的 ABC 伙伴')
      const joinedUserTexts = drawnTexts.join(' | ')
      expect(joinedUserTexts).not.toContain('$')
      expect(joinedUserTexts).not.toContain('官网直连官方价')
      expect(joinedUserTexts).not.toContain('ABC 实付')
      expect(joinedUserTexts).not.toContain('全年净省')
      expect(joinedUserTexts).not.toContain('无缓存原价')
    } finally {
      vi.stubGlobal('Image', OriginalImage)
      getContextSpy.mockRestore()
      toDataUrlSpy.mockRestore()
      anchorClickSpy.mockRestore()
    }
  })

  it('hides all company cost KPIs on Card 05 back for non-admin while preserving technical metrics and admin full view', () => {
    // Non-admin view: zero company dollar amounts / cost labels, preserves tokens, requests, users & family trends
    const nonAdminRecap = makeSampleRecap({
      identity: { user_id: 'u2', username: 'bob', display_name: 'Bob', is_admin: false },
      admin_only: null,
    })
    nonAdminRecap.company.total_tokens = 1_324_300_000_000
    nonAdminRecap.company.total_requests = 10_984_321

    const userRoot = document.createElement('div')
    document.body.appendChild(userRoot)
    const userApp = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap: nonAdminRecap,
        cycles: buildRecapFigurineCycles(nonAdminRecap),
        flipped: true,
      }),
    })
    userApp.mount(userRoot)
    mountedApps.push({ app: userApp, root: userRoot })

    const userKpiBoxes = Array.from(userRoot.querySelectorAll('.flip-back .back-kpi-box'))
    expect(userKpiBoxes).toHaveLength(3)
    expect(userKpiBoxes[0].textContent).toContain('1.32T')
    expect(userKpiBoxes[0].textContent).toContain('全年总消耗 Token')
    expect(userKpiBoxes[0].textContent).toContain('主力 GPT 占 60.0%')
    expect(userKpiBoxes[1].textContent).toContain('1,098 万次')
    expect(userKpiBoxes[1].textContent).toContain('全年总探索对话')
    expect(userKpiBoxes[1].textContent).toContain('统计跨度 09.17–12.27')
    expect(userKpiBoxes[2].textContent).toContain('142 位')
    expect(userKpiBoxes[2].textContent).toContain('并肩同行的 ABC 伙伴')
    expect(userKpiBoxes[2].textContent).toContain('全员共享 Aether 算力底座')

    const userBackText = userRoot.querySelector('.flip-back')?.textContent ?? ''
    expect(userBackText).not.toContain('$')
    expect(userBackText).not.toContain('官网直连官方价')
    expect(userBackText).not.toContain('无缓存原价')
    expect(userBackText).not.toContain('ABC 实付')
    expect(userBackText).not.toContain('全年净省')
    expect(userBackText).not.toContain('50,000')
    expect(userBackText).not.toContain('200,000')
    expect(userBackText).not.toContain('2,500')
    expect(userBackText).not.toContain('47,500')
    expect(userRoot.querySelector('.admin-details')).toBeNull()

    // Empty family_totals fallback uses neutral token subtext, and non-admin hides drawer even if admin_only exists
    const emptyFamNonAdmin = makeSampleRecap({
      identity: { user_id: 'u3', username: 'carol', display_name: 'Carol', is_admin: false },
    })
    emptyFamNonAdmin.company.family_totals = []
    const emptyFamRoot = document.createElement('div')
    document.body.appendChild(emptyFamRoot)
    const emptyFamApp = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap: emptyFamNonAdmin,
        cycles: buildRecapFigurineCycles(emptyFamNonAdmin),
        flipped: true,
      }),
    })
    emptyFamApp.mount(emptyFamRoot)
    mountedApps.push({ app: emptyFamApp, root: emptyFamRoot })
    expect(emptyFamRoot.querySelector('.flip-back .back-kpi-box')?.textContent).toContain('全员 AI 算力总消耗')
    expect(emptyFamRoot.querySelector('.admin-details')).toBeNull()

    // Admin view: retains full company cost KPIs & admin drawer
    const adminRecap = makeSampleRecap({
      identity: { user_id: 'u1', username: 'alice', display_name: 'Alice', is_admin: true },
    })
    const adminRoot = document.createElement('div')
    document.body.appendChild(adminRoot)
    const adminApp = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap: adminRecap,
        cycles: buildRecapFigurineCycles(adminRecap),
        flipped: true,
      }),
    })
    adminApp.mount(adminRoot)
    mountedApps.push({ app: adminApp, root: adminRoot })

    const adminBackText = adminRoot.querySelector('.flip-back')?.textContent ?? ''
    expect(adminBackText).toContain('官网直连官方价')
    expect(adminBackText).toContain('ABC 实付')
    expect(adminBackText).toContain('全年净省')
    expect(adminBackText).toContain('$50,000')
    expect(adminBackText).toContain('$2,500')
    expect(adminRoot.querySelector('.admin-details')).not.toBeNull()
  })
})
