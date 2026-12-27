package com.margelo.nitro.app.tipiti

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/** Bridge to libtipiti_jni.so (engine/jni/tipiti_jni.cpp). */
object EngineJni {
  init {
    System.loadLibrary("tipiti_jni")
  }

  interface Listener {
    fun onProgress(doneMs: Long, totalMs: Long, blocksDone: Int, blocksTotal: Int)
    fun shouldAbort(): Boolean
  }

  @JvmStatic external fun nativeOpen(modelPath: String, threads: Int): Long
  @JvmStatic external fun nativeClose(handle: Long)
  @JvmStatic external fun nativeTranscribe(handle: Long, dir: String, language: String, listener: Listener): Int
  @JvmStatic external fun nativeVersion(): String
}

/**
 * Transcribes one recording on the device. The engine writes one file per
 * finished block, so cancelling, a crash or the system killing the process
 * loses at most the block in progress, and the next start resumes after the
 * last finished block. The audio files are only read.
 */
class TranscribeService : Service() {
  @Volatile private var cancel = false
  private var thread: Thread? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == ACTION_CANCEL) {
      cancel = true
      return START_NOT_STICKY
    }
    val id = intent?.getStringExtra(EXTRA_ID) ?: return START_NOT_STICKY
    if (thread?.isAlive == true) {
      return START_NOT_STICKY
    }
    cancel = false
    startInForeground(0)
    run(id)
    return START_NOT_STICKY
  }

  private fun notification(percent: Int): Notification {
    val open = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE)
    }
    val cancelIntent = PendingIntent.getService(
      this, 2, Intent(this, TranscribeService::class.java).setAction(ACTION_CANCEL), PendingIntent.FLAG_IMMUTABLE,
    )
    return Notification.Builder(this, CHANNEL)
      .setSmallIcon(com.margelo.nitroui.runtime.R.drawable.tipiti_notification)
      .setContentTitle("Transcrevendo no aparelho")
      .setContentText("$percent% — o áudio fica guardado mesmo se parar")
      .setProgress(100, percent, false)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setContentIntent(open)
      .addAction(Notification.Action.Builder(null, "Cancelar", cancelIntent).build())
      .build()
  }

  private fun startInForeground(percent: Int) {
    getSystemService(NotificationManager::class.java).createNotificationChannel(
      NotificationChannel(CHANNEL, "Transcrição", NotificationManager.IMPORTANCE_LOW),
    )
    val n = notification(percent)
    when {
      Build.VERSION.SDK_INT >= 35 -> startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING)
      Build.VERSION.SDK_INT >= 29 -> startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
      else -> startForeground(NOTIFICATION_ID, n)
    }
  }

  private fun run(id: String) {
    JobLive.begin(id)
    val wake = getSystemService(PowerManager::class.java)
      .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tipiti:transcribe").apply { acquire(6 * 60 * 60 * 1000L) }
    val manager = getSystemService(NotificationManager::class.java)
    thread = Thread({
      var handle = 0L
      try {
        val model = Paths.model(this)
        if (!model.exists()) throw IllegalStateException("o modelo ainda não foi baixado")
        val threads = Runtime.getRuntime().availableProcessors().coerceIn(1, 4)
        handle = EngineJni.nativeOpen(model.absolutePath, threads)
        var lastPercent = -1
        val rc = EngineJni.nativeTranscribe(
          handle, Paths.recording(this, id).absolutePath, "pt",
          object : EngineJni.Listener {
            override fun onProgress(doneMs: Long, totalMs: Long, blocksDone: Int, blocksTotal: Int) {
              JobLive.progress(doneMs, totalMs, blocksDone, blocksTotal)
              val percent = if (totalMs > 0) (doneMs * 100 / totalMs).toInt() else 0
              if (percent != lastPercent) {
                lastPercent = percent
                manager.notify(NOTIFICATION_ID, notification(percent))
              }
            }

            override fun shouldAbort(): Boolean = cancel
          },
        )
        if (rc == 1) JobLive.finish(JobStateValue.CANCELLED, "") else JobLive.finish(JobStateValue.DONE, "")
      } catch (error: Throwable) {
        JobLive.finish(JobStateValue.ERROR, error.message ?: error.toString())
      } finally {
        if (handle != 0L) EngineJni.nativeClose(handle)
        if (wake.isHeld) wake.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
      }
    }, "tipiti-transcribe").apply { start() }
  }

  companion object {
    private const val CHANNEL = "transcription"
    private const val NOTIFICATION_ID = 42
    private const val EXTRA_ID = "id"
    private const val ACTION_CANCEL = "cancel"

    fun start(context: Context, id: String) {
      context.startForegroundService(Intent(context, TranscribeService::class.java).putExtra(EXTRA_ID, id))
    }

    fun cancel(context: Context) {
      context.startService(Intent(context, TranscribeService::class.java).setAction(ACTION_CANCEL))
    }
  }
}

object JobLive {
  @Volatile var state = JobStateValue.IDLE; private set
  @Volatile var id = ""; private set
  @Volatile var doneMs = 0L; private set
  @Volatile var totalMs = 0L; private set
  @Volatile var blocksDone = 0; private set
  @Volatile var blocksTotal = 0; private set
  @Volatile var error = ""; private set

  fun begin(recordingId: String) {
    id = recordingId; doneMs = 0; totalMs = 0; blocksDone = 0; blocksTotal = 0; error = ""
    state = JobStateValue.RUNNING
  }
  fun progress(d: Long, t: Long, bd: Int, bt: Int) { doneMs = d; totalMs = t; blocksDone = bd; blocksTotal = bt }
  fun finish(s: JobStateValue, message: String) { error = message; state = s }
}

enum class JobStateValue { IDLE, RUNNING, DONE, CANCELLED, ERROR }
