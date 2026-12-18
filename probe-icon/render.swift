import AppKit

let arguments = Array(CommandLine.arguments.dropFirst())
let output = URL(fileURLWithPath: arguments.last!)
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
let looks: [(String, NSAppearance.Name)] = [("light", .aqua), ("dark", .darkAqua)]
for path in arguments.dropLast() {
  let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
  for (label, look) in looks {
    for backdrop in [NSColor(white: 0.93, alpha: 1), NSColor(white: 0.12, alpha: 1)] {
      var png: Data?
      NSAppearance(named: look)!.performAsCurrentDrawingAppearance {
        let icon = NSWorkspace.shared.icon(forFile: path)
        let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 512, pixelsHigh: 512, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        rep.size = NSSize(width: 512, height: 512)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        backdrop.setFill()
        NSRect(x: 0, y: 0, width: 512, height: 512).fill()
        icon.draw(in: NSRect(x: 0, y: 0, width: 512, height: 512))
        NSGraphicsContext.restoreGraphicsState()
        png = rep.representation(using: .png, properties: [:])
      }
      let tone = backdrop.whiteComponent > 0.5 ? "on-light" : "on-dark"
      try png!.write(to: output.appendingPathComponent("\(name)-\(label)-\(tone).png"))
    }
  }
}
