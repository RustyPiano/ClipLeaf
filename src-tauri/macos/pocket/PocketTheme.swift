import AppKit

struct PocketTheme {
    let background: NSColor
    let foreground: NSColor
    let muted: NSColor
    let border: NSColor
    let highlight: NSColor
    let accent: NSColor
    let success: NSColor
    let sheet: NSColor

    static let light = PocketTheme(background: hex(0xF1F1EF), foreground: hex(0x1B1B1C), muted: hex(0x66666B),
                             border: NSColor(white: 0, alpha: 0.11), highlight: hex(0xFFE9CD),
                             accent: hex(0xA3500A), success: hex(0x059669), sheet: .white)
    static let dark = PocketTheme(background: hex(0x19191B), foreground: hex(0xF1F1F2), muted: hex(0xA5A5AC),
                            border: NSColor(white: 1, alpha: 0.14), highlight: hex(0x4A3519),
                            accent: hex(0xF2A451), success: hex(0x34D399), sheet: hex(0x2E2E32))
    static let pink = PocketTheme(background: hex(0xFDFAFB), foreground: hex(0x271B20), muted: hex(0x745C65),
                            border: hex(0x823E56).withAlphaComponent(0.16), highlight: hex(0xF7DCE6),
                            accent: hex(0x9F3C5C), success: hex(0x15803D), sheet: .white)

    static var choice = "system"

    static var current: PocketTheme {
        switch choice {
        case "light": return light
        case "dark": return dark
        case "light-pink": return pink
        default:
            return NSApplication.shared.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
        }
    }

    private static func hex(_ value: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(value >> 16 & 0xFF) / 255, green: CGFloat(value >> 8 & 0xFF) / 255,
                blue: CGFloat(value & 0xFF) / 255, alpha: 1)
    }
}
