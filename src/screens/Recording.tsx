import { useEffect, useRef, useState } from 'react'
import { Text, TextInput, View } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav, RouteOf } from '../routes'
import { duration, recordableMs, timer } from '../domain/format'
import { defaultTitle, newRecordingId } from '../domain/recordings'
import { createRecording, native, readSettings, renameRecording, usePoll } from '../native'
import { color, font, radius, space, type } from '../theme'
import { Button, Mono, Notice, Screen, useTap } from '../ui'
import { Consent } from './Consent'
import { Reader } from './Reader'

const BARS = 36

/**
 * Starts a recording when opened with an empty id, or shows the one running.
 * Leaving the screen does not stop the recording: only the stop button (here
 * or in the notification) does.
 */
export function Recording({ route }: { route: RouteOf<'Recording'> }) {
  const navigation = useNavigation<Nav>()
  const [agreed, setAgreed] = useState(() => route.params.id !== '' || readSettings().consentSeen === true)
  const [saved, setSaved] = useState('')
  // These steps swap content instead of using navigation.replace: on iOS,
  // NitroUI 0.8 takes the removed screen for a "back" and closes the new one.
  if (!agreed) {
    return <Consent onAccept={() => setAgreed(true)} onBack={() => navigation.goBack()} />
  }
  if (saved !== '') {
    return <Reader route={{ params: { id: saved } }} />
  }
  return <Recorder initialId={route.params.id} onOpen={setSaved} />
}

function Recorder(props: { initialId: string; onOpen: (id: string) => void }) {
  const navigation = useNavigation<Nav>()
  const [id, setId] = useState(props.initialId)
  const [title, setTitle] = useState('')
  const [error, setError] = useState('')
  const levels = useRef<number[]>(Array(BARS).fill(0))
  const status = usePoll(() => native.recorderStatus(), 100)
  const started = useRef(false)

  useEffect(() => {
    if (id !== '' || started.current) {
      return
    }
    started.current = true
    void (async () => {
      const permission = await native.requestMicPermission()
      if (permission !== 'granted') {
        setError(
          permission === 'blocked'
            ? 'O microfone está bloqueado para o Tipiti. Libere nas configurações do aparelho, na página do Tipiti.'
            : 'Sem permissão de microfone não dá para gravar.',
        )
        return
      }
      const now = Date.now()
      const newId = newRecordingId(now)
      const t = defaultTitle(now)
      createRecording({ version: 1, id: newId, title: t, createdAt: now })
      try {
        await native.startRecording(newId)
        setTitle(t)
        setId(newId)
      } catch (e) {
        setError(`Não foi possível começar: ${(e as Error).message}`)
      }
    })()
  }, [id])

  const recording = status.state === 'recording' && status.recordingId === id
  if (recording) {
    levels.current = [...levels.current.slice(1), status.level]
  }
  const stopped = id !== '' && !recording && status.recordingId === id && started.current !== undefined
  const finished = stopped && status.elapsedMs > 0

  const stop = useTap(() => {
    void native.stopRecording()
  })

  const saveTitle = () => {
    if (title.trim() !== '') {
      renameRecording(id, title.trim())
    }
  }

  return (
    <Screen title={recording ? undefined : finished ? 'Gravação salva' : undefined} onBack={() => navigation.goBack()}>
      <View layout={{ flex: 1, paddingHorizontal: space.xl, gap: space.l }}>
        <View layout={{ flexDirection: 'row', alignItems: 'center', gap: space.s }}>
          <View
            layout={{ width: 10, height: 10 }}
            style={{ background: recording ? color.accent : color.idleBar, cornerRadius: 5 }}
          />
          <Text font={font.mono} fontSize={type.small} color={recording ? color.accentText : color.muted}>
            {recording ? 'GRAVANDO' : finished ? 'PARADA' : 'PREPARANDO'}
          </Text>
        </View>

        {error !== '' && <Notice tone="danger" text={error} />}
        {status.error !== '' && status.recordingId === id && <Notice tone="danger" text={status.error} />}

        <Text font={font.mono} fontSize={type.timer} color={color.text}>
          {timer(status.recordingId === id ? status.elapsedMs : 0)}
        </Text>

        <View layout={{ height: 96, flexDirection: 'row', alignItems: 'center', gap: 4 }}>
          {levels.current.map((l, i) => (
            <View
              key={i}
              layout={{ width: 4, height: Math.max(4, Math.min(96, Math.sqrt(l) * 110)) }}
              style={{ background: recording ? color.accent : color.idleBar, cornerRadius: 2 }}
            />
          ))}
        </View>

        <View layout={{ flexDirection: 'row', gap: space.m }}>
          <View layout={{ flex: 1, padding: space.m, gap: space.xs }} style={{ background: color.raised, cornerRadius: radius.m }}>
            <Text fontSize={12} color={color.muted}>Cabe ainda</Text>
            <Mono size={16} color={color.text}>{`≈ ${duration(recordableMs(status.freeBytes))}`}</Mono>
          </View>
          <View layout={{ flex: 1, padding: space.m, gap: space.xs }} style={{ background: color.raised, cornerRadius: radius.m }}>
            <Text fontSize={12} color={color.muted}>Tela</Text>
            <Text fontSize={type.label} color={color.text}>Pode bloquear</Text>
          </View>
        </View>

        {(recording || finished) && (
          <View layout={{ gap: space.s }}>
            <Text fontSize={12} color={color.muted}>Nome</Text>
            <TextInput
              key={id}
              defaultValue={title}
              placeholder="Ex.: Cálculo II — aula 7"
              onTextChanged={(c) => setTitle(c.text)}
              layout={{ padding: space.m, minHeight: 48 }}
              style={{ background: color.raised, cornerRadius: radius.m }}
            />
          </View>
        )}

        <View layout={{ flex: 1 }} />

        {recording && (
          <View layout={{ alignItems: 'center', gap: space.m, paddingBottom: space.xxl }}>
            <View
              gestureRecognizers={[stop]}
              layout={{ width: 88, height: 88, borderWidth: 2, alignItems: 'center', justifyContent: 'center' }}
              style={{ borderColor: color.accent, cornerRadius: 44 }}
            >
              <View layout={{ width: 30, height: 30 }} style={{ background: color.accent, cornerRadius: 6 }} />
            </View>
            <Text fontSize={type.label} color={color.muted}>Parar e salvar</Text>
          </View>
        )}
        {finished && (
          <View layout={{ gap: space.m, paddingBottom: space.xxl }}>
            <Button
              kind="primary"
              label="Abrir e transcrever"
              onPress={() => {
                saveTitle()
                props.onOpen(id)
              }}
            />
            <Button
              label="Voltar ao início"
              onPress={() => {
                saveTitle()
                navigation.popToTop()
              }}
            />
          </View>
        )}
      </View>
    </Screen>
  )
}
