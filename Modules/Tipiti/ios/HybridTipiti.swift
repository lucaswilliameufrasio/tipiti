internal import AVFoundation
internal import NitroModules
internal import UIKit
internal import UniformTypeIdentifiers

/// iOS side of src/Tipiti.nitro.ts. JavaScript calls it on the main thread.
final class HybridTipiti: HybridTipitiSpec {
  private var picker: ModelPicker?

  func recordingsDir() throws -> String { Storage.recordings }

  // --- permissions -------------------------------------------------------------

  func micPermission() throws -> MicPermission { Self.permission() }

  private static func permission() -> MicPermission {
    switch AVAudioSession.sharedInstance().recordPermission {
    case .granted: return .granted
    case .denied: return .blocked  // iOS asks once; after that only Settings changes it
    default: return .undetermined
    }
  }

  func requestMicPermission() throws -> any Promise<MicPermission> {
    let promise = Promise___Tipiti__MicPermission.pending()
    AVAudioSession.sharedInstance().requestRecordPermission { _ in
      DispatchQueue.main.async { promise.resolve(result: Self.permission()) }
    }
    return promise
  }

  // --- recording ---------------------------------------------------------------

  func startRecording(recordingId: String) throws -> any Promise<Void> {
    let promise = Promise_void.pending()
    do {
      try Recorder.shared.start(recordingId)
      promise.resolve()
    } catch {
      promise.reject(error: TipitiError(error.localizedDescription))
    }
    return promise
  }

  func stopRecording() throws -> any Promise<Void> {
    Recorder.shared.stop()
    let promise = Promise_void.pending()
    promise.resolve()
    return promise
  }

  func recorderStatus() throws -> RecorderStatus {
    let now = Recorder.shared.status.current
    return RecorderStatus(
      state: now.recording ? .recording : now.failed ? .error : .idle, recordingId: now.id, elapsedMs: now.elapsedMs,
      level: now.level, freeBytes: Double(FreeSpace.bytes()), error: now.error)
  }

  // --- model ---------------------------------------------------------------------

  func modelStatus() throws -> ModelStatus {
    let now = ModelStore.shared.status()
    return ModelStatus(
      state: now.state, path: Storage.model, downloadedBytes: Double(now.downloaded), totalBytes: Double(now.total),
      error: now.error)
  }

  func downloadModel(url: String, sha256: String, totalBytes: Double) throws {
    try ModelStore.shared.download(url, sha256: sha256, total: Int64(totalBytes))
  }

  func cancelModelDownload() throws { ModelStore.shared.cancel() }

  func importModel(sha256: String) throws -> any Promise<Bool> {
    let promise = Promise_bool.pending()
    guard let screen = Self.topScreen() else {
      promise.resolve(result: false)
      return promise
    }
    let picker = ModelPicker { [weak self] url in
      self?.picker = nil
      guard let url else {
        promise.resolve(result: false)
        return
      }
      ModelStore.shared.install(url, sha256: sha256) { promise.resolve(result: $0) }
    }
    self.picker = picker
    screen.present(picker.controller, animated: true)
    return promise
  }

  func deleteModel() throws { ModelStore.shared.delete() }

  // --- transcription ---------------------------------------------------------------

  func startTranscription(recordingId: String) throws { try Transcriber.shared.start(recordingId) }

  func cancelTranscription() throws { Transcriber.shared.cancel() }

  func jobStatus() throws -> JobStatus {
    let now = Transcriber.shared.status.current
    return JobStatus(
      state: now.state, recordingId: now.id, doneMs: now.doneMs, totalMs: now.totalMs, blocksDone: now.blocksDone,
      blocksTotal: now.blocksTotal, error: now.error)
  }

  // --- playback ----------------------------------------------------------------------

  func play(recordingId: String, fromMs: Double) throws {
    do {
      try Player.shared.play(recordingId, fromMs: fromMs)
    } catch {
      throw TipitiError(error.localizedDescription)
    }
  }

  func pause() throws { Player.shared.pause() }

  func playerStatus() throws -> PlayerStatus {
    let player = Player.shared
    return PlayerStatus(
      playing: player.playing, recordingId: player.id, positionMs: player.positionMs, durationMs: player.durationMs)
  }

  // --- files -----------------------------------------------------------------------

  func readText(path: String) throws -> String? {
    try? String(contentsOfFile: try Storage.checkInside(path), encoding: .utf8)
  }

  func writeText(path: String, content: String) throws {
    try Storage.write(content, to: try Storage.checkInside(path))
  }

  func listDir(path: String) throws -> [String] {
    ((try? FileManager.default.contentsOfDirectory(atPath: try Storage.checkInside(path))) ?? []).sorted()
  }

  func deletePath(path: String) throws {
    let target = try Storage.checkInside(path)
    guard target != Storage.root else { throw TipitiError("não apago a pasta do app") }
    if FileManager.default.fileExists(atPath: target) {
      try FileManager.default.removeItem(atPath: target)
    }
  }

  func pathSize(path: String) throws -> Double {
    let target = try Storage.checkInside(path)
    var folder: ObjCBool = false
    guard FileManager.default.fileExists(atPath: target, isDirectory: &folder) else { return 0 }
    guard folder.boolValue else { return Double(Storage.size(target)) }
    let inside = FileManager.default.enumerator(atPath: target)
    var sum: Int64 = 0
    while inside?.nextObject() != nil {
      if inside?.fileAttributes?[.type] as? FileAttributeType == .typeRegular {
        sum += (inside?.fileAttributes?[.size] as? NSNumber)?.int64Value ?? 0
      }
    }
    return Double(sum)
  }

  func shareText(filename: String, content: String, mimeType: String) throws -> any Promise<Void> {
    let promise = Promise_void.pending()
    guard let screen = Self.topScreen() else {
      promise.reject(error: TipitiError("app sem tela para abrir o compartilhamento"))
      return promise
    }
    do {
      let folder = FileManager.default.temporaryDirectory.appendingPathComponent("share", isDirectory: true)
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      let file = folder.appendingPathComponent(filename.replacingOccurrences(of: "/", with: "_"))
      try content.write(to: file, atomically: true, encoding: .utf8)
      let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
      // iPad shows it as a popover, which needs somewhere to point at.
      sheet.popoverPresentationController?.sourceView = screen.view
      sheet.popoverPresentationController?.sourceRect = CGRect(
        x: screen.view.bounds.midX, y: screen.view.bounds.maxY - 80, width: 1, height: 1)
      screen.present(sheet, animated: true)
      promise.resolve()
    } catch {
      promise.reject(error: TipitiError(error.localizedDescription))
    }
    return promise
  }

  private static func topScreen() -> UIViewController? {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    let windows = (scenes.first { $0.activationState == .foregroundActive } ?? scenes.first)?.windows
    var top = (windows?.first { $0.isKeyWindow } ?? windows?.first)?.rootViewController
    while let next = top?.presentedViewController, !next.isBeingDismissed {
      top = next
    }
    return top
  }
}

/// Asking iOS for the free space is slow and the recording screen polls ten
/// times a second.
private enum FreeSpace {
  private static var value: Int64 = 0
  private static var readAt = Date.distantPast

  static func bytes() -> Int64 {
    if Date().timeIntervalSince(readAt) > 5 {
      value = Storage.freeBytes()
      readAt = Date()
    }
    return value
  }
}

/// The system file picker with a single answer.
private final class ModelPicker: NSObject, UIDocumentPickerDelegate {
  let controller = UIDocumentPickerViewController(forOpeningContentTypes: [.item])
  private let picked: (URL?) -> Void

  init(picked: @escaping (URL?) -> Void) {
    self.picked = picked
    super.init()
    controller.delegate = self
  }

  func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
    picked(urls.first)
  }

  func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
    picked(nil)
  }
}
