<template>
  <div
    class="figurine-wrap"
    :style="wrapStyle"
  >
    <div
      v-if="showNote && displayedNote"
      class="washi-note"
      :class="{ pop: popping }"
      :style="noteStyle"
    >
      {{ displayedNote }}
    </div>
    <div class="figurine-stage">
      <img
        class="figurine-img"
        :class="{ hop: hopping }"
        :src="displayedSrc"
        :alt="alt"
        :style="{ height: `${heightPx}px` }"
        title="点击切换动作与便签"
        @click.stop="handleClick"
      >
      <div class="figurine-shadow" />
      <div
        v-if="showDots && poses.length > 1"
        class="ds-cycle-dots"
      >
        <span
          v-for="(_, idx) in poses"
          :key="idx"
          class="ds-cycle-dot"
          :class="{ active: idx === poseIdx }"
        />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, type CSSProperties } from 'vue'
import type { FigurinePose } from '../recapAssets'

const props = withDefaults(defineProps<{
  poses: FigurinePose[]
  alt: string
  heightPx?: number
  wrapStyle?: CSSProperties
  noteStyle?: CSSProperties
  overrideNote?: string | null
  showNote?: boolean
  showDots?: boolean
  interactive?: boolean
}>(), {
  heightPx: 118,
  wrapStyle: undefined,
  noteStyle: undefined,
  overrideNote: null,
  showNote: true,
  showDots: false,
  interactive: true,
})

const emit = defineEmits<{
  (e: 'cycle', pose: FigurinePose, index: number): void
}>()

const poseIdx = ref(0)
const isBlinking = ref(false)
const hopping = ref(false)
const popping = ref(false)

let blinkLoopTimer: ReturnType<typeof setTimeout> | null = null
let blinkEndTimer: ReturnType<typeof setTimeout> | null = null
let hopTimer: ReturnType<typeof setTimeout> | null = null
let popTimer: ReturnType<typeof setTimeout> | null = null

const currentPose = computed<FigurinePose>(() => {
  if (!props.poses.length) return { src: '', note: '' }
  return props.poses[poseIdx.value % props.poses.length]
})

const displayedNote = computed(() => props.overrideNote || currentPose.value.note)

const displayedSrc = computed(() => {
  if (isBlinking.value && currentPose.value.blink) {
    return currentPose.value.blink
  }
  return currentPose.value.src
})

function clearTimers() {
  if (blinkLoopTimer) clearTimeout(blinkLoopTimer)
  if (blinkEndTimer) clearTimeout(blinkEndTimer)
  if (hopTimer) clearTimeout(hopTimer)
  if (popTimer) clearTimeout(popTimer)
  blinkLoopTimer = null
  blinkEndTimer = null
  hopTimer = null
  popTimer = null
}

function triggerNotePop() {
  popping.value = false
  requestAnimationFrame(() => {
    popping.value = true
    if (popTimer) clearTimeout(popTimer)
    popTimer = setTimeout(() => { popping.value = false }, 360)
  })
}

function scheduleBlink() {
  if (blinkLoopTimer) clearTimeout(blinkLoopTimer)
  if (!props.interactive || !currentPose.value.blink) return
  blinkLoopTimer = setTimeout(() => {
    if (currentPose.value.blink) {
      isBlinking.value = true
      blinkEndTimer = setTimeout(() => {
        isBlinking.value = false
        scheduleBlink()
      }, 180)
    }
  }, 4200 + Math.floor(Math.random() * 1200))
}

function handleClick() {
  if (!props.interactive || props.poses.length === 0) return
  isBlinking.value = false
  poseIdx.value = (poseIdx.value + 1) % props.poses.length

  hopping.value = false
  requestAnimationFrame(() => {
    hopping.value = true
    if (hopTimer) clearTimeout(hopTimer)
    hopTimer = setTimeout(() => { hopping.value = false }, 580)
  })
  triggerNotePop()

  emit('cycle', currentPose.value, poseIdx.value)
  scheduleBlink()
}

watch(() => props.poses, () => {
  poseIdx.value = 0
  isBlinking.value = false
  scheduleBlink()
})

watch(() => props.overrideNote, (next, prev) => {
  if (next && next !== prev) {
    triggerNotePop()
  }
})

onMounted(() => {
  scheduleBlink()
})

onBeforeUnmount(() => {
  clearTimers()
})
</script>
