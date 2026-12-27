import { memo, useCallback, useEffect, useMemo, useState } from 'react'
import { ScrollView, ScrollViewContent, Text, TextInput, View } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav, RouteOf } from '../routes'
import { EXPORT_MIME, fileName, toMarkdown, toSrt, toTxt, type ExportFormat } from '../domain/export'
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

const Row = memo(function Row(props: {
  passage: Passage
  playing: boolean
  onPlay: (p: Passage) => void
  onEdit: (p: Passage) => void
}) {
  const { passage } = props
  const tap = useTap(useCallback(() => props.onPlay(passage), [props.onPlay, passage]))
  const long = useLongPress(useCallback(() => props.onEdit(passage), [props.onEdit, passage]))
  return (
    <View
      gestureRecognizers={[tap, long]}
      layout={{ flexDirection: 'row', gap: space.m, padding: space.m, marginHorizontal: -space.m }}
      style={{ background: props.playing ? color.accentWash : 'transparent', cornerRadius: radius.m }}
    >
      <View layout={{ width: 52, paddingTop: 3 }}>
        <Text font={font.mono} fontSize={12} color={props.playing ? color.accentText : color.muted}>
          {clock(passage.t0)}
        </Text>
      </View>
      <View layout={{ flex: 1, gap: 2 }}>
        <Text fontSize={type.body} color={color.body} lineHeight={25}>
          {passage.text}
        </Text>
        {passage.edited && (
          <Text fontSize={12} color={color.muted}>
            corrigido
          </Text>
        )}
      </View>
    </View>
  )
})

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
      return transcript.passages.map((p, i) => ({ p, i }))
    }
    const set = new Set(matches.map((m) => m.passageIndex))
    return transcript.passages.map((p, i) => ({ p, i })).filter((x) => set.has(x.i))
  }, [transcript, matches, query])

  const onPlay = useCallback((p: Passage) => {
    setCue(p.t0)
    native.play(id, p.t0)
  }, [id])
  const onEdit = useCallback((p: Passage) => navigation.push('Edit', { id, passageId: p.id }), [id, navigation])

  const togglePlay = () => {
    if (playingHere) {
      native.pause()
    } else {
      native.play(id, position < (summary?.durationMs ?? 0) ? position : 0)
    }
  }

  const seek = (ms: number) => {
    setCue(ms)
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

  return (
    <Screen title={summary.title} onBack={() => navigation.goBack()} footer={footer}>
      <ScrollView>
        <ScrollViewContent layout={{ paddingHorizontal: space.xl, paddingBottom: space.xl, gap: space.m }}>
          <Mono>{`${clock(summary.durationMs)} · ${PHASE_LABEL[running ? 'transcribing' : summary.phase].toLowerCase()}`}</Mono>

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
                Pode bloquear a tela. Cancelar não apaga nada: depois continua de onde parou.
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
              <Text fontSize={12} color={color.muted}>
                Toque num trecho para ouvir. Toque e segure para corrigir.
              </Text>
            </View>
          )}

          {shown.map(({ p, i }) => (
            <Row key={p.id} passage={p} playing={i === current} onPlay={onPlay} onEdit={onEdit} />
          ))}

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
        </ScrollViewContent>
      </ScrollView>
    </Screen>
  )
}
