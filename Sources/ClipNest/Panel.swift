import SwiftUI

private let teal = Color(red: 0.02, green: 0.48, blue: 0.42)
private let muted = Color.secondary.opacity(0.08)

private struct Picture: View {
  let data: Data
  @State private var preview: NSImage?
  var body: some View {
    Group {
      if let preview {
        Image(nsImage: preview).resizable().scaledToFit()
          .clipShape(RoundedRectangle(cornerRadius: 7))
      } else {
        ProgressView()
      }
    }.onAppear {
      if let cg = Payload.thumbnail(data, edge: 850) {
        preview = NSImage(cgImage: cg, size: .zero)
      }
    }
  }
}

struct HistoryPanel: View {
  @ObservedObject var history: History
  @ObservedObject var startup: Startup
  var capture: () -> Void
  var choose: (Payload) -> Void
  var close: () -> Void
  var conflict: String
  @FocusState private var focused: Bool

  var body: some View {
    if startup.showing {
      StartupView(startup: startup, history: history)
    } else {
      historyView
    }
  }

  private var historyView: some View {
    VStack(spacing: 0) {
      HStack(spacing: 10) {
        Image(systemName: "square.stack.3d.up.fill").font(.title2).foregroundStyle(teal)
        Text("拾片").font(.headline)
        Text("ClipNest").foregroundStyle(.secondary)
        Spacer()
        Button {
          history.toggle()
          focused = true
        } label: {
          Label(
            history.recording ? "暂停记录" : "开启记录",
            systemImage: history.recording ? "pause.circle" : "play.circle.fill"
          )
          .foregroundStyle(history.recording ? Color.secondary : teal)
        }.help("记录新复制的图文，历史退出即清空")
        Divider().frame(height: 14)
        Button(action: capture) {
          Label("选区截图  ⌃⌥A", systemImage: "viewfinder")
        }.foregroundStyle(teal)
        Button {
          history.confirming = false
          startup.showing = true
        } label: {
          Image(systemName: "gearshape").font(.title3)
        }.help("启动与记录").accessibilityLabel("启动与记录")
        Menu {
          Button("清空历史…") { history.confirming = true }.disabled(history.clips.isEmpty)
          Divider()
          Button("退出拾片") { NSApp.terminate(nil) }
        } label: {
          Image(systemName: "ellipsis.circle").font(.title3)
        }
        .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize().help("更多操作")
        Button(action: close) { Image(systemName: "xmark").foregroundStyle(.secondary) }.help(
          "关闭  Esc")
      }.buttonStyle(.plain).padding(.horizontal, 20).frame(height: 48)

      HStack(spacing: 10) {
        Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
        TextField("搜索文字、图片中的字或尺寸", text: $history.query)
          .textFieldStyle(.plain).font(.system(size: 15)).focused($focused)
        if !history.query.isEmpty {
          Button {
            history.query = ""
            focused = true
          } label: {
            Image(systemName: "xmark.circle.fill")
          }
          .buttonStyle(.plain).foregroundStyle(.secondary)
        }
        ForEach(Category.allCases, id: \.self) { cat in
          Button {
            history.category = cat
            focused = true
          } label: {
            Text(cat.rawValue).fontWeight(.medium).padding(.horizontal, 9).padding(.vertical, 5)
              .foregroundStyle(history.category == cat ? .white : Color.secondary)
              .background(history.category == cat ? teal : .clear, in: Capsule())
          }.buttonStyle(.plain)
        }
      }.padding(.horizontal, 14).frame(height: 44).background(
        muted, in: RoundedRectangle(cornerRadius: 11)
      )
      .padding(.horizontal, 16).padding(.bottom, 12)

      if !conflict.isEmpty { Text(conflict).foregroundStyle(.orange).padding(.bottom, 8) }
      if !history.notice.isEmpty {
        HStack {
          Text(history.notice)
          Button("知道了") { history.notice = "" }
        }.padding(.bottom, 8)
      }
      Divider()
      if history.confirming {
        VStack(spacing: 14) {
          Text("清空全部 \(history.clips.count) 条历史？").font(.title2)
          Text("清空后无法找回。系统剪贴板中的内容会保留。").foregroundStyle(.secondary)
          HStack {
            Button("取消") {
              history.confirming = false
              focused = true
            }
            Button("确认清空", role: .destructive) {
              history.clear()
              history.confirming = false
              focused = true
            }
          }
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
      } else if let current = history.active {
        HStack(spacing: 0) {
          ScrollViewReader { proxy in
            ScrollView {
              LazyVStack(spacing: 3) {
                ForEach(history.results) { clip in
                  row(clip, current.id == clip.id).id(clip.id)
                }
              }.padding(9)
            }.onChange(of: current.id, initial: true) { _, id in proxy.scrollTo(id) }
          }.frame(width: 308)
          Divider()
          preview(current).id(current.id)
        }
      } else {
        let empty = history.clips.isEmpty
        VStack(spacing: 12) {
          Image(systemName: empty ? "square.on.square.dashed" : "magnifyingglass")
            .font(.system(size: 36, weight: .light)).foregroundStyle(teal)
          Text(empty ? (history.recording ? "等你复制第一条内容" : "把截图和文字放在一起") : "没有找到匹配的内容")
            .font(.title3.bold())
          if empty {
            Text(
              history.recording
                ? "按 ⌃⌥A 截图，或在其他应用中复制图片、文字。"
                : "开启后只记录新复制的图文，最多 50 条，退出即清空。\n未标记的密码也可能被记录，复制敏感内容前请暂停。"
            )
            .multilineTextAlignment(.center).lineSpacing(5).foregroundStyle(.secondary)
            if !history.recording {
              Button(history.rememberRecording ? "开启记录" : "开启本次记录") { history.toggle() }
                .buttonStyle(.borderedProminent).tint(teal)
            }
          } else {
            Button("查看全部") {
              history.query = ""
              history.category = .all
            }
          }
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
      }
      Divider()
      HStack(spacing: 9) {
        Circle().fill(history.recording ? teal : Color.secondary).frame(width: 7, height: 7)
        Text(history.recording ? "仅本机 · \(history.clips.count) 条" : "已暂停 · 截图仅复制")
        Spacer()
        Text("⌃⌥V  历史     ↑↓  选择     ↩  复制后按 ⌘V 粘贴")
        if let current = history.active, !history.confirming {
          Button {
            choose(current.payload)
          } label: {
            Label("复制", systemImage: "doc.on.doc").padding(.horizontal, 4)
          }.buttonStyle(.borderedProminent).tint(teal)
        }
      }.font(.callout).foregroundStyle(.secondary).padding(.horizontal, 18).frame(height: 46)
    }.frame(width: 760, height: 490)
      .background(Color(nsColor: .windowBackgroundColor))
      .onAppear { focused = true }
      .onChange(of: history.query) { _, _ in history.selected = nil }
      .onChange(of: history.category) { _, _ in history.selected = nil }
  }

  private func row(_ clip: Clip, _ active: Bool) -> some View {
    HStack(spacing: 11) {
      Group {
        if let image = clip.icon {
          Image(nsImage: image).resizable().scaledToFill()
        } else {
          Image(systemName: "text.alignleft").font(.system(size: 17)).foregroundStyle(teal)
        }
      }.frame(width: 39, height: 39).background(muted).clipShape(RoundedRectangle(cornerRadius: 8))
      VStack(alignment: .leading, spacing: 5) {
        Text(clip.title).fontWeight(.medium).lineLimit(1)
        HStack {
          Text(clip.kind.rawValue)
          Text(clip.detail)
          Spacer()
          Text(clip.date, style: .time)
        }.font(.caption).foregroundStyle(.secondary)
      }
    }.padding(10).background(
      active ? teal.opacity(0.14) : .clear, in: RoundedRectangle(cornerRadius: 10)
    )
    .contentShape(Rectangle())
    .onTapGesture(count: 2) { choose(clip.payload) }
    .onTapGesture {
      history.selected = clip.id
      focused = true
    }
    .accessibilityAddTraits(.isButton)
  }

  private func preview(_ clip: Clip) -> some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Text(clip.kind.rawValue + "  ·  " + clip.detail)
        Spacer()
        Button {
          history.remove(clip.id)
        } label: {
          Image(systemName: "trash")
        }
        .buttonStyle(.plain).help("移除此条记录")
      }.foregroundStyle(.secondary)
      switch clip.payload {
      case .text(let s):
        ScrollView {
          Text(String(s.prefix(12000))).font(.system(size: 16)).lineSpacing(6)
            .frame(maxWidth: .infinity, alignment: .leading)
          if s.count > 12000 { Text("仅预览前 12000 字，复制将保留全文").foregroundStyle(.secondary) }
        }
      case .png(let data):
        Picture(data: data).frame(maxWidth: .infinity, maxHeight: .infinity)
        Divider()
        HStack {
          Label("图中文字", systemImage: "text.viewfinder").foregroundStyle(.secondary)
          Spacer()
          if !clip.body.isEmpty {
            Button("复制文字") { choose(.text(clip.body)) }.buttonStyle(.plain).foregroundStyle(teal)
          }
        }
        ScrollView {
          Text(clip.recognition == nil ? "正在本机识别…" : (clip.body.isEmpty ? "未识别出文字" : clip.body))
            .frame(maxWidth: .infinity, alignment: .leading)
        }.frame(height: 50)
      }
    }.padding(20).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      .background(Color(nsColor: .textBackgroundColor).opacity(0.45))
  }
}
