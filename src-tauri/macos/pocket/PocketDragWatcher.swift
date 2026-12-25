import AppKit

struct PocketShakeDetector {
    static let step: CGFloat = 20
    static let reversalsNeeded = 3
    static let window = 0.85
    static let turnCosine: CGFloat = -0.5

    private var last: CGPoint?
    private var headings: [CGVector] = []
    private var reversals: [TimeInterval] = []
    private var firedShakeTurn: TimeInterval?
    private(set) var samples = 0

    mutating func reset() { self = PocketShakeDetector() }

    mutating func feed(_ point: CGPoint, at time: TimeInterval) -> Bool {
        samples += 1
        guard let from = last else {
            last = point
            return false
        }
        let length = hypot(point.x - from.x, point.y - from.y)
        guard length >= Self.step else { return false }
        last = point
        let heading = CGVector(dx: (point.x - from.x) / length, dy: (point.y - from.y) / length)
        let turned = headings.contains { $0.dx * heading.dx + $0.dy * heading.dy < Self.turnCosine }
        headings = turned ? [heading] : headings.suffix(1) + [heading]
        guard turned else { return false }
        if let turn = firedShakeTurn, time - turn <= Self.window {
            firedShakeTurn = time
            return false
        }
        firedShakeTurn = nil
        reversals = reversals.filter { time - $0 <= Self.window } + [time]
        guard reversals.count >= Self.reversalsNeeded else { return false }
        reversals = []
        firedShakeTurn = time
        return true
    }
}

final class PocketDragWatcher {
    var onShake: ((CGPoint) -> Void)?
    var onEnd: (() -> Void)?
    var isOwnDrag = false

    private let pasteboard = NSPasteboard(name: .drag)
    private var idleCount: Int
    private var tracking: Timer?
    private var detector = PocketShakeDetector()
    private var isContentDrag = false
    private var monitors: [Any] = []
    private var idleTimer: Timer?
    private var activity: NSObjectProtocol?

    init() { idleCount = pasteboard.changeCount }

    func start() {
        if let monitor = NSEvent.addGlobalMonitorForEvents(matching: .leftMouseDragged, handler: { [weak self] _ in
            self?.begin()
            self?.track(at: ProcessInfo.processInfo.systemUptime)
        }) { monitors.append(monitor) }
        let timer = Timer(timeInterval: 0.5, repeats: true) { [weak self] _ in
            guard let self, self.tracking == nil else { return }
            if NSEvent.pressedMouseButtons & 1 == 1 { self.begin() } else { self.idleCount = self.pasteboard.changeCount }
        }
        timer.tolerance = 0.25
        RunLoop.main.add(timer, forMode: .common)
        idleTimer = timer
    }

    func stop() {
        monitors.forEach(NSEvent.removeMonitor)
        monitors = []
        idleTimer?.invalidate()
        tracking?.invalidate()
        tracking = nil
        activity.map(ProcessInfo.processInfo.endActivity)
        activity = nil
    }

    private func begin() {
        guard tracking == nil, !isOwnDrag else { return }
        detector.reset()
        isContentDrag = false
        activity = ProcessInfo.processInfo.beginActivity(options: [.userInitiatedAllowingIdleSystemSleep, .latencyCritical],
                                                         reason: "Following a drag")
        let timer = Timer(timeInterval: 1.0 / 90, repeats: true) { [weak self] _ in self?.tick() }
        RunLoop.main.add(timer, forMode: .common)
        tracking = timer
    }

    private func tick() {
        guard NSEvent.pressedMouseButtons & 1 == 1 else {
            tracking?.invalidate()
            tracking = nil
            activity.map(ProcessInfo.processInfo.endActivity)
            activity = nil
            idleCount = pasteboard.changeCount
            if isContentDrag {
                PocketLog.write("drag ended, samples=\(detector.samples)")
                onEnd?()
            }
            return
        }
        track(at: ProcessInfo.processInfo.systemUptime)
    }

    private func track(at time: TimeInterval) {
        guard tracking != nil, !isOwnDrag else { return }
        if !isContentDrag {
            guard pasteboard.changeCount != idleCount else { return }
            isContentDrag = true
            PocketLog.write("content drag started")
        }
        let point = NSEvent.mouseLocation
        if detector.feed(point, at: time) {
            PocketLog.write("shake")
            onShake?(point)
        }
    }
}
