import UniformTypeIdentifiers
import XCTest
@testable import LoftKit

/// Attached files in the chat (#1260): what the pickers accept, `meta.files` and what goes up with the send.
final class FileAttachmentTests: XCTestCase {
    func testDecodesTheFilesFromTheServer() throws {
        let json = #"{"id":9,"agent_id":"dev","run_id":null,"role":"user","kind":"text","content":"","meta":{"client_id":"c","files":[{"file":"0b1c.log","name":"build.log","size":48213},{"file":"9f2e.json","name":"config.json","size":812}]},"created_at":"2026-12-18T12:01:00+00:00"}"#
        let m = try JSONCoding.decoder.decode(ChatMessage.self, from: Data(json.utf8))
        XCTAssertEqual(m.files, [AttachedFile(file: "0b1c.log", name: "build.log", size: 48213),
                                 AttachedFile(file: "9f2e.json", name: "config.json", size: 812)])
        XCTAssertEqual(m.files.map { FileAttachment.size($0.size ?? 0) }, ["48.2 KB", "812 bytes"])
    }

    func testAMessageWithoutFilesHasNone() {
        let m = ChatMessage(id: 1, agentId: "dev", runId: nil, role: "user", kind: "text", content: "hi",
                            meta: ["images": .array(["a.jpg"])], createdAt: .now)
        XCTAssertEqual(m.files, [])
        XCTAssertEqual(FileAttachment.files(in: ["files": .array([["name": "no upload"]])]), [], "a file without its upload is skipped")
    }

    func testTheFilesGoInTheMetaNextToTheRest() {
        let meta = FileAttachment.meta(["task_id": "t1"], files: [AttachedFile(file: "0b1c.log", name: "build.log")])
        XCTAssertEqual(meta?["task_id"], "t1")
        XCTAssertEqual(meta?["files"], .array([["file": "0b1c.log", "name": "build.log"]]))
        XCTAssertNil(FileAttachment.meta(nil, files: []), "no files, no meta")
    }

    func testThePickerTakesImagesVideosAndTheAllowedTypes() {
        let types = FileAttachment.pickerTypes(FileAttachment.types(["upload_types": .array(["log", "csv"])]))
        XCTAssertEqual(types.prefix(2), [.image, .movie])
        XCTAssertEqual(types.dropFirst(2).map(\.preferredFilenameExtension), ["log", "csv"])
        XCTAssertEqual(FileAttachment.types(["comment_approval_default": "ask"]), ["log", "txt", "json"], "an older server: the defaults")
        XCTAssertEqual(FileAttachment.types(nil), ["log", "txt", "json"])
        XCTAssertEqual(FileAttachment.types(["upload_types": .array([])]), [], "Settings allows none")
    }

    func testOnlyTextFilesGoUpAsFiles() {
        let types = FileAttachment.defaultTypes
        XCTAssertTrue(FileAttachment.isFile(URL(fileURLWithPath: "/t/build.log"), types: types))
        XCTAssertTrue(FileAttachment.isFile(URL(fileURLWithPath: "/t/config.json"), types: types))
        XCTAssertFalse(FileAttachment.isFile(URL(fileURLWithPath: "/t/shot.PNG"), types: types))
        XCTAssertFalse(FileAttachment.isFile(URL(fileURLWithPath: "/t/clip.mov"), types: types))
    }

    /// `ts` is a video type to the system (MPEG-2 transport stream): allowed in Settings, it still goes up as a file.
    func testAnAllowedTypeGoesUpAsAFileEvenWhenTheSystemCallsItAVideo() {
        let clip = URL(fileURLWithPath: "/t/index.TS")
        XCTAssertTrue(UTType(filenameExtension: "ts")?.conforms(to: .movie) == true, "the system's view")
        XCTAssertTrue(FileAttachment.isFile(clip, types: ["log", "ts"]))
        XCTAssertFalse(FileAttachment.isFile(clip, types: ["log"]), "not allowed: a video, as before")
    }

    /// The pickers offer `.csv` and `.md` as plain text when only `txt` is allowed: they're refused before upload.
    func testAFileOfATypeSettingsDoesntAllowIsRefusedBeforeUpload() {
        XCTAssertNil(FileAttachment.refusal(name: "notes.TXT", types: ["txt"]))
        XCTAssertEqual(FileAttachment.refusal(name: "report.csv", types: ["txt"]),
                       ".csv files can't be attached. Allowed: images, videos and .txt; Settings → General → Chat adds more types")
        XCTAssertEqual(FileAttachment.refusal(name: "README.md", types: ["log", "txt"]),
                       ".md files can't be attached. Allowed: images, videos and .log, .txt; Settings → General → Chat adds more types")
        XCTAssertEqual(FileAttachment.refusal(name: "Makefile", types: []),
                       "Files without a type can't be attached. Allowed: images and videos; Settings → General → Chat adds more types")
    }

    func testAFileOver10MBIsRefused() {
        XCTAssertNil(FileAttachment.refusal(bytes: 10_000_000))
        XCTAssertEqual(FileAttachment.refusal(bytes: 10_000_001), "This file is over 10 MB.")
        XCTAssertEqual(FileAttachment.size(1_300_000), "1.3 MB")
    }

    func testTheServersTooBigAnswerIsShown() {
        XCTAssertEqual(APIError.server(status: 413, message: "file is over 10 MB").title, "file is over 10 MB")
    }

    func testAPickedFileGoesAsAPhotoVideoOrFileByTheAllowedTypes() {
        func kind(_ name: String, _ types: [String]) -> FileAttachment.Kind { FileAttachment.kind(URL(fileURLWithPath: "/tmp/" + name), types: types) }
        XCTAssertEqual(kind("shot.png", ["txt"]), .photo)
        XCTAssertEqual(kind("clip.mov", ["txt"]), .video)
        XCTAssertEqual(kind("notes.txt", ["txt"]), .file(refusal: nil))
        XCTAssertEqual(kind("report.csv", ["txt"]), .file(refusal: FileAttachment.refusal(name: "report.csv", types: ["txt"])))
        XCTAssertEqual(kind("build.ts", ["txt", "ts"]), .file(refusal: nil), "an allowed .ts is a file, though the system calls it a video")
    }

    /// The composers sort every pick and drop through the store, which reads the allowed types each time (#1263): a
    /// type Settings adds while a chat is open attaches, and an allowed `.ts` no longer goes as a video.
    @MainActor func testPicksAreSortedByTheTypesSettingsAllowsNow() async throws {
        let api = FixtureAPI()
        let store = LoftStore(api: api, cache: SnapshotStore(url: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)))
        let urls = ["report.csv", "build.ts"].map { URL(fileURLWithPath: "/tmp/" + $0) }
        let before = await store.sortPicked(urls).map(\.kind)
        XCTAssertEqual(before, [.file(refusal: FileAttachment.refusal(name: "report.csv", types: FileAttachment.defaultTypes)), .video])
        let pickerBefore = await store.filePickerTypes()
        XCTAssertFalse(pickerBefore.contains(UTType(filenameExtension: "csv")!))
        _ = try await api.putServerSettings(["upload_types": .array(["log", "txt", "json", "csv", "ts"])])
        let after = await store.sortPicked(urls).map(\.kind)
        XCTAssertEqual(after, [.file(refusal: nil), .file(refusal: nil)])
        let pickerAfter = await store.filePickerTypes()
        XCTAssertTrue(pickerAfter.contains(UTType(filenameExtension: "csv")!))
    }
}
