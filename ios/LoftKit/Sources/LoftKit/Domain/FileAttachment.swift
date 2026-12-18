import Foundation
import UniformTypeIdentifiers

/// A file attached in the chat (#1260): a text file of a type Settings allows (`upload_types`), uploaded with its
/// name and sent in the message's `files`. The chat shows its name and size only, never what's in it.
public struct AttachedFile: Hashable, Sendable {
    /// The server's name for the upload.
    public let file: String
    /// The name it had where it was picked.
    public let name: String
    /// Bytes, once the server has it (`meta.files`); nil while it's on its way.
    public let size: Int?

    public init(file: String, name: String, size: Int? = nil) {
        self.file = file
        self.name = name
        self.size = size
    }
}

public enum FileAttachment {
    /// The server's limit per file (`uploads::MAX_FILE_BYTES`).
    public static let maxBytes = 10_000_000
    /// The server's limit of files per message.
    public static let maxPerMessage = 10
    /// What the server allows when Settings doesn't say (`uploads::DEFAULT_FILE_TYPES`).
    public static let defaultTypes = ["log", "txt", "json"]

    /// The extensions Settings allows, from `GET /api/settings`'s `settings`; the defaults on an older server.
    public static func types(_ settings: JSONValue?) -> [String] {
        guard case .array(let a)? = settings?["upload_types"] else { return defaultTypes }
        return a.compactMap(\.stringValue)
    }

    /// What the file pickers accept: images, videos and files of those extensions. An extension the system has no
    /// type for opens the picker to any file (`.data`); the type check before upload refuses the others.
    public static func pickerTypes(_ extensions: [String]) -> [UTType] {
        let types = extensions.map { UTType(filenameExtension: $0) }
        return [.image, .movie] + types.compactMap { $0 } + (types.contains(nil) ? [.data] : [])
    }

    /// A picked file that goes up as an attached file, not as a photo or video: one of the allowed `types` first
    /// (`ts` is a video type to the system), then anything that isn't an image or a video.
    public static func isFile(_ url: URL, types: [String]) -> Bool {
        if types.contains(url.pathExtension.lowercased()) { return true }
        guard let t = UTType(filenameExtension: url.pathExtension) else { return true }
        return !t.conforms(to: .image) && !t.conforms(to: .movie)
    }

    /// How a picked or dropped file goes up.
    public enum Kind: Equatable, Sendable {
        case photo, video
        /// An attached file; `refusal` says why it can't go when Settings doesn't allow its type.
        case file(refusal: String?)
    }

    /// How `url` goes up when Settings allows `types`.
    public static func kind(_ url: URL, types: [String]) -> Kind {
        if isFile(url, types: types) { return .file(refusal: refusal(name: url.lastPathComponent, types: types)) }
        return UTType(filenameExtension: url.pathExtension)?.conforms(to: .movie) == true ? .video : .photo
    }

    /// Why an attached file named `name` can't go, as the server says it, or nil when its type is allowed. The pickers
    /// also offer types the system counts as text (`.csv`, `.md` for `txt`), so each is checked before it goes up.
    public static func refusal(name: String, types: [String]) -> String? {
        let ext = (name as NSString).pathExtension.lowercased()
        guard !types.contains(ext) else { return nil }
        let allowed = types.isEmpty ? "images and videos" : "images, videos and " + types.map { ".\($0)" }.joined(separator: ", ")
        return "\(ext.isEmpty ? "Files without a type" : ".\(ext) files") can't be attached. Allowed: \(allowed); Settings → General → Chat adds more types"
    }

    /// What the composer says while a refused or failed attachment holds the message back, as on the web.
    public static let removeFailed = "Remove the attachment that failed to upload"

    /// Why a file of `bytes` can't be sent, or nil when it can.
    public static func refusal(bytes: Int) -> String? {
        bytes > maxBytes ? "This file is over 10 MB." : nil
    }

    /// `812 bytes`, `4.2 KB`, `1.3 MB`, as the server tells the agent.
    public static func size(_ bytes: Int) -> String {
        switch bytes {
        case ..<1_000: "\(bytes) bytes"
        case ..<1_000_000: String(format: "%.1f KB", Double(bytes) / 1e3)
        default: String(format: "%.1f MB", Double(bytes) / 1e6)
        }
    }

    /// The meta to send a message with these files: `files`, which the API client sends as the request's `files`.
    public static func meta(_ meta: JSONValue?, files: [AttachedFile]) -> JSONValue? {
        guard !files.isEmpty else { return meta }
        var o: [String: JSONValue] = if case .object(let o)? = meta { o } else { [:] }
        o["files"] = .array(files.map { .object(["file": .string($0.file), "name": .string($0.name)]) })
        return .object(o)
    }

    /// The files in a message's meta.
    public static func files(in meta: JSONValue?) -> [AttachedFile] {
        guard case .array(let a)? = meta?["files"] else { return [] }
        return a.compactMap { f in
            guard let file = f["file"]?.stringValue else { return nil }
            return AttachedFile(file: file, name: f["name"]?.stringValue ?? file, size: f["size"]?.numberValue.map { Int($0) })
        }
    }
}

extension ChatMessage {
    /// The files sent with the message (`meta.files`).
    public var files: [AttachedFile] { FileAttachment.files(in: meta) }
}

extension PendingMessage {
    /// The files going with it.
    public var files: [AttachedFile] { FileAttachment.files(in: meta) }
}
