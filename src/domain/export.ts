import { clock } from './format'
import type { Passage, Word } from './transcript'

export type ExportFormat = 'txt' | 'md' | 'srt'

export const EXPORT_MIME: Record<ExportFormat, string> = {
  txt: 'text/plain',
  md: 'text/markdown',
  srt: 'application/x-subrip',
}

export function fileName(title: string, format: ExportFormat): string {
  const base =
    title
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .replace(/[^A-Za-z0-9 _-]+/g, '')
      .trim()
      .replace(/\s+/g, '-')
      .toLowerCase()
      .slice(0, 60) || 'transcricao'
  return `${base}.${format}`
}

/** Plain text, one passage per paragraph. */
export function toTxt(title: string, passages: Passage[]): string {
  return `${title}\n\n${passages.map((p) => p.text).join('\n\n')}\n`
}

/** Markdown with a timestamp on every passage. */
export function toMarkdown(title: string, passages: Passage[], meta: string): string {
  const body = passages.map((p) => `**[${clock(p.t0)}]** ${p.text}`).join('\n\n')
  return `# ${title}\n\n_${meta}_\n\n${body}\n`
}

function srtTime(ms: number): string {
  const t = Math.max(0, Math.round(ms))
  const h = String(Math.floor(t / 3_600_000)).padStart(2, '0')
  const m = String(Math.floor((t % 3_600_000) / 60_000)).padStart(2, '0')
  const s = String(Math.floor((t % 60_000) / 1000)).padStart(2, '0')
  const f = String(t % 1000).padStart(3, '0')
  return `${h}:${m}:${s},${f}`
}

const MAX_CUE_MS = 6_000
const MAX_CUE_CHARS = 84

type Cue = { t0: number; t1: number; text: string }

/**
 * Subtitle cues of at most ~6 s and two lines. An edited passage has no word
 * timing for its new words, so it is spread over its own time span.
 */
export function cuesOf(passages: Passage[]): Cue[] {
  const cues: Cue[] = []
  for (const p of passages) {
    if (p.edited) {
      const parts = splitText(p.text, MAX_CUE_CHARS)
      const span = (p.t1 - p.t0) / parts.length
      parts.forEach((text, i) => cues.push({ t0: p.t0 + i * span, t1: p.t0 + (i + 1) * span, text }))
      continue
    }
    const groups: Word[][] = []
    let current: Word[] = []
    for (const w of p.words) {
      const text = [...current.map((c) => c.text), w.text].join(' ')
      if (current.length > 0 && (w.t1 - current[0]!.t0 > MAX_CUE_MS || text.length > MAX_CUE_CHARS)) {
        groups.push(current)
        current = []
      }
      current.push(w)
    }
    if (current.length > 0) {
      groups.push(current)
    }
    rebalanceTail(groups)
    for (const g of groups) {
      cues.push({ t0: g[0]!.t0, t1: g[g.length - 1]!.t1, text: g.map((w) => w.text).join(' ') })
    }
  }
  return cues
}

const fits = (g: Word[]) =>
  g.length > 0 && g[g.length - 1]!.t1 - g[0]!.t0 <= MAX_CUE_MS && g.map((w) => w.text).join(' ').length <= MAX_CUE_CHARS

/** Greedy filling can leave a last cue of one short word ("parte"). Re-split
 * the last two groups at the point that makes them most even and still fits. */
function rebalanceTail(groups: Word[][]): void {
  if (groups.length < 2) {
    return
  }
  const a = groups[groups.length - 2]!
  const b = groups[groups.length - 1]!
  const chars = (g: Word[]) => g.map((w) => w.text).join(' ').length
  if (b[b.length - 1]!.t1 - b[0]!.t0 >= 1_500 && chars(b) >= 20) {
    return
  }
  const all = [...a, ...b]
  let best = a.length
  let bestScore = Math.abs(chars(a) - chars(b))
  for (let cut = 1; cut < all.length; cut++) {
    const left = all.slice(0, cut)
    const right = all.slice(cut)
    if (!fits(left) || !fits(right)) {
      continue
    }
    const score = Math.abs(chars(left) - chars(right))
    if (score < bestScore) {
      best = cut
      bestScore = score
    }
  }
  groups.splice(groups.length - 2, 2, all.slice(0, best), all.slice(best))
}

function splitText(text: string, max: number): string[] {
  const words = text.split(' ')
  const parts: string[] = []
  let line = ''
  for (const w of words) {
    if (line !== '' && (line + ' ' + w).length > max) {
      parts.push(line)
      line = w
    } else {
      line = line === '' ? w : `${line} ${w}`
    }
  }
  if (line !== '') {
    parts.push(line)
  }
  return parts.length > 0 ? parts : ['']
}

/** Breaks a cue into two balanced lines when it is long. */
function twoLines(text: string): string {
  if (text.length <= 42) {
    return text
  }
  const mid = text.length / 2
  let best = -1
  for (let i = 0; i < text.length; i++) {
    if (text[i] === ' ' && (best < 0 || Math.abs(i - mid) < Math.abs(best - mid))) {
      best = i
    }
  }
  return best < 0 ? text : `${text.slice(0, best)}\n${text.slice(best + 1)}`
}

export function toSrt(passages: Passage[]): string {
  return cuesOf(passages)
    .map((c, i) => `${i + 1}\n${srtTime(c.t0)} --> ${srtTime(Math.max(c.t1, c.t0 + 300))}\n${twoLines(c.text)}\n`)
    .join('\n')
}
