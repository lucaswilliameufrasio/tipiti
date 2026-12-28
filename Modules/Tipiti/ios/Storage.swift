internal import Foundation

/// JavaScript receives `description` as the message.
struct TipitiError: LocalizedError, CustomStringConvertible {
  let description: String
  init(_ message: String) { description = message }
  var errorDescription: String? { description }
}

/// Everything the app keeps lives in Application Support/tipiti: recordings,
/// the speech model and settings. It stays out of iCloud backups, like on
/// Android, and can be written while the phone is locked.
enum Storage {
  static let root: String = {
    let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    var url = base.appendingPathComponent("tipiti", isDirectory: true)
    try? FileManager.default.createDirectory(
      at: url, withIntermediateDirectories: true,
      attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication])
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try? url.setResourceValues(values)
    return url.path
  }()

  static let recordings = folder("recordings")
  static let model = folder("models") + "/cohere-transcribe-2.0-nano-Q8_0.gguf"
  static let partialModel = folder("models") + "/model.part"

  private static func folder(_ name: String) -> String {
    let path = root + "/" + name
    try? FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: true)
    return path
  }

  static func recording(_ id: String) throws -> String {
    guard id.range(of: "^[A-Za-z0-9_-]{1,64}$", options: .regularExpression) != nil else {
      throw TipitiError("id de gravação inválido")
    }
    return recordings + "/" + id
  }

  static func segment(_ dir: String, _ index: Int) -> String {
    dir + String(format: "/mic-%04d.pcm", index)
  }

  /// PCM segments of a recording, in order, with their length in samples.
  static func segments(_ dir: String) -> [(path: String, samples: Int64)] {
    var out: [(path: String, samples: Int64)] = []
    while true {
      let path = segment(dir, out.count)
      guard FileManager.default.fileExists(atPath: path) else { return out }
      out.append((path, size(path) / 2))
    }
  }

  static func size(_ path: String) -> Int64 {
    let attributes = try? FileManager.default.attributesOfItem(atPath: path)
    return (attributes?[.size] as? NSNumber)?.int64Value ?? 0
  }

  static func freeBytes() -> Int64 {
    let values = try? URL(fileURLWithPath: root).resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
    if let free = values?.volumeAvailableCapacityForImportantUsage, free > 0 {
      return free
    }
    let attributes = try? FileManager.default.attributesOfFileSystem(forPath: root)
    return (attributes?[.systemFreeSize] as? NSNumber)?.int64Value ?? 0
  }

  /// Paths handed in from JavaScript must stay inside the app's folder.
  static func checkInside(_ path: String) throws -> String {
    var parts: [Substring] = []
    for part in path.split(separator: "/") where part != "." {
      if part == ".." {
        _ = parts.popLast()
      } else {
        parts.append(part)
      }
    }
    let clean = "/" + parts.joined(separator: "/")
    guard path.hasPrefix("/"), clean == root || clean.hasPrefix(root + "/") else {
      throw TipitiError("caminho fora do app: \(path)")
    }
    return clean
  }

  /// Replaces the file in one step, so a crash leaves the old or the new one.
  static func write(_ content: String, to path: String) throws {
    let folder = (path as NSString).deletingLastPathComponent
    try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
    let temporary = path + ".tmp"
    guard FileManager.default.createFile(atPath: temporary, contents: nil),
      let file = FileHandle(forWritingAtPath: temporary)
    else {
      throw TipitiError("não foi possível salvar \((path as NSString).lastPathComponent)")
    }
    try file.write(contentsOf: Data(content.utf8))
    try file.synchronize()
    try file.close()
    try move(temporary, to: path)
  }

  static func move(_ from: String, to: String) throws {
    guard rename(from, to) == 0 else {
      throw TipitiError("não foi possível salvar \((to as NSString).lastPathComponent)")
    }
  }
}

/// A value read from JavaScript's thread and written from others.
final class Locked<Value> {
  private let lock = NSLock()
  private var value: Value
  init(_ value: Value) { self.value = value }

  var current: Value { with { $0 } }

  @discardableResult
  func with<Result>(_ body: (inout Value) throws -> Result) rethrows -> Result {
    lock.lock()
    defer { lock.unlock() }
    return try body(&value)
  }
}
