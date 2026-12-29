<template>
  <div
    class="recap-page"
    data-i18n-skip
    :data-theme="activeTheme"
    :data-view="viewMode"
    :data-paper="paper"
  >
    <!-- Top Glass Pill Bar -->
    <header class="top-bar-wrap">
      <nav
        class="top-bar"
        aria-label="年度回顾导航"
      >
        <div class="brand-left">
          <RouterLink
            :to="consolePath"
            class="back-console-btn"
          >
            <ArrowLeft class="h-3.5 w-3.5" />
            <span>返回控制台</span>
          </RouterLink>
          <span class="brand-mark">
            <span class="brand-dot" />
            Aether · {{ recapYear }} 年度回顾
          </span>
        </div>

        <div
          v-if="recap && recap.has_data"
          class="view-controls"
        >
          <span class="card-counter">{{ currentCardMeta.num }} / 06</span>
          <div
            class="segmented"
            role="tablist"
          >
            <button
              class="seg-btn"
              :class="{ active: viewMode === 'single' }"
              type="button"
              @click="setViewMode('single')"
            >
              单张细读
            </button>
            <button
              class="seg-btn"
              :class="{ active: viewMode === 'grid' }"
              type="button"
              @click="setViewMode('grid')"
            >
              6 卡平铺墙
            </button>
          </div>
        </div>
      </nav>
    </header>

    <main class="app-main">
      <!-- Loading State -->
      <section
        v-if="loading"
        class="recap-state-card"
      >
        <div class="pc-eyebrow justify-center">
          <span>AETHER {{ recapYear }}</span>
          <span>·</span>
          <span>PREPARING POSTCARDS</span>
        </div>
        <h2 class="recap-state-title">
          正在为你装订 {{ recapYear }} 年度明信片...
        </h2>
        <p class="recap-state-desc">
          正在汇总年度活跃轨迹、模型四季流转与透明算力账单，马上就好。
        </p>
      </section>

      <!-- Error State -->
      <section
        v-else-if="errorMessage"
        class="recap-state-card"
      >
        <div class="pc-eyebrow justify-center">
          <span>AETHER {{ recapYear }}</span>
          <span>·</span>
          <span>UNAVAILABLE</span>
        </div>
        <h2 class="recap-state-title">
          年度回顾暂时无法打开
        </h2>
        <p class="recap-state-desc">
          {{ errorMessage }}
        </p>
        <div class="recap-state-actions">
          <button
            class="empty-action-btn primary"
            type="button"
            @click="loadRecap"
          >
            重新加载
          </button>
          <RouterLink
            :to="consolePath"
            class="empty-action-btn"
            style="text-decoration: none;"
          >
            返回控制台
          </RouterLink>
        </div>
      </section>

      <!-- Empty User State (has_data === false): Gentle Departure Postcard + Company & Gratitude -->
      <section
        v-else-if="recap && !recap.has_data"
        class="single-stage"
      >
        <div
          v-if="emptySlide === 'company'"
          class="card05-topbar"
          :style="{ maxWidth: `${topbarMaxWidth}px` }"
        >
          <div class="ctrl-group">
            <div
              class="paper-toggle"
              role="group"
              aria-label="纸张皮肤"
            >
              <button
                class="paper-btn"
                :class="{ active: paper === 'cream' }"
                type="button"
                @click="paper = 'cream'"
              >
                ☀ 温暖米白纸
              </button>
              <button
                class="paper-btn"
                :class="{ active: paper === 'charcoal' }"
                type="button"
                @click="paper = 'charcoal'"
              >
                🌙 静谧炭黑纸
              </button>
            </div>

            <label
              v-if="showAmountToggle"
              class="privacy-chip"
            >
              <input
                v-model="showAmount"
                type="checkbox"
              >
              <span>显示金额</span>
            </label>
          </div>
          <div class="ctrl-group">
            <button
              class="ctrl-action"
              type="button"
              :disabled="exportingPng"
              @click="handleExportPng(true)"
            >
              {{ exportingPng ? '正在生成 PNG...' : '⬇ 导出全司概览 PNG' }}
            </button>
          </div>
        </div>

        <div class="stage-row">
          <div
            class="card-viewport"
            :style="viewportStyle"
          >
            <div
              class="card-scale-box"
              :style="scaleBoxStyle"
            >
              <div class="card-tilt-wrap">
                <EmptyJourneyCard
                  v-if="emptySlide === 'welcome'"
                  :recap="recap"
                  @view-company="emptySlide = 'company'"
                  @view-gratitude="emptySlide = 'gratitude'"
                />
                <Card05Keepsake
                  v-else-if="emptySlide === 'company' && figurineCycles"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :paper="paper"
                  :show-amount="showAmount"
                  :force-back-only="true"
                />
                <Card06Gratitude
                  v-else
                  :recap="recap"
                  @replay="emptySlide = 'welcome'"
                />
              </div>
            </div>
          </div>
        </div>

        <div
          class="pager-dock"
          role="tablist"
          aria-label="启程明信片导航"
        >
          <button
            class="pager-tab"
            :class="{ active: emptySlide === 'welcome' }"
            type="button"
            @click="emptySlide = 'welcome'"
          >
            <span class="pt-num">01</span>
            <span class="pt-lbl">启程</span>
          </button>
          <button
            class="pager-tab"
            :class="{ active: emptySlide === 'company' }"
            type="button"
            @click="emptySlide = 'company'"
          >
            <span class="pt-num">02</span>
            <span class="pt-lbl">全司概览</span>
          </button>
          <button
            class="pager-tab"
            :class="{ active: emptySlide === 'gratitude' }"
            type="button"
            @click="emptySlide = 'gratitude'"
          >
            <span class="pt-num">03</span>
            <span class="pt-lbl">致谢</span>
          </button>
        </div>
      </section>

      <!-- Full 6-Postcard Single Stage -->
      <section
        v-else-if="recap && figurineCycles && viewMode === 'single'"
        class="single-stage"
      >
        <!-- Card 05 External Control Strip -->
        <div
          v-if="activeIndex === 4"
          class="card05-topbar"
          :style="{ maxWidth: `${topbarMaxWidth}px` }"
          aria-label="纪念明信片纸张、隐私与导出控制"
        >
          <div class="ctrl-group">
            <div
              class="paper-toggle"
              role="group"
              aria-label="纸张皮肤"
            >
              <button
                class="paper-btn"
                :class="{ active: paper === 'cream' }"
                type="button"
                @click="paper = 'cream'"
              >
                ☀ 温暖米白纸
              </button>
              <button
                class="paper-btn"
                :class="{ active: paper === 'charcoal' }"
                type="button"
                @click="paper = 'charcoal'"
              >
                🌙 静谧炭黑纸
              </button>
            </div>

            <label
              v-if="showAmountToggle"
              class="privacy-chip"
            >
              <input
                v-model="showAmount"
                type="checkbox"
              >
              <span>显示金额</span>
            </label>

            <label
              v-if="canToggleExactRank"
              class="privacy-chip"
            >
              <input
                v-model="showExactRank"
                type="checkbox"
              >
              <span>显示精确名次</span>
            </label>
          </div>

          <div class="ctrl-group">
            <button
              class="ctrl-action primary"
              type="button"
              @click="card5Flipped = !card5Flipped"
            >
              {{ card5Flipped ? '🔄 翻回个人纪念版' : `🔄 翻转看全司 ${fmtInt(recap.company.active_users)} 人` }}
            </button>
            <button
              class="ctrl-action"
              type="button"
              :disabled="exportingPng"
              @click="handleExportPng(card5Flipped)"
            >
              {{ exportingPng ? '正在导出...' : '⬇ 导出高清明信片 PNG' }}
            </button>
            <button
              class="ctrl-action"
              type="button"
              @click="handleCopyCaption"
            >
              📋 复制配文
            </button>
          </div>
        </div>

        <div class="stage-row">
          <button
            class="nav-arrow"
            type="button"
            aria-label="上一张明信片"
            :disabled="activeIndex === 0"
            @click="goToCard(activeIndex - 1)"
          >
            <svg
              width="18"
              height="18"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="15 18 9 12 15 6" />
            </svg>
          </button>

          <div
            ref="viewportRef"
            class="card-viewport"
            :class="{ 'is-tilting': isTilting }"
            :style="viewportStyle"
            @mousemove="handleViewportMouseMove"
            @mouseleave="resetTilt"
          >
            <div
              class="card-scale-box"
              :style="scaleBoxStyle"
            >
              <div
                class="card-tilt-wrap"
                :class="{ entering: isEntering }"
                :style="tiltStyle"
              >
                <Card01Cover
                  v-if="activeIndex === 0"
                  :recap="recap"
                  :cycles="figurineCycles"
                />
                <Card02Seasons
                  v-else-if="activeIndex === 1"
                  :recap="recap"
                  :cycles="figurineCycles"
                />
                <Card03Bill
                  v-else-if="activeIndex === 2"
                  :recap="recap"
                  :cycles="figurineCycles"
                />
                <Card04Bookshelf
                  v-else-if="activeIndex === 3"
                  :recap="recap"
                  :cycles="figurineCycles"
                />
                <Card05Keepsake
                  v-else-if="activeIndex === 4"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :paper="paper"
                  :flipped="card5Flipped"
                  :show-amount="showAmount"
                  :show-exact-rank="showExactRank"
                />
                <Card06Gratitude
                  v-else
                  :recap="recap"
                  @replay="goToCard(0)"
                />

                <div
                  class="card-glare"
                  :style="glareStyle"
                />
              </div>
            </div>
          </div>

          <button
            class="nav-arrow"
            type="button"
            aria-label="下一张明信片"
            :disabled="activeIndex === CARD_META.length - 1"
            @click="goToCard(activeIndex + 1)"
          >
            <svg
              width="18"
              height="18"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <polyline points="9 18 15 12 9 6" />
            </svg>
          </button>
        </div>

        <!-- Bottom Pagination Dock -->
        <div
          class="pager-dock"
          role="tablist"
          aria-label="明信片页码"
        >
          <button
            v-for="meta in CARD_META"
            :key="meta.id"
            class="pager-tab"
            :class="{ active: meta.id === activeIndex }"
            type="button"
            @click="goToCard(meta.id)"
          >
            <span class="pt-num">{{ meta.num }}</span>
            <span class="pt-lbl">{{ meta.label }}</span>
          </button>
        </div>

        <div class="kb-hint">
          支持键盘 ← / → 翻页 · 点击角落小伙伴可轻跳切换便签
        </div>
      </section>

      <!-- 6-Card Symmetrical 3x2 Gallery Wall Mode -->
      <section
        v-else-if="recap && figurineCycles && viewMode === 'grid'"
        class="grid-wall-wrap"
      >
        <div class="wall-header">
          <h2 class="wall-title">
            Aether {{ recap.year }} · 全套 6 张立体明信片
          </h2>
          <span class="wall-sub">点击任意明信片，进入单张立体细读与互动</span>
        </div>

        <div
          ref="gridWallRef"
          class="grid-wall"
        >
          <div
            v-for="meta in CARD_META"
            :key="meta.id"
            class="wall-tile"
            title="点击进入立体细读"
            @click="openFromWall(meta.id)"
          >
            <div class="wall-card-slot">
              <div
                class="wall-scale-inner"
                :style="{ transform: `scale(${wallScale.toFixed(4)})` }"
              >
                <Card01Cover
                  v-if="meta.id === 0"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :preview="true"
                />
                <Card02Seasons
                  v-else-if="meta.id === 1"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :preview="true"
                />
                <Card03Bill
                  v-else-if="meta.id === 2"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :preview="true"
                />
                <Card04Bookshelf
                  v-else-if="meta.id === 3"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :preview="true"
                />
                <Card05Keepsake
                  v-else-if="meta.id === 4"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :paper="paper"
                  :force-front-only="true"
                  :show-amount="showAmount"
                  :show-exact-rank="showExactRank"
                  :preview="true"
                />
                <Card06Gratitude
                  v-else
                  :recap="recap"
                  :preview="true"
                />
              </div>
            </div>
            <div class="wall-caption">
              <span>{{ meta.fullTitle(recap.company.active_users) }}</span>
              <span class="wc-num">{{ meta.num }} / 06</span>
            </div>
          </div>
        </div>
      </section>
    </main>

    <!-- Studio Toast -->
    <div
      class="recap-toast"
      :class="{ show: toastVisible }"
      role="status"
      aria-live="polite"
    >
      {{ toastText }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type CSSProperties } from 'vue'
import { useRoute } from 'vue-router'
import axios from 'axios'
import { ArrowLeft } from 'lucide-vue-next'
import {
  getMyAnnualRecap,
  normalizeRecapQueryValue,
  type AnnualRecapResponse,
} from '@/api/recap'
import { useAuthStore } from '@/stores/auth'
import { buildRecapFigurineCycles } from './recapAssets'
import { exportKeepsakePng, type PaperSkin } from './recapExport'
import { buildShareCaption, fmtInt, hasAnyMonetaryAmount, parseRecapYear } from './recapModel'
import Card01Cover from './components/Card01Cover.vue'
import Card02Seasons from './components/Card02Seasons.vue'
import Card03Bill from './components/Card03Bill.vue'
import Card04Bookshelf from './components/Card04Bookshelf.vue'
import Card05Keepsake from './components/Card05Keepsake.vue'
import Card06Gratitude from './components/Card06Gratitude.vue'
import EmptyJourneyCard from './components/EmptyJourneyCard.vue'
import './recap.css'

const CARD_META = [
  { id: 0, num: '01', label: '封面', fullTitle: () => 'Card 01 · 封面明信片（珍珠晨白）' },
  { id: 1, num: '02', label: '四季', fullTitle: () => 'Card 02 · 模型四季卡（奶油杏）' },
  { id: 2, num: '03', label: '账单', fullTitle: () => 'Card 03 · 透明分模型账单（鼠尾草绿）' },
  { id: 3, num: '04', label: '书架', fullTitle: () => 'Card 04 · 名著书架产出刻度（柔雾薰衣草）' },
  {
    id: 4,
    num: '05',
    label: '终章',
    fullTitle: (users: number) => `Card 05 · 终章热力图 & 全司 ${fmtInt(users)} 人`,
  },
  { id: 5, num: '06', label: '致谢', fullTitle: () => 'Card 06 · 感谢这一年，辛苦了' },
] as const

const route = useRoute()
const authStore = useAuthStore()

const consolePath = computed(() => (authStore.canAccessAdmin ? '/admin/dashboard' : '/dashboard'))
const recapYear = computed(() => parseRecapYear(route.params.year))
const previewUserId = computed(() => normalizeRecapQueryValue(route.query.user_id))
const previewUsername = computed(() => normalizeRecapQueryValue(route.query.username))

const loading = ref(true)
const errorMessage = ref<string | null>(null)
const recap = ref<AnnualRecapResponse | null>(null)

const viewMode = ref<'single' | 'grid'>('single')
const activeIndex = ref(0)
const paper = ref<PaperSkin>('charcoal')
const card5Flipped = ref(false)
const showAmount = ref(true)
const showExactRank = ref(true)
const exportingPng = ref(false)
const emptySlide = ref<'welcome' | 'company' | 'gratitude'>('welcome')

const currentCardMeta = computed(() => CARD_META[activeIndex.value] ?? CARD_META[0])
const figurineCycles = computed(() => (recap.value ? buildRecapFigurineCycles(recap.value) : null))
const canToggleExactRank = computed(() => {
  const rank = recap.value?.personal.rank
  return Boolean(rank && rank.exact_rank !== null && rank.exact_rank > 0)
})
const showAmountToggle = computed(() => Boolean(recap.value && hasAnyMonetaryAmount(recap.value)))

const activeTheme = computed(() => {
  if (!recap.value) return '0'
  if (!recap.value.has_data) {
    if (emptySlide.value === 'company') return '4'
    if (emptySlide.value === 'gratitude') return '5'
    return '0'
  }
  return String(activeIndex.value)
})

// Toast helper
const toastText = ref('')
const toastVisible = ref(false)
let toastTimer: ReturnType<typeof setTimeout> | null = null

function showToast(msg: string) {
  toastText.value = msg
  toastVisible.value = true
  if (toastTimer) clearTimeout(toastTimer)
  toastTimer = setTimeout(() => {
    toastVisible.value = false
  }, 2600)
}

// Fetch annual recap data
let activeAbort: AbortController | null = null

function resolveErrorText(err: unknown): string {
  if (axios.isAxiosError(err)) {
    const status = err.response?.status
    const detail = (err.response?.data as { detail?: unknown; message?: unknown } | undefined)
    const msg = typeof detail?.detail === 'string'
      ? detail.detail
      : typeof detail?.message === 'string'
        ? detail.message
        : ''
    if (status === 400) return msg || '预览参数无效，请检查链接中的年份或用户参数。'
    if (status === 401) return msg || '当前登录状态已失效，请重新登录后再试。'
    if (status === 403) return msg || '无权查看该用户的年度回顾。'
    if (status === 404) return msg || '未找到对应的用户账号。'
    if (status === 503) return msg || '年度回顾服务暂时繁忙，请稍候片刻再重试。'
    if (msg) return msg
  }
  return '加载年度回顾数据失败，请检查网络或稍后重试。'
}

function resetRecapState() {
  if (activeAbort) {
    activeAbort.abort()
    activeAbort = null
  }
  recap.value = null
  errorMessage.value = null
  activeIndex.value = 0
  card5Flipped.value = false
  emptySlide.value = 'welcome'
  resetTilt()
}

async function loadRecap() {
  resetRecapState()

  const expectedUserId = authStore.user?.id ?? null
  const expectedRole = authStore.user?.role ?? null
  const expectedYear = recapYear.value
  const expectedPreviewUserId = previewUserId.value
  const expectedPreviewUsername = previewUsername.value

  const controller = new AbortController()
  activeAbort = controller

  const isStale = () => (
    controller.signal.aborted
    || activeAbort !== controller
    || expectedUserId !== (authStore.user?.id ?? null)
    || expectedRole !== (authStore.user?.role ?? null)
    || expectedYear !== recapYear.value
    || expectedPreviewUserId !== previewUserId.value
    || expectedPreviewUsername !== previewUsername.value
  )

  loading.value = true
  try {
    const data = await getMyAnnualRecap(expectedYear, controller.signal, {
      userId: expectedPreviewUserId,
      username: expectedPreviewUsername,
    })
    if (isStale()) return
    recap.value = data
    nextTick(() => {
      updateScales()
    })
  } catch (err) {
    if (axios.isCancel(err) || isStale()) return
    errorMessage.value = resolveErrorText(err)
  } finally {
    if (activeAbort === controller) {
      loading.value = false
    }
  }
}

watch(
  [
    () => authStore.user?.id ?? null,
    () => authStore.user?.role ?? null,
    recapYear,
    previewUserId,
    previewUsername,
  ],
  ([nextUserId]) => {
    if (!nextUserId) {
      resetRecapState()
      loading.value = false
      return
    }
    void loadRecap()
  }
)

// Responsive single-card & gallery wall scaling (transform: none at 1:1 for Retina crispness!)
const viewportRef = ref<HTMLElement | null>(null)
const gridWallRef = ref<HTMLElement | null>(null)
const singleScale = ref(1)
const wallScale = ref(0.42)
const isEntering = ref(false)
let enterTimer: ReturnType<typeof setTimeout> | null = null

function updateSingleScale() {
  if (typeof window === 'undefined') return
  const padX = window.innerWidth < 720 ? 32 : 168
  const hasTopbar = (recap.value?.has_data && activeIndex.value === 4)
    || (recap.value && !recap.value.has_data && emptySlide.value === 'company')
  const extraTop = hasTopbar ? 64 : 0
  const availW = Math.max(300, window.innerWidth - padX)
  const availH = Math.max(260, window.innerHeight - 215 - extraTop)
  singleScale.value = Math.min(1, availW / 900, availH / 540)
}

function updateGridScale() {
  const wall = gridWallRef.value
  if (!wall) return
  const slot = wall.querySelector('.wall-card-slot') as HTMLElement | null
  if (slot && slot.clientWidth > 0) {
    wallScale.value = slot.clientWidth / 900
  }
}

function updateScales() {
  updateSingleScale()
  if (viewMode.value === 'grid') {
    requestAnimationFrame(updateGridScale)
  }
}

const viewportStyle = computed<CSSProperties>(() => ({
  width: `${Math.round(900 * singleScale.value)}px`,
  height: `${Math.round(540 * singleScale.value)}px`,
}))

const scaleBoxStyle = computed<CSSProperties>(() => ({
  transform: singleScale.value >= 0.999 ? 'none' : `scale(${singleScale.value.toFixed(4)})`,
}))

const topbarMaxWidth = computed(() => Math.max(320, Math.round(900 * singleScale.value)))

// 3D Hover Micro-Tilt ONLY on Cards 01–04 during active hover; NEVER at rest or on Card 05!
const isTilting = ref(false)
const tiltTransform = ref('')
const glareX = ref('50%')
const glareY = ref('50%')

const tiltStyle = computed<CSSProperties>(() => (
  tiltTransform.value ? { transform: tiltTransform.value } : {}
))

const glareStyle = computed<CSSProperties>(() => ({
  '--gx': glareX.value,
  '--gy': glareY.value,
} as CSSProperties))

function handleViewportMouseMove(e: MouseEvent) {
  if (viewMode.value !== 'single' || activeIndex.value === 4) return
  const el = viewportRef.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return
  isTilting.value = true
  const px = (e.clientX - rect.left) / rect.width
  const py = (e.clientY - rect.top) / rect.height
  const rotY = (px - 0.5) * 7.2
  const rotX = (0.5 - py) * 5.6
  tiltTransform.value = `rotateX(${rotX.toFixed(2)}deg) rotateY(${rotY.toFixed(2)}deg)`
  glareX.value = `${(px * 100).toFixed(1)}%`
  glareY.value = `${(py * 100).toFixed(1)}%`
}

function resetTilt() {
  isTilting.value = false
  tiltTransform.value = ''
}

function triggerCardEnter() {
  isEntering.value = false
  if (enterTimer) clearTimeout(enterTimer)
  requestAnimationFrame(() => {
    isEntering.value = true
    enterTimer = setTimeout(() => {
      isEntering.value = false
    }, 340)
  })
}

function setViewMode(mode: 'single' | 'grid') {
  resetTilt()
  viewMode.value = mode
  nextTick(() => updateScales())
}

function goToCard(idx: number) {
  const next = Math.max(0, Math.min(CARD_META.length - 1, idx))
  if (next === activeIndex.value && viewMode.value === 'single') return
  resetTilt()
  activeIndex.value = next
  viewMode.value = 'single'
  triggerCardEnter()
  nextTick(() => updateSingleScale())
}

function openFromWall(idx: number) {
  goToCard(idx)
}

watch([activeIndex, emptySlide], () => {
  resetTilt()
  updateSingleScale()
})

// Copy Share Caption (privacy-aware)
function legacyCopyText(text: string) {
  const ta = document.createElement('textarea')
  ta.value = text
  ta.style.position = 'fixed'
  ta.style.opacity = '0'
  document.body.appendChild(ta)
  ta.select()
  try {
    document.execCommand('copy')
    showToast('已复制年度配文，可直接分享')
  } catch {
    showToast('复制失败，请手动复制')
  }
  document.body.removeChild(ta)
}

function handleCopyCaption() {
  if (!recap.value) return
  const caption = buildShareCaption(recap.value, {
    showAmount: showAmount.value,
    showExactRank: showExactRank.value,
  })
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(caption)
      .then(() => showToast('已复制年度配文（已按当前隐私选项脱敏）'))
      .catch(() => legacyCopyText(caption))
  } else {
    legacyCopyText(caption)
  }
}

// High-Res 1600x1000 PNG Export
async function handleExportPng(isBack: boolean) {
  if (!recap.value || exportingPng.value) return
  exportingPng.value = true
  try {
    await exportKeepsakePng({
      recap: recap.value,
      paper: paper.value,
      isBack,
      showAmount: showAmount.value,
      showExactRank: showExactRank.value,
    })
    showToast(`已导出 1600×1000 高清明信片 PNG（${paper.value === 'charcoal' ? '静谧炭黑纸' : '温暖米白纸'}）`)
  } catch {
    showToast('导出失败，请稍后重试')
  } finally {
    exportingPng.value = false
  }
}

// Keyboard Navigation
function handleKeydown(e: KeyboardEvent) {
  if (!recap.value?.has_data) return
  if (e.key === 'ArrowRight' && viewMode.value === 'single') {
    goToCard(activeIndex.value + 1)
  } else if (e.key === 'ArrowLeft' && viewMode.value === 'single') {
    goToCard(activeIndex.value - 1)
  } else if (e.key === 'Escape' && viewMode.value === 'grid') {
    setViewMode('single')
  }
}

onMounted(() => {
  updateSingleScale()
  window.addEventListener('resize', updateScales)
  window.addEventListener('keydown', handleKeydown)
  void loadRecap()
})

onBeforeUnmount(() => {
  if (activeAbort) activeAbort.abort()
  if (toastTimer) clearTimeout(toastTimer)
  if (enterTimer) clearTimeout(enterTimer)
  window.removeEventListener('resize', updateScales)
  window.removeEventListener('keydown', handleKeydown)
})
</script>
