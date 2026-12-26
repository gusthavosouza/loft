#!/usr/bin/env bash
# A test Loft: a second Loft, isolated from the user's, for trying a change on (docs/test-loft.md).
#
#   scripts/test-loft.sh up <folder> <port> [--web <port>] [--github <seed.json>] [--claude <replies.json>] [--no-build]
#   scripts/test-loft.sh down <folder>
#
# `up` builds this checkout's backend (unless --no-build, or LOFT_BIN names a binary) and starts, all inside <folder>:
# a fake GitHub (scripts/test-loft/fake_github.py), Loft on <port> with its own root, data folder, home and temp
# folder, a fake Claude (scripts/test-loft/fake_claude.py) as every agent's `claude`, the sample projects
# (scripts/test-loft/projects, their GitHub remotes being local bare repos) and a Dev agent. Loft reads the
# embedding model the machine already has, never downloading or copying it. --web also starts Vite on that port.
# `down` stops every process `up` started, and those they started; the folder stays, so `up` carries on from it. A
# recorded pid is stopped only while its start time still matches, so a pid reused since is left alone. It refuses a
# folder `up` didn't make (no `test-loft` mark in it), stopping nothing. Mac and Linux.
set -euo pipefail

kit=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
repo=$(dirname "$kit")
owner=octo

die() { echo "test-loft: $*" >&2; exit 1; }

usage() {
  sed -n '4,5p' "${BASH_SOURCE[0]}" | sed 's/^# *//' >&2
  exit 2
}

# The pids of $1 and everything it started.
tree() {
  local all new next p
  all=$(ps -A -o pid= -o ppid=)
  new=$1
  echo "$1"
  while [ -n "$new" ]; do
    next=""
    for p in $new; do
      next="$next $(echo "$all" | awk -v p="$p" '$2 == p { print $1 }')"
    done
    new=$(echo $next)
    [ -n "$new" ] && echo "$new" | tr ' ' '\n'
  done
  return 0
}

# Records the process $1 in the pid file $2: its pid, then its start time, which `down` checks before stopping it. A
# process that already ended has none: the file then never matches.
record() { { echo "$1"; started "$1" || true; } > "$2"; }

# The start time of process $1, written the same whatever the caller's locale and time zone (`up` and `down` may
# run in different shells).
started() { LC_ALL=C TZ=UTC ps -o lstart= -p "$1" 2>/dev/null; }

# The pid recorded in the pid file $1 while that process still runs; nothing once it ended, even when its pid now
# belongs to another process (the files outlive a reboot or a crash), or the file has no start time (an older kit's).
recorded() {
  local pid start
  pid=$(head -1 "$1")
  start=$(sed -n 2p "$1")
  [ -n "$pid" ] && [ -n "$start" ] && [ "$(started "$pid")" = "$start" ] && echo "$pid"
  return 0
}

# This shell and the processes above it, never stopped by `down` (a caller may have the folder in its arguments).
ancestors() {
  local p=$$
  while [ -n "$p" ] && [ "$p" -gt 1 ]; do
    echo "$p"
    p=$(ps -o ppid= -p "$p" | tr -d ' ')
  done
}

# Every process of this test Loft: the ones `up` recorded and theirs, any whose command line names a file in the
# folder (the fake Claude and the fake GitHub, even orphaned), and any working inside its Loft's own folders.
processes() {
  local dir=$1 f pid
  {
    for f in "$dir"/pids/*; do
      [ -f "$f" ] || continue
      pid=$(recorded "$f")
      [ -n "$pid" ] && tree "$pid"
    done
    # The folder through the environment, so awk's own command line doesn't match; this script's subshells skipped.
    ps -A -ww -o pid= -o command= | D="$dir/" awk 'index($0, ENVIRON["D"]) && !index($0, "test-loft.sh") { print $1 }'
    if [ -d /proc ]; then
      for f in /proc/[0-9]*/cwd; do
        case "$(readlink "$f" 2>/dev/null)" in
          "$dir"/data/*|"$dir"/root|"$dir"/root/*|"$dir"/projects/*) pid=${f#/proc/}; echo "${pid%/cwd}" ;;
        esac
      done
    elif command -v lsof >/dev/null; then
      lsof -a -d cwd -F pn 2>/dev/null | D="$dir" awk '
        /^p/ { pid = substr($0, 2) }
        /^n/ { n = substr($0, 2); d = ENVIRON["D"]; if (index(n, d "/data/") == 1 || n == d "/root" || index(n, d "/root/") == 1 || index(n, d "/projects/") == 1) print pid }'
    fi
  } | sort -un | grep -vxF -f <(ancestors) || true
}

down() {
  local dir=$1 left
  [ -d "$dir" ] || die "$dir isn't a folder"
  dir=$(cd "$dir" && pwd -P)
  # Only a folder `up` made: a typo, a workspace or the parent of a test Loft would stop processes that aren't its.
  [ -f "$dir/test-loft" ] || die "$dir isn't a test Loft (\`up\` didn't make it): nothing stopped"
  left=$(processes "$dir")
  if [ -n "$left" ]; then
    kill -TERM $left 2>/dev/null || true
    for _ in $(seq 1 50); do
      left=$(for p in $left; do if kill -0 "$p" 2>/dev/null; then echo "$p"; fi; done)
      [ -z "$left" ] && break
      sleep 0.2
    done
    [ -n "$left" ] && kill -KILL $left 2>/dev/null || true
    sleep 0.5
  fi
  left=$(processes "$dir")
  if [ -n "$left" ]; then
    ps -o pid=,command= -p "$(echo $left | tr ' ' ',')" >&2 || true
    die "these processes of the test Loft in $dir are still running"
  fi
  rm -rf "$dir/pids"
  echo "test Loft in $dir: down"
}

listening() { (: < "/dev/tcp/127.0.0.1/$1") 2>/dev/null; }

# The processes listening on port $1 other than $2 and what it started.
others_on() { lsof -nP -t -iTCP:"$1" -sTCP:LISTEN 2>/dev/null | grep -vxF -f <(tree "$2") || true; }

# Runs $@ in the test Loft's own environment, for git: its home's config, not the user's.
in_home() { HOME="$dir/home" XDG_CONFIG_HOME="$dir/home/.config" GIT_CONFIG_NOSYSTEM=1 "$@"; }

up() {
  [ $# -ge 2 ] || usage
  dir=$1 port=$2
  shift 2
  local web="" seed="$kit/test-loft/github.json" replies="" build=1
  while [ $# -gt 0 ]; do
    case "$1" in
      --web) web=${2:?--web needs a port}; shift 2 ;;
      --github) seed=${2:?--github needs a file}; shift 2 ;;
      --claude) replies=${2:?--claude needs a file}; shift 2 ;;
      --no-build) build=0; shift ;;
      *) usage ;;
    esac
  done
  case "$port" in ''|*[!0-9]*) die "the port must be a number, not $port" ;; esac
  [ -z "$web" ] || case "$web" in *[!0-9]*) die "the --web port must be a number, not $web" ;; esac
  [ -z "$web" ] || [ -x "$repo/frontend/node_modules/.bin/vite" ] || die "no Vite in frontend/node_modules: run pnpm install in frontend"
  command -v python3 >/dev/null || die "python3 is needed for the fake GitHub and the fake Claude"
  [ -f "$seed" ] || die "no GitHub seed at $seed"
  mkdir -p "$dir"
  dir=$(cd "$dir" && pwd -P)
  [ -f "$dir/test-loft" ] || [ -z "$(ls -A "$dir")" ] || die "$dir isn't empty and isn't a test Loft: pick a new folder"
  # The mark `down` looks for before stopping anything here.
  echo "A test Loft: scripts/test-loft.sh (docs/test-loft.md)" > "$dir/test-loft"
  seed=$(cd "$(dirname "$seed")" && pwd -P)/$(basename "$seed")
  for f in "$dir"/pids/*; do
    [ -f "$f" ] && [ -n "$(recorded "$f")" ] && die "a test Loft is already up in $dir: run down first"
  done
  rm -rf "$dir/pids"
  listening "$port" && die "port $port is taken"
  [ -n "$web" ] && listening "$web" && die "port $web is taken"

  local bin=${LOFT_BIN:-}
  if [ -z "$bin" ]; then
    bin=${CARGO_TARGET_DIR:-$repo/backend/target}/debug/loft
    if [ "$build" = 1 ]; then
      mkdir -p "$dir/logs"
      echo "test-loft: building the backend (log: $dir/logs/build.log)"
      cargo build --manifest-path "$repo/backend/Cargo.toml" > "$dir/logs/build.log" 2>&1 || { tail -20 "$dir/logs/build.log" >&2; die "the backend didn't build"; }
    fi
  fi
  [ -x "$bin" ] || die "no Loft binary at $bin: build it, or drop --no-build"

  # A project's GitHub remote is a bare repo in the folder, `remotes/git@github.com/<owner>/<name>.git`: git reads it
  # as a local path, Loft as the GitHub repo <owner>/<name> (repos.rs github_slug), so a fetch or a push stays here.
  # Loft CI, which fetches a GitHub repo from github.com, fetches it here too (LOFT_GITHUB_GIT_URL below), and the
  # fake GitHub reads the repos' files here (--remotes).
  local github_git=$dir/remotes/git@github.com
  local remotes=$github_git/$owner
  mkdir -p "$dir"/{root/.loft,data,home/.claude,tmp,projects,github,claude,logs,bin,pids} "$remotes"
  # Its own git config: commits get a test name.
  cat > "$dir/home/.gitconfig" <<EOF
[user]
	name = Test Loft
	email = test-loft@loft.invalid
[init]
	defaultBranch = main
EOF
  local src name work
  for src in "$kit"/test-loft/projects/*/; do
    name=$(basename "$src")
    work=$dir/projects/$name
    [ -d "$work/.git" ] && continue
    in_home git init -q --bare "$remotes/$name.git"
    mkdir -p "$work"
    cp -R "$src." "$work/"
    in_home git -C "$work" init -q
    in_home git -C "$work" add -A
    in_home git -C "$work" commit -q -m "The sample project"
    in_home git -C "$work" remote add origin "$remotes/$name.git"
    in_home git -C "$work" push -q -u origin HEAD:main
  done

  # The fake Claude and a gh that refuses: gh would reach github.com.
  printf '#!/bin/sh\nexec python3 "%s" --kit "%s" "$@"\n' "$kit/test-loft/fake_claude.py" "$dir" > "$dir/bin/claude"
  printf '#!/bin/sh\necho "gh: not in a test Loft, which talks to its fake GitHub only" >&2\nexit 1\n' > "$dir/bin/gh"
  chmod +x "$dir/bin/claude" "$dir/bin/gh"
  [ -z "$replies" ] || cp "$replies" "$dir/claude/replies.json"

  if [ ! -f "$dir/root/.loft/settings.json" ]; then
    python3 -c 'import json, sys; print(json.dumps({"projects_dir": sys.argv[1], "github_token": "fake-token", "claude_bin": sys.argv[2]}))' \
      "$dir/projects" "$dir/bin/claude" > "$dir/root/.loft/settings.json"
  fi
  # The web app this checkout built, when it did: Loft serves it on its port.
  if [ -d "$repo/frontend/dist" ] && [ ! -e "$dir/root/frontend/dist" ]; then
    mkdir -p "$dir/root/frontend"
    ln -s "$repo/frontend/dist" "$dir/root/frontend/dist"
  fi

  rm -f "$dir/github/port"
  nohup python3 "$kit/test-loft/fake_github.py" --dir "$dir/github" --seed "$seed" --port-file "$dir/github/port" \
    --remotes "$github_git" > "$dir/logs/github.log" 2>&1 &
  record $! "$dir/pids/github"
  for _ in $(seq 1 100); do [ -s "$dir/github/port" ] && break; sleep 0.1; done
  [ -s "$dir/github/port" ] || { cat "$dir/logs/github.log" >&2; down "$dir" >/dev/null || true; die "the fake GitHub didn't start"; }
  local github=http://127.0.0.1:$(cat "$dir/github/port")

  # The machine's embedding model, read where it is: never downloaded or copied into the folder. None: keyword recall.
  local share=${XDG_DATA_HOME:-}
  case "$share" in /*) ;; *) share=$HOME/.local/share ;; esac
  local models=$share/loft/models embeddings
  if ls "$models"/models--*/snapshots/*/onnx/model.onnx >/dev/null 2>&1; then
    embeddings=(LOFT_MODELS_DIR="$models")
  else
    embeddings=(LOFT_EMBEDDINGS=off)
    echo "test-loft: no embedding model in $models, so recall is keyword-only"
  fi

  # Everything Loft writes goes in the folder: its root, its data folder (agents' workspaces), its home (Claude
  # Code's folder, git config, Application Support) and its temp folder. The push relay address is refused (http),
  # so nothing is pushed to a phone.
  local env=(
    HOME="$dir/home" XDG_DATA_HOME="$dir/data" XDG_CONFIG_HOME="$dir/home/.config" XDG_CACHE_HOME="$dir/home/.cache"
    CLAUDE_CONFIG_DIR="$dir/home/.claude" TMPDIR="$dir/tmp" PATH="$dir/bin:$PATH"
    LOFT_ROOT="$dir/root" LOFT_PORT="$port" LOFT_WEB_PORT="${web:-$port}" LOFT_GITHUB_API_URL="$github"
    LOFT_GITHUB_GIT_URL="$github_git"
    LOFT_RELAY_URL=http://127.0.0.1:9 LOFT_APNS_URL=http://127.0.0.1:9 LOFT_APNS_DIR="$dir/data/apns"
    "${embeddings[@]}"
  )
  printf '%s\n' "${env[@]}" > "$dir/env"
  # What this start's Loft logs comes after what earlier ones left there.
  touch "$dir/logs/loft.log"
  local logged
  logged=$(wc -c < "$dir/logs/loft.log")
  (
    cd "$dir/root"
    nohup env -u GH_TOKEN -u GITHUB_TOKEN -u GH_HOST -u LOFT_MODE -u LOFT_AGENT_PORTS -u LOFT_RESTART_BY_EXIT \
      -u HERDR_SOCKET_PATH -u NEEDS_YOU_FIXTURE -u LOFT_DREAM_ANYTIME -u LOFT_MODELS_DIR "${env[@]}" "$bin" \
      >> "$dir/logs/loft.log" 2>&1 &
    record $! "$dir/pids/loft"
  )
  # Up is the Loft started here having opened the port: another process that took it since the check above may answer
  # there too.
  local loft ready=0
  loft=$(head -1 "$dir/pids/loft")
  for _ in $(seq 1 600); do
    if grep -q "loft listening on" <(tail -c +$((logged + 1)) "$dir/logs/loft.log") &&
      [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/api/info")" = 200 ]; then
      ready=1
      break
    fi
    kill -0 "$loft" 2>/dev/null || break
    sleep 0.2
  done
  if [ "$ready" = 0 ]; then
    if grep -q "^Error: .*Address already in use" <(tail -c +$((logged + 1)) "$dir/logs/loft.log"); then
      down "$dir" >/dev/null || true
      die "port $port is taken"
    fi
    tail -30 "$dir/logs/loft.log" >&2
    down "$dir" >/dev/null || true
    die "Loft didn't answer on port $port"
  fi

  # A Dev on the first sample project, besides Loft's own agent.
  local project
  project=$(basename "$(ls -d "$kit"/test-loft/projects/*/ | head -1)")
  if ! curl -s "http://127.0.0.1:$port/api/agents" | python3 -c 'import json, sys; sys.exit(0 if any(a.get("name") == "Dev" for a in json.load(sys.stdin)) else 1)'; then
    curl -s -f -o /dev/null -H 'content-type: application/json' -d "{\"name\": \"Dev\", \"project\": \"$project\"}" \
      "http://127.0.0.1:$port/api/agents" || { down "$dir" >/dev/null || true; die "couldn't add the Dev agent"; }
  fi

  if [ -n "$web" ]; then
    # Emptied before Vite starts, so what an earlier `up` left there is never read as this one's.
    : > "$dir/logs/web.log"
    (
      cd "$repo/frontend"
      LOFT_PORT=$port LOFT_WEB_PORT=$web nohup ./node_modules/.bin/vite --host --port "$web" --strictPort >> "$dir/logs/web.log" 2>&1 &
      record $! "$dir/pids/web"
    )
    # Up is the Vite started here saying so while it runs, as for Loft above: another process may answer on the port.
    local vite taken=0
    ready=0
    for _ in $(seq 1 150); do
      vite=$(recorded "$dir/pids/web")
      [ -n "$vite" ] || break
      if grep -q "ready in " "$dir/logs/web.log"; then
        ready=1
        break
      fi
      sleep 0.2
    done
    if [ "$ready" = 1 ]; then
      # On a Mac, Vite opens every address even when another process has the port on 127.0.0.1 alone, which then
      # answers there instead of Vite.
      [ -z "$(others_on "$web" "$vite")" ] || taken=1
    elif grep -q "^Error: Port $web is already in use" "$dir/logs/web.log"; then
      taken=1
    fi
    if [ "$taken" = 1 ]; then
      down "$dir" >/dev/null || true
      die "port $web is taken"
    fi
    [ "$ready" = 1 ] || { tail -20 "$dir/logs/web.log" >&2; down "$dir" >/dev/null || true; die "Vite didn't start on port $web"; }
  fi

  echo "test Loft in $dir: up"
  echo "  loft:     http://127.0.0.1:$port"
  [ -z "$web" ] || echo "  web:      http://127.0.0.1:$web"
  echo "  github:   $github (requests: $dir/github/requests.log)"
  echo "  claude:   $dir/bin/claude (prompts: $dir/claude/prompts)"
  echo "  projects: $dir/projects"
  echo "  logs:     $dir/logs"
  echo "  stop it:  scripts/test-loft.sh down $dir"
}

case "${1:-}" in
  up) shift; up "$@" ;;
  down) [ $# -eq 2 ] || usage; down "$2" ;;
  *) usage ;;
esac
