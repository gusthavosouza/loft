// Loft Recap's video (#1296): the story's cards drawn onto a 1080×1920 canvas, or a 1080×1080 one for feeds (#1297), and
// recorded in the browser to a silent MP4, with the app's timing and motion: each card for its `ms`, the number counting up
// as `useCountUp` does, the content sliding in as `.recap-in` does (index.css), the bars filling. No server and no audio
// track.
import { countUpAt } from "../hooks/useCountUp";
import { stickerSvg } from "../components/Sticker";
import { FACE, namePx, num, placeStickers, type Card, type Face } from "./recap";

/** A video's size, the card it's laid out on (in CSS px, with the app's type sizes) before it's scaled up to it, and the top
 *  agent's sticker on that card. */
export type Shape = { w: number; h: number; cardW: number; cardH: number; face: number };
/** The app's 9:16 story card, 760 px tall. */
export const STORY: Shape = { w: 1080, h: 1920, cardW: (760 * 9) / 16, cardH: 760, face: FACE };
/** A square card for feeds: wider than the story's, so names wrap less, and tall enough for every card's content. */
export const SQUARE: Shape = { w: 1080, h: 1080, cardW: 540, cardH: 540, face: 140 };

const PAD = 24;
/** The label row's height: 11 px text at the page's 1.5 line height. */
const LABEL_H = 16.5;
const BODY_TOP = PAD + 3 + 12 + LABEL_H;
const VALUE_H = 112;
/** A name's (or a title's) line height, for its size. */
const nameLine = (card: Card) => namePx(card) * 0.95;
/** Where the value's box starts, in the middle of the body. */
const valueTopOf = (cardH: number) => BODY_TOP + (cardH - PAD - BODY_TOP - VALUE_H) / 2;

/** The one transition between cards, as `.recap-in`: the content fades in from 24 px to the right. */
export const SLIDE_MS = 450;
export const SLIDE_PX = 24;
export const SLIDE_EASE = [0.2, 0.8, 0.2, 1] as const;

/** A CSS cubic-bezier(x1, y1, x2, y2) at `x` (0..1), found by bisection on x. */
export function bezier([x1, y1, x2, y2]: readonly number[], x: number): number {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  const at = (a: number, b: number, t: number) => 3 * (1 - t) ** 2 * t * a + 3 * (1 - t) * t * t * b + t ** 3;
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 40; i++) {
    const t = (lo + hi) / 2;
    if (at(x1, x2, t) < x) lo = t;
    else hi = t;
  }
  return at(y1, y2, (lo + hi) / 2);
}

/** How long the video lasts: every card for its time. */
export const videoMs = (cards: Card[]) => cards.reduce((s, c) => s + c.ms, 0);

/** Which card shows `t` ms into the video, and how long it has shown. */
export function frameAt(cards: Card[], t: number): { at: number; elapsed: number } {
  let start = 0;
  for (let i = 0; i < cards.length - 1; i++) {
    if (t < start + cards[i].ms) return { at: i, elapsed: Math.max(0, t - start) };
    start += cards[i].ms;
  }
  return { at: cards.length - 1, elapsed: Math.max(0, t - start) };
}

/** The card's content `elapsed` ms after it came in: how far it still sits to the right, and how visible it is. */
export function slideAt(elapsed: number): { dx: number; opacity: number } {
  const k = bezier(SLIDE_EASE, elapsed / SLIDE_MS);
  return { dx: SLIDE_PX * (1 - k), opacity: k };
}

/** The colours and fonts of the page, from its CSS variables (index.css), so the video looks like the app. */
export type Look = { bg: string; fg: string; fg2: string; fg3: string; accent: string; sans: string; mono: string; serif: string };

export function lookOf(css: CSSStyleDeclaration): Look {
  const v = (name: string) => css.getPropertyValue(name).trim();
  return { bg: v("--color-ink-850"), fg: v("--color-fg"), fg2: v("--color-fg-2"), fg3: v("--color-fg-3"), accent: v("--color-accent"), sans: v("--font-sans"), mono: v("--font-mono"), serif: v("--font-serif") };
}

/** `text` broken into lines no wider than `width`, between the parts `sep` joins; a part too wide on its own breaks
 *  after a hyphen or a slash, as the browser does, and a piece still too wide between letters (the value's `break-words`). */
function wrap(ctx: CanvasRenderingContext2D, text: string, sep: string, width: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const part of text.split(sep)) {
    const next = line ? line + sep + part : part;
    if (ctx.measureText(next).width <= width) {
      line = next;
      continue;
    }
    if (line) lines.push(line);
    line = "";
    for (const piece of part.match(/[^-/]*[-/]+|[^-/]+/g) ?? []) {
      if (ctx.measureText(line + piece).width <= width) {
        line += piece;
        continue;
      }
      if (line) lines.push(line);
      line = "";
      for (const ch of piece) {
        if (line && ctx.measureText(line + ch).width > width) {
          lines.push(line);
          line = "";
        }
        line += ch;
      }
    }
  }
  if (line) lines.push(line);
  return lines;
}

/** Where the baseline of a line box `lineH` tall sits below its top, as CSS places the font's content area in it. */
function baseline(ctx: CanvasRenderingContext2D, lineH: number): number {
  const m = ctx.measureText("Hg");
  const a = m.fontBoundingBoxAscent ?? m.actualBoundingBoxAscent;
  const d = m.fontBoundingBoxDescent ?? m.actualBoundingBoxDescent;
  return (lineH - (a + d)) / 2 + a;
}

/** Text with the eyebrow's letter spacing, drawn letter by letter where canvas has no `letterSpacing` (older Safari). */
function spaced(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, gap: number) {
  for (const ch of text) {
    ctx.fillText(ch, x, y);
    x += ctx.measureText(ch).width + gap;
  }
}

/** An agent's sticker as an image, its border and shadow included; null when the browser can't draw it. */
async function faceImage(f: Face): Promise<HTMLImageElement | null> {
  try {
    const img = new Image(512, 512);
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(stickerSvg(f.svg, f.lead));
    await img.decode();
    return img;
  } catch {
    return null;
  }
}

/** Each card's stickers drawn once on a clear canvas of `shape`'s size, laid out as in the app: every frame then lays the
 *  whole picture down at once, so it fades in as one and dozens of stickers cost no more than one. */
export async function stickerLayers(cards: Card[], look: Look, shape: Shape): Promise<Map<Card, HTMLCanvasElement>> {
  const layers = new Map<Card, HTMLCanvasElement>();
  for (const card of cards) {
    if (!card.stickers?.length) continue;
    const images = await Promise.all(card.stickers.map(faceImage));
    const layer = document.createElement("canvas");
    layer.width = shape.w;
    layer.height = shape.h;
    const ctx = layer.getContext("2d")!;
    const scale = shape.h / shape.cardH;
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    // The free row: from under the label to 12 px above the value, or above its lines when they outgrow its box.
    ctx.font = `${namePx(card)}px ${look.serif}`;
    const width = shape.cardW - 2 * PAD;
    const over = Math.max(0, wrap(ctx, String(card.value), " ", width).length * nameLine(card) - VALUE_H);
    const { size, at } = placeStickers(card, width, valueTopOf(shape.cardH) - BODY_TOP - 12 - over, shape.face);
    images.forEach((img, i) => img && ctx.drawImage(img, PAD + at[i].x, BODY_TOP + at[i].y, size, size));
    layers.set(card, layer);
  }
  return layers;
}

/** The frame `t` ms into the video, on a canvas of `shape`'s size, with the cards' stickers from `stickerLayers`. */
export function drawFrame(ctx: CanvasRenderingContext2D, cards: Card[], period: string, t: number, look: Look, shape: Shape = STORY, layers?: Map<Card, HTMLCanvasElement>) {
  const { at, elapsed } = frameAt(cards, t);
  const card = cards[at];
  const { cardW, cardH } = shape;
  const scale = shape.h / cardH;
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  ctx.globalAlpha = 1;
  ctx.fillStyle = look.bg;
  ctx.fillRect(0, 0, cardW, cardH);
  // The bars: done ones full, the card's own filling over its time, the next ones at 25%.
  const gap = 4;
  const barW = (cardW - 2 * PAD - gap * (cards.length - 1)) / cards.length;
  cards.forEach((c, i) => {
    const x = PAD + i * (barW + gap);
    ctx.fillStyle = look.fg;
    ctx.globalAlpha = 0.25;
    ctx.beginPath();
    ctx.roundRect(x, PAD, barW, 3, 1.5);
    ctx.fill();
    const fill = i < at ? 1 : i === at ? Math.min(1, elapsed / c.ms) : 0;
    if (fill > 0) {
      ctx.globalAlpha = 1;
      ctx.save();
      ctx.beginPath();
      ctx.roundRect(x, PAD, barW, 3, 1.5);
      ctx.clip();
      ctx.fillRect(x, PAD, barW * fill, 3);
      ctx.restore();
    }
  });
  ctx.globalAlpha = 1;
  ctx.fillStyle = look.fg3;
  ctx.font = `11px ${look.mono}`;
  spaced(ctx, `Loft Recap · ${period}`.toUpperCase(), PAD, PAD + 15 + baseline(ctx, LABEL_H), 11 * 0.12);
  // The content: slides in, the number counting up; the value's box sits in the middle of the body on every card.
  const { dx, opacity } = slideAt(elapsed);
  ctx.globalAlpha = opacity;
  ctx.translate(dx, 0);
  const width = cardW - 2 * PAD;
  const layer = layers?.get(card);
  if (layer) ctx.drawImage(layer, 0, 0, cardW, cardH);
  const valueBottom = valueTopOf(cardH) + VALUE_H;
  const title = card.key === "summary" || card.key === "empty";
  ctx.fillStyle = title ? look.fg : look.accent;
  if (typeof card.value === "number") {
    ctx.font = `112px ${look.serif}`;
    const lineH = 112 * 0.95;
    ctx.fillText(num(countUpAt(card.value, elapsed)), PAD, valueBottom - lineH + baseline(ctx, lineH));
  } else {
    ctx.font = `${namePx(card)}px ${look.serif}`;
    const lineH = nameLine(card);
    const lines = wrap(ctx, card.value, " ", width);
    lines.forEach((l, i) => ctx.fillText(l, PAD, valueBottom - (lines.length - i) * lineH + baseline(ctx, lineH)));
  }
  let y = valueBottom + 12;
  ctx.fillStyle = look.fg;
  ctx.font = `500 22px ${look.sans}`;
  for (const l of wrap(ctx, card.line, " · ", width)) {
    ctx.fillText(l, PAD, y + baseline(ctx, 27.5));
    y += 27.5;
  }
  if (card.sub) {
    y += 12;
    ctx.fillStyle = look.fg2;
    ctx.font = `15px ${look.sans}`;
    for (const l of wrap(ctx, card.sub, " ", width)) {
      ctx.fillText(l, PAD, y + baseline(ctx, 20.625));
      y += 20.625;
    }
  }
}

/** The MP4 type this browser records, H.264 first (what every phone and site plays); null when it records no MP4. */
export function videoType(): string | null {
  if (typeof MediaRecorder === "undefined") return null;
  return ["video/mp4;codecs=avc1.640028", "video/mp4;codecs=avc1", "video/mp4"].find((t) => MediaRecorder.isTypeSupported(t)) ?? null;
}

export const NO_MP4 = "This browser can't record an MP4 video. Try Chrome or Safari.";
/** A hidden page draws no frames, so the video would skip what played meanwhile: the recording stops instead. */
export const HIDDEN = "The recording stopped because the page went to the background. Keep it open while it records.";

/** Records the story on `canvas` in real time and resolves with the MP4. `onProgress` gets how much is done (0..1) every
 *  frame; aborting `signal` stops the recording and rejects. */
export async function recordRecap(canvas: HTMLCanvasElement, cards: Card[], period: string, { onProgress, signal, shape = STORY }: { onProgress?: (done: number) => void; signal?: AbortSignal; shape?: Shape } = {}): Promise<Blob> {
  const type = videoType();
  const ctx = canvas.getContext("2d");
  if (!type || !ctx || !canvas.captureStream) throw new Error(NO_MP4);
  canvas.width = shape.w;
  canvas.height = shape.h;
  const look = lookOf(getComputedStyle(document.documentElement));
  // The web fonts load on demand: before the first frame, or it's drawn in a fallback.
  await Promise.all([`112px ${look.serif}`, `500 22px ${look.sans}`, `15px ${look.sans}`, `11px ${look.mono}`].map((f) => document.fonts?.load(f).catch(() => {})));
  const layers = await stickerLayers(cards, look, shape);
  signal?.throwIfAborted();
  // Already in the background (or sent there while the fonts and stickers loaded): no visibilitychange will come to stop it.
  if (document.hidden) throw new Error(HIDDEN);
  drawFrame(ctx, cards, period, 0, look, shape, layers);
  const stream = canvas.captureStream(30);
  const rec = new MediaRecorder(stream, { mimeType: type, videoBitsPerSecond: 8_000_000 });
  const parts: Blob[] = [];
  const total = videoMs(cards);
  return new Promise((resolve, reject) => {
    let frame = 0;
    let hidden = false;
    const hide = () => {
      if (!document.hidden || rec.state === "inactive") return;
      hidden = true;
      rec.stop();
    };
    const end = () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", hide);
      for (const t of stream.getTracks()) t.stop();
    };
    rec.ondataavailable = (e) => {
      if (e.data.size) parts.push(e.data);
    };
    rec.onstop = () => {
      end();
      if (signal?.aborted) reject(signal.reason);
      else if (hidden) reject(new Error(HIDDEN));
      else resolve(new Blob(parts, { type: "video/mp4" }));
    };
    rec.onerror = () => {
      end();
      reject(new Error("The recording stopped: the browser couldn't encode the video."));
    };
    signal?.addEventListener("abort", () => rec.state !== "inactive" && rec.stop(), { once: true });
    document.addEventListener("visibilitychange", hide);
    rec.start();
    const start = performance.now();
    const tick = () => {
      const t = Math.min(total, performance.now() - start);
      drawFrame(ctx, cards, period, t, look, shape, layers);
      onProgress?.(t / total);
      if (t >= total) rec.stop();
      else frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
  });
}
