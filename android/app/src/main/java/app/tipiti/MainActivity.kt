package app.tipiti

import android.graphics.Color
import android.os.Bundle
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import com.margelo.nitroui.runtime.NitroActivity

class MainActivity : NitroActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    // The app is always dark. By default the clock and battery follow the
    // phone's theme and turn dark, unreadable here, when the phone is light.
    val dark = SystemBarStyle.dark(Color.TRANSPARENT)
    enableEdgeToEdge(dark, dark)
  }
}
