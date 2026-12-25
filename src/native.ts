// App-side access to the native module and the files of each recording.
import { useEffect, useRef, useState } from 'react'
import { Tipiti } from 'app-tipiti'
import {
  blockNames,
  isSegment,
  parseMeta,
  summarize,
  type RecordingMeta,
  type RecordingSummary,
} from './domain/recordings'
import { buildTranscript, parseBlock, type BlockFile, type Edits, type Transcript } from './domain/transcript'

export const native = new Tipiti()

export const root = () => native.recordingsDir()
export const dirOf = (id: string) => `${root()}/${id}`

function readJson<T>(path: string): T | undefined {
  const text = native.readText(path)
  if (text === undefined) {
    return undefined
  }
  try {
    return JSON.parse(text) as T
  } catch {
    return undefined
  }
}

export function listRecordings(): RecordingSummary[] {
  const recorder = native.recorderStatus()
  const job = native.jobStatus()
  const live = {
    recordingId: recorder.state === 'recording' ? recorder.recordingId : undefined,
    transcribingId: job.state === 'running' ? job.recordingId : undefined,
  }
  const out: RecordingSummary[] = []
  for (const id of native.listDir(root())) {
    const dir = dirOf(id)
    const entries = native.listDir(dir)
    if (!entries.includes('recording.json') && !entries.some(isSegment)) {
      continue
    }
    const transcriptEntries = entries.includes('transcript') ? native.listDir(`${dir}/transcript`) : []
    const audioBytes = entries.filter(isSegment).reduce((sum, name) => sum + native.pathSize(`${dir}/${name}`), 0)
    out.push(
      summarize(
        id,
        {
          meta: parseMeta(native.readText(`${dir}/recording.json`)),
          entries,
          transcriptEntries,
          planText: transcriptEntries.includes('plan.txt') ? native.readText(`${dir}/transcript/plan.txt`) : undefined,
          audioBytes,
        },
        live,
      ),
    )
  }
  return out.sort((a, b) => b.createdAt - a.createdAt || b.id.localeCompare(a.id))
}

export function getRecording(id: string): RecordingSummary | undefined {
  return listRecordings().find((r) => r.id === id)
}

export function createRecording(meta: RecordingMeta) {
  native.writeText(`${dirOf(meta.id)}/recording.json`, JSON.stringify(meta))
}

export function renameRecording(id: string, title: string) {
  const meta = parseMeta(native.readText(`${dirOf(id)}/recording.json`))
  if (meta !== undefined) {
    native.writeText(`${dirOf(id)}/recording.json`, JSON.stringify({ ...meta, title }))
  }
}

export function readEdits(id: string): Edits {
  return readJson<Edits>(`${dirOf(id)}/edits.json`) ?? {}
}

export function writeEdits(id: string, edits: Edits) {
  native.writeText(`${dirOf(id)}/edits.json`, JSON.stringify(edits))
}

export function readTranscript(id: string): Transcript {
  const dir = `${dirOf(id)}/transcript`
  const blocks: BlockFile[] = []
  for (const name of blockNames(native.listDir(dir))) {
    const block = parseBlock(native.readText(`${dir}/${name}`) ?? '')
    if (block !== undefined) {
      blocks.push(block)
    }
  }
  return buildTranscript(blocks, readEdits(id))
}

/** Deletes a recording: audio, transcript and corrections. */
export function deleteRecording(id: string) {
  native.deletePath(dirOf(id))
}

// --- settings -------------------------------------------------------------

type Settings = { consentSeen?: boolean }

const settingsPath = () => `${root()}/../settings.json`

export function readSettings(): Settings {
  return readJson<Settings>(settingsPath()) ?? {}
}

export function writeSettings(next: Settings) {
  native.writeText(settingsPath(), JSON.stringify({ ...readSettings(), ...next }))
}

// --- polling ---------------------------------------------------------------

/** Re-reads a synchronous native getter every `ms` while mounted. */
export function usePoll<T>(read: () => T, ms: number): T {
  const [value, setValue] = useState(read)
  const readRef = useRef(read)
  readRef.current = read
  useEffect(() => {
    const timer = setInterval(() => setValue(readRef.current()), ms)
    return () => clearInterval(timer)
  }, [ms])
  return value
}
