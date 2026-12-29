import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, nextTick, type App } from 'vue'
import {
  buildRecapRequestParams,
  normalizeRecapQueryValue,
  type AnnualRecapResponse,
  type RecapModelBill,
} from '@/api/recap'
import { buildRecapFigurineCycles, orderNewYearCrewForPrimary } from '@/views/recap/recapAssets'
import { truncateCanvasText } from '@/views/recap/recapExport'
import {
  buildHeatmapCalendar,
  buildModelBillDisplay,
  buildSeasonColumns,
  canScrollableElementConsumeWheel,
  computePostcardCanvasLayout,
  createWheelPagerGuard,
  describeMaxContext,
  fmtCacheHitPct,
  fmtDiscountZhe,
  fmtLatestLateNightHour,
  fmtOutputTokensZh,
  fmtUsd,
  formatBookCountLabel,
  formatRankDisplay,
  hasOpenRecapDialog,
  normalizeWheelDelta,
  parseRecapYear,
  pickClassicsForOutput,
  resolveCompanionKey,
  summarizeOutputBookMilestone,
} from '@/views/recap/recapModel'
import AnnualRecapView from '@/views/recap/AnnualRecapView.vue'
import Card05Keepsake from '@/views/recap/components/Card05Keepsake.vue'
import Card06Gratitude from '@/views/recap/components/Card06Gratitude.vue'

const { mockGetMyAnnualRecap } = vi.hoisted(() => ({
  mockGetMyAnnualRecap: vi.fn(),
}))

vi.mock('vue-router', () => ({
  useRoute: () => ({ params: { year: '2026' }, query: {} }),
}))

vi.mock('@/stores/auth', () => ({
  useAuthStore: () => ({
    canAccessAdmin: false,
    user: { id: 'u1', role: 'user' },
  }),
}))

vi.mock('@/api/recap', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/recap')>()
  return {
    ...actual,
    getMyAnnualRecap: (...args: unknown[]) => mockGetMyAnnualRecap(...args),
  }
})

const mountedApps: Array<{ app: App; root: HTMLElement }> = []

afterEach(() => {
  for (const { app, root } of mountedApps.splice(0)) {
    app.unmount()
    root.remove()
  }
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

  it('computes 5:3 integer desktop postcard canvas dimensions without CSS scale blur', () => {
    // 1440p & 1080p desktop -> wide cap 1080x648 at 1:1 scale
    expect(computePostcardCanvasLayout(2560, 1440)).toEqual({
      width: 1080,
      height: 648,
      scale: 1,
      isSpacious: true,
    })
    expect(computePostcardCanvasLayout(1920, 960)).toEqual({
      width: 1080,
      height: 648,
      scale: 1,
      isSpacious: true,
    })

    // MacBook 14" / 13" -> standard 1040x624 at 1:1 scale
    expect(computePostcardCanvasLayout(1512, 850)).toEqual({
      width: 1040,
      height: 624,
      scale: 1,
      isSpacious: true,
    })
    expect(computePostcardCanvasLayout(1440, 800)).toEqual({
      width: 1040,
      height: 624,
      scale: 1,
      isSpacious: true,
    })

    // Tighter 1280x720 laptop -> integer 5:3 that fits strictly within 720px (reserveY=169) at scale=1
    const tight = computePostcardCanvasLayout(1280, 720)
    expect(tight).toEqual({
      width: 915,
      height: 549,
      scale: 1,
      isSpacious: false,
    })
    expect(tight.height + 169).toBeLessThanOrEqual(720)

    // Small viewport -> graceful scale fallback on 900x540 base
    const small = computePostcardCanvasLayout(640, 500)
    expect(small.width).toBe(900)
    expect(small.height).toBe(540)
    expect(small.scale).toBeLessThan(1)
    expect(small.isSpacious).toBe(false)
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

  it('positions heatmap tooltip below dot on Monday/Tuesday rows to avoid overlapping month labels', async () => {
    const recap = makeSampleRecap()
    // 2026-09-21 is Monday (row 0), 2026-09-22 is Tuesday (row 1), 2026-09-23 is Wednesday (row 2)
    recap.personal.daily_curve = [
      { date: '2026-09-21', requests: 30, tokens: 300_000 },
      { date: '2026-09-22', requests: 40, tokens: 400_000 },
      { date: '2026-09-23', requests: 50, tokens: 500_000 },
    ]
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

    const dots = root.querySelectorAll<SVGCircleElement>('.hm-svg-dot')
    expect(dots.length).toBeGreaterThanOrEqual(3)

    // Hover Monday (row 0) -> flips below and clamps safely against long tooltip width
    const panel = root.querySelector<HTMLElement>('.dot-hm-panel')!
    Object.defineProperty(panel, 'offsetWidth', { value: 656, configurable: true })

    dots[0].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    const tipEl = root.querySelector<HTMLElement>('.hm-paper-tip')!
    expect(tipEl.classList.contains('is-below')).toBe(true)
    Object.defineProperty(tipEl, 'offsetWidth', { value: 310, configurable: true })

    dots[0].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    await nextTick()
    expect(parseFloat(tipEl.style.left)).toBeGreaterThanOrEqual(165)

    // Hover Tuesday (row 1) -> flips below
    dots[1].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    expect(root.querySelector('.hm-paper-tip')?.classList.contains('is-below')).toBe(true)

    // Hover Wednesday (row 2) -> stays above
    dots[2].dispatchEvent(new MouseEvent('mouseenter'))
    await nextTick()
    expect(root.querySelector('.hm-paper-tip')?.classList.contains('is-below')).toBe(false)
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

describe('Card06Gratitude — ABC copy & clickable New Year blessing guidance', () => {
  it('places primary model first with default guide bubble and tracks 4/4 lit progress', async () => {
    const recap = makeSampleRecap()
    recap.personal.top_family = 'DeepSeek'

    expect(orderNewYearCrewForPrimary('DeepSeek')[0].family).toBe('DeepSeek')

    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(Card06Gratitude, { recap }),
    })
    app.mount(root)
    mountedApps.push({ app, root })

    const text = root.textContent ?? ''
    expect(text).toContain('ABC 的 142 位伙伴一起在 Aether 留下了')
    expect(text).toContain('致每一位认真工作的 ABC 伙伴')
    expect(text).toContain('轻点小伙伴，拆开 2027 新年祝福')
    expect(text).toContain('已点亮 0 / 4')
    expect(text).not.toContain('ABCer')

    // First figurine is primary model (DeepSeek) with clickable breathing guide bubble
    const pets = root.querySelectorAll<HTMLButtonElement>('.party-pet')
    expect(pets).toHaveLength(4)
    expect(pets[0].textContent).toContain('DeepSeek')
    const guideBubble = pets[0].querySelector<HTMLElement>('.party-guide-bubble')
    expect(guideBubble?.textContent?.trim()).toBe('点我拆 2027 祝福 ✨')

    // Clicking the guide bubble directly triggers figurine blessing & updates lit progress 1 / 4
    guideBubble!.click()
    await nextTick()
    expect(root.querySelector('.party-guide-bubble')).toBeNull()
    expect(pets[0].querySelector('.party-wish-note.show')?.textContent?.trim()).toBe('2027 零 P0！')
    expect(root.querySelectorAll('.pet-progress-dot.lit')).toHaveLength(1)
    expect(root.querySelector('.pet-progress-text')?.textContent?.trim()).toBe('已点亮 1 / 4')

    // Click remaining 3 figurines -> 4 / 4 lit
    pets[1].click()
    pets[2].click()
    pets[3].click()
    await nextTick()
    expect(root.querySelectorAll('.pet-progress-dot.lit')).toHaveLength(4)
    expect(root.querySelector('.pet-progress-text')?.textContent?.trim()).toBe('已点亮 4 / 4 ✨')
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
  })
})
