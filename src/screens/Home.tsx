import { useCallback, useEffect, useState } from 'react'
import { Application } from 'nitro-ui-core'
import { ScrollView, ScrollViewContent, Text, View } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav } from '../routes'
import { duration, dateTime, megabytes } from '../domain/format'
import { MODEL } from '../domain/model'
import { statusLabel, type RecordingSummary } from '../domain/recordings'
import { listRecordings, native, readSettings, usePoll } from '../native'
import { color, space, type } from '../theme'
import { Button, Card, IconButton, Mono, Notice, Screen } from '../ui'
import mic from '../assets/icons/mic.svg'
import logo from '../assets/icons/logo.svg'
import info from '../assets/icons/info.svg'

export function Home() {
  const navigation = useNavigation<Nav>()
  const [items, setItems] = useState<RecordingSummary[]>(() => listRecordings())
  const recorder = usePoll(() => native.recorderStatus(), 1000)
  const model = usePoll(() => native.modelStatus(), 1000)
  const job = usePoll(() => native.jobStatus(), 1000)

  const refresh = useCallback(() => setItems(listRecordings()), [])
  useEffect(() => {
    const unsubscribe = navigation.addListener('focus', refresh)
    const app = Application.addOnStateChangedListener((state) => {
      if (state === 'active') refresh()
    })
    return () => {
      unsubscribe()
      app.remove()
    }
  }, [navigation, refresh])
  // A job that finishes changes a recording's phase.
  useEffect(refresh, [job.state, job.blocksDone, recorder.state, refresh])

  const record = useCallback(() => {
    if (recorder.state === 'recording') {
      navigation.push('Recording', { id: recorder.recordingId })
    } else if (!readSettings().consentSeen) {
      navigation.push('Consent', undefined)
    } else {
      navigation.push('Recording', { id: '' })
    }
  }, [navigation, recorder.state, recorder.recordingId])

  const footer = (
    <View layout={{ padding: space.xl, gap: space.m }} style={{ background: color.canvas }}>
      {recorder.state === 'recording' ? (
        <Button kind="primary" icon={mic} label="Voltar à gravação em andamento" onPress={record} />
      ) : (
        <Button kind="primary" icon={mic} label="Gravar" onPress={record} />
      )}
    </View>
  )

  return (
    <Screen
      title="Tipiti"
      logo={logo}
      right={<IconButton icon={info} onPress={() => navigation.push('About', undefined)} size={44} />}
      footer={footer}
    >
      <ScrollView>
        <ScrollViewContent layout={{ paddingHorizontal: space.xl, paddingBottom: space.xl, gap: space.m }}>
          <Text fontSize={type.label} color={color.muted} lineHeight={22}>
            Grave aulas e reuniões e transcreva no próprio aparelho, em português. Nada sai do telefone.
          </Text>
          {model.state !== 'ready' && (
            <Card onPress={() => navigation.push('Model', undefined)}>
              <Text fontSize={type.label} fontWeight="semibold" color={color.text}>
                {model.state === 'downloading' ? 'Baixando o modelo de fala…' : 'Falta o modelo de fala'}
              </Text>
              <Text fontSize={type.small} color={color.muted} lineHeight={19}>
                {model.state === 'downloading'
                  ? `${megabytes(model.downloadedBytes)} de ${megabytes(model.totalBytes)}. Toque para ver.`
                  : `Para transcrever é preciso baixar uma vez ${megabytes(MODEL.bytes)} ou importar o arquivo. Você já pode gravar.`}
              </Text>
            </Card>
          )}
          {recorder.state === 'error' && recorder.error !== '' && <Notice tone="danger" text={recorder.error} />}
          {items.length === 0 && (
            <View layout={{ paddingVertical: space.xxl, gap: space.s }}>
              <Text fontSize={type.heading} fontWeight="semibold" color={color.text}>
                Nenhuma gravação ainda
              </Text>
              <Text fontSize={type.label} color={color.muted} lineHeight={22}>
                Toque em Gravar no começo da aula. Pode bloquear a tela: a gravação continua e aparece na notificação.
              </Text>
            </View>
          )}
          {items.map((item) => (
            <Card key={item.id} onPress={() => navigation.push('Reader', { id: item.id })}>
              <Text fontSize={type.body} fontWeight="semibold" color={color.text} numberOfLines={2}>
                {item.title}
              </Text>
              <View layout={{ flexDirection: 'row', gap: space.m, alignItems: 'center', flexWrap: 'wrap' }}>
                <Mono>{duration(item.durationMs)}</Mono>
                {item.createdAt > 0 && <Mono>{dateTime(item.createdAt)}</Mono>}
              </View>
              <Text
                fontSize={type.small}
                color={item.phase === 'recording' || item.phase === 'transcribing' ? color.accentText : color.muted}
              >
                {statusLabel(item)}
              </Text>
            </Card>
          ))}
        </ScrollViewContent>
      </ScrollView>
    </Screen>
  )
}
