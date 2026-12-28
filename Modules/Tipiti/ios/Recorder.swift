internal import AVFoundation
internal import UIKit

/// Records the microphone to `mic-NNNN.pcm` files (16 kHz, mono, s16le), one
/// per five minutes, as docs/formato-gravacao.md describes. Data is fsynced
/// every five seconds, so a killed app loses at most a few. The `audio`
/// background mode keeps it running with the screen locked.
///
/// A phone call takes the microphone away. The recording then waits and goes on
/// in the same file afterwards; the audio before the call is already saved.
final class Recorder {
  static let shared = Recorder()
  static let minFreeBytes: Int64 = 64 * 1024 * 1024

  struct Status {
    var recording = false
    var failed = false
    var id = ""
    var elapsedMs = 0.0
    var level = 0.0
    var error = ""
  }

  private static let rate = 16_000.0
  private static let segmentSamples: Int64 = 16_000 * 300
  private static let paused = "Gravação pausada: outro app está usando o microfone (uma ligação, por exemplo). O áudio até aqui está salvo."

  let status = Locked(Status())
  var isRecording: Bool { status.current.recording }

  private let disk = DispatchQueue(label: "app.tipiti.recorder", qos: .userInitiated)
  private var engine: AVAudioEngine?
  private var waiting = false
  private var writer: Writer?

  private init() {
    let center = NotificationCenter.default
    center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
      guard let self, self.isRecording else { return }
      if note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt == AVAudioSession.InterruptionType.began.rawValue {
        self.wait()
      } else {
        self.resume()
      }
    }
    for name in [Notification.Name.AVAudioEngineConfigurationChange, AVAudioSession.mediaServicesWereResetNotification] {
      center.addObserver(forName: name, object: nil, queue: .main) { [weak self] note in
        guard let self, self.isRecording, !self.waiting else { return }
        if let changed = note.object as? AVAudioEngine, changed !== self.engine { return }
        self.resume()
      }
    }
    center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
      guard let self, self.isRecording, self.waiting else { return }
      self.resume()
    }
  }

  func start(_ id: String) throws {
    let dir = try Storage.recording(id)
    guard AVAudioSession.sharedInstance().recordPermission == .granted else {
      throw TipitiError("sem permissão de microfone")
    }
    guard !isRecording else { throw TipitiError("já existe uma gravação em andamento") }
    guard Storage.freeBytes() >= Self.minFreeBytes else { throw TipitiError("pouco espaço livre para gravar") }
    Player.shared.pause()
    try FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)

    let writer = Writer(dir: dir)
    self.writer = writer
    try attach()
    try Storage.write(String(Int64(Date().timeIntervalSince1970 * 1000)), to: dir + "/recording.lock")
    waiting = false
    status.with { $0 = Status(recording: true, id: id, elapsedMs: writer.elapsedMs) }
  }

  func stop() {
    finish(error: "")
  }

  /// Opens the microphone and starts writing what it hears.
  private func attach() throws {
    detach()
    let session = AVAudioSession.sharedInstance()
    try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker])
    try session.setActive(true)
    let engine = AVAudioEngine()
    let input = engine.inputNode
    let source = input.outputFormat(forBus: 0)
    guard source.sampleRate > 0, source.channelCount > 0,
      let target = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Self.rate, channels: 1, interleaved: true),
      let converter = AVAudioConverter(from: source, to: target)
    else {
      throw TipitiError("o microfone não abriu (outro app pode estar usando)")
    }
    input.installTap(onBus: 0, bufferSize: AVAudioFrameCount(source.sampleRate / 10), format: source) { [weak self] heard, _ in
      let room = AVAudioFrameCount(Double(heard.frameLength) * Self.rate / source.sampleRate) + 32
      guard let self, let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: room) else { return }
      var given = false
      converter.convert(to: out, error: nil) { _, state in
        // One buffer per call; the converter keeps its state for the next.
        state.pointee = given ? .noDataNow : .haveData
        defer { given = true }
        return given ? nil : heard
      }
      guard out.frameLength > 0, let samples = out.int16ChannelData?[0] else { return }
      let block = Array(UnsafeBufferPointer(start: samples, count: Int(out.frameLength)))
      self.disk.async { self.save(block) }
    }
    engine.prepare()
    do {
      try engine.start()
    } catch {
      input.removeTap(onBus: 0)
      throw error
    }
    self.engine = engine
  }

  private func detach() {
    engine?.inputNode.removeTap(onBus: 0)
    engine?.stop()
    engine = nil
  }

  private func wait() {
    waiting = true
    detach()
    status.with {
      $0.level = 0
      $0.error = Self.paused
    }
  }

  private func resume() {
    do {
      try attach()
      waiting = false
      status.with { $0.error = "" }
    } catch {
      wait()  // tried again when the call ends or the app comes back
    }
  }

  private func save(_ block: [Int16]) {
    guard isRecording, let writer else { return }
    do {
      try writer.append(block, segmentSamples: Self.segmentSamples)
      let peak = block.reduce(0) { max($0, abs(Int($1))) }
      status.with {
        $0.elapsedMs = writer.elapsedMs
        $0.level = Double(peak) / 32_768
      }
      if writer.shouldCheckSpace, Storage.freeBytes() < Self.minFreeBytes {
        throw TipitiError("Pouco espaço livre: a gravação parou e o áudio até aqui foi salvo.")
      }
    } catch {
      let message = error is TipitiError
        ? error.localizedDescription
        : "A gravação parou: \(error.localizedDescription). O áudio até aqui foi salvo."
      DispatchQueue.main.async { self.finish(error: message) }
    }
  }

  private func finish(error: String) {
    guard isRecording else { return }
    detach()
    disk.sync {
      writer?.close()
      writer = nil
      status.with {
        $0.recording = false
        $0.level = 0
        $0.failed = !error.isEmpty
        $0.error = error
      }
    }
    waiting = false
    if let dir = try? Storage.recording(status.current.id) {
      try? FileManager.default.removeItem(atPath: dir + "/recording.lock")
    }
    try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
  }
}

/// Appends samples to the current segment. Used only from the recorder's queue
/// once the recording started.
private final class Writer {
  private let dir: String
  private var index: Int
  private var total: Int64
  private var file: FileHandle?
  private var inFile: Int64 = 0
  private var syncedAt = Date()
  private var checkedAt = Date.distantPast

  init(dir: String) {
    self.dir = dir
    // Continue after the segments already there.
    let existing = Storage.segments(dir)
    index = existing.count
    total = existing.reduce(0) { $0 + $1.samples }
  }

  var elapsedMs: Double { Double(total) / 16 }

  var shouldCheckSpace: Bool {
    guard Date().timeIntervalSince(checkedAt) >= 10 else { return false }
    checkedAt = Date()
    return true
  }

  func append(_ block: [Int16], segmentSamples: Int64) throws {
    if file == nil || inFile >= segmentSamples {
      close()
      let path = Storage.segment(dir, index)
      guard FileManager.default.createFile(atPath: path, contents: nil), let next = FileHandle(forWritingAtPath: path) else {
        throw TipitiError("Não foi possível criar o arquivo de áudio. O áudio até aqui foi salvo.")
      }
      file = next
      index += 1
      inFile = 0
    }
    try file?.write(contentsOf: block.withUnsafeBytes { Data($0) })
    inFile += Int64(block.count)
    total += Int64(block.count)
    if Date().timeIntervalSince(syncedAt) >= 5 {
      try file?.synchronize()
      syncedAt = Date()
    }
  }

  func close() {
    try? file?.synchronize()
    try? file?.close()
    file = nil
  }
}
