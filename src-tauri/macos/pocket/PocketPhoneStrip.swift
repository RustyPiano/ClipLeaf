import AppKit

final class PocketPhoneStrip: NSView {
    static let size = NSSize(width: 180, height: 56)
    enum Phase { case ready, sending, done, failed, folders }

    var onSend: ((NSDraggingInfo) -> Bool)?
    var phone: String?
    private(set) var sendID: String?
    var onFinished: (() -> Void)?
    var onCancel: (() -> Void)?
    var lingers = false
    private(set) var phase = Phase.ready

    private let icon = CALayer()
    private let label = CATextLayer()
    private let track = CALayer()
    private let bar = CALayer()
    private let cancel = CALayer()
    private var isPressed = false

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = 16
        layer?.cornerCurve = .continuous
        layer?.borderWidth = 1
        layer?.masksToBounds = true
        icon.frame = CGRect(x: 34, y: 18, width: 20, height: 20)
        icon.contentsGravity = .resizeAspect
        icon.contentsScale = 2
        label.font = NSFont.systemFont(ofSize: 13, weight: .medium)
        label.fontSize = 13
        label.contentsScale = 2
        label.truncationMode = .end
        label.frame = CGRect(x: 62, y: 19, width: 104, height: 18)
        track.frame = CGRect(x: 0, y: 0, width: 180, height: 3)
        track.opacity = 0
        bar.anchorPoint = CGPoint(x: 0, y: 0.5)
        bar.frame = CGRect(x: 0, y: 0, width: 180, height: 3)
        track.addSublayer(bar)
        cancel.frame = CGRect(x: 152, y: 20, width: 16, height: 16)
        cancel.contentsGravity = .center
        cancel.contentsScale = 2
        for child in [icon, label, track, cancel] { layer?.addSublayer(child) }
        registerForDraggedTypes(dropTypes)
        show(.ready)
    }

    required init?(coder: NSCoder) { return nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    private func isOnCancel(_ event: NSEvent) -> Bool {
        phase == .sending && cancel.frame.insetBy(dx: -8, dy: -10).contains(convert(event.locationInWindow, from: nil))
    }

    override func mouseDown(with event: NSEvent) { isPressed = isOnCancel(event) }

    override func mouseUp(with event: NSEvent) {
        if isPressed, isOnCancel(event) { onCancel?() }
        isPressed = false
    }

    func show(_ next: Phase) {
        phase = next
        let theme = PocketTheme.current
        let (symbol, text, tint): (String, String, NSColor) = switch next {
        case .ready: ("iphone", localized(phoneName(phone ?? "Phone") == "手机" ? "发到" : "发到 ", "Send to ") + phoneName(phone ?? "Phone"), theme.foreground)
        case .sending: ("iphone", localized("正在发送", "Sending"), theme.foreground)
        case .done: ("checkmark", localized("已发送", "Sent"), theme.success)
        case .failed: ("exclamationmark.circle", localized("没能发出", "Couldn’t send"), theme.foreground)
        case .folders: ("folder", localized("不能发送文件夹", "No folders allowed"), theme.foreground)
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if window?.isVisible == true {
            for target in [icon, label] {
                let fade = CATransition()
                fade.type = .fade
                fade.duration = 0.15
                target.add(fade, forKey: "contents")
            }
        }
        icon.contents = tintedSymbol(symbol, 16, .regular, tint).layerContents(forContentsScale: 2)
        cancel.contents = tintedSymbol("xmark", 9, .semibold, theme.muted).layerContents(forContentsScale: 2)
        cancel.opacity = next == .sending ? 1 : 0
        label.string = text
        let textWidth = min(bounds.width - 60, ceil((text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 13, weight: .medium)]).width) + 4)
        let left = ((bounds.width - 20 - 8 - textWidth) / 2).rounded()
        icon.frame.origin.x = left
        label.frame = CGRect(x: left + 28, y: 19, width: textWidth, height: 18)
        label.foregroundColor = theme.foreground.cgColor
        layer?.backgroundColor = theme.background.cgColor
        layer?.borderColor = theme.border.cgColor
        track.backgroundColor = theme.foreground.withAlphaComponent(0.08).cgColor
        bar.backgroundColor = theme.accent.cgColor
        CATransaction.commit()
        setAccessibilityLabel(text)
        setAccessibilityCustomActions(next == .sending ? [NSAccessibilityCustomAction(name: localized("取消发送", "Cancel sending")) { [weak self] in
            self?.onCancel?()
            return true
        }] : [])
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        if PocketTheme.choice == "system" { show(phase) }
    }

#if POCKET_TEST
    var contentFrame: CGRect { icon.frame.union(label.frame) }

#endif

    private func setTargeted(_ on: Bool) {
        let theme = PocketTheme.current
        guard let layer else { return }
        PocketMotion.spring(layer, "backgroundColor", to: (on ? theme.highlight : theme.background).cgColor, duration: 0.18)
        PocketMotion.spring(layer, "borderColor", to: (on ? theme.accent.withAlphaComponent(0.55) : theme.border).cgColor, duration: 0.18)
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard phase == .ready, phone != nil else { return [] }
        setTargeted(true)
        return draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard phase == .ready, phone != nil else { return [] }
        let mask = sender.draggingSourceOperationMask
        for choice in [NSDragOperation.copy, .generic, .link] where mask.contains(choice) { return choice }
        return []
    }

    override func draggingExited(_ sender: NSDraggingInfo?) { setTargeted(false) }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        setTargeted(false)
        guard phase == .ready, phone != nil else { return false }
        return onSend?(sender) ?? false
    }

    func begin() -> String {
        let id = "pocket:" + UUID().uuidString
        sendID = id
        show(.sending)
        progress(id, 0)
        PocketMotion.set(track, "opacity", to: Float(1))
        return id
    }

    func progress(_ id: String, _ percent: Int) {
        guard sendID == id, phase == .sending else { return }
        PocketMotion.set(bar, "transform.scale.x", to: CGFloat(percent) / 100)
    }

    func finish(_ id: String, _ result: Phase) {
        guard sendID == id, phase == .sending else { return }
        if result == .done { progress(id, 100) }
        show(result)
        PocketMotion.spring(track, "opacity", to: Float(0), duration: 0.2)
        DispatchQueue.main.asyncAfter(deadline: .now() + (result == .failed && lingers ? 2.5 : 0.9)) { [weak self] in
            guard let self, self.sendID == id else { return }
            self.onFinished?()
        }
    }

    func reset() {
        if phase == .sending, let id = sendID {
            PocketBridge.emit(["type": "send", "id": id, "paths": [], "texts": []])
        }
        sendID = nil
        PocketMotion.set(track, "opacity", to: Float(0))
        phase = .ready
    }
}
