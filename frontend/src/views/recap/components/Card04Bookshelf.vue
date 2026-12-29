<template>
  <article class="postcard pc-bookshelf">
    <div class="paper-grain" />

    <PostcardStamp
      :value="totalHero"
      :year="recap.year"
      variant="portrait"
      :portrait-src="cycles.primaryIdle"
      paper-fill="#FEFDFF"
      border-ink="#5F4C99"
      portrait-bg="#F1ECFA"
      postmark-ink="#6E5FA0"
      postmark-top="AETHER"
      :postmark-mid="postmarkMid"
      :postmark-bot="postmarkBot"
    />

    <div class="pc-inner">
      <div class="pc-eyebrow">
        <span>NO. 04 / 06</span>
        <span>·</span>
        <span>ANNUAL OUTPUT BOOKSHELF</span>
      </div>
      <h2 class="pc-title">
        AI 今年替你写下了
        <span
          class="num"
          style="color: #4B3985"
        >{{ outputTokensZh }}</span>
        输出 Token
      </h2>
      <p class="pc-sub">
        <template v-if="milestone.hasFullBook">
          按中文约 1.5 Token/字折算，自动为你匹配最贴切的国民名著刻度
        </template>
        <template v-else>
          按中文约 1.5 Token/字折算，约 {{ fmtInt(milestone.estimatedWords) }} 字，目前不足 1 本《小王子》
        </template>
      </p>

      <div class="bookshelf-stage">
        <div class="bookshelf-grid">
          <div
            v-for="book in pickedBooks"
            :key="book.id"
            class="book-card"
          >
            <div class="book-top">
              <svg
                class="book-icon"
                viewBox="0 0 38 46"
                fill="none"
              >
                <rect
                  x="5"
                  y="4"
                  width="29"
                  height="39"
                  rx="3.5"
                  :fill="book.spineB"
                  opacity="0.22"
                />
                <rect
                  x="2"
                  y="2"
                  width="29"
                  height="40"
                  rx="3.5"
                  :fill="book.spineA"
                />
                <path
                  d="M2 5.5A3.5 3.5 0 0 1 5.5 2H9V42H5.5A3.5 3.5 0 0 1 2 38.5V5.5Z"
                  :fill="book.spineB"
                />
                <rect
                  x="13"
                  y="10"
                  width="13"
                  height="2.6"
                  rx="1.3"
                  :fill="book.band"
                />
                <rect
                  x="13"
                  y="15.5"
                  width="9"
                  height="2"
                  rx="1"
                  :fill="book.band"
                  opacity="0.72"
                />
                <rect
                  x="13"
                  y="33"
                  width="13"
                  height="1.6"
                  rx="0.8"
                  :fill="book.band"
                  opacity="0.55"
                />
                <path
                  d="M31 6H33.5A1.5 1.5 0 0 1 35 7.5V39.5A1.5 1.5 0 0 1 33.5 41H31V6Z"
                  fill="#FAF6EE"
                  :stroke="book.spineB"
                  stroke-opacity="0.25"
                  stroke-width="0.8"
                />
              </svg>
              <span class="book-tier-tag">{{ book.tier }}</span>
            </div>

            <div class="book-count num">
              {{ formatBookCountLabel(book) }}<span class="unit">{{ book.unit }}</span>
            </div>
            <div class="book-name">
              {{ book.shortTitle }}
            </div>
            <div class="book-words">
              {{ book.wordsLabel }}
            </div>
          </div>
        </div>
        <div class="shelf-ledge" />
      </div>

      <div
        v-if="showSubStrip"
        class="shelf-sub-strip"
      >
        <div
          v-if="maxContextDesc && highlights.max_context"
          class="shelf-sub-left"
        >
          近期抽样最长单次上下文：<strong class="num">{{ fmtInt(highlights.max_context) }} Token</strong>
          → <strong>{{ maxContextDesc }}</strong>
        </div>
        <div
          v-if="showDeepThinking"
          class="shelf-sub-right"
        >
          近期已标注 <strong>{{ fmtInt(highlights.deep_thinking_samples) }}</strong> 次对话中，<strong>{{ deepThinkingPctText }}%</strong> 开启深度思考
        </div>
      </div>
    </div>

    <CornerFigurine
      :poses="cycles.c4Primary"
      :alt="`${primaryName} 伙伴`"
      :height-px="120"
      :wrap-style="{ right: 'calc(36px * var(--card-scale, 1))', bottom: 'calc(22px * var(--card-scale, 1))' }"
      :note-style="{ top: 'calc(-26px * var(--card-scale, 1))', right: 'calc(2px * var(--card-scale, 1))', '--rot': '-2deg', transform: 'rotate(-2deg)', '--tape-color': 'rgba(138, 118, 194, 0.45)' }"
    />
  </article>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { AnnualRecapResponse } from '@/api/recap'
import type { RecapFigurineCycles } from '../recapAssets'
import {
  describeMaxContext,
  fmtFullDateDot,
  fmtInt,
  fmtOutputTokensZh,
  fmtTokensHero,
  formatBookCountLabel,
  getCompanionDisplayName,
  pickClassicsForOutput,
  summarizeOutputBookMilestone,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = defineProps<{
  recap: AnnualRecapResponse
  cycles: RecapFigurineCycles
}>()

const ps = computed(() => props.recap.personal.summary)
const peak = computed(() => props.recap.personal.peak_day)
const highlights = computed(() => props.recap.personal.highlights)

const totalHero = computed(() => fmtTokensHero(ps.value.total_tokens))
const outputTokensZh = computed(() => fmtOutputTokensZh(ps.value.output_tokens))
const pickedBooks = computed(() => pickClassicsForOutput(ps.value.output_tokens))
const milestone = computed(() => summarizeOutputBookMilestone(ps.value.output_tokens))
const maxContextDesc = computed(() => describeMaxContext(highlights.value.max_context))

const showDeepThinking = computed(() =>
  highlights.value.deep_thinking_pct !== null
  && Number.isFinite(highlights.value.deep_thinking_pct)
  && highlights.value.deep_thinking_samples > 0
)

const deepThinkingPctText = computed(() =>
  showDeepThinking.value ? Number(highlights.value.deep_thinking_pct).toFixed(1) : '0.0'
)

const showSubStrip = computed(() => Boolean(maxContextDesc.value) || showDeepThinking.value)
const primaryName = computed(() => getCompanionDisplayName(props.cycles.primaryKey))
const postmarkMid = computed(() => (peak.value ? fmtFullDateDot(peak.value.date) : `AETHER ${props.recap.year}`))
const postmarkBot = computed(() => (peak.value ? `PEAK ${fmtInt(peak.value.requests)}` : 'ANNUAL ARCHIVE'))
</script>
