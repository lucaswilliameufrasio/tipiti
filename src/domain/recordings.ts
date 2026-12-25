// What a recording is and which state it is in, derived from its directory
// (docs/formato-gravacao.md). No I/O here: the app layer reads the files.

export type RecordingMeta = {
  version: 1
  id: string
  title: string
  createdAt: number
}

export type RecordingFiles = {
  meta: RecordingMeta | undefined
  /** Names in the recording directory. */
  entries: string[]
  /** Names in transcript/, empty when it does not exist. */
  transcriptEntries: string[]
  /** Content of transcript/plan.txt, if any. */
  planText: string | undefined
  /** Total size of the mic-*.pcm files. */
  audioBytes: number
}

export type RecordingPhase =
  | 'recording' // the microphone service is writing it now
  | 'untranscribed'
  | 'transcribing'
  | 'partial' // some blocks done, stopped or failed before the end
  | 'transcribed'

export type RecordingSummary = {
  id: string
  title: string
  createdAt: number
  durationMs: number
  phase: RecordingPhase
  /** A lock was left behind: the app died while recording. The audio up to
   * that point is on disk; this says nothing about the transcript. */
  interrupted: boolean
  blocksDone: number
  blocksTotal: number
}

export const BYTES_PER_MS = 32

export function newRecordingId(now: number, random: () => number = Math.random): string {
  const d = new Date(now)
  const stamp =
    `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, '0')}${String(d.getDate()).padStart(2, '0')}` +
    `-${String(d.getHours()).padStart(2, '0')}${String(d.getMinutes()).padStart(2, '0')}${String(d.getSeconds()).padStart(2, '0')}`
  const suffix = Math.floor(random() * 36 ** 4).toString(36).padStart(4, '0')
  return `${stamp}-${suffix}`
}

export function defaultTitle(now: number): string {
  const d = new Date(now)
  const dd = String(d.getDate()).padStart(2, '0')
  const mo = String(d.getMonth() + 1).padStart(2, '0')
  const hh = String(d.getHours()).padStart(2, '0')
  const mi = String(d.getMinutes()).padStart(2, '0')
  return `Gravação de ${dd}/${mo} às ${hh}:${mi}`
}

export function parseMeta(text: string | undefined): RecordingMeta | undefined {
  if (text === undefined) {
    return undefined
  }
  try {
    const v = JSON.parse(text) as RecordingMeta
    if (v.version !== 1 || typeof v.id !== 'string' || typeof v.title !== 'string') {
      return undefined
    }
    return v
  } catch {
    return undefined
  }
}

export function isSegment(name: string): boolean {
  return /^mic-\d{4}\.pcm$/.test(name)
}

export function blockNames(entries: string[]): string[] {
  return entries.filter((n) => /^block-\d{4}\.json$/.test(n)).sort()
}

export function summarize(
  id: string,
  files: RecordingFiles,
  live: { recordingId: string | undefined; transcribingId: string | undefined },
): RecordingSummary {
  const blocksDone = blockNames(files.transcriptEntries).length
  let blocksTotal = 0
  if (files.planText !== undefined) {
    const lines = files.planText.trim().split('\n')
    blocksTotal = lines[0] === 'tipiti-plan 1' ? Math.max(0, lines.length - 2) : 0
  }
  let phase: RecordingPhase
  if (live.recordingId === id) {
    phase = 'recording'
  } else if (live.transcribingId === id) {
    phase = 'transcribing'
  } else if (blocksTotal > 0 && blocksDone >= blocksTotal) {
    phase = 'transcribed'
  } else if (blocksDone > 0) {
    phase = 'partial'
  } else {
    phase = 'untranscribed'
  }
  return {
    id,
    title: files.meta?.title ?? 'Gravação sem título',
    createdAt: files.meta?.createdAt ?? 0,
    durationMs: Math.floor(files.audioBytes / BYTES_PER_MS),
    phase,
    interrupted: phase !== 'recording' && files.entries.includes('recording.lock'),
    blocksDone,
    blocksTotal,
  }
}

/** What the list shows under a recording's title. */
export function statusLabel(r: RecordingSummary): string {
  if (r.interrupted && r.phase === 'untranscribed') {
    return 'Gravação interrompida — áudio salvo'
  }
  if (r.phase === 'partial' || r.phase === 'transcribing') {
    return `${PHASE_LABEL[r.phase]} · ${r.blocksDone}/${r.blocksTotal || '?'} partes`
  }
  return PHASE_LABEL[r.phase]
}

export const PHASE_LABEL: Record<RecordingPhase, string> = {
  recording: 'Gravando agora',
  untranscribed: 'Ainda não transcrita',
  transcribing: 'Transcrevendo',
  partial: 'Transcrição pela metade',
  transcribed: 'Transcrita no aparelho',
}
