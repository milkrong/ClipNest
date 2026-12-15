import AppKit
import Carbon
import ServiceManagement
import SwiftUI

@MainActor
protocol LoginService {
  var status: SMAppService.Status { get }
  func register() throws
  func unregister() throws
}

extension SMAppService: LoginService {}

@MainActor
final class Startup: ObservableObject {
  private let service: LoginService
  @Published private(set) var status: SMAppService.Status
  @Published private(set) var errorMessage: String?
  @Published var showing = false

  init(service: LoginService = SMAppService.mainApp) {
    self.service = service
    status = service.status
  }

  static func isLogin(_ event: NSAppleEventDescriptor?) -> Bool {
    guard let event, event.eventID == kAEOpenApplication else { return false }
    let login = AEKeyword(keyAELaunchedAsLogInItem)
    return event.paramDescriptor(forKeyword: login) != nil
      || event.paramDescriptor(forKeyword: AEKeyword(keyAEPropData))?.enumCodeValue == login
  }

  var enabled: Bool { status == .enabled }
  private var registered: Bool { enabled || status == .requiresApproval }

  func refresh() {
    status = service.status
    errorMessage = nil
  }

  func setRegistered(_ value: Bool) {
    refresh()
    if value && status == .requiresApproval {
      SMAppService.openSystemSettingsLoginItems()
      return
    }
    guard value != registered else { return }
    do {
      if value { try service.register() } else { try service.unregister() }
      refresh()
      if value != registered { errorMessage = "系统未确认变更，请检查登录项。" }
    } catch {
      refresh()
      if value != registered {
        errorMessage = "无法更改登录项，请在系统设置中管理。\n" + error.localizedDescription
      }
    }
  }
}

struct StartupView: View {
  @ObservedObject var startup: Startup
  @ObservedObject var history: History

  private var loginHint: String {
    switch startup.status {
    case .requiresApproval: return "已登记，仍需在系统设置中允许拾片运行。"
    case .notFound: return "可尝试开启。如未生效，请在系统「登录时打开」中点击 + 添加拾片。"
    default: return "登录这台 Mac 后常驻菜单栏，不弹出历史面板。"
    }
  }

  private func option(_ title: String, _ icon: String, _ hint: String, _ binding: Binding<Bool>)
    -> some View
  {
    HStack(spacing: 16) {
      Image(systemName: icon).font(.title2).foregroundStyle(.tint).frame(width: 28)
      VStack(alignment: .leading, spacing: 5) {
        Text(title).font(.headline)
        Text(hint).foregroundStyle(.secondary)
      }
      Spacer()
      Toggle(title, isOn: binding).labelsHidden().accessibilityLabel(title)
    }
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      HStack {
        Button {
          startup.showing = false
        } label: {
          Label("返回历史", systemImage: "chevron.left")
        }.buttonStyle(.plain)
        Spacer()
        Text("启动与记录").font(.headline)
        Spacer()
        Button("完成") { startup.showing = false }.buttonStyle(.borderedProminent)
      }.padding(.horizontal, 22).frame(height: 58)
      Divider()
      VStack(alignment: .leading, spacing: 18) {
        Text("启动设置").font(.title2.bold())
        VStack(alignment: .leading, spacing: 16) {
          option(
            "登录时自动启动", "power", loginHint,
            Binding(get: { startup.enabled }, set: startup.setRegistered))
          if startup.status == .requiresApproval || startup.errorMessage != nil
            || startup.status == .notFound
          {
            if let message = startup.errorMessage {
              Text(message).font(.callout).foregroundStyle(.red).lineLimit(3)
            }
            HStack {
              Button("打开系统登录项设置") { SMAppService.openSystemSettingsLoginItems() }
              if startup.status == .requiresApproval {
                Button("撤销申请") { startup.setRegistered(false) }
              } else {
                Button("在访达中显示拾片") {
                  NSWorkspace.shared.activateFileViewerSelecting([Bundle.main.bundleURL])
                }
              }
            }
          }
          Divider()
          option(
            "记住上次记录状态", "arrow.clockwise.circle",
            "下次启动时恢复记录或暂停。关闭此项后，下次启动默认暂停。", $history.rememberRecording)
        }.toggleStyle(.switch).padding(20)
          .background(
            Color(nsColor: .controlBackgroundColor), in: RoundedRectangle(cornerRadius: 14))
        Label(
          history.rememberRecording && history.recording
            ? "下次启动会自动记录新复制的图文。"
            : "下次启动时，剪贴板记录将保持暂停。", systemImage: "info.circle")
        Text("仅记住开关状态。图文历史退出即清空，恢复时跳过剪贴板中已有的内容。")
          .foregroundStyle(.secondary).font(.callout)
      }.padding(.horizontal, 56).padding(.top, 26)
      Spacer(minLength: 8)
    }.frame(width: 760, height: 490)
      .background(Color(nsColor: .windowBackgroundColor))
      .tint(Color(red: 0.02, green: 0.48, blue: 0.42))
      .onAppear { startup.refresh() }
      .onReceive(
        NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)
      ) { _ in
        startup.refresh()
      }
  }
}
