import AppKit

struct SymbolInfo: Codable {
  let width: Double
  let height: Double
}

struct CursorInfo: Codable {
  let width: Double
  let height: Double
  let hotX: Double
  let hotY: Double
}

struct Manifest: Codable {
  var symbols: [String: SymbolInfo] = [:]
  var cursors: [String: CursorInfo] = [:]
  var colors: [String: String] = [:]
}

_ = NSApplication.shared
let output = URL(fileURLWithPath: CommandLine.arguments[1])
let request = try JSONSerialization.jsonObject(
  with: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[2]))) as! [String: [String]]
let fileManager = FileManager.default
for folder in ["icons", "symbols", "cursors"] {
  try fileManager.createDirectory(
    at: output.appendingPathComponent(folder), withIntermediateDirectories: true)
}

func writePNG(_ image: NSImage, size: NSSize, scale: CGFloat, to url: URL) throws {
  let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: Int((size.width * scale).rounded(.up)),
    pixelsHigh: Int((size.height * scale).rounded(.up)),
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
  bitmap.size = size
  NSGraphicsContext.saveGraphicsState()
  NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
  image.draw(in: NSRect(origin: .zero, size: size))
  NSGraphicsContext.restoreGraphicsState()
  try bitmap.representation(using: .png, properties: [:])!.write(to: url)
}

func hex(_ color: NSColor) -> String {
  var result = ""
  NSAppearance(named: .aqua)!.performAsCurrentDrawingAppearance {
    let rgb = color.usingColorSpace(.sRGB)!
    result = String(
      format: "#%02X%02X%02X", Int(rgb.redComponent * 255), Int(rgb.greenComponent * 255),
      Int(rgb.blueComponent * 255))
  }
  return result
}

var manifest = Manifest()

for path in request["apps"] ?? [] {
  let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
  try writePNG(
    NSWorkspace.shared.icon(forFile: path), size: NSSize(width: 128, height: 128), scale: 2,
    to: output.appendingPathComponent("icons/\(name).png"))
}
try writePNG(
  NSImage(named: NSImage.trashEmptyName)!, size: NSSize(width: 128, height: 128), scale: 2,
  to: output.appendingPathComponent("icons/Trash.png"))

let symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 15, weight: .regular)
for name in request["symbols"] ?? [] {
  guard
    let symbol = NSImage(systemSymbolName: name, accessibilityDescription: nil)?
      .withSymbolConfiguration(symbolConfiguration)
  else { throw NSError(domain: "symbol \(name) not found", code: 1) }
  try writePNG(
    symbol, size: symbol.size, scale: 3, to: output.appendingPathComponent("symbols/\(name).png"))
  manifest.symbols[name] = SymbolInfo(width: symbol.size.width, height: symbol.size.height)
}

let cursors: [String: NSCursor] = [
  "arrow": .arrow, "ibeam": .iBeam, "pointer": .pointingHand,
]
for (name, cursor) in cursors {
  try writePNG(
    cursor.image, size: cursor.image.size, scale: 3,
    to: output.appendingPathComponent("cursors/\(name).png"))
  manifest.cursors[name] = CursorInfo(
    width: cursor.image.size.width, height: cursor.image.size.height, hotX: cursor.hotSpot.x,
    hotY: cursor.hotSpot.y)
}

manifest.colors["selection"] = hex(.selectedTextBackgroundColor)
manifest.colors["selectionInactive"] = hex(.unemphasizedSelectedTextBackgroundColor)
manifest.colors["accent"] = hex(.controlAccentColor)
manifest.colors["windowBackground"] = hex(.windowBackgroundColor)
manifest.colors["underPage"] = hex(.underPageBackgroundColor)

let encoder = JSONEncoder()
encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
try encoder.encode(manifest).write(to: output.appendingPathComponent("manifest.json"))
