import { useState } from 'react'
import { ScrollView, ScrollViewContent, Text, View } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav } from '../routes'
import { megabytes } from '../domain/format'
import { MODEL } from '../domain/model'
import { native, usePoll } from '../native'
import { color, space, type } from '../theme'
import { Button, Mono, Notice, ProgressBar, Screen } from '../ui'

export function Model() {
  const navigation = useNavigation<Nav>()
  const status = usePoll(() => native.modelStatus(), 500)
  const recorder = usePoll(() => native.recorderStatus(), 2000)
  const [importing, setImporting] = useState(false)
  const [importError, setImportError] = useState('')
  const [confirmDelete, setConfirmDelete] = useState(false)

  const total = status.totalBytes > 0 ? status.totalBytes : MODEL.bytes
  const resumable = status.state !== 'ready' && status.downloadedBytes > 0
  const lowSpace = recorder.freeBytes > 0 && recorder.freeBytes < MODEL.bytes - status.downloadedBytes + 100 * 1024 * 1024

  const importFile = async () => {
    setImporting(true)
    setImportError('')
    try {
      const ok = await native.importModel(MODEL.sha256)
      if (!ok && native.modelStatus().state !== 'ready') {
        setImportError(native.modelStatus().error)
      }
    } catch (e) {
      setImportError((e as Error).message)
    } finally {
      setImporting(false)
    }
  }

  return (
    <Screen title="Modelo de fala" onBack={() => navigation.goBack()}>
      <ScrollView>
        <ScrollViewContent layout={{ paddingHorizontal: space.xl, gap: space.l, paddingBottom: space.xxl }}>
          <Text fontSize={type.body} color={color.body} lineHeight={24}>
            A transcrição roda no aparelho com o {MODEL.name} ({MODEL.quant}). O arquivo tem {megabytes(MODEL.bytes)} e
            não vem dentro do app: baixe uma vez (de preferência no Wi-Fi) ou importe um arquivo que você já tenha.
          </Text>

          {status.state === 'ready' && (
            <View layout={{ gap: space.m }}>
              <Notice text={`Modelo pronto. Arquivo verificado pelo SHA-256 (${MODEL.sha256.slice(0, 12)}…).`} />
              {!confirmDelete ? (
                <Button kind="danger" label="Apagar o modelo do aparelho" onPress={() => setConfirmDelete(true)} />
              ) : (
                <View layout={{ gap: space.s }}>
                  <Text fontSize={type.label} color={color.text} lineHeight={22}>
                    {`Apagar libera ${megabytes(MODEL.bytes)}. Para transcrever de novo será preciso baixar outra vez. As gravações não são afetadas.`}
                  </Text>
                  <View layout={{ flexDirection: 'row', gap: space.s }}>
                    <Button label="Manter" onPress={() => setConfirmDelete(false)} grow />
                    <Button kind="danger" label="Apagar" grow onPress={() => { native.deleteModel(); setConfirmDelete(false) }} />
                  </View>
                </View>
              )}
            </View>
          )}

          {(status.state === 'downloading' || status.state === 'verifying') && (
            <View layout={{ gap: space.m }}>
              <ProgressBar value={status.downloadedBytes / total} />
              <View layout={{ flexDirection: 'row', justifyContent: 'space-between' }}>
                <Mono>{`${megabytes(status.downloadedBytes)} de ${megabytes(total)}`}</Mono>
                <Mono>{status.state === 'verifying' ? 'conferindo…' : `${Math.floor((status.downloadedBytes / total) * 100)}%`}</Mono>
              </View>
              {status.state === 'downloading' && (
                <>
                  <Text fontSize={type.small} color={color.muted} lineHeight={19}>
                    Se a conexão cair ou você fechar o app, o download continua de onde parou.
                  </Text>
                  <Button label="Pausar download" onPress={() => native.cancelModelDownload()} />
                </>
              )}
            </View>
          )}

          {(status.state === 'missing' || status.state === 'error') && (
            <View layout={{ gap: space.m }}>
              {status.state === 'error' && status.error !== '' && <Notice tone="danger" text={status.error} />}
              {lowSpace && status.state !== 'error' && (
                <Notice
                  tone="danger"
                  text={`Pouco espaço: há ${megabytes(recorder.freeBytes)} livres e o modelo precisa de ${megabytes(MODEL.bytes - status.downloadedBytes)} mais uma folga.`}
                />
              )}
              {resumable && !importing && (
                <Mono>{`Já baixado: ${megabytes(status.downloadedBytes)} de ${megabytes(MODEL.bytes)}`}</Mono>
              )}
              {!importing && (
                <Button
                  kind="primary"
                  label={resumable ? 'Continuar download' : `Baixar ${megabytes(MODEL.bytes)}`}
                  onPress={() => native.downloadModel(MODEL.url, MODEL.sha256, MODEL.bytes)}
                />
              )}
              <Button label={importing ? 'Importando e conferindo…' : 'Importar arquivo .gguf'} onPress={importFile} disabled={importing} />
              {importError !== '' && <Notice tone="danger" text={importError} />}
            </View>
          )}

          <Text fontSize={type.small} color={color.muted} lineHeight={19}>
            Origem: {MODEL.url}
          </Text>
          <Text fontSize={type.small} color={color.muted} lineHeight={19}>
            SHA-256 esperado: {MODEL.sha256}
          </Text>
        </ScrollViewContent>
      </ScrollView>
    </Screen>
  )
}
