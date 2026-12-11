// The Components an agent placed in its reply with `show` (the message's meta.components), drawn under its text.
import { useContext, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Link } from "react-router";
import type { Components } from "react-markdown";
import { ArrowUpRight, ChevronDown, Circle, CircleCheck, CircleDot, Copy, GitPullRequest, Image, ListChecks, Quote, Table } from "lucide-react";
import { ImageViewer } from "../../components/ImageViewer";
import { Meter } from "../../components/Meter";
import { highlight, type Kind } from "../../lib/syntax";
import { useCopied } from "../../lib/useCopied";
import { HtmlComponent, htmlData } from "./HtmlComponent";
import { useTasks } from "../../hooks/lists";
import { OPEN } from "../../lib/openLabels";
import { mergeOrder, namedPrs, parseRefs, refLabel } from "../../lib/prRefs";
import { PullRequestCard } from "./PullRequestCard";
import { PrsContext, PrsFrame, Row, prKey } from "./TaggedPrs";
import { IssueCard, githubIssue, issueFor } from "./IssueCard";
import { ComponentFrame } from "./ComponentFrame";

/** One Component as the message keeps it: its name, its data and its plain-text version. */
export type Placed = { name: string; data: any; text: string };

type Cell = string | number;
type TableData = { title?: string; columns: string[]; rows: Cell[][] };

const isCell = (c: unknown) => typeof c === "string" || typeof c === "number";

/** The table's data when the web can draw it. */
function tableData(d: any): TableData | null {
  if (!d || !Array.isArray(d.columns) || !d.columns.every((c: unknown) => typeof c === "string")) return null;
  if (!Array.isArray(d.rows) || !d.rows.every((r: unknown) => Array.isArray(r) && r.every(isCell))) return null;
  if (d.title !== undefined && typeof d.title !== "string") return null;
  return d;
}

type ChecklistData = { title?: string; items: { text: string; done: boolean }[] };

/** The checklist's data when the web can draw it. */
function checklistData(d: any): ChecklistData | null {
  if (!d || !Array.isArray(d.items) || !d.items.length) return null;
  if (!d.items.every((i: any) => i && typeof i.text === "string" && typeof i.done === "boolean")) return null;
  if (d.title !== undefined && typeof d.title !== "string") return null;
  return d;
}

type CodeData = { code: string; language: string; file?: string };

/** The code Component's data when the web can draw it. */
function codeData(d: any): CodeData | null {
  if (!d || typeof d.code !== "string" || typeof d.language !== "string") return null;
  if (d.file !== undefined && typeof d.file !== "string") return null;
  return d;
}

type ImageData = { url: string; caption: string };

/** The image's data when the web can draw it: an https link, or the agent's upload Loft copied it into. */
function imageData(d: any): ImageData | null {
  if (!d || typeof d.caption !== "string" || typeof d.url !== "string") return null;
  return /^https:\/\//.test(d.url) || /^\/api\/agents\/[\w-]+\/uploads\/[\w-]+\.\w+$/.test(d.url) ? d : null;
}

const PR_LINK = /^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/pull\/\d{1,9}\/?$/;
const text = (v: unknown) => typeof v === "string" && v.trim() !== "";

/** A link the chat may open: http(s), or a path on this Loft. A browser reads `\` as `/` and drops tabs and
 * newlines, so a path with either (`/\host`, `/\t/host`) would be `//host`. */
const safeLink = (u: unknown): u is string =>
  typeof u === "string" && (/^https?:\/\//i.test(u) || (u.startsWith("/") && !u.startsWith("//") && !/[\\\x00-\x1f\x7f-\x9f]/.test(u)));

/** Each Component the web draws, and whether its data can be drawn. */
const DRAWN: Record<string, (data: any) => boolean> = {
  table: (d) => tableData(d) !== null,
  checklist: (d) => checklistData(d) !== null,
  code: (d) => codeData(d) !== null,
  image: (d) => imageData(d) !== null,
  html: (d) => htmlData(d) !== null,
  pull_requests: (d) => Array.isArray(d?.pull_requests) && d.pull_requests.length > 0 && d.pull_requests.every((u: unknown) => typeof u === "string" && PR_LINK.test(u.trim())),
  issue: (d) => typeof d?.url === "string" && (!!githubIssue(d.url) || /^\/issues\/[\w-]+$/.test(d.url.trim())),
  quote: (d) => text(d?.text) && text(d?.by) && (d.where === undefined || typeof d.where === "string") && (d.link === undefined || typeof d.link === "string"),
};

/** Whether the web can draw this Component with its data (an image given by workspace path can only once Loft copied it). */
export const draws = (c: Placed) => !!DRAWN[c.name]?.(c.data);

/** A message's text without the text versions of the Components the web draws (the backend appends each to the
 * text), and those Components. One it can't draw keeps its text version, as chat text. `own`: the text without any
 * text version; `placed`: every Component whose text version was at the end, drawn or not, in their order. */
export function splitComponents(content: string, meta: any): { text: string; drawn: Placed[]; own: string; placed: Placed[] } {
  const list: Placed[] = Array.isArray(meta?.components) ? meta.components.filter((c: any) => c && typeof c.name === "string") : [];
  let rest = content;
  const kept: string[] = [];
  const drawn: Placed[] = [];
  const placed: Placed[] = [];
  for (const c of [...list].reverse()) {
    const text = c.text ?? "";
    if (!rest.endsWith(text)) continue;
    rest = rest.slice(0, rest.length - text.length).trimEnd();
    placed.unshift(c);
    if (draws(c)) drawn.unshift(c);
    else kept.unshift(text);
  }
  return { text: [rest, ...kept].filter(Boolean).join("\n\n"), drawn, own: rest, placed };
}

/** The pull requests and issues a reply places (as prKey, and as their links), so their guessed cards are skipped. */
export function placedRefs(list: Placed[]): { prs: string[]; issues: string[] } {
  const prs = list.filter((c) => c.name === "pull_requests").flatMap((c) => c.data.pull_requests as string[]);
  return {
    prs: prs.flatMap((u) => parseRefs(u).map((r) => prKey(r.slug ?? "", r.number))),
    issues: list.filter((c) => c.name === "issue").map((c) => c.data.url as string),
  };
}

/** The Components of a reply, in the order the agent placed them, 8px apart. `project`: the agent's, for how a pull
 *  request is named. */
export function MessageComponents({ list: placed, project = "", from, className }: { list: Placed[]; project?: string; from?: string; className?: string }) {
  const list = placed.filter(draws);
  if (!list.length) return null;
  const one = (c: Placed, i: number) => {
    if (c.name === "table") return <TableComponent key={i} data={tableData(c.data)!} />;
    if (c.name === "checklist") return <ChecklistComponent key={i} data={checklistData(c.data)!} />;
    if (c.name === "code") {
      const d = codeData(c.data)!;
      return <CodeBlock key={i} code={d.code} language={d.language} file={d.file} />;
    }
    if (c.name === "image") return <ImageComponent key={i} data={imageData(c.data)!} />;
    if (c.name === "html") return <HtmlComponent key={i} data={htmlData(c.data)!} from={from} />;
    if (c.name === "pull_requests") return <PullRequestsComponent key={i} urls={c.data.pull_requests} project={project.trim()} />;
    if (c.name === "issue") return <IssueComponent key={i} url={c.data.url.trim()} />;
    if (c.name === "quote") return <QuoteComponent key={i} data={c.data} />;
    return null;
  };
  return <div className={`space-y-2 ${className ?? ""}`}>{list.map(one)}</div>;
}

/** A link from a Component's data: a Loft path through the router, an http(s) link in a new tab. */
function SafeLink({ to, className, children }: { to: string; className: string; children: ReactNode }) {
  if (to.startsWith("/")) return <Link to={to} className={className}>{children}</Link>;
  return <a href={to} target="_blank" rel="noopener noreferrer" className={className}>{children}</a>;
}

/** A pull request or issue Loft doesn't track: its reference and its link, nothing else. */
function PlainRef({ icon, label, open, url }: { icon: ReactNode; label: string; open: string; url: string }) {
  return (
    // Wraps on a phone: the link drops under the reference rather than shrinking out of reach.
    <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 px-4 py-2.5">
      <span className="flex min-w-0 items-center gap-2">
        <span className="shrink-0 text-fg-3 [&>svg]:size-3.5" aria-hidden>{icon}</span>
        <span className="min-w-0 truncate font-mono text-[11px] text-fg-3">{label}</span>
      </span>
      <SafeLink to={url} className="inline-flex min-w-0 max-w-full items-center gap-1 text-[13px] text-accent hover:underline">
        {/* #1159: one wording for opening it, whoever hosts it. */}
        <span className="truncate">{open}</span>
        <ArrowUpRight className="size-3 shrink-0" aria-hidden />
      </SafeLink>
    </div>
  );
}

/** The `pull_requests` Component: one tracked pull request is its full card; more are the list card, in the order
 *  the agent gave, each tracked one today's row with Merge, an untracked one a plain row. */
function PullRequestsComponent({ urls, project }: { urls: string[]; project: string }) {
  const all = useContext(PrsContext);
  const items = urls.map((u) => {
    const ref = parseRefs(u.trim())[0];
    return { url: u.trim(), slug: ref.slug ?? "", number: ref.number, pr: namedPrs(u, project, all)[0] };
  }).filter((x, i, list) => list.findIndex((y) => prKey(y.slug, y.number) === prKey(x.slug, x.number)) === i);
  const tracked = items.flatMap((x) => (x.pr ? [x.pr] : []));
  if (items.length === 1 && items[0].pr) return <PullRequestCard pr={items[0].pr} />;
  // Stacking comes from the merge order; the rows keep the agent's order.
  const rows = mergeOrder(tracked);
  return (
    <PrsFrame count={items.length}>
      {items.map((x) => {
        const row = x.pr && rows.find((r) => r.pr === x.pr);
        return row
          ? <Row key={x.url} row={row} position={null} numbered={false} label={refLabel(row.pr, tracked, project)} />
          : <PlainRef key={x.url} icon={<GitPullRequest />} label={`${x.slug}#${x.number}`} open={OPEN.pullRequest} url={x.url} />;
      })}
    </PrsFrame>
  );
}

/** The `issue` Component: the issue's card, or a plain row in a component-frame for one Loft doesn't know. */
function IssueComponent({ url }: { url: string }) {
  const all = useTasks().items ?? [];
  const task = issueFor(url, all);
  if (task) return <IssueCard task={task} all={all} />;
  const gh = githubIssue(url);
  return (
    <ComponentFrame>
      <PlainRef icon={<CircleDot />} label={gh ? `${gh.repo}#${gh.number}` : "Issue"} open={OPEN.issue} url={url} />
    </ComponentFrame>
  );
}

/** The `quote` Component: who said it and where, then the words (6 lines, then Show all). Not a link to a message. */
export function QuoteComponent({ data }: { data: { text: string; by: string; where?: string; link?: string } }) {
  const [all, setAll] = useState(false);
  const [long, setLong] = useState(false);
  const words = useRef<HTMLQuoteElement>(null);
  useLayoutEffect(() => {
    const el = words.current;
    if (el && !all) setLong(el.scrollHeight > el.clientHeight + 1);
  }, [data.text, all]);
  const where = data.where?.trim();
  return (
    <figure className="w-full rounded-xl border-l-2 border-accent/50 bg-white/[0.03] px-3 py-2">
      <figcaption className="flex min-w-0 items-start gap-1 font-mono text-[10.5px] uppercase tracking-wider text-fg-3">
        <Quote className="mt-px size-3 shrink-0" aria-hidden />
        {/* Wraps instead of cutting: a phone has no hover to read the rest. */}
        <span className="min-w-0 [overflow-wrap:anywhere]">
          {data.by.trim()}
          {where && <> · {safeLink(data.link) ? <SafeLink to={data.link} className="hover:text-fg hover:underline">{where}</SafeLink> : where}</>}
        </span>
      </figcaption>
      <blockquote ref={words} className={`whitespace-pre-wrap text-[13px] text-fg-2 [overflow-wrap:anywhere] ${all ? "" : "line-clamp-6"}`}>
        {data.text.trim()}
      </blockquote>
      {long && !all && (
        <button type="button" className="msg-act -ml-2 mt-0.5" onClick={() => setAll(true)}>
          Show all
        </button>
      )}
    </figure>
  );
}

/** The Show all bar under a cut table or code block. The bar goes once the rest opens: keyboard focus moves to
 *  `area` first, without moving the chat. */
function ShowAll({ label, area, onOpen }: { label: string; area: RefObject<HTMLElement | null>; onOpen: () => void }) {
  return (
    <button
      type="button"
      onClick={() => {
        area.current?.focus({ preventScroll: true });
        onOpen();
      }}
      className="flex w-full items-center justify-center gap-1.5 border-t border-line px-4 py-2.5 text-[12.5px] leading-[1.45] text-fg-2 hover:text-fg focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent max-md:min-h-11"
    >
      <span>{label}</span>
      <ChevronDown className="size-3.5" aria-hidden />
    </button>
  );
}

/** A table shows this many rows until Show all. */
const SHORT_ROWS = 10;

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** A number as people write one in a table: 412, 1,204, 1.9%, -0.4, +0.2, $12. */
const NUMBER = /^[+\-−]?[$€£]?\d[\d,]*(\.\d+)?\s?%?$/;

/** The columns whose every filled cell is a number: they are right-aligned, in mono. */
function numericColumns(t: TableData): boolean[] {
  return t.columns.map((_, i) => {
    const cells = t.rows.map((r) => r[i]).filter((c) => c !== undefined && c !== "");
    return cells.length > 0 && cells.every((c) => typeof c === "number" || NUMBER.test(c.trim()));
  });
}

/** The `table` Component: a component-frame with a head line (title and row count), the column headers and the
 * rows. Wider than the frame, it scrolls sideways inside it; past 10 rows, Show all opens the rest in place. */
export function TableComponent({ data }: { data: TableData }) {
  const [all, setAll] = useState(false);
  const area = useRef<HTMLDivElement>(null);
  const title = data.title?.trim();
  const numeric = numericColumns(data);
  const rows = all ? data.rows : data.rows.slice(0, SHORT_ROWS);
  return (
    <ComponentFrame>
      {title && (
        <div className="flex items-center gap-2 border-b border-line px-4 py-2.5">
          <Table className="size-3.5 shrink-0 text-fg-3" aria-hidden />
          <span className="min-w-0 truncate text-[13px] font-medium text-fg">{title}</span>
          <span className="shrink-0 font-mono text-[11px] text-fg-3">{plural(data.rows.length, "row")}</span>
        </div>
      )}
      {data.rows.length === 0 ? (
        <p className="px-4 py-3.5 text-[13px] text-fg-3">No rows.</p>
      ) : (
        <div
          ref={area}
          className="overflow-x-auto focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
          tabIndex={0}
          role="region"
          aria-label={title || "Table"}
        >
          <table className="w-full border-collapse text-left">
            {title && <caption className="sr-only">{title}</caption>}
            <thead>
              <tr>
                {data.columns.map((c, i) => (
                  <th key={i} scope="col" className={`whitespace-nowrap px-4 py-2 font-mono text-[11px] font-normal text-fg-3 ${numeric[i] ? "text-right" : ""}`}>{c}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r, ri) => (
                <tr key={ri} className="border-t border-line">
                  {data.columns.map((_, i) => (
                    <td
                      key={i}
                      className={`px-4 py-2 align-top text-fg ${numeric[i] ? "whitespace-nowrap text-right font-mono text-[12px] tabular-nums" : "text-[13px]"}`}
                    >
                      {numeric[i] ? r[i] : <span className="block w-max max-w-[280px] [overflow-wrap:anywhere]">{r[i]}</span>}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {!all && data.rows.length > SHORT_ROWS && <ShowAll label={`Show all ${plural(data.rows.length, "row")}`} area={area} onOpen={() => setAll(true)} />}
    </ComponentFrame>
  );
}

/** The `checklist` Component: a component-frame whose head line (icon, title, "3 of 5 done") has a meter filled to
 * the share done, then the items. It shows state only: nothing in it is a control. */
export function ChecklistComponent({ data }: { data: ChecklistData }) {
  const title = data.title?.trim();
  const done = data.items.filter((i) => i.done).length;
  return (
    <ComponentFrame>
      <div className="border-b border-line">
        <div className="flex items-center gap-2 px-4 py-2.5">
          <ListChecks className="size-3.5 shrink-0 text-fg-3" aria-hidden />
          {title && <span className="min-w-0 truncate text-[13px] font-medium text-fg">{title}</span>}
          <span className="shrink-0 font-mono text-[11px] text-fg-3">
            {done} of {data.items.length} done
          </span>
        </div>
        {/* Decorative: the count says it. */}
        <div className="px-4 pb-2.5" aria-hidden>
          <Meter pct={(done / data.items.length) * 100} tone="bg-accent" />
        </div>
      </div>
      <ul className="py-1.5" aria-label={title || "Checklist"}>
        {data.items.map((item, i) => (
          <li key={i} className="flex items-start gap-2.5 px-4 py-[5px] text-[13.5px] leading-normal [overflow-wrap:anywhere]">
            {item.done ? (
              <CircleCheck className="mt-0.5 size-4 shrink-0 text-good" aria-hidden />
            ) : (
              <Circle className="mt-0.5 size-4 shrink-0 text-fg-3" aria-hidden />
            )}
            <span className={item.done ? "text-fg-2" : "text-fg"}>
              <span className="sr-only">{item.done ? "Done: " : "Not done: "}</span>
              {item.text}
            </span>
          </li>
        ))}
      </ul>
    </ComponentFrame>
  );
}

/** A code block shows this many lines until Show all. */
const SHORT_LINES = 24;

const SYNTAX: Record<Exclude<Kind, null>, string> = {
  keyword: "text-syntax-keyword",
  string: "text-syntax-string",
  number: "text-syntax-number",
  name: "text-syntax-name",
  comment: "text-syntax-comment",
  punctuation: "text-syntax-punctuation",
};

/** The `code-block`: the code Component and every fenced block in a message's Markdown. A head line with the file
 * name, the language as the agent wrote it and Copy, then the code in the `syntax` colours (plain in a language the
 * highlighter doesn't know). It never wraps: it scrolls sideways inside its frame. Past 24 lines the rest fades out
 * and Show all opens it in place; Copy always copies the whole code. */
export function CodeBlock({ code, language, file }: { code: string; language?: string; file?: string }) {
  const [all, setAll] = useState(false);
  const [copied, copy] = useCopied();
  const area = useRef<HTMLPreElement>(null);
  const lang = language?.trim();
  const lines = code.replace(/\n$/, "").split("\n");
  const cut = !all && lines.length > SHORT_LINES;
  const shown = (cut ? lines.slice(0, SHORT_LINES) : lines).join("\n");
  const tokens = highlight(shown, lang) ?? [{ text: shown, kind: null }];
  return (
    <div className="code-block overflow-hidden rounded-xl border border-line bg-ink-950">
      <div className="flex h-9 items-center gap-2 border-b border-line pr-1.5 pl-3">
        {file && <span className="min-w-0 truncate font-mono text-[12px] text-fg-2" title={file}>{file}</span>}
        {lang && <span className="max-w-24 shrink-0 md:max-w-40 truncate font-mono text-[11px] text-fg-3">{lang}</span>}
        <button type="button" className="msg-act ml-auto shrink-0" aria-label="Copy code" onClick={() => copy(code).catch(() => {})}>
          <Copy className="size-3.5" aria-hidden />
          <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <div className="relative">
        <pre
          ref={area}
          tabIndex={0}
          role="region"
          aria-label={file || (lang ? `${lang} code` : "Code")}
          className="code-body overflow-x-auto p-3 font-mono text-[12.5px] leading-[1.6] whitespace-pre text-fg focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
        >
          <code>{tokens.map((t, i) => (t.kind ? <span key={i} className={SYNTAX[t.kind]}>{t.text}</span> : t.text))}</code>
        </pre>
        {cut && <div aria-hidden className="pointer-events-none absolute inset-x-0 bottom-0 h-14 bg-linear-to-t from-ink-950" />}
      </div>
      {cut && <ShowAll label={`Show all ${plural(lines.length, "line")}`} area={area} onOpen={() => setAll(true)} />}
    </div>
  );
}

/** The `pre` of every Markdown renderer of an agent's text (the chat, Saved, the issue page and its comments, the grill's
 * questions): a fenced block is a `code-block`, its language from the fence (`language-ts`). */
export const MD_CODE: Components = {
  pre: ({ node, children }) => {
    const code = node?.children[0];
    if (code?.type !== "element" || code.tagName !== "code") return <pre>{children}</pre>;
    const lang = ([] as unknown[]).concat(code.properties.className ?? []).map(String).find((c) => c.startsWith("language-"));
    // Without the fence's last newline, so pasting it in a terminal doesn't run it at once.
    const text = code.children.map((c) => (c.type === "text" ? c.value : "")).join("").replace(/\r?\n$/, "");
    return <CodeBlock code={text} language={lang?.slice("language-".length)} />;
  },
};

/** The `image` Component: the image in its own shape (no frame), at most 320px high and never wider than the column,
 * its caption under it. A click (or Enter) opens it in the ImageViewer. A skeleton holds its place while it loads;
 * if it can't load, a line box says so with its link. */
export function ImageComponent({ data }: { data: ImageData }) {
  const [state, setState] = useState<"loading" | "loaded" | "failed">("loading");
  const [open, setOpen] = useState(false);
  const caption = data.caption.trim();
  return (
    <figure>
      {state === "loading" && <div className="skeleton h-[200px] w-[320px] max-w-full rounded-xl" aria-hidden />}
      {state === "failed" ? (
        <div className="flex items-center gap-2 rounded-xl border border-line px-3 py-2.5 text-[12.5px] leading-[1.45] text-fg-2">
          <Image className="size-3.5 shrink-0 text-fg-3" aria-hidden />
          <span>Couldn't load this image.</span>
          <a href={data.url} target="_blank" rel="noopener noreferrer" className="text-accent underline underline-offset-2">Open its link</a>
        </div>
      ) : (
        <button
          type="button"
          onClick={() => setOpen(true)}
          aria-label={`Open image: ${caption}`}
          className={`${state === "loaded" ? "block" : "hidden"} max-w-full cursor-zoom-in rounded-xl focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent`}
        >
          <img
            src={data.url}
            alt={caption}
            onLoad={() => setState("loaded")}
            onError={() => setState("failed")}
            className="block max-h-[320px] max-w-full rounded-xl border border-line object-contain"
          />
        </button>
      )}
      <figcaption className="mt-1.5 text-[12.5px] leading-[1.45] text-fg-2">{caption}</figcaption>
      {open && <ImageViewer images={[{ src: data.url, caption }]} onClose={() => setOpen(false)} />}
    </figure>
  );
}
