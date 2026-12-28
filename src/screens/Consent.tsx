import { ScrollView, ScrollViewContent, Text, View } from 'nitro-ui-renderer'
import { writeSettings } from '../native'
import { color, space, type } from '../theme'
import { Button, Screen } from '../ui'

const POINTS = [
  'Avise as pessoas antes de gravar e respeite quem não quiser ser gravado. Em aula, combine com o professor.',
  'Não grave conversas de que você não participa nem crianças sem autorização dos responsáveis.',
  'Enquanto grava, o indicador de microfone do aparelho fica aceso. No Android há também uma notificação fixa.',
  'O áudio e o texto ficam só neste aparelho. O app não tem conta, nuvem nem telemetria.',
]

/** Shown once, as the first step of the recording screen. */
export function Consent(props: { onAccept: () => void; onBack: () => void }) {
  const accept = () => {
    writeSettings({ consentSeen: true })
    props.onAccept()
  }
  return (
    <Screen
      title="Antes da primeira gravação"
      onBack={props.onBack}
      footer={
        <View layout={{ padding: space.xl, gap: space.m }}>
          <Button kind="primary" label="Entendi, vou avisar antes de gravar" onPress={accept} />
          <Button kind="quiet" label="Agora não" onPress={props.onBack} />
        </View>
      }
    >
      <ScrollView>
        <ScrollViewContent layout={{ paddingHorizontal: space.xl, gap: space.l, paddingBottom: space.xl }}>
          <Text fontSize={type.body} color={color.body} lineHeight={24}>
            Gravar outras pessoas pede consentimento. Um lembrete rápido:
          </Text>
          {POINTS.map((p, i) => (
            <View key={i} layout={{ flexDirection: 'row', gap: space.m }}>
              <View layout={{ width: 6, height: 6, marginTop: 9 }} style={{ background: color.accent, cornerRadius: 3 }} />
              <Text fontSize={type.body} color={color.body} lineHeight={24} layout={{ flex: 1 }}>
                {p}
              </Text>
            </View>
          ))}
          <Text fontSize={type.small} color={color.muted} lineHeight={19}>
            Isto é um lembrete, não orientação jurídica.
          </Text>
        </ScrollViewContent>
      </ScrollView>
    </Screen>
  )
}
