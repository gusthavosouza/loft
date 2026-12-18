import XCTest
@testable import LoftKit

/// The "Sent to …" note under an @-mention links each name to that agent's chat (#1267), so it needs the ids too.
final class MentionedAgentsTests: XCTestCase {
    private func msg(_ meta: JSONValue?) -> ChatMessage {
        ChatMessage(id: 1, agentId: "orch", runId: nil, role: "user", kind: "text", content: "@QA Agent hi", meta: meta, createdAt: .now)
    }

    func testIdsAndNamesInOrder() {
        let m = msg(["mentions": .array([["id": "qa", "name": "QA Agent"], ["id": "be", "name": "Backend Agent"]])])
        XCTAssertEqual(m.mentionedAgents.map(\.id), ["qa", "be"])
        XCTAssertEqual(m.mentionedAgents.map(\.name), ["QA Agent", "Backend Agent"])
        XCTAssertEqual(m.mentionedNames, ["QA Agent", "Backend Agent"])
    }

    func testANameWithoutAnIdStaysAndOneWithoutANameIsDropped() {
        let m = msg(["mentions": .array([["name": "Old Agent"], ["id": "x"]])])
        XCTAssertEqual(m.mentionedAgents.map(\.id), [""])
        XCTAssertEqual(m.mentionedAgents.map(\.name), ["Old Agent"])
    }

    func testNoMentions() {
        XCTAssertTrue(msg(nil).mentionedAgents.isEmpty)
        XCTAssertTrue(msg(["client_id": "c"]).mentionedAgents.isEmpty)
    }
}
