import XCTest
@testable import LoftKit

/// Which agents' Fresh context setting reads "Compact context before a run" on the iPhone and the Mac (#1253).
final class CompactBeforeRunTests: XCTestCase {
    private func agent(_ role: String?, applies: Bool?) -> Agent {
        var a = Agent(id: "a", name: "Pip", status: "idle")
        a.role = role
        a.freshContext = "above_80k"
        a.freshContextApplies = applies
        return a
    }

    func testACoordinatingLeadCompacts() {
        XCTAssertTrue(agent("lead", applies: false).compactsBeforeRun)
        XCTAssertTrue(Agent.leadCompactHint.contains("compacts its context instead of clearing it"))
    }

    func testOthersKeepTheFreshContextField() {
        XCTAssertFalse(agent("lead", applies: true).compactsBeforeRun, "a Lead with no Dev on its team")
        XCTAssertFalse(agent("lead", applies: nil).compactsBeforeRun, "an older server")
        XCTAssertFalse(agent("dev", applies: true).compactsBeforeRun)
        XCTAssertFalse(agent("code_reviewer", applies: true).compactsBeforeRun)
        XCTAssertFalse(agent("dev", applies: false).compactsBeforeRun, "only a Lead compacts")
    }

    /// Codex compacts on its own: a coordinating Codex Lead's setting is hidden on the iPhone and the Mac (#1259).
    func testACoordinatingCodexLeadCompactsOnItsOwn() throws {
        var lead = agent("lead", applies: false)
        lead.harness = "codex"
        XCTAssertTrue(lead.compactsOnItsOwn)
        lead.harness = "claude"
        XCTAssertFalse(lead.compactsOnItsOwn)
        var builder = agent("lead", applies: true)
        builder.harness = "codex"
        XCTAssertFalse(builder.compactsOnItsOwn, "a Codex Lead that builds keeps the Fresh context field")
        let decoded = try JSONCoding.decoder.decode(Agent.self, from: Data(#"{"id":"a","name":"Pip","status":"idle","role":"lead","fresh_context_applies":false,"harness":"codex"}"#.utf8))
        XCTAssertTrue(decoded.compactsOnItsOwn)
    }

    /// The Mac's 300pt inspector cuts off a longer value next to "Compact context" (QA on #1257), so the choices stay as short as the iPhone's.
    func testTheChoicesFitTheMacInspector() {
        XCTAssertEqual(AgentDraft.freshContexts.first?.1, "Above 80k")
        XCTAssertTrue(AgentDraft.freshContexts.allSatisfy { $0.1.count <= 10 }, "\(AgentDraft.freshContexts.map(\.1))")
    }
}
