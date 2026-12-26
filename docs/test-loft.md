# A test Loft

To try a change to Loft (QA, the Designer, a Dev checking their own work), run a second Loft, isolated from the
user's, with `scripts/test-loft.sh`. Don't write your own scripts for it: extend this kit instead (below), so the
next ticket has it too.

```sh
scripts/test-loft.sh up <folder> <port> [--web <port>] [--github <seed.json>] [--claude <replies.json>] [--no-build]
scripts/test-loft.sh down <folder>
```

- **folder**: where everything the test Loft makes goes. Use your ticket's `scratch/<n>/` (or a folder in it):
  the Sweep clears it when the ticket is done.
- **port**: Loft's port, one of your own ports (`$LOFT_PORT_RANGE`), never 7420/7421 (the user's Loft).
- **--web**: also starts Vite on that port, for a web app with hot reload; without it, Loft serves this checkout's
  `frontend/dist` on its own port (run `npm run build` in `frontend/` first). It needs Vite in
  `frontend/node_modules` (`pnpm install` in `frontend/`): without it, `up` fails before it builds or starts anything.
  Vite listens on every interface, so another device opens `http://<this Mac's host name>:<web port>`.
- **--github**: the fake GitHub's seed instead of `scripts/test-loft/github.json`.
- **--claude**: the fake Claude's scripted replies (below).
- **--no-build** uses the backend already built in this checkout. Setting `LOFT_BIN` to an absolute path skips the
  build and runs that executable. With neither option, `up` runs `cargo build`.

For a review, use `mcp__loft__ci_run` with the ticket number, or the PR number for final review. Read the code while
the run is pending, then call with `wait` true and no `search` to get the saved app's absolute path. Set `ci_app` to
that path and use your own scratch folder and port.

```sh
LOFT_BIN="$ci_app" scripts/test-loft.sh up "$review_dir" "$review_port"
scripts/test-loft.sh down "$review_dir"
```

The reviewers can use this one backend at the same time. Each has their own data and serves their own frontend.
Use the path for the code under review. If the run has changed, ask for its output again. If the executable is
missing or incompatible, or you changed the backend, leave `LOFT_BIN` unset and build locally.

`up` prints the addresses and returns once the Loft it started answers and, with `--web`, the Vite it started is
ready. When another process has either port, even one that took it while `up` was running, `up` stops what it started
and fails with `port <port> is taken`: run it again on another port. Whatever makes `up` fail, it leaves nothing it
started running: once the cause is fixed, run it again on the same folder, with no `down` first.

`down` stops every process `up` started (Loft, the fake GitHub, Vite) and the ones they started (agent runs), and
fails if one is left. `up` marks the folder with a `test-loft` file and refuses a folder that has files but no mark; `down` refuses, stopping nothing, a folder without
the mark, such as a typo or the parent of a test Loft. The folder stays: `up` again carries on with the same data, and
deleting the folder starts over. Two test Lofts in different folders and ports
run side by side. Mac and Linux.

## What it sets up

Inside the folder:

| Path | What |
| --- | --- |
| `root/` | Loft's root (`LOFT_ROOT`): its data folder `root/.loft` (database, `settings.json`, logs Loft keeps) |
| `data/` | its data home (`XDG_DATA_HOME`): the agents' workspaces, in `data/loft/root-<hash>/agent-local-storage` |
| `home/` | its `HOME`, Claude Code folder (`CLAUDE_CONFIG_DIR`) and git config; `tmp/` is its `TMPDIR` |
| `projects/` | the sample projects, Loft's projects folder |
| `remotes/git@github.com/octo/<name>.git` | each project's `origin`: a bare repo here, which git reads as a local path and Loft as the GitHub repo `octo/<name>`; Loft CI fetches it here too (`LOFT_GITHUB_GIT_URL`) |
| `github/` | the fake GitHub: `state.json`, `requests.log`, `faults.json` |
| `claude/` | the fake Claude: `prompts/`, `calls.log`, `replies.json` |
| `bin/` | `claude` (the fake) and a `gh` that refuses, first on Loft's `PATH` |
| `logs/` | `loft.log`, `github.log`, `web.log`, `build.log` |
| `env` | the environment Loft was started with |

Nothing goes to the machine's data folder (`~/.local/share/loft`) or the user's home. The one exception is
read-only: the embedding model. Loft reads the copy the machine already has (`LOFT_MODELS_DIR` points at
`~/.local/share/loft/models`), so nothing is downloaded or copied and recall by meaning works. When the machine has
no model, the test Loft runs without one (`LOFT_EMBEDDINGS=off`): recall is keyword-only.

It talks to nothing outside the machine: GitHub is the fake (`LOFT_GITHUB_API_URL`), every agent's `claude` is the
fake, `gh` refuses, the projects' remotes are local, git fetches GitHub repos from those remotes instead of
github.com (`LOFT_GITHUB_GIT_URL`), and the push relay address is one Loft refuses, so nothing is pushed to a phone. It starts with the sample projects, Loft's own agent and a Dev agent on the first project.

## The fake GitHub

`scripts/test-loft/fake_github.py` answers the REST and GraphQL calls Loft makes from `github/state.json`, which
it seeds on the first `up` from `scripts/test-loft/github.json` (or `--github`). A repo's files (the contents API)
come from its remote in `remotes/` first, so a file pushed there is what GitHub has, then from the state. The seed:

```json
{
  "user": "octo-me",
  "repos": {
    "octo/demo": {
      "default_branch": "main",
      "labels": ["spec", "ready-for-agent"],
      "files": { "DESIGN.md": "# Design\n" },
      "issues": [
        { "number": 1, "title": "A spec", "labels": ["spec"], "assignees": ["octo-me"], "sub_issues": [2], "body": "..." },
        { "number": 2, "title": "A ticket", "labels": ["ready-for-agent"], "blocked_by": [], "state": "open" }
      ],
      "pulls": [
        { "number": 3, "title": "Spec PR", "head": "spec/1-a-spec", "base": "main", "draft": true, "body": "Closes #1" }
      ]
    }
  }
}
```

Each repo needs a sample project of the same name (below). Issues and pull requests share their numbers, as on
GitHub; what Loft creates gets the next one. As on GitHub, the comments, labels and assignees calls of an issue
(`/repos/<owner>/<name>/issues/<n>/comments`, `/labels`, `/assignees`) take a pull request's number too, and what they
change is kept on the pull request.

To change what GitHub says while the test Loft runs, edit `github/state.json` (the fake reads it on every request
and writes it back on every change): close an issue, add a label, merge a pull request (`"state": "closed",
"merged": true`). To make a call fail, write `github/faults.json`:

```json
[{ "method": "PATCH", "path": "/repos/octo/demo/issues/*", "status": 403, "body": { "message": "Resource not accessible by integration" }, "times": 1 }]
```

The first fault whose method (`*` for any) and path (a glob, without the query string) match answers instead;
`times` counts down, and without it the fault stays. Every request is a line in `github/requests.log`
(`{"method", "path", "body", "status"}`), for checking what Loft asked.

To answer a call the fake doesn't know (it says 404, and `requests.log` shows the path), add it to
`Handler.repo_route` for `/repos/<owner>/<name>/...` calls, `Handler.route` for others, or `Handler.graphql` for a
GraphQL query, in the JSON shape GitHub's docs give, and keep what it needs in `state.json`. Standard library
only. Commit it with your ticket, so the next tester has it.

## The fake Claude

Every agent run starts `scripts/test-loft/fake_claude.py`: it reads the first message Loft sends, answers in
Claude Code's stream-json and exits. Each prompt is saved whole in `claude/prompts/` and as a line of
`claude/calls.log`. By default it answers a heartbeat or a wake with the `heartbeat_ok` tool and anything else with
"Fake reply to: <the prompt>".

To script it, put rules in `claude/replies.json` (or pass `--claude <file>` to `up`):

```json
[
  { "when": "build ticket #2", "sleep": 5, "tools": [{ "name": "set_status", "arguments": { "text": "Building #2" } }], "reply": "Done" },
  { "when": "[Hh]eartbeat", "tools": [{ "name": "heartbeat_ok", "arguments": { "note": "All quiet" } }], "reply": "HEARTBEAT_OK" }
]
```

The first rule whose `when` (a regular expression) matches the prompt answers it: it waits `sleep` seconds, calls
each tool on the test Loft's MCP server (the Loft tool's name without `mcp__loft__`), then replies `reply`
(`{prompt}` stands for the prompt's first 80 characters). The file is read on every run, so you can change it
between steps.

## Sample projects

Each folder in `scripts/test-loft/projects/` becomes a project on the first `up`: a git repo with its files in one
commit on `main`, pushed to its local remote, and the GitHub repo `octo/<folder name>`. To add one, add a folder
(and its repo in `github.json`). The Dev agent goes on the first project in name order.

## Loft CI

Loft CI works on the sample projects as on a real one: push a `loft-ci.toml` to a project's remote and the project
has Loft CI (the Project page, `GET /api/loft-ci/recipe?project=demo`), and a CI run (`POST /api/loft-ci/runs`, or a
Delivery's) fetches the commit from that remote, never github.com. The "Loft CI" commit statuses go to the fake GitHub
(`github/requests.log`).

```sh
cd <folder>/projects/demo
printf '[[check]]\nname = "readme"\nrun = "test -f README.md"\ntimeout = "1m"\n' > loft-ci.toml
HOME=<folder>/home git add loft-ci.toml && HOME=<folder>/home git commit -m "Loft CI" && HOME=<folder>/home git push origin HEAD:main
```

Loft fetches GitHub repos from `https://github.com/<owner>/<repo>.git`, with its token; `LOFT_GITHUB_GIT_URL` (which
`up` sets to `<folder>/remotes/git@github.com`) makes it `<LOFT_GITHUB_GIT_URL>/<owner>/<repo>.git` instead. It only
takes a local folder, an absolute path or a `file://` URL (anything else is ignored, with a warning in Loft's log), and
git never gets the token for it: the token only goes to github.com.

## Checking it

The kit's own test, `backend/tests/test_loft_kit.rs`, brings a test Loft up, checks it answers, keeps its files
in its folder and talks only to the fakes, runs Loft CI on a sample project from its local remote, delivers a ticket of
the sample spec up to its QA verdict on the spec PR, and brings it down with no process left
(`cargo test --test test_loft_kit` in `backend/`). A test whose port another process takes tries again on another, five
at most.
