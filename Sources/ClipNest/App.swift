import Carbon.HIToolbox
import SwiftUI

@main
@MainActor
final class App: NSObject, NSApplicationDelegate, NSWindowDelegate {
  static func main() {
    let app = NSApplication.shared
    let delegate = App()
    app.setActivationPolicy(.accessory)
    app.delegate = delegate
    withExtendedLifetime(delegate) { app.run() }
  }

  private let smoke = CommandLine.arguments.contains("--smoke")
  private lazy var history = History(board: .general, defaults: .standard)
  private lazy var startup = Startup()
  private let keys = Keys()
  private let capture = Capture()
  private var item: NSStatusItem!
  private var panel: KeyPanel?
  private var conflict = ""
  private var feedback: DispatchWorkItem?
  private var timer: Timer?
  private var iconName: String?

  func applicationDidFinishLaunching(_ notification: Notification) {
    if smoke {
      runSmoke()
      return
    }
    let login = Startup.isLogin(NSAppleEventManager.shared().currentAppleEvent)
    item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    item.button?.target = self
    item.button?.action = #selector(togglePanel)
    updateIcon()
    keys.action = { [weak self] key in
      if key == 1 { self?.startCapture() } else { self?.togglePanel() }
    }
    if !keys.add(1, kVK_ANSI_A) { conflict += "⌃⌥A " }
    if !keys.add(2, kVK_ANSI_V) { conflict += "⌃⌥V " }
    if !conflict.isEmpty { conflict += "注册失败，请从菜单栏操作。" }
    capture.failed = { [weak self] message in
      self?.history.notice = message
      self?.show()
    }
    capture.completed = { [weak self] payload in
      guard let self, let payload else { return }
      if history.copy(payload, shot: true) { flash() } else { show() }
    }
    timer = Timer.scheduledTimer(withTimeInterval: 0.45, repeats: true) { [weak self] _ in
      MainActor.assumeIsolated {
        self?.history.poll()
        if self?.feedback == nil { self?.updateIcon() }
      }
    }
    if !login { show() }
  }
  func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool
  {
    if !capture.busy { show() }
    return true
  }
  private func updateIcon() {
    let name = history.recording ? "square.stack.3d.up.fill" : "square.stack.3d.up"
    guard iconName != name else { return }
    iconName = name
    item.button?.image = NSImage(systemSymbolName: name, accessibilityDescription: "拾片")
    item.button?.toolTip = "拾片  ⌃⌥V  ·  " + (history.recording ? "记录中" : "已暂停")
  }
  private func flash() {
    guard !smoke else { return }
    feedback?.cancel()
    iconName = nil
    item.button?.image = NSImage(
      systemSymbolName: "checkmark.circle.fill", accessibilityDescription: "已复制")
    let task = DispatchWorkItem { [weak self] in
      self?.feedback = nil
      self?.updateIcon()
    }
    feedback = task
    DispatchQueue.main.asyncAfter(deadline: .now() + 1, execute: task)
  }
  @objc private func togglePanel() {
    guard !capture.busy else {
      capture.end(nil)
      return
    }
    if panel != nil { close() } else { show() }
  }
  private func startCapture() {
    guard !smoke else { return }
    if capture.busy {
      capture.end(nil)
      return
    }
    close()
    capture.begin()
  }
  private func choose(_ payload: Payload) {
    if history.copy(payload) {
      close()
      flash()
    }
  }
  private func close() {
    let current = panel
    panel = nil
    current?.delegate = nil
    current?.orderOut(nil)
    current?.contentView = nil
    startup.showing = false
    history.query = ""
    history.selected = nil
    history.confirming = false
    history.category = .all
  }
  func windowDidResignKey(_ notification: Notification) {
    if let window = notification.object as? NSWindow, window === panel { close() }
  }
  private func key(_ event: NSEvent) -> Bool {
    if (panel?.firstResponder as? NSTextView)?.hasMarkedText() == true { return false }
    if startup.showing {
      if event.keyCode == 53 {
        startup.showing = false
        return true
      }
      return false
    }
    if event.keyCode == 53 {
      if history.confirming { history.confirming = false } else { close() }
      return true
    }
    guard !history.confirming,
      event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty
    else { return false }
    switch event.keyCode {
    case 125: history.move(1)
    case 126: history.move(-1)
    case 36, 76: if let value = history.active?.payload { choose(value) }
    default: return false
    }
    return true
  }

  private func show() {
    guard panel == nil else { return }
    let p = KeyPanel(
      contentRect: NSRect(x: 0, y: 0, width: 760, height: 490),
      styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    p.becomesKeyOnlyIfNeeded = false
    p.isReleasedWhenClosed = false
    p.isFloatingPanel = true
    p.level = .floating
    p.hidesOnDeactivate = false
    p.animationBehavior = .none
    p.isOpaque = false
    p.backgroundColor = .clear
    p.hasShadow = true
    p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
    p.delegate = self
    p.handle = { [weak self] event in self?.key(event) ?? false }
    let root = HistoryPanel(
      history: history, startup: startup, capture: { [weak self] in self?.startCapture() },
      choose: { [weak self] in self?.choose($0) }, close: { [weak self] in self?.close() },
      conflict: conflict)
    p.contentView = NSHostingView(rootView: root.clipShape(RoundedRectangle(cornerRadius: 18)))
    p.center()
    panel = p
    p.makeKeyAndOrderFront(nil)
  }
}

extension App {
  private func runSmoke() {
    precondition(keys.add(1, kVK_ANSI_A) && keys.add(2, kVK_ANSI_V), "快捷键被占用")
    print("PASS: 注册 ⌃⌥A 和 ⌃⌥V")
    let frame = NSRect(x: 0, y: 0, width: 820, height: 388)
    let testPanel = KeyPanel(
      contentRect: frame, styleMask: [.borderless, .nonactivatingPanel],
      backing: .buffered, defer: false)
    let shade = Shade(frame: frame)
    testPanel.contentView = shade
    var result: CGRect?
    shade.finish = { result = $0 }
    @MainActor func mouse(_ type: NSEvent.EventType, _ point: CGPoint) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: point, modifierFlags: [], timestamp: 0,
        windowNumber: testPanel.windowNumber, context: nil, eventNumber: 1, clickCount: 1,
        pressure: 1)!
    }
    shade.mouseDown(with: mouse(.leftMouseDown, .init(x: 0, y: 388)))
    shade.mouseDragged(with: mouse(.leftMouseDragged, .init(x: 420, y: 100)))
    shade.mouseUp(with: mouse(.leftMouseUp, .init(x: 820, y: 0)))
    precondition(result == frame)
    shade.rightMouseDown(with: mouse(.rightMouseDown, .zero))
    precondition(result == nil)
    print("PASS: 模拟选区拖动与取消")
    let card = NSImage(size: NSSize(width: 820, height: 388))
    card.lockFocus()
    NSColor(calibratedRed: 0.05, green: 0.21, blue: 0.23, alpha: 1).setFill()
    NSRect(x: 0, y: 0, width: 820, height: 388).fill()
    let lines = ["CLIPNEST    /    DESIGN   04", "松林手记   Pine Notes", "Exploration  •  12.15"]
    for i in 0..<3 {
      (lines[i] as NSString).draw(
        at: CGPoint(x: 50, y: 300 - i * 112),
        withAttributes: [
          .font: NSFont.systemFont(ofSize: i == 1 ? 56 : 26, weight: .medium),
          .foregroundColor: i == 1 ? NSColor.white : NSColor.systemMint,
        ])
    }
    card.unlockFocus()
    guard let cg = card.cgImage(forProposedRect: nil, context: nil, hints: nil),
      let shot = Payload.encode(cg)
    else { fatalError("模拟图片生成失败") }
    let board = NSPasteboard.withUniqueName()
    history = History(board: board)
    history.toggle()
    for line in [
      "https://example.org/design", "明天 10:30 讨论配色方案", "标题使用苹方中黑，正文 16 pt", "松林手记 · 封面草案",
    ] {
      precondition(Payload.text(line).write(to: board))
      history.poll()
    }
    precondition(history.copy(shot, shot: true))
    show()
    Task {
      do {
        try await verifyPanel(board: board, shot: shot)
      } catch {
        fatalError("模拟面板验证失败: \(error)")
      }
    }
  }

  private func verifyPanel(board: NSPasteboard, shot: Payload) async throws {
    for _ in 0..<400 {
      if history.active?.recognition != nil { break }
      try await Task.sleep(nanoseconds: 100_000_000)
    }
    precondition(
      history.clips.count == 5 && history.active?.body.lowercased().contains("pine") == true,
      "40 秒内未得到预期识别结果")
    try await Task.sleep(nanoseconds: 500_000_000)
    @MainActor func snapshot(_ filename: String) throws {
      guard let view = panel?.contentView,
        let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)
      else { fatalError("面板未显示") }
      view.cacheDisplay(in: view.bounds, to: bitmap)
      let directory =
        ProcessInfo.processInfo.environment["CLIPNEST_SMOKE_DIR"]
        ?? FileManager.default.currentDirectoryPath
      let url = URL(fileURLWithPath: directory)
        .appendingPathComponent(
          filename)
      try bitmap.representation(using: .png, properties: [:])!.write(to: url)
    }
    try snapshot("Panel.png")
    startup.showing = true
    try await Task.sleep(nanoseconds: 350_000_000)
    print("登录项状态（只读）", startup.status.rawValue)
    try snapshot("Startup.png")
    @MainActor func press(_ code: UInt16) {
      let e = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
        windowNumber: panel!.windowNumber, context: nil, characters: "",
        charactersIgnoringModifiers: "",
        isARepeat: false, keyCode: code)!
      panel!.sendEvent(e)
    }
    press(53)
    precondition(!startup.showing && panel != nil)
    print("PASS: 设置面板打开与 Esc 返回")
    press(125)
    press(36)
    precondition(panel == nil && Payload.read(board) == .text("松林手记 · 封面草案"))
    show()
    history.query = "PINE"
    precondition(history.results.count == 1)
    press(36)
    precondition(panel == nil && Payload.read(board) == shot)
    history.clear()
    board.releaseGlobally()
    print("PASS: 模拟图文、识别、搜索、方向键、回车、独立剪贴板往返")
    NSApp.terminate(nil)
  }
}
