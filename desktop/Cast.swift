import AVFoundation
import AppKit
import ScreenCaptureKit
import os

// The mixer is shared with the Windows version. See src/cast/mixer.rs.
@_silgen_name("cn_mixer_new") private func mixerNew(_ tracks: Int) -> OpaquePointer
@_silgen_name("cn_mixer_free") private func mixerFree(_ mixer: OpaquePointer)
@_silgen_name("cn_mixer_push") private func mixerPush(
  _ mixer: OpaquePointer, _ track: Int, _ at: Int64, _ left: UnsafePointer<Float>,
  _ right: UnsafePointer<Float>, _ count: Int)
@_silgen_name("cn_mixer_pull") private func mixerPull(
  _ mixer: OpaquePointer, _ until: Int64, _ out: UnsafeMutablePointer<Int16>, _ count: Int)

private let rate = 48_000.0

private struct Problem: Error { let message: String }

/// Turns sound of any format into 48 kHz floats, one buffer per channel.
private final class Resampler {
  private var converter: AVAudioConverter?

  func convert(_ sample: CMSampleBuffer) -> AVAudioPCMBuffer? {
    guard let description = sample.formatDescription,
      let basic = description.audioStreamBasicDescription
    else { return nil }
    var asbd = basic
    guard let source = AVAudioFormat(streamDescription: &asbd),
      let target = AVAudioFormat(
        commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: source.channelCount,
        interleaved: false)
    else { return nil }
    if converter?.inputFormat != source {
      converter = AVAudioConverter(from: source, to: target)
    }
    guard let converter else { return nil }
    return try? sample.withAudioBufferList { list, _ -> AVAudioPCMBuffer? in
      guard
        let input = AVAudioPCMBuffer(pcmFormat: source, bufferListNoCopy: list.unsafePointer),
        let output = AVAudioPCMBuffer(
          pcmFormat: target,
          frameCapacity: AVAudioFrameCount(
            Double(input.frameLength) * rate / source.sampleRate + 64))
      else { return nil }
      var used = false
      var error: NSError?
      converter.convert(to: output, error: &error) { _, status in
        status.pointee = used ? .noDataNow : .haveData
        defer { used = true }
        return used ? nil : input
      }
      return error == nil && output.frameLength > 0 ? output : nil
    }
  }
}

/// One recording. Everything after `begin` happens on `queue`.
private final class Cast: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
  private let queue = DispatchQueue(label: "local.clipnest.cast")
  private let writer: AVAssetWriter
  private let picture: AVAssetWriterInput
  private let frames: AVAssetWriterInputPixelBufferAdaptor
  private var sound: AVAssetWriterInput?
  private var tracks = [SCStreamOutputType: Int]()
  private var resamplers = [SCStreamOutputType: Resampler]()
  private let mixer: OpaquePointer
  private let format: CMAudioFormatDescription?
  private var stream: SCStream?
  private var timer: DispatchSourceTimer?
  private var start: CMTime?
  private var last: (pixels: CVPixelBuffer, time: CMTime)?
  private var written: Int64 = 0
  private var ended = false
  private let done: (String?) -> Void

  init(url: URL, width: Int, height: Int, sounds: [SCStreamOutputType], done: @escaping (String?) -> Void)
    throws
  {
    self.done = done
    writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
    // About 6 Mbit/s for 1080p, enough for sharp text.
    let bits = min(max(width * height * 3, 1_000_000), 40_000_000)
    picture = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height,
        AVVideoColorPropertiesKey: [
          AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
          AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
          AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
        ],
        AVVideoCompressionPropertiesKey: [
          AVVideoAverageBitRateKey: bits, AVVideoExpectedSourceFrameRateKey: 30,
          AVVideoMaxKeyFrameIntervalDurationKey: 4,
        ],
      ])
    picture.expectsMediaDataInRealTime = true
    frames = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: picture)
    writer.add(picture)
    mixer = mixerNew(sounds.count)
    var basic = AudioStreamBasicDescription(
      mSampleRate: rate, mFormatID: kAudioFormatLinearPCM,
      mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
      mBytesPerPacket: 4, mFramesPerPacket: 1, mBytesPerFrame: 4, mChannelsPerFrame: 2,
      mBitsPerChannel: 16, mReserved: 0)
    var description: CMAudioFormatDescription?
    CMAudioFormatDescriptionCreate(
      allocator: nil, asbd: &basic, layoutSize: 0, layout: nil, magicCookieSize: 0,
      magicCookie: nil, extensions: nil, formatDescriptionOut: &description)
    format = description
    super.init()
    for (index, type) in sounds.enumerated() {
      tracks[type] = index
      resamplers[type] = Resampler()
    }
    if !sounds.isEmpty {
      let input = AVAssetWriterInput(
        mediaType: .audio,
        outputSettings: [
          AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: rate, AVNumberOfChannelsKey: 2,
          AVEncoderBitRateKey: 160_000,
        ])
      input.expectsMediaDataInRealTime = true
      writer.add(input)
      sound = input
    }
  }

  deinit { mixerFree(mixer) }

  func begin(_ filter: SCContentFilter, _ config: SCStreamConfiguration) async throws {
    let stream = SCStream(filter: filter, configuration: config, delegate: self)
    try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
    for type in tracks.keys {
      try stream.addStreamOutput(self, type: type, sampleHandlerQueue: queue)
    }
    guard writer.startWriting() else {
      throw Problem(message: "无法写入录屏文件，请检查磁盘空间")
    }
    queue.sync { self.stream = stream }
    try await stream.startCapture()
    queue.async { [self] in
      guard !ended else { return }
      let timer = DispatchSource.makeTimerSource(queue: queue)
      timer.schedule(deadline: .now(), repeating: .milliseconds(100))
      timer.setEventHandler { [weak self] in self?.advance(final: false) }
      timer.resume()
      self.timer = timer
    }
  }

  private var now: CMTime { CMClockGetTime(CMClockGetHostTimeClock()) }

  func stream(
    _ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
    of type: SCStreamOutputType
  ) {
    guard !ended, sample.isValid else { return }
    if type == .screen {
      guard
        let info = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
          as? [[SCStreamFrameInfo: Any]],
        let raw = info.first?[.status] as? Int, SCFrameStatus(rawValue: raw) == .complete,
        let pixels = sample.imageBuffer
      else { return }
      let time = sample.presentationTimeStamp
      if start == nil {
        start = time
        writer.startSession(atSourceTime: time)
      }
      show(pixels, at: time)
      return
    }
    guard let start, let track = tracks[type], let buffer = resamplers[type]?.convert(sample),
      let channels = buffer.floatChannelData
    else { return }
    let offset = CMTimeGetSeconds(sample.presentationTimeStamp - start)
    let right = channels[buffer.format.channelCount > 1 ? 1 : 0]
    mixerPush(mixer, track, Int64(offset * rate), channels[0], right, Int(buffer.frameLength))
  }

  private func show(_ pixels: CVPixelBuffer, at time: CMTime) {
    if let last, time <= last.time { return }
    last = (pixels, time)
    if picture.isReadyForMoreMediaData { frames.append(pixels, withPresentationTime: time) }
  }

  /// Writes the sound so far. A still screen sends no pictures, so the last one is repeated.
  private func advance(final: Bool) {
    guard let start, let last else { return }
    if writer.status == .failed {
      end("录屏写入失败，请检查磁盘空间")
      return
    }
    let time = now
    if final || CMTimeGetSeconds(time - last.time) > 0.5 { show(last.pixels, at: time) }
    guard let sound, let format, sound.isReadyForMoreMediaData else { return }
    // Sound may arrive a little late.
    let length = CMTimeGetSeconds(time - start) - (final ? 0 : 0.3)
    let count = Int(Int64(max(length, 0) * rate) - written)
    guard count > 0 else { return }
    var samples = [Int16](repeating: 0, count: count * 2)
    mixerPull(mixer, written + Int64(count), &samples, count)
    var block: CMBlockBuffer?
    var buffer: CMSampleBuffer?
    let size = count * 4
    guard
      CMBlockBufferCreateWithMemoryBlock(
        allocator: nil, memoryBlock: nil, blockLength: size, blockAllocator: nil,
        customBlockSource: nil, offsetToData: 0, dataLength: size,
        flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block) == noErr, let block,
      CMBlockBufferReplaceDataBytes(
        with: samples, blockBuffer: block, offsetIntoDestination: 0, dataLength: size) == noErr,
      CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: nil, dataBuffer: block, formatDescription: format, sampleCount: count,
        presentationTimeStamp: start + CMTime(value: written, timescale: CMTimeScale(rate)),
        packetDescriptions: nil, sampleBufferOut: &buffer) == noErr, let buffer
    else { return }
    sound.append(buffer)
    written += Int64(count)
  }

  func stream(_ stream: SCStream, didStopWithError error: Error) {
    // The system's own menu can stop a recording too. That is no failure.
    let stopped = (error as? SCStreamError)?.code == .userStopped
    queue.async { self.end(stopped ? nil : "录屏已中断：\(error.localizedDescription)") }
  }

  func finish() { queue.async { self.end(nil) } }

  /// Closes the file, also after a failure, so what was recorded can be played.
  private func end(_ message: String?) {
    guard !ended else { return }
    timer?.cancel()
    timer = nil
    if writer.status == .writing { advance(final: true) }
    guard !ended else { return }
    ended = true
    stream?.stopCapture { _ in }
    stream = nil
    guard start != nil, writer.status == .writing else {
      writer.cancelWriting()
      done(message ?? "录屏没有写入任何画面，请重试")
      return
    }
    picture.markAsFinished()
    sound?.markAsFinished()
    writer.finishWriting { [self] in
      done(message ?? (writer.status == .completed ? nil : "无法保存录屏，请检查磁盘空间"))
    }
  }
}

/// A frame around the area. The recording leaves out this app's windows.
@MainActor private func outline(_ rect: CGRect) -> NSPanel? {
  guard let main = NSScreen.screens.first else { return nil }
  let line = 2.0
  let frame = CGRect(
    x: rect.minX, y: main.frame.height - rect.maxY, width: rect.width, height: rect.height
  ).insetBy(dx: -line, dy: -line)
  let panel = NSPanel(
    contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered,
    defer: false)
  panel.setFrame(frame, display: false)
  panel.level = .statusBar
  panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
  panel.isOpaque = false
  panel.backgroundColor = .clear
  panel.hasShadow = false
  panel.ignoresMouseEvents = true
  panel.canHide = false
  panel.hidesOnDeactivate = false
  panel.isReleasedWhenClosed = false
  let view = NSView(frame: CGRect(origin: .zero, size: frame.size))
  view.wantsLayer = true
  view.layer?.borderWidth = line
  view.layer?.borderColor = NSColor.systemRed.cgColor
  panel.contentView = view
  panel.orderFrontRegardless()
  return panel
}

private func prepare(_ rect: CGRect, _ sounds: [SCStreamOutputType]) async throws -> (
  SCContentFilter, SCStreamConfiguration
) {
  let content = try await SCShareableContent.excludingDesktopWindows(
    false, onScreenWindowsOnly: false)
  let middle = CGPoint(x: rect.midX, y: rect.midY)
  guard let display = content.displays.first(where: { $0.frame.contains(middle) }) else {
    throw Problem(message: "无法读取显示器")
  }
  let own = content.applications.filter { $0.processID == getpid() }
  let filter = SCContentFilter(
    display: display, excludingApplications: own, exceptingWindows: [])
  let config = SCStreamConfiguration()
  config.sourceRect = rect.offsetBy(dx: -display.frame.minX, dy: -display.frame.minY)
  // The hardware encoder takes no larger H.264 pictures, and only even sizes.
  let full = Double(filter.pointPixelScale)
  let scale = min(full, 4096 / rect.width, 2304 / rect.height)
  config.width = max(Int(rect.width * scale), 2) & ~1
  config.height = max(Int(rect.height * scale), 2) & ~1
  config.minimumFrameInterval = CMTime(value: 1, timescale: 30)
  config.queueDepth = 6
  config.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
  config.colorSpaceName = CGColorSpace.itur_709
  config.colorMatrix = CGDisplayStream.yCbCrMatrix_ITU_R_709_2
  config.showsCursor = true
  config.capturesAudio = sounds.contains(.audio)
  config.sampleRate = Int(rate)
  config.channelCount = 2
  config.excludesCurrentProcessAudio = true
  config.captureMicrophone = sounds.contains(.microphone)
  return (filter, config)
}

private let current = OSAllocatedUnfairLock<Cast?>(initialState: nil)
@MainActor private var border: NSPanel?

/// Reports 1 with eight numbers (the area and its screen), 0 if cancelled, or -1 with a message.
@_cdecl("cn_cast_select") func selectCast(_ callback: @escaping Callback) {
  func report(_ code: Int32, _ data: Data) {
    var n = 0
    let p = bytes(data, &n)
    callback(code, p, n)
  }
  DispatchQueue.main.async {
    guard !capture.busy else { return report(0, Data()) }
    capture.failed = { report(-1, Data($0.utf8)) }
    capture.choose { rect in
      guard let rect, let main = NSScreen.screens.first else { return report(0, Data()) }
      let screens = NSScreen.screens.map {
        CGRect(
          x: $0.frame.minX, y: main.frame.height - $0.frame.maxY, width: $0.frame.width,
          height: $0.frame.height)
      }
      let screen =
        screens.first { $0.contains(CGPoint(x: rect.midX, y: rect.midY)) } ?? screens[0]
      let numbers = [rect, screen].flatMap { [$0.minX, $0.minY, $0.width, $0.height] }
        .map { Int32($0) }
      report(1, numbers.withUnsafeBytes { Data($0) })
    }
  }
}

/// Reports 1 once the recording runs, then 0 when its file is closed. A failure reports -1
/// with a message, before or after the start.
@_cdecl("cn_cast_start") func startCast(
  _ x: Int32, _ y: Int32, _ width: Int32, _ height: Int32, _ system: Bool, _ microphone: Bool,
  _ path: UnsafePointer<UInt8>, _ count: Int, _ callback: @escaping Callback
) {
  let rect = CGRect(x: Int(x), y: Int(y), width: Int(width), height: Int(height))
  let url = URL(
    fileURLWithPath: String(
      decoding: UnsafeBufferPointer(start: path, count: count), as: UTF8.self))
  var sounds = [SCStreamOutputType]()
  if system { sounds.append(.audio) }
  if microphone { sounds.append(.microphone) }
  func fail(_ message: String) {
    var n = 0
    let p = bytes(Data(message.utf8), &n)
    callback(-1, p, n)
  }
  // Only the frame around the area needs the main thread.
  Task.detached {
    do {
      if microphone, await !AVCaptureDevice.requestAccess(for: .audio) {
        throw Problem(message: "请在系统设置 → 隐私与安全性 → 麦克风中允许 ClipNest，或关闭录屏的麦克风。")
      }
      let (filter, config) = try await prepare(rect, sounds)
      let cast = try Cast(url: url, width: config.width, height: config.height, sounds: sounds) {
        message in
        current.withLock { $0 = nil }
        DispatchQueue.main.async {
          border?.orderOut(nil)
          border = nil
        }
        if let message { fail(message) } else { callback(0, nil, 0) }
      }
      current.withLock { $0 = cast }
      do { try await cast.begin(filter, config) } catch {
        current.withLock { $0 = nil }
        throw error
      }
      DispatchQueue.main.async {
        // The recording may have ended in the meantime.
        if current.withLock({ $0 === cast }) { border = outline(rect) }
      }
      callback(1, nil, 0)
    } catch let problem as Problem {
      fail(problem.message)
    } catch {
      fail("无法开始录屏：\(error.localizedDescription)")
    }
  }
}

@_cdecl("cn_cast_stop") func stopCast() {
  current.withLock { $0 }?.finish()
}

@_cdecl("cn_reveal") func reveal(_ path: UnsafePointer<UInt8>, _ count: Int) {
  let file = String(decoding: UnsafeBufferPointer(start: path, count: count), as: UTF8.self)
  DispatchQueue.main.async {
    NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: file)])
  }
}
