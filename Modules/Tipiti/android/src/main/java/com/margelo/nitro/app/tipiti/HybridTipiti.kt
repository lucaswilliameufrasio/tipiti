package com.margelo.nitro.app.tipiti

import android.Manifest
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import com.margelo.nitro.core.Promise
import com.margelo.nitro.core.resolved
import java.io.File
import java.io.FileOutputStream

class HybridTipiti : HybridTipitiSpec() {
  private val context: Context get() = TipitiHost.context()

  override fun recordingsDir(): String = Paths.recordings(context).absolutePath

  // --- permissions ---------------------------------------------------------

  override fun micPermission(): MicPermission {
    val ctx = context
    if (ctx.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
      return MicPermission.GRANTED
    }
    val activity = TipitiHost.current()
    return when {
      activity != null && activity.shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO) -> MicPermission.DENIED
      prefs(ctx).getBoolean(BLOCKED, false) -> MicPermission.BLOCKED
      else -> MicPermission.UNDETERMINED
    }
  }

  override fun requestMicPermission(): Promise<MicPermission> {
    if (micPermission() == MicPermission.GRANTED && notificationsGranted()) {
      return Promise.resolved(MicPermission.GRANTED)
    }
    val activity = TipitiHost.current()
      ?: return Promise.resolved(micPermission())
    val promise = Promise<MicPermission>()
    val wanted = buildList {
      add(Manifest.permission.RECORD_AUDIO)
      if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
    }.toTypedArray()
    val rationaleBefore = activity.shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)
    activity.runOnUiThread {
      try {
        activity.launchForResult("tipiti.mic", ActivityResultContracts.RequestMultiplePermissions(), wanted) { result ->
          val granted = result[Manifest.permission.RECORD_AUDIO] == true
          val rationaleAfter = activity.shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)
          if (granted || rationaleAfter) {
            prefs(activity).edit().remove(BLOCKED).apply()
          } else if (rationaleBefore) {
            prefs(activity).edit().putBoolean(BLOCKED, true).apply()
          }
          promise.resolve(micPermission())
        }
      } catch (error: Exception) {
        promise.reject(error)
      }
    }
    return promise
  }

  private fun notificationsGranted() =
    Build.VERSION.SDK_INT < 33 ||
      context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

  private fun prefs(ctx: Context) = ctx.getSharedPreferences("tipiti.permissions", Context.MODE_PRIVATE)

  // --- recording -----------------------------------------------------------

  override fun startRecording(recordingId: String): Promise<Unit> {
    val promise = Promise<Unit>()
    try {
      if (micPermission() != MicPermission.GRANTED) throw IllegalStateException("sem permissão de microfone")
      if (RecorderLive.state == RecorderStateValue.RECORDING) throw IllegalStateException("já existe uma gravação em andamento")
      if (Paths.freeBytes(context) < RecorderService.MIN_FREE_BYTES) {
        throw IllegalStateException("pouco espaço livre para gravar")
      }
      Paths.recording(context, recordingId).mkdirs()
      RecorderService.start(context, recordingId)
      promise.resolve(Unit)
    } catch (error: Exception) {
      promise.reject(error)
    }
    return promise
  }

  override fun stopRecording(): Promise<Unit> {
    RecorderService.stop(context)
    return Promise.resolved(Unit)
  }

  override fun recorderStatus(): RecorderStatus {
    val free = if (RecorderLive.state == RecorderStateValue.RECORDING && RecorderLive.freeBytes > 0) {
      RecorderLive.freeBytes
    } else {
      Paths.freeBytes(context)
    }
    return RecorderStatus(
      state = when (RecorderLive.state) {
        RecorderStateValue.IDLE -> RecorderState.IDLE
        RecorderStateValue.RECORDING -> RecorderState.RECORDING
        RecorderStateValue.ERROR -> RecorderState.ERROR
      },
      recordingId = RecorderLive.id,
      elapsedMs = RecorderLive.elapsedMs.toDouble(),
      level = RecorderLive.level,
      freeBytes = free.toDouble(),
      error = RecorderLive.error,
    )
  }

  // --- model ---------------------------------------------------------------

  override fun modelStatus(): ModelStatus {
    ModelStore.refresh(context)
    return ModelStatus(
      state = ModelState.fromString(ModelStore.state) ?: ModelState.MISSING,
      path = Paths.model(context).absolutePath,
      downloadedBytes = ModelStore.downloaded.toDouble(),
      totalBytes = ModelStore.total.toDouble(),
      error = ModelStore.error,
    )
  }

  override fun downloadModel(url: String, sha256: String, totalBytes: Double) {
    ModelStore.download(context, url, sha256, totalBytes.toLong())
  }

  override fun cancelModelDownload() = ModelStore.cancel()

  override fun importModel(sha256: String): Promise<Boolean> {
    val activity = TipitiHost.current() ?: return Promise.resolved(false)
    val promise = Promise<Boolean>()
    activity.runOnUiThread {
      try {
        activity.launchForResult("tipiti.model", ActivityResultContracts.OpenDocument(), arrayOf("*/*")) { uri ->
          if (uri == null) {
            promise.resolve(false)
            return@launchForResult
          }
          Thread({ promise.resolve(ModelStore.import(activity.applicationContext, uri, sha256)) }, "tipiti-import").start()
        }
      } catch (error: Exception) {
        promise.reject(error)
      }
    }
    return promise
  }

  override fun deleteModel() = ModelStore.delete(context)

  // --- transcription -------------------------------------------------------

  override fun startTranscription(recordingId: String) {
    Paths.recording(context, recordingId) // validates the id
    TranscribeService.start(context, recordingId)
  }

  override fun cancelTranscription() = TranscribeService.cancel(context)

  override fun jobStatus(): JobStatus = JobStatus(
    state = when (JobLive.state) {
      JobStateValue.IDLE -> JobState.IDLE
      JobStateValue.RUNNING -> JobState.RUNNING
      JobStateValue.DONE -> JobState.DONE
      JobStateValue.CANCELLED -> JobState.CANCELLED
      JobStateValue.ERROR -> JobState.ERROR
    },
    recordingId = JobLive.id,
    doneMs = JobLive.doneMs.toDouble(),
    totalMs = JobLive.totalMs.toDouble(),
    blocksDone = JobLive.blocksDone.toDouble(),
    blocksTotal = JobLive.blocksTotal.toDouble(),
    error = JobLive.error,
  )

  // --- playback ------------------------------------------------------------

  override fun play(recordingId: String, fromMs: Double) = Player.play(context, recordingId, fromMs.toLong())

  override fun pause() = Player.pause()

  override fun playerStatus(): PlayerStatus = PlayerStatus(
    playing = Player.playing,
    recordingId = Player.id,
    positionMs = Player.positionMs.toDouble(),
    durationMs = Player.durationMs.toDouble(),
  )

  // --- files ---------------------------------------------------------------

  override fun readText(path: String): String? {
    val file = Paths.checkInside(context, path)
    return if (file.isFile) file.readText(Charsets.UTF_8) else null
  }

  override fun writeText(path: String, content: String) {
    val file = Paths.checkInside(context, path)
    file.parentFile?.mkdirs()
    val tmp = File(file.path + ".tmp")
    FileOutputStream(tmp).use { out ->
      out.write(content.toByteArray(Charsets.UTF_8))
      out.flush()
      out.fd.sync()
    }
    if (!tmp.renameTo(file)) throw IllegalStateException("não foi possível salvar ${file.name}")
  }

  override fun listDir(path: String): Array<String> {
    val file = Paths.checkInside(context, path)
    return file.list()?.sorted()?.toTypedArray() ?: emptyArray()
  }

  override fun deletePath(path: String) {
    val file = Paths.checkInside(context, path)
    require(file != context.filesDir.canonicalFile) { "não apago a pasta do app" }
    file.deleteRecursively()
  }

  override fun pathSize(path: String): Double {
    val file = Paths.checkInside(context, path)
    return file.walkBottomUp().filter { it.isFile }.sumOf { it.length() }.toDouble()
  }

  override fun shareText(filename: String, content: String, mimeType: String): Promise<Unit> {
    val promise = Promise<Unit>()
    val activity = TipitiHost.current()
    if (activity == null) {
      promise.reject(IllegalStateException("app sem tela para abrir o compartilhamento"))
      return promise
    }
    activity.runOnUiThread {
      try {
        val dir = File(activity.cacheDir, "share").apply { mkdirs() }
        val file = File(dir, filename.replace('/', '_'))
        file.writeText(content, Charsets.UTF_8)
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
        val send = Intent(Intent.ACTION_SEND).apply {
          type = mimeType
          putExtra(Intent.EXTRA_STREAM, uri)
          putExtra(Intent.EXTRA_SUBJECT, filename)
          clipData = ClipData.newUri(activity.contentResolver, filename, uri)
          addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        activity.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        promise.resolve(Unit)
      } catch (error: Exception) {
        promise.reject(error)
      }
    }
    return promise
  }

  companion object : HybridTipitiSpec.Companion {
    private const val BLOCKED = "mic.blocked"
    override fun constructor() = HybridTipiti()
  }
}
