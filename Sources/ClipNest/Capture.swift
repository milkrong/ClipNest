import AppKit
import Carbon.HIToolbox
import ScreenCaptureKit

final class Keys {
  private var refs: [EventHotKeyRef] = []
  private var handler: EventHandlerRef?
  var action: ((UInt32) -> Void)?

  init() {
    var spec = EventTypeSpec(
      eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
    InstallEventHandler(
      GetApplicationEventTarget(),
      { _, event, pointer in
        guard let event, let pointer else { return OSStatus(eventNotHandledErr) }
        var key = EventHotKeyID()
        let status = GetEventParameter(
          event, EventParamName(kEventParamDirectObject),
          EventParamType(typeEventHotKeyID), nil, MemoryLayout<EventHotKeyID>.size, nil, &key)
        guard status == noErr, key.signature == 0x434E_5354 else {
          return OSStatus(eventNotHandledErr)
        }
        Unmanaged<Keys>.fromOpaque(pointer).takeUnretainedValue().action?(key.id)
        return noErr
      }, 1, &spec, Unmanaged.passUnretained(self).toOpaque(), &handler)
  }

  func add(_ id: UInt32, _ code: Int) -> Bool {
    var ref: EventHotKeyRef?
    let key = EventHotKeyID(signature: 0x434E_5354, id: id)
    guard handler != nil,
      RegisterEventHotKey(
        UInt32(code), UInt32(controlKey | optionKey),
        key, GetApplicationEventTarget(), 0, &ref) == noErr, let ref
    else { return false }
    refs.append(ref)
    return true
  }
  deinit {
    for ref in refs { UnregisterEventHotKey(ref) }
    if let handler { RemoveEventHandler(handler) }
  }
}

enum Selection {
  static func rect(_ a: CGPoint, _ b: CGPoint, bounds: CGRect) -> CGRect? {
    let r = CGRect(
      x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x),
      height: abs(a.y - b.y)
    ).intersection(bounds).integral
    return !r.isNull && r.width >= 2 && r.height >= 2 ? r : nil
  }

  static func displayRect(_ local: CGRect, screen: CGRect, primaryHeight: CGFloat) -> CGRect {
    CGRect(
      x: screen.minX + local.minX, y: primaryHeight - screen.minY - local.maxY,
      width: local.width, height: local.height)
  }
}

final class KeyPanel: NSPanel {
  override var canBecomeKey: Bool { true }
  var handle: ((NSEvent) -> Bool)?
  override func sendEvent(_ event: NSEvent) {
    if event.type == .keyDown && handle?(event) == true { return }
    super.sendEvent(event)
  }
}

final class Shade: NSView {
  var finish: ((CGRect?) -> Void)?
  var hint = "拖动选区截图    ·    Esc 取消"
  /// A click without a drag selects the whole screen.
  var clickable = false
  private var start: CGPoint?
  private var selection: CGRect?
  private var dragged = false
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func resetCursorRects() { addCursorRect(bounds, cursor: .crosshair) }
  override func mouseDown(with event: NSEvent) {
    start = convert(event.locationInWindow, from: nil)
    dragged = false
  }
  override func mouseDragged(with event: NSEvent) {
    guard let start else { return }
    let end = convert(event.locationInWindow, from: nil)
    if abs(start.x - end.x) >= 2 || abs(start.y - end.y) >= 2 { dragged = true }
    selection = Selection.rect(start, end, bounds: bounds)
    needsDisplay = true
  }
  override func mouseUp(with event: NSEvent) {
    guard start != nil else { return }
    mouseDragged(with: event)
    start = nil
    finish?(selection ?? (clickable && !dragged ? bounds : nil))
  }
  override func rightMouseDown(with event: NSEvent) { finish?(nil) }
  override func draw(_ dirtyRect: NSRect) {
    NSColor.black.withAlphaComponent(0.29).setFill()
    bounds.fill()
    if let r = selection {
      NSColor.clear.setFill()
      r.fill(using: .copy)
      NSColor.white.setStroke()
      NSBezierPath(rect: r).stroke()
    }
    let title =
      selection.map { "\(Int($0.width)) × \(Int($0.height)) pt" } ?? hint
    let label = NSAttributedString(
      string: title,
      attributes: [
        .font: NSFont.systemFont(ofSize: 14, weight: .medium), .foregroundColor: NSColor.white,
      ])
    let size = label.size()
    let rect = CGRect(
      x: bounds.midX - size.width / 2, y: bounds.maxY - 94, width: size.width, height: size.height)
    NSColor.black.withAlphaComponent(0.76).setFill()
    NSBezierPath(roundedRect: rect.insetBy(dx: -15, dy: -9), xRadius: 10, yRadius: 10).fill()
    label.draw(in: rect)
  }
}

@MainActor
final class Capture {
  private var panels = [KeyPanel]()
  private(set) var busy = false
  var completed: ((Payload?) -> Void)?
  var failed: ((String) -> Void)?
  private var chosen: ((CGRect?) -> Void)?

  /// Asks for an area to record instead of taking a screenshot.
  func choose(_ done: @escaping (CGRect?) -> Void) {
    guard !busy else { return }
    chosen = done
    begin()
    if !busy { chosen = nil }
  }

  func begin() {
    guard !busy else { return }
    guard CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() else {
      failed?("请在系统设置 → 隐私与安全性 → 屏幕与系统音频录制中允许 ClipNest，然后重新打开。")
      return
    }
    guard let main = NSScreen.screens.first else { return }
    busy = true
    for screen in NSScreen.screens {
      let frame = screen.frame
      let panel = KeyPanel(
        contentRect: frame, styleMask: [.borderless, .nonactivatingPanel],
        backing: .buffered, defer: false)
      panel.setFrame(frame, display: false)
      panel.level = .screenSaver
      panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
      panel.isOpaque = false
      panel.backgroundColor = .clear
      panel.hasShadow = false
      panel.animationBehavior = .none
      panel.isReleasedWhenClosed = false
      let shade = Shade(frame: CGRect(origin: .zero, size: frame.size))
      if chosen != nil {
        shade.hint = "拖动选择录屏区域    ·    单击录制整个屏幕    ·    Esc 取消"
        shade.clickable = true
      }
      shade.finish = { [weak self] r in
        self?.end(
          r.map { Selection.displayRect($0, screen: frame, primaryHeight: main.frame.height) })
      }
      panel.handle = { [weak self] event in
        if event.keyCode == 53 {
          self?.end(nil)
          return true
        }
        return false
      }
      panel.contentView = shade
      panels.append(panel)
      panel.makeKeyAndOrderFront(nil)
    }
  }

  func end(_ rect: CGRect?) {
    guard !panels.isEmpty else { return }
    panels.forEach { $0.orderOut(nil) }
    panels.removeAll()
    if let done = chosen {
      chosen = nil
      busy = false
      done(rect)
      return
    }
    guard let rect else {
      busy = false
      completed?(nil)
      return
    }
    Task {
      defer { busy = false }
      do {
        try await Task.sleep(nanoseconds: 100_000_000)
        let image = try await SCScreenshotManager.captureImage(in: rect)
        guard let payload = await Task.detached(operation: { Payload.encode(image) }).value else {
          failed?("截图编码失败，请重试。")
          return
        }
        completed?(payload)
      } catch { failed?("截图失败，请检查屏幕录制权限后重试。") }
    }
  }
}
