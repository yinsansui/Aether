import { afterEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, ref, type App } from 'vue'
import {
  buildRecapRequestParams,
  normalizeRecapQueryValue,
  type AnnualRecapResponse,
  type RecapModelBill,
} from '@/api/recap'
import { buildRecapFigurineCycles } from '@/views/recap/recapAssets'
import { truncateCanvasText } from '@/views/recap/recapExport'
import {
  buildHeatmapCalendar,
  buildModelBillDisplay,
  buildSeasonColumns,
  buildShareCaption,
  describeMaxContext,
  fmtCacheHitPct,
  fmtDiscountZhe,
  fmtLatestLateNightHour,
  fmtOutputTokensZh,
  fmtUsd,
  formatBookCountLabel,
  formatRankDisplay,
  hasAnyMonetaryAmount,
  parseRecapYear,
  pickClassicsForOutput,
  resolveCompanionKey,
  summarizeOutputBookMilestone,
} from '@/views/recap/recapModel'
import Card05Keepsake from '@/views/recap/components/Card05Keepsake.vue'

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
    expect(milestone.captionNote).toContain('不足 1 本《小王子》')
    expect(milestone.captionNote).not.toContain('0 本')

    const zeroMilestone = summarizeOutputBookMilestone(0)
    expect(zeroMilestone.hasFullBook).toBe(false)
    expect(zeroMilestone.washiNote).toBe('不足 1 本《小王子》')

    const recap = makeSampleRecap()
    recap.personal.summary.output_tokens = lowTokens
    const cycles = buildRecapFigurineCycles(recap)
    expect(cycles.c4Primary[0].note).not.toContain('0 本')
    const caption = buildShareCaption(recap, { showAmount: false, showExactRank: false })
    expect(caption).toContain('不足 1 本《小王子》')
    expect(caption).not.toContain('≈ 0 本')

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

  it('enables amount privacy toggle whenever personal paid, official, or company paid is > 0', () => {
    const paidOnlyRecap = makeSampleRecap()
    paidOnlyRecap.personal.billing.official_with_cache = 0
    paidOnlyRecap.personal.billing.actual_paid = 12.5
    paidOnlyRecap.company.actual_paid = 0
    paidOnlyRecap.company.official_with_cache = 0
    expect(hasAnyMonetaryAmount(paidOnlyRecap)).toBe(true)

    const companyOnlyRecap = makeSampleRecap()
    companyOnlyRecap.personal.billing.official_with_cache = 0
    companyOnlyRecap.personal.billing.actual_paid = 0
    companyOnlyRecap.company.actual_paid = 100
    expect(hasAnyMonetaryAmount(companyOnlyRecap)).toBe(true)

    const allZeroRecap = makeSampleRecap()
    allZeroRecap.personal.billing.official_with_cache = 0
    allZeroRecap.personal.billing.actual_paid = 0
    allZeroRecap.company.official_with_cache = 0
    allZeroRecap.company.actual_paid = 0
    expect(hasAnyMonetaryAmount(allZeroRecap)).toBe(false)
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

  it('shows exact rank for Top 20 and only positive percentile for > 20', () => {
    const top20 = { total_users: 142, beat_users: 139, exact_rank: 3, percentile: 97.887 }
    expect(formatRankDisplay(top20, true)).toMatchObject({
      canToggleExact: true,
      showingExact: true,
      primary: '#3 / 142',
    })
    expect(formatRankDisplay(top20, false)).toMatchObject({
      canToggleExact: true,
      showingExact: false,
      primary: '超越 97.9% 同事',
    })

    const outsideTop20 = { total_users: 142, beat_users: 90, exact_rank: null, percentile: 63.38 }
    expect(formatRankDisplay(outsideTop20, true)).toMatchObject({
      canToggleExact: false,
      showingExact: false,
      primary: '超越 63.4% 同事',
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

describe('Card05Keepsake — privacy toggle on both faces & DeepSeek figurine cycling', () => {
  it('hides all monetary amounts on both front (including stamp) and back when showAmount is false', async () => {
    const recap = makeSampleRecap()
    const cycles = buildRecapFigurineCycles(recap)
    const showAmount = ref(false)
    const root = document.createElement('div')
    document.body.appendChild(root)

    const app = createApp({
      setup: () => () => h(Card05Keepsake, {
        recap,
        cycles,
        paper: 'charcoal',
        flipped: false,
        showAmount: showAmount.value,
        showExactRank: true,
      }),
    })
    app.mount(root)
    mountedApps.push({ app, root })

    // Front face & back face DOM should contain ZERO dollar amounts when showAmount=false
    const frontText = root.querySelector('.flip-front')?.textContent ?? ''
    const backText = root.querySelector('.flip-back')?.textContent ?? ''
    expect(frontText).not.toContain('$')
    expect(backText).not.toContain('$')
    expect(backText).toContain('已隐藏')

    // Turn showAmount=true -> amounts appear on both front & back
    showAmount.value = true
    await nextTick()
    expect(root.querySelector('.flip-front')?.textContent).toContain('$25.00')
    expect(root.querySelector('.flip-back')?.textContent).toContain('$50,000')
    expect(root.querySelector('.flip-back')?.textContent).toContain('$2,500')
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
        paper: 'charcoal',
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
