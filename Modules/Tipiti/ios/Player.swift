internal import AVFoundation

/// Plays the raw PCM segments of a recording from any position. Everything
/// here runs on the main thread except reading the files.
final class Player {
  static let shared = Player()

  private static let rate = 16_000.0
  private static let chunk = 8_000  // half a second
  private static let ahead = 4

  private(set) var id = ""
  private(set) var playing = false
  private(set) var durationMs = 0.0
  private var stoppedAtMs = 0.0
  private var startedAtMs = 0.0

  private let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false)!
  private var engine: AVAudioEngine?
  private var node: AVAudioPlayerNode?
  private var generation = 0
  private let files = DispatchQueue(label: "app.tipiti.player")

  private init() {
    let center = NotificationCenter.default
    center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
      if note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt == AVAudioSession.InterruptionType.began.rawValue {
        self?.pause()
      }
    }
    center.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) { [weak self] note in
      // Headphones pulled out: stop instead of going on through the speaker.
      let reason = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
      if reason == AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue {
        self?.pause()
      }
    }
    center.addObserver(forName: .AVAudioEngineConfigurationChange, object: nil, queue: .main) { [weak self] note in
      guard let self, self.playing, note.object as? AVAudioEngine === self.engine else { return }
      try? self.play(self.id, fromMs: self.positionMs)
    }
  }

  var positionMs: Double {
    guard playing, let node, let time = node.lastRenderTime, time.isSampleTimeValid,
      let played = node.playerTime(forNodeTime: time)
    else {
      return playing ? startedAtMs : stoppedAtMs
    }
    let elapsed = Double(played.sampleTime) / played.sampleRate * 1000
    return min(durationMs, startedAtMs + max(0, elapsed))
  }

  func play(_ recordingId: String, fromMs: Double) throws {
    let segments = Storage.segments(try Storage.recording(recordingId))
    halt()
    let total = segments.reduce(0) { $0 + $1.samples }
    id = recordingId
    durationMs = Double(total) * 1000 / Self.rate
    let from = min(max(0, fromMs), durationMs)
    startedAtMs = from
    stoppedAtMs = from
    let first = Int64(from * Self.rate / 1000)
    guard first < total else { return }

    // While recording, the session already allows playback.
    if !Recorder.shared.isRecording {
      try AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio)
      try AVAudioSession.sharedInstance().setActive(true)
    }
    let engine = AVAudioEngine()
    let node = AVAudioPlayerNode()
    engine.attach(node)
    engine.connect(node, to: engine.mainMixerNode, format: format)
    try engine.start()
    self.engine = engine
    self.node = node
    playing = true

    let mine = generation
    let reader = SegmentReader(segments: segments, from: first)
    files.async { [self] in
      for _ in 0..<Self.ahead {
        feed(node, reader, mine)
      }
      DispatchQueue.main.async { [self] in
        if generation == mine {
          node.play()
        }
      }
    }
  }

  func pause() {
    guard playing else { return }
    stoppedAtMs = positionMs
    halt()
  }

  private func halt() {
    generation += 1
    playing = false
    node?.stop()
    engine?.stop()
    node = nil
    engine = nil
  }

  /// Queues the next half second; each one consumed asks for another.
  private func feed(_ node: AVAudioPlayerNode, _ reader: SegmentReader, _ mine: Int) {
    let samples = reader.next(Self.chunk)
    guard !samples.isEmpty,
      let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(samples.count))
    else {
      return
    }
    buffer.frameLength = AVAudioFrameCount(samples.count)
    let out = buffer.floatChannelData![0]
    for (i, sample) in samples.enumerated() {
      out[i] = Float(Int16(littleEndian: sample)) / 32_768
    }
    let last = reader.finished
    node.scheduleBuffer(buffer, completionCallbackType: last ? .dataPlayedBack : .dataConsumed) { [weak self] _ in
      guard let self else { return }
      if last {
        DispatchQueue.main.async {
          if self.generation == mine {
            self.stoppedAtMs = self.durationMs
            self.halt()
          }
        }
      } else {
        self.files.async { self.feed(node, reader, mine) }
      }
    }
  }
}

/// Reads samples across the segments of a recording.
private final class SegmentReader {
  private var rest: [(path: String, samples: Int64)]
  private var skip: Int64
  private var file: FileHandle?
  private var left: Int64 = 0

  init(segments: [(path: String, samples: Int64)], from: Int64) {
    rest = segments
    skip = from
    while let first = rest.first, skip >= first.samples {
      skip -= first.samples
      rest.removeFirst()
    }
  }

  var finished: Bool { left == 0 && !rest.contains { $0.samples > 0 } }

  func next(_ count: Int) -> [Int16] {
    while left == 0 {
      guard !rest.isEmpty else { return [] }
      let segment = rest.removeFirst()
      file = FileHandle(forReadingAtPath: segment.path)
      try? file?.seek(toOffset: UInt64(skip * 2))
      left = file == nil ? 0 : segment.samples - skip
      skip = 0
    }
    let data = (try? file?.read(upToCount: Int(min(Int64(count), left)) * 2)) ?? Data()
    guard data.count >= 2 else {
      left = 0
      return next(count)
    }
    left -= Int64(data.count / 2)
    return data.withUnsafeBytes { raw in
      (0..<raw.count / 2).map { raw.loadUnaligned(fromByteOffset: $0 * 2, as: Int16.self) }
    }
  }
}
