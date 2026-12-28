internal import CryptoKit
internal import UIKit

/// The speech model is not in the app. It is downloaded on first use (resumed
/// from the partial file after any interruption) or imported from a file, and
/// accepted only when its SHA-256 matches. The partial file is renamed into
/// place only after the check, so a half file is never loaded.
final class ModelStore {
  static let shared = ModelStore()

  struct Status {
    var state = ModelState.missing
    var downloaded: Int64 = 0
    var total: Int64 = 0
    var error = ""
  }

  private static let margin: Int64 = 100 * 1024 * 1024
  private let live = Locked(Status())
  private let work = DispatchQueue(label: "app.tipiti.model", qos: .userInitiated)
  private let busy = Locked(false)
  private let cancelled = Locked(false)

  func status() -> Status {
    if !busy.current {
      let installed = Storage.size(Storage.model)
      live.with {
        if installed > 0 {
          $0 = Status(state: .ready, downloaded: installed, total: installed)
        } else if $0.state != .error {
          $0 = Status(state: .missing, downloaded: Storage.size(Storage.partialModel), total: $0.total)
        }
      }
    }
    return live.current
  }

  func download(_ url: String, sha256: String, total: Int64) throws {
    guard let address = URL(string: url) else { throw TipitiError("endereço do modelo inválido") }
    run(.downloading, total: total) { [self] in
      let have = Storage.size(Storage.partialModel)
      let free = Storage.freeBytes()
      let need = total - have + Self.margin
      if need > free {
        throw TipitiError("Espaço insuficiente: faltam \(mb(need - free)) MB livres para o modelo (\(mb(total)) MB).")
      }
      try fetch(address, total: total)
      if cancelled.current { return }
      live.with { $0.state = .verifying }
      let digest = try hash(Storage.partialModel)
      guard digest == sha256.lowercased() else {
        try? FileManager.default.removeItem(atPath: Storage.partialModel)
        throw TipitiError("O arquivo baixado não confere (SHA-256 diferente). Ele foi apagado; tente de novo.")
      }
      try Storage.move(Storage.partialModel, to: Storage.model)
    }
  }

  func cancel() {
    cancelled.with { $0 = true }
  }

  func delete() {
    cancel()
    work.sync {}
    try? FileManager.default.removeItem(atPath: Storage.model)
    try? FileManager.default.removeItem(atPath: Storage.partialModel)
    live.with { $0 = Status() }
  }

  /// Copies a picked file to the partial path while hashing, then installs.
  func install(_ picked: URL, sha256: String, done: @escaping (Bool) -> Void) {
    let started = run(.verifying, total: 0) { [self] in
      let scoped = picked.startAccessingSecurityScopedResource()
      defer { if scoped { picked.stopAccessingSecurityScopedResource() } }
      let size = Storage.size(picked.path)
      live.with { $0.total = size }
      if size + Self.margin > Storage.freeBytes() {
        throw TipitiError("Espaço insuficiente para importar o modelo (\(mb(size)) MB).")
      }
      try? FileManager.default.removeItem(atPath: Storage.partialModel)
      guard let input = FileHandle(forReadingAtPath: picked.path) else {
        throw TipitiError("Não foi possível ler o arquivo.")
      }
      var hasher = SHA256()
      let out = try append(to: Storage.partialModel)
      do {
        while let data = try next(input), !cancelled.current {
          hasher.update(data: data)
          try out.write(contentsOf: data)
          live.with { $0.downloaded += Int64(data.count) }
        }
        try out.synchronize()
        try out.close()
      } catch {
        try? FileManager.default.removeItem(atPath: Storage.partialModel)
        throw TipitiError("Não foi possível ler o arquivo: \(error.localizedDescription)")
      }
      guard hex(hasher.finalize()) == sha256.lowercased() else {
        try? FileManager.default.removeItem(atPath: Storage.partialModel)
        throw TipitiError("Esse arquivo não é o modelo esperado (SHA-256 diferente).")
      }
      try Storage.move(Storage.partialModel, to: Storage.model)
    } finished: {
      done(Storage.size(Storage.model) > 0)
    }
    if !started { done(false) }
  }

  /// One job at a time, with a little extra time if the app is left.
  @discardableResult
  private func run(
    _ state: ModelState, total: Int64, _ job: @escaping () throws -> Void, finished: @escaping () -> Void = {}
  ) -> Bool {
    let free = busy.with { busy in
      defer { busy = true }
      return !busy
    }
    guard free else { return false }
    cancelled.with { $0 = false }
    live.with { $0 = Status(state: state, total: total) }
    var token = UIBackgroundTaskIdentifier.invalid
    token = UIApplication.shared.beginBackgroundTask(withName: "tipiti.model") {
      UIApplication.shared.endBackgroundTask(token)
      token = .invalid
    }
    work.async { [self] in
      do {
        try job()
        live.with { $0.state = .missing }  // status() finds the installed file
      } catch {
        live.with {
          $0.state = .error
          $0.downloaded = Storage.size(Storage.partialModel)
          $0.error = error.localizedDescription
        }
      }
      busy.with { $0 = false }
      DispatchQueue.main.async {
        UIApplication.shared.endBackgroundTask(token)
        finished()
      }
    }
    return true
  }

  // --- download --------------------------------------------------------------

  /// iOS cuts the connection when it suspends the app. Trying again from the
  /// partial file makes the download go on when the person comes back.
  private func fetch(_ url: URL, total: Int64) throws {
    var failures = 0
    while !cancelled.current {
      let have = Storage.size(Storage.partialModel)
      live.with { $0.downloaded = have }
      if have >= total { return }
      let transfer = Transfer(from: have, cancelled: cancelled) { [live] bytes in
        live.with { $0.downloaded = bytes }
      }
      do {
        try transfer.run(url)
        if Storage.size(Storage.partialModel) == have { throw TipitiError("o servidor não enviou o modelo") }
      } catch let error as URLError {
        failures = Storage.size(Storage.partialModel) > have ? 1 : failures + 1
        if failures > 5 { throw TipitiError("O download parou: \(error.localizedDescription) Tente de novo; ele continua de onde parou.") }
        for _ in 0..<20 where !cancelled.current { Thread.sleep(forTimeInterval: 0.1) }
      }
    }
  }

  private func hash(_ path: String) throws -> String {
    guard let file = FileHandle(forReadingAtPath: path) else { throw TipitiError("o arquivo baixado sumiu") }
    var hasher = SHA256()
    while let data = try next(file) {
      hasher.update(data: data)
    }
    return hex(hasher.finalize())
  }

  /// Reads one piece and frees it soon: the file is half a gigabyte.
  private func next(_ file: FileHandle) throws -> Data? {
    try autoreleasepool {
      let data = try file.read(upToCount: 1024 * 1024)
      return data?.isEmpty == true ? nil : data
    }
  }

  private func hex(_ digest: SHA256.Digest) -> String {
    digest.map { String(format: "%02x", $0) }.joined()
  }

  private func mb(_ bytes: Int64) -> Int64 { (bytes + 999_999) / 1_000_000 }
}

private func append(to path: String) throws -> FileHandle {
  if !FileManager.default.fileExists(atPath: path) {
    FileManager.default.createFile(atPath: path, contents: nil)
  }
  guard let file = FileHandle(forWritingAtPath: path) else { throw TipitiError("não foi possível gravar o modelo") }
  try file.seekToEnd()
  return file
}

/// One HTTP request that appends to the partial file.
private final class Transfer: NSObject, URLSessionDataDelegate {
  private let from: Int64
  private let cancelled: Locked<Bool>
  private let progress: (Int64) -> Void
  private let done = DispatchSemaphore(value: 0)
  private var file: FileHandle?
  private var written: Int64
  private var failure: (any Error)?

  init(from: Int64, cancelled: Locked<Bool>, progress: @escaping (Int64) -> Void) {
    self.from = from
    self.cancelled = cancelled
    self.progress = progress
    written = from
  }

  func run(_ url: URL) throws {
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 30
    configuration.timeoutIntervalForResource = 24 * 60 * 60
    let session = URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
    var request = URLRequest(url: url)
    request.setValue("tipiti", forHTTPHeaderField: "User-Agent")
    if from > 0 { request.setValue("bytes=\(from)-", forHTTPHeaderField: "Range") }
    let task = session.dataTask(with: request)
    task.resume()
    while done.wait(timeout: .now() + 0.2) == .timedOut {
      if cancelled.current { task.cancel() }
    }
    session.finishTasksAndInvalidate()
    try? file?.synchronize()
    try? file?.close()
    if let failure, !cancelled.current { throw failure }
  }

  func urlSession(
    _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void
  ) {
    let code = (response as? HTTPURLResponse)?.statusCode ?? 0
    do {
      guard code == 200 || code == 206 else { throw TipitiError("O servidor respondeu \(code).") }
      if code == 200 {  // Range ignored: start over
        try? FileManager.default.removeItem(atPath: Storage.partialModel)
        written = 0
      }
      file = try append(to: Storage.partialModel)
      completionHandler(.allow)
    } catch {
      failure = error
      completionHandler(.cancel)
    }
  }

  func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
    do {
      try file?.write(contentsOf: data)
      written += Int64(data.count)
      progress(written)
    } catch {
      failure = error
      dataTask.cancel()
    }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
    if failure == nil { failure = error }
    done.signal()
  }
}
