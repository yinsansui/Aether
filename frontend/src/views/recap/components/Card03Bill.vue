<template>
  <article class="postcard pc-bill">
    <div class="paper-grain" />

    <PostcardStamp
      :value="stampVal"
      :year="recap.year"
      variant="portrait"
      :portrait-src="cycles.primaryIdle"
      paper-fill="#FFFDF8"
      border-ink="#3D7356"
      portrait-bg="#EDF5F0"
      postmark-ink="#547864"
      postmark-top="AETHER"
      :postmark-mid="postmarkMid"
      :postmark-bot="postmarkBot"
    />

    <div class="pc-inner">
      <div class="pc-eyebrow">
        <span>NO. 03 / 06</span>
        <span>·</span>
        <span>OFFICIAL PRICE VS AETHER</span>
      </div>
      <h2 class="pc-title pc-title-bill">
        透明算力账单 · 官网直连 vs Aether
      </h2>

      <!-- Upper Zone: Compact Total Bill -->
      <div class="bill-compare-card">
        <div class="bc-top-inline">
          <div class="bc-label">
            官网直连官方价 <span class="bc-tag">含官网缓存价</span>
          </div>
          <div class="bc-val num">
            {{ fmtUsd(billing.official_with_cache) }}
          </div>
        </div>
        <div class="bc-bar-official" />
        <div class="bc-bar-aether-track">
          <div class="bc-bar-paid">
            <span class="p-k">Aether 实付</span>
            <span class="p-v num">{{ fmtUsd(billing.actual_paid) }}</span>
          </div>
          <div class="bc-bar-saved">
            <span class="bc-saved-main">
              <template v-if="billing.net_saved > 0">
                净省 <strong class="num">{{ fmtUsd(billing.net_saved) }}</strong>
              </template>
              <template v-else>
                按真实用量透明结算
              </template>
            </span>
            <span
              v-if="discountBadge"
              class="bc-discount-badge"
            >{{ discountBadge }}</span>
          </div>
        </div>
      </div>

      <!-- Lower Zone: Adaptive Per-Model Breakdown -->
      <div
        v-if="modelBill.top.length > 0"
        class="model-bills-card"
      >
        <div class="mb-hdr">
          <span>
            分具体模型消费明细（Top {{ modelBill.top.length }}{{ modelBill.others.length > 0 ? ` + 其他 ${modelBill.others.length} 个` : '' }}）
          </span>
          <span class="mb-hdr-r">实付 / 官网直连价</span>
        </div>

        <div
          v-for="item in modelBill.top"
          :key="item.model"
          class="mb-row"
        >
          <span
            class="mb-name"
            :title="item.model"
          >
            <i
              class="mb-dot"
              :style="{ background: item.color }"
            />
            {{ item.model }}
          </span>
          <div class="mb-bar-track">
            <div
              class="mb-bar-fill"
              :style="{ width: `${item.barPct.toFixed(1)}%`, background: item.color }"
            />
          </div>
          <span class="mb-amounts num">
            <span class="mb-paid">{{ fmtUsd(item.actual_paid) }}</span>
            <span class="mb-off">官网价 {{ fmtUsd(Math.round(item.official_price), 0) }}</span>
          </span>
        </div>

        <button
          v-if="modelBill.others.length > 0"
          class="mb-row mb-others-row"
          type="button"
          @click.stop="openPopover"
        >
          <span class="mb-name">
            <i
              class="mb-dot"
              style="background: #769484"
            />
            其他 {{ modelBill.others.length }} 个模型
            <span class="mb-more-chip">▸ 查看全部</span>
          </span>
          <div class="mb-bar-track">
            <div
              class="mb-bar-fill"
              :style="{ width: `${modelBill.othersBarPct.toFixed(1)}%`, background: '#8AA496' }"
            />
          </div>
          <span class="mb-amounts num">
            <span class="mb-paid">{{ fmtUsd(modelBill.othersPaid) }}</span>
            <span class="mb-off">官网价 {{ fmtUsd(Math.round(modelBill.othersOfficial), 0) }}</span>
          </span>
        </button>
      </div>

      <div class="bill-nocache-footnote">
        {{ cacheHitPct }}% Prompt Cache 命中（{{ cacheReadShort }} 复用）
        <template v-if="billing.official_no_cache > 0">
          · 若无缓存按官方原价更是高达 <strong>{{ fmtUsd(billing.official_no_cache) }}</strong>
        </template>
      </div>
    </div>

    <!-- Card-Internal Popover for Remaining Models -->
    <div
      v-if="popoverOpen && modelBill.others.length > 0"
      class="others-popover-backdrop"
      @click.self="popoverOpen = false"
    >
      <div
        class="others-popover"
        role="dialog"
        aria-label="其他模型消费明细"
      >
        <div class="op-head">
          <div>
            <span class="op-title">其余 {{ modelBill.others.length }} 个模型消费明细</span>
            <span class="op-sub">
              实付 {{ fmtUsd(modelBill.othersPaid) }} · 官网价 {{ fmtUsd(Math.round(modelBill.othersOfficial), 0) }}
            </span>
          </div>
          <button
            class="op-close"
            type="button"
            aria-label="关闭"
            @click="popoverOpen = false"
          >
            ×
          </button>
        </div>
        <div
          ref="opListRef"
          class="op-list"
          @scroll="updateOthersScrollHint"
        >
          <div
            v-for="item in modelBill.others"
            :key="item.model"
            class="op-row"
          >
            <span
              class="op-m"
              :title="item.model"
            >{{ item.model }}</span>
            <span class="op-r">{{ fmtInt(item.requests) }} 次</span>
            <span class="op-c">
              {{ fmtUsd(item.actual_paid) }}
              <span>官网价 {{ fmtUsd(item.official_price) }}</span>
            </span>
          </div>
        </div>
        <div
          v-if="hasMoreOthers"
          class="op-scroll-hint"
        >
          向下滚动查看更多模型 · 共 {{ modelBill.others.length }} 个
        </div>
      </div>
    </div>

    <CornerFigurine
      :poses="cycles.c3Ds"
      alt="DeepSeek 伙伴"
      :height-px="110"
      :wrap-style="{ right: 'calc(34px * var(--card-scale, 1))', bottom: 'calc(20px * var(--card-scale, 1))' }"
      :note-style="{ top: 'calc(-25px * var(--card-scale, 1))', right: 'calc(2px * var(--card-scale, 1))', '--rot': '-2.5deg', transform: 'rotate(-2.5deg)', '--tape-color': 'rgba(88, 152, 118, 0.45)' }"
    />
  </article>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { AnnualRecapResponse } from '@/api/recap'
import type { RecapFigurineCycles } from '../recapAssets'
import {
  buildModelBillDisplay,
  fmtCacheHitPct,
  fmtDiscountZhe,
  fmtFullDateDot,
  fmtInt,
  fmtTokensHero,
  fmtTokensShort,
  fmtUsd,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'
import CornerFigurine from './CornerFigurine.vue'

const props = defineProps<{
  recap: AnnualRecapResponse
  cycles: RecapFigurineCycles
}>()

const popoverOpen = ref(false)
const opListRef = ref<HTMLElement | null>(null)
const hasMoreOthers = ref(false)

function updateOthersScrollHint() {
  const el = opListRef.value
  hasMoreOthers.value = Boolean(el && el.scrollHeight - el.scrollTop - el.clientHeight > 2)
}

const billing = computed(() => props.recap.personal.billing)
const ps = computed(() => props.recap.personal.summary)
const peak = computed(() => props.recap.personal.peak_day)

const stampVal = computed(() => {
  const paid = billing.value.actual_paid
  if (paid > 0) {
    return paid >= 1000 ? fmtUsd(Math.round(paid), 0) : fmtUsd(paid)
  }
  return fmtTokensHero(ps.value.total_tokens)
})
const postmarkMid = computed(() => (peak.value ? fmtFullDateDot(peak.value.date) : `AETHER ${props.recap.year}`))
const postmarkBot = computed(() => (peak.value ? `PEAK ${fmtInt(peak.value.requests)}` : 'ANNUAL ARCHIVE'))

const discountBadge = computed(() => fmtDiscountZhe(billing.value, 'full'))
const modelBill = computed(() => buildModelBillDisplay(billing.value.model_bills))
const cacheHitPct = computed(() => fmtCacheHitPct(ps.value.cache_hit_rate))
const cacheReadShort = computed(() => fmtTokensShort(ps.value.cache_read_tokens))

watch(() => props.recap, () => {
  popoverOpen.value = false
  hasMoreOthers.value = false
})

function openPopover() {
  popoverOpen.value = true
  void nextTick(updateOthersScrollHint)
}

function handleKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && popoverOpen.value) {
    popoverOpen.value = false
  }
}

onMounted(() => {
  window.addEventListener('keydown', handleKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
})
</script>
