<template>
  <article class="postcard pc-thanks">
    <div class="paper-grain" />
    <canvas
      ref="canvasRef"
      class="thanks-canvas"
      width="1040"
      height="624"
    />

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

    <div class="pc-inner">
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
        <p>谢谢你认真写下的每一行代码、深夜里还在坚持的一次次排查，以及把无数想法落地的每一个瞬间。</p>
        <p>
          {{ recap.year }} 年，ABC 的 <strong>{{ fmtInt(recap.company.active_users) }}</strong> 位伙伴一起在 Aether 留下了
          <strong>{{ fmtReqsWan(recap.company.total_requests) }}</strong> 探索的足迹。工具只负责把路铺平，真正把事情做成的人，一直都是你。
        </p>
        <p>新的一年，愿编译一把过、线上零告警、多几个早点下班的傍晚，继续保持好奇。</p>
      </div>

      <div class="thanks-sign">
        —— 致每一位认真工作的 ABC 伙伴 · Aether {{ recap.year }} 岁末
      </div>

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
                :style="{ '--enter-delay': `${idx * 100}ms` }"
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
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { AnnualRecapResponse } from '@/api/recap'
import { orderNewYearCrewForPrimary, type NewYearCrewMember } from '../recapAssets'
import { fmtInt, fmtReqsWan } from '../recapModel'
import PostcardStamp from './PostcardStamp.vue'

const props = defineProps<{
  recap: AnnualRecapResponse
}>()

const emit = defineEmits<{
  (e: 'replay'): void
}>()

const nextYear = computed(() => props.recap.year + 1)
const orderedCrew = computed(() => orderNewYearCrewForPrimary(props.recap.personal.top_family))

const canvasRef = ref<HTMLCanvasElement | null>(null)
const activeWishKey = ref<string | null>(null)
const hoppingKey = ref<string | null>(null)
const openedKeys = ref<string[]>([])

const allOpened = computed(() => openedKeys.value.length >= orderedCrew.value.length)

let hopTimer: ReturnType<typeof setTimeout> | null = null
let rafId: number | null = null
let spawnBurstFn: ((ox: number, oy: number, count: number) => void) | null = null

function isPetOpened(key: string): boolean {
  return openedKeys.value.includes(key)
}

function handlePetClick(pet: NewYearCrewMember, idx: number) {
  activeWishKey.value = pet.key

  const wasComplete = allOpened.value
  if (!openedKeys.value.includes(pet.key)) {
    openedKeys.value = [...openedKeys.value, pet.key]
  }

  hoppingKey.value = null
  requestAnimationFrame(() => {
    hoppingKey.value = pet.key
    if (hopTimer) clearTimeout(hopTimer)
    hopTimer = setTimeout(() => {
      if (hoppingKey.value === pet.key) hoppingKey.value = null
    }, 580)
  })

  if (spawnBurstFn) {
    spawnBurstFn(112 + idx * 124, 468, 22)
    if (!wasComplete && openedKeys.value.length >= orderedCrew.value.length) {
      spawnBurstFn(360, 170, 26)
      spawnBurstFn(680, 175, 26)
    }
  }
}

function burstDouble() {
  if (!spawnBurstFn) return
  spawnBurstFn(340, 160, 30)
  spawnBurstFn(680, 170, 30)
}

watch(() => props.recap, () => {
  activeWishKey.value = null
  hoppingKey.value = null
  openedKeys.value = []
})

function initConfettiCanvas() {
  const canvas = canvasRef.value
  if (!canvas) return
  const ctx = canvas.getContext('2d')
  if (!ctx) return

  const W = 1040
  const H = 624
  const colors = ['#E6B65C', '#F2D28B', '#E07D5A', '#EEA282', '#D8964B', '#F8E3B4']

  const dust = Array.from({ length: 28 }, () => ({
    x: Math.random() * W,
    y: Math.random() * H,
    r: 1 + Math.random() * 1.9,
    vx: (Math.random() - 0.5) * 0.16,
    vy: -0.08 - Math.random() * 0.14,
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

  const spawnBurst = (ox: number, oy: number, count: number) => {
    for (let i = 0; i < count; i++) {
      const angle = -Math.PI * (0.15 + Math.random() * 0.7)
      const speed = 2.6 + Math.random() * 4.6
      confetti.push({
        x: ox + (Math.random() - 0.5) * 30,
        y: oy + (Math.random() - 0.5) * 16,
        vx: Math.cos(angle) * speed + (Math.random() - 0.5) * 1.6,
        vy: Math.sin(angle) * speed - 0.8,
        w: 5.5 + Math.random() * 4,
        h: 3.2 + Math.random() * 2.5,
        rot: Math.random() * Math.PI * 2,
        vrot: (Math.random() - 0.5) * 0.18,
        color: colors[Math.floor(Math.random() * colors.length)],
        alpha: 0.92,
        life: 0,
        maxLife: 78 + Math.random() * 45,
      })
    }
  }
  spawnBurstFn = spawnBurst
  spawnBurst(W * 0.48, 136, 34)

  const frame = () => {
    ctx.clearRect(0, 0, W, H)

    for (const d of dust) {
      d.x += d.vx
      d.y += d.vy
      d.phase += 0.025
      if (d.y < -6) { d.y = H + 6; d.x = Math.random() * W }
      if (d.x < -6) d.x = W + 6
      if (d.x > W + 6) d.x = -6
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
      p.vy = p.vy * 0.985 + 0.095
      p.rot += p.vrot
      const remain = 1 - p.life / p.maxLife
      if (remain <= 0 || p.y > H + 20) {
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
  initConfettiCanvas()
})

onBeforeUnmount(() => {
  if (rafId !== null) cancelAnimationFrame(rafId)
  if (hopTimer) clearTimeout(hopTimer)
  spawnBurstFn = null
})
</script>
