import XCTest
@testable import LoftKit

/// A Loft issue blocked by a question an agent on its Delivery's step asked the user (#862).
final class AskedIssueTests: XCTestCase {
    private func issue(_ extra: String) throws -> HBTask {
        try JSONCoding.decoder.decode(HBTask.self, from: Data("""
        {"id":"t1","title":"Store","description":"","kind":"work","status":"blocked","priority":"normal","project":"demo","agent_id":null,
         "parent_id":null,"depends_on":[],"due_at":null,"created_by":"github","note":"","summary":"","error":"Which store?",
         "created_at":"2026-12-23T08:00:00Z","updated_at":"2026-12-23T08:00:00Z","started_at":null,"completed_at":null\(extra)}
        """.utf8))
    }

    func testAnIssueSaysWhoAskedAndWhichNeedsYouItemItIs() throws {
        let t = try issue(#","asked":{"by":"dev","item":"asks:octo/demo:1:2:dev:x","status":"inbox"}"#)
        XCTAssertEqual(t.asked?.by, "dev")
        XCTAssertEqual(t.asked?.item, "asks:octo/demo:1:2:dev:x")
        XCTAssertNil(try issue("").asked, "any other blocked issue, and an older server's")
    }
}
