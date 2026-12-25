import { useState } from 'react'
import { Text, TextInput, View } from 'nitro-ui-renderer'
import { useNavigation } from 'nitro-ui-navigation'
import type { Nav, RouteOf } from '../routes'
import { clock } from '../domain/format'
import { applyEdit } from '../domain/transcript'
import { native, readEdits, readTranscript, writeEdits } from '../native'
import { color, radius, space, type } from '../theme'
import { Button, Mono, Notice, Screen } from '../ui'

/** Corrects one passage. The original stays in the block files. */
export function Edit({ route }: { route: RouteOf<'Edit'> }) {
  const { id, passageId } = route.params
  const navigation = useNavigation<Nav>()
  const [passage] = useState(() => readTranscript(id).passages.find((p) => p.id === passageId))
  const [text, setText] = useState(passage?.text ?? '')

  if (passage === undefined) {
    return (
      <Screen title="Corrigir trecho" onBack={() => navigation.goBack()}>
        <View layout={{ padding: space.xl }}>
          <Notice text="Este trecho mudou. Volte e abra de novo." />
        </View>
      </Screen>
    )
  }

  const save = () => {
    writeEdits(id, applyEdit(readEdits(id), passage, text))
    native.pause()
    navigation.goBack()
  }

  return (
    <Screen
      title="Corrigir trecho"
      onBack={() => {
        native.pause()
        navigation.goBack()
      }}
      footer={
        <View layout={{ padding: space.xl, gap: space.m }}>
          <Button kind="primary" label="Salvar correção" onPress={save} />
          <Button label="Ouvir o trecho" onPress={() => native.play(id, passage.t0)} />
        </View>
      }
    >
      <View layout={{ paddingHorizontal: space.xl, gap: space.m, flex: 1 }}>
        <Mono>{`${clock(passage.t0)} – ${clock(passage.t1)}`}</Mono>
        <TextInput
          multiline
          defaultValue={passage.text}
          onTextChanged={(c) => setText(c.text)}
          layout={{ padding: space.m, minHeight: 180 }}
          style={{ background: color.raised, cornerRadius: radius.m }}
        />
        {passage.edited && (
          <View layout={{ gap: space.xs }}>
            <Text fontSize={12} color={color.muted}>
              Como foi transcrito
            </Text>
            <Text fontSize={type.small} color={color.muted} lineHeight={19}>
              {passage.original}
            </Text>
            <Button kind="quiet" label="Voltar ao texto transcrito" onPress={() => {
              writeEdits(id, applyEdit(readEdits(id), passage, passage.original))
              navigation.goBack()
            }} />
          </View>
        )}
      </View>
    </Screen>
  )
}
