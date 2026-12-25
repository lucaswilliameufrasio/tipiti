// Direction 1, "gravador de campo" (provisional, see docs/direcao-visual.md).
// Every color and type size of the app comes from here, so switching to
// another direction is a change to this file only.
import mono from './assets/fonts/JetBrainsMono-Medium.ttf'

export const color = {
  canvas: '#141619', // screen background
  raised: '#1E2126', // cards, inputs, secondary buttons
  pressed: '#272B31',
  line: '#2C3036',
  text: '#ECEEF0',
  body: '#DDE1E5', // long reading text
  muted: '#9AA1A9', // 7:1 on canvas
  accent: '#FF6A1A', // record and play only
  accentText: '#FF8A47', // accent used as text on dark
  accentWash: '#2A1E16', // the passage playing now
  onAccent: '#141619',
  danger: '#FF6B5E',
  idleBar: '#3A3F46',
} as const

export const font = { mono }

export const type = {
  title: 28,
  heading: 20,
  body: 16,
  label: 15,
  small: 13,
  timer: 60,
} as const

export const space = { xs: 4, s: 8, m: 12, l: 16, xl: 24, xxl: 32 } as const

export const radius = { s: 10, m: 14, l: 20, pill: 999 } as const

/** Touch targets are at least this tall. */
export const TOUCH = 48
