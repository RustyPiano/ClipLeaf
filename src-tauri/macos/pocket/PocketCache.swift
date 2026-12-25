import AppKit
import UniformTypeIdentifiers

struct PocketCache {
    static var current: PocketCache?
    let root: URL
    let work = DispatchQueue(label: "app.clipleaf.pocket", qos: .userInitiated)
    private var pocket: URL { root.appendingPathComponent("pocket", isDirectory: true) }

    func contains(_ url: URL) -> Bool {
        url.standardizedFileURL.path.hasPrefix(root.standardizedFileURL.path + "/")
            || url.resolvingSymlinksInPath().path.hasPrefix(root.resolvingSymlinksInPath().path + "/")
    }

    func clearItems() {
        let items = pocket.appendingPathComponent("items")
        guard FileManager.default.fileExists(atPath: items.path) else { return }
        do {
            try FileManager.default.removeItem(at: items)
        } catch {
            DispatchQueue.main.async { PocketLog.write("items cleanup failed") }
        }
    }

    func start() {
        let items = pocket.appendingPathComponent("items")
        if FileManager.default.fileExists(atPath: items.path) {
            let stale = pocket.appendingPathComponent("expired-" + UUID().uuidString)
            do {
                try FileManager.default.moveItem(at: items, to: stale)
            } catch {
                PocketLog.write("items cleanup failed")
            }
        }
        work.async {
            if FileManager.default.fileExists(atPath: pocket.path) {
                do {
                    for url in try FileManager.default.contentsOfDirectory(at: pocket, includingPropertiesForKeys: nil)
                        where url.lastPathComponent.hasPrefix("expired-") {
                        try FileManager.default.removeItem(at: url)
                    }
                } catch {
                    DispatchQueue.main.async { PocketLog.write("items cleanup failed") }
                }
            }
            let copied = pocket.appendingPathComponent("copied")
            guard FileManager.default.fileExists(atPath: copied.path) else { return }
            do {
                let keys: Set<URLResourceKey> = [.isDirectoryKey, .contentModificationDateKey]
                let cutoff = Date(timeIntervalSinceNow: -7 * 86400)
                for url in try FileManager.default.contentsOfDirectory(at: copied, includingPropertiesForKeys: Array(keys)) {
                    let values = try url.resourceValues(forKeys: keys)
                    if values.isDirectory == true, let date = values.contentModificationDate, date < cutoff {
                        try FileManager.default.removeItem(at: url)
                    }
                }
            } catch {
                DispatchQueue.main.async { PocketLog.write("copied cleanup failed") }
            }
        }
    }

    func directory(_ group: String) throws -> URL {
        let folder = pocket.appendingPathComponent(group).appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    func clone(_ url: URL, into group: String) throws -> URL {
        let dest = try directory(group).appendingPathComponent(url.lastPathComponent)
        guard !dest.path.hasPrefix(url.path + "/") else { throw CocoaError(.fileWriteInvalidFileName) }
        try FileManager.default.copyItem(at: url, to: dest)
        return dest
    }
}

enum PocketOutput {
    case text(String)
    case file(URL, promised: Bool)
    case data([(NSPasteboard.PasteboardType, Data)])

    init(_ item: PocketItem) throws {
        if let url = item.fileURL {
            self = .file(url, promised: item.promised)
        } else if case .data(let types, _) = item.content {
            self = .data(types)
        } else {
            throw CocoaError(.fileReadNoSuchFile)
        }
    }

    static func prepare(_ items: [PocketItem], forPhone: Bool) throws -> [Self] {
        if !forPhone, items.count > 1 {
            let texts = items.compactMap(\.plainText)
            if texts.count == items.count { return [.text(texts.joined(separator: "\n"))] }
        }
        return try items.map { item in
            if forPhone || items.count > 1, let text = item.plainText { return .text(text) }
            return try Self(item)
        }
    }

    private static func png(_ bytes: Data) throws -> Data {
        guard let bitmap = NSBitmapImageRep(data: bytes),
              let data = bitmap.representation(using: .png, properties: [:]) else { throw CocoaError(.fileReadCorruptFile) }
        return data
    }

    static func materialize(_ entries: [Self], cache: PocketCache, forPhone: Bool, english: Bool) throws -> [Self] {
        let group = forPhone ? "items" : "copied"
        return try entries.map { entry in
            switch entry {
            case .text(let value):
                if forPhone || entries.count == 1 { return entry }
                let url = try cache.directory(group).appendingPathComponent(english ? "Text.txt" : "文字.txt")
                try value.write(to: url, atomically: true, encoding: .utf8)
                return .file(url, promised: false)
            case .data(let types):
                if !forPhone && entries.count == 1 { return entry }
                guard let bytes = types.first(where: { $0.0 == .png || $0.0 == .tiff }) else {
                    throw CocoaError(.fileReadCorruptFile)
                }
                let url = try cache.directory(group).appendingPathComponent(english ? "Image.png" : "图片.png")
                try png(bytes.1).write(to: url)
                return .file(url, promised: false)
            case .file(let url, let promised):
                if forPhone { return entry }
                if entries.count == 1, promised, let type = try url.resourceValues(forKeys: [.contentTypeKey]).contentType,
                   type.conforms(to: .image) {
                    return .data([(.png, try png(Data(contentsOf: url)))])
                }
                if cache.contains(url) { return .file(try cache.clone(url, into: group), promised: false) }
                let handle = try FileHandle(forReadingFrom: url)
                try handle.close()
                return entry
            }
        }
    }

    static func write(_ entries: [Self], to board: NSPasteboard) -> Bool {
        guard !entries.isEmpty else { return false }
        var writers: [NSPasteboardWriting] = []
        var files: [String] = []
        for entry in entries {
            switch entry {
            case .text(let text): writers.append(text as NSString)
            case .file(let url, _):
                writers.append(url as NSURL)
                files.append(url.standardizedFileURL.path)
            case .data(let types):
                let item = NSPasteboardItem()
                for (type, data) in types where !item.setData(data, forType: type) { return false }
                writers.append(item)
            }
        }
        board.clearContents()
        guard board.writeObjects(writers) else { return false }
        if files.isEmpty { return true }
        let actual = board.pasteboardItems?.compactMap { item in
            item.string(forType: .fileURL).flatMap { URL(string: $0)?.standardizedFileURL.path }
        }
        return actual == files
    }
}
