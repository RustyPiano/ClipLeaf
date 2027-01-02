import AppKit

func localized(_ chinese: String, _ english: String) -> String {
    PocketBridge.english ? english : chinese
}

func counted(_ count: Int, _ noun: String) -> String {
    "\(count) \(noun)" + (count == 1 ? "" : "s")
}

func phoneName(_ name: String) -> String {
    name == "手机" || name == "Phone" ? localized("手机", "Phone") : name
}

enum PocketLog {
    static func write(_ status: String) {
        PocketBridge.emit(["type": "log", "status": status])
    }
}

enum PocketBridge {
    struct Config: Decodable {
        let enabled: Bool
        let introduced: Bool
        let theme: String
        let locale: String
        let phone: String?
        let cacheDir: String
        let copyFrom: [String]
    }

    struct Arrival: Decodable {
        struct File: Decodable {
            let path: String
            let image: Bool
        }
        let files: [File]
        let phone: String
    }

    struct Progress: Decodable {
        let id: String
        let percent: Int
    }

    struct Finished: Decodable {
        let id: String
        let error: String?
    }

    static var callback: (@convention(c) (UnsafePointer<CChar>) -> Void)?
    static var pocket: Pocket?
    static var english = false

    static func emit(_ event: [String: Any]) {
        guard let callback, let data = try? JSONSerialization.data(withJSONObject: event) else { return }
        String(decoding: data, as: UTF8.self).withCString(callback)
    }

    static func decode<T: Decodable>(_ json: UnsafePointer<CChar>) -> T? {
        do {
            return try JSONDecoder().decode(T.self, from: Data(bytes: json, count: strlen(json)))
        } catch {
            PocketLog.write("invalid event")
            return nil
        }
    }
}

@_cdecl("pocket_start")
public func pocketStart(_ json: UnsafePointer<CChar>, _ callback: @escaping @convention(c) (UnsafePointer<CChar>) -> Void) {
    PocketBridge.callback = callback
    guard let config: PocketBridge.Config = PocketBridge.decode(json), config.cacheDir.hasPrefix("/") else { return }
    let cache = PocketCache(root: URL(fileURLWithPath: config.cacheDir, isDirectory: true))
    PocketCache.current = cache
    pocketUpdate(json)
}

@_cdecl("pocket_update")
public func pocketUpdate(_ json: UnsafePointer<CChar>) {
    guard PocketCache.current != nil, let config: PocketBridge.Config = PocketBridge.decode(json) else { return }
    PocketCache.current?.copyFrom = config.copyFrom.map { URL(fileURLWithPath: $0, isDirectory: true) }
    PocketTheme.choice = config.theme
    PocketBridge.english = config.locale == "en"
    guard config.enabled else {
        PocketBridge.pocket?.stop()
        PocketBridge.pocket = nil
        return
    }
    if PocketBridge.pocket == nil {
        PocketBridge.pocket = Pocket()
        PocketBridge.pocket?.watcher.start()
    }
    if config.introduced { PocketBridge.pocket?.introduced = true }
    PocketBridge.pocket?.update(phone: config.phone)
}

@_cdecl("pocket_recover")
public func pocketRecover() { PocketBridge.pocket?.recover() }

@_cdecl("pocket_receive")
public func pocketReceive(_ json: UnsafePointer<CChar>) {
    guard let pocket = PocketBridge.pocket, let arrival: PocketBridge.Arrival = PocketBridge.decode(json) else { return }
    let items = arrival.files.map { file in
        let item = PocketItem.collect(URL(fileURLWithPath: file.path)) { [weak pocket] item, url in
            pocket?.view.received(item, url)
        }
        item.photo = file.image
        if !item.isReceiving { item.movable = false }
        return item
    }
    pocket.receiveFromPhone(items, phone: arrival.phone)
}

@_cdecl("pocket_copy")
public func pocketCopy() -> Bool { PocketBridge.pocket?.copy(to: .general) ?? false }

@_cdecl("pocket_copy_failed")
public func pocketCopyFailed() { PocketBridge.pocket?.copyFailed() }

@_cdecl("pocket_send_progress")
public func pocketSendProgress(_ json: UnsafePointer<CChar>) {
    guard let event: PocketBridge.Progress = PocketBridge.decode(json) else { return }
    PocketBridge.pocket?.strip.progress(event.id, event.percent)
}

@_cdecl("pocket_send_finished")
public func pocketSendFinished(_ json: UnsafePointer<CChar>) {
    guard let event: PocketBridge.Finished = PocketBridge.decode(json) else { return }
    PocketBridge.pocket?.strip.finish(event.id, event.error == nil ? .done : .failed)
}

@_cdecl("pocket_stop")
public func pocketStop() {
    PocketBridge.pocket?.stop()
    PocketBridge.pocket = nil
    PocketBridge.callback = nil
    PocketCache.current?.work.sync {}
    PocketCache.current = nil
}
