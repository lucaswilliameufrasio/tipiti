import { useState } from 'react'
import { ScrollView, ScrollViewContent, Text, View } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav } from '../routes'
import { LICENSES } from '../domain/model'
import { reflow } from '../domain/format'
import { color, radius, space, type } from '../theme'
import { Card, Screen } from '../ui'

export function About() {
  const navigation = useNavigation<Nav>()
  const [open, setOpen] = useState<string | undefined>(undefined)
  return (
    <Screen title="Sobre e licenças" onBack={() => navigation.goBack()}>
      <ScrollView>
        <ScrollViewContent layout={{ paddingHorizontal: space.xl, gap: space.m, paddingBottom: space.xxl }}>
          <Text fontSize={type.body} color={color.body} lineHeight={24}>
            Tipiti é o cesto de palha que espreme a massa da mandioca e separa o tucupi. Aqui ele espreme o áudio e
            sobra o texto. Tudo roda no aparelho: sem conta, sem nuvem, sem telemetria. A internet só é usada para baixar
            o modelo de fala uma vez.
          </Text>
          <Text fontSize={type.label} fontWeight="semibold" color={color.text} layout={{ marginTop: space.m }}>
            O que vem junto
          </Text>
          {LICENSES.map((l) => (
            <Card key={l.name} onPress={() => setOpen(open === l.name ? undefined : l.name)}>
              <Text fontSize={type.body} fontWeight="semibold" color={color.text}>
                {l.name}
              </Text>
              <Text fontSize={type.small} color={color.muted} lineHeight={19}>
                {`${l.license} · ${l.what}`}
              </Text>
              <Text fontSize={type.small} color={color.muted}>
                {l.url}
              </Text>
              {open === l.name ? (
                <View layout={{ marginTop: space.s, padding: space.m }} style={{ background: color.canvas, cornerRadius: radius.s }}>
                  <Text fontSize={12} color={color.body} lineHeight={17}>
                    {reflow(l.text)}
                  </Text>
                </View>
              ) : (
                <Text fontSize={12} color={color.accentText}>
                  Toque para ler a licença
                </Text>
              )}
            </Card>
          ))}
        </ScrollViewContent>
      </ScrollView>
    </Screen>
  )
}
