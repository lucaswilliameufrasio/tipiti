internal import NitroModules

/// iOS comes after Android and Linux (see docs/progresso.md). Until then every
/// call fails loudly instead of pretending to work.
final class HybridTipiti: HybridTipitiSpec {
  private func notYet() -> Error {
    RuntimeError.error(withMessage: "O Tipiti ainda não funciona no iOS.")
  }

  func recordingsDir() throws -> String {
    throw notYet()
  }

  func micPermission() throws -> MicPermission {
    throw notYet()
  }

  func requestMicPermission() throws -> any Promise<MicPermission> {
    throw notYet()
  }

  func startRecording(recordingId: String) throws -> any Promise<Void> {
    throw notYet()
  }

  func stopRecording() throws -> any Promise<Void> {
    throw notYet()
  }

  func recorderStatus() throws -> RecorderStatus {
    throw notYet()
  }

  func modelStatus() throws -> ModelStatus {
    throw notYet()
  }

  func downloadModel(url: String, sha256: String, totalBytes: Double) throws -> Void {
    throw notYet()
  }

  func cancelModelDownload() throws -> Void {
    throw notYet()
  }

  func importModel(sha256: String) throws -> any Promise<Bool> {
    throw notYet()
  }

  func deleteModel() throws -> Void {
    throw notYet()
  }

  func startTranscription(recordingId: String) throws -> Void {
    throw notYet()
  }

  func cancelTranscription() throws -> Void {
    throw notYet()
  }

  func jobStatus() throws -> JobStatus {
    throw notYet()
  }

  func play(recordingId: String, fromMs: Double) throws -> Void {
    throw notYet()
  }

  func pause() throws -> Void {
    throw notYet()
  }

  func playerStatus() throws -> PlayerStatus {
    throw notYet()
  }

  func readText(path: String) throws -> String? {
    throw notYet()
  }

  func writeText(path: String, content: String) throws -> Void {
    throw notYet()
  }

  func listDir(path: String) throws -> [String] {
    throw notYet()
  }

  func deletePath(path: String) throws -> Void {
    throw notYet()
  }

  func pathSize(path: String) throws -> Double {
    throw notYet()
  }

  func shareText(filename: String, content: String, mimeType: String) throws -> any Promise<Void> {
    throw notYet()
  }
}
