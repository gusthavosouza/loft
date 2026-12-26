## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues on seelowen-maito/loft, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels, each named after its role (needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

### Sweep rules

What the workspace sweep and Clean count as build output is one table in `backend/src/sweep.rs`. To teach it a new stack, see `docs/sweep-rules.md`.

### Agents' workspaces

They live in `~/.local/share/loft/<checkout>-<hash>/agent-local-storage/`, outside any repo, never in the checkout (`backend/src/storage.rs`, ADR 0005). Code finds them through `cfg.storage_dir`, never from the checkout's path.

### Test Loft

When reviewing unchanged code, get the app from `mcp__loft__ci_run` for your ticket (the PR number in final review). Read the code while the run is pending, then use `wait` without `search` to get the absolute path. Run `LOFT_BIN="<that path>" scripts/test-loft.sh up <your scratch folder> <your port>`. Use your own folder and ports, and leave the shared executable alone. Build locally if the app is missing or incompatible, or you need to test your own edits.

To try a change in a running Loft, start a test Loft with `scripts/test-loft.sh up <your scratch folder> <your port>` and stop it with `scripts/test-loft.sh down <folder>`: its own folder, port, fake GitHub, fake Claude and sample projects, and the embedding model the machine already has. Use the kit instead of writing your own fake GitHub, fake Claude or start scripts; when it lacks something, extend it. See `docs/test-loft.md`.

### Backend builds

A rebuild of the whole backend after a one-line change writes 1.7 GB to the SSD: the Build cache and the binaries are written again each time. In `backend/`, use the command that compiles least:

- While you iterate: `cargo check --tests`. It type-checks the unit test harness (the binary's code built for tests) and the integration tests, and links nothing (0.4 GB). It skips `#[cfg(not(test))]` code: when you change some, or code it uses, run `cargo check --tests --bins`, which type-checks the binary too (0.6 GB).
- To run tests: `cargo test --bin loft <filter>`. It compiles only the unit test harness, not the binary or the integration tests (1.1 GB).
- The integration tests (`backend/tests/`) and the whole suite are Loft CI's: plain `cargo test` compiles the harness, the binary and every integration test (1.7 GB), and Loft CI runs it on each submit. Run one integration test yourself (`cargo test --test <name>`) only when you change it or the script it covers.

Keep the Build cache on: without it (`CARGO_INCREMENTAL=0`) every rebuild is about 30 s slower.
