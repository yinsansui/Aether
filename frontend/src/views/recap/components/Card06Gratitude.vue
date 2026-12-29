<template>
  <article
    ref="cardRef"
    class="postcard pc-thanks"
  >
    <!-- Layer 1: Clipped Postcard Paper Surface, Hairline Frame & Confetti Canvas -->
    <div class="card06-paper-bg">
      <div class="paper-grain" />
      <canvas
        ref="canvasRef"
        class="thanks-canvas"
        width="1680"
        height="1008"
      />
    </div>

    <!-- Full-Viewport-Width (100vw) Sky Danmaku Floating Lightly Above Letter & Figurines, Below Controls & Dialog -->
    <Teleport
      :to="skyTeleportTarget ?? 'body'"
      :disabled="!skyTeleportTarget"
    >
      <div
        v-if="danmakuEnabled"
        class="card06-danmaku-sky"
        :class="{
          'is-teleported': Boolean(skyTeleportTarget),
          'is-dialog-open': confirmOpen,
        }"
        aria-label="新年实时祝福弹幕"
      >
        <div
          v-for="item in flyingItems"
          :key="item.flightId"
          class="danmaku-pill"
          :class="{
            'is-ai': item.kind === 'ai',
            'is-human': item.kind === 'human' && !item.isAnonymous,
            'is-anon': item.kind === 'human' && item.isAnonymous,
            'is-self': item.kind === 'human' && item.isSelf,
          }"
          :title="item.kind === 'human' ? (item.isAnonymous ? '匿名伙伴' : item.authorName) : undefined"
          :style="{
            top: `${laneTopPct(item.lane)}%`,
            animationDuration: `${item.durationSec}s`,
          }"
          @animationend="handleFlightEnd(item)"
        >
          <span
            v-if="item.kind === 'ai'"
            class="dm-avatar dm-avatar-ai"
            :style="{ background: item.avatarBg }"
          >
            <img
              :src="item.avatar"
              :alt="item.family"
            >
          </span>
          <span
            v-else-if="item.isAnonymous"
            class="dm-avatar dm-avatar-anon"
            aria-hidden="true"
          >匿</span>
          <span
            v-else
            class="dm-avatar dm-avatar-human"
            aria-hidden="true"
          >{{ item.avatarChar }}</span>
          <span class="dm-text">{{ item.content }}</span>
        </div>
      </div>
    </Teleport>

    <!-- Minimalist Top-Right Danmaku On/Off Toggle (Always Above Danmaku) -->
    <button
      type="button"
      class="danmaku-toggle-btn"
      :class="{ 'is-off': !danmakuEnabled }"
      :aria-pressed="danmakuEnabled"
      @click.stop="toggleDanmaku"
    >
      <span
        class="danmaku-toggle-dot"
        aria-hidden="true"
      />
      <span>弹幕 {{ danmakuEnabled ? '开' : '关' }}</span>
    </button>

    <PostcardStamp
      value="THANK YOU"
      :year="recap.year"
      variant="thanks"
      paper-fill="#FFFDF8"
      border-ink="#A3743D"
      portrait-bg="#FAF0DC"
      postmark-ink="#9C7649"
      postmark-top="ABC · AETHER"
      :postmark-mid="`AETHER ${recap.year}`"
      :postmark-bot="`${recap.year} → ${nextYear}`"
    />

    <div class="pc-inner pc-inner-thanks">
      <div class="thanks-letter-block">
        <div
          class="pc-eyebrow"
          style="color: #9B805E"
        >
          <span>NO. 06 / 06</span>
          <span>·</span>
          <span>YEAR-END GRATITUDE</span>
        </div>

        <h2 class="thanks-title">
          这一年，辛苦了
        </h2>

        <div class="thanks-letter">
          <p>
            这一年，ABC 的 <strong>{{ fmtInt(recap.company.active_users) }}</strong> 位伙伴一起把
            <strong>{{ fmtReqsWan(recap.company.total_requests) }}</strong>思考变成了现实。
          </p>
          <p>谢谢你在每一个赶进度、解难题、反复打磨细节的日子里，始终认真对待每一份交付；</p>
          <p>也谢谢屏幕前每一位互相兜底、并肩前行的同行者——正是这份踏实与热忱，让这一年的每一步都走得格外有底气。</p>
          <p class="thanks-letter-wish">
            {{ nextYear }} 年，愿工作更顺手、烦恼少一点，生活有光、所求皆如愿，所行皆坦途。
          </p>
        </div>

        <div class="thanks-sign">
          —— 致并肩走过 {{ recap.year }} 的每一位 ABC 伙伴
        </div>
      </div>

      <div class="thanks-lower-zone">
        <!-- Middle-Bottom Row: 4 New Year Figurines (Unbox 2027 Wishes) + Celebration Actions -->
        <div class="thanks-bottom-row">
          <div class="thanks-party-col">
            <div class="thanks-party-lineup">
              <button
                v-for="(pet, idx) in orderedCrew"
                :key="pet.key"
                type="button"
                class="party-pet"
                :class="{ 'is-lit': isPetOpened(pet.key) }"
                :title="`点击拆开 ${pet.name} 的 ${nextYear} 新年祝福`"
                @click.stop="handlePetClick(pet, idx)"
              >
                <div
                  v-if="openedKeys.length === 0 && idx === 0"
                  class="party-guide-bubble"
                >
                  点我拆 {{ nextYear }} 祝福 ✨
                </div>
                <div
                  v-else
                  class="party-wish-note"
                  :class="{ show: activeWishKey === pet.key }"
                >
                  {{ pet.wish }}
                </div>

                <div
                  class="party-pet-entrance"
                  :style="{ '--enter-delay': `${idx * 90}ms` }"
                >
                  <div class="party-pet-hover">
                    <img
                      :src="pet.src"
                      :alt="`${pet.name} 新年派对`"
                      :class="{ hop: hoppingKey === pet.key }"
                    >
                  </div>
                </div>
                <div class="party-pet-shadow" />
                <span class="party-pet-name">{{ pet.name }}</span>
              </button>
            </div>

            <div class="thanks-pet-hint">
              <span>轻点小伙伴，拆开 {{ nextYear }} 新年祝福</span>
              <span class="pet-progress-wrap">
                <span
                  class="pet-progress-dots"
                  aria-hidden="true"
                >
                  <i
                    v-for="pet in orderedCrew"
                    :key="`dot_${pet.key}`"
                    class="pet-progress-dot"
                    :class="{ lit: isPetOpened(pet.key) }"
                  />
                </span>
                <span class="pet-progress-text">
                  已点亮 {{ openedKeys.length }} / {{ orderedCrew.length }}{{ allOpened ? ' ✨' : '' }}
                </span>
              </span>
            </div>
          </div>

          <div class="thanks-actions">
            <button
              class="thanks-btn primary"
              type="button"
              @click.stop="burstDouble"
            >
              ✨ 再撒一次礼花
            </button>
            <button
              class="thanks-btn"
              type="button"
              @click.stop="emit('replay')"
            >
              ↺ 重温 {{ recap.year }}
            </button>
          </div>
        </div>

        <!-- Bottom Compact Real-Time Blessing Composer (Always Above Danmaku) -->
        <div class="blessing-composer">
          <div class="blessing-presets-row">
            <span class="blessing-presets-lbl">快选祝福</span>
            <div class="blessing-presets-list">
              <button
                v-for="preset in quickPresets"
                :key="preset"
                type="button"
                class="blessing-preset-chip"
                :disabled="submitting"
                @click.stop="handlePresetClick(preset)"
              >
                {{ preset }}
              </button>
            </div>
          </div>

          <form
            class="blessing-input-row"
            @submit.prevent="handleCustomSubmit"
          >
            <input
              ref="inputRef"
              v-model="draftText"
              type="text"
              class="blessing-input"
              :placeholder="`写一句 ${nextYear} 祝福送给 ABC 伙伴（最多 ${MAX_BLESSING_CHARS} 字）...`"
              autocomplete="off"
              aria-label="输入新年祝福"
              @keydown.left.stop
              @keydown.right.stop
            >
            <span
              class="blessing-counter num"
              :class="{ 'is-over': draftValidation.length > MAX_BLESSING_CHARS }"
            >
              {{ draftValidation.length }} / {{ MAX_BLESSING_CHARS }}
            </span>
            <button
              type="submit"
              class="blessing-send-btn"
              :disabled="!draftValidation.valid || submitting"
            >
              发一条祝福
            </button>
          </form>

          <div
            v-if="feedbackMessage"
            class="blessing-feedback"
            :class="`is-${feedbackTone}`"
            role="status"
            aria-live="polite"
          >
            {{ feedbackMessage }}
          </div>
        </div>
      </div>
    </div>

    <!-- Strong Public-Visibility Confirmation Dialog (Focus-Managed, Always Above Danmaku) -->
    <div
      v-if="confirmOpen"
      class="blessing-confirm-backdrop"
      @click.self="cancelConfirm"
    >
      <div
        class="blessing-confirm-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="确认发送全员可见祝福"
      >
        <div class="confirm-header">
          <span class="confirm-title">发送公开祝福弹幕</span>
          <span class="confirm-badge">全员实时可见</span>
        </div>

        <div class="confirm-preview-box">
          <span class="confirm-preview-label">弹幕预览</span>
          <div class="confirm-preview-stage">
            <div
              class="confirm-preview-pill"
              :class="sendAnonymously ? 'is-anon' : 'is-human'"
              :title="sendAnonymously ? '匿名伙伴' : displayAuthorName"
            >
              <span
                class="dm-avatar"
                :class="sendAnonymously ? 'dm-avatar-anon' : 'dm-avatar-human'"
                aria-hidden="true"
              >{{ previewAvatarChar }}</span>
              <span class="dm-text">{{ pendingContent }}</span>
            </div>
          </div>
        </div>

        <label class="confirm-anon-toggle">
          <input
            v-model="sendAnonymously"
            type="checkbox"
            class="confirm-anon-checkbox"
            :disabled="submitting"
          >
          <span>匿名发送</span>
        </label>

        <p class="confirm-public-notice">
          <template v-if="sendAnonymously">
            发送后将以匿名头像向 ABC 全体伙伴实时展示（不公开你的身份）。
          </template>
          <template v-else>
            发送后将以你的姓氏头像向 ABC 全体伙伴实时展示。
          </template>
        </p>

        <div class="confirm-actions">
          <button
            type="button"
            class="confirm-btn cancel"
            :disabled="submitting"
            @click="cancelConfirm"
          >
            取消
          </button>
          <button
            ref="confirmPrimaryBtnRef"
            type="button"
            class="confirm-btn primary"
            :disabled="submitting"
            @click="confirmSendBlessing"
          >
            {{ submitting ? '发送中...' : '确认发送（全员可见）' }}
          </button>
        </div>
      </div>
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import axios from 'axios'
import {
  createRecapBlessing,
  getRecapBlessings,
  streamRecapBlessings,
  type AnnualRecapResponse,
  type RecapBlessing,
  type RecapFamily,
} from '@/api/recap'
import {
  buildBuiltinAiDanmaku,
  orderNewYearCrewForPrimary,
  type BuiltinAiDanmaku,
  type NewYearCrewMember,
} from '../recapAssets'
import {
  computeDanmakuViewportProfile,
  createDanmakuDealer,
  extractBlessingAvatarChar,
  fmtInt,
  fmtReqsWan,
  getQuickBlessingPresets,
  getUserDisplayLabel,
  MAX_BLESSING_CHARS,
  mergeUniqueBlessings,
  validateBlessingDraft,
} from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'

interface AiDanmakuSource {
  id: string
  kind: 'ai'
  family: RecapFamily
  avatar: string
  avatarBg: string
  content: string
}

interface HumanDanmakuSource {
  id: string
  kind: 'human'
  authorName: string
  avatarChar: string
  isAnonymous: boolean
  content: string
  isSelf: boolean
}

type DanmakuSource = AiDanmakuSource | HumanDanmakuSource

type FlyingDanmakuItem = DanmakuSource & {
  flightId: string
  lane: number
  durationSec: number
}

const props = defineProps<{
  recap: AnnualRecapResponse
  currentUserName?: string
  currentUserId?: string
}>()

const emit = defineEmits<{
  (e: 'replay'): void
}>()

const INITIAL_LAUNCH_DELAY_MS = 1800

function readViewportWidth(): number {
  return typeof window !== 'undefined' ? window.innerWidth : 1440
}

const danmakuProfile = ref(computeDanmakuViewportProfile(readViewportWidth()))

const nextYear = computed(() => props.recap.year + 1)
const orderedCrew = computed(() =>
  orderNewYearCrewForPrimary(props.recap.personal.top_family, props.recap.year)
)
const builtinAiPool = computed<BuiltinAiDanmaku[]>(() => buildBuiltinAiDanmaku(props.recap.year))
const quickPresets = computed(() => getQuickBlessingPresets(props.recap.year))

const displayAuthorName = computed(() => {
  const custom = props.currentUserName?.trim()
  if (custom) return custom
  return getUserDisplayLabel(props.recap.identity)
})

const effectiveUserId = computed(() => props.currentUserId || props.recap.identity.user_id)

// Teleport target (.recap-page) so 100vw sky danmaku is never narrowed by transform: scale(<1)
const cardRef = ref<HTMLElement | null>(null)
const skyTeleportTarget = ref<HTMLElement | null>(null)

// Figurine unbox 2027 wishes interactive state
const activeWishKey = ref<string | null>(null)
const hoppingKey = ref<string | null>(null)
const openedKeys = ref<string[]>([])
const allOpened = computed(() => openedKeys.value.length >= orderedCrew.value.length)

// Composer, strong confirmation & focus-management state
const inputRef = ref<HTMLInputElement | null>(null)
const confirmPrimaryBtnRef = ref<HTMLButtonElement | null>(null)
const draftText = ref('')
const confirmOpen = ref(false)
const pendingContent = ref('')
const sendAnonymously = ref(false)
const submitting = ref(false)
const feedbackMessage = ref('')
const feedbackTone = ref<'success' | 'error'>('success')

const draftValidation = computed(() => validateBlessingDraft(draftText.value))
const previewAvatarChar = computed(() =>
  extractBlessingAvatarChar(displayAuthorName.value, sendAnonymously.value)
)

// Adaptive single-queue anti-collision dealer (4K: 5 lanes / 7-8 active; standard: 4 lanes / 5-6 active)
const danmakuEnabled = ref(true)
const realBlessings = ref<RecapBlessing[]>([])
const selfBlessingIds = new Set<string>()
const flyingItems = ref<FlyingDanmakuItem[]>([])
const canvasRef = ref<HTMLCanvasElement | null>(null)

const dealer = createDanmakuDealer<DanmakuSource>({
  laneCount: danmakuProfile.value.laneCount,
  maxActive: danmakuProfile.value.maxActive,
  maxPerLane: 2,
  minHeadwayRatio: 0.42,
  laneDurationsMs: danmakuProfile.value.laneDurationsSec.map(sec => Math.round(sec * 1000)),
})

let isUnmounted = false
let flightSeq = 0
let hasStartedDealing = false
let lastFocusedBeforeConfirm: HTMLElement | null = null

let hopTimer: ReturnType<typeof setTimeout> | null = null
let feedbackTimer: ReturnType<typeof setTimeout> | null = null
let initialLaunchTimer: ReturnType<typeof setTimeout> | null = null
let dealerTimer: ReturnType<typeof setInterval> | null = null
let rafId: number | null = null
let streamAbort: AbortController | null = null
let postAbort: AbortController | null = null
let spawnBurstFn: ((fx: number, fy: number, count: number) => void) | null = null
const flightFallbackTimers = new Map<string, ReturnType<typeof setTimeout>>()

function isPetOpened(key: string): boolean {
  return openedKeys.value.includes(key)
}

function laneTopPct(lane: number): number {
  const tops = danmakuProfile.value.laneTops
  return tops[lane % tops.length]
}

function handleViewportResize() {
  const next = computeDanmakuViewportProfile(readViewportWidth())
  if (next.laneCount === danmakuProfile.value.laneCount && next.maxActive === danmakuProfile.value.maxActive) {
    return
  }
  danmakuProfile.value = next
  dealer.configure({
    laneCount: next.laneCount,
    maxActive: next.maxActive,
    maxPerLane: 2,
    minHeadwayRatio: 0.42,
    laneDurationsMs: next.laneDurationsSec.map(sec => Math.round(sec * 1000)),
  })
  if (dealerTimer && danmakuEnabled.value) {
    startDealerInterval()
  }
}

function toHumanSource(blessing: RecapBlessing, forceSelf = false): HumanDanmakuSource {
  const isSelf = forceSelf
    || selfBlessingIds.has(blessing.id)
    || (Boolean(blessing.user_id) && blessing.user_id === effectiveUserId.value)
  const isAnonymous = Boolean(blessing.is_anonymous)
  return {
    id: blessing.id,
    kind: 'human',
    authorName: isAnonymous ? '匿名伙伴' : blessing.author_name,
    avatarChar: extractBlessingAvatarChar(blessing.author_name, isAnonymous, blessing.avatar_char),
    isAnonymous,
    content: blessing.content,
    isSelf,
  }
}

function buildInterleavedPool(): DanmakuSource[] {
  const humans = realBlessings.value.map(item => toHumanSource(item))
  const ais: AiDanmakuSource[] = builtinAiPool.value.map(item => ({
    id: item.id,
    kind: 'ai',
    family: item.family,
    avatar: item.avatar,
    avatarBg: item.avatarBg,
    content: item.content,
  }))

  const merged: DanmakuSource[] = []
  const maxLen = Math.max(humans.length, ais.length)
  for (let i = 0; i < maxLen; i++) {
    if (i < humans.length) merged.push(humans[i])
    if (i < ais.length) merged.push(ais[i])
  }
  return merged
}

function syncDealerPool() {
  dealer.syncPool(buildInterleavedPool())
}

function removeFlightById(flightId: string, sourceId: string) {
  const timer = flightFallbackTimers.get(flightId)
  if (timer) {
    clearTimeout(timer)
    flightFallbackTimers.delete(flightId)
  }
  const idx = flyingItems.value.findIndex(item => item.flightId === flightId)
  if (idx !== -1) {
    flyingItems.value.splice(idx, 1)
  }
  dealer.markFinished(sourceId)
}

function handleFlightEnd(item: FlyingDanmakuItem) {
  removeFlightById(item.flightId, item.id)
}

function dealOneDanmaku() {
  if (isUnmounted || !danmakuEnabled.value) return
  const dealt = dealer.dealNext(Date.now())
  if (!dealt) return

  flightSeq += 1
  const durationSec = Number((dealt.durationMs / 1000).toFixed(1))
  const flightId = `dm_${flightSeq}_${dealt.item.id}`

  const flying: FlyingDanmakuItem = {
    ...dealt.item,
    flightId,
    lane: dealt.lane,
    durationSec,
  }
  flyingItems.value = [...flyingItems.value, flying]

  const ttlMs = dealt.durationMs + 800
  const fallback = setTimeout(() => {
    removeFlightById(flightId, dealt.item.id)
  }, ttlMs)
  flightFallbackTimers.set(flightId, fallback)
}

function clearFlyingItems() {
  for (const timer of flightFallbackTimers.values()) {
    clearTimeout(timer)
  }
  flightFallbackTimers.clear()
  flyingItems.value = []
  dealer.clearActive()
}

function stopDealerTimers() {
  if (initialLaunchTimer) {
    clearTimeout(initialLaunchTimer)
    initialLaunchTimer = null
  }
  if (dealerTimer) {
    clearInterval(dealerTimer)
    dealerTimer = null
  }
}

function startDealerInterval() {
  if (dealerTimer) clearInterval(dealerTimer)
  dealerTimer = setInterval(() => {
    dealOneDanmaku()
  }, danmakuProfile.value.dealIntervalMs)
}

function scheduleDanmakuStart(withInitialDelay = true) {
  stopDealerTimers()
  if (isUnmounted || !danmakuEnabled.value) return

  if (withInitialDelay) {
    hasStartedDealing = false
    initialLaunchTimer = setTimeout(() => {
      initialLaunchTimer = null
      if (isUnmounted || !danmakuEnabled.value) return
      hasStartedDealing = true
      dealOneDanmaku()
      startDealerInterval()
    }, INITIAL_LAUNCH_DELAY_MS)
  } else {
    hasStartedDealing = true
    dealOneDanmaku()
    startDealerInterval()
  }
}

function toggleDanmaku() {
  danmakuEnabled.value = !danmakuEnabled.value
  if (!danmakuEnabled.value) {
    stopDealerTimers()
    clearFlyingItems()
    return
  }
  syncDealerPool()
  scheduleDanmakuStart(false)
}

function showFeedback(msg: string, tone: 'success' | 'error' = 'success') {
  if (isUnmounted) return
  feedbackMessage.value = msg
  feedbackTone.value = tone
  if (feedbackTimer) clearTimeout(feedbackTimer)
  feedbackTimer = setTimeout(() => {
    if (!isUnmounted) feedbackMessage.value = ''
  }, 3600)
}

function restoreFocusAfterConfirm() {
  const restoreTarget = lastFocusedBeforeConfirm
  lastFocusedBeforeConfirm = null
  void nextTick(() => {
    if (isUnmounted) return
    if (restoreTarget && restoreTarget.isConnected) {
      restoreTarget.focus()
    } else {
      inputRef.value?.focus()
    }
  })
}

function openConfirmFor(rawText: string) {
  const check = validateBlessingDraft(rawText)
  if (!check.valid) {
    showFeedback(check.error ?? '请检查祝福内容', 'error')
    return
  }
  lastFocusedBeforeConfirm = typeof document !== 'undefined' && document.activeElement instanceof HTMLElement
    ? document.activeElement
    : null
  pendingContent.value = check.trimmed
  sendAnonymously.value = false
  confirmOpen.value = true
  void nextTick(() => {
    if (!isUnmounted && confirmOpen.value) {
      confirmPrimaryBtnRef.value?.focus()
    }
  })
}

function handlePresetClick(preset: string) {
  draftText.value = preset
  openConfirmFor(preset)
}

function handleCustomSubmit() {
  openConfirmFor(draftText.value)
}

function cancelConfirm() {
  if (submitting.value) return
  confirmOpen.value = false
  restoreFocusAfterConfirm()
}

function resolvePostError(err: unknown): string {
  if (axios.isAxiosError(err)) {
    const status = err.response?.status
    const payload = err.response?.data as { detail?: unknown; message?: unknown } | undefined
    const msg = typeof payload?.detail === 'string'
      ? payload.detail
      : typeof payload?.message === 'string'
        ? payload.message
        : ''
    if (status === 429) return msg || '发送太快啦，请稍等片刻再送出下一条祝福。'
    if (status === 400 || status === 422) return msg || `祝福内容需在 1–${MAX_BLESSING_CHARS} 字之间，请调整后再试。`
    if (status === 401 || status === 403) return msg || '登录状态已失效，请刷新页面后重试。'
    if (msg) return msg
  }
  return '暂时未能送出祝福，请稍后再试。'
}

async function confirmSendBlessing() {
  if (submitting.value || isUnmounted) return
  const check = validateBlessingDraft(pendingContent.value)
  if (!check.valid) {
    confirmOpen.value = false
    showFeedback(check.error ?? '请检查祝福内容', 'error')
    restoreFocusAfterConfirm()
    return
  }

  postAbort?.abort()
  const controller = new AbortController()
  postAbort = controller
  submitting.value = true

  try {
    const isAnon = sendAnonymously.value
    const created = await createRecapBlessing(props.recap.year, check.trimmed, isAnon, controller.signal)
    if (isUnmounted || controller.signal.aborted) return

    selfBlessingIds.add(created.id)
    const merged = mergeUniqueBlessings(realBlessings.value, [created])
    realBlessings.value = merged.list
    syncDealerPool()

    confirmOpen.value = false
    pendingContent.value = ''
    draftText.value = ''
    sendAnonymously.value = false

    if (merged.added.length > 0 && danmakuEnabled.value) {
      dealer.enqueuePriority(toHumanSource(created, true))
      dealOneDanmaku()
    }
    burstDouble()
    showFeedback(`已发出你的 ${nextYear.value} 祝福 ✨`, 'success')
    restoreFocusAfterConfirm()
  } catch (err) {
    if (isUnmounted || controller.signal.aborted || axios.isCancel(err)) return
    confirmOpen.value = false
    showFeedback(resolvePostError(err), 'error')
    restoreFocusAfterConfirm()
  } finally {
    if (postAbort === controller) {
      postAbort = null
    }
    if (!isUnmounted) {
      submitting.value = false
    }
  }
}

function handleIncomingSseBlessing(blessing: RecapBlessing) {
  if (isUnmounted) return
  const merged = mergeUniqueBlessings(realBlessings.value, [blessing])
  realBlessings.value = merged.list
  if (merged.added.length === 0) return

  syncDealerPool()
  for (const fresh of merged.added) {
    dealer.enqueuePriority(toHumanSource(fresh))
  }
  if (danmakuEnabled.value && hasStartedDealing) {
    dealOneDanmaku()
  }
}

async function refreshBlessingsList(year: number, signal: AbortSignal) {
  try {
    const items = await getRecapBlessings(year, signal)
    if (isUnmounted || signal.aborted) return
    const merged = mergeUniqueBlessings(realBlessings.value, items)
    realBlessings.value = merged.list
    syncDealerPool()
  } catch {
    // Graceful degradation: built-in AI danmaku keeps playing smoothly
  }
}

function stopBlessingsSync() {
  if (streamAbort) {
    streamAbort.abort()
    streamAbort = null
  }
}

function startBlessingsSync() {
  stopBlessingsSync()
  const controller = new AbortController()
  streamAbort = controller
  const year = props.recap.year

  // Initial fetch (gracefully degrades on 404/network error)
  void refreshBlessingsList(year, controller.signal)

  // Subscribe to SSE stream; refetch list by id on every connect/reconnect ready to close gap windows
  void streamRecapBlessings({
    year,
    signal: controller.signal,
    onReady: () => {
      if (!isUnmounted && !controller.signal.aborted) {
        void refreshBlessingsList(year, controller.signal)
      }
    },
    onBlessing: handleIncomingSseBlessing,
  })
}

function handlePetClick(pet: NewYearCrewMember, idx: number) {
  activeWishKey.value = pet.key

  const wasComplete = allOpened.value
  if (!openedKeys.value.includes(pet.key)) {
    openedKeys.value = [...openedKeys.value, pet.key]
  }

  hoppingKey.value = null
  requestAnimationFrame(() => {
    if (isUnmounted) return
    hoppingKey.value = pet.key
    if (hopTimer) clearTimeout(hopTimer)
    hopTimer = setTimeout(() => {
      if (!isUnmounted && hoppingKey.value === pet.key) hoppingKey.value = null
    }, 580)
  })

  if (spawnBurstFn) {
    spawnBurstFn(0.11 + idx * 0.115, 0.72, 22)
    if (!wasComplete && openedKeys.value.length >= orderedCrew.value.length) {
      spawnBurstFn(0.34, 0.26, 26)
      spawnBurstFn(0.66, 0.28, 26)
    }
  }
}

function burstDouble() {
  if (!spawnBurstFn) return
  spawnBurstFn(0.32, 0.25, 30)
  spawnBurstFn(0.66, 0.27, 30)
}

function handleGlobalKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && confirmOpen.value) {
    e.stopPropagation()
    cancelConfirm()
  }
}

watch(
  [() => props.recap.year, () => props.recap.identity.user_id],
  () => {
    postAbort?.abort()
    postAbort = null
    confirmOpen.value = false
    pendingContent.value = ''
    draftText.value = ''
    sendAnonymously.value = false
    feedbackMessage.value = ''
    activeWishKey.value = null
    hoppingKey.value = null
    openedKeys.value = []
    realBlessings.value = []
    selfBlessingIds.clear()
    clearFlyingItems()
    syncDealerPool()
    scheduleDanmakuStart(true)
    startBlessingsSync()
  }
)

function initConfettiCanvas() {
  const canvas = canvasRef.value
  if (!canvas) return
  const ctx = canvas.getContext('2d')
  if (!ctx) return

  const W = canvas.width
  const H = canvas.height
  const colors = ['#E6B65C', '#F2D28B', '#E07D5A', '#EEA282', '#D8964B', '#F8E3B4']

  const dust = Array.from({ length: 30 }, () => ({
    x: Math.random() * W,
    y: Math.random() * H,
    r: 1.5 + Math.random() * 2.4,
    vx: (Math.random() - 0.5) * 0.24,
    vy: -0.12 - Math.random() * 0.2,
    a: 0.14 + Math.random() * 0.24,
    phase: Math.random() * Math.PI * 2,
  }))

  interface Ribbon {
    x: number
    y: number
    vx: number
    vy: number
    w: number
    h: number
    rot: number
    vrot: number
    color: string
    alpha: number
    life: number
    maxLife: number
  }
  const confetti: Ribbon[] = []

  const spawnBurst = (fx: number, fy: number, count: number) => {
    const ox = fx * W
    const oy = fy * H
    for (let i = 0; i < count; i++) {
      const angle = -Math.PI * (0.15 + Math.random() * 0.7)
      const speed = 3.8 + Math.random() * 6.8
      confetti.push({
        x: ox + (Math.random() - 0.5) * 44,
        y: oy + (Math.random() - 0.5) * 24,
        vx: Math.cos(angle) * speed + (Math.random() - 0.5) * 2.2,
        vy: Math.sin(angle) * speed - 1.2,
        w: 8 + Math.random() * 5.5,
        h: 4.5 + Math.random() * 3.5,
        rot: Math.random() * Math.PI * 2,
        vrot: (Math.random() - 0.5) * 0.18,
        color: colors[Math.floor(Math.random() * colors.length)],
        alpha: 0.9,
        life: 0,
        maxLife: 78 + Math.random() * 45,
      })
    }
  }
  spawnBurstFn = spawnBurst
  spawnBurst(0.48, 0.22, 34)

  const frame = () => {
    ctx.clearRect(0, 0, W, H)

    for (const d of dust) {
      d.x += d.vx
      d.y += d.vy
      d.phase += 0.025
      if (d.y < -8) { d.y = H + 8; d.x = Math.random() * W }
      if (d.x < -8) d.x = W + 8
      if (d.x > W + 8) d.x = -8
      const glow = d.a * (0.65 + 0.35 * Math.sin(d.phase))
      ctx.fillStyle = `rgba(218, 165, 78, ${glow.toFixed(3)})`
      ctx.beginPath()
      ctx.arc(d.x, d.y, d.r, 0, Math.PI * 2)
      ctx.fill()
    }

    for (let i = confetti.length - 1; i >= 0; i--) {
      const p = confetti[i]
      p.life += 1
      p.x += p.vx
      p.y += p.vy
      p.vx *= 0.985
      p.vy = p.vy * 0.985 + 0.14
      p.rot += p.vrot
      const remain = 1 - p.life / p.maxLife
      if (remain <= 0 || p.y > H + 26) {
        confetti.splice(i, 1)
        continue
      }
      ctx.save()
      ctx.translate(p.x, p.y)
      ctx.rotate(p.rot)
      ctx.globalAlpha = Math.min(1, remain * 1.6) * p.alpha
      ctx.fillStyle = p.color
      ctx.fillRect(-p.w / 2, -p.h / 2, p.w, p.h)
      ctx.restore()
    }

    rafId = requestAnimationFrame(frame)
  }
  rafId = requestAnimationFrame(frame)
}

onMounted(() => {
  isUnmounted = false
  skyTeleportTarget.value = cardRef.value?.closest<HTMLElement>('.recap-page') ?? null
  window.addEventListener('keydown', handleGlobalKeydown)
  window.addEventListener('resize', handleViewportResize)
  initConfettiCanvas()
  syncDealerPool()
  scheduleDanmakuStart(true)
  startBlessingsSync()
})

onBeforeUnmount(() => {
  isUnmounted = true
  window.removeEventListener('keydown', handleGlobalKeydown)
  window.removeEventListener('resize', handleViewportResize)
  postAbort?.abort()
  postAbort = null
  stopBlessingsSync()
  stopDealerTimers()
  if (rafId !== null) cancelAnimationFrame(rafId)
  if (hopTimer) clearTimeout(hopTimer)
  if (feedbackTimer) clearTimeout(feedbackTimer)
  clearFlyingItems()
  spawnBurstFn = null
})
</script>
