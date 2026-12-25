import AppKit

final class PocketMotion: NSObject {
    private struct Key: Hashable { let owner: ObjectIdentifier; let name: String }
    private struct Track {
        var value: [CGFloat]
        var velocity: [CGFloat]
        var target: [CGFloat]
        var omega: CGFloat
        let precision: CGFloat
        let apply: ([CGFloat]) -> Void
    }

    private static let shared = PocketMotion()
    private static var tracks: [Key: Track] = [:]
    private static var invalidate: (() -> Void)?
    private static var lastTime = 0.0
    static var onRest: (() -> Void)?

    static var reduced: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    static var isMoving: Bool { !tracks.isEmpty }

    static func drive(_ owner: AnyObject, _ name: String, from: [CGFloat], to target: [CGFloat], duration: Double, precision: CGFloat,
                      apply: @escaping ([CGFloat]) -> Void) {
        let key = Key(owner: ObjectIdentifier(owner), name: name)
        let running = tracks[key]
        let start = running?.value ?? from
        guard !reduced, start != target else {
            tracks[key] = nil
            apply(target)
            return
        }
        tracks[key] = Track(value: start, velocity: running?.velocity ?? from.map { _ in 0 }, target: target,
                            omega: 2 * .pi / duration, precision: precision, apply: apply)
        guard invalidate == nil else { return }
        lastTime = 0
        if #available(macOS 14, *), let screen = NSScreen.main {
            let link = screen.displayLink(target: shared, selector: #selector(tick))
            link.add(to: .main, forMode: .common)
            invalidate = { link.invalidate() }
        } else {
            let timer = Timer(timeInterval: 1.0 / 120, repeats: true) { _ in
                shared.advance(CACurrentMediaTime(), first: 1.0 / 120)
            }
            RunLoop.main.add(timer, forMode: .common)
            invalidate = { timer.invalidate() }
        }
    }

    static func stop(_ owner: AnyObject, _ name: String? = nil) {
        tracks = tracks.filter { $0.key.owner != ObjectIdentifier(owner) || (name != nil && $0.key.name != name) }
    }

    static func current(_ owner: AnyObject, _ name: String) -> [CGFloat]? { tracks[Key(owner: ObjectIdentifier(owner), name: name)]?.value }

    static func reset() {
        invalidate?()
        invalidate = nil
        tracks.removeAll()
        onRest = nil
    }

    @available(macOS 14, *)
    @objc private func tick(_ link: CADisplayLink) {
        advance(link.targetTimestamp, first: link.duration)
    }

    private func advance(_ timestamp: Double, first: Double) {
        let step = CGFloat(Self.lastTime == 0 ? first : min(timestamp - Self.lastTime, 1.0 / 30))
        Self.lastTime = timestamp
        still {
            for (key, old) in Self.tracks {
                var track = old
                var resting = true
                for i in track.value.indices {
                    let distance = track.value[i] - track.target[i]
                    let push = track.velocity[i] + track.omega * distance
                    let decay = exp(-track.omega * step)
                    let left = (distance + push * step) * decay
                    track.value[i] = track.target[i] + left
                    track.velocity[i] = (push - track.omega * (distance + push * step)) * decay
                    if abs(left) > track.precision || abs(track.velocity[i]) > track.precision * 20 { resting = false }
                }
                if resting { track.value = track.target }
                Self.tracks[key] = resting ? nil : track
                track.apply(track.value)
            }
        }
        if Self.tracks.isEmpty {
            Self.invalidate?()
            Self.invalidate = nil
            Self.onRest?()
        }
    }

    static func spring(_ layer: CALayer, _ keyPath: String, to value: Any, duration: Double = 0.3, delay: Double = 0) {
        if keyPath == "opacity" || keyPath.hasSuffix("Color") {
            let omega = 2 * Double.pi / duration
            let animation = CASpringAnimation(keyPath: keyPath)
            animation.mass = 1
            animation.stiffness = omega * omega
            animation.damping = 2 * omega
            animation.fromValue = (layer.presentation() ?? layer).value(forKeyPath: keyPath)
            animation.toValue = value
            animation.duration = animation.settlingDuration
            animation.fillMode = .backwards
            if delay > 0 { animation.beginTime = layer.convertTime(CACurrentMediaTime(), from: nil) + delay }
            still { layer.setValue(value, forKeyPath: keyPath) }
            layer.add(animation, forKey: keyPath)
            return
        }
        let isPoint = keyPath == "position"
        func parts(_ raw: Any?) -> [CGFloat]? {
            if isPoint { return (raw as? CGPoint).map { [$0.x, $0.y] } }
            return (raw as? NSNumber).map { [CGFloat($0.doubleValue)] }
        }
        guard let start = parts(layer.value(forKeyPath: keyPath)), let end = parts(value), start.count == end.count else { return }
        drive(layer, keyPath, from: start, to: end, duration: duration,
              precision: keyPath.hasPrefix("transform") ? 0.0005 : 0.05) { now in
            still { layer.setValue(isPoint ? NSValue(point: CGPoint(x: now[0], y: now[1])) : now[0], forKeyPath: keyPath) }
        }
    }

    static func set(_ layer: CALayer, _ keyPath: String, to value: Any) {
        stop(layer, keyPath)
        layer.removeAnimation(forKey: keyPath)
        still { layer.setValue(value, forKeyPath: keyPath) }
    }

    static func fade(_ window: NSWindow, to alpha: CGFloat, duration: Double, done: (() -> Void)? = nil) {
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            context.timingFunction = CAMediaTimingFunction(controlPoints: 0.2, 0, 0.2, 1)
            window.animator().alphaValue = alpha
        }, completionHandler: done)
    }
}
