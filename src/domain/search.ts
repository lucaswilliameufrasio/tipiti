import type { Passage } from './transcript'

/** Lowercase without accents, so "funcao" finds "função". Keeps length 1:1. */
export function fold(text: string): string {
  let out = ''
  for (const ch of text.toLowerCase()) {
    const base = ch.normalize('NFD').replace(/[\u0300-\u036f]/g, '')
    out += base.length === 1 ? base : ch
  }
  return out
}

export type Match = { passageIndex: number; start: number; end: number }

/** Every occurrence of the query in the shown text of each passage. */
export function search(passages: Passage[], query: string): Match[] {
  const q = fold(query.trim())
  if (q.length < 2) {
    return []
  }
  const matches: Match[] = []
  passages.forEach((passage, passageIndex) => {
    const hay = fold(passage.text)
    let from = 0
    while (true) {
      const at = hay.indexOf(q, from)
      if (at < 0) {
        break
      }
      matches.push({ passageIndex, start: at, end: at + q.length })
      from = at + q.length
    }
  })
  return matches
}
