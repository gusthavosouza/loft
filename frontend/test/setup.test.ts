// The test command's fixed language and time zone (setup.ts), and the app's own dates without it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { fmtDateTime } from "../src/lib/time.ts";

const AT = "2026-11-23T12:30:00Z";

/** What `code` prints in a new Node on a machine set to Brazilian Portuguese and Tokyo's time. */
function inPortuguese(code: string, ...flags: string[]): string {
  const env = { ...process.env, LANG: "pt_BR.UTF-8", LC_ALL: "pt_BR.UTF-8", TZ: "Asia/Tokyo" };
  delete (env as NodeJS.ProcessEnv).NODE_TEST_CONTEXT;
  const r = spawnSync(process.execPath, ["--experimental-strip-types", ...flags, "--input-type=module", "-e", code], { cwd: fileURLToPath(new URL("..", import.meta.url)), env, encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}

const PAGE_DATE = `import { fmtDateTime } from "./src/lib/time.ts"; console.log(fmtDateTime("${AT}"));`;

test("dates, numbers and sorting with no locale are en-US, in UTC", () => {
  assert.match(fmtDateTime(AT), /^Nov 23, 2026,? 12:30\sPM$/);
  assert.equal((1234.5).toLocaleString(), "1,234.5");
  const used = new Intl.DateTimeFormat().resolvedOptions();
  assert.deepEqual([used.locale, used.timeZone], ["en-US", "UTC"]);
  assert.ok(new Intl.NumberFormat() instanceof Intl.NumberFormat);
  assert.equal("a".localeCompare("A", undefined, { sensitivity: "base" }), 0);
});

test("a locale the test names is kept", () => {
  assert.match(fmtDateTime(AT, "pt-BR"), /^23 de nov\. de 2026,? 12:30$/);
  assert.equal(new Intl.NumberFormat("de-DE").format(1234.5), "1.234,5");
});

test("setup.ts gives en-US and UTC on a machine in another language and time zone", () => {
  assert.match(inPortuguese(PAGE_DATE, "--import", "./test/setup.ts"), /^Nov 23, 2026,? 12:30\sPM$/);
});

// Windows takes the language from the user's settings, not from LANG.
test("without setup.ts, the app writes dates in the user's language and time zone", { skip: process.platform === "win32" }, () => {
  assert.match(inPortuguese(PAGE_DATE), /^23 de nov\. de 2026,? 21:30$/);
});
