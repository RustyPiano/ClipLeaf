import AppKit

let dropTypes: [NSPasteboard.PasteboardType] = [.fileURL, .URL, .string, .rtf, .html, .png, .tiff]
    + NSFilePromiseReceiver.readableDraggedTypes.map { NSPasteboard.PasteboardType($0) }

func tintedSymbol(_ name: String, _ size: CGFloat, _ weight: NSFont.Weight, _ color: NSColor) -> NSImage {
    guard let glyph = NSImage(systemSymbolName: name, accessibilityDescription: nil)?
        .withSymbolConfiguration(.init(pointSize: size, weight: weight)) else { return NSImage(size: NSSize(width: size, height: size)) }
    return NSImage(size: glyph.size, flipped: false) { rect in
        glyph.draw(in: rect)
        color.setFill()
        rect.fill(using: .sourceAtop)
        return true
    }
}

func still(_ change: () -> Void) {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    change()
    CATransaction.commit()
}

final class PocketFadingText: CALayer {
    private(set) var string = ""
    private var text = CATextLayer()
    private let textFont: NSFont
    var color: CGColor = .black { didSet { still { text.foregroundColor = color } } }

    init(font: NSFont) {
        textFont = font
        super.init()
        text = make("", 0, .middle)
        addSublayer(text)
    }

    override init(layer: Any) {
        textFont = (layer as? PocketFadingText)?.textFont ?? .systemFont(ofSize: 12)
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { return nil }

    private func make(_ value: String, _ width: CGFloat, _ mode: CATextLayerTruncationMode) -> CATextLayer {
        let layer = CATextLayer()
        layer.actions = ["contents": NSNull(), "bounds": NSNull(), "position": NSNull()]
        layer.alignmentMode = .center
        layer.contentsScale = 2
        layer.font = textFont
        layer.fontSize = textFont.pointSize
        layer.truncationMode = mode
        layer.foregroundColor = color
        layer.string = value
        layer.bounds.size = CGSize(width: width, height: ceil(textFont.pointSize * 1.4))
        return layer
    }

    func write(_ value: String, width: CGFloat, mode: CATextLayerTruncationMode = .middle) {
        guard value != string else {
            still { text.bounds.size.width = width }
            return
        }
        let old = text
        text = make(value, width, mode)
        string = value
        still { addSublayer(text) }
        guard opacity > 0 else {
            still { old.removeFromSuperlayer() }
            return
        }
        still { text.opacity = 0 }
        PocketMotion.spring(text, "opacity", to: Float(1), duration: 0.16)
        PocketMotion.spring(old, "opacity", to: Float(0), duration: 0.12)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { still { old.removeFromSuperlayer() } }
    }
}

final class PocketRoundButton: CALayer {
    private let glyph = CALayer()
    private let symbolSize: CGFloat
    private(set) var isUsable = false

    init(diameter: CGFloat, symbolSize: CGFloat) {
        self.symbolSize = symbolSize
        super.init()
        bounds = CGRect(x: 0, y: 0, width: diameter, height: diameter)
        cornerRadius = diameter / 2
        opacity = 0
        glyph.contentsGravity = .center
        glyph.contentsScale = 2
        glyph.frame = bounds
        addSublayer(glyph)
    }

    private var isSolid = false
    private var isLit = false

    private func fill(lit: Bool) -> CGColor {
        let theme = PocketTheme.current
        return (isSolid ? theme.background.blended(withFraction: lit ? 0.28 : 0.16, of: theme.foreground) ?? theme.background : theme.foreground.withAlphaComponent(lit ? 0.17 : 0.09)).cgColor
    }

    func light(_ on: Bool) {
        guard isLit != on else { return }
        isLit = on
        PocketMotion.spring(self, "backgroundColor", to: fill(lit: on), duration: 0.15)
    }

    func press(_ on: Bool) { PocketMotion.spring(self, "transform.scale", to: on ? 0.88 : 1, duration: on ? 0.12 : 0.22) }

    override init(layer: Any) {
        symbolSize = (layer as? PocketRoundButton)?.symbolSize ?? 9
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { return nil }

    func draw(_ symbol: String, solid: Bool, tint: NSColor? = nil) {
        let theme = PocketTheme.current
        glyph.contents = tintedSymbol(symbol, symbolSize, .semibold, tint ?? theme.foreground).layerContents(forContentsScale: 2)
        isSolid = solid
        backgroundColor = fill(lit: isLit)
    }

    func show(_ on: Bool) {
        guard isUsable != on else { return }
        isUsable = on
        PocketMotion.spring(self, "opacity", to: Float(on ? 1 : 0), duration: 0.15)
    }

    func hideNow() {
        isUsable = false
        isLit = false
        PocketMotion.set(self, "transform.scale", to: 1)
        removeAllAnimations()
        opacity = 0
    }

    func contains(at point: CGPoint) -> Bool { isUsable && frame.insetBy(dx: -5, dy: -5).contains(point) }
}

final class PocketView: NSView, NSDraggingSource {
    static let side: CGFloat = 180
    static let stackCenter = CGPoint(x: 0, y: 78)
    static let cardSide: CGFloat = 98
    static let cell = CGSize(width: 84, height: 96)
    static let headerHeight: CGFloat = 40
    static let footerHeight: CGFloat = 42
    static let thumbSide: CGFloat = 60
    static let visibleRows = 3
    static let pace = 0.3
    static let fadeEdge: CGFloat = 14

    private enum Press {
        case close, copy, label, remove(PocketItem)
        case stack(CGPoint), cell(PocketItem, CGPoint)
        case background(mouse: CGPoint, origin: CGPoint, moved: Bool)
    }

    private(set) var items: [PocketItem] = []
    private(set) var isExpanded = false
    var onAccept: (() -> Void)?
    var onOwnDrag: ((Bool) -> Void)?
    var onLeave: (([PocketItem]) -> Void)?
    var onClose: (() -> Void)?
    var onResize: ((NSSize) -> Void)?
    var onTouch: (() -> Void)?
    var onHover: ((Bool) -> Void)?
    var onMove: ((CGPoint) -> Void)?
    var onCopy: (() -> Void)?
    var phoneTook = false
    var copiesOnly = false
    var onDisable: (() -> Void)?
    var isIntro = false { didSet { updateHint() } }

    private let welcome = CALayer()
    private let brand = PocketFadingText(font: .systemFont(ofSize: 13, weight: .medium))
    private let hint = PocketFadingText(font: .systemFont(ofSize: 13))
    private let tip = PocketFadingText(font: .systemFont(ofSize: 11))
    private let label = PocketFadingText(font: .systemFont(ofSize: 12, weight: .medium))
    private let labelBack = CALayer()
    private let stack = CALayer()
    private let clip = CAGradientLayer()
    private var origin = CGPoint(x: side / 2, y: 0)
    private var isStackHovered = false
    private var isStackPressed = false
    private let closeButton = PocketRoundButton(diameter: 22, symbolSize: 9)
    private let copyButton = PocketRoundButton(diameter: 22, symbolSize: 10)
    private let removeButton = PocketRoundButton(diameter: 18, symbolSize: 7.5)
    private var pressed: Press?
    private var hovered: PocketItem?
    private(set) var dragged: [PocketItem] = []
    private var isTargeted = false
    private var isInside = false
    private var scroll: CGFloat = 0
    private var source: String?
    private var notice: String?
    private var noticeTimer: Timer?

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = 20
        layer?.cornerCurve = .continuous
        layer?.borderWidth = 1
        layer?.masksToBounds = true
        label.opacity = 0
        labelBack.cornerRadius = 11
        labelBack.opacity = 0
        stack.anchorPoint = .zero
        brand.position = CGPoint(x: 0, y: -11)
        hint.position = CGPoint(x: 0, y: 11)
        tip.position = CGPoint(x: 0, y: 34)
        for child in [brand, hint, tip] { welcome.addSublayer(child) }
        for child in [welcome, stack, labelBack, label, closeButton, copyButton, removeButton] { layer?.addSublayer(child) }
        removeButton.zPosition = 1000
        registerForDraggedTypes(dropTypes)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self))
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        applyTheme()
        layout(center: Self.side / 2, top: 0, size: Self.compact)
    }

    required init?(coder: NSCoder) { return nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    static let compact = NSSize(width: side, height: side)
    private var columns: Int { min(max(items.count, 1), 3) }
    private var rows: Int { (items.count + columns - 1) / columns }

    var preferredSize: NSSize {
        guard isExpanded else { return Self.compact }
        return NSSize(width: max(Self.side, CGFloat(columns) * Self.cell.width + 28),
                      height: Self.headerHeight + CGFloat(min(rows, Self.visibleRows)) * Self.cell.height + Self.footerHeight)
    }

    private var maxScroll: CGFloat { isExpanded ? CGFloat(max(rows - Self.visibleRows, 0)) * Self.cell.height : 0 }

    private func cellFrame(_ index: Int) -> CGRect {
        let left = -CGFloat(columns) * Self.cell.width / 2
        return CGRect(x: left + CGFloat(index % columns) * Self.cell.width,
                      y: Self.headerHeight + CGFloat(index / columns) * Self.cell.height - scroll,
                      width: Self.cell.width, height: Self.cell.height)
    }

    private var gridArea: CGRect {
        CGRect(x: -preferredSize.width / 2, y: Self.headerHeight, width: preferredSize.width, height: preferredSize.height - Self.headerHeight - Self.footerHeight)
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        if PocketTheme.choice == "system" { applyTheme() }
    }

    private func updateHint() {
        let width = Self.side - 24
        brand.write(localized("口袋", "Pocket"), width: width)
        let idle = isIntro ? localized("先放进来，再一起拖走", "Collect, then drag out") : localized("拖到这里", "Drag here")
        hint.write(isTargeted ? localized("松手放入", "Release to add") : idle, width: width)
        tip.write(isIntro ? localized("右键可选“不再弹出”", "Right-click to turn off") : "", width: width)
    }

    func applyTheme() {
        updateHint()
        let theme = PocketTheme.current
        still {
            layer?.backgroundColor = (isTargeted ? theme.highlight : theme.background).cgColor
            layer?.borderColor = (isTargeted ? theme.accent.withAlphaComponent(0.55) : theme.border).cgColor
            brand.color = theme.foreground.cgColor
            hint.color = theme.muted.cgColor
            tip.color = theme.muted.cgColor
            label.color = theme.foreground.cgColor
            labelBack.backgroundColor = theme.foreground.withAlphaComponent(0.07).cgColor
            closeButton.draw("xmark", solid: false)
            copyButton.draw("doc.on.doc", solid: false)
            removeButton.draw("xmark", solid: true)
            for item in items {
                if item.isReceiving { item.name = localized("正在接收", "Receiving") }
                if case .data = item.content, item.plainText == nil { item.name = localized("图片", "Image") }
                paint(item)
            }
        }
        refreshLabel()
    }

    func reset() {
        items.forEach(drop)
        items = []
        dragged = []
        pressed = nil
        phoneTook = false
        hovered = nil
        isExpanded = false
        scroll = 0
        source = nil
        isStackHovered = false
        isStackPressed = false
        clearNotice()
        setTargeted(false)
        still {
            stack.opacity = 1
            stack.mask = nil
            label.opacity = 0
            labelBack.opacity = 0
            welcome.opacity = 1
            [closeButton, copyButton, removeButton].forEach { $0.hideNow() }
        }
        layout(center: Self.side / 2, top: 0, size: Self.compact)
    }

    func hideHint() { still { welcome.opacity = 0 } }

    private func drop(_ item: PocketItem) {
        PocketMotion.stop(item.card)
        PocketMotion.stop(item.nameLayer)
        still {
            item.card.removeFromSuperlayer()
            item.nameLayer.removeFromSuperlayer()
        }
    }

    private func setTargeted(_ on: Bool) {
        guard isTargeted != on else { return }
        isTargeted = on
        let theme = PocketTheme.current
        guard let layer else { return }
        PocketMotion.spring(layer, "backgroundColor", to: (on ? theme.highlight : theme.background).cgColor, duration: 0.18)
        PocketMotion.spring(layer, "borderColor", to: (on ? theme.accent.withAlphaComponent(0.55) : theme.border).cgColor, duration: 0.18)
        updateHint()
        if !isExpanded { arrange() }
    }

    var title: String {
        if let notice { return notice }
        if items.isEmpty { return "" }
        if items.contains(where: \.isReceiving) { return localized("正在接收…", "Receiving…") }
        if let source {
            let phone = phoneName(source)
            let sender = phone == "手机" ? phone : phone + " "
            if items.allSatisfy(\.photo) {
                return localized("\(sender)的 \(items.count) 张照片", "\(counted(items.count, "photo")) from \(phone)")
            }
            return localized("\(sender)发来 \(items.count) 项", "\(counted(items.count, "item")) from \(phone)")
        }
        if items.count == 1 { return items[0].name }
        let folders = items.filter(\.isDirectory).count
        if folders == items.count { return localized("\(folders) 个文件夹", counted(folders, "folder")) }
        if folders == 0, items.allSatisfy(\.isFile) { return localized("\(items.count) 个文件", counted(items.count, "file")) }
        return localized("\(items.count) 项", counted(items.count, "item"))
    }

    func say(_ text: String) {
        notice = text
        refreshLabel()
        noticeTimer?.invalidate()
        noticeTimer = Timer.scheduledTimer(withTimeInterval: 1.4, repeats: false) { [weak self] _ in
            self?.clearNotice()
            self?.refreshLabel()
            if self?.items.isEmpty == true { self?.onClose?() }
        }
    }

    private func clearNotice() {
        notice = nil
        noticeTimer?.invalidate()
        noticeTimer = nil
        still { copyButton.draw("doc.on.doc", solid: false) }
    }

    func layout(center: CGFloat, top: CGFloat, size: CGSize) {
        origin = CGPoint(x: center, y: top)
        let bottom = top + size.height
        still {
            stack.position = origin
            welcome.position = CGPoint(x: center, y: top + size.height / 2)
            label.position = CGPoint(x: center, y: bottom - 25.5)
            labelBack.position = CGPoint(x: center, y: bottom - 26)
            closeButton.position = CGPoint(x: center - size.width / 2 + 21, y: top + 21)
            copyButton.position = CGPoint(x: center + size.width / 2 - 21, y: top + 21)
        }
    }

    private func refreshLabel() {
        let text = title
        let empty = items.isEmpty && notice == nil
        let appearing = label.opacity == 0 && !empty
        setAccessibilityLabel(empty ? localized("口袋", "Pocket") : localized("口袋，", "Pocket, ") + text)
        if !empty { label.write(text, width: preferredSize.width - 32, mode: items.last?.isFile == true ? .middle : .end) }
        let width = ceil((text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 12, weight: .medium)]).width)
        let pill = CGRect(x: 0, y: 0, width: min(width + 22, preferredSize.width - 24), height: 22)
        if labelBack.opacity > 0 { PocketMotion.spring(labelBack, "bounds.size.width", to: pill.width, duration: 0.24) } else {
            PocketMotion.stop(labelBack)
            still { labelBack.bounds = pill }
        }
        PocketMotion.spring(welcome, "opacity", to: Float(empty ? 1 : 0), duration: 0.1)
        PocketMotion.spring(label, "opacity", to: Float(empty ? 0 : 1), duration: 0.2, delay: appearing ? 0.1 : 0)
    }

    private func fitted(_ item: PocketItem) -> CGSize {
        let size = item.image.size
        guard size.width > 0, size.height > 0 else { return CGSize(width: 72, height: 72) }
        let scale = (item.isPaper ? Self.cardSide : 84) / max(size.width, size.height)
        return CGSize(width: size.width * scale, height: size.height * scale)
    }

    private func paint(_ item: PocketItem) {
        still {
            let card = item.card
            card.bounds.size = fitted(item)
            var area = CGRect(origin: .zero, size: card.bounds.size)
            card.contents = item.image.cgImage(forProposedRect: &area, context: nil, hints: [.ctm: NSAffineTransform(transform: AffineTransform(scale: 2))])
            card.contentsScale = 2
            card.contentsGravity = .resizeAspect
            card.borderWidth = item.isPaper ? 0.5 : 0
            card.borderColor = NSColor(white: 0.5, alpha: 0.35).cgColor
            card.shadowColor = .black
            card.shadowOpacity = 0.22
            card.shadowRadius = 4
            card.shadowOffset = CGSize(width: 0, height: 2)
            card.shadowPath = item.isPaper ? CGPath(rect: card.bounds, transform: nil) : nil
            card.allowsEdgeAntialiasing = true
            let name = item.nameLayer
            name.string = item.name
            name.font = NSFont.systemFont(ofSize: 11)
            name.fontSize = 11
            name.alignmentMode = .center
            name.truncationMode = item.isFile ? .middle : .end
            name.contentsScale = 2
            name.foregroundColor = PocketTheme.current.muted.cgColor
            name.bounds.size = CGSize(width: Self.cell.width - 8, height: 15)
        }
    }

    private func arrange(animated: Bool = true) {
        scroll = min(max(scroll, 0), maxScroll)
        still {
            let edge = NSNumber(value: Double(Self.fadeEdge / gridArea.height))
            clip.frame = gridArea
            clip.colors = [scroll > 0 ? NSColor.clear : .black, .black, .black, scroll < maxScroll ? .clear : .black].map(\.cgColor)
            clip.locations = [0, edge, NSNumber(value: 1 - edge.doubleValue), 1]
            stack.mask = maxScroll > 0 ? clip : nil
        }
        let spread: CGFloat = isTargeted ? 2.6 : isStackHovered ? 1.8 : 1
        let lift: CGFloat = isStackPressed ? 0.96 : isStackHovered && !isTargeted ? 1.03 : 1
        for (index, item) in items.enumerated() {
            let depth = items.count - 1 - index
            let position: CGPoint, name: CGPoint, scale: CGFloat, angle: Double, opacity: Float
            if isExpanded {
                let cell = cellFrame(index)
                let size = item.card.bounds.size
                position = CGPoint(x: cell.midX, y: cell.minY + 38)
                name = CGPoint(x: cell.midX, y: cell.minY + 80)
                scale = Self.thumbSide / max(size.width, size.height)
                angle = 0
                opacity = 1
            } else {
                let offset = [CGPoint.zero, CGPoint(x: -5, y: -2), CGPoint(x: 6, y: -1)][min(depth, 2)]
                position = CGPoint(x: Self.stackCenter.x + offset.x * spread, y: Self.stackCenter.y + offset.y)
                name = CGPoint(x: position.x, y: position.y + 40)
                scale = lift
                angle = [0.0, 7, -6][min(depth, 2)] * .pi / 180 * (1 + (spread - 1) * 0.35)
                opacity = depth < 3 ? 1 : 0
            }
            still { item.card.zPosition = CGFloat(index) }
            let hidden = dragged.contains { $0 === item }
            let changes: [(CALayer, String, Any)] = [
                (item.card, "position", NSValue(point: position)), (item.card, "transform.rotation.z", angle),
                (item.card, "transform.scale", scale), (item.card, "opacity", hidden ? Float(0) : opacity),
                (item.nameLayer, "position", NSValue(point: name)), (item.nameLayer, "opacity", Float(isExpanded && !hidden ? 1 : 0)),
            ]
            for (layer, key, value) in changes {
                if animated { PocketMotion.spring(layer, key, to: value, duration: key == "opacity" ? 0.2 : Self.pace) } else { PocketMotion.set(layer, key, to: value) }
            }
        }
    }

    private func settle() {
        if items.count < 2 { isExpanded = false }
        arrange()
        refreshLabel()
        onResize?(preferredSize)
        updateButtons()
    }

    func setExpanded(_ on: Bool) {
        guard isExpanded != on, !on || items.count > 1 else { return }
        isExpanded = on
        scroll = 0
        hovered = nil
        settle()
    }

    func add(_ incoming: [PocketItem], from point: CGPoint, frames: [CGRect] = [], source: String? = nil) {
        self.source = items.isEmpty || self.source == source ? source : nil
        isStackHovered = false
        for (index, item) in incoming.enumerated() {
            items.removeAll { old in
                guard old.isSame(as: item) else { return false }
                drop(old)
                return true
            }
            items.append(item)
            paint(item)
            still {
                let frame = frames.indices.contains(index) ? frames[index] : CGRect(x: point.x - 32, y: point.y - 32, width: 64, height: 64)
                let start = PocketMotion.reduced ? Self.stackCenter : CGPoint(x: frame.midX, y: frame.midY)
                let size = item.card.bounds.size
                PocketMotion.stop(item.card)
                PocketMotion.stop(item.nameLayer)
                item.card.removeAllAnimations()
                item.card.position = start
                item.card.setValue(0, forKeyPath: "transform.rotation.z")
                item.card.setValue(min(max(max(frame.width, frame.height) / max(size.width, size.height), 0.3), 1), forKeyPath: "transform.scale")
                item.card.opacity = PocketMotion.reduced ? 0 : 1
                item.nameLayer.opacity = 0
                item.nameLayer.position = start
                stack.addSublayer(item.card)
                stack.addSublayer(item.nameLayer)
            }
            showThumbnail(of: item)
        }
        if isExpanded { scroll = .greatestFiniteMagnitude }
        CATransaction.flush()
        settle()
    }

    private func showThumbnail(of item: PocketItem) {
        item.loadThumbnail { [weak self] in
            guard let self, self.items.contains(where: { $0 === item }) else { return }
            let old = item.card.contents
            let before = max(item.card.bounds.width, item.card.bounds.height)
            let scale = PocketMotion.current(item.card, "transform.scale")?[0] ?? CGFloat((item.card.value(forKeyPath: "transform.scale") as? NSNumber)?.doubleValue ?? 1)
            self.paint(item)
            let fade = CABasicAnimation(keyPath: "contents")
            fade.fromValue = old
            fade.toValue = item.card.contents
            fade.duration = 0.18
            fade.fillMode = .backwards
            item.card.add(fade, forKey: "contents")
            for key in ["shadowOpacity", "borderWidth"] where item.isPaper {
                let edge = CABasicAnimation(keyPath: key)
                edge.fromValue = 0
                edge.duration = 0.18
                edge.timingFunction = CAMediaTimingFunction(controlPoints: 0.8, 0, 1, 1)
                edge.fillMode = .backwards
                item.card.add(edge, forKey: key)
            }
            PocketMotion.set(item.card, "transform.scale", to: scale * before / max(item.card.bounds.width, item.card.bounds.height))
            self.arrange()
        }
    }

    func received(_ item: PocketItem, _ url: URL?) {
        if let url { item.complete(url) }
        onReceived?()
        guard let index = items.firstIndex(where: { $0 === item }) else { return }
        if url != nil {
            paint(item)
            showThumbnail(of: item)
        } else {
            drop(items.remove(at: index))
        }
        settle()
        if url == nil { say(localized("有 1 项没能接收", "Couldn’t receive 1 item")) }
    }

    var onReceived: (() -> Void)?
    var showingNotice: Bool { notice != nil }

    func leave(_ leaving: [PocketItem]) {
        onLeave?(leaving)
        if leaving.count == items.count {
            onClose?()
            return
        }
        for item in leaving {
            PocketMotion.spring(item.card, "opacity", to: Float(0), duration: 0.14)
            let scale = CGFloat((item.card.value(forKeyPath: "transform.scale") as? NSNumber)?.doubleValue ?? 1)
            PocketMotion.spring(item.card, "transform.scale", to: scale * 0.8, duration: 0.2)
            PocketMotion.spring(item.nameLayer, "opacity", to: Float(0), duration: 0.12)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
                if self?.items.contains(where: { $0 === item }) != true { self?.drop(item) }
            }
        }
        items.removeAll { item in leaving.contains { $0 === item } }
        source = nil
        hovered = nil
        settle()
    }

    private func isOwn(_ sender: NSDraggingInfo) -> Bool { sender.draggingSource as? PocketView === self }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard !isOwn(sender) else { return [] }
        let choice = operation(sender)
        guard !choice.isEmpty else { return [] }
        setTargeted(true)
        onHover?(true)
        if sender.numberOfValidItemsForDrop > 1 { sender.draggingFormation = .pile }
        return choice
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { isOwn(sender) ? [] : operation(sender) }

    private func operation(_ sender: NSDraggingInfo) -> NSDragOperation {
        let mask = sender.draggingSourceOperationMask
        for choice in [NSDragOperation.copy, .generic, .link] where mask.contains(choice) { return choice }
        return []
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        setTargeted(false)
        onHover?(false)
    }

    override func draggingEnded(_ sender: NSDraggingInfo) {
        setTargeted(false)
        onHover?(isInside)
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        var frames: [CGRect] = []
        sender.enumerateDraggingItems(options: [], for: self, classes: [NSPasteboardItem.self], searchOptions: [:]) { item, _, _ in
            let icon = item.imageComponents?.first { $0.key == .icon }?.frame ?? CGRect(origin: .zero, size: item.draggingFrame.size)
            frames.append(icon.offsetBy(dx: item.draggingFrame.minX - self.origin.x, dy: item.draggingFrame.minY - self.origin.y))
        }
        return accept(sender.draggingPasteboard, at: convert(sender.draggingLocation, from: nil), frames: frames,
                      movable: !sender.draggingSourceOperationMask.isDisjoint(with: [.move, .generic]))
    }

    private func local(_ point: CGPoint) -> CGPoint { CGPoint(x: point.x - origin.x, y: point.y - origin.y) }

    func accept(_ pasteboard: NSPasteboard, at point: CGPoint, frames: [CGRect] = [], movable: Bool = true) -> Bool {
        setTargeted(false)
        onTouch?()
        let incoming = PocketItem.read(pasteboard) { [weak self] item, url in self?.received(item, url) }
        PocketLog.write("drop into pocket: \(incoming.count) items")
        guard !incoming.isEmpty else { return false }
        for item in incoming where !item.isReceiving { item.movable = movable }
        add(incoming, from: local(point), frames: frames.count == incoming.count ? frames : [])
        onAccept?()
        return true
    }

    func updateButtons() {
        let on = isInside && !items.isEmpty && dragged.isEmpty
        closeButton.show(isInside && !isTargeted && dragged.isEmpty)
        copyButton.show(on && !items.contains(where: \.isReceiving))
        if let hovered, on, isExpanded, !PocketMotion.isMoving, let index = items.firstIndex(where: { $0 === hovered }) {
            let cell = cellFrame(index)
            let size = fitted(hovered)
            let scale = Self.thumbSide / max(size.width, size.height)
            let corner = CGPoint(x: cell.midX + size.width * scale / 2, y: cell.minY + 38 - size.height * scale / 2)
            still { removeButton.position = CGPoint(x: origin.x + corner.x, y: origin.y + corner.y) }
            removeButton.show(gridArea.contains(corner))
        } else {
            removeButton.show(false)
        }
    }

    private func setLabelHighlighted(_ on: Bool) {
        let value: Float = on ? 1 : 0
        if labelBack.opacity != value { PocketMotion.spring(labelBack, "opacity", to: value, duration: 0.15) }
    }

    private var stackArea: CGRect { CGRect(x: Self.stackCenter.x - 56, y: Self.stackCenter.y - 56, width: 112, height: 112) }

    private func setStackHovered(_ on: Bool) {
        guard isStackHovered != on else { return }
        isStackHovered = on
        if !isExpanded { arrange() }
    }

    private func setStackPressed(_ on: Bool) {
        guard isStackPressed != on else { return }
        isStackPressed = on
        if !isExpanded { arrange() }
    }

    private func updateHover(_ point: CGPoint) {
        let spot = local(point)
        if isExpanded, !removeButton.contains(at: point) {
            hovered = gridArea.contains(spot) ? items.indices.first { cellFrame($0).contains(spot) }.map { items[$0] } : nil
        }
        let onButton = [closeButton, copyButton, removeButton].map { button -> Bool in
            let on = button.contains(at: point)
            button.light(on)
            return on
        }.contains(true)
        let onLabel = items.count > 1 && labelBack.frame.contains(point)
        setLabelHighlighted(onLabel)
        setStackHovered(!isExpanded && !items.isEmpty && dragged.isEmpty && !onButton && (stackArea.contains(spot) || onLabel))
        updateButtons()
    }

#if POCKET_TEST
    func previewHover(_ index: Int?) {
        isInside = index != nil
        hovered = index.map { items[$0] }
        updateButtons()
        setLabelHighlighted(index != nil)
    }

#endif

    override func mouseEntered(with event: NSEvent) {
        isInside = true
        onHover?(true)
        updateHover(convert(event.locationInWindow, from: nil))
    }

    override func mouseMoved(with event: NSEvent) { updateHover(convert(event.locationInWindow, from: nil)) }

    override func mouseExited(with event: NSEvent) {
        isInside = false
        onHover?(false)
        hovered = nil
        setLabelHighlighted(false)
        setStackHovered(false)
        [closeButton, copyButton, removeButton].forEach { $0.light(false) }
        updateButtons()
    }

    override func scrollWheel(with event: NSEvent) {
        guard maxScroll > 0 else { return }
        scroll -= event.hasPreciseScrollingDeltas ? event.scrollingDeltaY : event.scrollingDeltaY * 16
        arrange(animated: false)
        updateHover(convert(event.locationInWindow, from: nil))
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let spot = local(point)
        onTouch?()
        if closeButton.contains(at: point) { pressed = .close } else if copyButton.contains(at: point) { pressed = .copy }
        else if removeButton.contains(at: point), let hovered { pressed = .remove(hovered) }
        else if items.count > 1, labelBack.frame.contains(point) { pressed = .label }
        else if isExpanded, gridArea.contains(spot), let index = items.indices.first(where: { cellFrame($0).insetBy(dx: 6, dy: 4).contains(spot) }) {
            pressed = .cell(items[index], point)
        } else if !isExpanded, !items.isEmpty, stackArea.contains(spot) {
            pressed = .stack(point)
            setStackPressed(true)
        } else if let window { pressed = .background(mouse: NSEvent.mouseLocation, origin: window.frame.origin, moved: false) }
        button(for: pressed)?.press(true)
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        let menu = NSMenu()
        let item = NSMenuItem(title: localized("不再弹出（可在设置里打开）", "Don’t Show Again (Turn On in Settings)"),
                              action: #selector(disable), keyEquivalent: "")
        item.target = self
        menu.addItem(item)
        return menu
    }

    @objc private func disable() { onDisable?() }

    private func button(for press: Press?) -> PocketRoundButton? {
        switch press {
        case .close: return closeButton
        case .copy: return copyButton
        case .remove: return removeButton
        default: return nil
        }
    }

    override func mouseUp(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let press = pressed
        pressed = nil
        button(for: press)?.press(false)
        setStackPressed(false)
        switch press {
        case .close where closeButton.contains(at: point):
            if !items.isEmpty { onLeave?(items) }
            onClose?()
        case .copy where copyButton.contains(at: point): onCopy?()
        case .remove(let item) where removeButton.contains(at: point): leave([item])
        case .label where labelBack.frame.contains(point): setExpanded(!isExpanded)
        case .stack: setExpanded(true)
        case .background(_, _, moved: false) where isExpanded: setExpanded(false)
        default: break
        }
        updateHover(point)
    }

    func copied(_ ok: Bool) {
        guard ok else { say(localized("没能复制", "Couldn’t copy")); return }
        still { copyButton.draw("checkmark", solid: false, tint: PocketTheme.current.success) }
        say(localized("已复制", "Copied"))
    }

    override func mouseDragged(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        switch pressed {
        case .stack(let start) where hypot(point.x - start.x, point.y - start.y) > 3:
            pressed = nil
            dragOut(items, event)
        case .cell(let item, let start) where hypot(point.x - start.x, point.y - start.y) > 3:
            pressed = nil
            dragOut([item], event)
        case .background(let mouse, let origin, let moved):
            let now = NSEvent.mouseLocation
            guard moved || hypot(now.x - mouse.x, now.y - mouse.y) > 3 else { return }
            pressed = .background(mouse: mouse, origin: origin, moved: true)
            onMove?(CGPoint(x: origin.x + now.x - mouse.x, y: origin.y + now.y - mouse.y))
        default: break
        }
    }

    private func dragOut(_ chosen: [PocketItem], _ event: NSEvent) {
        guard !chosen.contains(where: \.isReceiving) else { return }
        let ready = chosen.filter { $0.writer != nil }
        if ready.count < chosen.count {
            let missing = chosen.filter { item in !ready.contains { $0 === item } }
            PocketLog.write("missing files removed: \(missing.count)")
            missing.forEach(drop)
            items.removeAll { item in missing.contains { $0 === item } }
            if items.isEmpty { onClose?(); return }
            settle()
            say(localized("\(missing.count) 个文件已不在原处", "\(counted(missing.count, "file")) missing"))
            if ready.isEmpty { return }
        }
        let entries = ready.compactMap { item -> NSDraggingItem? in
            guard let writer = item.writer else { return nil }
            let entry = NSDraggingItem(pasteboardWriter: writer)
            let scale = isExpanded ? Self.thumbSide / max(item.card.bounds.width, item.card.bounds.height) : 1
            let size = CGSize(width: item.card.bounds.width * scale, height: item.card.bounds.height * scale)
            entry.setDraggingFrame(NSRect(x: origin.x + item.card.position.x - size.width / 2, y: origin.y + item.card.position.y - size.height / 2,
                                          width: size.width, height: size.height), contents: item.image)
            return entry
        }
        guard !entries.isEmpty, entries.count == ready.count else { return }
        phoneTook = false
        dragged = ready
        isStackHovered = false
        isStackPressed = false
        let session = beginDraggingSession(with: entries, event: event, source: self)
        session.animatesToStartingPositionsOnCancelOrFail = true
        session.draggingFormation = ready.count > 1 ? .pile : .none
        session.draggingLeaderIndex = entries.count - 1
    }

    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
        !copiesOnly && dragged.allSatisfy(\.movable) ? [.copy, .move, .link, .generic] : [.copy, .link]
    }

    func draggingSession(_ session: NSDraggingSession, willBeginAt screenPoint: NSPoint) {
        arrange(animated: false)
        updateButtons()
        if dragged.count == items.count { PocketMotion.spring(label, "opacity", to: Float(0.35), duration: 0.2) }
        onOwnDrag?(true)
    }

    func draggingSession(_ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) {
        PocketLog.write("drag out ended: items=\(dragged.count) operation=\(operation.rawValue)")
        let taken = dragged
        dragged = []
        isInside = window.map { bounds.contains(convert($0.convertPoint(fromScreen: screenPoint), from: nil)) } ?? false
        onOwnDrag?(false)
        if operation.isEmpty || phoneTook {
            arrange(animated: false)
            refreshLabel()
            updateButtons()
        } else {
            taken.compactMap(\.fileURL).forEach { PocketCache.current?.markTaken($0) }
            leave(taken)
        }
    }
}
