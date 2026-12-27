import AppKit
import XCTest

@testable import ClipNest

final class SelectionTests: XCTestCase {
  @MainActor func testOnlyAClickCanSelectTheWholeScreen() async {
    let shade = Shade(frame: CGRect(x: 0, y: 0, width: 1440, height: 900))
    shade.clickable = true
    func event(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: CGPoint(x: x, y: y), modifierFlags: [], timestamp: 0,
        windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
    }
    func select(_ x: CGFloat, _ y: CGFloat, returning: Bool = false) -> CGRect? {
      var results: [CGRect?] = []
      shade.finish = { results.append($0) }
      shade.mouseDown(with: event(.leftMouseDown, 100, 100))
      if returning { shade.mouseDragged(with: event(.leftMouseDragged, 500, 600)) }
      shade.mouseUp(with: event(.leftMouseUp, x, y))
      XCTAssertEqual(results.count, 1)
      return results.first ?? nil
    }
    XCTAssertEqual(select(100, 100), shade.bounds)
    XCTAssertNil(select(100, 100, returning: true))
    XCTAssertNil(select(500, 101))
    XCTAssertNil(select(101, 600))
    XCTAssertEqual(select(500, 600), CGRect(x: 100, y: 100, width: 400, height: 500))
    shade.clickable = false
    XCTAssertNil(select(100, 100))
  }
}
