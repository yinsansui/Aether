<template>
  <article class="postcard pc-cover">
    <div class="paper-grain" />
    <svg
      class="cover-arc-bg"
      viewBox="0 0 900 540"
      preserveAspectRatio="none"
      fill="none"
    >
      <path
        d="M-40 448 Q 275 292 590 366 T 940 190"
        stroke="rgba(91,130,179,0.16)"
        stroke-width="1.35"
        stroke-dasharray="4 6"
      />
      <circle
        cx="755"
        cy="425"
        r="185"
        fill="rgba(182,208,238,0.17)"
      />
      <circle
        cx="110"
        cy="68"
        r="112"
        fill="rgba(218,232,248,0.22)"
      />
    </svg>

    <PostcardStamp
      :value="totalHero"
      :year="recap.year"
      variant="portrait"
      :portrait-src="cycles.primaryIdle"
      paper-fill="#FFFFFF"
      border-ink="#456A96"
      portrait-bg="#EDF4FC"
      postmark-ink="#4A6E98"
      postmark-top="ABC · AETHER"
      :postmark-mid="postmarkMid"
      :postmark-bot="postmarkBot"
    />

    <div class="pc-inner">
      <div class="pc-eyebrow">
        <span>NO. 01 / 06</span>
        <span>·</span>
        <span>ABC · AETHER {{ recap.year }}</span>
      </div>

      <div class="cover-main">
        <h1 class="cover-title">
          {{ recap.year }} · 与 Aether 一起
        </h1>
        <p class="cover-subtitle">
          {{ userLabel }}，在 ABC，与 Aether 并肩走过的这一年 · <strong>{{ dateSpan }}</strong><br>
          <strong>{{ ps.active_days }} 天</strong>活跃 ·
          <strong>{{ fmtInt(ps.total_requests) }}</strong> 次对话 ·
          <strong>{{ totalHero }} Token</strong>
        </p>

        <div class="cover-divider" />

        <div class="cover-ledger">
          <div class="ledger-item">
            <div class="lbl">
              ACTIVE SPAN
            </div>
            <div class="val">
              {{ ps.active_days }} 天
            </div>
            <div class="sub">
              {{ spanDays > 0 ? `跨 ${spanDays} 个自然日` : `${recap.year} 年度轨迹` }}
            </div>
          </div>

          <div class="ledger-item">
            <div class="lbl">
              DIALOGUES
            </div>
            <div class="val">
              {{ fmtInt(ps.total_requests) }}
            </div>
            <div class="sub">
              {{ peak ? `峰值 ${fmtInt(peak.requests)} 次/日` : `成功 ${fmtInt(ps.success_requests)} 次` }}
            </div>
          </div>

          <div
            v-if="rankView.hasUsers"
            class="ledger-item"
          >
            <div class="lbl">
              ABC RANK
            </div>
            <div class="val">
              {{ rankView.primary }}
            </div>
            <div class="sub">
              {{ rankView.showingExact ? `超越 ${rankView.percentileText}% ABC 伙伴` : `共 ${fmtInt(recap.personal.rank.total_users)} 位 ABC 伙伴` }}
            </div>
          </div>
        </div>
      </div>
    </div>

    <CornerFigurine
      :poses="cycles.c1Primary"
      :alt="`${primaryName} 伙伴`"
      :height-px="124"
      :wrap-style="{ right: 'calc(46px * var(--card-scale, 1))', bottom: 'calc(24px * var(--card-scale, 1))' }"
      :note-style="{ top: 'calc(-26px * var(--card-scale, 1))', left: 'calc(-34px * var(--card-scale, 1))', '--rot': '-3deg', transform: 'rotate(-3deg)', '--tape-color': 'rgba(114, 154, 202, 0.48)' }"
    />
  </article>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { AnnualRecapResponse } from '@/api/recap'
import type { RecapFigurineCycles } from '../recapAssets'
import {
  calcCalendarSpanDays,
  fmtDateSpan,
  fmtFullDateDot,
  fmtInt,
  fmtTokensHero,
  formatRankDisplay,
  getCompanionDisplayName,
  getUserDisplayLabel,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = defineProps<{
  recap: AnnualRecapResponse
  cycles: RecapFigurineCycles
}>()

const ps = computed(() => props.recap.personal.summary)
const peak = computed(() => props.recap.personal.peak_day)
const userLabel = computed(() => getUserDisplayLabel(props.recap.identity))
const totalHero = computed(() => fmtTokensHero(ps.value.total_tokens))
const dateSpan = computed(() => fmtDateSpan(ps.value.first_date, ps.value.last_date, props.recap.year))
const spanDays = computed(() => calcCalendarSpanDays(ps.value.first_date, ps.value.last_date))
const rankView = computed(() => formatRankDisplay(props.recap.personal.rank, true))
const primaryName = computed(() => getCompanionDisplayName(props.cycles.primaryKey))
const postmarkMid = computed(() => (peak.value ? fmtFullDateDot(peak.value.date) : `AETHER ${props.recap.year}`))
const postmarkBot = computed(() => (peak.value ? `PEAK ${fmtInt(peak.value.requests)}` : 'ANNUAL ARCHIVE'))
</script>
