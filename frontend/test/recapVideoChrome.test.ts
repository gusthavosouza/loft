// Loft Recap's video (#1296) in a real browser: headless Chrome, driven over the DevTools protocol (Node's own WebSocket,
// no new dependency), records a short made-up story with `recordRecap`, as the 9:16 story and as the square cut (#1297), and
// the test checks each file: an MP4 with a video track and no sound, 1080×1920 or 1080×1080, as long as its cards, and that
// it plays. Skipped where there's no Chrome.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { build } from "vite";

const CHROMES = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium", "/usr/bin/chromium-browser"];
const chrome = CHROMES.find((p) => p && existsSync(p));

/** `recordRecap` and its helpers bundled for the page, as `RecapVideo`. */
async function bundle(): Promise<string> {
  const out = await build({
    configFile: false,
    logLevel: "silent",
    // useCountUp brings React along, which reads NODE_ENV.
    define: { "process.env.NODE_ENV": '"production"' },
    build: { write: false, minify: false, lib: { entry: "src/lib/recapVideo.ts", formats: ["iife"], name: "RecapVideo", fileName: "recapVideo" } },
  });
  const chunk = (Array.isArray(out) ? out[0] : out) as { output: { code?: string }[] };
  return chunk.output[0].code!;
}

/** A headless Chrome on a blank page, and `run` to evaluate an expression there (awaited, by value). */
async function openChrome(path: string) {
  const dir = mkdtempSync(join(tmpdir(), "loft-recap-chrome-"));
  const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${dir}`, "--autoplay-policy=no-user-gesture-required", "--no-first-run", "--no-default-browser-check", "about:blank"];
  if (process.platform === "linux") args.unshift("--no-sandbox");
  const proc = spawn(path, args, { stdio: ["ignore", "ignore", "pipe"] });
  const port = await new Promise<string>((ok, fail) => {
    let err = "";
    proc.stderr!.on("data", (d) => {
      err += d;
      const m = err.match(/DevTools listening on ws:\/\/[^:]+:(\d+)\//);
      if (m) ok(m[1]);
    });
    proc.on("exit", () => fail(new Error(`Chrome quit: ${err}`)));
  });
  const pages = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()) as { type: string; webSocketDebuggerUrl: string }[];
  const ws = new WebSocket(pages.find((p) => p.type === "page")!.webSocketDebuggerUrl);
  await new Promise((ok) => ws.addEventListener("open", ok, { once: true }));
  let id = 0;
  const waiting = new Map<number, (m: any) => void>();
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(String(e.data));
    waiting.get(m.id)?.(m);
  });
  const run = async (expression: string) => {
    const m = await new Promise<any>((ok) => {
      waiting.set(++id, ok);
      ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
    });
    if (m.result.exceptionDetails) throw new Error(m.result.exceptionDetails.exception?.description ?? m.result.exceptionDetails.text);
    return m.result.result.value;
  };
  const close = async () => {
    ws.close();
    const gone = new Promise((ok) => proc.once("exit", ok));
    proc.kill();
    await gone;
    rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
  };
  return { run, close };
}

/** The app's colours and fonts, from index.css, so the page draws what the app would. */
const tokens = () => Object.fromEntries([...readFileSync("src/index.css", "utf8").matchAll(/^\s*(--(?:color|font)-[\w-]+):\s*([^;]+);/gm)].map((m) => [m[1], m[2]]));

// Two short made-up cards, 1.2 s each, so the test takes seconds, not the real story's half a minute.
const CARDS = [
  { key: "runs", value: 412, line: "agent runs", ms: 1200 },
  { key: "project", value: "kiln", line: "your top project", sub: "33 pull requests merged.", ms: 1200 },
];

test("Save video records a playable MP4 with no sound, as long as its cards: 1080×1920, and 1080×1080 for the square cut", { skip: !chrome && "no Chrome on this machine", timeout: 60_000 }, async () => {
  const code = await bundle();
  const { run, close } = await openChrome(chrome!);
  try {
    await run(code);
    await run(`for (const [k, v] of Object.entries(${JSON.stringify(tokens())})) document.documentElement.style.setProperty(k, v)`);
    for (const [shape, size] of [["STORY", [1080, 1920]], ["SQUARE", [1080, 1080]]] as const) {
      const file = await run(`(async () => {
        const canvas = document.body.appendChild(document.createElement("canvas"));
        let calls = 0;
        const blob = await RecapVideo.recordRecap(canvas, ${JSON.stringify(CARDS)}, "Last 2 weeks", { onProgress: () => calls++, shape: RecapVideo.${shape} });
        const bytes = new Uint8Array(await blob.arrayBuffer());
        let bin = "";
        for (const b of bytes) bin += String.fromCharCode(b);
        const video = document.createElement("video");
        video.muted = true;
        video.src = URL.createObjectURL(blob);
        await new Promise((ok, fail) => { video.onloadedmetadata = ok; video.onerror = () => fail(new Error("the video doesn't load")); });
        // A recorder that wrote no length up front gives Infinity until the player has looked to the end.
        if (!Number.isFinite(video.duration)) {
          video.currentTime = 1e9;
          await new Promise((ok) => (video.ondurationchange = () => Number.isFinite(video.duration) && ok()));
          video.currentTime = 0;
        }
        await video.play();
        await new Promise((ok) => (video.ontimeupdate = () => video.currentTime > 0.3 && ok()));
        return { type: blob.type, size: blob.size, head: btoa(bin.slice(0, 64)), sound: bin.includes("soun"), picture: bin.includes("vide"), width: video.videoWidth, height: video.videoHeight, duration: video.duration, played: video.currentTime, calls };
      })()`);
      assert.equal(file.type, "video/mp4", shape);
      assert.ok(file.size > 30_000, `${shape}: a real video, not an empty file (${file.size} bytes)`);
      assert.equal(Buffer.from(file.head, "base64").subarray(4, 8).toString(), "ftyp", `${shape}: an MP4 file`);
      assert.ok(file.picture, `${shape}: a video track`);
      assert.ok(!file.sound, `${shape}: no audio track`);
      assert.deepEqual([file.width, file.height], size, shape);
      assert.ok(Math.abs(file.duration - 2.4) < 0.4, `${shape}: as long as its two cards, 2.4 s (${file.duration} s)`);
      assert.ok(file.played > 0.3, `${shape}: it plays`);
      assert.ok(file.calls > 20, `${shape}: progress was reported as it recorded`);
    }
  } finally {
    await close();
  }
});
