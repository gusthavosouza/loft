import XCTest
@testable import LoftKit

/// #1310: on a lossy link the app stays usable and chats stay fresh, like the web.
@MainActor
final class FlakyNetworkTests: XCTestCase {
    private func makeStore(_ api: FixtureAPI) -> LoftStore {
        let store = LoftStore(api: api, cache: SnapshotStore(url: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)))
        store.refreshRetryBackoff = Backoff(base: 0.1, cap: 0.1)
        store.offlineAfter = .milliseconds(800)
        store.probeGrace = .milliseconds(500)
        return store
    }

    private func wait(_ what: String, timeout: Double = 8, _ ok: () -> Bool) async throws {
        let end = Date().addingTimeInterval(timeout)
        while !ok() && Date() < end { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(ok(), what)
    }

    private func has(_ store: LoftStore, _ text: String) -> Bool {
        store.conversation("orch").contains { $0.content == text }
    }

    func testTheOpenChatReloadsWhenTheStreamConnectsAgain() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.activate()
        try await wait("connected") { store.connection == .connected }
        store.showChat("orch")

        api.sayQuietly("Sent while the stream was down", in: "orch")
        api.dropStream()
        try await wait("the drop is seen") { store.connection != .connected }
        XCTAssertEqual(store.connection, .connecting, "one dropped stream shows connecting, not Retry")
        XCTAssertTrue(store.canWrite, "and writes still go out")
        try await wait("back") { store.connection == .connected }
        try await wait("the chat caught up") { has(store, "Sent while the stream was down") }
    }

    func testAChatOffScreenIsNotReloaded() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.activate()
        try await wait("connected") { store.connection == .connected }
        store.showChat("orch")
        store.hideChat("orch")
        api.sayQuietly("Nobody is looking", in: "orch")
        try await store.refresh()
        XCTAssertFalse(has(store, "Nobody is looking"))
    }

    func testTheBackgroundIsNotLiveAndTheChatCatchesUpInTheForeground() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.activate()
        try await wait("connected") { store.connection == .connected }
        store.showChat("orch")

        store.deactivate()
        XCTAssertEqual(store.connection, .connecting, "not left as connected while away")
        XCTAssertFalse(store.isLive)
        api.sayQuietly("Sent while you were away", in: "orch")
        store.activate()
        try await wait("live again") { store.connection == .connected }
        try await wait("the chat caught up") { has(store, "Sent while you were away") }
    }

    func testPollingReloadsTheChatAndAllowsWrites() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.activate()
        try await wait("connected") { store.connection == .connected }
        store.showChat("orch")

        api.streamFails = true
        api.sayQuietly("Sent while only requests work", in: "orch")
        api.dropStream()
        try await wait("polling", timeout: 10) { store.connection == .polling }
        XCTAssertTrue(store.canWrite)
        try await wait("the chat caught up") { has(store, "Sent while only requests work") }
    }

    func testAFailedSnapshotKeepsTheStreamAndTriesAgain() async throws {
        let api = FixtureAPI()
        api.infoFailures = 1
        let store = makeStore(api)
        store.activate()
        try await wait("connected on the open stream") { store.connection == .connected }
        XCTAssertNil(store.lastSync, "the first snapshot failed")
        try await wait("the snapshot was retried") { store.lastSync != nil }
        XCTAssertEqual(store.connection, .connected)
        XCTAssertEqual(api.streamsOpened, 1, "the stream was kept")
        XCTAssertFalse(store.agents.isEmpty)
    }

    func testRetryShowsOnlyAfterTheGrace() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamFails = true
        api.infoFailures = 100
        api.dropStream()
        try await wait("the drop is seen") { store.connection != .connected }
        XCTAssertEqual(store.connection, .connecting, "no Retry on the first failure")
        XCTAssertTrue(store.canWrite)
        try await wait("really out of reach", timeout: 10) { store.connection.isReconnecting }
        XCTAssertFalse(store.canWrite, "Offline once Loft can't be reached")
        XCTAssertEqual(LoftStore.failuresBeforeOffline, 2)
        XCTAssertEqual(LoftStore(api: nil).offlineAfter, .seconds(5))
    }

    /// QA: two refused attempts come under a second apart; a short outage still mustn't flash Retry.
    func testAShortOutageWithQuickFailuresNeverShowsRetry() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.offlineAfter = .seconds(4)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamFails = true
        api.infoFailures = 100
        let before = api.streamAttempts
        api.dropStream()
        let end = Date().addingTimeInterval(8)
        while api.streamAttempts < before + 2 && Date() < end {
            XCTAssertFalse(store.connection.isReconnecting, "no Retry inside the outage")
            XCTAssertTrue(store.canWrite)
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertGreaterThanOrEqual(api.streamAttempts, before + 2, "three failures in a row, all quick")
        XCTAssertEqual(store.connection, .connecting)

        api.streamFails = false
        api.infoFailures = 0
        try await wait("back", timeout: 10) { store.connection == .connected || store.connection.isReconnecting }
        XCTAssertEqual(store.connection, .connected, "Loft came back before the grace ran out")
    }

    func testNothingLoadedYetIsNotWritable() {
        let store = makeStore(FixtureAPI())
        XCTAssertEqual(store.connection, .connecting)
        XCTAssertFalse(store.canWrite, "Loft hasn't answered once yet")
    }

    /// Design review: Connecting… shows only once it has lasted a moment, so a quick return to the app shows nothing.
    func testAQuickReconnectNeverShowsConnecting() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.connectingGrace = .milliseconds(300)
        store.activate()
        try await wait("connected") { store.connection == .connected }
        XCTAssertFalse(store.connectingIsSlow, "the fixture opens at once")

        store.deactivate()
        try await Task.sleep(for: .milliseconds(500))
        XCTAssertFalse(store.connectingIsSlow, "not shown in the background, where iOS takes its snapshot")
        store.activate()
        XCTAssertFalse(store.connectingIsSlow, "the grace counts from the return, not from leaving")
        try await wait("connected") { store.connection == .connected }
        XCTAssertFalse(store.connectingIsSlow)
    }

    func testALongConnectingWaitShows() async throws {
        let api = FixtureAPI()
        api.streamFails = true
        api.infoFailures = 100
        let store = makeStore(api)
        store.connectingGrace = .milliseconds(200)
        store.activate()
        XCTAssertFalse(store.connectingIsSlow)
        try await wait("shown after the grace", timeout: 2) { store.connectingIsSlow }
        XCTAssertEqual(store.connection, .connecting)
    }

    /// Review: the disk cache sets lastSync, but a cold launch with Loft unreachable isn't writable.
    func testACachedLaunchWithLoftUnreachableIsNotWritable() async throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let first = LoftStore(api: FixtureAPI(), cache: SnapshotStore(url: url))
        try await first.refresh()
        first.deactivate()

        let api = FixtureAPI()
        api.streamFails = true
        api.infoFailures = 100
        let store = LoftStore(api: api, cache: SnapshotStore(url: url))
        XCTAssertNotNil(store.lastSync, "launched from the cache")
        XCTAssertEqual(store.connection, .connecting)
        XCTAssertFalse(store.canWrite, "Loft hasn't answered in this session")
        store.activate()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertEqual(store.connection, .connecting, "the first failed attempt, inside the grace")
        XCTAssertFalse(store.canWrite)
    }

    /// Review: leaving the app and coming back while Loft is out of reach keeps Retry.
    func testBackgroundAndForegroundKeepRetry() async throws {
        let api = FixtureAPI()
        api.streamFails = true
        api.infoFailures = 100
        let store = makeStore(api)
        store.activate()
        try await wait("out of reach", timeout: 10) { store.connection.isReconnecting }

        store.deactivate()
        XCTAssertTrue(store.connection.isReconnecting, "the background doesn't hide Retry")
        XCTAssertFalse(store.canWrite)
        store.activate()
        let end = Date().addingTimeInterval(2)
        while Date() < end {
            XCTAssertTrue(store.connection.isReconnecting, "a failed attempt after coming back keeps Retry")
            XCTAssertFalse(store.canWrite)
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    /// QA: a stream that won't open while plain requests work (slowly) goes to polling, with no Retry on the way.
    func testASlowStreamWithWorkingRequestsNeverShowsRetry() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.probeGrace = .seconds(2)
        store.streamOpenTimeout = .milliseconds(300)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamHangs = true
        api.requestDelay = .milliseconds(700)
        api.dropStream()
        let end = Date().addingTimeInterval(8)
        while store.connection != .polling && Date() < end {
            XCTAssertFalse(store.connection.isReconnecting, "plain requests work: no Retry")
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertEqual(store.connection, .polling)
        XCTAssertTrue(store.canWrite)
    }

    /// Review: Retry shows when the plain request is slow, and the request still counts once it answers.
    func testASlowProbeShowsRetryThenPolls() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.probeGrace = .milliseconds(300)
        store.streamOpenTimeout = .milliseconds(300)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamHangs = true
        api.requestDelay = .milliseconds(1500)
        api.dropStream()
        try await wait("Retry while the request is slow", timeout: 5) { store.connection.isReconnecting }
        try await wait("polling once it answers", timeout: 5) { store.connection == .polling }
        XCTAssertTrue(store.canWrite)
    }

    /// Already polling: a slow but working request doesn't flash Retry on the next round.
    func testPollingStaysPollingWhileTheCheckIsSlow() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.connectBackoff = Backoff(base: 0.2, cap: 0.2)
        store.probeGrace = .milliseconds(300)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamFails = true
        api.dropStream()
        try await wait("polling") { store.connection == .polling }
        api.requestDelay = .milliseconds(1000)
        let calls = api.infoCalls
        let end = Date().addingTimeInterval(6)
        while api.infoCalls < calls + 3 && Date() < end {
            XCTAssertFalse(store.connection.isReconnecting, "polling doesn't flash Retry")
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertGreaterThanOrEqual(api.infoCalls, calls + 3, "slow checks ran")
        XCTAssertEqual(store.connection, .polling)
    }

    /// Leaving the app during a slow check: neither its Retry timer nor its answer changes the state afterwards.
    func testLeavingDuringTheCheckChangesNothingLater() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.probeGrace = .milliseconds(500)
        store.streamOpenTimeout = .milliseconds(200)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamHangs = true
        api.requestDelay = .seconds(2)
        let calls = api.infoCalls
        api.dropStream()
        try await wait("the check started", timeout: 5) { api.infoCalls > calls }
        store.deactivate()
        XCTAssertEqual(store.connection, .connecting)
        let end = Date().addingTimeInterval(2.5)
        while Date() < end {
            XCTAssertEqual(store.connection, .connecting, "nothing from the cancelled check lands")
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    /// Review: an outage Loft recovered from doesn't count towards the next one's grace.
    func testAnEarlierOutageDoesNotShortenTheNextGrace() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.offlineAfter = .seconds(2)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamFails = true
        let first = api.streamAttempts
        api.dropStream()
        try await wait("a failed attempt") { api.streamAttempts > first }
        api.streamFails = false
        try await wait("recovered") { store.connection == .connected }
        try await Task.sleep(for: .milliseconds(2500))  // longer than the grace

        api.streamFails = true
        api.infoFailures = 100
        let second = api.streamAttempts
        api.dropStream()
        try await wait("a 2nd quick failure") { api.streamAttempts > second }
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertEqual(store.connection, .connecting, "the new outage starts its own grace")
        XCTAssertTrue(store.canWrite)
    }

    /// Review: on a link that swallows packets the stream never opens; Retry still shows, and writes stop.
    func testABlackholedLinkReachesRetry() async throws {
        let api = FixtureAPI()
        let store = makeStore(api)
        store.streamOpenTimeout = .milliseconds(300)
        store.activate()
        try await wait("connected") { store.connection == .connected }

        api.streamHangs = true
        api.requestDelay = .seconds(60)  // plain requests hang too
        api.dropStream()
        try await wait("Retry on a dead link", timeout: 5) { store.connection.isReconnecting }
        XCTAssertFalse(store.canWrite)
    }

    func testRefreshAsksInParallel() async throws {
        let api = FixtureAPI()
        api.requestDelay = .milliseconds(200)
        let store = makeStore(api)
        try await store.refresh()
        XCTAssertGreaterThanOrEqual(api.maxInFlight, 4, "info, agents, permissions and tasks go out together")
    }

    func testTimeoutsSuitALossyLink() {
        XCTAssertGreaterThan(LiveLoftAPI.requestTimeout, 15, "a slow request isn't failed at 15 s")
        XCTAssertEqual(LiveLoftAPI.streamIdleTimeout, 30, "one missed 15 s keep-alive is tolerated")
        XCTAssertEqual(LoftStore(api: nil).streamOpenTimeout, .seconds(10), "30 s of silence + 10 s to open: Retry by about 40 s")
    }
}
