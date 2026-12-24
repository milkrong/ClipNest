import AppKit

#if CN_SMOKE
  private let board = NSPasteboard.withUniqueName()
#else
  private var board: NSPasteboard { NSPasteboard.general }
#endif

// Each result buffer transfers ownership to Rust. The caller frees it with cn_free.
private func bytes(_ data: Data, _ count: UnsafeMutablePointer<Int>) -> UnsafeMutableRawPointer? {
  count.pointee = data.count
  guard !data.isEmpty, let result = malloc(data.count) else { return nil }
  data.copyBytes(to: result.assumingMemoryBound(to: UInt8.self), count: data.count)
  return result
}
@_cdecl("cn_free") func releaseBuffer(_ p: UnsafeMutableRawPointer) { free(p) }
@_cdecl("cn_change") func change() -> Int {
  autoreleasepool { board.accessBehavior == .alwaysDeny ? -1 : board.changeCount }
}
@_cdecl("cn_read") func readClip(
  _ image: UnsafeMutablePointer<Bool>, _ n: UnsafeMutablePointer<Int>
) -> UnsafeMutableRawPointer? {
  autoreleasepool {
    guard let value = Payload.read(board) else { return nil }
    switch value {
    case .text(let text):
      image.pointee = false
      return bytes(Data(text.utf8), n)
    case .png(let data):
      image.pointee = true
      return bytes(data, n)
    }
  }
}
@_cdecl("cn_write") func writeClip(_ p: UnsafePointer<UInt8>, _ count: Int, _ image: Bool) -> Bool {
  autoreleasepool {
    let data = Data(bytes: p, count: count)
    let value = image ? Payload.png(data) : Payload.text(String(decoding: data, as: UTF8.self))
    return value.write(to: board)
  }
}
@_cdecl("cn_ocr") func recognize(
  _ p: UnsafePointer<UInt8>, _ count: Int, _ n: UnsafeMutablePointer<Int>
) -> UnsafeMutableRawPointer? {
  autoreleasepool { bytes(Data(Payload.recognize(Data(bytes: p, count: count)).utf8), n) }
}
typealias Callback = @convention(c) (Int32, UnsafeMutableRawPointer?, Int) -> Void
@MainActor private let capture = Capture()
@_cdecl("cn_capture") func selectRegion(_ callback: @escaping Callback) {
  DispatchQueue.main.async {
    guard !capture.busy else {
      callback(0, nil, 0)
      return
    }
    capture.completed = { payload in
      guard case .png(let data) = payload else {
        callback(0, nil, 0)
        return
      }
      var n = 0
      let p = bytes(data, &n)
      callback(1, p, n)
    }
    capture.failed = { message in
      var n = 0
      let p = bytes(Data(message.utf8), &n)
      callback(-1, p, n)
    }
    capture.begin()
  }
}
