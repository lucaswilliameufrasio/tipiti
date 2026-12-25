// Turns the engine's block files into what the reader shows: passages that
// can be tapped to hear, corrected and searched. Pure functions only.

/** One word with its time in the recording, in milliseconds. */
export type Word = { t0: number; t1: number; text: string }

/** A block file written by the engine (engine/src/engine.cpp). */
export type BlockFile = {
  version: 1
  index: number
  startMs: number
  endMs: number
  status: 'ok' | 'truncated' | 'silence'
  text: string
  segments: { t0: number; t1: number; text: string; words: [number, number, string][] }[]
}

/**
 * A passage is the unit of reading: a few sentences, usually under 20 seconds
 * and never over 35.
 * Its id is its start time, which stays stable as long as the transcript does,
 * so corrections can be keyed by it.
 */
export type Passage = {
  id: string
  t0: number
  t1: number
  /** Text as transcribed. */
  original: string
  /** Text shown: the correction when there is one. */
  text: string
  edited: boolean
  words: Word[]
}

export type Transcript = {
  passages: Passage[]
  /** Blocks whose decode hit the token cap: some speech may be missing there. */
  truncatedAtMs: number[]
}

export type Edits = Record<string, string>

export type PlanInfo = { totalSamples: number; blocks: number }

export function parsePlan(text: string): PlanInfo | undefined {
  const lines = text.trim().split('\n')
  if (lines[0] !== 'tipiti-plan 1') {
    return undefined
  }
  const samples = /^samples (\d+)$/.exec(lines[1] ?? '')
  if (samples === null) {
    return undefined
  }
  return { totalSamples: Number(samples[1]), blocks: lines.length - 2 }
}

export function parseBlock(text: string): BlockFile | undefined {
  try {
    const value = JSON.parse(text) as BlockFile
    if (value.version !== 1 || !Array.isArray(value.segments)) {
      return undefined
    }
    return value
  } catch {
    return undefined
  }
}

const SOFT_PASSAGE_MS = 20_000 // past this, a comma is enough to end a passage
const MAX_PASSAGE_MS = 35_000 // hard cap
const PAUSE_MS = 1_500
const SENTENCE_END = /[.!?…]["”')\]]*$/
const CLAUSE_END = /[,;:]$/

/** Words of all blocks, in order. Blocks may arrive in any order. */
export function wordsOf(blocks: BlockFile[]): Word[] {
  const ordered = [...blocks].sort((a, b) => a.index - b.index)
  const words: Word[] = []
  for (const block of ordered) {
    for (const segment of block.segments) {
      if (segment.words.length === 0 && segment.text.trim() !== '') {
        // No word timing: keep the text as one word spanning the segment.
        words.push({ t0: segment.t0, t1: segment.t1, text: segment.text.trim() })
        continue
      }
      for (const [t0, t1, text] of segment.words) {
        if (text.trim() !== '') {
          words.push({ t0, t1, text: text.trim() })
        }
      }
    }
  }
  return words
}

/**
 * Groups words into passages. A passage ends after a sentence once it is
 * long enough, at a long pause, after a comma once past SOFT_PASSAGE_MS, or when it would pass MAX_PASSAGE_MS.
 */
export function passagesOf(words: Word[], edits: Edits = {}): Passage[] {
  const passages: Passage[] = []
  let current: Word[] = []
  const flush = () => {
    if (current.length === 0) {
      return
    }
    const t0 = current[0]!.t0
    const t1 = current[current.length - 1]!.t1
    const original = current.map((w) => w.text).join(' ')
    const id = String(t0)
    const edit = edits[id]
    passages.push({
      id,
      t0,
      t1,
      original,
      text: edit ?? original,
      edited: edit !== undefined && edit !== original,
      words: current,
    })
    current = []
  }
  for (const word of words) {
    const previous = current[current.length - 1]
    if (previous !== undefined) {
      const gap = word.t0 - previous.t1
      const length = word.t1 - current[0]!.t0
      const sentenceDone = SENTENCE_END.test(previous.text)
      const sofar = previous.t1 - current[0]!.t0
      const clauseDone = CLAUSE_END.test(previous.text)
      if (
        gap >= PAUSE_MS ||
        length > MAX_PASSAGE_MS ||
        (sentenceDone && sofar >= 8_000) ||
        (clauseDone && sofar >= SOFT_PASSAGE_MS)
      ) {
        flush()
      }
    }
    current.push(word)
  }
  flush()
  return passages
}

export function buildTranscript(blocks: BlockFile[], edits: Edits = {}): Transcript {
  return {
    passages: passagesOf(wordsOf(blocks), edits),
    truncatedAtMs: blocks.filter((b) => b.status === 'truncated').map((b) => b.startMs).sort((a, b) => a - b),
  }
}

/** Records a correction; an edit equal to the original removes it. */
export function applyEdit(edits: Edits, passage: Passage, text: string): Edits {
  const next = { ...edits }
  const cleaned = text.replace(/\s+/g, ' ').trim()
  if (cleaned === passage.original || cleaned === '') {
    delete next[passage.id]
  } else {
    next[passage.id] = cleaned
  }
  return next
}

/** Index of the passage playing at `ms`, or -1. */
export function passageAt(passages: Passage[], ms: number): number {
  let lo = 0
  let hi = passages.length - 1
  let found = -1
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    if (passages[mid]!.t0 <= ms) {
      found = mid
      lo = mid + 1
    } else {
      hi = mid - 1
    }
  }
  return found
}
