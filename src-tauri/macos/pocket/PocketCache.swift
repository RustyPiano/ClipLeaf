import AppKit
import ImageIO
import UniformTypeIdentifiers

struct PocketCache {
    static var current: PocketCache?
    let root: URL
    var copyFrom: [URL] = []
    let work = DispatchQueue(label: "app.clipleaf.pocket", qos: .userInitiated)
    private var pocket: URL { root.appendingPathComponent("pocket", isDirectory: true) }

    private static func inside(_ url: URL, _ folder: URL) -> Bool {
        url.standardizedFileURL.path.hasPrefix(folder.standardizedFileURL.path + "/")
            || url.resolvingSymlinksInPath().path.hasPrefix(folder.resolvingSymlinksInPath().path + "/")
    }

    func contains(_ url: URL) -> Bool { Self.inside(url, root) }

    func isTemporary(_ url: URL) -> Bool {
        contains(url) || copyFrom.contains { Self.inside(url, $0) }
            || (url.path.contains("/Library/Containers/") && url.path.contains("/Data/tmp/"))
    }

    func markTaken(_ url: URL) {
        let folder = url.deletingLastPathComponent()
        let items = pocket.appendingPathComponent("items").resolvingSymlinksInPath().path
        guard folder.deletingLastPathComponent().resolvingSymlinksInPath().path == items else { return }
        if !FileManager.default.createFile(atPath: folder.appendingPathComponent(".taken").path, contents: nil) {
            PocketLog.write("keep dragged file failed")
        }
    }

    func discard(_ folder: URL) {
        work.async {
            guard FileManager.default.fileExists(atPath: folder.path),
                  !FileManager.default.fileExists(atPath: folder.appendingPathComponent(".taken").path) else { return }
            do {
                try FileManager.default.removeItem(at: folder)
            } catch {
                DispatchQueue.main.async { PocketLog.write("item cleanup failed") }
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
        do {
            try FileManager.default.copyItem(at: url, to: dest)
        } catch {
            try FileManager.default.removeItem(at: dest.deletingLastPathComponent())
            throw error
        }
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

    private static let pictures: [UTType] = [.png, .jpeg, .heic, .webP, .tiff]

    private static func png(_ bytes: Data) throws -> Data {
        guard let source = CGImageSourceCreateWithData(bytes as CFData, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? Int, let height = info[kCGImagePropertyPixelHeight] as? Int,
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceThumbnailMaxPixelSize: max(width, height),
              ] as [CFString: Any] as CFDictionary),
              let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileReadCorruptFile)
        }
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
                   pictures.contains(where: type.conforms(to:)) {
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
