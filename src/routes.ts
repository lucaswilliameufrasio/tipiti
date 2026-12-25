import type { StackNavigationProp } from 'nitro-ui-navigation'

export type Routes = {
  Home: undefined
  Consent: undefined
  /** Empty id starts a new recording. */
  Recording: { id: string }
  Reader: { id: string }
  Edit: { id: string; passageId: string }
  Model: undefined
  About: undefined
}

export type Nav = StackNavigationProp<Routes>

export type RouteOf<K extends keyof Routes> = { params: Routes[K] }
