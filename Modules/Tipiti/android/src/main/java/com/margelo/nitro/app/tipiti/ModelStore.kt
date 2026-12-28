package com.margelo.nitro.app.tipiti

import android.content.Context
import android.net.Uri
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * The speech model is not in the APK. It is downloaded on first use (resumed
 * from the partial file after any interruption) or imported from a file, and
 * accepted only when its SHA-256 matches. The partial file is renamed into
 * place only after the check, so a half file is never loaded.
 */
object ModelStore {
  @Volatile var state = "missing"; private set
  @Volatile var downloaded = 0L; private set
  @Volatile var total = 0L; private set
  @Volatile var error = ""; private set
  @Volatile private var cancel = false
  private var thread: Thread? = null

  private fun partial(context: Context) = File(Paths.modelDir(context), "model.part")

  fun refresh(context: Context) {
    if (thread?.isAlive == true) return
    val model = Paths.model(context)
    if (model.exists()) {
      state = "ready"; downloaded = model.length(); total = model.length()
    } else {
      if (state != "error") state = "missing"
      downloaded = partial(context).length()
    }
  }

  @Synchronized
  fun download(context: Context, url: String, sha256: String, size: Long) {
    if (thread?.isAlive == true) return
    cancel = false
    error = ""
    total = size
    state = "downloading"
    thread = Thread({
      try {
        val part = partial(context)
        val have = if (part.exists()) part.length() else 0L
        val need = size - have
        val free = Paths.freeBytes(context)
        if (need + MARGIN > free) {
          throw IllegalStateException(
            "Espaço insuficiente: faltam ${mb(need + MARGIN - free)} MB livres para o modelo (${mb(size)} MB).",
          )
        }
        if (have < size) fetch(url, part, have)
        if (cancel) {
          state = "missing"; return@Thread
        }
        verifyAndInstall(context, part, sha256)
      } catch (error: Exception) {
        fail(error.message ?: error.toString())
      }
    }, "tipiti-model").apply { start() }
  }

  private fun fetch(url: String, part: File, from: Long) {
    var location = url
    var connection: HttpURLConnection
    var redirects = 0
    while (true) {
      connection = (URL(location).openConnection() as HttpURLConnection).apply {
        instanceFollowRedirects = false
        connectTimeout = 20_000
        readTimeout = 30_000
        setRequestProperty("User-Agent", "tipiti")
        if (from > 0) setRequestProperty("Range", "bytes=$from-")
      }
      val code = connection.responseCode
      if (code in 300..399 && redirects < 5) {
        location = URL(URL(location), connection.getHeaderField("Location")).toString()
        connection.disconnect()
        redirects++
        continue
      }
      break
    }
    val code = connection.responseCode
    val append = when (code) {
      206 -> true
      200 -> false // server ignored Range: start over
      else -> throw IllegalStateException("o servidor respondeu $code")
    }
    downloaded = if (append) from else 0
    connection.inputStream.use { input ->
      FileOutputStream(part, append).use { out ->
        val buf = ByteArray(256 * 1024)
        var sinceSync = 0L
        while (!cancel) {
          val n = input.read(buf)
          if (n < 0) break
          out.write(buf, 0, n)
          downloaded += n
          sinceSync += n
          if (sinceSync > 16L * 1024 * 1024) {
            out.flush(); out.fd.sync(); sinceSync = 0
          }
        }
        out.flush(); out.fd.sync()
      }
    }
    connection.disconnect()
  }

  private fun verifyAndInstall(context: Context, part: File, sha256: String) {
    state = "verifying"
    val digest = sha256Of(FileInputStream(part))
    if (!digest.equals(sha256, ignoreCase = true)) {
      part.delete()
      throw IllegalStateException("O arquivo baixado não confere (SHA-256 diferente). Ele foi apagado; tente de novo.")
    }
    if (!part.renameTo(Paths.model(context))) throw IllegalStateException("não foi possível instalar o modelo")
    state = "ready"
    downloaded = total
  }

  fun cancel() {
    cancel = true
  }

  fun delete(context: Context) {
    cancel = true
    thread?.join(3000)
    Paths.model(context).delete()
    partial(context).delete()
    state = "missing"; downloaded = 0; error = ""
  }

  /** Copies a picked file to the partial path while hashing, then installs. */
  fun import(context: Context, uri: Uri, sha256: String): Boolean {
    state = "verifying"
    error = ""
    val part = partial(context)
    val resolver = context.contentResolver
    val size = resolver.openFileDescriptor(uri, "r")?.use { it.statSize } ?: -1L
    if (size > 0 && size + MARGIN > Paths.freeBytes(context)) {
      fail("Espaço insuficiente para importar o modelo (${mb(size)} MB).")
      return false
    }
    total = size
    val md = MessageDigest.getInstance("SHA-256")
    try {
      resolver.openInputStream(uri)!!.use { input ->
        FileOutputStream(part, false).use { out ->
          val buf = ByteArray(256 * 1024)
          downloaded = 0
          while (true) {
            val n = input.read(buf)
            if (n < 0) break
            md.update(buf, 0, n)
            out.write(buf, 0, n)
            downloaded += n
          }
          out.flush(); out.fd.sync()
        }
      }
    } catch (error: Exception) {
      part.delete()
      fail("Não foi possível ler o arquivo: ${error.message}")
      return false
    }
    val digest = md.digest().joinToString("") { "%02x".format(it) }
    if (!digest.equals(sha256, ignoreCase = true)) {
      part.delete()
      fail("Esse arquivo não é o modelo esperado (SHA-256 diferente).")
      return false
    }
    if (!part.renameTo(Paths.model(context))) {
      fail("não foi possível instalar o modelo")
      return false
    }
    state = "ready"
    total = downloaded
    return true
  }

  private fun fail(message: String) {
    error = message
    state = "error"
  }

  private fun sha256Of(input: InputStream): String {
    val md = MessageDigest.getInstance("SHA-256")
    input.use {
      val buf = ByteArray(1024 * 1024)
      while (true) {
        val n = it.read(buf)
        if (n < 0) break
        md.update(buf, 0, n)
      }
    }
    return md.digest().joinToString("") { "%02x".format(it) }
  }

  private fun mb(bytes: Long) = (bytes + 999_999) / 1_000_000
  private const val MARGIN = 100L * 1024 * 1024
}
