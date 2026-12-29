import type { AnnualRecapResponse, RecapFamily } from '@/api/recap'
import { COMPANION_SPRITES, FAMILY_IDLE_AVATARS } from './recapAssets'
import {
  buildHeatmapCalendar,
  fmtDateSpan,
  fmtDiscountZhe,
  fmtFamilyReqsCompact,
  fmtFullDateDot,
  fmtInt,
  fmtLatestLateNightHour,
  fmtReqsWan,
  fmtSharePct,
  fmtShortDateDot,
  fmtShortDateSpan,
  fmtTokensHero,
  fmtUsd,
  formatRankDisplay,
  getUserDisplayLabel,
  hasPersonalMonetaryAmount,
  resolveCompanionKey,
} from './recapModel'

export type PaperSkin = 'charcoal' | 'cream'

export interface ExportKeepsakeOptions {
  recap: AnnualRecapResponse
  paper: PaperSkin
  isBack: boolean
  showAmount: boolean
  showExactRank: boolean
}

interface CanvasPalette {
  bgA: string
  bgB: string
  bgC: string
  cardBgEdge: string
  border: string
  ink: string
  soft: string
  muted: string
  panel: string
  panelBorder: string
  accent: string
  dots: [string, string, string, string, string]
  stampBg: string
  stampInk: string
  portraitBg: string
  postmark: string
}

function loadImageSafe(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image()
    img.crossOrigin = 'anonymous'
    img.onload = () => resolve(img)
    img.onerror = () => resolve(null)
    img.src = src
  })
}

function rrect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const radius = Math.min(r, w / 2, h / 2)
  ctx.beginPath()
  ctx.moveTo(x + radius, y)
  ctx.arcTo(x + w, y, x + w, y + h, radius)
  ctx.arcTo(x + w, y + h, x, y + h, radius)
  ctx.arcTo(x, y + h, x, y, radius)
  ctx.arcTo(x, y, x + w, y, radius)
  ctx.closePath()
}

export function truncateCanvasText(
  ctx: Pick<CanvasRenderingContext2D, 'measureText'>,
  text: string,
  maxWidth: number
): string {
  if (maxWidth <= 0) return ''
  if (ctx.measureText(text).width <= maxWidth) return text
  const ellipsis = '…'
  const ellipsisW = ctx.measureText(ellipsis).width
  if (ellipsisW >= maxWidth) return ellipsis

  const chars = Array.from(text)
  let low = 0
  let high = chars.length
  while (low < high) {
    const mid = Math.ceil((low + high) / 2)
    const candidate = chars.slice(0, mid).join('')
    if (ctx.measureText(candidate).width + ellipsisW <= maxWidth) {
      low = mid
    } else {
      high = mid - 1
    }
  }
  return `${chars.slice(0, low).join('')}${ellipsis}`
}

function drawCanvasStamp(
  ctx: CanvasRenderingContext2D,
  sx: number,
  sy: number,
  valText: string,
  pal: CanvasPalette,
  year: number,
  pmMid: string,
  pmBot: string,
  portraitImg: HTMLImageElement | null,
  isCorporate: boolean
): void {
  const sw = 132
  const sh = 158
  const shortYear = String(year).slice(-2)

  // Slanted Postmark
  ctx.save()
  ctx.translate(sx - 56, sy + 72)
  ctx.rotate(-0.19)
  ctx.globalAlpha = 0.56
  ctx.strokeStyle = pal.postmark
  ctx.fillStyle = pal.postmark
  ctx.lineWidth = 2
  ctx.beginPath()
  ctx.arc(0, 0, 50, 0, Math.PI * 2)
  ctx.stroke()
  ctx.setLineDash([4, 3])
  ctx.lineWidth = 1.3
  ctx.beginPath()
  ctx.arc(0, 0, 39, 0, Math.PI * 2)
  ctx.stroke()
  ctx.setLineDash([])
  for (let wy = -24; wy <= 24; wy += 16) {
    ctx.beginPath()
    ctx.moveTo(46, wy)
    ctx.quadraticCurveTo(68, wy - 7, 88, wy)
    ctx.quadraticCurveTo(106, wy + 7, 126, wy)
    ctx.stroke()
  }
  ctx.textAlign = 'center'
  ctx.font = '700 11px Menlo, monospace'
  ctx.fillText('AETHER', 0, -21)
  ctx.font = '700 12px Menlo, monospace'
  ctx.fillText(pmMid, 0, 5)
  ctx.font = '700 10px Menlo, monospace'
  ctx.fillText(pmBot, 0, 29)
  ctx.restore()

  // Perforated Stamp Body
  ctx.save()
  ctx.fillStyle = pal.stampBg
  ctx.shadowColor = 'rgba(0,0,0,0.16)'
  ctx.shadowBlur = 14
  ctx.shadowOffsetY = 5
  ctx.fillRect(sx, sy, sw, sh)
  ctx.shadowColor = 'transparent'

  ctx.fillStyle = pal.cardBgEdge
  for (let px = sx + 14; px <= sx + sw - 14; px += 21) {
    ctx.beginPath()
    ctx.arc(px, sy, 5.2, 0, Math.PI * 2)
    ctx.fill()
    ctx.beginPath()
    ctx.arc(px, sy + sh, 5.2, 0, Math.PI * 2)
    ctx.fill()
  }
  for (let py = sy + 18; py <= sy + sh - 18; py += 20.5) {
    ctx.beginPath()
    ctx.arc(sx, py, 5.2, 0, Math.PI * 2)
    ctx.fill()
    ctx.beginPath()
    ctx.arc(sx + sw, py, 5.2, 0, Math.PI * 2)
    ctx.fill()
  }

  ctx.strokeStyle = pal.stampInk
  ctx.globalAlpha = 0.4
  ctx.setLineDash([4, 3])
  ctx.lineWidth = 1.5
  ctx.strokeRect(sx + 12, sy + 12, sw - 24, sh - 24)
  ctx.setLineDash([])
  ctx.globalAlpha = 1

  const px0 = sx + 24
  const py0 = sy + 36
  const pw = 84
  const ph = 80
  rrect(ctx, px0, py0, pw, ph, 6)
  ctx.fillStyle = pal.portraitBg
  ctx.fill()

  if (isCorporate) {
    ctx.strokeStyle = pal.stampInk
    ctx.globalAlpha = 0.35
    ctx.lineWidth = 1.5
    ctx.stroke()
    ctx.globalAlpha = 1

    const cx = px0 + pw / 2
    const cy = py0 + 31
    ctx.beginPath()
    ctx.moveTo(cx, cy - 17)
    ctx.lineTo(cx + 5, cy - 5)
    ctx.lineTo(cx + 17, cy)
    ctx.lineTo(cx + 5, cy + 5)
    ctx.lineTo(cx, cy + 17)
    ctx.lineTo(cx - 5, cy + 5)
    ctx.lineTo(cx - 17, cy)
    ctx.lineTo(cx - 5, cy - 5)
    ctx.closePath()
    ctx.fillStyle = pal.stampInk
    ctx.globalAlpha = 0.16
    ctx.fill()
    ctx.globalAlpha = 1
    ctx.strokeStyle = pal.stampInk
    ctx.lineWidth = 2
    ctx.stroke()
    ctx.fillStyle = pal.stampInk
    ctx.beginPath()
    ctx.arc(cx, cy, 3.5, 0, Math.PI * 2)
    ctx.fill()
    ctx.textAlign = 'center'
    ctx.font = '700 9.5px Menlo, monospace'
    ctx.fillText('STATE OF AI', cx, py0 + 67)
  } else if (portraitImg && portraitImg.naturalHeight > 0) {
    ctx.save()
    rrect(ctx, px0, py0, pw, ph, 6)
    ctx.clip()
    const aspect = portraitImg.naturalWidth / portraitImg.naturalHeight
    const drawW = pw * 1.15
    const drawH = drawW / aspect
    ctx.drawImage(portraitImg, px0 - (drawW - pw) / 2, py0 - 4, drawW, drawH)
    ctx.restore()
  }

  ctx.fillStyle = pal.stampInk
  ctx.textAlign = 'center'
  ctx.font = '700 11px Menlo, monospace'
  ctx.fillText(isCorporate ? `AETHER · ${year}` : `AETHER · ${shortYear}`, sx + sw / 2, sy + 28)
  ctx.font = '700 16px Menlo, monospace'
  ctx.fillText(valText, sx + sw / 2, sy + sh - 17)
  ctx.restore()
}

interface FrontExportImages {
  primary: HTMLImageElement | null
  dsHappy: HTMLImageElement | null
}

type BackExportImages = Record<RecapFamily, HTMLImageElement | null>

function renderCard05Canvas(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  options: ExportKeepsakeOptions,
  frontImgs: FrontExportImages | null,
  backImgs: BackExportImages | null
): void {
  const { recap, paper, isBack, showAmount, showExactRank } = options
  const isCharcoal = paper === 'charcoal'
  const pal: CanvasPalette = isCharcoal
    ? {
        bgA: '#1C1B19',
        bgB: '#1C1B19',
        bgC: '#1C1B19',
        cardBgEdge: '#1C1B19',
        border: 'rgba(255,244,232,0.08)',
        ink: '#F4EDE5',
        soft: '#B9AEA3',
        muted: '#897F75',
        panel: '#2A2724',
        panelBorder: 'rgba(255,244,232,0.08)',
        accent: '#E07D5A',
        dots: ['#2C2825', '#5A3C31', '#8A503B', '#BA694C', '#E07D5A'],
        stampBg: '#2A2724',
        stampInk: '#E69F83',
        portraitBg: '#1C1B19',
        postmark: '#E07D5A',
      }
    : {
        bgA: '#FEFDF9',
        bgB: '#F7F3EA',
        bgC: '#EEE9DC',
        cardBgEdge: '#F4F0E6',
        border: 'rgba(45,38,28,0.1)',
        ink: '#1F232A',
        soft: '#5D5A52',
        muted: '#8C867B',
        panel: '#FFFFFF',
        panelBorder: 'rgba(45,38,28,0.09)',
        accent: '#BF5730',
        dots: ['#EAE2D8', '#ECC4AF', '#E29E7D', '#D17752', '#BF5730'],
        stampBg: '#FFFDFA',
        stampInk: '#8C5B38',
        portraitBg: '#F6EDE4',
        postmark: '#8A6F58',
      }

  const grad = ctx.createLinearGradient(0, 0, W, H)
  grad.addColorStop(0, pal.bgA)
  grad.addColorStop(0.58, pal.bgB)
  grad.addColorStop(1, pal.bgC)
  rrect(ctx, 0, 0, W, H, 44)
  ctx.fillStyle = grad
  ctx.fill()

  rrect(ctx, 24, 24, W - 48, H - 48, 28)
  ctx.strokeStyle = pal.border
  ctx.lineWidth = 2
  ctx.stroke()

  const drawFig = (im: HTMLImageElement | null, cx: number, bottomY: number, targetH: number) => {
    if (!im || im.naturalHeight <= 0) return
    const w = (im.naturalWidth / im.naturalHeight) * targetH
    const sg = ctx.createRadialGradient(cx, bottomY - 4, 4, cx, bottomY - 4, w * 0.44)
    sg.addColorStop(0, isCharcoal ? 'rgba(0,0,0,0.55)' : 'rgba(24,34,52,0.22)')
    sg.addColorStop(1, 'rgba(0,0,0,0)')
    ctx.fillStyle = sg
    ctx.beginPath()
    ctx.ellipse(cx, bottomY - 4, w * 0.44, 13, 0, 0, Math.PI * 2)
    ctx.fill()
    ctx.drawImage(im, cx - w / 2, bottomY - targetH, w, targetH)
  }

  const ps = recap.personal.summary
  const billing = recap.personal.billing
  const peak = recap.personal.peak_day
  const streak = recap.personal.streak
  const rankView = formatRankDisplay(recap.personal.rank, showExactRank)
  const totalHero = fmtTokensHero(ps.total_tokens)
  const pmMid = peak ? fmtFullDateDot(peak.date) : `AETHER ${recap.year}`
  const pmBot = peak ? `PEAK ${fmtInt(peak.requests)}` : 'ANNUAL ARCHIVE'

  if (!isBack) {
    const stampVal = showAmount && billing.actual_paid > 0 ? fmtUsd(billing.actual_paid) : totalHero
    drawCanvasStamp(
      ctx,
      W - 186,
      46,
      stampVal,
      pal,
      recap.year,
      pmMid,
      pmBot,
      frontImgs?.primary ?? null,
      false
    )

    ctx.textAlign = 'left'
    ctx.fillStyle = pal.muted
    ctx.font = '600 19px Menlo, monospace'
    ctx.fillText(`NO. 05 / 06 · ${recap.year} ANNUAL KEEPSAKE POSTCARD`, 74, 86)

    let kx = 74
    const ky = 152
    const drawKpi = (lbl: string, val: string, sub: string | null) => {
      ctx.fillStyle = pal.muted
      ctx.font = '500 20px -apple-system, "PingFang SC", sans-serif'
      ctx.fillText(lbl, kx, ky - 2)
      kx += ctx.measureText(lbl).width + 12
      ctx.fillStyle = pal.ink
      ctx.font = '700 40px "Songti SC", Georgia, serif'
      ctx.fillText(val, kx, ky)
      kx += ctx.measureText(val).width + 10
      if (sub) {
        ctx.fillStyle = pal.accent
        ctx.font = '600 20px -apple-system, "PingFang SC", sans-serif'
        ctx.fillText(sub, kx, ky - 2)
        kx += ctx.measureText(sub).width + 24
      } else {
        kx += 22
      }
    }

    drawKpi('总 Token', totalHero, null)
    if (rankView.hasUsers) {
      drawKpi(rankView.showingExact ? '全司排名' : '全司活跃', rankView.primary, rankView.sub || null)
    }
    if (showAmount && hasPersonalMonetaryAmount(billing)) {
      drawKpi(
        '实付',
        fmtUsd(billing.actual_paid),
        billing.net_saved >= 1 ? `净省 ${fmtUsd(Math.round(billing.net_saved), 0)}` : null
      )
    } else {
      drawKpi('活跃', `${ps.active_days} 天`, `${fmtInt(ps.total_requests)} 次`)
    }

    ctx.strokeStyle = pal.panelBorder
    ctx.lineWidth = 2
    ctx.beginPath()
    ctx.moveTo(74, 180)
    ctx.lineTo(1236, 180)
    ctx.stroke()

    // Crisp Dot Heatmap Container
    const hx = 74
    const hy = 210
    const hw = 1162
    const hh = 532
    rrect(ctx, hx, hy, hw, hh, 32)
    ctx.fillStyle = pal.panel
    ctx.fill()
    ctx.strokeStyle = pal.panelBorder
    ctx.lineWidth = 2
    ctx.stroke()

    const heatmap = buildHeatmapCalendar(recap.personal.daily_curve, peak, streak, recap.year)

    ctx.fillStyle = pal.ink
    ctx.font = '600 23px -apple-system, "PingFang SC", sans-serif'
    ctx.fillText(heatmap.spanTitle, hx + 34, hy + 52)

    // Legend
    ctx.fillStyle = pal.muted
    ctx.font = '500 19px -apple-system, "PingFang SC", sans-serif'
    ctx.fillText('少', hx + hw - 224, hy + 50)
    pal.dots.forEach((c, idx) => {
      ctx.fillStyle = c
      ctx.beginPath()
      ctx.arc(hx + hw - 180 + idx * 28, hy + 44, 9, 0, Math.PI * 2)
      ctx.fill()
    })
    ctx.fillStyle = pal.muted
    ctx.fillText('多', hx + hw - 52, hy + 50)

    const availGridW = 680
    const pitch = Math.min(44, Math.max(12, Math.floor(availGridW / Math.max(1, heatmap.weeks))))
    const dotR = Math.max(4.5, Math.min(16, pitch * 0.36))
    const gridLeft = hx + 90
    const gridTop = hy + 136

    ctx.fillStyle = pal.soft
    ctx.font = '600 20px -apple-system, "PingFang SC", sans-serif'
    heatmap.monthLabels.forEach((ml) => {
      ctx.fillText(ml.label, gridLeft + ml.col * pitch - 14, hy + 102)
    })

    ctx.fillStyle = pal.muted
    ctx.font = '500 18px -apple-system, "PingFang SC", sans-serif'
    const dows: Array<[string, number]> = [['一', 0], ['三', 2], ['五', 4], ['日', 6]]
    dows.forEach(([label, row]) => {
      ctx.fillText(label, hx + 40, gridTop + row * pitch + 6)
    })

    heatmap.cells.forEach((cell) => {
      if (cell.isPadding) return
      const cx = gridLeft + cell.col * pitch
      const cy = gridTop + cell.row * pitch
      ctx.fillStyle = pal.dots[cell.level]
      ctx.beginPath()
      ctx.arc(cx, cy, dotR, 0, Math.PI * 2)
      ctx.fill()

      if (cell.isPeak) {
        ctx.strokeStyle = '#F2C97D'
        ctx.lineWidth = Math.max(2, dotR * 0.2)
        ctx.beginPath()
        ctx.arc(cx, cy, dotR + 4, 0, Math.PI * 2)
        ctx.stroke()
      } else if (cell.isStreakStart) {
        ctx.strokeStyle = pal.accent
        ctx.lineWidth = Math.max(1.8, dotR * 0.16)
        ctx.setLineDash([5, 4])
        ctx.beginPath()
        ctx.arc(cx, cy, dotR + 4, 0, Math.PI * 2)
        ctx.stroke()
        ctx.setLineDash([])
      }
    })

    // Right side summary inside heatmap panel
    const sx = hx + 790
    ctx.strokeStyle = pal.panelBorder
    ctx.lineWidth = 2
    ctx.beginPath()
    ctx.moveTo(sx, hy + 96)
    ctx.lineTo(sx, hy + hh - 88)
    ctx.stroke()

    const sideStats = [
      {
        k: '活跃天数',
        v: `${ps.active_days} 天`,
        s: heatmap.activeSpanDays > 0 ? `/ ${heatmap.activeSpanDays} 天` : '',
        acc: false,
      },
      { k: '最长连续活跃', v: `${streak.len} 天`, s: '不间断', acc: true },
      {
        k: '全年巅峰单日',
        v: peak ? `${fmtInt(peak.requests)} 次` : '—',
        s: peak ? fmtShortDateDot(peak.date) : '',
        acc: false,
      },
    ]
    sideStats.forEach((st, idx) => {
      const sy = hy + 132 + idx * 108
      ctx.fillStyle = pal.muted
      ctx.font = '500 19px -apple-system, "PingFang SC", sans-serif'
      ctx.fillText(st.k, sx + 34, sy)
      ctx.fillStyle = st.acc ? pal.accent : pal.ink
      ctx.font = '700 38px "Songti SC", Georgia, serif'
      ctx.fillText(st.v, sx + 34, sy + 46)
      if (st.s) {
        const vw = ctx.measureText(st.v).width
        ctx.fillStyle = pal.soft
        ctx.font = '500 19px -apple-system, "PingFang SC", sans-serif'
        ctx.fillText(st.s, sx + 44 + vw, sy + 44)
      }
    })

    // Bottom caption inside heatmap panel
    ctx.strokeStyle = pal.panelBorder
    ctx.beginPath()
    ctx.moveTo(hx + 34, hy + hh - 62)
    ctx.lineTo(hx + hw - 34, hy + hh - 62)
    ctx.stroke()

    const footParts: string[] = []
    if (streak.len > 0) {
      const span = fmtShortDateSpan(streak.start_date, streak.end_date)
      footParts.push(`最长连续活跃 ${streak.len} 天${span ? `（${span}）` : ''}`)
    }
    if (peak) {
      footParts.push(`巅峰日 ${fmtShortDateDot(peak.date)}（${fmtInt(peak.requests)} 次）`)
    }
    const nightHour = fmtLatestLateNightHour(recap.personal.highlights.latest_late_night_hour)
    if (nightHour && recap.personal.highlights.late_night_companions !== null && recap.personal.highlights.late_night_companions > 0) {
      footParts.push(`${nightHour} 全司还有 ${fmtInt(recap.personal.highlights.late_night_companions)} 盏灯与你同亮`)
    }
    ctx.fillStyle = pal.soft
    ctx.font = '500 18px -apple-system, "PingFang SC", sans-serif'
    ctx.fillText(
      truncateCanvasText(ctx, footParts.join(' · ') || '每一次思考与对话，都在这里留下光点', hw - 68),
      hx + 34,
      hy + hh - 24
    )

    // Footer Quote & Archive Meta (measureText truncation prevents colliding with right figurines)
    ctx.fillStyle = pal.ink
    ctx.font = '600 34px "Songti SC", Georgia, serif'
    ctx.fillText('「把繁复交给算力，把思考留给热爱。」', 74, H - 130)
    ctx.fillStyle = pal.muted
    ctx.font = '500 19px Menlo, monospace'
    const spanStr = fmtDateSpan(ps.first_date, ps.last_date, recap.year)
    const metaSuffix = ` · ${spanStr} · AETHER ANNUAL ARCHIVE`
    const maxMetaWidth = W - 430 - 74
    const maxNameWidth = Math.max(120, maxMetaWidth - ctx.measureText(metaSuffix).width)
    const truncatedUser = truncateCanvasText(ctx, getUserDisplayLabel(recap.identity), maxNameWidth)
    ctx.fillText(`${truncatedUser}${metaSuffix}`, 74, H - 86)

    // Side-by-side HD figurines
    drawFig(frontImgs?.dsHappy ?? null, W - 292, H - 56, 210)
    drawFig(frontImgs?.primary ?? null, W - 136, H - 56, 232)

    // Washi note
    ctx.save()
    ctx.translate(W - 224, H - 314)
    ctx.rotate(-0.04)
    rrect(ctx, -78, -22, 156, 44, 6)
    ctx.fillStyle = isCharcoal ? '#2E2A26' : '#FFFDF7'
    ctx.fill()
    ctx.strokeStyle = pal.panelBorder
    ctx.lineWidth = 1.5
    ctx.stroke()
    ctx.fillStyle = 'rgba(224,125,90,0.5)'
    ctx.fillRect(-24, -29, 48, 12)
    ctx.fillStyle = pal.ink
    ctx.font = '500 20px -apple-system, "PingFang SC", sans-serif'
    ctx.textAlign = 'center'
    ctx.fillText('明年也一起', 0, 8)
    ctx.restore()
  } else {
    // Card 05 Back PNG Export: Executive Corporate Overview (honors showAmount privacy switch)
    const comp = recap.company
    const globalHero = fmtTokensHero(comp.total_tokens)
    const compSpan = fmtShortDateSpan(comp.first_date, comp.last_date) || String(recap.year)
    const compZhe = fmtDiscountZhe(comp, 'short')

    drawCanvasStamp(
      ctx,
      W - 186,
      46,
      globalHero,
      pal,
      recap.year,
      pmMid,
      pmBot,
      null,
      true
    )

    ctx.textAlign = 'left'
    ctx.fillStyle = pal.muted
    ctx.font = '600 19px Menlo, monospace'
    ctx.fillText(`POSTCARD BACK · STATE OF AI · 全司 ${fmtInt(comp.active_users)} 人年度概览`, 74, 86)

    const cards = showAmount
      ? [
          {
            v: globalHero,
            l: '全司总 Token',
            s: `${fmtReqsWan(comp.total_requests)}请求 · ${compSpan}`,
            acc: false,
          },
          {
            v: fmtUsd(Math.round(comp.official_with_cache), 0),
            l: '官网直连官方价',
            s: `无缓存原价 ${fmtUsd(Math.round(comp.official_no_cache), 0)}`,
            acc: false,
          },
          {
            v: fmtUsd(Math.round(comp.actual_paid), 0),
            l: compZhe ? `全司实付（${compZhe}）` : '全司实付',
            s: `全年净省 ${fmtUsd(Math.round(comp.net_saved), 0)}`,
            acc: true,
          },
        ]
      : [
          {
            v: globalHero,
            l: '全司总 Token',
            s: `${fmtReqsWan(comp.total_requests)}请求 · ${compSpan}`,
            acc: false,
          },
          {
            v: '已隐藏',
            l: '官网直连官方价',
            s: '金额已按隐私设置隐藏',
            acc: false,
          },
          {
            v: '已隐藏',
            l: '全司实付',
            s: '金额已按隐私设置隐藏',
            acc: true,
          },
        ]

    cards.forEach((c, i) => {
      const bx = 74 + i * 388
      rrect(ctx, bx, 124, 368, 174, 26)
      ctx.fillStyle = pal.panel
      ctx.fill()
      ctx.strokeStyle = pal.panelBorder
      ctx.lineWidth = 2
      ctx.stroke()

      ctx.fillStyle = c.acc ? pal.accent : pal.ink
      ctx.font = '700 46px "Songti SC", Georgia, serif'
      ctx.fillText(c.v, bx + 28, 198)
      ctx.fillStyle = pal.soft
      ctx.font = '500 21px -apple-system, "PingFang SC", sans-serif'
      ctx.fillText(c.l, bx + 28, 240)
      ctx.fillStyle = pal.muted
      ctx.font = '500 16px Menlo, monospace'
      ctx.fillText(c.s, bx + 28, 274)
    })

    // Migration bars (title uses the exact same displayMonths slice)
    rrect(ctx, 74, 336, 720, 396, 28)
    ctx.fillStyle = pal.panel
    ctx.fill()
    ctx.strokeStyle = pal.panelBorder
    ctx.stroke()

    const displayMonths = comp.monthly_family_shares.slice(-6)
    const migTitle = displayMonths.length >= 2
      ? `全司 ${Number(displayMonths[0].ym.slice(5, 7))} → ${Number(displayMonths[displayMonths.length - 1].ym.slice(5, 7))} 月主力份额迁徙`
      : '全司月度主力份额迁徙'
    ctx.fillStyle = pal.ink
    ctx.font = '600 22px -apple-system, "PingFang SC", sans-serif'
    ctx.fillText(migTitle, 106, 386)

    const rowStep = displayMonths.length > 0 ? Math.min(72, Math.floor(300 / displayMonths.length)) : 72
    const barH = displayMonths.length > 4 ? 16 : 22

    displayMonths.forEach((gm, idx) => {
      const my = 442 + idx * rowStep
      const bw = 470
      const bx = 186
      ctx.fillStyle = pal.soft
      ctx.font = '500 20px Menlo, monospace'
      ctx.fillText(`${gm.ym.slice(5, 7)}月`, 106, my + 7)

      const segs = [
        { w: (gm.gpt_pct / 100) * bw, c: '#DF9158' },
        { w: (gm.deepseek_pct / 100) * bw, c: '#4B8FB0' },
        { w: (gm.claude_pct / 100) * bw, c: '#C87B68' },
        { w: (gm.gemini_pct / 100) * bw, c: '#8288C8' },
      ]
      let curX = bx
      segs.forEach((sg) => {
        if (sg.w < 1.5) return
        rrect(ctx, curX, my - barH / 2, Math.max(4, sg.w - 3), barH, barH / 2)
        ctx.fillStyle = sg.c
        ctx.fill()
        curX += sg.w
      })

      const pairs: Array<[string, number]> = [
        ['GPT', gm.gpt_pct],
        ['DS', gm.deepseek_pct],
        ['CL', gm.claude_pct],
        ['GM', gm.gemini_pct],
      ]
      pairs.sort((a, b) => b[1] - a[1])
      ctx.fillStyle = pal.muted
      ctx.font = '500 18px Menlo, monospace'
      ctx.fillText(`${pairs[0][0]} ${Math.round(pairs[0][1])}%`, bx + bw + 18, my + 7)
    })

    // 2x2 Executive Model Family Data Cards
    const familyOrder: RecapFamily[] = ['GPT', 'DeepSeek', 'Claude', 'Gemini']
    const famByName = new Map(comp.family_totals.map(item => [item.family, item]))
    familyOrder.forEach((fam, i) => {
      const stat = famByName.get(fam) ?? { family: fam, requests: 0, tokens: 0, share_pct: 0 }
      const col = i % 2
      const row = Math.floor(i / 2)
      const cx0 = 824 + col * 362
      const cy0 = 336 + row * 208
      const cw = 342
      const ch = 188

      rrect(ctx, cx0, cy0, cw, ch, 26)
      ctx.fillStyle = pal.panel
      ctx.fill()
      ctx.strokeStyle = pal.panelBorder
      ctx.lineWidth = 2
      ctx.stroke()

      const bStr = fmtTokensHero(stat.tokens)
      const pctStr = fmtSharePct(stat.share_pct)
      const reqStr = fmtFamilyReqsCompact(stat.requests)

      ctx.textAlign = 'left'
      ctx.fillStyle = pal.ink
      ctx.font = '700 22px Menlo, monospace'
      ctx.fillText(fam, cx0 + 26, cy0 + 50)
      const nw = ctx.measureText(fam).width

      ctx.font = '600 17px Menlo, monospace'
      const pw = ctx.measureText(pctStr).width + 20
      rrect(ctx, cx0 + 36 + nw, cy0 + 28, pw, 28, 14)
      ctx.fillStyle = 'rgba(224,125,90,0.16)'
      ctx.fill()
      ctx.fillStyle = pal.accent
      ctx.fillText(pctStr, cx0 + 46 + nw, cy0 + 48)

      // Top-right 52px circular micro-avatar badge
      const avCx = cx0 + cw - 48
      const avCy = cy0 + 48
      const avR = 26
      ctx.save()
      ctx.beginPath()
      ctx.arc(avCx, avCy, avR, 0, Math.PI * 2)
      ctx.fillStyle = isCharcoal ? '#1C1B19' : '#F4F0E8'
      ctx.fill()
      ctx.clip()
      const im = backImgs?.[fam] ?? null
      if (im && im.naturalHeight > 0) {
        const aspect = im.naturalWidth / im.naturalHeight
        const dw = avR * 2.25
        const dh = dw / aspect
        ctx.drawImage(im, avCx - dw / 2, avCy - avR - 2, dw, dh)
      }
      ctx.restore()
      ctx.strokeStyle = pal.panelBorder
      ctx.lineWidth = 2
      ctx.beginPath()
      ctx.arc(avCx, avCy, avR, 0, Math.PI * 2)
      ctx.stroke()

      ctx.fillStyle = pal.ink
      ctx.font = '700 44px "Songti SC", Georgia, serif'
      ctx.fillText(bStr, cx0 + 26, cy0 + 150)

      ctx.textAlign = 'right'
      ctx.fillStyle = pal.muted
      ctx.font = '500 19px Menlo, monospace'
      ctx.fillText(reqStr, cx0 + cw - 26, cy0 + 148)
      ctx.textAlign = 'left'
    })

    // Bottom badge
    const bottomText = rankView.hasUsers && recap.has_data
      ? (rankView.showingExact
          ? `✦ ${fmtInt(recap.personal.rank.total_users)} 人中第 ${recap.personal.rank.exact_rank} 活跃`
          : `✦ ${rankView.primary}`)
      : `Aether ${recap.year} · State of AI`
    ctx.fillStyle = pal.soft
    ctx.font = '600 22px -apple-system, "PingFang SC", sans-serif'
    ctx.fillText(bottomText, 74, H - 86)
  }
}

export async function exportKeepsakePng(options: ExportKeepsakeOptions): Promise<string> {
  const W = 1600
  const H = 1000

  let frontImgs: FrontExportImages | null = null
  let backImgs: BackExportImages | null = null

  // Load only the images needed for the currently exported face
  if (options.isBack) {
    const [gpt, ds, claude, gemini] = await Promise.all([
      loadImageSafe(FAMILY_IDLE_AVATARS.GPT),
      loadImageSafe(FAMILY_IDLE_AVATARS.DeepSeek),
      loadImageSafe(FAMILY_IDLE_AVATARS.Claude),
      loadImageSafe(FAMILY_IDLE_AVATARS.Gemini),
    ])
    backImgs = { GPT: gpt, DeepSeek: ds, Claude: claude, Gemini: gemini }
  } else {
    const primaryKey = resolveCompanionKey(
      options.recap.personal.top_family,
      options.recap.personal.top_model
    )
    const [primary, dsHappy] = await Promise.all([
      loadImageSafe(COMPANION_SPRITES[primaryKey].idle),
      loadImageSafe(COMPANION_SPRITES.deepseek.happy),
    ])
    frontImgs = { primary, dsHappy }
  }

  const canvas = document.createElement('canvas')
  canvas.width = W
  canvas.height = H
  const ctx = canvas.getContext('2d')
  if (!ctx) {
    throw new Error('Canvas 2D context unavailable')
  }

  renderCard05Canvas(ctx, W, H, options, frontImgs, backImgs)

  let dataUrl: string
  try {
    dataUrl = canvas.toDataURL('image/png')
  } catch {
    const cleanCanvas = document.createElement('canvas')
    cleanCanvas.width = W
    cleanCanvas.height = H
    const cleanCtx = cleanCanvas.getContext('2d')
    if (!cleanCtx) throw new Error('Canvas fallback unavailable')
    renderCard05Canvas(cleanCtx, W, H, options, null, null)
    dataUrl = cleanCanvas.toDataURL('image/png')
  }

  const skinTag = options.paper === 'charcoal' ? 'charcoal' : 'cream'
  const filename = options.isBack
    ? `aether-${options.recap.year}-state-of-ai-${skinTag}.png`
    : `aether-${options.recap.year}-keepsake-${skinTag}.png`

  const a = document.createElement('a')
  a.href = dataUrl
  a.download = filename
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  return filename
}
