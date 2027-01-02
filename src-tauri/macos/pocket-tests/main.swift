import AppKit

enum SelfTest {
    static var samples: [URL] = []

    static func run(output: URL?) throws {
        let root = URL(fileURLWithPath: CommandLine.arguments[0]).absoluteURL.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let cache = PocketCache(root: root.appendingPathComponent("cache"))
        PocketCache.current = cache
        shake()
        placement()
        try copying(cache)
        if let output {
            NSApplication.shared.setActivationPolicy(.accessory)
            try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
            for i in 0..<4 {
                let url = root.appendingPathComponent("IMG_204\(i).png")
                let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: i % 2 == 0 ? 300 : 400,
                    pixelsHigh: i % 2 == 0 ? 400 : 300, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
                    isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
                NSGraphicsContext.saveGraphicsState()
                NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
                NSGradient(starting: i % 2 == 0 ? .systemTeal : .systemOrange, ending: i % 2 == 0 ? .systemIndigo : .systemPink)!
                    .draw(in: NSRect(origin: .zero, size: bitmap.size), angle: 60)
                NSGraphicsContext.restoreGraphicsState()
                try bitmap.representation(using: .png, properties: [:])!.write(to: url)
                samples.append(url)
            }
            contents(output)
            motion(output)
            try bridge(cache)
        }
        print("Pocket tests passed")
    }

    private static func copying(_ cache: PocketCache) throws {
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        let items = ["第一段", "第二段"].map { text -> PocketItem in
            board.clearContents()
            board.setString(text, forType: .string)
            board.setString("<b>\(text)</b>", forType: .html)
            return PocketItem.read(board) { _, _ in }[0]
        }
        func copy(_ items: [PocketItem]) throws {
            let entries = try PocketOutput.prepare(items, forPhone: false)
            let output = try PocketOutput.materialize(entries, cache: cache, forPhone: false, english: false)
            check(PocketOutput.write(output, to: board), "writes clipboard")
        }
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 3, pixelsHigh: 2,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        let png = bitmap.representation(using: .png, properties: [:])!
        let photo = try cache.directory("items").appendingPathComponent("photo.png")
        try png.write(to: photo)
        let promised = PocketItem(file: photo)
        promised.promised = true
        try copy([promised])
        check(board.data(forType: .png) != nil && board.string(forType: .fileURL) == nil, "promised image is copied as data")
        let turned = try cache.directory("items").appendingPathComponent("turned.jpg")
        let writer = CGImageDestinationCreateWithURL(turned as CFURL, "public.jpeg" as CFString, 1, nil)!
        CGImageDestinationAddImage(writer, bitmap.cgImage!, [kCGImagePropertyOrientation: 6] as CFDictionary)
        check(CGImageDestinationFinalize(writer), "writes rotated photo")
        let rotated = PocketItem(file: turned)
        rotated.promised = true
        try copy([rotated])
        let upright = NSBitmapImageRep(data: board.data(forType: .png)!)!
        check(upright.pixelsWide == 2 && upright.pixelsHigh == 3, "copies a photo upright")
        let drawing = try cache.directory("items").appendingPathComponent("logo.svg")
        try Data("<svg xmlns='http://www.w3.org/2000/svg'/>".utf8).write(to: drawing)
        let vector = PocketItem(file: drawing)
        vector.promised = true
        try copy([vector])
        check(board.string(forType: .fileURL) != nil && board.data(forType: .png) == nil, "drawing is copied as a file")
        try copy([promised])
        let image = PocketItem.read(board) { _, _ in }[0]
        let payload = try PocketOutput.prepare([image], forPhone: true)
        let send = try PocketOutput.materialize(payload, cache: cache, forPhone: true, english: true)
        guard case .file(let url, _) = send.first else { check(false, "image payload"); return }
        check(url.pathExtension == "png" && NSImage(contentsOf: url) != nil, "sends image data as PNG")
        try copy([items[0]])
        check(board.string(forType: .html) == "<b>第一段</b>", "keeps single format")
        try copy(items)
        check(board.string(forType: .string) == "第一段\n第二段", "joins text")
        let file = try cache.directory("exports").appendingPathComponent("A.txt")
        try Data("original".utf8).write(to: file)
        let stored = try cache.clone(file, into: "items")
        try FileManager.default.removeItem(at: file)
        try copy([PocketItem(file: stored), items[0]])
        let paths = board.pasteboardItems!.map { URL(string: $0.string(forType: .fileURL)!)! }
        try FileManager.default.removeItem(at: stored)
        let strings = try paths.map { try String(contentsOf: $0, encoding: .utf8) }
        check(strings == ["original", "第一段"], "mixed copy keeps its own files")
        cache.markTaken(photo)
        check(FileManager.default.fileExists(atPath: photo.deletingLastPathComponent().appendingPathComponent(".taken").path), "keeps dragged out files")
        cache.markTaken(paths[0])
        check(!FileManager.default.fileExists(atPath: paths[0].deletingLastPathComponent().appendingPathComponent(".taken").path), "marks received files only")
        let shared = cache.root.deletingLastPathComponent().appendingPathComponent("shared", isDirectory: true)
        try FileManager.default.createDirectory(at: shared, withIntermediateDirectories: true)
        let attachment = shared.appendingPathComponent("a.txt")
        try Data("a".utf8).write(to: attachment)
        PocketCache.current?.copyFrom = [shared]
        var copied: URL?
        var held: PocketItem? = PocketItem.collect(attachment) { _, url in copied = url }
        check(held?.isReceiving == true, "copies in the background")
        cache.work.sync {}
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
        try FileManager.default.removeItem(at: attachment)
        let clone = copied!
        check(cache.contains(clone) && FileManager.default.fileExists(atPath: clone.path), "copies temporary files")
        held = nil
        cache.work.sync {}
        check(!FileManager.default.fileExists(atPath: clone.path), "removes copies nobody can reach")
    }

    private static func check(_ condition: Bool, _ message: String) {
        if !condition { print("FAILED: \(message)"); exit(1) }
    }

    private static func fires(_ xs: [CGFloat], step: Double, slope: CGFloat = 0) -> Bool {
        var detector = PocketShakeDetector()
        var fired = false
        for (index, x) in xs.enumerated() where detector.feed(CGPoint(x: x, y: x * slope), at: Double(index) * step) { fired = true }
        return fired
    }

    private static func wave(_ amplitude: CGFloat, strokes: Int) -> [CGFloat] {
        (0...strokes).flatMap { stroke in (0..<8).map { i in
            let t = CGFloat(i) / 8 * amplitude
            return stroke % 2 == 0 ? t : amplitude - t
        } }
    }

    private static func shake() {
        check(fires(wave(80, strokes: 4), step: 0.011), "fast shake fires")
        check(fires(wave(40, strokes: 6), step: 0.011), "gentle shake fires")
        var detector = PocketShakeDetector()
        let path = (0..<60).map { CGPoint(x: 500, y: 900 - 8 * CGFloat($0)) } + wave(80, strokes: 5).map { CGPoint(x: 500 + $0, y: 420) }
        check(path.enumerated().contains { detector.feed($1, at: Double($0) * 0.011) }, "shake fires after dragging down")
        detector.reset()
        func shakes(from start: Double) -> Int {
            wave(300, strokes: 15).enumerated().filter { detector.feed(CGPoint(x: $1, y: $1 * 0.4), at: start + Double($0) * 0.0125) }.count
        }
        check(shakes(from: 0) == 1, "a long shake fires once")
        check(shakes(from: 1.8) == 0, "shaking on without a rest stays quiet")
        check(shakes(from: 4.5) == 1, "shake fires again after a rest")
        check(!fires(wave(80, strokes: 4), step: 0.06), "slow movement stays quiet")
        check(!fires(wave(15, strokes: 8), step: 0.011), "jitter stays quiet")
        check(!fires((0..<200).map { CGFloat($0) * 9 }, step: 0.011), "straight drag stays quiet")
        check(fires(wave(80, strokes: 4), step: 0.011, slope: 1.3), "diagonal shake fires")
        check(fires(wave(80, strokes: 4), step: 0.011, slope: 4), "steep shake fires")
    }

    private static func placement() {
        let area = NSRect(x: 0, y: 0, width: 1440, height: 860)
        for point in [CGPoint(x: 5, y: 5), CGPoint(x: 1435, y: 855), CGPoint(x: 720, y: 400), CGPoint(x: 5, y: 855)] {
            let height = PocketView.side + PocketPhoneStrip.size.height + Pocket.stripGap
            let origin = Pocket.origin(beside: point, in: area, below: height - PocketView.side)
            let frame = NSRect(x: origin.x, y: origin.y + PocketView.side - height, width: PocketView.side, height: height)
            check(area.contains(frame), "panel stays on screen at \(point)")
            check(!frame.contains(point), "panel avoids pointer at \(point)")
        }
    }

    private static func settle(_ seconds: Double) { RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds)) }

    private static func snapshot(_ views: [NSView], _ url: URL) {
        let width = views.map(\.bounds.width).max()! + 48
        let height = views.reduce(0) { $0 + $1.bounds.height + 24 } + 24
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(width * 2), pixelsHigh: Int(height * 2), bitsPerSample: 8,
                                      samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        let context = NSGraphicsContext(bitmapImageRep: bitmap)!.cgContext
        context.scaleBy(x: 2, y: 2)
        context.setFillColor(NSColor(white: 0.62, alpha: 1).cgColor)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        var y = height
        for view in views {
            y -= view.bounds.height + 24
            context.saveGState()
            context.translateBy(x: 24, y: y + (view.isFlipped ? view.bounds.height : 0))
            if view.isFlipped { context.scaleBy(x: 1, y: -1) }
            view.layer!.render(in: context)
            context.restoreGState()
        }
        try! bitmap.representation(using: .png, properties: [:])!.write(to: url)
    }

    private static func capture(_ panel: NSPanel, _ url: URL) {
        typealias Capture = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        let capture = unsafeBitCast(dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"), to: Capture.self)
        let image = capture(.null, 8, UInt32(panel.windowNumber), 0)!.takeRetainedValue()
        try! NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!.write(to: url)
    }

    private static func motion(_ output: URL) {
        let shelf = Pocket()
        shelf.update(phone: "iPhone")
        let area = NSScreen.main!.visibleFrame
        let first = CGPoint(x: area.maxX - 40, y: area.minY + 120)
        shelf.summon(at: first)
        let alphas = (0..<20).map { _ -> CGFloat in settle(0.02); return shelf.panel.alphaValue }
        check(alphas == alphas.sorted() && alphas.last == 1, "fades in steadily: \(alphas)")
        check(shelf.stripPanel.isVisible && shelf.stripPanel.frame.maxY <= shelf.panel.frame.minY, "phone strip sits below")
        check(area.contains(shelf.stripPanel.frame), "phone strip stays on screen")
        let board = NSPasteboard.withUniqueName()
        board.setString("移动", forType: .string)
        check(shelf.view.accept(board, at: CGPoint(x: 90, y: 90)), "accepts text")
        settle(0.4)
        check(!shelf.stripPanel.isVisible, "phone strip leaves after a drop")
        shelf.summon(at: CGPoint(x: area.minX + 60, y: area.maxY - 80))
        let xs = (0..<25).map { _ -> CGFloat in settle(0.02); return shelf.panel.frame.minX }
        check(xs == xs.sorted(by: >) && Set(xs).count > (PocketMotion.reduced ? 0 : 5), "moves to the pointer without a jump: \(xs)")
        check(shelf.view.items.count == 1, "keeps its content when moved")
        features(shelf, output)
        shelf.summon(at: first)
        settle(0.4)
        shelf.dismiss()
        settle(0.05)
        shelf.summon(at: first)
        settle(0.5)
        check(shelf.panel.alphaValue == 1, "can come back while leaving")
        shelf.dismiss()
        settle(0.4)
        check(!shelf.panel.isVisible && !shelf.stripPanel.isVisible && shelf.view.items.isEmpty, "leaves completely")
        board.releaseGlobally()
    }

    private static func features(_ shelf: Pocket, _ output: URL) {
        let area = NSScreen.main!.visibleFrame
        let view = shelf.view
        let board = NSPasteboard.withUniqueName()
        let clipboard = NSPasteboard.withUniqueName()
        shelf.dismiss()
        settle(0.4)
        shelf.summon(at: CGPoint(x: area.midX, y: area.midY))
        settle(0.4)
        board.writeObjects(samples as [NSURL])
        check(view.accept(board, at: CGPoint(x: 90, y: 90)), "accepts files")
        settle(1)
        let before = shelf.panel.frame
        view.setExpanded(true)
        var widths: [CGFloat] = []
        for _ in 0..<20 { settle(0.02); widths.append(shelf.panel.frame.width) }
        check(widths == widths.sorted() && Set(widths).count > (PocketMotion.reduced ? 0 : 3), "opens without a jump: \(widths)")
        check(shelf.panel.frame.size == view.preferredSize && abs(shelf.panel.frame.maxY - before.maxY) < 0.5, "grows from its top edge")
        capture(shelf.panel, output.appendingPathComponent("\(PocketTheme.choice)-6-open.png"))
        shelf.prepareCopy()
        settle(0.1)
        check(shelf.copy(to: clipboard), "copy from pocket")
        check(clipboard.pasteboardItems?.count == samples.count, "copies every file")
        check(view.title == "已复制", "says it copied")
        settle(1.6)
        let removed = view.items[1]
        view.leave([removed])
        settle(0.5)
        check(view.items.count == samples.count - 1 && shelf.recoverable == 1, "removes one item and remembers it")
        shelf.recover()
        settle(0.5)
        check(view.items.count == samples.count && view.items.last === removed, "brings it back")
        view.previewHover(1)
        settle(0.4)
        for item in view.items {
            check(max(item.card.frame.width, item.card.frame.height) < 61, "expanded thumbnail fits cell: \(item.card.frame)")
        }
        capture(shelf.panel, output.appendingPathComponent("\(PocketTheme.choice)-9-hover.png"))
        view.previewHover(nil)
        board.clearContents()
        board.writeObjects((0..<14).map { URL(fileURLWithPath: "/System/Library/CoreServices/\($0)") as NSURL })
        _ = view.accept(board, at: CGPoint(x: 90, y: 90))
        settle(0.6)
        check(view.items.count == samples.count + 14 && area.contains(shelf.panel.frame), "many items stay on screen")
        capture(shelf.panel, output.appendingPathComponent("\(PocketTheme.choice)-7-many.png"))
        view.setExpanded(false)
        settle(0.5)
        check(shelf.panel.frame.size == PocketView.compact, "closes back to a stack")
        view.leave(view.items)
        settle(0.5)
        check(!shelf.isShown && shelf.recoverable == samples.count, "keeps the last batch, skipping missing files")
        shelf.recover()
        settle(0.5)
        check(shelf.isShown && view.items.count == samples.count, "reopens the last batch")
        view.leave(view.items)
        settle(0.5)
        let photos = samples.prefix(2).map { url in
            let item = PocketItem(file: url)
            item.photo = true
            return item
        }
        shelf.receiveFromPhone(photos, phone: "iPhone")
        settle(0.8)
        check(view.title == "iPhone 的 2 张照片" && area.contains(shelf.panel.frame), "shows photos from the phone: \(view.title)")
        capture(shelf.panel, output.appendingPathComponent("\(PocketTheme.choice)-8-phone.png"))
        view.leave(view.items)
        settle(0.5)
        board.clearContents()
        for text in ["第一段", "第二段"] {
            shelf.summon(at: CGPoint(x: area.midX, y: area.midY))
            board.clearContents()
            board.setString(text, forType: .string)
            _ = view.accept(board, at: CGPoint(x: 90, y: 90))
            settle(0.3)
        }
        shelf.prepareCopy()
        settle(0.1)
        check(shelf.copy(to: clipboard), "copy from pocket")
        check(clipboard.string(forType: .string) == "第一段\n第二段", "copies text together")
        clipboard.releaseGlobally()
        settle(1.5)
        PocketBridge.english = true
        shelf.applyTheme()
        check(shelf.send(view.items, own: true), "start sending")
        let id = shelf.strip.sendID!
        shelf.strip.progress(id, 41)
        snapshot([view, shelf.strip], output.appendingPathComponent("english-sending.png"))
        shelf.update(phone: nil)
        shelf.strip.finish(id, .done)
        check(shelf.strip.phase == .failed, "disconnect wins over stale receipt")
        settle(1)
        check(view.items.count == 2 && shelf.strip.phase == .ready, "keeps failed items")
        shelf.update(phone: "手机")
        check(shelf.send(view.items, own: true), "resend")
        shelf.strip.finish(shelf.strip.sendID!, .done)
        settle(1.3)
        check(!shelf.isShown && shelf.recoverable == 2, "successful send dismisses pocket")
        board.releaseGlobally()
        shelf.dismiss()
        settle(0.4)
    }

    private static var events: [[String: Any]] = []

    private static func bridge(_ cache: PocketCache) throws {
        func json(_ value: [String: Any]) throws -> String {
            String(decoding: try JSONSerialization.data(withJSONObject: value), as: UTF8.self)
        }
        var config: [String: Any] = ["cacheDir": cache.root.path, "copyFrom": [String](), "phone": "Phone", "enabled": true, "introduced": false, "theme": "light", "locale": "zh-CN"]
        pocketStart(try json(config)) { raw in
            SelfTest.events.append(try! JSONSerialization.jsonObject(with: Data(bytes: raw, count: strlen(raw))) as! [String: Any])
        }
        defer { pocketStop() }
        let cache = PocketCache.current!
        let pocket = PocketBridge.pocket!
        let export = try cache.directory("exports").appendingPathComponent("photo.png")
        try FileManager.default.copyItem(at: samples[0], to: export)
        let arrival = try json(["phone": "Phone", "files": [["path": export.path, "image": true]]])
        pocketReceive(arrival)
        cache.work.sync {}
        settle(0.4)
        try FileManager.default.removeItem(at: export)
        check(pocket.view.title == "手机的 1 张照片" && pocket.view.items.first?.fileURL != nil, "clones incoming image")
        pocketReceive(try json(["phone": "Phone", "files": [["path": samples[1].path, "image": false]]]))
        check(pocket.view.title == "手机发来 2 项", "labels mixed incoming batch")
        config["locale"] = "en"
        pocketUpdate(try json(config))
        check(pocket.view.title == "2 items from Phone", "updates locale")
        check(!pocket.send([PocketItem(file: cache.root)], own: false), "rejects folder")
        check(pocket.strip.phase == .folders, "explains folder rejection")
        settle(1)
        let count = pocket.view.items.count
        check(pocket.send([PocketItem(file: samples[2])], own: false), "sends directly")
        pocketSendFinished(try json(["id": pocket.strip.sendID!, "error": "failed"]))
        settle(1)
        check(pocket.view.items.count == count + 1, "keeps what could not be sent")
        pocket.view.leave([pocket.view.items.last!])
        settle(0.5)
        check(pocket.send(pocket.view.items, own: true), "sends received files")
        cache.work.sync {}
        settle(0.1)
        let id = pocket.strip.sendID!
        check(events.contains { $0["id"] as? String == id && ($0["paths"] as? [String])?.count == 2 }, "reports send paths")
        func withdrawn(_ id: String) -> Bool {
            events.contains { $0["id"] as? String == id && ($0["paths"] as? [String])?.isEmpty == true }
        }
        pocket.view.leave(pocket.view.items)
        settle(0.4)
        check(!pocket.isShown && !pocket.panel.isVisible && pocket.stripPanel.isVisible && !withdrawn(id), "keeps sending after closing")
        pocketSendFinished(try json(["id": id, "error": NSNull()]))
        settle(1.4)
        check(!pocket.stripPanel.isVisible && pocket.recoverable == 2, "phone strip leaves when sent")
        pocketRecover()
        check(pocket.send(pocket.view.items, own: true), "sends again")
        let second = pocket.strip.sendID!
        pocket.view.leave(pocket.view.items)
        pocket.cancelSend()
        settle(0.4)
        check(withdrawn(second) && !pocket.stripPanel.isVisible, "cancels from the strip")
        pocketRecover()
        check(pocket.isShown && pocket.view.items.count == 2 && pocket.strip.phase == .ready, "recovers after closing while sending")
        let own = PocketItem(file: samples[3])
        pocket.view.add([own], from: PocketView.stackCenter)
        pocketReceive(try json(["phone": "Phone", "files": [["path": samples[2].path, "image": false]]]))
        check(pocket.view.items.count == 3, "phone items stay out of my pile")
        config["enabled"] = false
        pocketUpdate(try json(config))
        check(PocketBridge.pocket == nil && !pocket.panel.isVisible, "disables pocket")
    }

    private static func contents(_ output: URL) {
        for (name, key) in [("light", "light"), ("dark", "dark"), ("pink", "light-pink")] {
            PocketTheme.choice = key
            let panel = PocketPanel(size: NSSize(width: 180, height: 180))
            let view = PocketView(frame: NSRect(x: 0, y: 0, width: 180, height: 180))
            panel.contentView = view
            panel.setFrameOrigin(CGPoint(x: -4000, y: -4000))
            panel.orderFrontRegardless()
            let strip = PocketPhoneStrip(frame: NSRect(origin: .zero, size: PocketPhoneStrip.size))
            strip.phone = "iPhone"
            strip.show(.ready)
            snapshot([view, strip], output.appendingPathComponent("\(name)-1-empty.png"))
            view.isIntro = true
            settle(0.4)
            snapshot([view, strip], output.appendingPathComponent("\(name)-0-intro.png"))
            view.isIntro = false
            let board = NSPasteboard.withUniqueName()
            board.writeObjects([samples[0] as NSURL])
            check(view.accept(board, at: CGPoint(x: 150, y: 40)), "accepts one file")
            settle(1.5)
            snapshot([view], output.appendingPathComponent("\(name)-2-one.png"))
            check(view.items.count == 1, "one item")
            board.clearContents()
            board.writeObjects(samples as [NSURL])
            check(view.accept(board, at: CGPoint(x: 20, y: 90)), "accepts more files")
            settle(1.5)
            check(view.items.count == samples.count, "same file is kept once")
            print(name, view.title)
            snapshot([view], output.appendingPathComponent("\(name)-3-many.png"))
            view.reset()
            board.clearContents()
            board.setString("粘贴之前先放在这里，换到另一个窗口再一起拖过去。", forType: .string)
            check(view.accept(board, at: CGPoint(x: 90, y: 90)), "accepts text")
            settle(0.8)
            let written = view.items[0].writer as! NSPasteboardItem
            check(written.string(forType: .string) == board.string(forType: .string), "text survives unchanged")
            snapshot([view], output.appendingPathComponent("\(name)-4-text.png"))
            strip.show(.done)
            snapshot([strip], output.appendingPathComponent("\(name)-5-sent.png"))
            strip.phone = "一台名字特别特别长的手机 Nano’s iPhone 17 Pro Max 1TB"
            strip.show(.ready)
            check(strip.bounds.insetBy(dx: 8, dy: 0).contains(strip.contentFrame), "long phone name fits the strip")
            view.reset()
            let crowd = FileManager.default.temporaryDirectory.appendingPathComponent("pocket-crowd-" + UUID().uuidString)
            try! FileManager.default.createDirectory(at: crowd, withIntermediateDirectories: true)
            let names = [String(repeating: "返利核对明细表", count: 11) + ".xlsx", String(repeating: "W", count: 250) + ".png"]
                + (0..<58).map { "文件 \($0).txt" }
            let files = names.map { crowd.appendingPathComponent($0) }
            for file in files { try! Data("x".utf8).write(to: file) }
            board.clearContents()
            board.writeObjects(files as [NSURL])
            check(view.accept(board, at: CGPoint(x: 90, y: 90)), "accepts dozens of files")
            view.setExpanded(true)
            panel.setContentSize(view.preferredSize)
            view.layout(center: view.preferredSize.width / 2, top: 0, size: view.preferredSize)
            settle(1)
            check(view.items.count == 60 && view.preferredSize == NSSize(width: 280, height: 370), "dozens of files scroll")
            snapshot([view, strip], output.appendingPathComponent("\(name)-6-worst.png"))
            view.reset()
            try! FileManager.default.removeItem(at: crowd)
            board.releaseGlobally()
            panel.orderOut(nil)
        }
        let folder = samples[0].deletingLastPathComponent().appendingPathComponent("moved")
        try! FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let before = folder.appendingPathComponent("a.txt"), after = folder.appendingPathComponent("b.txt")
        try! Data("x".utf8).write(to: before)
        let item = PocketItem(file: before)
        try! FileManager.default.moveItem(at: before, to: after)
        check(item.fileURL?.lastPathComponent == "b.txt", "follows a renamed file")
        try! FileManager.default.removeItem(at: after)
        check(item.writer == nil, "notices a deleted file")
    }
}

let args = CommandLine.arguments
if args.count == 3, args[1] == "--ui" {
    try SelfTest.run(output: URL(fileURLWithPath: args[2], isDirectory: true))
} else if args.count == 1 {
    try SelfTest.run(output: nil)
} else {
    print("Usage: pocket-test.sh [--ui screenshot-directory]")
    exit(2)
}
