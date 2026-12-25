import { Android, iOS, type HybridObject } from 'nitro-core'

export * from '#nitro/Tipiti'

export type MicPermission = 'granted' | 'denied' | 'blocked' | 'undetermined'

export type RecorderState = 'idle' | 'recording' | 'error'

export interface RecorderStatus {
  state: RecorderState
  /** Recording directory name while recording, else the last one. */
  recordingId: string
  elapsedMs: number
  /** Peak level of the last 100 ms, 0..1. */
  level: number
  /** Bytes free where recordings are stored. */
  freeBytes: number
  error: string
}

export type ModelState = 'missing' | 'downloading' | 'verifying' | 'ready' | 'error'

export interface ModelStatus {
  state: ModelState
  path: string
  downloadedBytes: number
  totalBytes: number
  error: string
}

export type JobState = 'idle' | 'running' | 'done' | 'cancelled' | 'error'

export interface JobStatus {
  state: JobState
  recordingId: string
  doneMs: number
  totalMs: number
  blocksDone: number
  blocksTotal: number
  error: string
}

export interface PlayerStatus {
  playing: boolean
  recordingId: string
  positionMs: number
  durationMs: number
}

/**
 * Everything native the app needs. Long work runs in Android foreground
 * services and keeps going with the screen locked; JavaScript polls the
 * status getters (cheap, synchronous) to draw progress.
 *
 * Audio is never deleted here except by deletePath on a path the app built.
 */
@iOS({ language: 'swift', implementation: { className: 'HybridTipiti' } })
@Android({ language: 'kotlin', implementation: { className: 'HybridTipiti' } })
export declare class Tipiti extends HybridObject {
  public constructor()

  /** Absolute directory that holds one sub-directory per recording. */
  recordingsDir(): string

  micPermission(): MicPermission
  /** Asks for RECORD_AUDIO and, on Android 13+, POST_NOTIFICATIONS. */
  requestMicPermission(): Promise<MicPermission>

  /** Starts the microphone foreground service writing into recordingsDir/id. */
  startRecording(recordingId: string): Promise<void>
  stopRecording(): Promise<void>
  recorderStatus(): RecorderStatus

  modelStatus(): ModelStatus
  /** Resumable download with SHA-256 check. Does nothing if already running. */
  downloadModel(url: string, sha256: string, totalBytes: number): void
  cancelModelDownload(): void
  /** System file picker; copies the chosen file and checks its SHA-256. */
  importModel(sha256: string): Promise<boolean>
  deleteModel(): void

  /** Starts (or resumes) transcription of one recording in a foreground service. */
  startTranscription(recordingId: string): void
  cancelTranscription(): void
  jobStatus(): JobStatus

  play(recordingId: string, fromMs: number): void
  pause(): void
  playerStatus(): PlayerStatus

  /** UTF-8 text file helpers, all paths absolute. writeText is atomic. */
  readText(path: string): string | undefined
  writeText(path: string, content: string): void
  listDir(path: string): string[]
  deletePath(path: string): void
  pathSize(path: string): number

  shareText(filename: string, content: string, mimeType: string): Promise<void>
}
