package com.margelo.nitro.app.tipiti

import android.content.Context
import android.os.StatFs
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContract
import androidx.fragment.app.FragmentActivity
import com.margelo.nitroui.runtime.NitroActivity
import com.margelo.nitroui.runtime.NitroActivityInitializer
import java.io.File
import java.lang.ref.WeakReference
import java.util.UUID

/**
 * Keeps the application context and the current Activity. Services use the
 * application context, so they keep working after the Activity is gone.
 */
object TipitiHost : NitroActivityInitializer {
  private var activity: WeakReference<NitroActivity>? = null

  @Volatile
  var appContext: Context? = null
    private set

  override fun onCreate(activity: NitroActivity) {
    this.activity = WeakReference(activity)
    appContext = activity.applicationContext
  }

  fun current(): NitroActivity? = activity?.get()

  fun context(): Context = appContext ?: throw IllegalStateException("Tipiti ainda não foi iniciado")
}

object Paths {
  fun recordings(context: Context): File = File(context.filesDir, "recordings").apply { mkdirs() }

  fun recording(context: Context, id: String): File {
    require(id.matches(Regex("[A-Za-z0-9_-]{1,64}"))) { "id de gravação inválido" }
    return File(recordings(context), id)
  }

  fun modelDir(context: Context): File = File(context.filesDir, "models").apply { mkdirs() }

  fun model(context: Context): File = File(modelDir(context), "cohere-transcribe-2.0-nano-Q8_0.gguf")

  fun freeBytes(context: Context): Long = StatFs(context.filesDir.absolutePath).availableBytes

  /** Paths handed in from JavaScript must stay inside the app's files. */
  fun checkInside(context: Context, path: String): File {
    val file = File(path).canonicalFile
    val root = context.filesDir.canonicalFile
    require(file.path == root.path || file.path.startsWith(root.path + File.separator)) {
      "caminho fora do app: $path"
    }
    return file
  }
}

/** Starts another screen and hands back its one result. */
internal fun <I, O> FragmentActivity.launchForResult(
  name: String,
  contract: ActivityResultContract<I, O>,
  input: I,
  onResult: (O) -> Unit,
) {
  var launcher: ActivityResultLauncher<I>? = null
  launcher = activityResultRegistry.register("$name.${UUID.randomUUID()}", contract) { result ->
    launcher?.unregister()
    onResult(result)
  }
  try {
    launcher.launch(input)
  } catch (error: RuntimeException) {
    launcher.unregister()
    throw error
  }
}
