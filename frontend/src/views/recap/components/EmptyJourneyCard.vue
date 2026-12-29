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
      :value="String(recap.year)"
      :year="recap.year"
      variant="portrait"
      :portrait-src="primaryIdle"
      paper-fill="#FFFFFF"
      border-ink="#456A96"
      portrait-bg="#EDF4FC"
      postmark-ink="#4A6E98"
      postmark-top="ABC · AETHER"
      :postmark-mid="`${recap.year} START`"
      postmark-bot="NEW JOURNEY"
    />

    <div class="pc-inner">
      <div class="pc-eyebrow">
        <span>ABC · AETHER {{ recap.year }}</span>
        <span>·</span>
        <span>DEPARTURE POSTCARD</span>
      </div>

      <div class="cover-main empty-cover-main">
        <h1 class="cover-title empty-cover-title">
          {{ userLabel }}，欢迎启程
        </h1>
        <p class="cover-subtitle">
          你在 <strong>{{ recap.year }} 年</strong> 尚未在 Aether 留下个人调用记录。<br>
          不过 ABC 的 <strong>{{ fmtInt(recap.company.active_users) }} 位伙伴</strong> 已共同完成
          <strong>{{ fmtReqsWan(recap.company.total_requests) }}</strong> 探索——你可以先翻看 ABC 年度概览与岁末致谢，明年这里会写满你的故事。
        </p>

        <div class="empty-actions-row">
          <button
            class="empty-action-btn primary"
            type="button"
            @click="emit('viewCompany')"
          >
            查看 ABC 年度总览
          </button>
          <button
            class="empty-action-btn"
            type="button"
            @click="emit('viewGratitude')"
          >
            收下岁末致谢明信片
          </button>
        </div>
      </div>
    </div>

    <CornerFigurine
      :poses="poses"
      alt="Aether 伙伴"
      :height-px="120"
      :wrap-style="{ right: 'calc(48px * var(--card-scale, 1))', bottom: 'calc(24px * var(--card-scale, 1))' }"
      :note-style="{ top: 'calc(-26px * var(--card-scale, 1))', left: 'calc(-34px * var(--card-scale, 1))', '--rot': '-3deg', transform: 'rotate(-3deg)', '--tape-color': 'rgba(114, 154, 202, 0.48)' }"
    />
  </article>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { AnnualRecapResponse } from '@/api/recap'
import { COMPANION_SPRITES, type FigurinePose } from '../recapAssets'
import { fmtInt, fmtReqsWan, getUserDisplayLabel } from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = defineProps<{
  recap: AnnualRecapResponse
}>()

const emit = defineEmits<{
  (e: 'viewCompany'): void
  (e: 'viewGratitude'): void
}>()

const userLabel = computed(() => getUserDisplayLabel(props.recap.identity))
const primaryIdle = COMPANION_SPRITES['gpt-astra'].idle

const poses: FigurinePose[] = [
  { src: COMPANION_SPRITES['gpt-astra'].idle, note: '新旅程即将开始' },
  { src: COMPANION_SPRITES['gpt-astra'].happy, note: '随时等你来对话' },
  { src: COMPANION_SPRITES['gpt-astra'].proud, note: '明年一起写满它' },
]
</script>
