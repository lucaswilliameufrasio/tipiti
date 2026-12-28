import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { List, ListDataSource, Text, TextInput, useViewSize, View, type ListRenderers, type ViewRef } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav, RouteOf } from '../routes'
import { EXPORT_MIME, fileName, toMarkdown, toSrt, toTxt, type ExportFormat } from '../domain/export'
import { needsScroll } from '../domain/follow'
import { clock, dateTime, duration } from '../domain/format'
import { PHASE_LABEL } from '../domain/recordings'
import { search } from '../domain/search'
import { skip } from '../domain/seek'
import { passageAt, type Passage } from '../domain/transcript'
import { deleteRecording, getRecording, native, readTranscript, usePoll } from '../native'
import { color, font, radius, space, TOUCH, type } from '../theme'
import { Button, IconButton, Mono, Notice, ProgressBar, Screen, SeekBar, SkipButton, useLongPress, useTap } from '../ui'
import play from '../assets/icons/play.svg'
import pause from '../assets/icons/pause.svg'
import share from '../assets/icons/share.svg'
import trash from '../assets/icons/trash.svg'

const SKIP_MS = 10_000
// Row padding (12) + time (56) + gap (12): the text starts at 80 dp, see below.
const TIME_WIDTH = 56

/**
 * Width for the text of a passage in a list this wide. NitroUI 0.8 measures
 * text at its width rounded up to a pixel, but draws it between two edges
 * rounded to the nearest. One pixel less can add a line that is then cut off.
 * Multiples of 8 dp are whole pixels at the standard Android densities, so the
 * text both starts and ends on one and the two widths agree.
 */
function passageTextWidth(listWidth: number): number {
  const free = listWidth - 2 * space.m - TIME_WIDTH - space.m
  return Math.floor(free / 8) * 8 - 0.02
}

// List rows are recycled, so what changes while the audio plays reaches them
// through this context and not through the row data.
type RowContext = {
  playingId: string | undefined
  top: ReactNode
  bottom: ReactNode
  onPlay: (p: Passage) => void
  onEdit: (p: Passage) => void
  rows: Map<string, ViewRef>
  textWidth: number | undefined
}
const ReaderRows = createContext<RowContext | undefined>(undefined)

function useRows(): RowContext {
  const value = useContext(ReaderRows)
  if (value === undefined) {
    throw new Error('Reader rows rendered outside the Reader.')
  }
  return value
}

function Row({ passage }: { passage: Passage }) {
  const { playingId, onPlay, onEdit, rows, textWidth } = useRows()
  const playing = passage.id === playingId
  const tap = useTap(useCallback(() => onPlay(passage), [onPlay, passage]))
  const long = useLongPress(useCallback(() => onEdit(passage), [onEdit, passage]))
  const ref = useCallback(
    (view: ViewRef | null) => {
      if (view === null) {
        return
      }
      rows.set(passage.id, view)
      return () => {
        if (rows.get(passage.id) === view) {
          rows.delete(passage.id)
        }
      }
    },
    [rows, passage.id],
  )
  return (
    <View layout={{ paddingBottom: space.m }}>
      <View
        ref={ref}
        gestureRecognizers={[tap, long]}
        layout={{ flexDirection: 'row', gap: space.m, padding: space.m }}
        style={{ background: playing ? color.accentWash : 'transparent', cornerRadius: radius.m }}
      >
        <View layout={{ width: TIME_WIDTH, paddingTop: 3 }}>
          <Text font={font.mono} fontSize={12} color={playing ? color.accentText : color.muted}>
            {clock(passage.t0)}
          </Text>
        </View>
        <View layout={{ flex: 1, gap: 2 }}>
          <Text fontSize={type.body} color={color.body} lineHeight={25} layout={{ width: textWidth }}>
            {passage.text}
          </Text>
          {passage.edited && (
            <Text fontSize={12} color={color.muted}>
              corrigido
            </Text>
          )}
        </View>
      </View>
    </View>
  )
}

function Edge({ side }: { side: 'top' | 'bottom' }) {
  return <View layout={{ paddingHorizontal: space.m, paddingBottom: space.m, gap: space.m }}>{useRows()[side]}</View>
}

type Rows = { edge: 'top' | 'bottom'; passage: Passage }

const renderers: ListRenderers<Rows> = {
  edge: ({ item }) => <Edge side={item.data} />,
  passage: ({ item }) => <Row passage={item.data} />,
}

const newRows = () =>
  new ListDataSource<Rows>({
    isContentEqualByType: {
      edge: () => true,
      passage: (a, b) => a.data.text === b.data.text && a.data.edited === b.data.edited && a.data.t0 === b.data.t0,
    },
  })

// Scrolls reported this soon after the app moved the list are the app's own.
const OWN_SCROLL_MS = 400

export function Reader({ route }: { route: RouteOf<'Reader'> }) {
  const id = route.params.id
  const navigation = useNavigation<Nav>()
  const [summary, setSummary] = useState(() => getRecording(id))
  const [transcript, setTranscript] = useState(() => readTranscript(id))
  const [query, setQuery] = useState('')
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [message, setMessage] = useState('')
  const job = usePoll(() => native.jobStatus(), 500)
  const player = usePoll(() => native.playerStatus(), 250)
  const model = usePoll(() => native.modelStatus(), 2000)

  const reload = useCallback(() => {
    setSummary(getRecording(id))
    setTranscript(readTranscript(id))
  }, [id])
  useEffect(() => navigation.addListener('focus', reload), [navigation, reload])
  const mine = job.recordingId === id
  useEffect(reload, [job.blocksDone, job.state, reload])
  useEffect(() => () => native.pause(), [])

  const running = mine && job.state === 'running'
  const playingHere = player.recordingId === id && player.playing
  // Where a drag left the player: the start of the next play when paused, and
  // while playing only until the next poll brings the real position.
  const [cue, setCue] = useState<number | undefined>(undefined)
  useEffect(() => {
    if (player.playing) {
      setCue(undefined)
    }
  }, [player])
  const position = cue ?? (player.recordingId === id ? player.positionMs : 0)
  const current = playingHere || cue !== undefined ? passageAt(transcript.passages, position) : -1

  const matches = useMemo(() => search(transcript.passages, query), [transcript, query])
  const shown = useMemo(() => {
    if (query.trim().length < 2) {
      return transcript.passages
    }
    const set = new Set(matches.map((m) => m.passageIndex))
    return transcript.passages.filter((_, i) => set.has(i))
  }, [transcript, matches, query])

  const [source] = useState(newRows)
  useLayoutEffect(() => {
    source.replaceData([
      { type: 'edge', key: 'top', data: 'top' },
      ...shown.map((p) => ({ type: 'passage' as const, key: p.id, data: p })),
      { type: 'edge', key: 'bottom', data: 'bottom' },
    ])
  }, [source, shown])

  // The text follows the audio until the reader scrolls by hand. A jump in the
  // audio, play or the "Ir para o trecho" button makes it follow again.
  const playingId = transcript.passages[current]?.id
  const list = useRef<ViewRef>(null)
  const listSize = useViewSize()
  const textWidth = listSize.size === undefined ? undefined : passageTextWidth(listSize.size.width)
  const [rows] = useState(() => new Map<string, ViewRef>())
  const [follow, setFollow] = useState(true)
  const [anchor, setAnchor] = useState<string | undefined>(undefined)
  const movedAt = useRef(0)
  useEffect(() => {
    if (!follow || playingId === undefined || list.current === null) {
      return
    }
    const span = (frame: { y: number; height: number }) => ({ top: frame.y, bottom: frame.y + frame.height })
    const area = list.current.getFrameInWindow()
    // The native list keeps rows that left the screen, and those report a
    // position without the list's own offset. The list starts at x > 0, so a
    // row that is really on screen shares that x and a kept one has x = 0.
    const row = rows.get(playingId)?.getFrameInWindow()
    const onScreen = row !== undefined && Math.abs(row.x - area.x) < 1
    if (needsScroll(onScreen ? span(row) : undefined, span(area))) {
      movedAt.current = Date.now()
      setAnchor(playingId)
    }
  }, [follow, playingId, rows])
  const onScroll = useCallback(() => {
    if (Date.now() - movedAt.current > OWN_SCROLL_MS) {
      setFollow(false)
      setAnchor(undefined)
    }
  }, [])

  const onPlay = useCallback((p: Passage) => {
    setCue(p.t0)
    setFollow(true)
    native.play(id, p.t0)
  }, [id])
  const onEdit = useCallback((p: Passage) => navigation.push('Edit', { id, passageId: p.id }), [id, navigation])

  const togglePlay = () => {
    if (playingHere) {
      native.pause()
    } else {
      setFollow(true)
      native.play(id, position < (summary?.durationMs ?? 0) ? position : 0)
    }
  }

  const seek = (ms: number) => {
    setCue(ms)
    setFollow(true)
    const now = native.playerStatus()
    if (now.playing && now.recordingId === id) {
      native.play(id, ms)
    }
  }

  const exportAs = async (format: ExportFormat) => {
    const title = summary?.title ?? 'Transcrição'
    const meta = `${duration(summary?.durationMs ?? 0)} · gravada em ${dateTime(summary?.createdAt ?? 0)} · transcrita no aparelho pelo Tipiti`
    const content =
      format === 'txt' ? toTxt(title, transcript.passages) : format === 'md' ? toMarkdown(title, transcript.passages, meta) : toSrt(transcript.passages)
    try {
      await native.shareText(fileName(title, format), content, EXPORT_MIME[format])
    } catch (e) {
      setMessage(`Não foi possível compartilhar: ${(e as Error).message}`)
    }
  }

  if (summary === undefined) {
    return (
      <Screen title="Gravação" onBack={() => navigation.goBack()}>
        <View layout={{ padding: space.xl }}>
          <Notice text="Esta gravação não existe mais." />
        </View>
      </Screen>
    )
  }

  const hasText = transcript.passages.length > 0
  const complete = summary.phase === 'transcribed'
  const progress = mine && job.totalMs > 0 ? job.doneMs / job.totalMs : summary.blocksTotal > 0 ? summary.blocksDone / summary.blocksTotal : 0

  const footer = (
    <View
      layout={{ paddingHorizontal: space.xl, paddingVertical: space.m, gap: space.s, borderWidth: 0 }}
      style={{ background: color.canvas }}
    >
      <View layout={{ height: 1, marginHorizontal: -space.xl }} style={{ background: color.line }} />
      <SeekBar positionMs={position} durationMs={summary.durationMs} onSeek={seek}>
        <View layout={{ flexDirection: 'row', alignItems: 'center', gap: space.s }}>
          <SkipButton label="−10 s" onPress={() => seek(skip(position, -SKIP_MS, summary.durationMs))} />
          <IconButton icon={playingHere ? pause : play} filled onPress={togglePlay} size={52} />
          <SkipButton label="+10 s" onPress={() => seek(skip(position, SKIP_MS, summary.durationMs))} />
        </View>
      </SeekBar>
    </View>
  )

  const top = (
    <>
      {summary.interrupted && !complete && (
        <Notice text="O app foi fechado durante a gravação. O áudio até ali foi salvo e pode ser transcrito." />
      )}

      {running && (
        <View layout={{ gap: space.s, padding: space.l }} style={{ background: color.raised, cornerRadius: radius.m }}>
          <Text fontSize={type.label} fontWeight="semibold" color={color.text}>
            Transcrevendo no aparelho
          </Text>
          <ProgressBar value={progress} />
          <Mono>{`${duration(job.doneMs)} de ${duration(job.totalMs)} · parte ${job.blocksDone} de ${job.blocksTotal}`}</Mono>
          <Text fontSize={type.small} color={color.muted} lineHeight={19}>
            Pode sair do app: se o sistema pausar, ela continua quando você voltar. Cancelar não apaga nada.
          </Text>
          <Button label="Cancelar" onPress={() => native.cancelTranscription()} />
        </View>
      )}

      {!running && !complete && summary.phase !== 'recording' && (
        <View layout={{ gap: space.s, padding: space.l }} style={{ background: color.raised, cornerRadius: radius.m }}>
          {mine && job.state === 'error' && <Notice tone="danger" text={`A transcrição falhou: ${job.error}. O áudio está intacto.`} />}
          {model.state !== 'ready' ? (
            <>
              <Text fontSize={type.label} color={color.text} lineHeight={22}>
                Para transcrever, baixe o modelo de fala primeiro.
              </Text>
              <Button kind="primary" label="Ver modelo de fala" onPress={() => navigation.push('Model', undefined)} />
            </>
          ) : (
            <>
              <Text fontSize={type.label} color={color.text} lineHeight={22}>
                {summary.blocksDone > 0
                  ? `Transcrição parada em ${summary.blocksDone} de ${summary.blocksTotal} partes.`
                  : `Transcrever ${duration(summary.durationMs)} de áudio no aparelho. De preferência com o telefone na tomada.`}
              </Text>
              <Button
                kind="primary"
                label={summary.blocksDone > 0 ? 'Continuar transcrição' : 'Transcrever'}
                onPress={() => native.startTranscription(id)}
              />
            </>
          )}
        </View>
      )}

      {transcript.truncatedAtMs.length > 0 && (
        <Notice
          text={`Em ${transcript.truncatedAtMs.map((ms) => clock(ms)).join(', ')} a fala foi rápida demais para o limite do modelo e pode faltar texto. Ouça esses trechos.`}
        />
      )}

      {complete && !hasText && (
        <Notice text="Não foi encontrada fala nesta gravação. Toque no play para conferir se o microfone captou som." />
      )}

      {hasText && (
          <Text fontSize={12} color={color.muted}>
            Toque num trecho para ouvir. Toque e segure para corrigir.
          </Text>
      )}
    </>
  )

  const bottom = (
    <>
      {hasText && (
        <View layout={{ gap: space.s, paddingTop: space.l }}>
          <Text fontSize={type.label} fontWeight="semibold" color={color.text}>
            Exportar{complete ? '' : ' (o que já foi transcrito)'}
          </Text>
          <View layout={{ flexDirection: 'row', gap: space.s }}>
            <Button icon={share} label="TXT" onPress={() => exportAs('txt')} grow />
            <Button icon={share} label="Markdown" onPress={() => exportAs('md')} grow />
            <Button icon={share} label="SRT" onPress={() => exportAs('srt')} grow />
          </View>
        </View>
      )}
      {message !== '' && <Notice tone="danger" text={message} />}

      <View layout={{ paddingTop: space.xl, gap: space.s }}>
        {!confirmDelete ? (
          <Button kind="quiet" icon={trash} label="Apagar gravação" onPress={() => setConfirmDelete(true)} disabled={running || summary.phase === 'recording'} />
        ) : (
          <View layout={{ gap: space.s, padding: space.l, borderWidth: 1 }} style={{ borderColor: color.danger, cornerRadius: radius.m }}>
            <Text fontSize={type.label} color={color.text} lineHeight={22}>
              Apagar o áudio, o texto e as correções desta gravação? Não dá para desfazer.
            </Text>
            <View layout={{ flexDirection: 'row', gap: space.s }}>
              <Button label="Manter" onPress={() => setConfirmDelete(false)} grow />
              <Button
                kind="danger"
                label="Apagar"
                grow
                onPress={() => {
                  native.pause()
                  deleteRecording(id)
                  navigation.goBack()
                }}
              />
            </View>
          </View>
        )}
      </View>
    </>
  )

  return (
    <Screen title={summary.title} onBack={() => navigation.goBack()} footer={footer}>
      <View layout={{ paddingHorizontal: space.xl, paddingBottom: space.s, gap: space.m }}>
        <Mono>{`${clock(summary.durationMs)} · ${PHASE_LABEL[running ? 'transcribing' : summary.phase].toLowerCase()}`}</Mono>

        {hasText && (
          <View layout={{ gap: space.s }}>
            <TextInput
              placeholder="Buscar no texto"
              onTextChanged={(c) => setQuery(c.text)}
              layout={{ paddingHorizontal: space.m, minHeight: TOUCH }}
              style={{ background: color.raised, cornerRadius: radius.m }}
            />
            {query.trim().length >= 2 && (
              <Mono>{matches.length === 0 ? 'Nada encontrado' : `${matches.length} ocorrência(s) em ${shown.length} trecho(s)`}</Mono>
            )}
          </View>
        )}
      </View>
      <ReaderRows.Provider value={{ playingId, top, bottom, onPlay, onEdit, rows, textWidth }}>
        <View ref={list} layout={{ flex: 1, marginHorizontal: space.m }}>
          <View ref={listSize.ref} layout={{ height: 0 }} />
          <List
            dataSource={source}
            renderers={renderers}
            onScroll={onScroll}
            anchorItem={anchor === undefined ? undefined : { type: 'passage', key: anchor }}
            contentPadding={{ top: space.xs, bottom: space.m }}
          />
          {!follow && shown.some((p) => p.id === playingId) && (
            <View layout={{ position: 'absolute', bottom: space.m, left: 0, right: 0, alignItems: 'center' }}>
              <Button label="Ir para o trecho" onPress={() => setFollow(true)} />
            </View>
          )}
        </View>
      </ReaderRows.Provider>
    </Screen>
  )
}
