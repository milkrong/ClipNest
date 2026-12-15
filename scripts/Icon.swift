import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])
for side in [16, 32, 128, 256, 512] {
  for scale in 1...2 {
    let n = scale * side
    let bitmap = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: n, pixelsHigh: n, bitsPerSample: 8,
      samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
      bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    let t = NSAffineTransform()
    t.scale(by: CGFloat(n) / 1024)
    t.concat()
    let tile = NSBezierPath(
      roundedRect: NSRect(x: 86, y: 86, width: 852, height: 852), xRadius: 200, yRadius: 200)
    NSGradient(
      starting: NSColor(srgbRed: 0.02, green: 0.64, blue: 0.54, alpha: 1),
      ending: NSColor(srgbRed: 0.01, green: 0.26, blue: 0.28, alpha: 1))!.draw(in: tile, angle: -65)
    for (index, angle) in [-12.0, 0.0].enumerated() {
      NSGraphicsContext.saveGraphicsState()
      let rotation = NSAffineTransform()
      rotation.translateX(by: 512, yBy: 512)
      rotation.rotate(byDegrees: CGFloat(angle))
      rotation.concat()
      let offset: CGFloat = index == 0 ? 40 : -34
      (index == 0 ? NSColor.systemMint : NSColor.white).setFill()
      NSBezierPath(
        roundedRect: NSRect(x: -238 + offset, y: -200 - offset, width: 476, height: 400),
        xRadius: 60, yRadius: 60
      ).fill()
      if index == 1 {
        NSColor(srgbRed: 0.015, green: 0.45, blue: 0.4, alpha: 1).setStroke()
        let line = NSBezierPath()
        line.lineCapStyle = .round
        line.lineJoinStyle = .round
        line.lineWidth = 37
        line.move(to: NSPoint(x: -162, y: 124))
        line.line(to: NSPoint(x: -162, y: -52))
        line.line(to: NSPoint(x: 98, y: -52))
        line.move(to: NSPoint(x: 96, y: -102))
        line.line(to: NSPoint(x: 96, y: 90))
        line.line(to: NSPoint(x: -210, y: 90))
        line.stroke()
      }
      NSGraphicsContext.restoreGraphicsState()
    }
    NSGraphicsContext.restoreGraphicsState()
    let name = "icon_\(side)x\(side)" + (scale == 2 ? "@2x" : "") + ".png"
    try bitmap.representation(using: .png, properties: [:])!.write(
      to: folder.appendingPathComponent(name))
  }
}
