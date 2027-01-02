import AppKit
import QuickLookThumbnailing

final class PocketItem {
    enum Content {
        case file(URL, bookmark: Data?)
        case data([(NSPasteboard.PasteboardType, Data)], isLink: Bool)
        case receiving
    }

    var content: Content
    private var original: URL?
    var promised = false
    var photo = false
    var movable = true
    var fromPhone = false
    private var folder: URL?
    var name: String
    var image: NSImage
    var isPaper: Bool
    let card = CALayer()
    let nameLayer = CATextLayer()

    init(content: Content, name: String, image: NSImage, isPaper: Bool) {
        self.content = content
        self.name = name
        self.image = image
        self.isPaper = isPaper
    }

    deinit {
        if let folder { PocketCache.current?.discard(folder) }
    }

    convenience init(file url: URL) {
        let icon = NSWorkspace.shared.icon(forFile: url.path)
        icon.size = NSSize(width: 96, height: 96)
        self.init(content: .file(url, bookmark: try? url.bookmarkData()),
                  name: FileManager.default.displayName(atPath: url.path), image: icon, isPaper: false)
        original = url
    }

    var fileURL: URL? {
        guard case .file(let url, let bookmark) = content else { return nil }
        if FileManager.default.fileExists(atPath: url.path) { return url }
        var stale = false
        guard let bookmark, let moved = try? URL(resolvingBookmarkData: bookmark, options: [.withoutUI, .withoutMounting],
                                                bookmarkDataIsStale: &stale),
              FileManager.default.fileExists(atPath: moved.path), !moved.path.contains("/.Trash/") else { return nil }
        return moved
    }

    var isFolder: Bool {
        guard let url = fileURL ?? original else { return false }
        return (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true
    }

    var isDirectory: Bool {
        guard case .file(let url, _) = content else { return false }
        let values = try? url.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey])
        return values?.isDirectory == true && values?.isPackage != true
    }

    var isReceiving: Bool { if case .receiving = content { return true } else { return false } }
    var isFile: Bool { if case .file = content { return true } else { return false } }

    var writer: NSPasteboardWriting? {
        switch content {
        case .file: return fileURL.map { $0 as NSURL }
        case .data(let types, _):
            let item = NSPasteboardItem()
            for (type, data) in types where !item.setData(data, forType: type) { return nil }
            return item
        case .receiving: return nil
        }
    }

    var plainText: String? {
        guard case .data(let types, _) = content else { return nil }
        return types.first { $0.0 == .string }.flatMap { String(data: $0.1, encoding: .utf8) }
            ?? types.first { $0.0 == .URL }.flatMap { String(data: $0.1, encoding: .utf8) }
    }

    func isSame(as other: PocketItem) -> Bool {
        guard let a = original, let b = other.original else { return false }
        return a.standardizedFileURL == b.standardizedFileURL
    }

    func loadThumbnail(_ done: @escaping () -> Void) {
        guard case .file(let url, _) = content, !isDirectory else { return }
        let request = QLThumbnailGenerator.Request(fileAt: url, size: CGSize(width: 104, height: 104),
                                                   scale: 2, representationTypes: .thumbnail)
        QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { [weak self] result, _ in
            guard let result else { return }
            DispatchQueue.main.async {
                self?.image = result.nsImage
                self?.isPaper = true
                done()
            }
        }
    }

    static func paper(_ text: String, symbol: String?) -> NSImage {
        let size = NSSize(width: 80, height: 98)
        return NSImage(size: size, flipped: true) { rect in
            let theme = PocketTheme.current
            theme.sheet.setFill()
            rect.fill()
            var top: CGFloat = 9
            if let symbol, let icon = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?
                .withSymbolConfiguration(.init(pointSize: 13, weight: .medium).applying(.init(paletteColors: [theme.muted]))) {
                icon.draw(in: NSRect(x: 9, y: top, width: icon.size.width, height: icon.size.height))
                top += icon.size.height + 5
            }
            let style = NSMutableParagraphStyle()
            style.lineBreakMode = .byCharWrapping
            style.lineSpacing = 1.5
            (text as NSString).draw(with: NSRect(x: 9, y: top, width: 62, height: 98 - top - 9),
                                    options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine],
                                    attributes: [.font: NSFont.systemFont(ofSize: 8.5), .foregroundColor: theme.foreground,
                                                 .paragraphStyle: style])
            return true
        }
    }

    static func read(_ pasteboard: NSPasteboard, received: @escaping (PocketItem, URL?) -> Void) -> [PocketItem] {
        let items = pasteboard.pasteboardItems ?? []
        let files = items.compactMap { item -> PocketItem? in
            guard let text = item.string(forType: .fileURL), let url = URL(string: text)?.standardizedFileURL.absoluteURL else { return nil }
            guard url.isFileURL else { return nil }
            return collect((url as NSURL).filePathURL ?? url, received: received)
        }
        if !files.isEmpty { return files }

        let hasLink = items.contains { $0.types.contains(.URL) }
        let receivers = (pasteboard.readObjects(forClasses: [NSFilePromiseReceiver.self]) as? [NSFilePromiseReceiver] ?? [])
            .filter { receiver in !(hasLink && receiver.fileTypes.allSatisfy { $0.contains("internet-location") || $0 == "webloc" }) }
        if !receivers.isEmpty { return receivers.map { receive($0, received) } }

        return items.compactMap { item in
            let types = item.types.filter { !$0.rawValue.hasPrefix("dyn.") && !$0.rawValue.contains("promise") }
            let data = types.compactMap { type in item.data(forType: type).map { (type, $0) } }
            guard !data.isEmpty else { return nil }
            if let link = item.string(forType: .URL) {
                let host = URL(string: link)?.host ?? link
                return PocketItem(content: .data(data, isLink: true), name: host, image: paper(link, symbol: "link"), isPaper: true)
            }
            if let text = item.string(forType: .string) {
                let line = text.trimmingCharacters(in: .whitespacesAndNewlines)
                return PocketItem(content: .data(data, isLink: false), name: String(line.prefix(60)).replacingOccurrences(of: "\n", with: " "),
                                 image: paper(String(line.prefix(400)), symbol: nil), isPaper: true)
            }
            if let raw = item.data(forType: .png) ?? item.data(forType: .tiff), let image = NSImage(data: raw) {
                return PocketItem(content: .data(data, isLink: false), name: localized("图片", "Image"), image: image, isPaper: true)
            }
            return nil
        }
    }

    private static let queue = OperationQueue()

    private static func pending() -> PocketItem {
        PocketItem(content: .receiving, name: localized("正在接收", "Receiving"), image: paper("", symbol: "arrow.down"), isPaper: true)
    }

    static func collect(_ url: URL, received: @escaping (PocketItem, URL?) -> Void) -> PocketItem {
        guard let cache = PocketCache.current, cache.isTemporary(url) else { return PocketItem(file: url) }
        let item = pending()
        item.original = url
        item.promised = true
        cache.work.async {
            let copy = try? cache.clone(url, into: "items")
            DispatchQueue.main.async {
                item.folder = copy?.deletingLastPathComponent()
                received(item, copy)
            }
        }
        return item
    }

    private static func receive(_ receiver: NSFilePromiseReceiver, _ received: @escaping (PocketItem, URL?) -> Void) -> PocketItem {
        let item = pending()
        item.promised = true
        guard let folder = try? PocketCache.current?.directory("items") else {
            DispatchQueue.main.async { received(item, nil) }
            return item
        }
        item.folder = folder
        receiver.receivePromisedFiles(atDestination: folder, options: [:], operationQueue: queue) { url, error in
            DispatchQueue.main.async { received(item, error == nil ? url : nil) }
        }
        return item
    }

    func complete(_ url: URL) {
        let file = PocketItem(file: url)
        content = file.content
        name = file.name
        image = file.image
        isPaper = false
    }
}
