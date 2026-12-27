package com.margelo.nitro.app.tipiti

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import java.io.File
import java.io.FileOutputStream
import kotlin.math.abs

/**
 * Records the microphone to `mic-NNNN.pcm` files (16 kHz, mono, s16le), one
 * file per five minutes. Data reaches the disk every second and is fsynced
 * every five, so a killed process loses at most a few seconds. A
 * `recording.lock` file marks a recording in progress; if it is still there
 * when no service runs, the recording was interrupted and its audio is kept.
 */
class RecorderService : Service() {
  private var thread: Thread? = null
  @Volatile private var running = false
  private var wakeLock: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == ACTION_STOP) {
      running = false
      return START_NOT_STICKY
    }
    val id = intent?.getStringExtra(EXTRA_ID)
    if (id == null || running) {
      return START_NOT_STICKY
    }
    startInForeground(id)
    begin(id)
    return START_NOT_STICKY
  }

  private fun startInForeground(id: String) {
    val manager = getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(
      NotificationChannel(CHANNEL, "Gravação", NotificationManager.IMPORTANCE_LOW).apply {
        description = "Aparece enquanto o Tipiti grava o microfone"
      },
    )
    val open = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE)
    }
    val stop = PendingIntent.getService(
      this, 1, Intent(this, RecorderService::class.java).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE,
    )
    val notification: Notification = Notification.Builder(this, CHANNEL)
      .setSmallIcon(com.margelo.nitroui.runtime.R.drawable.tipiti_notification)
      .setContentTitle("Gravando")
      .setContentText("O Tipiti está gravando o microfone. Toque para abrir.")
      .setOngoing(true)
      .setUsesChronometer(true)
      .setWhen(System.currentTimeMillis())
      .setContentIntent(open)
      .addAction(Notification.Action.Builder(null, "Parar", stop).build())
      .build()
    if (Build.VERSION.SDK_INT >= 30) {
      startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
    } else {
      startForeground(NOTIFICATION_ID, notification)
    }
  }

  @SuppressLint("MissingPermission")
  private fun begin(id: String) {
    val dir = Paths.recording(this, id).apply { mkdirs() }
    val minBuffer = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
    val record = try {
      AudioRecord(
        MediaRecorder.AudioSource.MIC, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
        maxOf(minBuffer, RATE * 2),
      )
    } catch (error: Exception) {
      fail(id, "microfone indisponível: ${error.message}")
      return
    }
    if (record.state != AudioRecord.STATE_INITIALIZED) {
      record.release()
      fail(id, "o microfone não abriu (outro app pode estar usando)")
      return
    }
    wakeLock = getSystemService(PowerManager::class.java)
      .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tipiti:recording").apply { acquire(6 * 60 * 60 * 1000L) }

    File(dir, LOCK).writeText(System.currentTimeMillis().toString())
    // Continue after the segments already there (a resumed recording).
    var index = 0
    var already = 0L
    while (true) {
      val f = File(dir, segmentName(index))
      if (!f.exists()) break
      already += f.length() / 2
      index++
    }
    running = true
    RecorderLive.started(id, already * 1000 / RATE)

    thread = Thread({
      val buffer = ShortArray(RATE / 10) // 100 ms
      val bytes = ByteArray(buffer.size * 2)
      var out: FileOutputStream? = null
      var inFile = 0L
      var lastSync = SystemClock.elapsedRealtime()
      var lastFreeCheck = 0L
      var total = already
      try {
        record.startRecording()
        while (running) {
          val n = record.read(buffer, 0, buffer.size)
          if (n <= 0) {
            if (n < 0) throw IllegalStateException("falha ao ler o microfone ($n)")
            continue
          }
          if (out == null || inFile >= SEGMENT_SAMPLES) {
            out?.let { it.flush(); it.fd.sync(); it.close() }
            out = FileOutputStream(File(dir, segmentName(index++)), true)
            inFile = 0
          }
          var peak = 0
          for (i in 0 until n) {
            val s = buffer[i].toInt()
            bytes[2 * i] = (s and 0xff).toByte()
            bytes[2 * i + 1] = ((s shr 8) and 0xff).toByte()
            val a = abs(s)
            if (a > peak) peak = a
          }
          out.write(bytes, 0, n * 2)
          inFile += n
          total += n
          RecorderLive.tick(total * 1000 / RATE, peak / 32768.0)

          val now = SystemClock.elapsedRealtime()
          if (now - lastSync >= 5000) {
            out.flush()
            out.fd.sync()
            lastSync = now
          }
          if (now - lastFreeCheck >= 10_000) {
            lastFreeCheck = now
            val free = Paths.freeBytes(this)
            RecorderLive.free(free)
            if (free < MIN_FREE_BYTES) {
              RecorderLive.error("Pouco espaço livre: a gravação parou e o áudio até aqui foi salvo.")
              break
            }
          }
        }
      } catch (error: Exception) {
        RecorderLive.error("A gravação parou: ${error.message}. O áudio até aqui foi salvo.")
      } finally {
        try {
          out?.let { it.flush(); it.fd.sync(); it.close() }
        } catch (_: Exception) {
        }
        try { record.stop() } catch (_: Exception) {}
        record.release()
        File(dir, LOCK).delete()
        RecorderLive.stopped()
        running = false
        wakeLock?.let { if (it.isHeld) it.release() }
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
      }
    }, "tipiti-recorder").apply { priority = Thread.MAX_PRIORITY; start() }
  }

  private fun fail(id: String, message: String) {
    RecorderLive.started(id, 0)
    RecorderLive.error(message)
    RecorderLive.stopped()
    stopForeground(STOP_FOREGROUND_REMOVE)
    stopSelf()
  }

  override fun onDestroy() {
    running = false
    thread?.join(2000)
    super.onDestroy()
  }

  companion object {
    const val RATE = 16000
    const val SEGMENT_SAMPLES = RATE * 300L
    const val MIN_FREE_BYTES = 64L * 1024 * 1024
    const val LOCK = "recording.lock"
    private const val CHANNEL = "recording"
    private const val NOTIFICATION_ID = 41
    private const val EXTRA_ID = "id"
    private const val ACTION_STOP = "stop"

    fun segmentName(index: Int) = "mic-%04d.pcm".format(index)

    fun start(context: Context, id: String) {
      val intent = Intent(context, RecorderService::class.java).putExtra(EXTRA_ID, id)
      context.startForegroundService(intent)
    }

    fun stop(context: Context) {
      context.startService(Intent(context, RecorderService::class.java).setAction(ACTION_STOP))
    }
  }
}

/** Status shared between the service thread and the JS-facing object. */
object RecorderLive {
  @Volatile var state = RecorderStateValue.IDLE; private set
  @Volatile var id = ""; private set
  @Volatile var elapsedMs = 0L; private set
  @Volatile var level = 0.0; private set
  @Volatile var freeBytes = 0L; private set
  @Volatile var error = ""; private set

  fun started(recordingId: String, offsetMs: Long) {
    id = recordingId; elapsedMs = offsetMs; error = ""; state = RecorderStateValue.RECORDING
  }
  fun tick(ms: Long, peak: Double) { elapsedMs = ms; level = peak }
  fun free(bytes: Long) { freeBytes = bytes }
  fun error(message: String) { error = message }
  fun stopped() { level = 0.0; state = if (error.isEmpty()) RecorderStateValue.IDLE else RecorderStateValue.ERROR }
}

enum class RecorderStateValue { IDLE, RECORDING, ERROR }
