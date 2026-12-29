<template>
  <div
    class="recap-page"
    data-i18n-skip
    :data-theme="activeTheme"
    :style="pageStyle"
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
            ABC · Aether {{ recapYear }} 年度回顾
          </span>
        </div>
      </nav>
    </header>

    <main
      class="app-main"
      @wheel="handleStageWheel"
    >
      <!-- Loading State -->
      <section
        v-if="loading"
        class="recap-state-card"
      >
        <div class="pc-eyebrow justify-center">
          <span>ABC · AETHER {{ recapYear }}</span>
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
          <span>ABC · AETHER {{ recapYear }}</span>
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

      <!-- Empty User State (has_data === false): Gentle Departure Postcard + ABC Overview & Gratitude -->
      <section
        v-else-if="recap && !recap.has_data"
        class="single-stage"
        :style="stageStyle"
      >
        <div
          v-if="emptySlide === 'company'"
          class="card05-topbar"
          :style="{ maxWidth: `${topbarMaxWidth}px` }"
        >
          <div class="ctrl-group">
            <button
              class="ctrl-action"
              type="button"
              :disabled="exportingPng"
              @click="handleExportPng(true)"
            >
              <svg
                class="ctrl-action-icon"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <path d="M12 4v12" />
                <path d="m7 11 5 5 5-5" />
                <path d="M5 20h14" />
              </svg>
              <span>{{ exportingPng ? '正在生成 PNG...' : '导出高清明信片 PNG' }}</span>
            </button>
          </div>
        </div>

        <div class="stage-row">
          <button
            class="nav-arrow"
            type="button"
            aria-label="上一张明信片"
            :disabled="emptySlideIndex === 0"
            @click="stepEmptySlide(-1)"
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
            :style="viewportStyle"
          >
            <div
              class="card-scale-box"
              :style="scaleBoxStyle"
            >
              <div
                class="card-tilt-wrap"
                :class="{ entering: isEntering }"
              >
                <EmptyJourneyCard
                  v-if="emptySlide === 'welcome'"
                  :recap="recap"
                  @view-company="goToEmptySlide('company')"
                  @view-gratitude="goToEmptySlide('gratitude')"
                />
                <Card05Keepsake
                  v-else-if="emptySlide === 'company' && figurineCycles"
                  :recap="recap"
                  :cycles="figurineCycles"
                  :canvas-scale="canvasLayout.canvasScale"
                  :force-back-only="true"
                />
                <Card06Gratitude
                  v-else
                  :recap="recap"
                  :current-user-name="currentSenderName"
                  :current-user-id="currentSenderId"
                  @replay="goToEmptySlide('welcome')"
                />
              </div>
            </div>
          </div>

          <button
            class="nav-arrow"
            type="button"
            aria-label="下一张明信片"
            :disabled="emptySlideIndex === EMPTY_SLIDES.length - 1"
            @click="stepEmptySlide(1)"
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

        <div class="kb-hint">
          滚轮 / ← → 翻页
        </div>
      </section>

      <!-- Full 6-Postcard Single Stage -->
      <section
        v-else-if="recap && figurineCycles"
        class="single-stage"
        :style="stageStyle"
      >
        <!-- Card 05 External Control Strip (2 clean symmetrical actions) -->
        <div
          v-if="activeIndex === 4"
          class="card05-topbar"
          :style="{ maxWidth: `${topbarMaxWidth}px` }"
          aria-label="纪念明信片翻转与导出控制"
        >
          <div class="ctrl-group">
            <button
              class="ctrl-action"
              type="button"
              @click="card5Flipped = !card5Flipped"
            >
              <svg
                class="ctrl-action-icon"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <path d="M7 10h13l-3.5-3.5" />
                <path d="M17 14H4l3.5 3.5" />
              </svg>
              <span>{{ card5Flipped ? '返回个人纪念卡' : '查看 ABC 年度总览' }}</span>
            </button>
            <button
              class="ctrl-action"
              type="button"
              :disabled="exportingPng"
              @click="handleExportPng(card5Flipped)"
            >
              <svg
                class="ctrl-action-icon"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <path d="M12 4v12" />
                <path d="m7 11 5 5 5-5" />
                <path d="M5 20h14" />
              </svg>
              <span>{{ exportingPng ? '正在导出...' : '导出高清明信片 PNG' }}</span>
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
                  :canvas-scale="canvasLayout.canvasScale"
                  :flipped="card5Flipped"
                />
                <Card06Gratitude
                  v-else
                  :recap="recap"
                  :current-user-name="currentSenderName"
                  :current-user-id="currentSenderId"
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
            :disabled="activeIndex === TOTAL_CARDS - 1"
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

        <div class="kb-hint">
          滚轮 / ← → 翻页 · 点击角落小伙伴可轻跳切换便签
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
import { exportKeepsakePng } from './recapExport'
import {
  canScrollableElementConsumeWheel,
  computePostcardCanvasLayout,
  createWheelPagerGuard,
  getUserDisplayLabel,
  hasOpenRecapDialog,
  isRecapInputFocused,
  normalizeWheelDelta,
  parseRecapYear,
  type PostcardCanvasLayout,
} from './recapModel'
import Card01Cover from './components/Card01Cover.vue'
import Card02Seasons from './components/Card02Seasons.vue'
import Card03Bill from './components/Card03Bill.vue'
import Card04Bookshelf from './components/Card04Bookshelf.vue'
import Card05Keepsake from './components/Card05Keepsake.vue'
import Card06Gratitude from './components/Card06Gratitude.vue'
import EmptyJourneyCard from './components/EmptyJourneyCard.vue'
import './recap.css'

const TOTAL_CARDS = 6
const EMPTY_SLIDES = ['welcome', 'company', 'gratitude'] as const
type EmptySlideKey = (typeof EMPTY_SLIDES)[number]

const wheelPagerGuard = createWheelPagerGuard({
  cooldownMs: 450,
  silenceUnlockMs: 200,
  threshold: 24,
  gestureWindowMs: 160,
})

const route = useRoute()
const authStore = useAuthStore()

const consolePath = computed(() => (authStore.canAccessAdmin ? '/admin/dashboard' : '/dashboard'))
const recapYear = computed(() => parseRecapYear(route.params.year))
const previewUserId = computed(() => normalizeRecapQueryValue(route.query.user_id))
const previewUsername = computed(() => normalizeRecapQueryValue(route.query.username))

const loading = ref(true)
const errorMessage = ref<string | null>(null)
const recap = ref<AnnualRecapResponse | null>(null)

const activeIndex = ref(0)
const card5Flipped = ref(false)
const exportingPng = ref(false)
const emptySlide = ref<EmptySlideKey>('welcome')

const emptySlideIndex = computed(() => EMPTY_SLIDES.indexOf(emptySlide.value))
const figurineCycles = computed(() => (recap.value ? buildRecapFigurineCycles(recap.value) : null))

const currentSenderName = computed(() => {
  const user = authStore.user
  const display = user?.display_name?.trim()
  if (display) return display
  const username = user?.username?.trim()
  if (username) return username
  if (recap.value) return getUserDisplayLabel(recap.value.identity)
  return 'ABC 伙伴'
})

const currentSenderId = computed(() => authStore.user?.id ?? recap.value?.identity.user_id ?? '')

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
  wheelPagerGuard.reset()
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
      updateCanvasLayout()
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

// Native 5:3 integer-pixel postcard canvas sizing (transform: none on desktop for Retina/4K crispness)
const viewportRef = ref<HTMLElement | null>(null)
const canvasLayout = ref<PostcardCanvasLayout>({
  width: 1040,
  height: 624,
  scale: 1,
  canvasScale: 1,
})
const isEntering = ref(false)
let enterTimer: ReturnType<typeof setTimeout> | null = null

function updateCanvasLayout() {
  if (typeof window === 'undefined') return
  canvasLayout.value = computePostcardCanvasLayout(window.innerWidth, window.innerHeight)
}

const pageStyle = computed<CSSProperties>(() => ({
  '--card-scale': String(canvasLayout.value.canvasScale),
} as CSSProperties))

const stageStyle = computed<CSSProperties>(() => ({
  '--card-w': `${canvasLayout.value.width}px`,
  '--card-h': `${canvasLayout.value.height}px`,
  '--card-scale': String(canvasLayout.value.canvasScale),
} as CSSProperties))

const viewportStyle = computed<CSSProperties>(() => ({
  width: `${Math.round(canvasLayout.value.width * canvasLayout.value.scale)}px`,
  height: `${Math.round(canvasLayout.value.height * canvasLayout.value.scale)}px`,
}))

const scaleBoxStyle = computed<CSSProperties>(() => ({
  transform: canvasLayout.value.scale >= 0.999 ? 'none' : `scale(${canvasLayout.value.scale.toFixed(4)})`,
}))

const topbarMaxWidth = computed(() =>
  Math.max(320, Math.round(canvasLayout.value.width * canvasLayout.value.scale))
)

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
  if (activeIndex.value >= 4) return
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

function goToCard(idx: number) {
  if (hasOpenRecapDialog(viewportRef.value)) return
  const next = Math.max(0, Math.min(TOTAL_CARDS - 1, idx))
  if (next === activeIndex.value) return
  resetTilt()
  activeIndex.value = next
  triggerCardEnter()
}

function goToEmptySlide(slide: EmptySlideKey) {
  if (hasOpenRecapDialog(viewportRef.value)) return
  if (slide === emptySlide.value) return
  emptySlide.value = slide
  triggerCardEnter()
}

function stepEmptySlide(delta: number) {
  const nextIdx = Math.max(0, Math.min(EMPTY_SLIDES.length - 1, emptySlideIndex.value + delta))
  goToEmptySlide(EMPTY_SLIDES[nextIdx])
}

watch([activeIndex, emptySlide], () => {
  resetTilt()
})

// Mouse wheel / trackpad page navigation with deltaMode normalization, gesture-silence inertia lock & boundary non-locking
function canStepInDirection(step: -1 | 1): boolean {
  if (!recap.value) return false
  if (recap.value.has_data) {
    const next = activeIndex.value + step
    return next >= 0 && next < TOTAL_CARDS
  }
  const next = emptySlideIndex.value + step
  return next >= 0 && next < EMPTY_SLIDES.length
}

function handleStageWheel(e: WheelEvent) {
  if (loading.value || !recap.value || e.ctrlKey) return
  if (canScrollableElementConsumeWheel(e.target, e.currentTarget, e.deltaX, e.deltaY)) {
    return
  }

  const normX = normalizeWheelDelta(e.deltaX, e.deltaMode, window.innerWidth)
  const normY = normalizeWheelDelta(e.deltaY, e.deltaMode, window.innerHeight)
  const dominantDelta = Math.abs(normY) >= Math.abs(normX) ? normY : normX
  if (dominantDelta === 0) return

  e.preventDefault()

  const step = wheelPagerGuard.consume(dominantDelta, performance.now(), canStepInDirection)
  if (step === 0) return

  if (recap.value.has_data) {
    goToCard(activeIndex.value + step)
  } else {
    stepEmptySlide(step)
  }
}

// High-Res 1600x1000 PNG Export (locked warm cream paper)
async function handleExportPng(isBack: boolean) {
  if (!recap.value || exportingPng.value) return
  exportingPng.value = true
  try {
    await exportKeepsakePng({
      recap: recap.value,
      isBack,
    })
    showToast('已导出 1600×1000 高清明信片 PNG')
  } catch {
    showToast('导出失败，请稍后重试')
  } finally {
    exportingPng.value = false
  }
}

// Keyboard Navigation
function handleKeydown(e: KeyboardEvent) {
  if (!recap.value || loading.value) return
  const target = e.target as HTMLElement | null
  if (
    isRecapInputFocused()
    || hasOpenRecapDialog(viewportRef.value)
    || (
      target
      && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.isContentEditable)
    )
  ) {
    return
  }

  if (e.key === 'ArrowRight') {
    if (recap.value.has_data) {
      goToCard(activeIndex.value + 1)
    } else {
      stepEmptySlide(1)
    }
  } else if (e.key === 'ArrowLeft') {
    if (recap.value.has_data) {
      goToCard(activeIndex.value - 1)
    } else {
      stepEmptySlide(-1)
    }
  }
}

onMounted(() => {
  updateCanvasLayout()
  window.addEventListener('resize', updateCanvasLayout)
  window.addEventListener('keydown', handleKeydown)
  void loadRecap()
})

onBeforeUnmount(() => {
  if (activeAbort) activeAbort.abort()
  if (toastTimer) clearTimeout(toastTimer)
  if (enterTimer) clearTimeout(enterTimer)
  window.removeEventListener('resize', updateCanvasLayout)
  window.removeEventListener('keydown', handleKeydown)
})
</script>
