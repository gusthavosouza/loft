import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Link, useParams } from "react-router";
import { ArrowUpRight, Globe, Lock, Settings as SettingsIcon } from "lucide-react";
import { api, type Commit, type Contributor, type GithubInfo, type GithubItem, type ProjectActions, type Repo } from "../lib/api";
import { cx, fmtNum } from "../lib/format";
import { errorText } from "../lib/useAction";
import { fmtSpan, relTimeShort } from "../lib/time";
import { useServerEvents, type ServerEvent } from "../lib/events";
import { useRepos, useTasks } from "../hooks/lists";
import { useGithubInfo } from "../hooks/useGithubInfo";
import { useCountUp } from "../hooks/useCountUp";
import { Heatmap, ShareBars } from "../components/Charts";
import { Meter } from "../components/Meter";
import { DeliveryLine } from "../components/DeliveryLine";
import { GithubUser } from "../components/GithubUser";
import { StatusChips, sum } from "../components/ProjectCard";
import { byContributor, initial, monthOnly, projectDeliveries, projectSettingsHref, resetDay, codeParts, shortPath } from "../lib/projectPage";
import { percentText, usagePercent, usageTone } from "../lib/includedUsage";
import { ThumbScroll } from "../components/ScrollThumb";
import { OPEN } from "../lib/openLabels";
import { historyTitle, queueOf, type CiRecipe } from "../lib/loftCi";
import { modeLine, PANEL_CHIP, panelOff, panelState, panelWaiting } from "../lib/ciMode";
import { AskLead } from "../components/AskLead";
import { CiQueueRows, LOFT_CI_CARD } from "../components/LoftCiQueue";
import { ErrorLine } from "../components/Callout";
import { LoftCiHistory } from "../components/LoftCiHistory";
import { useCiHistory, useCiQueue } from "../hooks/useCiQueue";

/** A read a panel waits on: null while loading, then its value or why it failed. */
type Read<T> = { value: T | null; failed: string | null };

/** Reads `load` on mount and whenever `key` changes. `retry` shows the skeleton again; `reload` keeps what is shown until the answer. */
function useRead<T>(load: () => Promise<T>, key: string): Read<T> & { retry: () => void; reload: () => void } {
  const [state, setState] = useState<Read<T>>({ value: null, failed: null });
  const loadRef = useRef(load);
  loadRef.current = load;
  const reload = useCallback(() => {
    loadRef.current().then((value) => setState({ value, failed: null }), (e) => setState((s) => (s.value ? s : { value: null, failed: errorText(e) })));
  }, []);
  const retry = useCallback(() => {
    setState({ value: null, failed: null });
    reload();
  }, [reload]);
  useEffect(retry, [retry, key]);
  return { ...state, retry, reload };
}

/** `/projects/:name`: one project's Project page. Its Settings button opens the project's Project settings. */
export default function ProjectPage() {
  const name = useParams().name ?? "";
  const { items: repos, failed } = useRepos();
  const github = useGithubInfo();
  const r = repos?.find((x) => x.name === name) ?? null;
  const gh = github.gh[name];

  return (
    <ThumbScroll frame="h-full" className="motion-calm">
      <div className="mx-auto max-w-[1600px] space-y-6 px-4 pb-28 pt-8 sm:px-5">
        <header>
          <div className="flex flex-wrap items-end justify-between gap-4">
            <div className="min-w-0 animate-rise">
              {/* A long path keeps its end: it's cut from the start. */}
              <div dir="rtl" className="eyebrow min-h-[1lh] truncate text-left" title={r?.path}>
                {r && <span dir="ltr">{shortPath(r.path)}</span>}
              </div>
              <h1 className="mt-2 font-serif text-[34px] leading-none tracking-[-0.02em] [overflow-wrap:anywhere]">{name}</h1>
              {r?.github && <p className="mt-2 font-mono text-[11.5px] text-fg-3 [overflow-wrap:anywhere]">{[r.github, gh?.default_branch].filter(Boolean).join(" · ")}</p>}
              {gh?.description && <p className="mt-2 text-[13.5px] text-fg-2">{gh.description}</p>}
            </div>
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              <Link to={projectSettingsHref(name)} className="btn text-[12.5px]">
                <SettingsIcon className="size-3.5" aria-hidden /> Settings
              </Link>
              {r?.github && (
                <a href={`https://github.com/${r.github}`} target="_blank" rel="noreferrer" className="btn text-[12.5px]">
                  {OPEN.repository} <ArrowUpRight className="size-3.5" />
                </a>
              )}
            </div>
          </div>
        </header>

        {r ? (
          <Overview r={r} github={github} />
        ) : repos || failed ? (
          <div className="panel p-10 text-center text-[13px] text-fg-2">
            {failed ? <span className="text-bad">Couldn't read the projects folder: {failed}</span> : <>No project named {name} in the projects folder.</>}{" "}
            <Link to="/projects" className="text-accent hover:underline">See all projects</Link>
          </div>
        ) : (
          <OverviewSkeleton />
        )}
      </div>
    </ThumbScroll>
  );
}

function OverviewSkeleton() {
  return (
    <div className="space-y-6" aria-busy="true" aria-label="Loading the project">
      <div className="skeleton h-[200px] rounded-2xl" />
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="space-y-6">{[120, 140, 260].map((h) => <div key={h} className="skeleton rounded-2xl" style={{ height: h }} />)}</div>
        <div className="space-y-6">{[140, 160, 220].map((h) => <div key={h} className="skeleton rounded-2xl" style={{ height: h }} />)}</div>
      </div>
    </div>
  );
}

function Overview({ r, github }: { r: Repo; github: ReturnType<typeof useGithubInfo> }) {
  const tasks = useTasks().items;
  const activity = useRead(() => api.activity(r.name), r.name);
  const deliveries = useRead(() => api.deliverySummaries(), "");
  const actions = useRead(() => api.projectActions(r.name), r.name);
  const loftCi = useRead(() => api.loftCiRecipe(r.name), r.name);
  const [who, setWho] = useState<Contributor | null>(null);
  // Where the heatmap doesn't fit (phones), it opens on the newest weeks.
  const heatScroll = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = heatScroll.current;
    if (el) el.scrollLeft = el.scrollWidth;
  }, [r.name]);
  // Every Delivery step sends an event and the summaries cover every project: read them once a burst settles, as the Home does.
  const reloadDeliveries = deliveries.reload;
  const deliveriesTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => {
    if (deliveriesTimer.current) clearTimeout(deliveriesTimer.current);
  }, []);
  useServerEvents(useCallback((e: ServerEvent) => {
    if (e.type !== "delivery" && e.type !== "resync") return;
    if (deliveriesTimer.current) clearTimeout(deliveriesTimer.current);
    deliveriesTimer.current = setTimeout(reloadDeliveries, 800);
  }, [reloadDeliveries]));

  const gh = github.gh[r.name];
  // GitHub's numbers: none for a project that isn't on GitHub, none while loading, and the reason when they failed.
  const ghFailed = r.github ? (gh?.error ?? (github.loading ? null : github.failed)) : null;
  const ghValue = (n: (g: GithubInfo) => number) => (gh && !gh.error ? n(gh) : null);
  const retryGithub = () => github.load(true);

  const mine = deliveries.value && tasks ? projectDeliveries(deliveries.value, r, tasks) : null;
  let i = 0;
  const next = () => i++;

  return (
    <div className="space-y-6">
      <Panel index={next()} className="p-5">
        <div className="grid grid-cols-1 items-center gap-6 lg:grid-cols-[auto_minmax(0,1fr)]">
          <div className="min-w-0">
            <div className="eyebrow mb-3">Activity · last 26 weeks</div>
            <div ref={heatScroll} className="overflow-x-auto pb-1">
              <Heatmap daily={r.daily} cell={12} gap={3} reveal highlight={who?.daily ?? null} />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-line bg-line">
            <StatTile label="Commits · 30d" value={sum(r.daily.slice(-30))} />
            <StatTile label="Open PRs" value={ghValue((g) => g.pulls.length)} none={!r.github || !!ghFailed} />
            <StatTile label="Open issues" value={ghValue((g) => g.issues.length)} none={!r.github || !!ghFailed} />
            <StatTile label="Contributors · 30d" value={activity.value?.contributors.length ?? null} none={!!activity.failed} />
          </div>
        </div>
      </Panel>

      <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="space-y-6">
          <Panel index={next()} title="Deliveries">
            <Body busy="Loading the Deliveries" loading={!mine && !deliveries.failed} failed={deliveries.failed && `Couldn't read the Deliveries: ${deliveries.failed}`} onRetry={deliveries.retry} empty={mine?.length === 0 && "No Delivery is running."}>
              {mine?.map((p) => {
                const row = (
                  <>
                    <div className="min-w-[12rem] flex-1">
                      <div className="truncate text-[13.5px] group-hover:text-accent">{p.title}</div>
                      <div className="mt-0.5 font-mono text-[11px] text-fg-3">
                        {p.ref}{p.total > 0 && ` · ${p.done}/${p.total} tickets`}
                      </div>
                    </div>
                    <DeliveryLine d={p.d} className="shrink-0 text-right" />
                  </>
                );
                const cls = "group flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-line px-5 py-3 first:border-0 hover:bg-white/[0.025]";
                return p.issueId ? (
                  <Link key={`${p.d.repo}#${p.d.spec}`} to={`/issues/${p.issueId}`} className={cls}>{row}</Link>
                ) : (
                  <div key={`${p.d.repo}#${p.d.spec}`} className={cls}>{row}</div>
                );
              })}
            </Body>
          </Panel>

          <Panel index={next()} title="Pull requests" count={ghValue((g) => g.pulls.length)}>
            {!r.github ? (
              <Empty>This project isn't on GitHub.</Empty>
            ) : (
              <Body busy="Loading the pull requests" loading={!gh && !ghFailed} failed={ghFailed && `Couldn't read GitHub: ${ghFailed}`} onRetry={retryGithub} empty={gh?.pulls.length === 0 && "No open pull requests."}>
                {gh?.pulls.map((p) => <GithubRow key={p.number} item={p} />)}
              </Body>
            )}
          </Panel>

          {gh && !gh.error && gh.issues.length > 0 && (
            <Panel index={next()} title="Issues" count={gh.issues.length}>
              {gh.issues.map((p) => <GithubRow key={p.number} item={p} />)}
            </Panel>
          )}

          <Panel index={next()} title="Recent commits">
            <Body busy="Loading the commits" loading={!activity.value && !activity.failed} failed={activity.failed && `Couldn't read the commits: ${activity.failed}`} onRetry={activity.retry} empty={activity.value?.commits.length === 0 && "No commits yet."}>
              {activity.value?.commits.slice(0, 10).map((c) => <CommitRow key={c.hash} c={c} lit={who ? byContributor(c, who) : null} />)}
            </Body>
          </Panel>
        </div>

        <div className="space-y-6">
          <Panel index={next()} className="space-y-5 p-5">
            <div>
              <div className="eyebrow mb-2.5">Branch</div>
              <StatusChips r={r} />
            </div>
            <div>
              <div className="eyebrow mb-2">Sites</div>
              {r.sites.length === 0 ? (
                <div className="text-[12.5px] text-fg-3">No sites. List them in sites.json at the repo root.</div>
              ) : (
                <ul className="space-y-1.5">
                  {r.sites.map((s) => (
                    <li key={s.url}>
                      <a href={s.url} target="_blank" rel="noreferrer" className="group inline-flex max-w-full items-center gap-1.5 text-[13.5px] text-accent hover:underline" title={s.description ?? s.url}>
                        {s.private ? <Lock className="size-3.5 shrink-0 text-fg-3" aria-label="this machine only" /> : <Globe className="size-3.5 shrink-0 text-fg-3" />}
                        <span className="truncate">{s.name}</span>
                        <span className="truncate font-mono text-[11px] text-fg-3">{s.url.replace(/^https?:\/\//, "")}</span>
                        <ArrowUpRight className="size-3 shrink-0" />
                      </a>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </Panel>

          {/* Keyed: what it sent to one project's Lead never shows on another's page. */}
          <LoftCiPanel key={r.name} index={next()} project={r.name} read={loftCi} />

          <ActionsPanel index={next()} project={r.name} read={actions} />

          <Panel
            index={next()}
            eyebrow="Contributors · 30d"
            aside={activity.value && activity.value.contributors.length > 0 && <span className="font-mono text-[10.5px] text-fg-3">last · commits</span>}
          >
            <Body busy="Loading the contributors" loading={!activity.value && !activity.failed} failed={activity.failed && `Couldn't read the contributors: ${activity.failed}`} onRetry={activity.retry} empty={activity.value?.contributors.length === 0 && "No commits in the last 30 days."}>
              <div onMouseLeave={() => setWho(null)}>
                {activity.value?.contributors.map((c, n) => (
                  <div
                    key={`${c.name}-${c.login}`}
                    onMouseEnter={() => setWho(c)}
                    className="group flex items-center gap-3 border-t border-line px-5 py-2.5 first:border-0 hover:bg-white/[0.025]"
                  >
                    <span className="pop-in" style={{ animationDelay: `${300 + n * 60}ms` }}>
                      <Person name={c.name} login={c.login} size={26} />
                    </span>
                    <span className="min-w-0 flex-1 truncate text-[13.5px] group-hover:text-accent">{c.login ?? c.name}</span>
                    <span className="font-mono text-[11px] text-fg-3 tabular-nums" title={new Date(c.last * 1000).toLocaleString()}>{relTimeShort(c.last)}</span>
                    <span className="w-10 text-right font-mono text-[11px] text-fg-2 tabular-nums">{c.commits}</span>
                  </div>
                ))}
              </div>
            </Body>
          </Panel>

          <Panel index={next()} eyebrow="Languages" className="pb-5">
            <div className="px-5">
              {r.languages.length ? <ShareBars items={r.languages} grow /> : <div className="text-[12.5px] text-fg-3">No code files yet.</div>}
            </div>
          </Panel>
        </div>
      </div>
    </div>
  );
}

/** A section of the Overview: a `panel` that rises in 60ms after the one before, with a title row when given. */
function Panel({ index, title, count, eyebrow, aside, className, children }: {
  index: number;
  title?: string;
  count?: number | null;
  eyebrow?: string;
  aside?: React.ReactNode;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <section className={cx("panel min-w-0 animate-rise overflow-hidden", className)} style={{ animationDelay: `${index * 60}ms` }}>
      {title && (
        <h2 className="border-b border-line px-5 py-3.5 text-[16px] font-medium tracking-[-0.01em]">
          {title}
          {count != null && <span className="font-mono text-[13px] text-fg-3"> · {count}</span>}
        </h2>
      )}
      {eyebrow && (
        <div className="flex items-baseline justify-between gap-3 px-5 pt-5 pb-3">
          <div className="eyebrow">{eyebrow}</div>
          {aside}
        </div>
      )}
      {children}
    </section>
  );
}

/** A panel's rows, or its skeleton while loading (`busy` names it to a screen reader), its error with Try again, or its empty line. */
function Body({ busy, loading, failed, onRetry, empty, children }: { busy: string; loading: boolean; failed: string | null | false; onRetry: () => void; empty: string | false | undefined; children: React.ReactNode }) {
  if (failed)
    return (
      <div className="flex flex-wrap items-center gap-3 px-5 py-4">
        <span className="min-w-0 flex-1 text-[12.5px] text-bad">{failed}</span>
        <button type="button" className="btn text-[12.5px]" onClick={onRetry}>Try again</button>
      </div>
    );
  if (loading)
    return (
      <div className="space-y-2 px-5 py-4" aria-busy="true" aria-label={busy}>
        {[0, 1, 2].map((n) => <div key={n} className="skeleton h-9 rounded-lg" />)}
      </div>
    );
  if (empty) return <Empty>{empty}</Empty>;
  return <>{children}</>;
}

function Empty({ children }: { children: React.ReactNode }) {
  return <div className="px-5 py-4 text-[12.5px] text-fg-3">{children}</div>;
}

/** A `stat-tile`: an eyebrow label and a serif value that counts up from 0; a skeleton while loading, a dash when there is none. */
function StatTile({ label, value, none = false }: { label: string; value: number | null; none?: boolean }) {
  const shown = useCountUp(value);
  return (
    <div className="bg-ink-850 px-5 py-4">
      <div className="eyebrow">{label}</div>
      {value === null && !none ? (
        <div className="skeleton mt-2 h-9 w-14" />
      ) : (
        <div className="mt-1.5 font-serif text-[40px] leading-none tabular-nums">{value === null ? "—" : fmtNum(shown ?? 0)}</div>
      )}
    </div>
  );
}

/** Someone's GitHub picture, or the first letter of their name when they have none (or it doesn't load). */
function Person({ name, login, size }: { name: string; login: string | null | undefined; size: number }) {
  const letter = (
    <span
      className="sticker inline-flex shrink-0 items-center justify-center rounded-full bg-ink-700 font-mono text-fg-2"
      style={{ width: size, height: size, fontSize: Math.round(size * 0.42) }}
      title={name}
      aria-hidden
    >
      {initial(name)}
    </span>
  );
  if (!login) return letter;
  return (
    <span className="sticker inline-flex shrink-0">
      <GithubUser login={login} size={size} bare title={login} fallback={letter} />
    </span>
  );
}

function GithubRow({ item: p }: { item: GithubItem }) {
  return (
    <a href={p.url} target="_blank" rel="noreferrer" className="group flex items-start gap-3 border-t border-line px-5 py-3 first:border-0 hover:bg-white/[0.025]">
      <span className="mt-0.5 font-mono text-[11px] text-fg-3">#{p.number}</span>
      <div className="min-w-0 flex-1">
        <div className="truncate text-[13.5px] group-hover:text-accent">
          {p.draft && <span className="chip mr-1.5 py-0 text-[10px]">draft</span>}
          {p.title}
        </div>
        <div className="mt-0.5 flex min-w-0 items-center gap-1.5 font-mono text-[11px] text-fg-3">
          <GithubUser login={p.author} size={14} title={p.author} />
          <span>·</span>
          <span className="shrink-0">{relTimeShort(p.updated_at)}</span>
        </div>
      </div>
    </a>
  );
}

/** A recent commit; `lit` while a contributor is hovered: theirs light up, the others fade. */
function CommitRow({ c, lit }: { c: Commit; lit: boolean | null }) {
  return (
    <div className={cx("group flex items-center gap-3 border-t border-line px-5 py-2.5 transition-opacity first:border-0 hover:bg-white/[0.025]", lit === true && "bg-white/[0.025]", lit === false && "opacity-40")}>
      <Person name={c.author} login={c.login} size={22} />
      <div className="min-w-0 flex-1">
        <div className={cx("truncate text-[13.5px] group-hover:text-accent", lit && "text-accent")}>{c.subject}</div>
        <div className="mt-0.5 truncate font-mono text-[11px] text-fg-3">
          {c.login ?? c.author} · {c.hash.slice(0, 7)} · {relTimeShort(c.timestamp)}
        </div>
      </div>
    </div>
  );
}

/** What's wrong with the CI recipe: its first line as a sentence, the lines after it (TOML's diagram, with its caret
 *  under the column) as they are, in mono, scrolling sideways rather than wrapping. */
function InvalidRecipe({ why }: { why: string }) {
  const [lead, ...diagram] = why.split("\n");
  return (
    <div className="text-[12.5px] text-bad" data-loft-ci-invalid>
      <p className="[overflow-wrap:anywhere]">{codeParts(lead).map((t, n) => (n % 2 ? <span key={n} className="font-mono">{t}</span> : t))}</p>
      {diagram.length > 0 && <pre className="mt-1.5 overflow-x-auto whitespace-pre font-mono text-[11.5px] leading-[1.5]">{diagram.join("\n")}</pre>}
    </div>
  );
}

/** The project's Loft CI: first its CI runs in Loft CI's queue, live, with a link to the whole queue on Settings › This
 *  Mac (at the panel's foot when it has none there). Then one of three states. On: the CI recipe on its base branch, its commands under PREPARE and
 *  CHECK with their usual times and timeouts, and the paths a check covers (what's wrong with it, in their place, when it isn't valid). Waiting for a
 *  recipe: what that means, and the button that asks the Lead for one. Off: that Loft runs no recipe, turned on in the CI
 *  mode. Then the last 30 days, whatever the state, and the project's CI mode and what it does, with Change to Project
 *  settings › Delivery. */
function LoftCiPanel({ index, project, read }: { index: number; project: string; read: ReturnType<typeof useRead<CiRecipe>> }) {
  const c = read.value;
  const state = c && panelState(c);
  const chip = state && (
    <span className="chip" data-loft-ci={state}>
      {state === "waiting" ? (
        <span className="size-2 rounded-full border-[1.5px] border-warn" aria-hidden />
      ) : (
        <span className={cx("size-[7px] rounded-full", state === "on" ? "bg-good" : "bg-fg-3")} aria-hidden />
      )}
      {PANEL_CHIP[state]}
    </span>
  );
  const history = useCiHistory(project);
  const usual = history.value?.usual;
  let body: React.ReactNode = null;
  if (c && state === "on") {
    const groups = [{ phase: "Prepare", steps: c.prepare ?? [] }, { phase: "Check", steps: c.check ?? [] }].filter((g) => g.steps.length);
    const columns = "grid grid-cols-[52px_minmax(0,1fr)_44px_34px] items-baseline gap-2";
    body = (
      <>
        <div className="mb-2.5 font-mono text-[11px] text-fg-3 [overflow-wrap:anywhere]">CI recipe{c.branch && ` on ${c.branch}`} · {c.file}</div>
        {c.invalid ? (
          <InvalidRecipe why={c.invalid} />
        ) : (
          <>
            {groups.map((g, n) => (
              <div key={g.phase} className={n ? "mt-2" : undefined}>
                <div className={cx(columns, "mb-0.5")}>
                  <span className="eyebrow col-span-2 text-[9.5px]">{g.phase}</span>
                  {n === 0 && ["usual", "limit"].map((t) => <span key={t} className="eyebrow text-right text-[9.5px] tracking-[0.04em]">{t}</span>)}
                </div>
                {g.steps.map((s) => (
                  <div key={s.name} className={cx(columns, "py-1 text-[12.5px]")} data-loft-ci-step={s.name}>
                    <span className="truncate" title={s.name}>{s.name}</span>
                    <span className="truncate font-mono text-[11.5px] text-fg-2" title={s.run}>{s.run}</span>
                    {/* Blank until it's read: a dash says there's none. */}
                    <span className={cx("text-right font-mono text-[10.5px] whitespace-nowrap tabular-nums", usual?.[s.name] == null && "text-fg-3")}>{usual && (usual[s.name] == null ? "–" : fmtSpan(usual[s.name] / 1000))}</span>
                    <span className="text-right font-mono text-[10.5px] whitespace-nowrap text-fg-3">{s.timeout}</span>
                    {s.paths && s.paths.length > 0 && <span className="col-span-3 col-start-2 -mt-1.5 text-[12px] text-fg-3" data-loft-ci-paths>only for <span className="font-mono text-[11px] [overflow-wrap:anywhere]">{s.paths.join(", ")}</span></span>}
                  </div>
                ))}
              </div>
            ))}
            {usual && groups.some((g) => g.steps.some((s) => usual[s.name] == null)) && <p className="mt-1.5 text-[12px] text-fg-3" data-loft-ci-no-usual>The usual time shows after 3 CI runs that passed.</p>}
          </>
        )}
      </>
    );
  } else if (c && state === "waiting") {
    const ask = c.ask_lead;
    const [what, who] = panelWaiting(project, ask?.agent_name);
    body = (
      <>
        <p className="text-[12.5px] text-fg-2">{what}</p>
        <p className="mt-1.5 text-[12.5px] text-fg-3">{who}</p>
        {ask && <AskLead ask={ask} className="mt-3" label={<>Ask {ask.agent_name} now</>} data="ask-lead-recipe" />}
      </>
    );
  } else if (c) {
    body = panelOff(project, c.has_recipe).map((t, n) => (
      <p key={n} className={cx("text-[12.5px]", n ? "mt-1.5 text-fg-3" : "text-fg-2")}>{t}</p>
    ));
  }
  const line = c && modeLine(c.mode);
  const { queue, failed, retry } = useCiQueue();
  const mine = queue && queueOf(queue, project);
  const runs = mine ? [...mine.running, ...mine.waiting] : [];
  const whole = <Link to={LOFT_CI_CARD} className="hit-44 inline-block rounded-sm text-[12.5px] text-accent hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent" data-loft-ci-whole>See the whole line →</Link>;
  return (
    <Panel index={index} eyebrow="Loft CI" aside={chip} className="pb-5">
      {(runs.length > 0 || failed) && (
        <div className="mb-3 border-b border-line px-5 pb-3" data-loft-ci-now>
          {failed ? <ErrorLine error={`Couldn't read Loft CI's queue: ${failed}`} onRetry={retry} /> : <CiQueueRows runs={runs} own />}
          {runs.length > 0 && <div className="mt-1">{whole}</div>}
        </div>
      )}
      {read.failed || !c ? (
        <Body busy="Loading Loft CI" loading={!c && !read.failed} failed={read.failed && `Couldn't read the CI recipe: ${read.failed}`} onRetry={read.retry} empty={false}>{null}</Body>
      ) : (
        <div className="px-5">{body}</div>
      )}
      <div className="mt-3 border-t border-line pt-3" data-loft-ci-history>
        <div className="eyebrow px-5">{historyTitle(history.value)}</div>
        <Body busy="Loading the last 30 days" loading={!history.value && !history.failed} failed={history.failed && `Couldn't read the last 30 days: ${history.failed}`} onRetry={history.retry} empty={false}>
          <div className="mt-2 px-5">{history.value && <LoftCiHistory history={history.value} />}</div>
        </Body>
      </div>
      {line && (
        <div className="mt-3 border-t border-line px-5 pt-3 text-[12.5px] text-fg-2" data-ci-mode-line>
          <span className="text-fg">{line.mode}</span> {line.does}{" "}
          <Link to={projectSettingsHref(project, "delivery")} className="text-accent hover:underline">Change</Link>
        </div>
      )}
      {runs.length === 0 && <div className="mt-1.5 px-5">{whole}</div>}
    </Panel>
  );
}

/** The project's Billing account this month (org or account, used of its Included usage) and the project's own minutes. */
function ActionsPanel({ index, project, read }: { index: number; project: string; read: ReturnType<typeof useRead<ProjectActions>> }) {
  const a = read.value;
  const details = (
    <Link to={projectSettingsHref(project, "github")} className="inline-block text-[12.5px] text-accent hover:underline">
      Details in Settings →
    </Link>
  );
  let body: React.ReactNode = null;
  if (a && a.repo === null)
    body = <p className="text-[12.5px] text-fg-3">{codeParts(a.why).map((t, n) => (n % 2 ? <span key={n} className="font-mono text-fg-2">{t}</span> : t))}</p>;
  else if (a && a.repo !== null) {
    const o = a.account;
    const pct = usagePercent(o.minutes, o.included.minutes);
    body = (
      <div className="space-y-3">
        <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
          <span className="text-[13.5px] [overflow-wrap:anywhere]">
            {o.account} <span className="text-fg-3">{o.kind === "Organization" ? "org" : "account"}</span>
          </span>
          <span className="font-mono text-[12px] tabular-nums">
            {o.minutes.toLocaleString("en-US")} of {o.included.minutes.toLocaleString("en-US")} min<span className="text-fg-3"> · {percentText(pct)}%</span>
          </span>
        </div>
        <Meter pct={pct} tone={usageTone(pct)} grow />
        <p className="text-[12.5px] text-fg-2">
          {!a.read
            ? `Not read yet: Loft reads ${a.repo} every 15 minutes.`
            : a.private === false
              ? `${a.repo} is public: GitHub doesn't bill its Actions minutes.`
              : <>{project} used <span className="font-mono text-fg">{a.minutes.toLocaleString("en-US")} min</span></>}
          {" · "}{resetDay(o.resets_at)}
        </p>
        {details}
      </div>
    );
  }
  return (
    <Panel index={index} eyebrow={`Actions minutes${a && a.repo !== null ? ` · ${monthOnly(a.month)}` : ""}`} className="pb-5">
      {read.failed || !a ? (
        <Body busy="Loading the Actions minutes" loading={!a && !read.failed} failed={read.failed && `Couldn't read the Actions minutes: ${read.failed}`} onRetry={read.retry} empty={false}>{null}</Body>
      ) : (
        <div className="px-5">{body}</div>
      )}
    </Panel>
  );
}
