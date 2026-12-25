package com.margelo.nitro.app.tipiti

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import java.io.File
import java.io.RandomAccessFile

/** Plays the raw PCM segments of a recording from any position. */
object Player {
  @Volatile var playing = false; private set
  @Volatile var id = ""; private set
  @Volatile var positionMs = 0L; private set
  @Volatile var durationMs = 0L; private set
  private var thread: Thread? = null
  @Volatile private var generation = 0

  private fun segments(dir: File): List<File> {
    val out = mutableListOf<File>()
    var i = 0
    while (true) {
      val f = File(dir, RecorderService.segmentName(i))
      if (!f.exists()) break
      out.add(f)
      i++
    }
    return out
  }

  fun duration(context: Context, recordingId: String): Long =
    segments(Paths.recording(context, recordingId)).sumOf { it.length() / 2 } * 1000 / RecorderService.RATE

  @Synchronized
  fun play(context: Context, recordingId: String, fromMs: Long) {
    stopInternal()
    val files = segments(Paths.recording(context, recordingId))
    val totalSamples = files.sumOf { it.length() / 2 }
    id = recordingId
    durationMs = totalSamples * 1000 / RecorderService.RATE
    var sample = (fromMs.coerceIn(0, durationMs) * RecorderService.RATE / 1000)
    positionMs = sample * 1000 / RecorderService.RATE
    if (sample >= totalSamples) return
    val myGeneration = ++generation
    playing = true
    thread = Thread({
      val minBuf = AudioTrack.getMinBufferSize(RecorderService.RATE, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
      val track = AudioTrack.Builder()
        .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
        .setAudioFormat(AudioFormat.Builder().setSampleRate(RecorderService.RATE).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
        .setBufferSizeInBytes(maxOf(minBuf, 8192))
        .setTransferMode(AudioTrack.MODE_STREAM)
        .build()
      val startSample = sample
      try {
        track.play()
        val buf = ByteArray(3200)
        var first = 0L
        for (f in files) {
          val count = f.length() / 2
          if (sample >= first + count) { first += count; continue }
          RandomAccessFile(f, "r").use { raf ->
            raf.seek((sample - first) * 2)
            while (generation == myGeneration) {
              val n = raf.read(buf)
              if (n <= 0) break
              track.write(buf, 0, n - (n % 2))
              sample += n / 2
              val played = startSample + track.playbackHeadPosition.toLong()
              positionMs = played * 1000 / RecorderService.RATE
            }
          }
          if (generation != myGeneration) break
          first += count
        }
        if (generation == myGeneration) {
          track.stop() // drains what was written
          positionMs = durationMs
        }
      } catch (_: Exception) {
      } finally {
        track.release()
        if (generation == myGeneration) playing = false
      }
    }, "tipiti-player").apply { start() }
  }

  @Synchronized
  fun pause() {
    stopInternal()
  }

  private fun stopInternal() {
    generation++
    playing = false
    thread?.join(500)
    thread = null
  }
}
