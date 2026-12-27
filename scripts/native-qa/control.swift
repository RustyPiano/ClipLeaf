import AppKit
import ApplicationServices

_ = NSApplication.shared
let args = CommandLine.arguments
func app(_ id: String) -> NSRunningApplication {
  NSRunningApplication.runningApplications(withBundleIdentifier: id).first!
}
func attr(_ e: AXUIElement, _ name: String) -> CFTypeRef? {
  var v: CFTypeRef?
  AXUIElementCopyAttributeValue(e, name as CFString, &v)
  return v
}
func tree(_ e: AXUIElement, _ depth: Int = 0) {
  if depth > 12 { return }
  if let title = attr(e, "AXTitle") as? String, !title.isEmpty { print(title) }
  for c in (attr(e, "AXChildren") as? [AXUIElement] ?? []).prefix(100) { tree(c, depth + 1) }
}
func key(_ code: UInt16, _ flags: CGEventFlags) {
  let modifiers: [(UInt16, CGEventFlags)] = [
    (55, .maskCommand), (56, .maskShift), (58, .maskAlternate), (59, .maskControl),
  ]
  var held: CGEventFlags = []
  for (k, f) in modifiers where flags.contains(f) {
    held.insert(f)
    let e = CGEvent(keyboardEventSource: nil, virtualKey: k, keyDown: true)!
    e.flags = held
    e.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.015)
  }
  for down in [true, false] {
    let e = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
    e.flags = flags
    e.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.035)
  }
  for (k, f) in modifiers.reversed() where flags.contains(f) {
    held.remove(f)
    let e = CGEvent(keyboardEventSource: nil, virtualKey: k, keyDown: false)!
    e.flags = held
    e.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.015)
  }
}
func mouse(_ point: CGPoint, _ button: CGMouseButton) {
  let original = CGEvent(source: nil)!.location
  let types: [CGEventType] =
    button == .left ? [.leftMouseDown, .leftMouseUp] : [.rightMouseDown, .rightMouseUp]
  for type in types {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: button)!
      .post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.05)
  }
  CGWarpMouseCursorPosition(original)
}
func visibleWindows(_ id: String) -> [(number: Int, frame: CGRect)] {
  let pid = app(id).processIdentifier
  guard let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID)
    as? [[String: Any]] else { fatalError("Could not list visible windows") }
  return windows.compactMap { w in
    guard (w[kCGWindowOwnerPID as String] as? pid_t) == pid,
      let number = w[kCGWindowNumber as String] as? Int,
      let bounds = w[kCGWindowBounds as String] as? NSDictionary,
      let frame = CGRect(dictionaryRepresentation: bounds), frame.height > 200
    else { return nil }
    return (number, frame)
  }
}
func trayMenu(_ id: String) -> [AXUIElement] {
  let target = AXUIElementCreateApplication(app(id).processIdentifier)
  guard let extras = attr(target, "AXExtrasMenuBar"),
    let icon = (attr(extras as! AXUIElement, "AXChildren") as? [AXUIElement])?.first,
    let position = attr(icon, "AXPosition"), let size = attr(icon, "AXSize")
  else { return [] }
  var origin = CGPoint.zero
  var extent = CGSize.zero
  AXValueGetValue(position as! AXValue, .cgPoint, &origin)
  AXValueGetValue(size as! AXValue, .cgSize, &extent)
  mouse(CGPoint(x: origin.x + extent.width / 2, y: origin.y + extent.height / 2), .right)
  for _ in 0..<40 {
    Thread.sleep(forTimeInterval: 0.05)
    for menu in attr(icon, "AXChildren") as? [AXUIElement] ?? [] {
      let items = attr(menu, "AXChildren") as? [AXUIElement] ?? []
      if !items.isEmpty { return items }
    }
  }
  key(53, [])
  return []
}
switch args[1] {
case "tray":
  let titles = trayMenu(args[2]).compactMap { attr($0, "AXTitle") as? String }
  if !titles.isEmpty { key(53, []) }
  print(titles.joined(separator: "\n"))
case "press-tray":
  let items = trayMenu(args[2])
  if let item = items.first(where: { attr($0, "AXTitle") as? String == args[3] }) {
    print(AXUIElementPerformAction(item, kAXPressAction as CFString) == .success)
  } else {
    if !items.isEmpty { key(53, []) }
    print(false)
  }
case "running": print(!NSRunningApplication.runningApplications(withBundleIdentifier: args[2]).isEmpty)
case "quit": print(app(args[2]).terminate())
case "state":
  print(
    "AX=\(AXIsProcessTrusted()) capture=\(CGPreflightScreenCaptureAccess()) front=\(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none")"
  )
  for a in NSWorkspace.shared.runningApplications
  where ["app.clipleaf.nativeqa", "app.clipleaf.preview", "app.clipleaf.desktop", "com.clipman.manager", "com.apple.TextEdit"].contains(
    a.bundleIdentifier ?? "") || a.executableURL?.lastPathComponent == "clipleaf"
  {
    print("app \(a.bundleIdentifier ?? "unbundled-clipleaf") pid=\(a.processIdentifier)")
  }
case "tree":
  let target = AXUIElementCreateApplication(app(args[2]).processIdentifier)
  tree(target)
  if let extras = attr(target, "AXExtrasMenuBar") { tree(extras as! AXUIElement) }
case "focus": print(app(args[2]).activate(options: [.activateAllWindows]))
case "panel": print(!visibleWindows(args[2]).isEmpty)
case "settings-ready":
  let target = AXUIElementCreateApplication(app(args[2]).processIdentifier)
  print(attr(target, "AXMainWindow") != nil && !visibleWindows(args[2]).isEmpty)
case "move-settings":
  let target = AXUIElementCreateApplication(app(args[2]).processIdentifier)
  guard let window = attr(target, "AXMainWindow"), let screen = NSScreen.screens.first,
    let position = attr(window as! AXUIElement, "AXPosition")
  else { fatalError("Missing System Settings window") }
  var original = CGPoint.zero
  var point = CGPoint(x: screen.visibleFrame.minX, y: screen.frame.maxY - screen.visibleFrame.maxY)
  if args[3] == "right" {
    guard let settings = visibleWindows(args[2]).first(where: { $0.frame.width >= 500 && $0.frame.height >= 300 })
    else { fatalError("Missing System Settings frame") }
    point.x = screen.visibleFrame.maxX - settings.frame.width
  } else if args[3] != "left" {
    point = CGPoint(x: Double(args[3])!, y: Double(args[4])!)
  }
  guard AXValueGetValue(position as! AXValue, .cgPoint, &original),
    let value = AXValueCreate(.cgPoint, &point),
    AXUIElementSetAttributeValue(window as! AXUIElement, kAXPositionAttribute as CFString, value) == .success
  else { fatalError("Could not position System Settings") }
  print(original.x, original.y)
case "click-settings":
  let panels = visibleWindows(args[3])
  guard panels.count == 1, let screen = NSScreen.screens.first,
    let settings = visibleWindows(args[2]).first(where: { $0.frame.width >= 500 && $0.frame.height >= 300 }),
    NSWorkspace.shared.frontmostApplication?.bundleIdentifier == args[2]
  else { fatalError("Expected QuickBar over System Settings") }
  let frame = settings.frame
  let columns = args[4] == "sidebar" ? [frame.minX + 16] : [frame.maxX - 16, frame.midX]
  for x in columns {
    for offset: CGFloat in [100, 80, 68, 60, 140, frame.height / 2, frame.height - 40] {
      let point = CGPoint(x: x, y: frame.minY + offset)
      guard !panels[0].frame.contains(point) else { continue }
      let hit = NSPoint(x: point.x, y: screen.frame.maxY - point.y)
      if NSWindow.windowNumber(at: hit, belowWindowWithWindowNumber: 0) == settings.number {
        mouse(point, .left)
        exit(0)
      }
    }
  }
  fatalError("No exposed System Settings click point in \(args[4]): settings \(frame), QuickBar \(panels[0].frame)")
case "click-panel":
  let panels = visibleWindows(args[2])
  guard panels.count == 1 else { fatalError("Expected one visible QA panel") }
  let originalPosition = CGEvent(source: nil)!.location
  defer { CGWarpMouseCursorPosition(originalPosition) }
  let position = CGPoint(x: panels[0].frame.midX, y: panels[0].frame.minY + 12)
  for type in [CGEventType.leftMouseDown, .leftMouseUp] {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: position,
            mouseButton: .left)!.post(tap: .cghidEventTap)
  }
  Thread.sleep(forTimeInterval: 0.2)
case "key", "search-enter":
  let expected = args[2]
  let actual = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? ""
  guard actual == expected else { fatalError("Wrong foreground: \(actual), expected \(expected)") }
  if expected == "com.apple.TextEdit",
    let name = ProcessInfo.processInfo.environment["CLIPLEAF_QA_RECEIVER"]
  {
    let target = AXUIElementCreateApplication(app(expected).processIdentifier)
    let window = attr(target, "AXFocusedWindow")
    guard let window, (attr(window as! AXUIElement, "AXTitle") as? String)?.hasPrefix(name) == true
    else { fatalError("Refusing to type into a non-QA document") }
  }
  if args[1] == "search-enter" {
    let chars = Array(args[3].utf16)
    for down in [true, false] {
      let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)!
      e.flags = []
      e.keyboardSetUnicodeString(stringLength: chars.count, unicodeString: chars)
      e.post(tap: .cghidEventTap)
      Thread.sleep(forTimeInterval: 0.005)
    }
    key(36, [])
    break
  }
  var flags: CGEventFlags = []
  for f in args.dropFirst(4) {
    switch f {
    case "cmd": flags.insert(.maskCommand)
    case "shift": flags.insert(.maskShift)
    case "alt": flags.insert(.maskAlternate)
    case "ctrl": flags.insert(.maskControl)
    default: break
    }
  }
  key(UInt16(args[3])!, flags)
case "backup":
  let payload = (NSPasteboard.general.pasteboardItems ?? []).map { item in
    Dictionary(
      uniqueKeysWithValues: item.types.compactMap { t in
        item.data(forType: t).map { (t.rawValue, $0) }
      })
  }
  try PropertyListSerialization.data(fromPropertyList: payload, format: .binary, options: 0).write(
    to: URL(fileURLWithPath: args[2]))
  try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: args[2])
  print("Clipboard backed up without displaying contents")
case "restore":
  let payload =
    try PropertyListSerialization.propertyList(
      from: Data(contentsOf: URL(fileURLWithPath: args[2])), options: [], format: nil)
    as! [[String: Data]]
  let items = try payload.map { values -> NSPasteboardItem in
    let item = NSPasteboardItem()
    for (type, data) in values {
      guard item.setData(data, forType: NSPasteboard.PasteboardType(type)) else {
        throw NSError(
          domain: "ClipLeafQA", code: 1,
          userInfo: [
            NSLocalizedDescriptionKey:
              "Clipboard representation could not be restored; backup retained"
          ])
      }
    }
    return item
  }
  NSPasteboard.general.clearContents()
  if !items.isEmpty && !NSPasteboard.general.writeObjects(items) {
    throw NSError(
      domain: "ClipLeafQA", code: 2,
      userInfo: [NSLocalizedDescriptionKey: "Clipboard restore failed; backup retained"])
  }
  let restored = NSPasteboard.general.pasteboardItems ?? []
  guard
    restored.count == payload.count
      && zip(restored, payload).allSatisfy({ item, values in
        values.allSatisfy { type, data in
          item.data(forType: NSPasteboard.PasteboardType(type)) == data
        }
      })
  else {
    throw NSError(
      domain: "ClipLeafQA", code: 3,
      userInfo: [NSLocalizedDescriptionKey: "Clipboard restore was incomplete; backup retained"])
  }
  print("Clipboard restored")
case "copy":
  NSPasteboard.general.clearContents()
  NSPasteboard.general.setString(args[2], forType: .string)
  print("Synthetic text copied")
case "copy-rtf":
  let rich = NSMutableAttributedString(string: args[2], attributes: [.font: NSFont.systemFont(ofSize: 14)])
  let range = (args[2] as NSString).range(of: "Bold", options: .backwards)
  rich.addAttribute(.font, value: NSFont.boldSystemFont(ofSize: 14), range: range)
  let rtf = try rich.data(from: NSRange(location: 0, length: rich.length),
                          documentAttributes: [.documentType: NSAttributedString.DocumentType.rtf])
  let item = NSPasteboardItem()
  NSPasteboard.general.clearContents()
  guard item.setString(args[2], forType: .string), item.setData(rtf, forType: .rtf),
    NSPasteboard.general.writeObjects([item])
  else { fatalError("Could not write RTF and plain text") }
case "check-rtf":
  let data = try Data(contentsOf: URL(fileURLWithPath: args[2]))
  guard let rich = NSAttributedString(rtf: data, documentAttributes: nil), rich.string == args[3]
  else { print(false); break }
  let expected = (args[3] as NSString).range(of: "Bold", options: .backwards)
  print((0..<rich.length).allSatisfy { index in
    guard let font = rich.attribute(.font, at: index, effectiveRange: nil) as? NSFont else { return false }
    return font.fontDescriptor.symbolicTraits.contains(.bold) == NSLocationInRange(index, expected)
  })
case "copyfiles":
  let urls = args.dropFirst(2).map { NSURL(fileURLWithPath: $0) }
  NSPasteboard.general.clearContents()
  let written = NSPasteboard.general.writeObjects(urls)
  RunLoop.current.run(until: Date().addingTimeInterval(1))
  print(written)
case "readfiles":
  let files = NSPasteboard.general.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
  print(String(decoding: try JSONEncoder().encode(files.map { $0.path }), as: UTF8.self))
case "copyimage":
  let image = NSImage(size: NSSize(width: 96, height: 64))
  image.lockFocus()
  NSColor(
    calibratedRed: Double.random(in: 0...1), green: Double.random(in: 0...1),
    blue: Double.random(in: 0...1), alpha: 1
  ).setFill()
  NSRect(x: 0, y: 0, width: 96, height: 64).fill()
  NSColor.white.setFill()
  NSRect(x: 24, y: 16, width: 48, height: 32).fill()
  image.unlockFocus()
  NSPasteboard.general.clearContents()
  print(
    NSPasteboard.general.setData(
      NSBitmapImageRep(data: image.tiffRepresentation!)!.representation(
        using: .png, properties: [:])!, forType: .png))
case "read-receiver":
  func text(_ e: AXUIElement) -> String? {
    if (attr(e, "AXRole") as? String) == "AXTextArea" { return attr(e, "AXValue") as? String }
    for c in attr(e, "AXChildren") as? [AXUIElement] ?? [] { if let v = text(c) { return v } }
    return nil
  }
  for w in attr(
    AXUIElementCreateApplication(app("com.apple.TextEdit").processIdentifier), "AXWindows")
    as? [AXUIElement] ?? [] where (attr(w, "AXTitle") as? String)?.hasPrefix(args[2]) == true
  { print(text(w) ?? "NO TEXT AREA", terminator: "") }
case "press":
  func find(_ e: AXUIElement, _ depth: Int = 0) -> Bool {
    if depth > 15 { return false }
    if ["AXTitle", "AXDescription"].contains(where: { (attr(e, $0) as? String) == args[3] }) {
      let result = AXUIElementPerformAction(e, kAXPressAction as CFString)
      if result == .success { return true }
    }
    for c in attr(e, "AXChildren") as? [AXUIElement] ?? [] { if find(c, depth + 1) { return true } }
    return false
  }
  let target = AXUIElementCreateApplication(app(args[2]).processIdentifier)
  print(find(target) || attr(target, "AXExtrasMenuBar").map { find($0 as! AXUIElement) } == true)
default: fatalError("Unknown command")
}
