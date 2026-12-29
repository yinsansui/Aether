import { DEFAULT_RECAP_YEAR, type AnnualRecapResponse, type RecapFamily } from '@/api/recap'
import {
  type CompanionKey,
  fmtCacheHitPct,
  fmtDiscountZhe,
  fmtInt,
  fmtLatestLateNightHour,
  fmtOutputTokensZh,
  fmtTokensHero,
  formatRankDisplay,
  resolveCompanionKey,
  summarizeOutputBookMilestone,
} from './recapModel'

import gptIdle from '@/assets/recap/gpt__idle.webp'
import gptIdleBlink from '@/assets/recap/gpt__idle-blink.webp'
import gptHappy from '@/assets/recap/gpt__happy.webp'
import gptProud from '@/assets/recap/gpt__proud.webp'
import gptThinking from '@/assets/recap/gpt__thinking.webp'

import gptAstraIdle from '@/assets/recap/gpt-astra__idle.webp'
import gptAstraHappy from '@/assets/recap/gpt-astra__happy.webp'
import gptAstraProud from '@/assets/recap/gpt-astra__proud.webp'
import gptAstraThinking from '@/assets/recap/gpt-astra__thinking.webp'
import gptAstraNewyear from '@/assets/recap/gpt-astra__fest_newyear.webp'

import dsIdle from '@/assets/recap/deepseek__idle.webp'
import dsIdleBlink from '@/assets/recap/deepseek__idle-blink.webp'
import dsHappy from '@/assets/recap/deepseek__happy.webp'
import dsThinking from '@/assets/recap/deepseek__thinking.webp'
import dsDrink from '@/assets/recap/deepseek__drink.webp'
import dsSleeping from '@/assets/recap/deepseek__sleeping.webp'
import dsNewyear from '@/assets/recap/deepseek__fest_newyear.webp'

import claudeIdle from '@/assets/recap/claude__idle.webp'
import claudeIdleBlink from '@/assets/recap/claude__idle-blink.webp'
import claudeThinking from '@/assets/recap/claude__thinking.webp'
import claudeNewyear from '@/assets/recap/claude__fest_newyear.webp'

import geminiIdle from '@/assets/recap/gemini__idle.webp'
import geminiHappy from '@/assets/recap/gemini__happy.webp'
import geminiThinking from '@/assets/recap/gemini__thinking.webp'
import geminiNewyear from '@/assets/recap/gemini__fest_newyear.webp'

export interface CompanionSprites {
  idle: string
  idleBlink?: string
  happy: string
  proud: string
  thinking: string
  sleeping?: string
  drink?: string
}

export const COMPANION_SPRITES: Record<CompanionKey, CompanionSprites> = {
  'gpt-astra': {
    idle: gptAstraIdle,
    happy: gptAstraHappy,
    proud: gptAstraProud,
    thinking: gptAstraThinking,
  },
  gpt: {
    idle: gptIdle,
    idleBlink: gptIdleBlink,
    happy: gptHappy,
    proud: gptProud,
    thinking: gptThinking,
  },
  deepseek: {
    idle: dsIdle,
    idleBlink: dsIdleBlink,
    happy: dsHappy,
    proud: dsHappy,
    thinking: dsThinking,
    sleeping: dsSleeping,
    drink: dsDrink,
  },
  claude: {
    idle: claudeIdle,
    idleBlink: claudeIdleBlink,
    happy: claudeIdle,
    proud: claudeThinking,
    thinking: claudeThinking,
  },
  gemini: {
    idle: geminiIdle,
    happy: geminiHappy,
    proud: geminiHappy,
    thinking: geminiThinking,
  },
}

export const FAMILY_IDLE_AVATARS: Record<RecapFamily, string> = {
  GPT: gptIdle,
  DeepSeek: dsIdle,
  Claude: claudeIdle,
  Gemini: geminiIdle,
}

export interface NewYearCrewMember {
  key: string
  family: RecapFamily
  name: string
  src: string
  wish: string
}

export const NEWYEAR_CREW: readonly NewYearCrewMember[] = [
  { key: 'nyGpt', family: 'GPT', name: 'GPT-Astra', src: gptAstraNewyear, wish: '今年完美收官，愿新年的每一天都顺心自在 ✨' },
  { key: 'nyDs', family: 'DeepSeek', name: 'DeepSeek', src: dsNewyear, wish: '岁末啦，愿新的一年吃得好、睡得香、笑口常开！' },
  { key: 'nyClaude', family: 'Claude', name: 'Claude', src: claudeNewyear, wish: '告别忙碌的这一年，愿新岁多几个看晚霞的傍晚' },
  { key: 'nyGemini', family: 'Gemini', name: 'Gemini', src: geminiNewyear, wish: '把今年的疲惫留在今年，新年好运和惊喜常伴 ✨' },
] as const

export interface BuiltinAiDanmaku {
  id: string
  family: RecapFamily
  avatar: string
  avatarBg: string
  content: string
}

/**
 * 内置默认祝福弹幕（4 条岁末定稿文案，每 AI 仅 1 条）：
 * 固定使用 4 个主力 AI 模型形象圆形头像 + 祝福语（无文字名前缀，零加班/编译梗，严格 <= 20 字符），
 * 与真人同事单字头像弹幕视觉清晰统一。
 */
export function buildBuiltinAiDanmaku(year: number): BuiltinAiDanmaku[] {
  const nextYear = year + 1
  return [
    {
      id: `builtin_${year}_gpt_1`,
      family: 'GPT',
      avatar: gptAstraNewyear,
      avatarBg: '#FBF0E4',
      content: `${year}辛苦啦，愿ABC来年越做越好！`,
    },
    {
      id: `builtin_${year}_ds_1`,
      family: 'DeepSeek',
      avatar: dsNewyear,
      avatarBg: '#E8F4FA',
      content: `告别${year}，愿你来年好好吃饭、睡个好觉`,
    },
    {
      id: `builtin_${year}_claude_1`,
      family: 'Claude',
      avatar: claudeNewyear,
      avatarBg: '#FAECE8',
      content: `${year}辛苦啦，愿来年常有微风和好天气`,
    },
    {
      id: `builtin_${year}_gemini_1`,
      family: 'Gemini',
      avatar: geminiNewyear,
      avatarBg: '#EEF0FA',
      content: `谢谢${year}相伴，愿${nextYear}闪闪发光 ✨`,
    },
  ]
}

function buildNewYearCrewWish(key: string, year: number): string {
  const nextYear = year + 1
  switch (key) {
    case 'nyGpt':
      return `${year} 完美收官，愿 ${nextYear} 的每一天都顺心自在 ✨`
    case 'nyDs':
      return '岁末啦，愿新的一年吃得好、睡得香、笑口常开！'
    case 'nyClaude':
      return `告别忙碌的 ${year}，愿 ${nextYear} 多几个看晚霞的傍晚`
    case 'nyGemini':
      return `把 ${year} 的疲惫留在今年，${nextYear} 好运和惊喜常伴 ✨`
    default:
      return '岁末啦，愿新的一年吃得好、睡得香、笑口常开！'
  }
}

export function orderNewYearCrewForPrimary(
  topFamily: RecapFamily | null | undefined,
  year: number = DEFAULT_RECAP_YEAR
): NewYearCrewMember[] {
  const resolvedYear = typeof year === 'number' && Number.isFinite(year) ? year : DEFAULT_RECAP_YEAR
  const crew = NEWYEAR_CREW.map(item => ({
    ...item,
    wish: buildNewYearCrewWish(item.key, resolvedYear),
  }))
  if (!topFamily) return crew
  const primary = crew.find(item => item.family === topFamily)
  if (!primary) return crew
  return [primary, ...crew.filter(item => item.family !== topFamily)]
}

export interface FigurinePose {
  src: string
  blink?: string
  note: string
}

export interface RecapFigurineCycles {
  primaryKey: CompanionKey
  primaryIdle: string
  c1Primary: FigurinePose[]
  c2Ds: FigurinePose[]
  c2Gpt: FigurinePose[]
  c3Ds: FigurinePose[]
  c4Primary: FigurinePose[]
  c5Ds: FigurinePose[]
  c5Primary: FigurinePose[]
}

export function buildRecapFigurineCycles(recap: AnnualRecapResponse): RecapFigurineCycles {
  const primaryKey = resolveCompanionKey(recap.personal.top_family, recap.personal.top_model)
  const primary = COMPANION_SPRITES[primaryKey]
  const ds = COMPANION_SPRITES.deepseek
  const gpt = COMPANION_SPRITES.gpt
  const astra = COMPANION_SPRITES['gpt-astra']

  const ps = recap.personal.summary
  const peak = recap.personal.peak_day
  const streak = recap.personal.streak
  const billing = recap.personal.billing
  const rankView = formatRankDisplay(recap.personal.rank, true)
  const totalHero = fmtTokensHero(ps.total_tokens)
  const zheShort = fmtDiscountZhe(billing, 'short')
  const hitPct = fmtCacheHitPct(ps.cache_hit_rate)
  const milestone = summarizeOutputBookMilestone(ps.output_tokens)
  const nightLabel = fmtLatestLateNightHour(recap.personal.highlights.latest_late_night_hour)
  const firstMonthLabel = recap.personal.monthly_models[0]?.ym.slice(5, 7)
  const lastMonthLabel = recap.personal.monthly_models[recap.personal.monthly_models.length - 1]?.ym.slice(5, 7)

  return {
    primaryKey,
    primaryIdle: primary.idle,
    c1Primary: [
      { src: primary.idle, blink: primary.idleBlink, note: '今年辛苦啦' },
      { src: primary.happy, note: `共走过 ${ps.active_days} 天` },
      {
        src: primary.proud,
        note: rankView.showingExact
          ? `ABC 第 ${recap.personal.rank.exact_rank} 活跃`
          : `超越 ${rankView.percentileText}% ABC 伙伴`,
      },
    ],
    c2Ds: [
      {
        src: ds.idle,
        blink: ds.idleBlink,
        note: firstMonthLabel ? `${Number(firstMonthLabel)} 月陪你起步` : '轻快起步中',
      },
      { src: ds.happy, note: '轻快推进中' },
      { src: ds.drink ?? ds.happy, note: '喝口水继续' },
    ],
    c2Gpt: [
      { src: gpt.idle, blink: gpt.idleBlink, note: '四季都在场' },
      {
        src: astra.proud,
        note: peak ? `巅峰日 ${fmtInt(peak.requests)}` : '一路稳步推进',
      },
      {
        src: astra.happy,
        note: lastMonthLabel ? `${Number(lastMonthLabel)} 月再提速` : '持续提速中',
      },
    ],
    c3Ds: [
      { src: ds.happy, note: zheShort ? `${zheShort}真香` : '透明算力账单' },
      {
        src: ds.thinking,
        note: billing.net_saved >= 1
          ? `净省 $${fmtInt(Math.round(billing.net_saved))}`
          : '笔笔清晰可查',
      },
      { src: ds.drink ?? ds.happy, note: `缓存命中 ${hitPct}%` },
    ],
    c4Primary: [
      { src: primary.thinking, note: milestone.washiNote },
      { src: primary.proud, note: `${fmtOutputTokensZh(ps.output_tokens)} 输出里程碑` },
      { src: primary.happy, note: '字字皆是沉淀' },
    ],
    c5Ds: [
      {
        src: ds.sleeping ?? ds.idle,
        note: nightLabel ? '深夜记得早点睡' : '劳逸结合呀',
      },
      { src: ds.idle, blink: ds.idleBlink, note: '明年也一起' },
      {
        src: ds.happy,
        note: streak.len >= 2 ? `${streak.len} 天连击啦` : `${ps.active_days} 天同行`,
      },
    ],
    c5Primary: [
      { src: primary.idle, blink: primary.idleBlink, note: '明年也一起' },
      { src: primary.happy, note: `${totalHero} 里程碑` },
      { src: primary.proud, note: `${ps.active_days} 天同行` },
    ],
  }
}
