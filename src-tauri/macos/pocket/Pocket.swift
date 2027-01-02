import AppKit

final class PocketPanel: NSPanel {
    init(size: NSSize) {
        super.init(contentRect: NSRect(origin: .zero, size: size), styleMask: [.borderless, .nonactivatingPanel],
                   backing: .buffered, defer: false)
        level = .popUpMenu
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        hidesOnDeactivate = false
        isReleasedWhenClosed = false
        animationBehavior = .none
        alphaValue = 0
    }

    override var canBecomeKey: Bool { false }
}

final class Pocket {
    static let gap: CGFloat = 64
    static let edge: CGFloat = 12
    static let stripGap: CGFloat = 8
    static let arrivalStay = 20.0
    static let introStay = 8.0
    static let entrance: CGFloat = 18

    let panel = PocketPanel(size: PocketView.compact)
    let stripPanel = PocketPanel(size: PocketPhoneStrip.size)
    let view = PocketView(frame: NSRect(origin: .zero, size: PocketView.compact))
    let strip = PocketPhoneStrip(frame: NSRect(origin: .zero, size: PocketPhoneStrip.size))
    let watcher = PocketDragWatcher()
    private var phoneConnected: Bool { strip.phone != nil }
    private var pending: [PocketItem] = []
    private var sent: [PocketItem] = []
    private var direct: [PocketItem] = []
    private var outgoing: [URL] = []
    private var prepared: [PocketOutput]?
    private var copyRequest: UUID?
    private var copyCount = 0

    private(set) var isShown = false
    private var isStripShown = false
    private var last: [PocketItem] = [] {
        didSet { reportCount() }
    }

    private var target = NSRect.zero
    private var placed = NSRect.zero
    private var arrivalTimer: Timer?
    private var isWaiting = false
    private var isHovered = false
    private var lastArrived = false
    private var stay = Pocket.arrivalStay
    private var disablesOnClose = false
    var introduced = false

    private func reportCount() {
        PocketBridge.emit(["type": "recoverable", "count": recoverable])
    }

    init() {
        panel.contentView = view
        stripPanel.contentView = strip
        watcher.onShake = { [weak self] in self?.summon(at: $0) }
        watcher.onEnd = { [weak self] in self?.externalDragEnded() }
        view.onAccept = { [weak self] in
            if self?.strip.phase == .ready { self?.setStrip(false) }
        }
        view.onReceived = { [weak self] in self?.reportCount() }
        view.onCopy = { [weak self] in self?.prepareCopy() }
        view.onClose = { [weak self] in self?.dismiss() }
        view.onLeave = { [weak self] in self?.remember($0) }
        view.onResize = { [weak self] in self?.resize(to: $0) }
        view.onMove = { [weak self] origin in self.map { $0.jump(to: NSRect(origin: origin, size: $0.target.size)) } }
        PocketMotion.onRest = { [weak self] in self?.view.updateButtons() }
        view.onTouch = { [weak self] in self?.touch() }
        view.onDisable = { [weak self] in self?.disable() }
        strip.onCancel = { [weak self] in self?.cancelSend() }
        view.onHover = { [weak self] in self?.hover($0) }
        view.onOwnDrag = { [weak self] active in
            guard let self else { return }
            self.watcher.isOwnDrag = active
            if active { self.setStrip(true) } else if self.strip.phase == .ready { self.setStrip(false) }
        }
        strip.onSend = { [weak self] sender in
            guard let self else { return false }
            let own = sender.draggingSource as? PocketView === self.view
            let items = own ? self.view.dragged : PocketItem.read(sender.draggingPasteboard) { [weak self] item, url in
                guard let self, self.pending.contains(where: { $0 === item }), let id = self.strip.sendID else { return }
                guard let url else { self.strip.finish(id, .failed); return }
                item.complete(url)
                self.sendWhenReady(id)
            }
            return self.send(items, own: own)
        }
        strip.onFinished = { [weak self] in
            guard let self else { return }
            let leaving = self.strip.phase == .done ? self.sent.filter { sent in self.view.items.contains { $0 === sent } } : []
            let kept = self.strip.phase == .failed ? self.direct.filter { !$0.isReceiving } : []
            self.endSend()
            guard self.isShown else {
                self.leaveStrip(reopening: kept)
                self.disableIfClosed()
                return
            }
            if !kept.isEmpty { self.view.add(kept, from: PocketView.stackCenter) }
            if !leaving.isEmpty { self.view.leave(leaving) }
            if self.view.items.isEmpty { self.dismiss() } else { self.setStrip(false) }
        }
    }

    func update(phone: String?) {
        let disconnected = phoneConnected && phone == nil
        strip.phone = phone
        if disconnected {
            if let id = strip.sendID { strip.finish(id, .failed) }
            else {
                setStrip(false)
                if view.items.isEmpty { dismiss() }
            }
        }
        applyTheme()
    }

    func send(_ items: [PocketItem], own: Bool) -> Bool {
        guard strip.phase == .ready, phoneConnected else { return false }
        touch()
        view.copiesOnly = true
        let id = strip.begin()
        setStrip(true)
        pending = items.filter { !$0.isFolder }
        guard !pending.isEmpty else {
            strip.finish(id, items.isEmpty ? .failed : .folders)
            return false
        }
        if own {
            view.phoneTook = true
            sent = pending
        } else {
            direct = pending
        }
        sendWhenReady(id)
        return true
    }

    private func sendWhenReady(_ id: String) {
        guard strip.phase == .sending, !pending.contains(where: \.isReceiving) else { return }
        pending.removeAll(where: \.isFolder)
        guard !pending.isEmpty else { strip.finish(id, .folders); return }
        guard let cache = PocketCache.current, let output = try? PocketOutput.prepare(pending, forPhone: true) else {
            strip.finish(id, .failed)
            return
        }
        pending = []
        let english = PocketBridge.english
        cache.work.async { [weak self] in
            let entries = try? PocketOutput.materialize(output, cache: cache, forPhone: true, english: english)
            let written = zip(output, entries ?? []).compactMap { source, entry -> URL? in
                guard case .data = source, case .file(let url, _) = entry else { return nil }
                return url.deletingLastPathComponent()
            }
            DispatchQueue.main.async {
                guard let self, self.strip.sendID == id, self.strip.phase == .sending else {
                    written.forEach(cache.discard)
                    return
                }
                self.outgoing = written
                guard let entries else { self.strip.finish(id, .failed); return }
                var paths: [String] = []
                var texts: [String] = []
                for entry in entries {
                    switch entry {
                    case .file(let url, _): paths.append(url.path)
                    case .text(let text): texts.append(text)
                    case .data: self.strip.finish(id, .failed); return
                    }
                }
                PocketBridge.emit(["type": "send", "id": id, "paths": paths, "texts": texts])
            }
        }
    }

    func prepareCopy() {
        guard copyRequest == nil else { return }
        guard !view.items.isEmpty, let cache = PocketCache.current,
              let entries = try? PocketOutput.prepare(view.items, forPhone: false) else { view.copied(false); return }
        let request = UUID()
        copyRequest = request
        copyCount = NSPasteboard.general.changeCount
        let english = PocketBridge.english
        cache.work.async { [weak self] in
            let output = try? PocketOutput.materialize(entries, cache: cache, forPhone: false, english: english)
            DispatchQueue.main.async {
                guard let self, self.copyRequest == request else { return }
                guard let output else { self.copyFailed(); return }
                self.prepared = output
                PocketBridge.emit(["type": "copy"])
            }
        }
    }

    func copyFailed() {
        prepared = nil
        copyRequest = nil
        view.copied(false)
    }

    func copy(to board: NSPasteboard) -> Bool {
        guard let prepared else { return false }
        self.prepared = nil
        copyRequest = nil
        let ok = NSPasteboard.general.changeCount == copyCount && PocketOutput.write(prepared, to: board)
        view.copied(ok)
        return ok
    }

    func stop() {
        watcher.stop()
        copyRequest = nil
        prepared = nil
        touch()
        endSend()
        disablesOnClose = false
        panel.orderOut(nil)
        stripPanel.orderOut(nil)
        isShown = false
        isStripShown = false
        remember([])
        view.reset()
        PocketMotion.reset()
    }

    static func origin(beside point: CGPoint, in area: NSRect, size: NSSize = PocketView.compact, below: CGFloat = 0) -> CGPoint {
        let leftward = point.x > area.midX
        let x = leftward ? point.x - gap - size.width : point.x + gap
        let top = point.y + size.height / 2
        return clamp(NSRect(x: x, y: top - size.height, width: size.width, height: size.height), in: area, below: below).origin
    }

    static func clamp(_ frame: NSRect, in area: NSRect, below: CGFloat = 0) -> NSRect {
        var frame = frame
        frame.origin.x = min(max(frame.minX, area.minX + edge), area.maxX - edge - frame.width)
        frame.origin.y = min(max(frame.minY, area.minY + edge + below), area.maxY - edge - frame.height)
        return frame
    }

    private var stripRoom: CGFloat { phoneConnected ? PocketPhoneStrip.size.height + Self.stripGap : 0 }
    private var area: NSRect {
        let center = CGPoint(x: target.midX, y: target.midY)
        return (NSScreen.screens.first { $0.frame.contains(center) } ?? panel.screen ?? NSScreen.main)?.visibleFrame ?? panel.frame
    }

    private func move(to frame: NSRect, duration: Double) {
        target = frame
        PocketMotion.drive(panel, "frame", from: Self.parts(placed), to: Self.parts(frame), duration: duration, precision: 0.1) { [weak self] now in
            self?.place(NSRect(x: now[0] - now[2] / 2, y: now[1] - now[3], width: now[2], height: now[3]))
        }
    }

    private static func parts(_ frame: NSRect) -> [CGFloat] { [frame.midX, frame.maxY, frame.width, frame.height] }

    private func place(_ frame: NSRect) {
        placed = frame
        panel.setFrame(NSRect(x: frame.minX.rounded(), y: frame.minY.rounded(), width: frame.width.rounded(), height: frame.height.rounded()), display: true)
        view.layout(center: frame.midX - panel.frame.minX, top: panel.frame.maxY - frame.maxY, size: frame.size)
        stripPanel.setFrameOrigin(CGPoint(x: (frame.midX - PocketPhoneStrip.size.width / 2).rounded(),
                                          y: (frame.minY - Self.stripGap - PocketPhoneStrip.size.height).rounded()))
    }

    private func jump(to frame: NSRect) {
        PocketMotion.stop(panel)
        target = frame
        place(frame)
    }

    private func resize(to size: NSSize) {
        guard isShown else { return }
        guard target.size != size else { return }
        let grown = NSRect(x: target.midX - size.width / 2, y: target.maxY - size.height, width: size.width, height: size.height)
        move(to: Self.clamp(grown, in: area, below: isStripShown ? stripRoom : 0), duration: PocketView.pace)
    }

    private func appear(at frame: NSRect, from start: CGPoint) {
        isShown = true
        strip.lingers = false
        target = frame
        if panel.alphaValue == 0 {
            if strip.sendID == nil { strip.show(.ready) }
            jump(to: NSRect(origin: start, size: frame.size))
        }
        panel.orderFrontRegardless()
        panel.invalidateShadow()
        move(to: frame, duration: 0.3)
        PocketMotion.fade(panel, to: 1, duration: 0.16)
    }

    func summon(at point: CGPoint) {
        guard let screen = NSScreen.screens.first(where: { NSMouseInRect(point, $0.frame, false) }) else { return }
        touch()
        if isShown, panel.frame.insetBy(dx: -Self.gap, dy: -Self.gap).contains(point) { return }
        if !isShown, panel.alphaValue == 0 { view.reset() }
        if !isShown { view.isIntro = !introduced }
        let size = view.preferredSize
        let frame = NSRect(origin: Self.origin(beside: point, in: screen.visibleFrame, size: size, below: stripRoom), size: size)
        if isShown { move(to: frame, duration: 0.28) } else {
            if panel.alphaValue > 0 { view.reset() }
            appear(at: frame, from: CGPoint(x: frame.minX + (frame.minX > point.x ? -Self.entrance : Self.entrance), y: frame.minY))
        }
        setStrip(true)
    }

    private func setStrip(_ on: Bool) {
        let show = on && phoneConnected && isShown
        guard show != isStripShown else { return }
        isStripShown = show
        if show {
            if strip.sendID == nil { strip.show(.ready) }
            let roomy = Self.clamp(target, in: area, below: stripRoom)
            if roomy != target { move(to: roomy, duration: 0.28) }
            stripPanel.orderFrontRegardless()
            stripPanel.invalidateShadow()
        }
        PocketMotion.fade(stripPanel, to: show ? 1 : 0, duration: show ? 0.2 : 0.15) { [weak self] in
            if self?.isStripShown == false { self?.stripPanel.orderOut(nil) }
        }
    }

    private func externalDragEnded() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [self] in
            guard isShown, strip.phase == .ready || strip.phase == .sending, !view.showingNotice else { return }
            guard view.items.isEmpty else {
                if strip.phase == .ready, !watcher.isOwnDrag { setStrip(false) }
                return
            }
            guard view.isIntro, strip.phase == .ready else { dismiss(); return }
            setStrip(false)
            wait(Self.introStay)
        }
    }

    func dismiss() {
        guard isShown else { return }
        copyRequest = nil
        prepared = nil
        isShown = false
        touch()
        if view.isIntro {
            introduced = true
            PocketBridge.emit(["type": "introduced"])
        }
        PocketMotion.fade(panel, to: 0, duration: 0.16) { [weak self] in
            guard let self, !self.isShown else { return }
            self.panel.orderOut(nil)
            self.view.reset()
        }
        if strip.phase == .sending { strip.lingers = true } else {
            endSend()
            leaveStrip()
        }
        disableIfClosed()
    }

    private func endSend() {
        strip.reset()
        pending = []
        sent = []
        direct = []
        view.copiesOnly = false
        if let cache = PocketCache.current { outgoing.forEach(cache.discard) }
        outgoing = []
    }

    private func leaveStrip(reopening items: [PocketItem] = []) {
        isStripShown = false
        guard items.isEmpty else {
            stripPanel.alphaValue = 0
            stripPanel.orderOut(nil)
            if open() { view.add(items, from: PocketView.stackCenter) }
            return
        }
        PocketMotion.fade(stripPanel, to: 0, duration: 0.16) { [weak self] in
            if self?.isStripShown == false { self?.stripPanel.orderOut(nil) }
        }
    }

    func cancelSend() {
        guard strip.phase == .sending else { return }
        endSend()
        if !isShown { leaveStrip() } else if view.items.isEmpty { dismiss() } else { setStrip(false) }
        disableIfClosed()
    }

    private func disable() {
        disablesOnClose = true
        if view.items.isEmpty { dismiss() } else { view.say(localized("收起后不再弹出", "Turns off when closed")) }
    }

    private func disableIfClosed() {
        guard disablesOnClose, !isShown, strip.phase != .sending else { return }
        disablesOnClose = false
        PocketBridge.emit(["type": "disable"])
    }

    private func corner() -> (frame: NSRect, start: CGPoint)? {
        guard let area = (NSScreen.screens.first { NSMouseInRect(NSEvent.mouseLocation, $0.frame, false) } ?? NSScreen.main)?.visibleFrame else { return nil }
        let size = PocketView.compact
        let origin = CGPoint(x: area.maxX - Self.edge - size.width, y: area.maxY - Self.edge - size.height)
        return (NSRect(origin: origin, size: size), CGPoint(x: origin.x + Self.entrance, y: origin.y))
    }

    private func open() -> Bool {
        if isShown { return true }
        guard let place = corner() else { return false }
        view.reset()
        view.hideHint()
        view.isIntro = false
        isHovered = false
        appear(at: place.frame, from: place.start)
        return true
    }

    var recoverable: Int { last.filter { $0.isFile ? $0.fileURL != nil : !$0.isReceiving }.count }

    func recover() {
        let items = last.filter { $0.writer != nil }
        guard !items.isEmpty, open() else { reportCount(); return }
        remember([])
        touch()
        view.add(items, from: CGPoint(x: PocketView.stackCenter.x, y: PocketView.stackCenter.y - 24))
        PocketLog.write("recovered \(items.count) items")
    }

    func receiveFromPhone(_ items: [PocketItem], phone: String) {
        items.forEach { $0.fromPhone = true }
        guard !isShown || (!view.items.isEmpty && view.items.allSatisfy(\.fromPhone)) else { return }
        let untouched = !isShown || isWaiting
        guard !items.isEmpty, open() else { return }
        view.add(items, from: CGPoint(x: PocketView.stackCenter.x, y: -40), source: phone)
        PocketLog.write("items arrived from phone")
        guard untouched else { return }
        wait(Self.arrivalStay)
    }

    private func wait(_ seconds: Double) {
        stay = seconds
        isWaiting = true
        if !isHovered { leaveLater() }
    }

    private func remember(_ items: [PocketItem]) {
        last = items
        lastArrived = false
    }

    private func touch() {
        isWaiting = false
        arrivalTimer?.invalidate()
    }

    private func hover(_ on: Bool) {
        isHovered = on
        if on { arrivalTimer?.invalidate() } else if isWaiting { leaveLater() }
    }

    private func leaveLater() {
        arrivalTimer?.invalidate()
        arrivalTimer = Timer.scheduledTimer(withTimeInterval: stay, repeats: false) { [weak self] _ in
            guard let self, self.isWaiting else { return }
            if !self.view.items.isEmpty, self.recoverable == 0 || self.lastArrived {
                self.last = self.view.items
                self.lastArrived = true
            }
            self.dismiss()
        }
    }

    func applyTheme() {
        view.applyTheme()
        strip.show(strip.phase)
    }
}
