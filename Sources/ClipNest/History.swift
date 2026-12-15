import AppKit
import Combine

enum Category: String, CaseIterable {
  case all = "全部"
  case text = "文字"
  case image = "图片"
  case shot = "截图"
}

struct Clip: Identifiable {
  let id = UUID()
  let date = Date()
  let payload: Payload
  let shot: Bool
  var recognition: String?
  let icon: NSImage?
  let detail: String

  init(_ payload: Payload, shot: Bool) {
    self.payload = payload
    self.shot = shot
    switch payload {
    case .text(let s):
      detail = "\(s.count) 字"
      icon = nil
    case .png(let data):
      let size = NSImage(data: data)?.representations.first
      detail = "\(size?.pixelsWide ?? 0) × \(size?.pixelsHigh ?? 0)"
      icon = Payload.thumbnail(data, edge: 100).map { NSImage(cgImage: $0, size: .zero) }
    }
  }

  var kind: Category {
    if case .text = payload { return .text }
    return shot ? .shot : .image
  }
  var body: String {
    if case .text(let s) = payload { return s }
    return recognition ?? ""
  }
  var title: String {
    let line = body.prefix(150).split(whereSeparator: { $0.isNewline }).first
    return line.map(String.init) ?? (shot ? "选区截图" : "剪贴板图片")
  }
  func matches(_ query: String, _ filter: Category) -> Bool {
    guard filter == .all || filter == kind || (filter == .image && shot) else { return false }
    let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
    return term.isEmpty || body.localizedCaseInsensitiveContains(term)
      || kind.rawValue.contains(term) || detail.contains(term)
  }
}

@MainActor
final class History: ObservableObject {
  @Published private(set) var clips: [Clip] = []
  // A missing value disables restoration. False explicitly remembers a pause.
  private static let recordingKey = "rememberedRecording"
  private let defaults: UserDefaults?
  @Published private(set) var recording = false {
    didSet { saveRecording() }
  }
  @Published var rememberRecording = false {
    didSet { saveRecording() }
  }

  private func saveRecording() {
    if rememberRecording {
      defaults?.set(recording, forKey: Self.recordingKey)
    } else {
      defaults?.removeObject(forKey: Self.recordingKey)
    }
  }

  @Published var confirming = false
  @Published var query = ""
  @Published var category = Category.all
  @Published var selected: UUID?
  @Published var notice = ""
  private let board: NSPasteboard
  private var seen = 0
  private let limit: Int
  private let budget: Int
  private let queue = OperationQueue()
  private var jobs: [UUID: Operation] = [:]

  init(board: NSPasteboard, limit: Int = 50, budget: Int = 64 << 20, defaults: UserDefaults? = nil)
  {
    self.defaults = defaults
    self.board = board
    self.limit = limit
    self.budget = budget
    queue.maxConcurrentOperationCount = 1
    queue.qualityOfService = .utility
    if let previous = defaults?.object(forKey: Self.recordingKey) as? Bool {
      rememberRecording = true
      if previous {
        toggle()
        if !recording { saveRecording() }
      }
    }
  }

  var results: [Clip] { clips.filter { $0.matches(query, category) } }
  var active: Clip? {
    let list = results
    return list.first { $0.id == selected } ?? list.first
  }
  func move(_ step: Int) {
    let list = results
    guard !list.isEmpty else { return }
    let index = list.firstIndex { $0.id == selected } ?? 0
    selected = list[min(max(0, index + step), list.count - 1)].id
  }

  func toggle() {
    notice = ""
    if !recording {
      guard board.accessBehavior != .alwaysDeny else {
        notice = "剪贴板访问已被拒绝，请在系统设置中允许后再开启。"
        return
      }
      seen = board.changeCount
    }
    recording.toggle()
  }

  func poll() {
    guard recording else { return }
    let change = board.changeCount
    guard change != seen else { return }
    seen = change
    if board.accessBehavior == .alwaysDeny {
      recording = false
      notice = "无法读取剪贴板，已暂停。请检查系统设置。"
      return
    }
    guard let value = Payload.read(board), recording, board.changeCount == change else { return }
    insert(value)
  }

  @discardableResult
  func copy(_ payload: Payload, shot: Bool = false) -> Bool {
    guard payload.write(to: board) else {
      notice = "写入剪贴板失败，请重试。"
      return false
    }
    seen = board.changeCount
    if recording && shot { insert(payload, shot: true) }
    return true
  }

  private func insert(_ payload: Payload, shot: Bool = false) {
    guard payload.size <= budget else {
      notice = "内容过大，未加入历史。"
      return
    }
    var list = clips
    var entry = Clip(payload, shot: shot)
    if let index = list.firstIndex(where: { $0.payload == payload }) {
      let old = list.remove(at: index)
      stopJob(old.id)
      entry = Clip(payload, shot: shot || old.shot)
      entry.recognition = old.recognition
    }
    list.insert(entry, at: 0)
    var bytes = list.reduce(0) { $0 + $1.payload.size }
    while list.count > limit || bytes > budget {
      let old = list.removeLast()
      stopJob(old.id)
      bytes -= old.payload.size
    }
    clips = list
    if case .png(let data) = payload, entry.recognition == nil {
      let id = entry.id
      let job = BlockOperation()
      job.addExecutionBlock { [weak self, weak job] in
        guard job?.isCancelled == false else { return }
        let result = autoreleasepool { Payload.recognize(data) }
        guard job?.isCancelled == false else { return }
        DispatchQueue.main.async { [weak self] in self?.finish(id, result) }
      }
      jobs[id] = job
      queue.addOperation(job)
    }
  }
  private func finish(_ id: UUID, _ result: String) {
    jobs[id] = nil
    guard let i = clips.firstIndex(where: { $0.id == id }) else { return }
    clips[i].recognition = result
  }
  private func stopJob(_ id: UUID) {
    jobs.removeValue(forKey: id)?.cancel()
  }
  func remove(_ id: UUID) {
    stopJob(id)
    clips.removeAll { $0.id == id }
    selected = nil
  }
  func clear() {
    queue.cancelAllOperations()
    jobs.removeAll()
    clips = []
    query = ""
    selected = nil
    category = .all
    notice = ""
    if recording { seen = board.changeCount }
  }
}
