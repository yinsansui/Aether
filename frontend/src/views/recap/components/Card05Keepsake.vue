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
        <article
          class="postcard pc-keepsake"
          :class="paperClass"
        >
          <PostcardStamp
            :value="stampValFront"
            :year="recap.year"
            variant="portrait"
            :portrait-src="cycles.primaryIdle"
            :paper-fill="stampColors.paperFill"
            :border-ink="stampColors.borderInk"
            :portrait-bg="stampColors.portraitBg"
            :postmark-ink="stampColors.postmarkInk"
            postmark-top="AETHER"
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
                  <span class="k-lbl">{{ rankView.showingExact ? '全司排名' : '全司活跃' }}</span>
                  <span class="k-val num">{{ rankView.primary }}</span>
                  <span
                    v-if="rankView.sub"
                    class="k-sub"
                  >{{ rankView.sub }}</span>
                </div>
              </template>

              <span class="ks-kpi-sep" />
              <div
                v-if="showAmount && hasPersonalAmount"
                class="ks-kpi"
              >
                <span class="k-lbl">实付</span>
                <span class="k-val num">{{ fmtUsd(billing.actual_paid) }}</span>
                <span
                  v-if="billing.net_saved >= 1"
                  class="k-sub"
                >净省 {{ fmtUsd(Math.round(billing.net_saved), 0) }}</span>
              </div>
              <div
                v-else
                class="ks-kpi"
              >
                <span class="k-lbl">年度活跃</span>
                <span class="k-val num">{{ ps.active_days }} 天</span>
                <span class="k-sub">{{ fmtInt(ps.total_requests) }} 次对话</span>
              </div>
            </div>

            <!-- Pure-Vector SVG Dot Heatmap Panel (solid opaque background, ZERO paper grain) -->
            <div
              ref="hmPanelRef"
              class="dot-hm-panel"
              @mouseleave="hoveredCell = null"
            >
              <div
                v-if="!preview && hoveredCell"
                class="hm-paper-tip"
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
                    :width="heatmap.svgWidth"
                    :height="heatmap.svgHeight"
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
                      font-size="11"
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
                      font-size="10"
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
                        :r="heatmap.radius + 2"
                        fill="none"
                        stroke="#F2C97D"
                        stroke-width="1.5"
                        pointer-events="none"
                      />
                      <circle
                        v-else-if="cell.isStreakStart"
                        :cx="heatmap.startX + cell.col * heatmap.pitch"
                        :cy="heatmap.startY + cell.row * heatmap.pitch"
                        :r="heatmap.radius + 2"
                        fill="none"
                        :stroke="isCharcoal ? '#E07D5A' : '#BF5730'"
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
                {{ userLabel }} · {{ dateSpan }} · AETHER ANNUAL ARCHIVE
              </div>
            </div>
          </div>

          <!-- Side-by-side corner figurines with stable poses arrays + independent overrideNote -->
          <CornerFigurine
            :poses="cycles.c5Ds"
            :override-note="sharedNoteOverride"
            alt="DeepSeek 伙伴"
            :height-px="108"
            :interactive="!preview"
            :wrap-style="{ right: '122px', bottom: '20px' }"
            :note-style="{ top: '-24px', left: '26px', '--rot': '-2.5deg', transform: 'rotate(-2.5deg)', '--tape-color': 'rgba(224, 125, 90, 0.45)' }"
            @cycle="handleFigurineCycle"
          />
          <CornerFigurine
            :poses="cycles.c5Primary"
            :alt="`${primaryName} 伙伴`"
            :height-px="114"
            :show-note="false"
            :interactive="!preview"
            :wrap-style="{ right: '30px', bottom: '20px' }"
            @cycle="handleFigurineCycle"
          />
        </article>
      </div>

      <!-- BACK FACE: Company State of AI (5-10% Restrained Executive Style) -->
      <div
        v-if="!forceFrontOnly"
        class="flip-face flip-back"
      >
        <article
          class="postcard pc-keepsake"
          :class="paperClass"
        >
          <PostcardStamp
            :value="globalHero"
            :year="recap.year"
            variant="corporate"
            :paper-fill="stampColors.paperFill"
            :border-ink="stampColors.borderInk"
            :portrait-bg="stampColors.portraitBg"
            :postmark-ink="stampColors.postmarkInk"
            postmark-top="AETHER"
            :postmark-mid="postmarkMid"
            :postmark-bot="postmarkBot"
          />

          <div class="pc-inner">
            <div class="pc-eyebrow">
              <span>POSTCARD BACK · STATE OF AI</span>
              <span>·</span>
              <span>全司 {{ fmtInt(company.active_users) }} 人年度概览</span>
            </div>

            <div class="back-score-row">
              <div class="back-kpi-box">
                <div class="bk-val num">
                  {{ globalHero }}
                </div>
                <div class="bk-lbl">
                  全司总 Token
                </div>
                <div class="bk-sub">
                  {{ fmtReqsWan(company.total_requests) }}请求 · {{ companySpan }}
                </div>
              </div>

              <div class="back-kpi-box">
                <div class="bk-val num">
                  {{ showAmount ? fmtUsd(Math.round(company.official_with_cache), 0) : '已隐藏' }}
                </div>
                <div class="bk-lbl">
                  官网直连官方价
                </div>
                <div class="bk-sub">
                  {{ showAmount ? `无缓存原价 ${fmtUsd(Math.round(company.official_no_cache), 0)}` : '金额已按隐私设置隐藏' }}
                </div>
              </div>

              <div class="back-kpi-box">
                <div class="bk-val accent num">
                  {{ showAmount ? fmtUsd(Math.round(company.actual_paid), 0) : '已隐藏' }}
                </div>
                <div class="bk-lbl">
                  全司实付{{ showAmount && companyZhe ? `（${companyZhe}）` : '' }}
                </div>
                <div class="bk-sub">
                  {{ showAmount ? `全年净省 ${fmtUsd(Math.round(company.net_saved), 0)}` : '金额已按隐私设置隐藏' }}
                </div>
              </div>
            </div>

            <div class="back-mid-grid">
              <div class="migration-box">
                <div class="mig-title">
                  <span>{{ companyMigrationTitle }}</span>
                  <span style="font-size: 10px; color: var(--ks-muted)">GPT · DS · Claude · Gemini</span>
                </div>

                <div
                  v-for="row in displayedMonthlyShares"
                  :key="row.ym"
                  class="mig-row"
                >
                  <span class="mig-mo">{{ row.ym.slice(5, 7) }} 月</span>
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
                      <span class="fam-pct-pill">{{ fam.shareText }}</span>
                    </div>
                    <span class="fam-avatar-badge">
                      <img
                        :src="fam.avatar"
                        :alt="fam.family"
                      >
                    </span>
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
                  <template v-if="rankView.showingExact">
                    ✦ {{ fmtInt(recap.personal.rank.total_users) }} 人中第 <strong>{{ recap.personal.rank.exact_rank }}</strong> 活跃
                  </template>
                  <template v-else>
                    ✦ {{ rankView.primary }}
                  </template>
                </span>
              </div>

              <!-- Admin-Only Collapsed Drawer (rendered ONLY when backend returns admin_only) -->
              <details
                v-if="recap.admin_only"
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
                        {{ fmtInt(prov.requests) }} 次{{ showAmount ? ` · ${fmtUsd(prov.actual_cost, 0)}` : '' }}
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
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import type { AnnualRecapResponse, RecapCompanyMonthlyShare, RecapFamily } from '@/api/recap'
import { FAMILY_IDLE_AVATARS, type FigurinePose, type RecapFigurineCycles } from '../recapAssets'
import type { PaperSkin } from '../recapExport'
import {
  buildHeatmapCalendar,
  fmtDateSpan,
  fmtDiscountZhe,
  fmtFamilyReqsCompact,
  fmtFullDateDot,
  fmtInt,
  fmtLatestLateNightHour,
  fmtReqsWan,
  fmtSharePct,
  fmtShortDateDot,
  fmtShortDateSpan,
  fmtTokensHero,
  fmtTokensShort,
  fmtUsd,
  formatRankDisplay,
  getCompanionDisplayName,
  getUserDisplayLabel,
  hasPersonalMonetaryAmount,
  type HeatmapCell,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = withDefaults(defineProps<{
  recap: AnnualRecapResponse
  cycles: RecapFigurineCycles
  paper: PaperSkin
  flipped?: boolean
  showAmount?: boolean
  showExactRank?: boolean
  forceFrontOnly?: boolean
  forceBackOnly?: boolean
  preview?: boolean
}>(), {
  flipped: false,
  showAmount: true,
  showExactRank: true,
  forceFrontOnly: false,
  forceBackOnly: false,
  preview: false,
})

const flipInnerRef = ref<HTMLElement | null>(null)
const hmPanelRef = ref<HTMLElement | null>(null)
const svgWrapRef = ref<HTMLElement | null>(null)

// Transient 3D flip state: strictly flat 2D at rest for Retina sharpness!
const is3d = ref(false)
const isAnimating = ref(false)
const renderedFlipped = ref(props.forceBackOnly ? true : props.flipped)
let flipEndTimer: ReturnType<typeof setTimeout> | null = null

const effectiveFlipped = computed(() => {
  if (props.forceFrontOnly) return false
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
  if (props.forceFrontOnly || props.forceBackOnly || props.preview) {
    renderedFlipped.value = props.forceBackOnly ? true : false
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

// Paper skin & SVG palette
const isCharcoal = computed(() => props.paper === 'charcoal')
const paperClass = computed(() => (isCharcoal.value ? 'paper-charcoal' : 'paper-cream'))

const stampColors = computed(() =>
  isCharcoal.value
    ? { paperFill: '#2A2724', borderInk: '#E69F83', portraitBg: '#1C1B19', postmarkInk: '#E07D5A' }
    : { paperFill: '#FFFDFA', borderInk: '#8C5B38', portraitBg: '#F6EDE4', postmarkInk: '#8A6F58' }
)

const dotPalette = computed(() =>
  isCharcoal.value
    ? ['#2C2825', '#5A3C31', '#8A503B', '#BA694C', '#E07D5A']
    : ['#EAE2D8', '#ECC4AF', '#E29E7D', '#D17752', '#BF5730']
)
const svgLabelColor = computed(() => (isCharcoal.value ? '#A99F95' : '#6F6A61'))
const svgDowColor = computed(() => (isCharcoal.value ? '#7E756C' : '#969085'))
const dowLabels = [
  { label: '一', row: 0 },
  { label: '三', row: 2 },
  { label: '五', row: 4 },
  { label: '日', row: 6 },
]

// Personal front metrics
const ps = computed(() => props.recap.personal.summary)
const billing = computed(() => props.recap.personal.billing)
const hasPersonalAmount = computed(() => hasPersonalMonetaryAmount(billing.value))
const peak = computed(() => props.recap.personal.peak_day)
const streak = computed(() => props.recap.personal.streak)
const userLabel = computed(() => getUserDisplayLabel(props.recap.identity))
const primaryName = computed(() => getCompanionDisplayName(props.cycles.primaryKey))
const totalHero = computed(() => fmtTokensHero(ps.value.total_tokens))
const dateSpan = computed(() => fmtDateSpan(ps.value.first_date, ps.value.last_date, props.recap.year))
const streakSpan = computed(() => fmtShortDateSpan(streak.value.start_date, streak.value.end_date))
const rankView = computed(() => formatRankDisplay(props.recap.personal.rank, props.showExactRank))

const stampValFront = computed(() =>
  props.showAmount && billing.value.actual_paid > 0
    ? fmtUsd(billing.value.actual_paid)
    : totalHero.value
)
const postmarkMid = computed(() => (peak.value ? fmtFullDateDot(peak.value.date) : `AETHER ${props.recap.year}`))
const postmarkBot = computed(() => (peak.value ? `PEAK ${fmtInt(peak.value.requests)}` : 'ANNUAL ARCHIVE'))

const nightCompanionText = computed(() => {
  const companions = props.recap.personal.highlights.late_night_companions
  const hourStr = fmtLatestLateNightHour(props.recap.personal.highlights.latest_late_night_hour)
  if (!hourStr || companions === null || companions <= 0) return ''
  return `${hourStr} 全司还有 ${fmtInt(companions)} 盏灯与你同亮`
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

// Heatmap hover tooltip
const hoveredCell = ref<HeatmapCell | null>(null)
const tooltipPos = ref({ left: 0, top: 0 })

function handleDotHover(cell: HeatmapCell) {
  if (props.preview || cell.isPadding) return
  hoveredCell.value = cell
  const panel = hmPanelRef.value
  const wrap = svgWrapRef.value
  if (!panel || !wrap) return
  const cx = heatmap.value.startX + cell.col * heatmap.value.pitch
  const cy = heatmap.value.startY + cell.row * heatmap.value.pitch
  const rawLeft = wrap.offsetLeft + cx
  tooltipPos.value = {
    left: Math.max(120, Math.min(panel.offsetWidth - 120, rawLeft)),
    top: wrap.offsetTop + cy - 10,
  }
}

// Shared washi note between side-by-side figurines without mutating poses arrays
const sharedNoteOverride = ref<string | null>(null)

function handleFigurineCycle(pose: FigurinePose) {
  sharedNoteOverride.value = pose.note
}

watch(() => props.recap, () => {
  sharedNoteOverride.value = null
  hoveredCell.value = null
})

// Company back metrics
const company = computed(() => props.recap.company)
const globalHero = computed(() => fmtTokensHero(company.value.total_tokens))
const companySpan = computed(() =>
  fmtShortDateSpan(company.value.first_date, company.value.last_date) || String(props.recap.year)
)
const companyZhe = computed(() => fmtDiscountZhe(company.value, 'short'))

const displayedMonthlyShares = computed(() => company.value.monthly_family_shares.slice(-6))
const companyMigrationTitle = computed(() => {
  const rows = displayedMonthlyShares.value
  if (rows.length >= 2) {
    return `全司 ${Number(rows[0].ym.slice(5, 7))} → ${Number(rows[rows.length - 1].ym.slice(5, 7))} 月主力份额迁徙`
  }
  return '全司月度主力份额迁徙'
})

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

const familyCards = computed(() => {
  const order: RecapFamily[] = ['GPT', 'DeepSeek', 'Claude', 'Gemini']
  const byName = new Map(company.value.family_totals.map(item => [item.family, item]))
  return order.map((family) => {
    const stat = byName.get(family)
    return {
      family,
      avatar: FAMILY_IDLE_AVATARS[family],
      shareText: fmtSharePct(stat?.share_pct ?? 0),
      tokenText: fmtTokensHero(stat?.tokens ?? 0),
      reqText: fmtFamilyReqsCompact(stat?.requests ?? 0),
    }
  })
})
</script>
