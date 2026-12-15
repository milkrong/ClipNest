import AppKit
import XCTest

@testable import ClipNest

final class HistoryTests: XCTestCase {
  @MainActor func testPauseResume() async {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let h = History(board: board)
    XCTAssertFalse(h.recording)
    XCTAssertTrue(Payload.text("启动前").write(to: board))
    h.toggle()
    h.poll()
    XCTAssertTrue(h.clips.isEmpty)
    XCTAssertTrue(Payload.text("新复制").write(to: board))
    h.poll()
    XCTAssertEqual(h.clips.map(\.body), ["新复制"])
    h.toggle()
    XCTAssertTrue(Payload.text("暂停中").write(to: board))
    h.poll()
    h.toggle()
    h.poll()
    XCTAssertEqual(h.clips.map(\.body), ["新复制"])
    h.clear()
    h.poll()
    XCTAssertTrue(h.clips.isEmpty)
    XCTAssertEqual(Payload.read(board), .text("暂停中"))
  }

  @MainActor func testPrivacyFlags() async {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let h = History(board: board)
    h.toggle()
    for type in Payload.ignored {
      board.clearContents()
      let item = NSPasteboardItem()
      item.setString("模拟", forType: .string)
      item.setString("1", forType: .init(type))
      XCTAssertTrue(board.writeObjects([item]))
      h.poll()
    }
    XCTAssertTrue(h.clips.isEmpty)
  }

  @MainActor func testDedupSearchAndLimit() async {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let h = History(board: board, limit: 3, budget: 18)
    h.toggle()
    for s in ["alpha", "Beta", "beta", "abc", "Beta"] {
      XCTAssertTrue(Payload.text(s).write(to: board))
      h.poll()
    }
    XCTAssertEqual(h.clips.map(\.body), ["Beta", "abc", "beta"])
    h.query = " BET "
    XCTAssertEqual(h.results.map(\.body), ["Beta", "beta"])
    h.move(1)
    XCTAssertEqual(h.active?.body, "beta")
    h.remove(h.active!.id)
    XCTAssertEqual(h.results.count, 1)
    h.category = .image
    XCTAssertTrue(h.results.isEmpty)
    XCTAssertTrue(Payload.text("1234567890123456").write(to: board))
    h.poll()
    XCTAssertEqual(h.clips.count, 1)
  }

  func testRectOnSecondaryScreen() {
    let screen = CGRect(x: -1280, y: 80, width: 1280, height: 720)
    let bounds = CGRect(origin: .zero, size: screen.size)
    let r = Selection.rect(.init(x: 450, y: 400), .init(x: -4, y: 300), bounds: bounds)
    XCTAssertEqual(r, CGRect(x: 0, y: 300, width: 450, height: 100))
    XCTAssertEqual(
      Selection.displayRect(r!, screen: screen, primaryHeight: 900),
      CGRect(x: -1280, y: 420, width: 450, height: 100))
    XCTAssertNil(Selection.rect(.zero, .zero, bounds: bounds))
  }
}

extension HistoryTests {
  @MainActor func testExternalImageAndPausedScreenshot() async throws {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let h = History(board: board)
    let ctx = try XCTUnwrap(
      CGContext(
        data: nil, width: 90, height: 72, bitsPerComponent: 8,
        bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    ctx.setFillColor(CGColor(red: 0, green: 0.4, blue: 1, alpha: 1))
    ctx.fill(CGRect(x: 0, y: 0, width: 90, height: 72))
    let image = try XCTUnwrap(ctx.makeImage())
    let shot = try XCTUnwrap(Payload.encode(image))
    XCTAssertTrue(h.copy(shot, shot: true))
    XCTAssertEqual(Payload.read(board), shot)
    XCTAssertTrue(h.clips.isEmpty)
    h.toggle()
    h.poll()
    XCTAssertTrue(h.clips.isEmpty)
    XCTAssertTrue(shot.write(to: board))
    h.poll()
    XCTAssertEqual(h.active?.kind, .image)
    XCTAssertEqual(h.active?.detail, "90 × 72")
    h.category = .shot
    XCTAssertNil(h.active)
    XCTAssertTrue(h.copy(shot, shot: true))
    h.poll()
    XCTAssertEqual(h.active?.kind, .shot)
    XCTAssertEqual(h.clips.count, 1)
    h.category = .image
    XCTAssertEqual(h.active?.payload, shot)
    h.clear()
    try await Task.sleep(nanoseconds: 300_000_000)
    XCTAssertTrue(h.clips.isEmpty)
  }
}

extension HistoryTests {
  @MainActor func testPasteIntoAppKitControls() async throws {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let history = History(board: board)
    let editor = NSTextView(frame: NSRect(x: 0, y: 0, width: 300, height: 80))
    editor.isRichText = false
    XCTAssertTrue(history.copy(.text("松林手记 · Pine Notes")))
    XCTAssertTrue(editor.readSelection(from: board, type: .string))
    XCTAssertEqual(editor.string, "松林手记 · Pine Notes")
    let sample = try XCTUnwrap(NSImage(systemSymbolName: "square.stack", accessibilityDescription: nil))
    let cg = try XCTUnwrap(sample.cgImage(forProposedRect: nil, context: nil, hints: nil))
    let png = try XCTUnwrap(Payload.encode(cg))
    XCTAssertTrue(history.copy(png, shot: true))
    let receiver = try XCTUnwrap(NSImage(pasteboard: board))
    XCTAssertTrue(receiver.isValid)
    XCTAssertEqual(receiver.representations.first?.pixelsWide, cg.width)
  }
}
