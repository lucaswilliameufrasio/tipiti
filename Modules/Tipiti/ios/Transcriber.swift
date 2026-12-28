internal import BackgroundTasks
internal import Foundation
internal import TipitiEngine
internal import UIKit

/// Transcribes one recording on the device with the shared C++ engine. Each
/// finished block is a file, so cancelling, a crash or iOS closing the app
/// loses at most the block in progress, and the next start resumes after it.
///
/// iOS 26 and later keep it running after the app is left, with progress shown
/// by the system. Before that, iOS freezes the app after a few seconds and the
/// same run goes on when the person comes back.
final class Transcriber {
  static let shared = Transcriber()

  struct Status {
    var state = JobState.idle
    var id = ""
    var doneMs = 0.0
    var totalMs = 0.0
    var blocksDone = 0.0
    var blocksTotal = 0.0
    var error = ""
  }

  private static let taskId = "app.tipiti.transcribe"

  let status = Locked(Status())
  fileprivate let cancelled = Locked(false)
  private var registered = false
  private var systemTask: BGTask?
  private var token = UIBackgroundTaskIdentifier.invalid

  func start(_ id: String) throws {
    let dir = try Storage.recording(id)
    guard status.current.state != .running else { return }
    cancelled.with { $0 = false }
    status.with { $0 = Status(state: .running, id: id) }
    keepRunning()
    let thread = Thread { [self] in
      let end = run(dir)
      status.with {
        $0.state = end.state
        $0.error = end.error
      }
      DispatchQueue.main.async { self.release(done: end.state == .done) }
    }
    thread.name = "tipiti-transcribe"
    thread.qualityOfService = .userInitiated
    thread.stackSize = 8 * 1024 * 1024
    thread.start()
  }

  func cancel() {
    cancelled.with { $0 = true }
  }

  fileprivate func progress(_ doneMs: Int64, _ totalMs: Int64, _ blocks: Int32, _ blocksTotal: Int32) {
    status.with {
      $0.doneMs = Double(doneMs)
      $0.totalMs = Double(totalMs)
      $0.blocksDone = Double(blocks)
      $0.blocksTotal = Double(blocksTotal)
    }
    DispatchQueue.main.async { self.report() }
  }

  private func run(_ dir: String) -> (state: JobState, error: String) {
    guard FileManager.default.fileExists(atPath: Storage.model) else {
      return (.error, "o modelo ainda não foi baixado")
    }
    // The engine is built with these instructions (iPhone 11 and later).
    var dotProduct: Int32 = 0
    var length = MemoryLayout<Int32>.size
    sysctlbyname("hw.optional.arm.FEAT_DotProd", &dotProduct, &length, nil, 0)
    guard dotProduct == 1 else {
      return (.error, "este aparelho é antigo demais para transcrever; o áudio continua disponível")
    }

    var message = [CChar](repeating: 0, count: 512)
    var engine: OpaquePointer?
    let threads = Int32(min(4, max(1, ProcessInfo.processInfo.activeProcessorCount)))
    guard tp_engine_open(Storage.model, threads, &engine, &message, message.count) == TP_OK else {
      return (.error, String(cString: message))
    }
    defer { tp_engine_close(engine) }

    var options = tp_run_options()
    tp_run_options_init(&options)
    options.on_progress = { _, done, total, blocks, blocksTotal in
      Transcriber.shared.progress(done, total, blocks, blocksTotal)
    }
    options.should_abort = { _ in Transcriber.shared.cancelled.current ? 1 : 0 }
    let result = "pt".withCString { language in
      options.language = language
      return tp_engine_transcribe(engine, dir, &options, &message, message.count)
    }
    switch result {
    case TP_OK: return (.done, "")
    case TP_ABORTED: return (.cancelled, "")
    default: return (.error, String(cString: message))
    }
  }

  // --- background, main thread only -------------------------------------------

  private func keepRunning() {
    token = UIApplication.shared.beginBackgroundTask(withName: Self.taskId) { [self] in
      UIApplication.shared.endBackgroundTask(token)
      token = .invalid
    }
    guard #available(iOS 26.0, *) else { return }
    if !registered {
      registered = BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.taskId, using: .main) { [self] task in
        guard status.current.state == .running else {
          task.setTaskCompleted(success: true)
          return
        }
        systemTask = task
        task.expirationHandler = { Transcriber.shared.cancel() }
        report()
      }
    }
    let request = BGContinuedProcessingTaskRequest(
      identifier: Self.taskId, title: "Transcrevendo no aparelho", subtitle: "Começando")
    // Without it the transcription still runs while the app is open.
    try? BGTaskScheduler.shared.submit(request)
  }

  private func report() {
    guard #available(iOS 26.0, *), let task = systemTask as? BGContinuedProcessingTask else { return }
    let now = status.current
    guard now.totalMs > 0 else { return }
    task.progress.totalUnitCount = Int64(now.totalMs)
    task.progress.completedUnitCount = Int64(now.doneMs)
    task.updateTitle(task.title, subtitle: "Parte \(Int(now.blocksDone)) de \(Int(now.blocksTotal))")
  }

  private func release(done: Bool) {
    guard status.current.state != .running else { return }
    systemTask?.setTaskCompleted(success: done)
    systemTask = nil
    BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.taskId)
    if token != .invalid {
      UIApplication.shared.endBackgroundTask(token)
      token = .invalid
    }
  }
}
