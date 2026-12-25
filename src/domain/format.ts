/** 0:14:22 for player and passages; 14:22 under an hour when short is set. */
export function clock(ms: number, short = false): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  const mm = String(m).padStart(2, '0')
  const ss = String(s).padStart(2, '0')
  if (short && h === 0) {
    return `${m}:${ss}`
  }
  return `${h}:${mm}:${ss}`
}

/** 01:12:48, the recording timer. */
export function timer(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const h = String(Math.floor(total / 3600)).padStart(2, '0')
  const m = String(Math.floor((total % 3600) / 60)).padStart(2, '0')
  const s = String(total % 60).padStart(2, '0')
  return `${h}:${m}:${s}`
}

/** "1 h 32 min", "12 min", "40 s". */
export function duration(ms: number): string {
  const total = Math.round(ms / 1000)
  if (total < 60) {
    return `${total} s`
  }
  const minutes = Math.round(total / 60)
  const h = Math.floor(minutes / 60)
  const m = minutes % 60
  if (h === 0) {
    return `${m} min`
  }
  return m === 0 ? `${h} h` : `${h} h ${m} min`
}

/** Megabytes with a comma, the way it is written in Brazil: "527,8 MB". */
export function megabytes(bytes: number): string {
  const mb = bytes / 1_000_000
  const text = mb >= 100 ? Math.round(mb).toString() : mb.toFixed(1).replace('.', ',')
  return `${text} MB`
}

/** Bytes per millisecond of recorded audio: 16 kHz, 16-bit mono. */
export const AUDIO_BYTES_PER_MS = 32

/** Recording time that fits in freeBytes, keeping a reserve for the system. */
export function recordableMs(freeBytes: number, reserveBytes = 64 * 1024 * 1024): number {
  return Math.max(0, (freeBytes - reserveBytes) / AUDIO_BYTES_PER_MS)
}

/** "24/12/2026 às 21:05". */
export function dateTime(epochMs: number): string {
  const d = new Date(epochMs)
  const dd = String(d.getDate()).padStart(2, '0')
  const mo = String(d.getMonth() + 1).padStart(2, '0')
  const hh = String(d.getHours()).padStart(2, '0')
  const mi = String(d.getMinutes()).padStart(2, '0')
  return `${dd}/${mo}/${d.getFullYear()} às ${hh}:${mi}`
}

/** Joins hard-wrapped lines into paragraphs so licence texts read well on a
 * narrow screen. Blank lines, list items and indented lines keep their breaks. */
export function reflow(text: string): string {
  return text
    .replace(/\r\n/g, '\n')
    .split(/\n{2,}/)
    .map((para) =>
      para
        .split('\n')
        .reduce((out, line, i) => {
          if (i === 0) {
            return line
          }
          const keep = /^\s+\S|^\s*([-*•]|\d+\.|\([a-z0-9]\))\s/.test(line)
          return keep ? `${out}\n${line}` : `${out} ${line.trim()}`
        }, ''),
    )
    .join('\n\n')
}
