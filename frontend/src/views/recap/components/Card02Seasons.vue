<template>
  <article class="postcard pc-seasons">
    <div class="paper-grain" />

    <PostcardStamp
      :value="totalHero"
      :year="recap.year"
      variant="portrait"
      :portrait-src="cycles.primaryIdle"
      paper-fill="#FFFDFA"
      border-ink="#9B6536"
      portrait-bg="#FAF1E4"
      postmark-ink="#786B5D"
      postmark-top="AETHER"
      :postmark-mid="postmarkMid"
      :postmark-bot="postmarkBot"
    />

    <div class="pc-inner">
      <div class="pc-eyebrow">
        <span>NO. 02 / 06</span>
        <span>·</span>
        <span>SEASONS OF MODELS</span>
      </div>
      <h2 class="pc-title">
        模型四季流转
      </h2>
      <p class="pc-sub">
        {{ seasonSubtitle }}
      </p>

      <div class="seasons-flow-wrap">
        <!-- 9-12 active months: Q1-Q4 quarterly aggregated cards with embedded monthly micro-tracks -->
        <div
          v-if="seasonDisplay.mode === 'quarterly'"
          class="seasons-grid is-quarterly"
          :class="{ 'show-arrows': seasonDisplay.quarters.length >= 2 }"
          :style="quarterlyGridStyle"
        >
          <div
            v-for="q in seasonDisplay.quarters"
            :key="q.quarterTag"
            class="season-col is-quarter"
            :class="{ 'is-peak': q.isPeakQuarter }"
          >
            <div class="season-head">
              <span class="season-q-title">
                <span class="season-q-tag">{{ q.quarterTag }}</span>
                <span class="season-q-range">{{ q.rangeLabel }}</span>
              </span>
              <span class="season-reqs num">{{ fmtInt(q.totalRequests) }} 次</span>
            </div>

            <div class="q-tracks">
              <div
                v-for="track in q.months"
                :key="track.ym"
                class="q-track-row"
                :title="track.tooltipText"
              >
                <span class="q-track-mo num">{{ track.monthLabel }}</span>
                <div class="q-track-bar">
                  <div
                    v-if="track.familyReqs.DeepSeek > 0"
                    class="cap-seg cap-ds"
                    :style="{ width: `${segWidth(track.familyReqs.DeepSeek, track.totalRequests, 5)}%` }"
                  />
                  <div
                    v-if="track.familyReqs.GPT > 0"
                    class="cap-seg cap-gpt"
                    :style="{ width: `${segWidth(track.familyReqs.GPT, track.totalRequests, 5)}%` }"
                  />
                  <div
                    v-if="track.familyReqs.Claude > 0"
                    class="cap-seg cap-claude"
                    :style="{ width: `${segWidth(track.familyReqs.Claude, track.totalRequests, 3)}%` }"
                  />
                  <div
                    v-if="track.familyReqs.Gemini > 0"
                    class="cap-seg cap-gemini"
                    :style="{ width: `${segWidth(track.familyReqs.Gemini, track.totalRequests, 2.5)}%` }"
                  />
                </div>
                <span class="q-track-model">{{ track.leadModelShort }}</span>
              </div>
            </div>

            <div
              class="season-lead"
              :title="q.leadModel ?? '其他模型'"
            >
              {{ q.leadModel ?? '其他模型' }}
            </div>
            <div
              class="season-note is-clamp-2"
              :title="q.note"
            >
              {{ q.note }}
            </div>
            <span
              class="season-badge"
              :class="q.badgeClass"
            >{{ q.badge }}</span>
          </div>
        </div>

        <!-- 5-8 active months: two-row per-month cards (3 cols for 5-6m, 4 cols for 7-8m, centered odd row) -->
        <div
          v-else-if="seasonDisplay.mode === 'two-row'"
          class="seasons-grid is-two-row"
          :class="`cols-${seasonDisplay.twoRowCols}`"
        >
          <div
            v-for="col in seasonDisplay.columns"
            :key="col.ym"
            class="season-col is-mid"
            :class="{ 'is-peak': col.isPeakMonth }"
          >
            <div class="season-head">
              <span class="season-mo">{{ col.monthLabel }}</span>
              <span class="season-reqs num">{{ fmtInt(col.totalRequests) }} 次</span>
            </div>

            <div
              class="capsule-bar"
              :title="capsuleTitle(col)"
            >
              <div
                v-if="col.familyReqs.DeepSeek > 0"
                class="cap-seg cap-ds"
                :style="{ width: `${segWidth(col.familyReqs.DeepSeek, col.totalRequests, 6)}%` }"
              />
              <div
                v-if="col.familyReqs.GPT > 0"
                class="cap-seg cap-gpt"
                :style="{ width: `${segWidth(col.familyReqs.GPT, col.totalRequests, 6)}%` }"
              />
              <div
                v-if="col.familyReqs.Claude > 0"
                class="cap-seg cap-claude"
                :style="{ width: `${segWidth(col.familyReqs.Claude, col.totalRequests, 3)}%` }"
              />
              <div
                v-if="col.familyReqs.Gemini > 0"
                class="cap-seg cap-gemini"
                :style="{ width: `${segWidth(col.familyReqs.Gemini, col.totalRequests, 2.5)}%` }"
              />
            </div>

            <div class="season-lead-row">
              <div
                class="season-lead"
                :title="col.leadModel ?? '其他模型'"
              >
                {{ col.leadModel ?? '其他模型' }}
              </div>
              <span
                class="season-badge"
                :class="col.badgeClass"
              >{{ col.badge }}</span>
            </div>

            <div
              class="season-note is-clamp-1"
              :title="col.note"
            >
              {{ col.note }}
            </div>
          </div>
        </div>

        <!-- 1-4 active months: classic spacious single-row cards with transition arrows -->
        <div
          v-else
          class="seasons-grid"
          :class="{ 'show-arrows': showSingleRowArrows }"
          :style="singleRowGridStyle"
        >
          <div
            v-for="col in seasonDisplay.columns"
            :key="col.ym"
            class="season-col"
            :class="{ 'is-peak': col.isPeakMonth }"
          >
            <div class="season-head">
              <span class="season-mo">{{ col.monthLabel }}</span>
              <span class="season-reqs num">{{ fmtInt(col.totalRequests) }} 次</span>
            </div>

            <div
              class="capsule-bar"
              :title="capsuleTitle(col)"
            >
              <div
                v-if="col.familyReqs.DeepSeek > 0"
                class="cap-seg cap-ds"
                :style="{ width: `${segWidth(col.familyReqs.DeepSeek, col.totalRequests, 6)}%` }"
              />
              <div
                v-if="col.familyReqs.GPT > 0"
                class="cap-seg cap-gpt"
                :style="{ width: `${segWidth(col.familyReqs.GPT, col.totalRequests, 6)}%` }"
              />
              <div
                v-if="col.familyReqs.Claude > 0"
                class="cap-seg cap-claude"
                :style="{ width: `${segWidth(col.familyReqs.Claude, col.totalRequests, 3)}%` }"
              />
              <div
                v-if="col.familyReqs.Gemini > 0"
                class="cap-seg cap-gemini"
                :style="{ width: `${segWidth(col.familyReqs.Gemini, col.totalRequests, 2.5)}%` }"
              />
            </div>

            <div
              class="season-lead"
              :title="col.leadModel ?? '其他模型'"
            >
              {{ col.leadModel ?? '其他模型' }}
            </div>
            <div class="season-note">
              {{ col.note }}
            </div>
            <span
              class="season-badge"
              :class="col.badgeClass"
            >{{ col.badge }}</span>
          </div>
        </div>
      </div>

      <div class="seasons-bottom-legend">
        <div class="seasons-legend">
          <span class="legend-dot"><i style="background: #4B8FB0" />DeepSeek</span>
          <span class="legend-dot"><i style="background: #DF9158" />GPT</span>
          <span class="legend-dot"><i style="background: #C87B68" />Claude</span>
          <span class="legend-dot"><i style="background: #8288C8" />Gemini</span>
        </div>
        <div class="seasons-subhint">
          点击角落小伙伴 · 切换专属动作与手写便签
        </div>
      </div>
    </div>

    <CornerFigurine
      :poses="cycles.c2Ds"
      alt="DeepSeek 伙伴"
      :height-px="112"
      :show-dots="true"
      :wrap-style="{ left: 'calc(42px * var(--card-scale, 1))', bottom: 'calc(16px * var(--card-scale, 1))' }"
      :note-style="{ top: 'calc(-22px * var(--card-scale, 1))', left: 'calc(68px * var(--card-scale, 1))', '--rot': '2.5deg', transform: 'rotate(2.5deg)', '--tape-color': 'rgba(75, 143, 176, 0.45)' }"
    />

    <CornerFigurine
      :poses="cycles.c2Gpt"
      alt="GPT 伙伴"
      :height-px="118"
      :wrap-style="{ right: 'calc(44px * var(--card-scale, 1))', bottom: 'calc(18px * var(--card-scale, 1))' }"
      :note-style="{ top: 'calc(-24px * var(--card-scale, 1))', right: 'calc(54px * var(--card-scale, 1))', '--rot': '-2.5deg', transform: 'rotate(-2.5deg)', '--tape-color': 'rgba(223, 145, 88, 0.48)' }"
    />
  </article>
</template>

<script setup lang="ts">
import { computed, type CSSProperties } from 'vue'
import type { AnnualRecapResponse } from '@/api/recap'
import type { RecapFigurineCycles } from '../recapAssets'
import {
  buildSeasonDisplayModel,
  fmtFullDateDot,
  fmtInt,
  fmtShortDateDot,
  fmtTokensHero,
  type SeasonColumn,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = defineProps<{
  recap: AnnualRecapResponse
  cycles: RecapFigurineCycles
}>()

const peak = computed(() => props.recap.personal.peak_day)
const totalHero = computed(() => fmtTokensHero(props.recap.personal.summary.total_tokens))
const postmarkMid = computed(() => (peak.value ? fmtFullDateDot(peak.value.date) : `AETHER ${props.recap.year}`))
const postmarkBot = computed(() => (peak.value ? `PEAK ${fmtInt(peak.value.requests)}` : 'ANNUAL ARCHIVE'))

const seasonDisplay = computed(() =>
  buildSeasonDisplayModel(props.recap.personal.monthly_models, peak.value)
)

const showSingleRowArrows = computed(() =>
  seasonDisplay.value.columns.length >= 2 && seasonDisplay.value.columns.length <= 4
)

const singleRowGridStyle = computed<CSSProperties>(() => {
  const count = seasonDisplay.value.columns.length
  if (count <= 1) {
    return {
      gridTemplateColumns: 'minmax(240px, 360px)',
      justifyContent: 'center',
    }
  }
  return { gridTemplateColumns: `repeat(${count}, 1fr)` }
})

const quarterlyGridStyle = computed<CSSProperties>(() => {
  const count = Math.max(1, seasonDisplay.value.quarters.length)
  return { gridTemplateColumns: `repeat(${count}, 1fr)` }
})

const seasonSubtitle = computed(() => {
  const cols = seasonDisplay.value.columns
  if (cols.length === 0) return '各月主力模型切换轨迹与调用节奏'
  const first = cols[0]
  const last = cols[cols.length - 1]
  const firstMonth = first.monthNum || Number(first.ym.slice(5, 7))
  const parts: string[] = [
    first.leadModel
      ? `${firstMonth} 月 ${first.leadModel} 轻快起步`
      : `${firstMonth} 月开启多元探索`,
  ]
  if (peak.value) {
    parts.push(`${fmtShortDateDot(peak.value.date)} 巅峰日 ${fmtInt(peak.value.requests)} 次`)
  }
  if (cols.length > 1) {
    const lastMonth = last.monthNum || Number(last.ym.slice(5, 7))
    parts.push(
      last.leadModel
        ? `${lastMonth} 月主力流转至 ${last.leadModel}`
        : `${lastMonth} 月持续多元探索`
    )
  }
  return parts.join(' → ')
})

function segWidth(part: number, total: number, minPct: number): string {
  if (total <= 0 || part <= 0) return '0'
  return Math.max(minPct, (part / total) * 100).toFixed(1)
}

function capsuleTitle(col: SeasonColumn): string {
  const parts: string[] = []
  if (col.familyReqs.DeepSeek > 0) parts.push(`DeepSeek ${fmtInt(col.familyReqs.DeepSeek)}`)
  if (col.familyReqs.GPT > 0) parts.push(`GPT ${fmtInt(col.familyReqs.GPT)}`)
  if (col.familyReqs.Claude > 0) parts.push(`Claude ${fmtInt(col.familyReqs.Claude)}`)
  if (col.familyReqs.Gemini > 0) parts.push(`Gemini ${fmtInt(col.familyReqs.Gemini)}`)
  return parts.length > 0 ? parts.join(' · ') : `其他模型 ${fmtInt(col.totalRequests)} 次`
}
</script>
