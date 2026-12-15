import AppKit
import Carbon
import ServiceManagement
import XCTest

@testable import ClipNest

@MainActor
private final class FakeLogin: LoginService {
  var status = SMAppService.Status.notRegistered
  var needsApproval = false
  var fail = false
  var calls = 0

  func register() throws {
    calls += 1
    if fail { throw CocoaError(.fileWriteNoPermission) }
    status = needsApproval ? .requiresApproval : .enabled
  }

  func unregister() throws {
    calls += 1
    if fail { throw CocoaError(.fileWriteNoPermission) }
    status = .notRegistered
  }
}

final class StartupTests: XCTestCase {
  @MainActor func testDefaultPausedAndOptOut() async throws {
    let name = "ClipNestTests." + UUID().uuidString
    let defaults = try XCTUnwrap(UserDefaults(suiteName: name))
    let board = NSPasteboard.withUniqueName()
    defer {
      defaults.removePersistentDomain(forName: name)
      board.releaseGlobally()
    }
    let h = History(board: board, defaults: defaults)
    XCTAssertFalse(h.recording)
    XCTAssertFalse(h.rememberRecording)
    h.toggle()
    XCTAssertFalse(History(board: board, defaults: defaults).recording)
    h.rememberRecording = true
    XCTAssertTrue(History(board: board, defaults: defaults).recording)
    h.rememberRecording = false
    XCTAssertTrue(h.recording)
    let next = History(board: board, defaults: defaults)
    XCTAssertFalse(next.recording)
    XCTAssertFalse(next.rememberRecording)
    XCTAssertTrue((defaults.persistentDomain(forName: name) ?? [:]).isEmpty)
  }

  @MainActor func testRestoresBothStatesWithoutOldContent() async throws {
    let name = "ClipNestTests." + UUID().uuidString
    let defaults = try XCTUnwrap(UserDefaults(suiteName: name))
    let board = NSPasteboard.withUniqueName()
    defer {
      defaults.removePersistentDomain(forName: name)
      board.releaseGlobally()
    }
    let h = History(board: board, defaults: defaults)
    h.rememberRecording = true
    h.toggle()
    XCTAssertTrue(Payload.text("模拟旧内容").write(to: board))
    h.poll()
    XCTAssertEqual(h.clips.count, 1)
    let next = History(board: board, defaults: UserDefaults(suiteName: name))
    XCTAssertTrue(next.recording)
    XCTAssertTrue(next.rememberRecording)
    next.poll()
    XCTAssertTrue(next.clips.isEmpty)
    XCTAssertTrue(Payload.text("模拟新内容").write(to: board))
    next.poll()
    XCTAssertEqual(next.clips.map(\.body), ["模拟新内容"])
    next.toggle()
    let paused = History(board: board, defaults: defaults)
    XCTAssertTrue(paused.rememberRecording)
    XCTAssertFalse(paused.recording)
    XCTAssertEqual(
      defaults.persistentDomain(forName: name) as? [String: Bool], ["rememberedRecording": false])
  }

  @MainActor func testRegistrationAndRefresh() async {
    let service = FakeLogin()
    let startup = Startup(service: service)
    XCTAssertEqual(service.calls, 0)
    startup.setRegistered(true)
    startup.setRegistered(true)
    XCTAssertEqual(service.calls, 1)
    XCTAssertEqual(startup.status, .enabled)
    service.status = .requiresApproval
    startup.refresh()
    XCTAssertEqual(startup.status, .requiresApproval)
    XCTAssertFalse(startup.enabled)
    startup.setRegistered(false)
    XCTAssertFalse(startup.enabled)
    service.needsApproval = true
    startup.setRegistered(true)
    XCTAssertEqual(startup.status, .requiresApproval)
    XCTAssertFalse(startup.enabled)
    service.status = .enabled
    startup.refresh()
    XCTAssertEqual(startup.status, .enabled)
  }

  @MainActor func testFailureReflectsSystemState() async {
    let service = FakeLogin()
    let startup = Startup(service: service)
    service.fail = true
    startup.setRegistered(true)
    XCTAssertFalse(startup.enabled)
    XCTAssertNotNil(startup.errorMessage)
    service.status = .enabled
    startup.setRegistered(false)
    XCTAssertTrue(startup.enabled)
    XCTAssertNotNil(startup.errorMessage)
  }

  @MainActor func testMissingItemCanAttemptRegistration() async {
    let service = FakeLogin()
    service.status = .notFound
    let startup = Startup(service: service)
    XCTAssertFalse(startup.enabled)
    startup.setRegistered(true)
    XCTAssertTrue(startup.enabled)
    XCTAssertEqual(service.calls, 1)
  }

  @MainActor func testLoginEvent() async {
    let event = NSAppleEventDescriptor(
      eventClass: AEEventClass(kCoreEventClass),
      eventID: AEEventID(kAEOpenApplication), targetDescriptor: nil,
      returnID: AEReturnID(kAutoGenerateReturnID), transactionID: AETransactionID(kAnyTransactionID)
    )
    XCTAssertFalse(Startup.isLogin(nil))
    XCTAssertFalse(Startup.isLogin(event))
    event.setParam(
      NSAppleEventDescriptor(enumCode: AEKeyword(keyAELaunchedAsLogInItem)),
      forKeyword: AEKeyword(keyAEPropData))
    XCTAssertTrue(Startup.isLogin(event))
  }
}
