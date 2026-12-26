// Loft Recap's video (#1296): the frames match the app's story. Each card for its own time, the number counting up as the
// app's does, the one transition as `.recap-in` in index.css. Drawn on a fake 2D context that notes what's written.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createServer, type ViteDevServer } from "vite";

let vite: ViteDevServer;
let video: typeof import("../src/lib/recapVideo.ts");
let recap: typeof import("../src/lib/recap.ts");
let countUpAt: (target: number, elapsed: number) => number;
before(async () => {
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  video = (await vite.ssrLoadModule("/src/lib/recapVideo.ts")) as typeof video;
  recap = (await vite.ssrLoadModule("/src/lib/recap.ts")) as typeof recap;
  ({ countUpAt } = await vite.ssrLoadModule("/src/hooks/useCountUp.ts"));
});
after(() => vite.close());

/** Made-up stickers, told apart by their colour; the second is the Lead's. */
const face = (i: number) => ({ svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="#${String(i).padStart(6, "0")}"/></svg>`, lead: i === 1 });
const team = (n: number) => Array.from({ length: n }, (_, i) => face(i));

const W = {
  period: "2w" as const,
  from: "2026-12-07T15:00:00+00:00",
  to: "2026-12-21T15:00:00+00:00",
  runs: 412,
  runs_from: "2026-12-07T15:00:00+00:00",
  busiest_day: { date: "2026-12-15", runs: 58 },
  prs_opened: 64,
  prs_merged: 51,
  issues_done: 37,
  memories: 120,
  agents: 9,
  teams: 2,
  top_agent: { name: "Kiln Dev", count: 140, sticker: face(0) },
  stickers: team(9),
  top_project: { name: "kiln", count: 33 },
  github: null,
};

test("each card shows for its own time, as in the app, and the last one ends the video", () => {
  const cards = recap.cards(W);
  assert.equal(video.videoMs(cards), 3000 * 7 + 5000 * 2);
  let start = 0;
  cards.forEach((c, i) => {
    assert.deepEqual(video.frameAt(cards, start), { at: i, elapsed: 0 }, `${c.key} comes in at ${start} ms`);
    if (i > 0) assert.deepEqual(video.frameAt(cards, start - 1), { at: i - 1, elapsed: cards[i - 1].ms - 1 });
    start += c.ms;
  });
  assert.deepEqual(video.frameAt(cards, start), { at: cards.length - 1, elapsed: 3000 }, "the summary holds to the end");
});

test("the transition is the app's: .recap-in's time, curve and distance", () => {
  const css = readFileSync("src/index.css", "utf8");
  const rule = css.match(/\.recap-in\s*\{\s*animation:\s*recap-in\s+(\d+)ms\s+cubic-bezier\(([^)]+)\)/)!;
  assert.equal(Number(rule[1]), video.SLIDE_MS);
  assert.deepEqual(rule[2].split(",").map(Number), [...video.SLIDE_EASE]);
  assert.equal(Number(css.match(/@keyframes recap-in\s*\{\s*from\s*\{\s*opacity:\s*0;\s*transform:\s*translateX\((\d+)px\)/)![1]), video.SLIDE_PX);
  assert.deepEqual(video.slideAt(0), { dx: 24, opacity: 0 });
  assert.deepEqual(video.slideAt(450), { dx: 0, opacity: 1 });
  // A straight line stays straight, and this curve is ease-out: most of the move is over halfway in.
  for (const x of [0.1, 0.5, 0.9]) assert.ok(Math.abs(video.bezier([0, 0, 1, 1], x) - x) < 1e-9);
  assert.ok(video.slideAt(225).opacity > 0.8);
});

/** A 2D context that notes each text it's asked to write, with the alpha and the slide it's written at. */
function fakeContext() {
  const written: { text: string; alpha: number; dx: number }[] = [];
  let dx = 0;
  const ctx: any = {
    globalAlpha: 1,
    setTransform: () => (dx = 0),
    translate: (x: number) => (dx += x),
    fillText(text: string) {
      written.push({ text, alpha: this.globalAlpha, dx });
    },
    measureText: (s: string) => ({ width: s.length * 8, fontBoundingBoxAscent: 8, fontBoundingBoxDescent: 2 }),
  };
  for (const k of ["fillRect", "beginPath", "roundRect", "fill", "save", "restore", "clip"]) ctx[k] = () => {};
  return { ctx, written };
}

const LOOK = { bg: "#121316", fg: "#eceae4", fg2: "#a9a8a3", fg3: "#85857f", accent: "#c8f26d", sans: "Geist", mono: "Geist Mono", serif: "Instrument Serif" };

test("each frame writes the card's number as the app counts it up, sliding in, under the label that stays put", () => {
  const cards = recap.cards(W);
  const frame = (t: number) => {
    const { ctx, written } = fakeContext();
    video.drawFrame(ctx, cards, "Last 2 weeks", t, LOOK);
    return written;
  };
  for (const [t, at, value, elapsed] of [
    [0, 0, 412, 0],
    [350, 0, 412, 350],
    [2999, 0, 412, 2999],
    [3000, 1, 58, 0],
    [3200, 1, 58, 200],
  ] as const) {
    const w = frame(t);
    // The label first, letter by letter, still and whole; then the content.
    const LABEL = "LOFT RECAP · LAST 2 WEEKS";
    const label = w.slice(0, [...LABEL].length);
    assert.equal(label.map((x) => x.text).join(""), LABEL, `${t} ms: the label`);
    assert.ok(label.every((x) => x.dx === 0 && x.alpha === 1), `${t} ms: the label doesn't move`);
    const [big, line] = w.slice(label.length);
    const { dx, opacity } = video.slideAt(elapsed);
    assert.equal(big.text, recap.num(countUpAt(value, elapsed)), `${t} ms: ${cards[at].key}'s number`);
    assert.deepEqual([big.dx, big.alpha, line.dx, line.alpha], [dx, opacity, dx, opacity], `${t} ms: the content slides in`);
    assert.equal(line.text, cards[at].line);
  }
  // A name wraps between words to the card's width and stays whole.
  const named = frame(28_000 - 1);
  assert.ok(named.some((x) => x.text === "kiln") && named.some((x) => x.text === "your top project"));
});

test("a long name breaks after a hyphen or a slash, as the app's card does, before it breaks between letters", () => {
  // 8 px a letter on a 379.5 px wide card: 47 letters a line.
  const name = "kiln-storefront-checkout-web/payments-service-gateway-eu";
  const lines = (value: string) => {
    const { ctx, written } = fakeContext();
    video.drawFrame(ctx, [{ key: "project", value, line: "your top project", ms: 5000 }], "Last 2 weeks", 4000, LOOK);
    return written.slice([..."LOFT RECAP · LAST 2 WEEKS"].length, -1).map((x) => x.text);
  };
  assert.deepEqual(lines(name), ["kiln-storefront-checkout-web/payments-service-", "gateway-eu"]);
  // A piece too wide for a line still breaks between letters.
  assert.deepEqual(lines("x".repeat(50)), ["x".repeat(47), "xxx"]);
});

test("the square cut (#1297) fills a 1080×1080 frame, and every card's content stays inside it, the longest names too", () => {
  assert.deepEqual([video.SQUARE.w, video.SQUARE.h, video.STORY.w, video.STORY.h], [1080, 1080, 1080, 1920]);
  // Letters as wide as half their size and as tall as the font, so a 60 px name takes far more room than an 11 px label.
  const sized = () => {
    const f = fakeContext();
    const at: { text: string; x: number; top: number; bottom: number; right: number }[] = [];
    let scale = 0;
    Object.assign(f.ctx, {
      setTransform: (a: number) => (scale = a),
      measureText(this: any, s: string) {
        const px = Number(this.font.match(/(\d+)px/)[1]);
        return { width: [...s].length * px * 0.5, fontBoundingBoxAscent: px * 0.8, fontBoundingBoxDescent: px * 0.2 };
      },
      fillText(this: any, text: string, x: number, y: number) {
        const px = Number(this.font.match(/(\d+)px/)[1]);
        at.push({ text, x, top: y - px * 0.8, bottom: y + px * 0.2, right: x + [...text].length * px * 0.5 });
      },
      fillRect(_x: number, _y: number, w: number, h: number) {
        if (w > 500) assert.deepEqual([w * scale, h * scale], [1080, 1080], "the background fills the frame");
      },
    });
    return { ctx: f.ctx, at };
  };
  // A private project's name is cut to 60 letters (recap.rs), and an agent's line names it again.
  const long = "a-very-long-private-project-name-for-a-client-of-the-studio";
  const cards = [
    ...recap.cards({ ...W, busiest_day: null, runs_from: "2026-12-10T12:00:00+00:00", top_agent: { name: `An agent on ${long}`, count: 1234, sticker: face(0) } }),
    { key: "project", value: long, line: "your top project", sub: "33 issues done.", ms: 5000 },
  ];
  for (const card of cards) {
    const { ctx, at } = sized();
    video.drawFrame(ctx, [card], "Last 12 months", 4000, LOOK, video.SQUARE);
    assert.ok(at.length > [..."LOFT RECAP · LAST 12 MONTHS"].length, `${card.key}: its content is drawn`);
    for (const w of at) {
      assert.ok(w.x >= 24 && w.right <= 540 - 24, `${card.key}: "${w.text}" fits the width`);
      assert.ok(w.top >= 24 && w.bottom <= 540 - 24, `${card.key}: "${w.text}" fits the height (${w.top}..${w.bottom})`);
    }
  }
});
