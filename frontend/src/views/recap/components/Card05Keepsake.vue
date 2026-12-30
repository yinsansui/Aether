<template>
  <div
    class="flip-scene"
    :class="{
      'is-3d': is3d,
      'is-animating': isAnimating,
      'is-flipped': effectiveFlipped,
    }"
  >
    <div
      ref="flipInnerRef"
      class="flip-inner"
      @transitionend="handleFlipTransitionEnd"
    >
      <!-- FRONT FACE: Personal Keepsake + Pure-Vector SVG Dot Heatmap -->
      <div
        v-if="!forceBackOnly"
        class="flip-face flip-front"
      >
        <article class="postcard pc-keepsake paper-cream">
          <PostcardStamp
            :value="totalHero"
            :year="recap.year"
            variant="portrait"
            :portrait-src="cycles.primaryIdle"
            paper-fill="#FFFDFA"
            border-ink="#8C5B38"
            portrait-bg="#F6EDE4"
            postmark-ink="#8A6F58"
            postmark-top="ABC · AETHER"
            :postmark-mid="postmarkMid"
            :postmark-bot="postmarkBot"
          />

          <div class="pc-inner">
            <div class="pc-eyebrow">
              <span>NO. 05 / 06</span>
              <span>·</span>
              <span>{{ recap.year }} ANNUAL KEEPSAKE POSTCARD</span>
            </div>

            <div class="ks-kpi-strip">
              <div class="ks-kpi">
                <span class="k-lbl">总 Token</span>
                <span class="k-val num">{{ totalHero }}</span>
              </div>

              <template v-if="rankView.hasUsers">
                <span class="ks-kpi-sep" />
                <div class="ks-kpi">
                  <span class="k-lbl">ABC 活跃</span>
                  <span class="k-val num">{{ rankView.primary }}</span>
                </div>
              </template>

              <span class="ks-kpi-sep" />
              <div class="ks-kpi">
                <span class="k-lbl">年度活跃</span>
                <span class="k-val num">{{ ps.active_days }} 天</span>
                <span class="k-sub">{{ fmtInt(ps.total_requests) }} 次对话</span>
              </div>
            </div>

            <!-- Pure-Vector SVG Dot Heatmap Panel (solid opaque background, ZERO paper grain) -->
            <div
              ref="hmPanelRef"
              class="dot-hm-panel"
              :class="{
                'is-wide': heatmap.isWide,
                'is-short-span': !heatmap.isWide && heatmap.weeks <= 8,
              }"
              @mouseleave="hoveredCell = null"
            >
              <div
                v-if="hoveredCell"
                ref="tipRef"
                class="hm-paper-tip"
                :class="{ 'is-below': tooltipBelow }"
                :style="{ left: `${tooltipPos.left}px`, top: `${tooltipPos.top}px` }"
              >
                <template v-if="hoveredCell.requests > 0">
                  <strong>{{ hoveredCell.iso }}</strong>
                  · {{ fmtInt(hoveredCell.requests) }} 次请求
                  · {{ fmtTokensShort(hoveredCell.tokens) }} Token
                  <span
                    v-if="hoveredCell.isPeak"
                    class="tip-tag"
                  >全年最高峰</span>
                  <span
                    v-else-if="hoveredCell.isStreakStart"
                    class="tip-tag"
                  >{{ streak.len }} 天连击起点</span>
                </template>
                <template v-else>
                  <strong>{{ hoveredCell.iso }}</strong> · 当日休息无记录
                </template>
              </div>

              <div class="dot-hm-head">
                <div class="dot-hm-title">
                  {{ heatmap.spanTitle }}
                </div>
                <div class="dot-hm-legend">
                  <span>少</span>
                  <i style="background: var(--ks-dot-0)" />
                  <i style="background: var(--ks-dot-1)" />
                  <i style="background: var(--ks-dot-2)" />
                  <i style="background: var(--ks-dot-3)" />
                  <i style="background: var(--ks-dot-4)" />
                  <span>多</span>
                </div>
              </div>

              <div class="dot-hm-body">
                <div
                  ref="svgWrapRef"
                  class="dot-svg-wrap"
                >
                  <svg
                    :width="scaledSvgWidth"
                    :height="scaledSvgHeight"
                    :viewBox="`0 0 ${heatmap.svgWidth} ${heatmap.svgHeight}`"
                    shape-rendering="geometricPrecision"
                    style="display: block"
                  >
                    <text
                      v-for="ml in heatmap.monthLabels"
                      :key="`${ml.month}_${ml.col}`"
                      :x="heatmap.startX + ml.col * heatmap.pitch - 8"
                      y="14"
                      :fill="svgLabelColor"
                      font-size="12"
                      font-weight="600"
                      font-family="-apple-system, PingFang SC, sans-serif"
                    >
                      {{ ml.label }}
                    </text>

                    <text
                      v-for="dow in dowLabels"
                      :key="dow.row"
                      x="10"
                      :y="heatmap.startY + dow.row * heatmap.pitch + 4"
                      text-anchor="middle"
                      :fill="svgDowColor"
                      font-size="11"
                      font-family="-apple-system, PingFang SC, sans-serif"
                    >
                      {{ dow.label }}
                    </text>

                    <template
                      v-for="cell in activeHeatmapCells"
                      :key="cell.iso"
                    >
                      <circle
                        class="hm-svg-dot"
                        :cx="heatmap.startX + cell.col * heatmap.pitch"
                        :cy="heatmap.startY + cell.row * heatmap.pitch"
                        :r="heatmap.radius"
                        :fill="dotPalette[cell.level]"
                        @mouseenter="handleDotHover(cell)"
                      />
                      <circle
                        v-if="cell.isPeak"
                        :cx="heatmap.startX + cell.col * heatmap.pitch"
                        :cy="heatmap.startY + cell.row * heatmap.pitch"
                        :r="heatmap.ringRadius"
                        fill="none"
                        stroke="#F2C97D"
                        stroke-width="1.5"
                        pointer-events="none"
                      />
                      <circle
                        v-else-if="cell.isStreakStart"
                        :cx="heatmap.startX + cell.col * heatmap.pitch"
                        :cy="heatmap.startY + cell.row * heatmap.pitch"
                        :r="heatmap.ringRadius"
                        fill="none"
                        stroke="#BF5730"
                        stroke-width="1.25"
                        stroke-dasharray="2.5 1.8"
                        pointer-events="none"
                      />
                    </template>
                  </svg>
                </div>

                <div class="dot-hm-side">
                  <div class="hm-side-stat">
                    <div class="hs-k">
                      活跃天数
                    </div>
                    <div class="hs-v num">
                      {{ ps.active_days }}<span v-if="heatmap.activeSpanDays > 0">/ {{ heatmap.activeSpanDays }} 天</span>
                    </div>
                  </div>
                  <div class="hm-side-stat">
                    <div class="hs-k">
                      最长连续活跃
                    </div>
                    <div class="hs-v accent num">
                      {{ streak.len }}<span>天不间断</span>
                    </div>
                  </div>
                  <div class="hm-side-stat">
                    <div class="hs-k">
                      全年巅峰单日
                    </div>
                    <div class="hs-v num">
                      {{ peak ? fmtInt(peak.requests) : '—' }}
                      <span v-if="peak">次 · {{ fmtShortDateDot(peak.date) }}</span>
                    </div>
                  </div>
                </div>
              </div>

              <div class="dot-hm-foot">
                <span>
                  <template v-if="streak.len > 0">
                    最长连续活跃
                    <strong>
                      {{ streak.len }} 天{{ streakSpan ? `（${streakSpan}）` : '' }}
                    </strong>
                  </template>
                  <template v-if="peak">
                    <template v-if="streak.len > 0"> · </template>
                    巅峰日
                    <strong>{{ fmtShortDateDot(peak.date) }}（{{ fmtInt(peak.requests) }} 次）</strong>
                  </template>
                  <template v-if="nightCompanionText">
                    · <strong>{{ nightCompanionText }}</strong>
                  </template>
                </span>
              </div>
            </div>

            <div class="ks-footer">
              <div class="ks-quote">
                「把繁复交给算力，把思考留给热爱。」
              </div>
              <div class="ks-meta">
                {{ userLabel }} · {{ dateSpan }} · ABC × AETHER ANNUAL ARCHIVE
              </div>
            </div>
          </div>

          <!-- Side-by-side corner figurines with stable poses arrays + independent overrideNote -->
          <CornerFigurine
            :poses="cycles.c5Ds"
            :override-note="sharedNoteOverride"
            alt="DeepSeek 伙伴"
            :height-px="108"
            :wrap-style="{ right: 'calc(122px * var(--card-scale, 1))', bottom: 'calc(20px * var(--card-scale, 1))' }"
            :note-style="{ top: 'calc(-24px * var(--card-scale, 1))', left: 'calc(26px * var(--card-scale, 1))', '--rot': '-2.5deg', transform: 'rotate(-2.5deg)', '--tape-color': 'rgba(224, 125, 90, 0.45)' }"
            @cycle="handleFigurineCycle"
          />
          <CornerFigurine
            :poses="cycles.c5Primary"
            :alt="`${primaryName} 伙伴`"
            :height-px="114"
            :show-note="false"
            :wrap-style="{ right: 'calc(30px * var(--card-scale, 1))', bottom: 'calc(20px * var(--card-scale, 1))' }"
            @cycle="handleFigurineCycle"
          />
        </article>
      </div>

      <!-- BACK FACE: ABC State of AI (5-10% Restrained Executive Style) -->
      <div class="flip-face flip-back">
        <article class="postcard pc-keepsake paper-cream">
          <PostcardStamp
            :value="String(recap.year)"
            :year="recap.year"
            variant="corporate"
            paper-fill="#FFFDFA"
            border-ink="#8C5B38"
            portrait-bg="#F6EDE4"
            postmark-ink="#8A6F58"
            postmark-top="ABC · AETHER"
            :postmark-mid="postmarkMid"
            :postmark-bot="postmarkBot"
          />

          <div class="pc-inner">
            <div class="pc-eyebrow">
              <span>ABC · STATE OF AI</span>
              <span>·</span>
              <span>{{ fmtInt(company.active_users) }} 位伙伴年度概览</span>
            </div>

            <div class="back-score-row">
              <div
                v-for="kpi in companyKpis"
                :key="kpi.label"
                class="back-kpi-box"
              >
                <div
                  class="bk-val num"
                  :class="{ accent: kpi.accent }"
                >
                  {{ kpi.value }}
                </div>
                <div class="bk-lbl">
                  {{ kpi.label }}
                </div>
                <div class="bk-sub">
                  {{ kpi.sub }}
                </div>
              </div>
            </div>

            <div class="back-mid-grid">
              <div
                class="migration-box"
                :class="{ 'is-dense': isDenseMigration }"
              >
                <div class="mig-title">
                  <span>{{ companyMigrationTitle }}</span>
                  <span class="mig-legend-text">
                    <span class="mig-leg-item"><i style="background: #DF9158" />GPT</span>
                    <span class="mig-leg-item"><i style="background: #4B8FB0" />DS</span>
                    <span class="mig-leg-item"><i style="background: #C87B68" />Claude</span>
                    <span class="mig-leg-item"><i style="background: #8288C8" />Gemini</span>
                  </span>
                </div>

                <div
                  v-for="row in displayedMonthlyShares"
                  :key="row.ym"
                  class="mig-row"
                >
                  <span class="mig-mo">{{ formatMigMonth(row.ym) }}</span>
                  <div
                    class="mig-bar"
                    :title="`GPT ${row.gpt_pct.toFixed(1)}% · DeepSeek ${row.deepseek_pct.toFixed(1)}% · Claude ${row.claude_pct.toFixed(1)}% · Gemini ${row.gemini_pct.toFixed(2)}%`"
                  >
                    <div
                      v-if="row.gpt_pct > 0.2"
                      class="cap-seg cap-gpt"
                      :style="{ width: `${row.gpt_pct.toFixed(1)}%` }"
                    />
                    <div
                      v-if="row.deepseek_pct > 0.2"
                      class="cap-seg cap-ds"
                      :style="{ width: `${row.deepseek_pct.toFixed(1)}%` }"
                    />
                    <div
                      v-if="row.claude_pct > 0.1"
                      class="cap-seg cap-claude"
                      :style="{ width: `${Math.max(1.5, row.claude_pct).toFixed(1)}%` }"
                    />
                    <div
                      v-if="row.gemini_pct > 0.02"
                      class="cap-seg cap-gemini"
                      :style="{ width: `${Math.max(1, row.gemini_pct).toFixed(1)}%` }"
                    />
                  </div>
                  <span class="mig-pct">{{ leadShareTag(row) }}</span>
                </div>
              </div>

              <!-- Executive 2x2 Model Family Data Grid (~5-10% restrained 28px avatar accent) -->
              <div class="family-grid-2x2">
                <div
                  v-for="fam in familyCards"
                  :key="fam.family"
                  class="fam-card"
                >
                  <div class="fam-head">
                    <div class="fam-title-grp">
                      <span class="fam-name">{{ fam.family }}</span>
                      <span
                        class="fam-pct-pill"
                        :class="fam.pillClass"
                      >{{ fam.shareText }}</span>
                    </div>
                    <span class="fam-avatar-badge">
                      <img
                        :src="fam.avatar"
                        :alt="fam.family"
                      >
                    </span>
                  </div>
                  <div class="fam-share-track">
                    <div
                      v-if="fam.sharePct > 0"
                      class="fam-share-fill"
                      :style="{ width: `${Math.max(3.5, Math.min(100, fam.sharePct)).toFixed(1)}%`, background: fam.color }"
                    />
                  </div>
                  <div class="fam-bottom">
                    <span class="fam-tok">{{ fam.tokenText }}</span>
                    <span class="fam-reqs">{{ fam.reqText }}</span>
                  </div>
                </div>
              </div>
            </div>

            <div class="back-bottom-row">
              <div class="personal-pos-badges">
                <span
                  v-if="recap.has_data && rankView.hasUsers"
                  class="pos-badge"
                >
                  ✦ {{ rankView.primary }}
                </span>
              </div>

              <!-- Admin-Only Collapsed Drawer (rendered ONLY for admins when backend returns admin_only) -->
              <details
                v-if="recap.identity.is_admin && recap.admin_only"
                class="admin-details"
              >
                <summary>[ 管理员视角 · 上游渠道与容灾明细 ]</summary>
                <div class="admin-drawer">
                  <div class="admin-drawer-hdr">
                    <span>{{ recap.admin_only.providers.length }} 大上游供应商明细</span>
                    <span class="admin-fb-pill">
                      Fallback 容灾切换 {{ fmtInt(recap.admin_only.fallback_count) }} 次
                    </span>
                  </div>
                  <div class="provider-grid">
                    <div
                      v-for="prov in recap.admin_only.providers"
                      :key="prov.provider_name"
                      class="prov-row"
                    >
                      <span
                        class="prov-name"
                        :title="prov.provider_name"
                      >{{ prov.provider_name }}</span>
                      <span class="prov-meta">
                        {{ fmtInt(prov.requests) }} 次 · {{ fmtUsd(prov.actual_cost, 0) }}
                      </span>
                    </div>
                  </div>
                </div>
              </details>
            </div>
          </div>
        </article>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import type { AnnualRecapResponse, RecapCompanyMonthlyShare, RecapFamily } from '@/api/recap'
import { FAMILY_IDLE_AVATARS, type FigurinePose, type RecapFigurineCycles } from '../recapAssets'
import {
  buildCompanyOverviewKpis,
  buildHeatmapCalendar,
  fmtDateSpan,
  fmtFamilyReqsCompact,
  fmtFullDateDot,
  fmtInt,
  fmtLatestLateNightHour,
  fmtSharePct,
  fmtShortDateDot,
  fmtShortDateSpan,
  fmtTokensHero,
  fmtTokensShort,
  fmtUsd,
  formatRankDisplay,
  getCompanionDisplayName,
  getUserDisplayLabel,
  type HeatmapCell,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = withDefaults(defineProps<{
  recap: AnnualRecapResponse
  cycles: RecapFigurineCycles
  canvasScale?: number
  flipped?: boolean
  forceBackOnly?: boolean
}>(), {
  canvasScale: 1,
  flipped: false,
  forceBackOnly: false,
})

const flipInnerRef = ref<HTMLElement | null>(null)
const hmPanelRef = ref<HTMLElement | null>(null)
const svgWrapRef = ref<HTMLElement | null>(null)
const tipRef = ref<HTMLElement | null>(null)

// Transient 3D flip state: strictly flat 2D at rest for Retina sharpness!
const is3d = ref(false)
const isAnimating = ref(false)
const renderedFlipped = ref(props.forceBackOnly ? true : props.flipped)
let flipEndTimer: ReturnType<typeof setTimeout> | null = null

const effectiveFlipped = computed(() => {
  if (props.forceBackOnly) return true
  return renderedFlipped.value
})

function finishFlip() {
  if (flipEndTimer) {
    clearTimeout(flipEndTimer)
    flipEndTimer = null
  }
  isAnimating.value = false
  is3d.value = false
}

function handleFlipTransitionEnd(ev: TransitionEvent) {
  if (ev.propertyName === 'transform') {
    finishFlip()
  }
}

watch(() => props.flipped, (next) => {
  if (props.forceBackOnly) {
    renderedFlipped.value = true
    finishFlip()
    return
  }
  if (next === renderedFlipped.value) return

  if (flipEndTimer) clearTimeout(flipEndTimer)
  isAnimating.value = false
  is3d.value = true

  requestAnimationFrame(() => {
    void flipInnerRef.value?.offsetWidth
    isAnimating.value = true
    renderedFlipped.value = next
    flipEndTimer = setTimeout(finishFlip, 740)
  })
})

onBeforeUnmount(() => {
  if (flipEndTimer) clearTimeout(flipEndTimer)
})

// Warm Cream Paper Palette (locked per Plan B)
const dotPalette = ['#EAE2D8', '#ECC4AF', '#E29E7D', '#D17752', '#BF5730'] as const
const svgLabelColor = '#6F6A61'
const svgDowColor = '#969085'
const dowLabels = [
  { label: '一', row: 0 },
  { label: '三', row: 2 },
  { label: '五', row: 4 },
  { label: '日', row: 6 },
]

// Personal front metrics (privacy-friendly default: no exact rank, no personal dollar amount)
const ps = computed(() => props.recap.personal.summary)
const peak = computed(() => props.recap.personal.peak_day)
const streak = computed(() => props.recap.personal.streak)
const userLabel = computed(() => getUserDisplayLabel(props.recap.identity))
const primaryName = computed(() => getCompanionDisplayName(props.cycles.primaryKey))
const totalHero = computed(() => fmtTokensHero(ps.value.total_tokens))
const dateSpan = computed(() => fmtDateSpan(ps.value.first_date, ps.value.last_date, props.recap.year))
const streakSpan = computed(() => fmtShortDateSpan(streak.value.start_date, streak.value.end_date))
const rankView = computed(() => formatRankDisplay(props.recap.personal.rank, false))

const postmarkMid = computed(() => (peak.value ? fmtFullDateDot(peak.value.date) : `AETHER ${props.recap.year}`))
const postmarkBot = computed(() => (peak.value ? `PEAK ${fmtInt(peak.value.requests)}` : 'ANNUAL ARCHIVE'))

const nightCompanionText = computed(() => {
  const companions = props.recap.personal.highlights.late_night_companions
  const hourStr = fmtLatestLateNightHour(props.recap.personal.highlights.latest_late_night_hour)
  if (!hourStr || companions === null || companions <= 0) return ''
  return `${hourStr} ABC 还有 ${fmtInt(companions)} 盏灯与你同亮`
})

const heatmap = computed(() =>
  buildHeatmapCalendar(
    props.recap.personal.daily_curve,
    peak.value,
    streak.value,
    props.recap.year
  )
)

const activeHeatmapCells = computed(() => heatmap.value.cells.filter(cell => !cell.isPadding))
const effectiveScale = computed(() => (props.canvasScale > 0 && Number.isFinite(props.canvasScale) ? props.canvasScale : 1))
const scaledSvgWidth = computed(() => Math.round(heatmap.value.svgWidth * effectiveScale.value))
const scaledSvgHeight = computed(() => Math.round(heatmap.value.svgHeight * effectiveScale.value))

// Heatmap hover tooltip: automatically flips below dot on top two rows (Mon/Tue),
// scales dot coordinates natively with canvasScale (900x540 -> 1680x1008),
// and clamps center X against actual rendered tooltip width so left/right edges never clip.
const hoveredCell = ref<HeatmapCell | null>(null)
const tooltipBelow = ref(false)
const tooltipPos = ref({ left: 0, top: 0 })

function clampTooltipCenterX(rawLeft: number, panelWidth: number, tipWidth: number, pad = 10): number {
  const half = tipWidth > 0 ? Math.ceil(tipWidth / 2) + pad : Math.ceil(160 * effectiveScale.value)
  if (half * 2 >= panelWidth) {
    return Math.round(panelWidth / 2)
  }
  return Math.max(half, Math.min(panelWidth - half, rawLeft))
}

function handleDotHover(cell: HeatmapCell) {
  if (cell.isPadding) return
  hoveredCell.value = cell
  const isTopRows = cell.row <= 1
  tooltipBelow.value = isTopRows

  const panel = hmPanelRef.value
  const wrap = svgWrapRef.value
  if (!panel || !wrap) return
  const scale = effectiveScale.value
  const cx = (heatmap.value.startX + cell.col * heatmap.value.pitch) * scale
  const cy = (heatmap.value.startY + cell.row * heatmap.value.pitch) * scale
  const radius = heatmap.value.radius * scale
  const pad = Math.round(10 * scale)
  const rawLeft = wrap.offsetLeft + cx
  const panelWidth = panel.offsetWidth || Math.round((heatmap.value.isWide ? 952 : 778) * scale)
  const top = isTopRows
    ? wrap.offsetTop + cy + radius + Math.round(8 * scale)
    : wrap.offsetTop + cy - radius - Math.round(6 * scale)

  tooltipPos.value = {
    left: clampTooltipCenterX(rawLeft, panelWidth, tipRef.value?.offsetWidth ?? 0, pad),
    top,
  }

  void nextTick(() => {
    if (hoveredCell.value?.iso !== cell.iso) return
    const measuredTipWidth = tipRef.value?.offsetWidth ?? 0
    const measuredPanelWidth = hmPanelRef.value?.offsetWidth || panelWidth
    if (measuredTipWidth > 0) {
      tooltipPos.value = {
        left: clampTooltipCenterX(rawLeft, measuredPanelWidth, measuredTipWidth, pad),
        top,
      }
    }
  })
}

// Shared washi note between side-by-side figurines without mutating poses arrays
const sharedNoteOverride = ref<string | null>(null)

function handleFigurineCycle(pose: FigurinePose) {
  sharedNoteOverride.value = pose.note
}

watch(() => props.recap, () => {
  sharedNoteOverride.value = null
  hoveredCell.value = null
  tooltipBelow.value = false
})

// ABC back metrics
const company = computed(() => props.recap.company)
const companyKpis = computed(() => buildCompanyOverviewKpis(props.recap))

const displayedMonthlyShares = computed(() =>
  company.value.monthly_family_shares
    .slice()
    .sort((a, b) => a.ym.localeCompare(b.ym))
)
const isDenseMigration = computed(() => displayedMonthlyShares.value.length > 6)
const companyMigrationTitle = computed(() => {
  const rows = displayedMonthlyShares.value
  if (rows.length >= 2) {
    return `ABC ${Number(rows[0].ym.slice(5, 7))} → ${Number(rows[rows.length - 1].ym.slice(5, 7))} 月主力份额迁徙`
  }
  return 'ABC 月度主力份额迁徙'
})

function formatMigMonth(ym: string): string {
  const num = Number(ym.slice(5, 7))
  if (Number.isFinite(num) && num > 0) return `${num}月`
  return `${ym.slice(5, 7)}月`
}

function leadShareTag(row: RecapCompanyMonthlyShare): string {
  const pairs: Array<[string, number]> = [
    ['GPT', row.gpt_pct],
    ['DS', row.deepseek_pct],
    ['CL', row.claude_pct],
    ['GM', row.gemini_pct],
  ]
  pairs.sort((a, b) => b[1] - a[1])
  return `${pairs[0][0]} ${Math.round(pairs[0][1])}%`
}

const FAMILY_VISUAL_META: Record<RecapFamily, { color: string; pillClass: string }> = {
  GPT: { color: '#DF9158', pillClass: 'is-gpt' },
  DeepSeek: { color: '#4B8FB0', pillClass: 'is-ds' },
  Claude: { color: '#C87B68', pillClass: 'is-claude' },
  Gemini: { color: '#8288C8', pillClass: 'is-gemini' },
}

const familyCards = computed(() => {
  const order: RecapFamily[] = ['GPT', 'DeepSeek', 'Claude', 'Gemini']
  const byName = new Map(company.value.family_totals.map(item => [item.family, item]))
  return order.map((family) => {
    const stat = byName.get(family)
    const visual = FAMILY_VISUAL_META[family]
    return {
      family,
      avatar: FAMILY_IDLE_AVATARS[family],
      color: visual.color,
      pillClass: visual.pillClass,
      sharePct: stat?.share_pct ?? 0,
      shareText: fmtSharePct(stat?.share_pct ?? 0),
      tokenText: fmtTokensHero(stat?.tokens ?? 0),
      reqText: fmtFamilyReqsCompact(stat?.requests ?? 0),
    }
  })
})
</script>
