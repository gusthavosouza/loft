// Run from backend/ by loft-ci.toml. Cargo names the exact app it built (or reused) for
// the integration tests. A warm checkout can also contain old builds and the voice build.
import { linkSync, mkdirSync, rmSync } from 'node:fs';
import { createInterface } from 'node:readline';

// Only this script owns the staging directory. Clear it before reading a new run,
// even if Cargo reports no executable. A missing output is safer than a stale one.
const dir = 'target/loft-ci-review';
rmSync(dir, { recursive: true, force: true });

let app;
let finished = false;
for await (const line of createInterface({ input: process.stdin })) {
  // Cargo renders diagnostics on stderr. Keep the test log searchable by ci_run.
  let msg;
  if (!finished && line.startsWith('{')) {
    try { msg = JSON.parse(line); } catch { /* ordinary output */ }
  }
  if (!msg?.reason) {
    console.log(line);
    continue;
  }
  if (msg.reason === 'compiler-artifact' && msg.target.name === 'loft' &&
      msg.target.kind.includes('bin') && !msg.profile.test && msg.executable) {
    app = msg.executable;
  }
  if (msg.reason === 'build-finished') finished = msg.success;
}

// A hard link stages just the app without another copy. Loft CI takes its own snapshot
// only if the whole pipeline passed, before the voice check can replace the executable.
if (finished && app) {
  try {
    mkdirSync(dir, { recursive: true });
    linkSync(app, `${dir}/${process.platform === 'win32' ? 'loft.exe' : 'loft'}`);
  } catch (err) {
    // CI output is optional. A missing file is reported by ci_run and allows a local build.
    console.warn(`Couldn't save the app for review: ${err.message}`);
  }
}
