// The app's own components, drawn from the tokens in theme.ts.
import { useMemo, useRef, useState, type ReactNode } from 'react'
import {
  GestureRecognizerState,
  Image,
  LongPressGestureRecognizer,
  TapGestureRecognizer,
  Text,
  View,
  useKeyboardInset,
  useSafeAreaInsets,
} from 'nitro-ui-renderer'
import { clock } from './domain/format'
import { seekAt } from './domain/seek'
import { color, font, radius, space, TOUCH, type } from './theme'
import back from './assets/icons/back.svg'

/** The last action, readable from a recognizer that outlives the render. */
function useLatest<T>(value: T) {
  const latest = useRef(value)
  latest.current = value
  return latest
}

/**
 * The recognizer is the same for the life of the component: replacing it while
 * a finger is down loses the tap, and screens that poll render all the time.
 */
export function useTap(action: (() => void) | undefined) {
  const latest = useLatest(action)
  return useMemo(() => {
    const tap = new TapGestureRecognizer()
    tap.onTap = () => latest.current?.()
    return tap
  }, [latest])
}

export function useLongPress(action: (() => void) | undefined) {
  const latest = useLatest(action)
  return useMemo(() => {
    const press = new LongPressGestureRecognizer()
    press.minimumPressDuration = 0.45
    press.onLongPress = (recognizer) => {
      if (recognizer.state === GestureRecognizerState.Began) {
        latest.current?.()
      }
    }
    return press
  }, [latest])
}

type ButtonKind = 'primary' | 'secondary' | 'quiet' | 'danger'

export function Button(props: {
  label: string
  onPress: () => void
  kind?: ButtonKind
  icon?: any
  disabled?: boolean
  grow?: boolean
}) {
  const kind = props.kind ?? 'secondary'
  const tap = useTap(props.disabled ? undefined : props.onPress)
  const bg = kind === 'primary' ? color.accent : kind === 'quiet' ? 'transparent' : color.raised
  const fg = kind === 'primary' ? color.onAccent : kind === 'danger' ? color.danger : color.text
  return (
    <View
      gestureRecognizers={[tap]}
      layout={{
        minHeight: TOUCH,
        paddingHorizontal: space.l,
        flexDirection: 'row',
        alignItems: 'center',
        justifyContent: 'center',
        gap: space.s,
        flexGrow: props.grow ? 1 : 0,
        borderWidth: kind === 'quiet' ? 1 : 0,
      }}
      style={{ background: bg, cornerRadius: radius.m, borderColor: color.line, opacity: props.disabled ? 0.45 : 1 }}
    >
      {props.icon !== undefined && (
        <Image image={props.icon} layout={{ width: 18, height: 18 }} style={{ tintColor: fg }} />
      )}
      <Text fontSize={type.label} fontWeight="semibold" color={fg} numberOfLines={1}>
        {props.label}
      </Text>
    </View>
  )
}

export function IconButton(props: { icon: any; onPress: () => void; size?: number; filled?: boolean }) {
  const tap = useTap(props.onPress)
  const size = props.size ?? TOUCH
  return (
    <View
      gestureRecognizers={[tap]}
      layout={{ width: size, height: size, alignItems: 'center', justifyContent: 'center' }}
      style={{ background: props.filled ? color.accent : color.raised, cornerRadius: props.filled ? size / 2 : radius.s }}
    >
      <Image
        image={props.icon}
        layout={{ width: size * 0.42, height: size * 0.42 }}
        style={{ tintColor: props.filled ? color.onAccent : color.text }}
      />
    </View>
  )
}

/** Screen with its own header (the native bar is hidden). */
export function Screen(props: { title?: string; logo?: any; onBack?: () => void; right?: ReactNode; children: ReactNode; footer?: ReactNode }) {
  const insets = useSafeAreaInsets()
  // Keeps the footer (player, save button) above the open keyboard.
  const keyboard = useKeyboardInset()
  return (
    <View layout={{ flex: 1, paddingBottom: keyboard }} style={{ background: color.canvas }}>
      <View
        layout={{
          paddingTop: insets.top + space.m,
          paddingHorizontal: space.xl,
          paddingBottom: space.m,
          flexDirection: 'row',
          alignItems: 'center',
          gap: space.m,
        }}
      >
        {props.onBack !== undefined && <IconButton icon={back} onPress={props.onBack} size={44} />}
        {props.logo !== undefined && <Image image={props.logo} layout={{ width: 18, height: 34 }} style={{ tintColor: color.accent }} />}
        <View layout={{ flex: 1 }}>
          {props.title !== undefined && (
            <Text fontSize={type.heading} fontWeight="semibold" color={color.text} numberOfLines={2}>
              {props.title}
            </Text>
          )}
        </View>
        {props.right}
      </View>
      <View layout={{ flex: 1 }}>{props.children}</View>
      {props.footer !== undefined && <View layout={{ paddingBottom: insets.bottom }}>{props.footer}</View>}
    </View>
  )
}

export function Mono(props: { children: string; size?: number; color?: string }) {
  return (
    <Text font={font.mono} fontSize={props.size ?? type.small} color={props.color ?? color.muted} numberOfLines={1}>
      {props.children}
    </Text>
  )
}

export function Card(props: { children: ReactNode; onPress?: () => void; onLongPress?: () => void; highlight?: boolean }) {
  const tap = useTap(props.onPress)
  const long = useLongPress(props.onLongPress)
  return (
    <View
      gestureRecognizers={props.onLongPress ? [tap, long] : [tap]}
      layout={{ padding: space.l, gap: space.xs }}
      style={{ background: props.highlight ? color.accentWash : color.raised, cornerRadius: radius.m }}
    >
      {props.children}
    </View>
  )
}

export function Notice(props: { text: string; tone?: 'info' | 'danger' }) {
  return (
    <View layout={{ padding: space.m, borderWidth: 1 }} style={{ borderColor: props.tone === 'danger' ? color.danger : color.line, cornerRadius: radius.s }}>
      <Text fontSize={type.small} color={props.tone === 'danger' ? color.danger : color.muted} lineHeight={19}>
        {props.text}
      </Text>
    </View>
  )
}

export function ProgressBar(props: { value: number }) {
  const pct = `${Math.round(Math.min(1, Math.max(0, props.value)) * 1000) / 10}%` as const
  return (
    <View layout={{ height: 6 }} style={{ background: color.line, cornerRadius: 3 }}>
      <View layout={{ width: pct, height: 6 }} style={{ background: color.accent, cornerRadius: 3 }} />
    </View>
  )
}

const THUMB = 18
// Keeps both ends of the bar clear of the back gesture at the screen edges.
const EDGE = 20

/**
 * Player position with a handle. Touching or dragging anywhere on the bar moves
 * the handle and the time; the audio only jumps when the finger lifts.
 */
export function SeekBar(props: { positionMs: number; durationMs: number; onSeek: (ms: number) => void; children: ReactNode }) {
  const [drag, setDrag] = useState<number | undefined>(undefined)
  const latest = useRef(props)
  latest.current = props
  const press = useMemo(() => {
    const recognizer = new LongPressGestureRecognizer()
    recognizer.minimumPressDuration = 0
    recognizer.onLongPress = (r, view) => {
      const at = seekAt(r.location(view).x - EDGE, view.getFrame().width - 2 * EDGE, latest.current.durationMs)
      if (r.state === GestureRecognizerState.Began || r.state === GestureRecognizerState.Changed) {
        setDrag(at)
        return
      }
      setDrag(undefined)
      if (r.state === GestureRecognizerState.Ended) {
        latest.current.onSeek(at)
      }
    }
    return recognizer
  }, [])
  const shown = Math.min(drag ?? props.positionMs, props.durationMs)
  const pct = `${props.durationMs > 0 ? Math.round((shown / props.durationMs) * 1000) / 10 : 0}%` as const
  return (
    <View>
      <View gestureRecognizers={[press]} layout={{ height: TOUCH, justifyContent: 'center', paddingHorizontal: EDGE }}>
        <View layout={{ height: TOUCH, justifyContent: 'center' }}>
          <View layout={{ height: 6 }} style={{ background: color.idleBar, cornerRadius: 3 }}>
            <View layout={{ width: pct, height: 6 }} style={{ background: color.accent, cornerRadius: 3 }} />
          </View>
          <View
            layout={{ position: 'absolute', left: pct, top: (TOUCH - THUMB) / 2, marginLeft: -THUMB / 2, width: THUMB, height: THUMB }}
            style={{ background: color.accent, cornerRadius: THUMB / 2, scale: drag === undefined ? 1 : 1.4 }}
          />
        </View>
      </View>
      <View layout={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' }}>
        <Mono color={drag === undefined ? color.muted : color.accentText}>{clock(shown)}</Mono>
        {props.children}
        <Mono>{clock(props.durationMs)}</Mono>
      </View>
    </View>
  )
}

/** "−10 s" and "+10 s" beside the play button. */
export function SkipButton(props: { label: string; onPress: () => void }) {
  const tap = useTap(props.onPress)
  return (
    <View gestureRecognizers={[tap]} layout={{ minWidth: 60, height: TOUCH, alignItems: 'center', justifyContent: 'center' }}>
      <Mono color={color.text}>{props.label}</Mono>
    </View>
  )
}
