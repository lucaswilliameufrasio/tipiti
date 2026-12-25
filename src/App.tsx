import { createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import type { Routes } from './routes'
import { About } from './screens/About'
import { Consent } from './screens/Consent'
import { Edit } from './screens/Edit'
import { Home } from './screens/Home'
import { Model } from './screens/Model'
import { Reader } from './screens/Reader'
import { Recording } from './screens/Recording'

const Stack = createStackNavigator<Routes>()
const bare = { headerShown: false }

export function App() {
  return (
    <NavigationContainer>
      <Stack.Navigator initialRouteName="Home">
        <Stack.Screen name="Home" component={Home} options={bare} />
        <Stack.Screen name="Consent" component={Consent} options={bare} />
        <Stack.Screen name="Recording" component={Recording} options={bare} />
        <Stack.Screen name="Reader" component={Reader} options={bare} />
        <Stack.Screen name="Edit" component={Edit} options={bare} />
        <Stack.Screen name="Model" component={Model} options={bare} />
        <Stack.Screen name="About" component={About} options={bare} />
      </Stack.Navigator>
    </NavigationContainer>
  )
}
