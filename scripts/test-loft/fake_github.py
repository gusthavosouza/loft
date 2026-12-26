#!/usr/bin/env python3
"""The test Loft's GitHub (scripts/test-loft.sh, docs/test-loft.md): the REST and GraphQL calls Loft makes, answered
from a state file seeded from a JSON file (github.json), so nothing goes to github.com.

    fake_github.py --dir <test loft>/github --seed github.json --port-file <file> [--remotes <dir>]

It listens on a free port of 127.0.0.1 and writes it to --port-file. In --dir it keeps:
  state.json     the repos, issues, pull requests, refs and comments, saved after every change, so a restart
                 keeps them; edit it while it runs to change what Loft reads next.
  requests.log   one JSON line per request ({"method", "path", "body", "status"}), for a test to check.
  faults.json    optional: [{"method": "PATCH", "path": "/repos/octo/demo/issues/*", "status": 403,
                 "body": {...}, "times": 1}] answers the first matching request with that status instead
                 ("method" may be "*", "path" is a glob without the query string, "times" omitted means always).

With --remotes, a repo's files are read from the bare repo <remotes>/<owner>/<name>.git first (the test Loft's
`origin`), so a file pushed there is what GitHub's contents API answers; the state's "files" come after.

Standard library only. To answer a call it doesn't know yet, add a route to Handler.route (see the doc).
"""

import argparse
import base64
import fnmatch
import hashlib
import json
import os
import re
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlsplit

LOCK = threading.Lock()
NOW = "2026-01-01T00:00:00Z"


def now():
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def sha_of(*parts):
    return hashlib.sha1(json.dumps(parts, sort_keys=True, default=str).encode()).hexdigest()


class Store:
    """The state file: {"user": login, "repos": {"owner/name": repo}}; each repo holds "default_branch",
    "issues" and "pulls" (by number, as strings), "refs" ({branch: sha}), "files" ({path: text}), "labels"."""

    def __init__(self, dir, seed):
        self.path = os.path.join(dir, "state.json")
        if not os.path.exists(self.path):
            with open(seed) as f:
                self.save(self.from_seed(json.load(f)))

    @staticmethod
    def from_seed(seed):
        state = {"user": seed.get("user", "octo-me"), "repos": {}}
        for slug, r in seed.get("repos", {}).items():
            branch = r.get("default_branch", "main")
            repo = {"default_branch": branch, "private": r.get("private", True), "issues": {}, "pulls": {},
                    "refs": dict({branch: sha_of(slug, branch)}, **r.get("refs", {})), "files": r.get("files", {}),
                    "labels": r.get("labels", []), "next": 1}
            for i in r.get("issues", []):
                repo["issues"][str(i["number"])] = issue_of(slug, i, state["user"])
            for p in r.get("pulls", []):
                repo["pulls"][str(p["number"])] = pull_of(slug, p, state["user"], repo)
            repo["next"] = max([0] + [int(n) for n in repo["issues"]] + [int(n) for n in repo["pulls"]]) + 1
            state["repos"][slug] = repo
        return state

    def load(self):
        with open(self.path) as f:
            return json.load(f)

    def save(self, state):
        tmp = self.path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(state, f, indent=1)
        os.replace(tmp, self.path)


def issue_of(slug, i, user):
    """An issue as the state keeps it, from a seed entry: number and title, the rest optional."""
    n = int(i["number"])
    return {"number": n, "id": i.get("id", 100000 + n), "node_id": "I_%s_%d" % (slug.replace("/", "_"), n),
            "title": i.get("title", "Issue %d" % n), "body": i.get("body", ""), "state": i.get("state", "open"),
            "labels": [{"name": l} for l in i.get("labels", [])],
            "assignees": [{"login": a} for a in i.get("assignees", [])],
            "user": {"login": i.get("author", user)}, "sub_issues": i.get("sub_issues", []),
            "blocked_by": i.get("blocked_by", []), "comments": [],
            "created_at": i.get("created_at", NOW), "updated_at": i.get("updated_at", NOW),
            "closed_at": i.get("closed_at") if i.get("state") == "closed" else None}


def pull_of(slug, p, user, repo):
    n = int(p["number"])
    head = p.get("head", "branch-%d" % n)
    repo["refs"].setdefault(head, sha_of(slug, head))
    return {"number": n, "title": p.get("title", "PR %d" % n), "body": p.get("body", ""),
            "state": p.get("state", "open"), "draft": p.get("draft", False), "merged": p.get("merged", False),
            "head": head, "base": p.get("base", repo["default_branch"]), "user": p.get("author", user),
            "labels": p.get("labels", []), "assignees": p.get("assignees", []), "comments": [],
            "created_at": p.get("created_at", NOW), "updated_at": p.get("updated_at", NOW),
            "closed_at": p.get("closed_at"), "merged_at": p.get("merged_at")}


class Api:
    """What GitHub's REST API answers, from the state: the JSON shapes Loft reads."""

    def __init__(self, base):
        self.base = base

    def repo(self, slug, r):
        owner, name = slug.split("/", 1)
        return {"id": int(sha_of(slug)[:6], 16), "name": name, "full_name": slug, "private": r["private"],
                "default_branch": r["default_branch"], "html_url": "https://github.com/" + slug,
                "url": "%s/repos/%s" % (self.base, slug), "owner": {"login": owner, "type": "User"},
                "permissions": {"admin": True, "push": True, "pull": True}}

    def page(self, slug, i):
        return "https://github.com/%s/%s/%d" % (slug, "pull" if "pull_request" in i else "issues", i["number"])

    def issue(self, slug, i):
        r = {k: v for k, v in i.items() if k not in ("sub_issues", "blocked_by", "comments")}
        r.update({"html_url": self.page(slug, i),
                  "url": "%s/repos/%s/issues/%d" % (self.base, slug, i["number"]),
                  "repository_url": "%s/repos/%s" % (self.base, slug), "comments": len(i["comments"]),
                  "sub_issues_summary": {"total": len(i["sub_issues"]), "completed": 0, "percent_completed": 0}})
        return r

    def pull(self, slug, r, p):
        head_sha = r["refs"].get(p["head"], sha_of(slug, p["head"]))
        return {"number": p["number"], "id": 200000 + p["number"], "node_id": "PR_%s_%d" % (slug.replace("/", "_"), p["number"]),
                "title": p["title"], "body": p["body"], "state": p["state"], "draft": p["draft"], "merged": p["merged"],
                "html_url": "https://github.com/%s/pull/%d" % (slug, p["number"]),
                "user": {"login": p["user"]}, "labels": [{"name": l} for l in p["labels"]],
                "assignees": [{"login": a} for a in p.get("assignees", [])], "comments": len(p["comments"]),
                "head": {"ref": p["head"], "sha": head_sha, "repo": {"full_name": slug}},
                "base": {"ref": p["base"], "sha": r["refs"].get(p["base"], ""), "repo": {"full_name": slug}},
                "mergeable": p["state"] == "open", "mergeable_state": "clean" if p["state"] == "open" else "unknown",
                "additions": 1, "deletions": 0, "changed_files": 1, "commits": 1,
                "created_at": p["created_at"], "updated_at": p["updated_at"], "closed_at": p["closed_at"],
                "merged_at": p["merged_at"]}

    def pull_node(self, slug, r, p):
        """A pull request as Loft's GraphQL query (prs.rs PR_FIELDS) reads it."""
        rest = self.pull(slug, r, p)
        state = "MERGED" if p["merged"] else p["state"].upper()
        return {"id": rest["node_id"], "number": p["number"], "title": p["title"], "url": rest["html_url"], "state": state,
                "isDraft": p["draft"], "mergeable": "MERGEABLE" if p["state"] == "open" else "UNKNOWN",
                "mergeStateStatus": "CLEAN" if p["state"] == "open" else "UNKNOWN",
                "headRefName": p["head"], "headRefOid": rest["head"]["sha"], "baseRefName": p["base"],
                "author": {"login": p["user"]}, "additions": 1, "deletions": 0, "changedFiles": 1,
                "commits": {"totalCount": 1}, "comments": {"totalCount": len(p["comments"])}, "reviewThreads": {"totalCount": 0},
                "mergedBy": {"login": p["user"]} if p["merged"] else None, "mergedAt": p["merged_at"], "closedAt": p["closed_at"],
                "createdAt": p["created_at"], "repository": {"nameWithOwner": slug},
                "labels": {"nodes": [{"name": l} for l in p["labels"]]},
                "baseRepository": {"squashMergeAllowed": True, "mergeCommitAllowed": True, "rebaseMergeAllowed": True},
                "baseRef": {"compare": {"behindBy": 0}},
                "last": {"nodes": [{"commit": {"statusCheckRollup": None}}]}}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    store = None
    api = None
    dir = None
    remotes = None

    def log_message(self, *a):
        pass

    def reply(self, status, body):
        b = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)
        return status

    def handle_any(self):
        n = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(n) if n else b""
        try:
            body = json.loads(raw) if raw else None
        except ValueError:
            body = None
        url = urlsplit(self.path)
        path, query = unquote(url.path), parse_qs(url.query)
        with LOCK:
            status = self.fault(path) or self.route(self.command, path, query, body)
            with open(os.path.join(self.dir, "requests.log"), "a") as f:
                f.write(json.dumps({"method": self.command, "path": self.path, "body": body, "status": status}) + "\n")

    do_GET = do_POST = do_PATCH = do_PUT = do_DELETE = handle_any

    def fault(self, path):
        file = os.path.join(self.dir, "faults.json")
        if not os.path.exists(file):
            return None
        try:
            with open(file) as f:
                faults = json.load(f)
        except ValueError:
            return None
        for f in faults:
            if f.get("method", "*") in ("*", self.command) and fnmatch.fnmatchcase(path, f.get("path", "*")) and f.get("times", 1) != 0:
                if "times" in f:
                    f["times"] -= 1
                    with open(file, "w") as out:
                        json.dump(faults, out, indent=1)
                return self.reply(f.get("status", 500), f.get("body", {"message": "Fault from faults.json"}))
        return None

    def route(self, method, path, query, body):
        s = self.store.load()
        if path == "/user" and method == "GET":
            return self.reply(200, {"login": s["user"], "id": 1, "type": "User", "name": s["user"]})
        if path == "/graphql" and method == "POST":
            return self.graphql(s, (body or {}).get("query", ""), (body or {}).get("variables") or {})
        m = re.match(r"^/repos/([^/]+/[^/]+)(/.*)?$", path)
        if not m or m.group(1) not in s["repos"]:
            return self.reply(404, {"message": "Not Found"})
        slug, rest, r = m.group(1), m.group(2) or "", s["repos"][m.group(1)]
        changed, answer = self.repo_route(method, slug, rest, query, body or {}, r, s["user"])
        if changed:
            self.store.save(s)
        return self.reply(*answer)

    def repo_route(self, method, slug, rest, q, b, r, user):
        """(whether the state changed, (status, body)) for a /repos/<slug><rest> request."""
        api = self.api
        one = lambda k: (q.get(k) or [""])[0]
        issue_m = re.match(r"^/issues/(\d+)(/.*)?$", rest)
        pull_m = re.match(r"^/pulls/(\d+)(/.*)?$", rest)
        if issue_m and issue_m.group(1) not in r["issues"] and issue_m.group(1) in r["pulls"]:
            return self.pull_as_issue(method, slug, rest, q, b, r, r["pulls"][issue_m.group(1)], user)
        if method == "GET":
            if rest == "":
                return False, (200, api.repo(slug, r))
            if rest == "/issues":
                state, labels = one("state") or "open", [l for l in one("labels").split(",") if l]
                out = [i for i in r["issues"].values() if state == "all" or i["state"] == state]
                out = [i for i in out if all(l in [x["name"] for x in i["labels"]] for l in labels)]
                if one("assignee") and one("assignee") not in ("*", "none"):
                    out = [i for i in out if one("assignee") in [a["login"] for a in i["assignees"]]]
                if one("since"):
                    out = [i for i in out if i["updated_at"] >= one("since")]
                return False, (200, [api.issue(slug, i) for i in sorted(out, key=lambda i: -i["number"])])
            if issue_m:
                i = r["issues"].get(issue_m.group(1))
                if not i:
                    return False, (404, {"message": "Not Found"})
                sub = issue_m.group(2) or ""
                if sub == "":
                    return False, (200, api.issue(slug, i))
                if sub == "/sub_issues":
                    return False, (200, [api.issue(slug, r["issues"][str(k)]) for k in i["sub_issues"] if str(k) in r["issues"]])
                if sub == "/dependencies/blocked_by" or sub == "/blocked_by":
                    return False, (200, [api.issue(slug, r["issues"][str(k)]) for k in i["blocked_by"] if str(k) in r["issues"]])
                if sub == "/comments":
                    return False, (200, i["comments"])
                if sub == "/labels":
                    return False, (200, i["labels"])
                return False, (200, [])
            if rest == "/pulls":
                state = one("state") or "open"
                out = [p for p in r["pulls"].values() if state == "all" or p["state"] == state]
                if one("head"):
                    out = [p for p in out if p["head"] == one("head").split(":")[-1]]
                return False, (200, [api.pull(slug, r, p) for p in sorted(out, key=lambda p: -p["number"])])
            if pull_m:
                p = r["pulls"].get(pull_m.group(1))
                if not p:
                    return False, (404, {"message": "Not Found"})
                if not pull_m.group(2):
                    return False, (200, api.pull(slug, r, p))
                if pull_m.group(2) == "/merge":
                    return False, ((204, {}) if p["merged"] else (404, {"message": "Not Found"}))
                return False, (200, [])
            if rest.startswith("/git/ref/heads/") or rest.startswith("/git/refs/heads/"):
                ref = rest.split("/heads/", 1)[1]
                if ref in r["refs"]:
                    return False, (200, {"ref": "refs/heads/" + ref, "object": {"sha": r["refs"][ref], "type": "commit"}})
                return False, (404, {"message": "Not Found"})
            if rest == "/branches":
                return False, (200, [{"name": k, "commit": {"sha": v}} for k, v in r["refs"].items()])
            if rest.startswith("/branches/"):
                ref = rest[len("/branches/"):]
                if ref in r["refs"]:
                    return False, (200, {"name": ref, "commit": {"sha": r["refs"][ref]}, "protected": False})
                return False, (404, {"message": "Branch not found"})
            if rest.startswith("/contents/"):
                path = rest[len("/contents/"):]
                pushed = self.pushed(slug, one("ref") or r["default_branch"], path)
                if pushed is not None:
                    return False, (200, {"type": "file", "name": path.rsplit("/", 1)[-1], "path": path, "sha": sha_of(slug, path, pushed.decode("utf-8", "replace")),
                                         "encoding": "base64", "content": base64.b64encode(pushed).decode(), "size": len(pushed)})
                if path in r["files"]:
                    text = r["files"][path].encode()
                    return False, (200, {"type": "file", "name": path.rsplit("/", 1)[-1], "path": path, "sha": sha_of(slug, path, r["files"][path]),
                                         "encoding": "base64", "content": base64.b64encode(text).decode(), "size": len(text)})
                inside = [p for p in r["files"] if p.startswith(path.rstrip("/") + "/")]
                if inside:
                    return False, (200, [{"type": "file", "name": p.rsplit("/", 1)[-1], "path": p} for p in inside])
                return False, (404, {"message": "Not Found"})
            if rest.startswith("/compare/"):
                return False, (200, {"status": "identical", "ahead_by": 0, "behind_by": 0, "total_commits": 0, "commits": [], "files": []})
            if rest.startswith("/git/commits/") or re.match(r"^/commits/[^/]+$", rest):
                sha = rest.rsplit("/", 1)[1]
                return False, (200, {"sha": sha, "tree": {"sha": sha_of(sha, "tree")}, "parents": [],
                                     "commit": {"message": "", "author": {"name": user, "date": NOW}, "committer": {"date": NOW}}})
            if rest.endswith("/check-runs"):
                return False, (200, {"total_count": 0, "check_runs": []})
            if rest.endswith("/status"):
                return False, (200, {"state": "pending", "total_count": 0, "statuses": []})
            if rest == "/actions/runs":
                return False, (200, {"total_count": 0, "workflow_runs": []})
            if rest == "/actions/workflows":
                return False, (200, {"total_count": 0, "workflows": []})
            if rest == "/labels":
                return False, (200, [{"name": l} for l in r["labels"]])
            # Lists Loft reads that this fake keeps empty (commits, events, reviews, files, ...).
            if rest.endswith(("s", "/timeline")):
                return False, (200, [])
            return False, (404, {"message": "Not Found"})

        if method == "POST" and rest == "/issues":
            n = r["next"]
            r["next"] += 1
            i = issue_of(slug, {"number": n, "title": b.get("title", ""), "body": b.get("body", ""), "labels": b.get("labels", []),
                                "assignees": b.get("assignees", []), "created_at": now(), "updated_at": now()}, user)
            r["issues"][str(n)] = i
            return True, (201, api.issue(slug, i))
        if issue_m:
            i = r["issues"].get(issue_m.group(1))
            if not i:
                return False, (404, {"message": "Not Found"})
            sub = issue_m.group(2) or ""
            i["updated_at"] = now()
            if method == "PATCH" and sub == "":
                for k in ("title", "body"):
                    if k in b:
                        i[k] = b[k]
                if "state" in b:
                    i["state"] = b["state"]
                    i["closed_at"] = now() if b["state"] == "closed" else None
                if "labels" in b:
                    i["labels"] = [{"name": l if isinstance(l, str) else l.get("name")} for l in b["labels"]]
                if "assignees" in b:
                    i["assignees"] = [{"login": a} for a in b["assignees"]]
                return True, (200, api.issue(slug, i))
            if sub == "/labels" and method in ("POST", "PUT"):
                names = [l if isinstance(l, str) else l.get("name") for l in b.get("labels", [])]
                if method == "PUT":
                    i["labels"] = []
                for l in names:
                    if l not in [x["name"] for x in i["labels"]]:
                        i["labels"].append({"name": l})
                return True, (200, i["labels"])
            if sub.startswith("/labels/") and method == "DELETE":
                name = sub[len("/labels/"):]
                i["labels"] = [x for x in i["labels"] if x["name"] != name]
                return True, (200, i["labels"])
            if sub == "/assignees" and method in ("POST", "DELETE"):
                logins = b.get("assignees", [])
                keep = [a for a in i["assignees"] if a["login"] not in logins]
                i["assignees"] = keep + ([{"login": a} for a in logins] if method == "POST" else [])
                return True, (201 if method == "POST" else 200, api.issue(slug, i))
            if sub == "/comments" and method == "POST":
                c = {"id": int(time.time() * 1000) % 10**9, "body": b.get("body", ""), "user": {"login": user},
                     "html_url": "%s#issuecomment-%d" % (api.page(slug, i), len(i["comments"]) + 1),
                     "created_at": now(), "updated_at": now()}
                i["comments"].append(c)
                return True, (201, c)
            if sub == "/sub_issues" and method == "POST":
                child = next((x for x in r["issues"].values() if x["id"] == b.get("sub_issue_id")), None)
                if child and child["number"] not in i["sub_issues"]:
                    i["sub_issues"].append(child["number"])
                return True, (201, api.issue(slug, i))
            if sub in ("/dependencies/blocked_by", "/blocked_by") and method == "POST":
                other = next((x for x in r["issues"].values() if x["id"] == b.get("issue_id")), None)
                if other and other["number"] not in i["blocked_by"]:
                    i["blocked_by"].append(other["number"])
                return True, (201, api.issue(slug, i))
            return False, (404, {"message": "Not Found"})
        if method == "POST" and rest == "/pulls":
            n = r["next"]
            r["next"] += 1
            p = pull_of(slug, {"number": n, "title": b.get("title", ""), "body": b.get("body", ""), "head": b.get("head", "").split(":")[-1],
                               "base": b.get("base", r["default_branch"]), "draft": b.get("draft", False),
                               "created_at": now(), "updated_at": now()}, user, r)
            r["pulls"][str(n)] = p
            return True, (201, api.pull(slug, r, p))
        if pull_m:
            p = r["pulls"].get(pull_m.group(1))
            if not p:
                return False, (404, {"message": "Not Found"})
            p["updated_at"] = now()
            if method == "PATCH" and not pull_m.group(2):
                for k in ("title", "body", "base"):
                    if k in b:
                        p[k] = b[k]
                if "state" in b:
                    p["state"] = b["state"]
                    p["closed_at"] = now() if b["state"] == "closed" else None
                return True, (200, api.pull(slug, r, p))
            if method == "PUT" and pull_m.group(2) == "/merge":
                p.update(state="closed", merged=True, merged_at=now(), closed_at=now())
                r["refs"][p["base"]] = sha_of(slug, p["base"], p["number"], "merged")
                return True, (200, {"merged": True, "sha": r["refs"][p["base"]], "message": "Pull Request successfully merged"})
            return False, (200, [])
        if method == "POST" and rest == "/git/refs":
            r["refs"][b.get("ref", "").replace("refs/heads/", "")] = b.get("sha", "")
            return True, (201, {"ref": b.get("ref"), "object": {"sha": b.get("sha"), "type": "commit"}})
        if rest.startswith("/git/refs/heads/") and method in ("PATCH", "DELETE"):
            ref = rest[len("/git/refs/heads/"):]
            if method == "DELETE":
                r["refs"].pop(ref, None)
                return True, (204, {})
            r["refs"][ref] = b.get("sha", "")
            return True, (200, {"ref": "refs/heads/" + ref, "object": {"sha": b.get("sha"), "type": "commit"}})
        if method == "POST" and rest in ("/git/commits", "/git/trees", "/git/blobs"):
            sha = sha_of(rest, b)
            return False, (201, {"sha": sha, "tree": {"sha": sha_of(sha, "tree")}, "parents": [], "url": ""})
        if method == "PUT" and rest.startswith("/contents/"):
            path = rest[len("/contents/"):]
            r["files"][path] = base64.b64decode(b.get("content", "")).decode("utf-8", "replace")
            return True, (201, {"content": {"path": path, "sha": sha_of(slug, path, r["files"][path])}, "commit": {"sha": sha_of(path, now())}})
        if method == "POST" and rest == "/labels":
            if b.get("name") and b["name"] not in r["labels"]:
                r["labels"].append(b["name"])
            return True, (201, {"name": b.get("name"), "color": b.get("color", "ededed")})
        if method == "POST" and rest.startswith("/actions/"):
            return False, (201, {})
        if method == "POST" and rest.startswith("/statuses/"):
            return False, (201, {"state": b.get("state"), "context": b.get("context", "default"), "description": b.get("description"),
                                 "target_url": b.get("target_url"), "created_at": now(), "updated_at": now()})
        return False, (404, {"message": "Not Found"})

    def pull_as_issue(self, method, slug, rest, q, b, r, p, user):
        """GitHub also takes a pull request's number in an issue's comments, labels and assignees calls: they answer
        as for an issue, and what they change is kept on the pull request `p`."""
        if not re.search(r"^/issues/\d+/(comments|labels|labels/.+|assignees)$", rest):
            return False, (404, {"message": "Not Found"})
        i = issue_of(slug, dict(p, author=p["user"]), user)
        i.update(id=200000 + p["number"], comments=p["comments"], pull_request={"url": "%s/repos/%s/pulls/%d" % (self.api.base, slug, p["number"])})
        changed, answer = self.repo_route(method, slug, rest, q, b, dict(r, issues={str(p["number"]): i}), user)
        if changed:
            p.update(labels=[l["name"] for l in i["labels"]], assignees=[a["login"] for a in i["assignees"]], updated_at=i["updated_at"])
        return changed, answer

    def pushed(self, slug, ref, path):
        """The bytes of `path` at `ref` in the repo's bare remote under --remotes, or None."""
        if not self.remotes or ref.startswith("-") or not path or path.startswith("-"):
            return None
        bare = os.path.join(self.remotes, slug + ".git")
        if not os.path.isdir(bare):
            return None
        out = subprocess.run(["git", "--git-dir", bare, "cat-file", "blob", "%s:%s" % (ref, path)], capture_output=True)
        return out.stdout if out.returncode == 0 else None

    def graphql(self, s, query, variables):
        """The queries Loft sends: pull requests by alias (`p0: repository(owner:, name:) { pullRequest(number:) }`),
        the Pull requests page's searches, and the draft/ready mutations. Anything else gets empty data."""
        data, errors, changed = {}, [], False
        for alias, owner, name, number in re.findall(r'(\w+)\s*:\s*repository\(\s*owner:\s*"([^"]+)"\s*,\s*name:\s*"([^"]+)"\s*\)\s*\{\s*pullRequest\(\s*number:\s*(\d+)', query):
            slug = "%s/%s" % (owner, name)
            r = s["repos"].get(slug)
            p = r and r["pulls"].get(number)
            if p:
                data[alias] = {"pullRequest": self.api.pull_node(slug, r, p)}
            else:
                data[alias] = {"pullRequest": None}
                errors.append({"type": "NOT_FOUND", "path": [alias, "pullRequest"], "message": "Could not resolve to a PullRequest with the number of %s." % number})
        for alias in re.findall(r"(\w+)\s*:\s*search\(", query):
            data[alias] = {"nodes": [], "issueCount": 0}
        for mutation, draft in (("markPullRequestReadyForReview", False), ("convertPullRequestToDraft", True)):
            if mutation in query:
                node = str(variables.get("id", ""))
                for slug, r in s["repos"].items():
                    for p in r["pulls"].values():
                        if self.api.pull(slug, r, p)["node_id"] == node:
                            p["draft"], changed = draft, True
                data[mutation] = {"pullRequest": {"isDraft": draft}}
        if changed:
            self.store.save(s)
        return self.reply(200, dict({"data": data}, **({"errors": errors} if errors else {})))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", required=True)
    ap.add_argument("--seed", required=True)
    ap.add_argument("--port-file", required=True)
    ap.add_argument("--remotes")
    a = ap.parse_args()
    os.makedirs(a.dir, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = server.server_address[1]
    Handler.store, Handler.api, Handler.dir, Handler.remotes = Store(a.dir, a.seed), Api("http://127.0.0.1:%d" % port), a.dir, a.remotes
    with open(a.port_file + ".tmp", "w") as f:
        f.write(str(port))
    os.replace(a.port_file + ".tmp", a.port_file)
    server.serve_forever()


if __name__ == "__main__":
    main()
