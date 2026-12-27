import { describe, expect, test } from 'bun:test'
import { cuesOf, fileName, toMarkdown, toSrt, toTxt } from './export'
import { needsScroll } from './follow'
import { clock, duration, megabytes, recordableMs, reflow, timer } from './format'
import { defaultTitle, newRecordingId, parseMeta, statusLabel, summarize, type RecordingFiles } from './recordings'
import { fold, search } from './search'
import { seekAt, skip } from './seek'
import {
  applyEdit,
  buildTranscript,
  parseBlock,
  parsePlan,
  passageAt,
  passagesOf,
  type BlockFile,
  type Word,
} from './transcript'

function block(index: number, words: [number, number, string][], status: BlockFile['status'] = 'ok'): BlockFile {
  const t0 = words[0]?.[0] ?? index * 60_000
  const t1 = words[words.length - 1]?.[1] ?? t0
  return {
    version: 1,
    index,
    startMs: index * 60_000,
    endMs: (index + 1) * 60_000,
    status,
    text: words.map((w) => w[2]).join(' '),
    segments: [{ t0, t1, text: words.map((w) => w[2]).join(' '), words }],
  }
}

const sample: [number, number, string][] = [
  [0, 300, 'Hoje'],
  [300, 650, 'a'],
  [650, 900, 'aula'],
  [900, 1400, 'é'],
  [1400, 2100, 'sobre'],
  [2100, 2900, 'funções.'],
  [5000, 5400, 'Depois'], // 2.1 s pause: new passage
  [5400, 5800, 'vem'],
  [5800, 6500, 'derivada.'],
]

describe('transcript', () => {
  test('parses the engine plan and block files', () => {
    expect(parsePlan('tipiti-plan 1\nsamples 224384\n0 224384\n')).toEqual({ totalSamples: 224384, blocks: 1 })
    expect(parsePlan('outra coisa')).toBeUndefined()
    const json = JSON.stringify(block(0, sample))
    expect(parseBlock(json)?.segments[0]?.words.length).toBe(9)
    expect(parseBlock('{quebrado')).toBeUndefined()
    expect(parseBlock('{"version":2,"segments":[]}')).toBeUndefined()
  })

  test('splits passages at long pauses and keeps word times', () => {
    const t = buildTranscript([block(0, sample)])
    expect(t.passages.map((p) => p.text)).toEqual(['Hoje a aula é sobre funções.', 'Depois vem derivada.'])
    expect(t.passages[1]!.t0).toBe(5000)
    expect(t.passages[1]!.id).toBe('5000')
  })

  test('orders blocks by index and records truncated blocks', () => {
    const b0 = block(0, [[100, 400, 'um.']])
    const b1 = block(1, [[60_100, 60_400, 'dois.']], 'truncated')
    const t = buildTranscript([b1, b0])
    expect(t.passages.map((p) => p.text)).toEqual(['um.', 'dois.'])
    expect(t.truncatedAtMs).toEqual([60_000])
  })

  test('never lets a passage run past 35 s', () => {
    const words: Word[] = []
    for (let i = 0; i < 100; i++) {
      words.push({ t0: i * 500, t1: i * 500 + 400, text: `p${i}` })
    }
    for (const p of passagesOf(words)) {
      expect(p.t1 - p.t0).toBeLessThanOrEqual(35_000)
    }
  })

  test('past 20 s a comma ends the passage', () => {
    const words: Word[] = []
    for (let i = 0; i < 60; i++) {
      words.push({ t0: i * 500, t1: i * 500 + 400, text: i === 45 ? 'vírgula,' : `p${i}` })
    }
    const ps = passagesOf(words)
    expect(ps[0]!.words[ps[0]!.words.length - 1]!.text).toBe('vírgula,')
  })

  test('subtitles do not leave a lone short word at the end', () => {
    const texts = 'Pelo convite que me enseja a honra e o privilégio de tomar parte'.split(' ')
    const words: Word[] = texts.map((text, i) => ({ t0: 1_110 + i * 500, t1: 1_110 + i * 500 + 400, text }))
    const p = passagesOf(words)
    const cues = cuesOf(p)
    expect(cues.length).toBe(2)
    for (const c of cues) {
      expect(c.text.split(' ').length).toBeGreaterThan(3)
      expect(c.t1 - c.t0).toBeLessThanOrEqual(6_000)
    }
  })

  test('licence text is reflowed into paragraphs', () => {
    expect(reflow('Permission is granted, to any\nperson obtaining a copy\n\n1. Keep this\n2. And this')).toBe(
      'Permission is granted, to any person obtaining a copy\n\n1. Keep this\n2. And this',
    )
  })

  test('applies, keeps and removes corrections', () => {
    const t = buildTranscript([block(0, sample)])
    const p = t.passages[0]!
    let edits = applyEdit({}, p, '  Hoje a aula é sobre   funções afins. ')
    expect(edits).toEqual({ '0': 'Hoje a aula é sobre funções afins.' })
    const again = buildTranscript([block(0, sample)], edits)
    expect(again.passages[0]!.edited).toBe(true)
    expect(again.passages[0]!.text).toBe('Hoje a aula é sobre funções afins.')
    expect(again.passages[0]!.original).toBe('Hoje a aula é sobre funções.')
    edits = applyEdit(edits, again.passages[0]!, 'Hoje a aula é sobre funções.')
    expect(edits).toEqual({})
  })

  test('finds the passage playing at a time', () => {
    const t = buildTranscript([block(0, sample)])
    expect(passageAt(t.passages, 0)).toBe(0)
    expect(passageAt(t.passages, 4000)).toBe(0)
    expect(passageAt(t.passages, 5000)).toBe(1)
    expect(passageAt([], 10)).toBe(-1)
  })
})

describe('search', () => {
  test('folds accents and case without changing length', () => {
    expect(fold('Função AÇÃO')).toBe('funcao acao')
    expect(fold('Função').length).toBe('Função'.length)
  })

  test('finds every occurrence and ignores one-letter queries', () => {
    const t = buildTranscript([block(0, sample)])
    expect(search(t.passages, 'funcoes')).toEqual([{ passageIndex: 0, start: 20, end: 27 }])
    expect(search(t.passages, 'a')).toEqual([])
    expect(search(t.passages, 'de').map((m) => m.passageIndex)).toEqual([1, 1])
  })

  test('searches the corrected text', () => {
    const edits = { '5000': 'Depois vem a integral.' }
    const t = buildTranscript([block(0, sample)], edits)
    expect(search(t.passages, 'integral')).toHaveLength(1)
    expect(search(t.passages, 'derivada')).toHaveLength(0)
  })
})

describe('export', () => {
  const t = buildTranscript([block(0, sample)])

  test('plain text and markdown', () => {
    expect(toTxt('Aula 1', t.passages)).toBe('Aula 1\n\nHoje a aula é sobre funções.\n\nDepois vem derivada.\n')
    const md = toMarkdown('Aula 1', t.passages, 'Gravada em 24/12/2026')
    expect(md).toContain('# Aula 1')
    expect(md).toContain('**[0:00:05]** Depois vem derivada.')
  })

  test('SRT has numbered cues with comma milliseconds', () => {
    const srt = toSrt(t.passages)
    expect(srt.startsWith('1\n00:00:00,000 --> 00:00:02,900\nHoje a aula é sobre funções.\n')).toBe(true)
    expect(srt).toContain('2\n00:00:05,000 --> 00:00:06,500\nDepois vem derivada.')
  })

  test('cues stay short and edited passages spread over their span', () => {
    const words: Word[] = []
    for (let i = 0; i < 40; i++) {
      words.push({ t0: i * 400, t1: i * 400 + 350, text: 'palavra' })
    }
    for (const c of cuesOf(passagesOf(words))) {
      expect(c.t1 - c.t0).toBeLessThanOrEqual(6_000)
      expect(c.text.length).toBeLessThanOrEqual(84)
    }
    const edited = buildTranscript([block(0, sample)], { '0': 'Texto corrigido.' })
    const cues = cuesOf(edited.passages)
    expect(cues[0]).toEqual({ t0: 0, t1: 2900, text: 'Texto corrigido.' })
  })

  test('safe file names', () => {
    expect(fileName('Aula 7 — séries de Taylor!', 'srt')).toBe('aula-7-series-de-taylor.srt')
    expect(fileName('///', 'txt')).toBe('transcricao.txt')
  })
})

describe('seek', () => {
  test('finger position to time, kept inside the recording', () => {
    expect(seekAt(150, 300, 60_000)).toBe(30_000)
    expect(seekAt(-20, 300, 60_000)).toBe(0)
    expect(seekAt(420, 300, 60_000)).toBe(60_000)
    expect(seekAt(10, 0, 60_000)).toBe(0)
  })

  test('skips stop at the start and at the end', () => {
    expect(skip(4_000, -10_000, 60_000)).toBe(0)
    expect(skip(55_000, 10_000, 60_000)).toBe(60_000)
    expect(skip(20_000, 10_000, 60_000)).toBe(30_000)
  })
})

describe('follow', () => {
  const list = { top: 200, bottom: 800 }
  test('scrolls only when the passage is not readable on screen', () => {
    expect(needsScroll({ top: 300, bottom: 400 }, list)).toBe(false)
    expect(needsScroll({ top: 750, bottom: 850 }, list)).toBe(true)
    expect(needsScroll({ top: 150, bottom: 260 }, list)).toBe(true)
    expect(needsScroll({ top: 900, bottom: 990 }, list)).toBe(true)
    expect(needsScroll(undefined, list)).toBe(true)
  })

  test('a passage taller than the list only needs its start on screen', () => {
    expect(needsScroll({ top: 200, bottom: 1100 }, list)).toBe(false)
  })
})

describe('format', () => {
  test('clocks and durations', () => {
    expect(clock(862_000)).toBe('0:14:22')
    expect(clock(62_000, true)).toBe('1:02')
    expect(timer(4_368_000)).toBe('01:12:48')
    expect(duration(40_000)).toBe('40 s')
    expect(duration(5_520_000)).toBe('1 h 32 min')
    expect(duration(7_200_000)).toBe('2 h')
    expect(megabytes(527_797_280)).toBe('528 MB')
    expect(megabytes(12_345_678)).toBe('12,3 MB')
  })

  test('recordable time from free space', () => {
    // 1 GB free, 64 MiB reserve, 32 bytes per ms.
    expect(Math.round(recordableMs(1_000_000_000) / 60_000)).toBe(486)
    expect(recordableMs(1000)).toBe(0)
  })
})

describe('recordings', () => {
  const base: RecordingFiles = {
    meta: { version: 1, id: 'r', title: 'Aula', createdAt: 1 },
    entries: ['recording.json', 'mic-0000.pcm'],
    transcriptEntries: [],
    planText: undefined,
    audioBytes: 32 * 90_000,
  }
  const none = { recordingId: undefined, transcribingId: undefined }

  test('ids are sortable and safe for the native side', () => {
    const id = newRecordingId(new Date(2026, 11, 24, 21, 5, 9).getTime(), () => 0.5)
    expect(id).toMatch(/^20261224-210509-[a-z0-9]{4}$/)
    expect(defaultTitle(new Date(2026, 11, 24, 21, 5).getTime())).toBe('Gravação de 24/12 às 21:05')
  })

  test('phases from the files on disk', () => {
    expect(summarize('r', base, none).phase).toBe('untranscribed')
    expect(summarize('r', base, none).durationMs).toBe(90_000)
    expect(summarize('r', base, { recordingId: 'r', transcribingId: undefined }).phase).toBe('recording')
    const locked = { ...base, entries: [...base.entries, 'recording.lock'] }
    expect(summarize('r', locked, none)).toMatchObject({ phase: 'untranscribed', interrupted: true })
    expect(statusLabel(summarize('r', locked, none))).toBe('Gravação interrompida — áudio salvo')
    expect(summarize('r', locked, { recordingId: 'r', transcribingId: undefined }).interrupted).toBe(false)
    const plan = 'tipiti-plan 1\nsamples 10\n0 5\n5 10\n'
    const half = { ...base, planText: plan, transcriptEntries: ['plan.txt', 'block-0000.json'] }
    expect(summarize('r', half, none)).toMatchObject({ phase: 'partial', blocksDone: 1, blocksTotal: 2 })
    const done = { ...half, transcriptEntries: [...half.transcriptEntries, 'block-0001.json'] }
    expect(summarize('r', done, none).phase).toBe('transcribed')
    // A recording killed mid-way and then fully transcribed is transcribed.
    const lockedDone = { ...done, entries: [...done.entries, 'recording.lock'] }
    expect(summarize('r', lockedDone, none)).toMatchObject({ phase: 'transcribed', interrupted: true })
    expect(statusLabel(summarize('r', half, none))).toBe('Transcrição pela metade · 1/2 partes')
    expect(summarize('r', half, { recordingId: undefined, transcribingId: 'r' }).phase).toBe('transcribing')
  })

  test('meta parsing rejects foreign files', () => {
    expect(parseMeta('{"version":1,"id":"a","title":"t","createdAt":1}')?.title).toBe('t')
    expect(parseMeta('{"id":"a"}')).toBeUndefined()
    expect(parseMeta('nada')).toBeUndefined()
    expect(parseMeta(undefined)).toBeUndefined()
  })
})
