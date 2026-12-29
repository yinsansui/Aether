<template>
  <div class="stamp-cluster">
    <div class="postmark-wrap">
      <svg
        width="108"
        height="72"
        viewBox="0 0 108 72"
        fill="none"
      >
        <circle
          cx="36"
          cy="36"
          r="30"
          :stroke="postmarkInk"
          stroke-width="1.25"
        />
        <circle
          cx="36"
          cy="36"
          r="23.5"
          :stroke="postmarkInk"
          stroke-width="0.8"
          stroke-dasharray="2.5 2"
        />
        <path
          d="M62 22 Q 74 17 85 22 T 106 22"
          :stroke="postmarkInk"
          stroke-width="1.05"
          stroke-linecap="round"
        />
        <path
          d="M64 31 Q 76 26 87 31 T 106 31"
          :stroke="postmarkInk"
          stroke-width="1.05"
          stroke-linecap="round"
        />
        <path
          d="M64 41 Q 76 36 87 41 T 106 41"
          :stroke="postmarkInk"
          stroke-width="1.05"
          stroke-linecap="round"
        />
        <path
          d="M62 50 Q 74 45 85 50 T 106 50"
          :stroke="postmarkInk"
          stroke-width="1.05"
          stroke-linecap="round"
        />
        <text
          x="36"
          y="22.5"
          text-anchor="middle"
          :fill="postmarkInk"
          font-size="6.1"
          font-weight="700"
          font-family="Menlo, monospace"
          letter-spacing="0.6"
        >
          {{ postmarkTop }}
        </text>
        <line
          x1="12"
          y1="27.5"
          x2="60"
          y2="27.5"
          :stroke="postmarkInk"
          stroke-width="0.7"
          opacity="0.6"
        />
        <text
          x="36"
          y="38.5"
          text-anchor="middle"
          :fill="postmarkInk"
          font-size="6.8"
          font-weight="700"
          font-family="Menlo, monospace"
        >
          {{ postmarkMid }}
        </text>
        <line
          x1="12"
          y1="44.5"
          x2="60"
          y2="44.5"
          :stroke="postmarkInk"
          stroke-width="0.7"
          opacity="0.6"
        />
        <text
          x="36"
          y="54"
          text-anchor="middle"
          :fill="postmarkInk"
          font-size="5.5"
          font-weight="700"
          font-family="Menlo, monospace"
          letter-spacing="0.35"
        >
          {{ postmarkBot }}
        </text>
      </svg>
    </div>

    <div class="perf-stamp">
      <svg
        class="perf-stamp-svg"
        viewBox="0 0 78 94"
        fill="none"
      >
        <defs>
          <mask :id="maskId">
            <rect
              width="78"
              height="94"
              fill="#FFF"
            />
            <circle
              v-for="(pt, idx) in perfNotches"
              :key="idx"
              :cx="pt.cx"
              :cy="pt.cy"
              r="3"
              fill="#000"
            />
          </mask>
        </defs>
        <rect
          width="78"
          height="94"
          rx="2"
          :fill="paperFill"
          :mask="`url(#${maskId})`"
        />
        <rect
          x="7.5"
          y="7.5"
          width="63"
          height="79"
          rx="1.5"
          :stroke="borderInk"
          stroke-opacity="0.35"
          stroke-width="0.9"
          stroke-dasharray="2 1.5"
        />
      </svg>

      <div
        class="perf-stamp-inner"
        :style="{ color: borderInk }"
      >
        <div class="stamp-hdr">
          {{ stampHdr }}
        </div>

        <div
          v-if="variant === 'thanks'"
          class="stamp-corp-box"
          :style="{ background: portraitBg }"
        >
          <svg
            width="16"
            height="16"
            viewBox="0 0 24 24"
            fill="none"
          >
            <path
              d="M12 2L14.5 9.5L22 12L14.5 14.5L12 22L9.5 14.5L2 12L9.5 9.5L12 2Z"
              :fill="borderInk"
              opacity="0.82"
            />
          </svg>
          <span
            class="stamp-corp-sub"
            style="font-size: 6.8px; letter-spacing: 0.04em"
          >{{ year }}→{{ year + 1 }}</span>
        </div>

        <div
          v-else-if="variant === 'corporate'"
          class="stamp-corp-box"
          :style="{ background: portraitBg }"
        >
          <svg
            width="24"
            height="24"
            viewBox="0 0 24 24"
            fill="none"
          >
            <path
              d="M12 2L14.8 9.2L22 12L14.8 14.8L12 22L9.2 14.8L2 12L9.2 9.2L12 2Z"
              :stroke="borderInk"
              stroke-width="1.35"
              :fill="borderInk"
              fill-opacity="0.14"
            />
            <circle
              cx="12"
              cy="12"
              r="2.2"
              :fill="borderInk"
            />
          </svg>
          <span class="stamp-corp-sub">STATE OF AI</span>
        </div>

        <div
          v-else
          class="stamp-portrait"
          :style="{ background: portraitBg }"
        >
          <img
            v-if="portraitSrc"
            :src="portraitSrc"
            alt="Aether 邮票头像"
          >
        </div>

        <div class="stamp-val">
          {{ value }}
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, useId } from 'vue'

const props = withDefaults(defineProps<{
  value: string
  year: number
  variant?: 'portrait' | 'corporate' | 'thanks'
  portraitSrc?: string
  paperFill?: string
  borderInk?: string
  portraitBg?: string
  postmarkInk?: string
  postmarkTop?: string
  postmarkMid?: string
  postmarkBot?: string
}>(), {
  variant: 'portrait',
  portraitSrc: '',
  paperFill: '#FFFFFF',
  borderInk: '#50729E',
  portraitBg: '#EDF4FC',
  postmarkInk: '#4E6E96',
  postmarkTop: 'AETHER',
  postmarkMid: '2026',
  postmarkBot: 'ARCHIVE',
})

const uid = useId()
const maskId = computed(() => `recap_stamp_${uid.replace(/[^a-zA-Z0-9_-]/g, '')}`)

const perfNotches = [
  ...[9, 21, 33, 45, 57, 69].flatMap(cx => [{ cx, cy: 0 }, { cx, cy: 94 }]),
  ...[11, 23, 35, 47, 59, 71, 83].flatMap(cy => [{ cx: 0, cy }, { cx: 78, cy }]),
]

const stampHdr = computed(() => {
  if (props.variant === 'thanks') return 'AETHER'
  if (props.variant === 'corporate') return `AETHER · ${props.year}`
  return `AETHER · ${String(props.year).slice(-2)}`
})
</script>
