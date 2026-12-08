import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, NavLink, Navigate, Route, Routes, useLocation, useNavigate, useParams } from "react-router";
import { Bookmark, Bot, FolderGit2, Inbox, ListTodo, Settings as SettingsIcon, ShieldAlert, Smartphone, Waypoints } from "lucide-react";
import { api } from "./lib/api";
import { useLiveConnection, useServerEvents, type ServerEvent } from "./lib/events";
import { cx } from "./lib/format";
import { oldTasksTarget } from "./lib/oldTasks";
import { unreadBadge, unreadCount, unreadTitle } from "./lib/unread";
import { pendingItems } from "./lib/pending";
import { useAgents, usePermissions } from "./hooks/lists";
import { badgeText, badgeTitle, badgeTone, countAfter, countsOf, iconAction, type Counts } from "./lib/needsYou";
import HomePage from "./pages/Home";
import ProjectsPage from "./pages/Projects";
import ProjectPage from "./pages/ProjectPage";
import AgentsPage from "./pages/agents/AgentsPage";
import SettingsPage from "./pages/Settings";
import LiveViewPage from "./pages/LiveView";
import CleanPage from "./pages/Clean";
import SimulatorPage from "./pages/Simulator";
import TasksPage from "./pages/Tasks";
import SavedPage from "./pages/Saved";
import NeedsYouPage, { useCloseNeedsYou } from "./pages/NeedsYou";
import { UpdateBanner } from "./components/UpdateBanner";
import { UpdateStatus } from "./components/UpdateStatus";
import { UsageMeter } from "./components/UsageMeter";
import { TempMeter } from "./components/TempMeter";
import { Shortcuts } from "./components/Shortcuts";
import { Toaster } from "./components/FloatingBar";
import { Talk } from "./components/Talk";
import { VoiceSetup } from "./components/VoiceSetup";
import { HelpMenu } from "./components/HelpMenu";
import { ElasticPill } from "./components/ElasticPill";
import { Tip } from "./components/HoverTip";
import { goKeys } from "./lib/shortcuts";
import { interviewPath } from "./lib/interview";
import { useOffered, useSimulatorPage } from "./hooks/useOffered";
import { useNavSetting } from "./hooks/useNavSetting";
import { fmtClock } from "./lib/time";
import { useNow } from "./lib/useNow";

function Clock() {
  const now = useNow(1000);
  return (
    <span className="font-mono text-[11px] tabular-nums text-fg-3">
      {fmtClock(new Date(now), { seconds: true })}
    </span>
  );
}

function Logo() {
  // 8x8 pixel house
  const rows = ["...##...", "..####..", ".######.", "########", ".#....#.", ".#.##.#.", ".#.##.#.", ".######."];
  return (
    <svg viewBox="0 0 8 8" className="size-5" shapeRendering="crispEdges" aria-hidden>
      {rows.flatMap((r, y) => [...r].map((c, x) => (c === "#" ? <rect key={`${x}${y}`} x={x} y={y} width={1} height={1} fill="var(--color-accent)" /> : null)))}
    </svg>
  );
}

/** Pending permission requests: opens the oldest one's card in its agent's chat; with several, also lists them all. */
function PendingBadge() {
  // Without the agents the requests still show, unnamed.
  const perms = usePermissions().items;
  const agents = useAgents().items;
  const items = useMemo(() => pendingItems(perms ?? [], agents ?? []), [perms, agents]);
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const navigate = useNavigate();
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);
  const count = items.length;
  if (!count) return null;
  // Below 2xl it is just the icon with the count on its corner, like the Needs you badge, so the top bar still fits.
  const pill = "relative flex items-center gap-1.5 rounded-full border border-warn/30 bg-warn/10 px-2.5 py-1 font-mono text-[11px] text-warn max-2xl:size-7 max-2xl:justify-center max-2xl:p-0";
  const ariaLabel = `${count} permission${count > 1 ? "s" : ""} pending`;
  const label = (
    <>
      <ShieldAlert className="size-3.5" />
      <span className="max-2xl:hidden">{count} permission{count > 1 ? "s" : ""} pending</span>
      <span className="absolute -right-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-warn px-1 text-[9.5px] font-medium leading-none text-ink-950 2xl:hidden">{count}</span>
    </>
  );
  if (count === 1) {
    return <Tip name={ariaLabel}><Link to={items[0].href} className={pill} aria-label={ariaLabel}>{label}</Link></Tip>;
  }
  return (
    <div ref={box} className="relative">
      <Tip name={ariaLabel}>
        <button
          type="button"
          className={pill}
          aria-label={ariaLabel}
          aria-expanded={open}
          onClick={() => {
            if (!open) navigate(items[0].href);
            setOpen(!open);
          }}
        >
          {label}
        </button>
      </Tip>
      {open && (
        <div role="menu" className="absolute right-0 top-full z-50 mt-2 flex w-80 flex-col max-md:fixed max-md:inset-x-4 max-md:top-14 max-md:w-auto rounded-lg border border-line-strong bg-ink-800/95 p-1 shadow-xl backdrop-blur">
          {items.map((i) => (
            <Link key={i.id} to={i.href} role="menuitem" title={i.title} onClick={() => setOpen(false)} className="flex items-baseline gap-2 rounded-md px-2.5 py-1.5 text-[12.5px] hover:bg-white/5">
              {/* Loft's title says what a watch or probe asks; for other tools, the tool says it. */}
              {i.titled ? (
                <span className="min-w-0 truncate text-fg">{i.title}</span>
              ) : (
                <>
                  <span className="shrink-0 text-fg">{i.agent}</span>
                  <code className="min-w-0 truncate font-mono text-[11.5px] text-accent">{i.tool}</code>
                </>
              )}
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}

/** The Needs you counter, on every page: what the user hasn't seen (on any client), from the list, then from each `needs_you` event. Reloads on reconnect, as events sent while offline are lost.
 * It opens Needs you, and closes it when it's open. */
function NeedsYouBadge({ live }: { live: boolean }) {
  const { pathname } = useLocation();
  const close = useCloseNeedsYou();
  const [c, setC] = useState<Counts>({ count: 0, urgent: 0 });
  useEffect(() => {
    if (!live) return;
    api.needsYouList().then((l) => setC(countsOf(l))).catch(() => {});
  }, [live]);
  useServerEvents(useCallback((e: ServerEvent) => setC((c) => countAfter(c, e)), []));
  const n = badgeText(c.count);
  return (
    <Tip name={`Needs you: ${badgeTitle(c)}`}>
      <NavLink
        to="/needs-you"
        aria-label={`Needs you: ${badgeTitle(c)}`}
        data-needs-you-count={c.count}
        onClick={(e) => {
          if (iconAction(pathname) !== "close") return;
          e.preventDefault();
          close();
        }}
        className={({ isActive }) => cx("relative rounded-full p-1.5 transition-colors", isActive ? "bg-white/[0.08] text-fg" : "text-fg-3 hover:text-fg")}
      >
        <Inbox className="size-4" />
        {n && (
          <span className={cx("absolute -right-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full px-1 font-mono text-[9.5px] font-medium leading-none text-ink-950", badgeTone(c) === "warn" ? "bg-warn" : "bg-accent")}>
            {n}
          </span>
        )}
      </NavLink>
    </Tip>
  );
}

/** Agents with an Unread reply, kept live from any page; it also sets the browser tab title. */
function useUnreadCount() {
  const count = unreadCount(useAgents().items ?? []);
  useEffect(() => {
    document.title = unreadTitle(count);
  }, [count]);
  return count;
}

/** The Agents tab's Unread reply dot. Its own component so agent events re-render only the dot, not App and the page under it. */
function UnreadDot() {
  const unread = useUnreadCount();
  if (!unread) return null;
  return (
    <span className="absolute -right-2 -top-2 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-accent px-0.5 font-mono text-[9px] font-medium leading-none text-ink-950" title={`${unread} Unread repl${unread > 1 ? "ies" : "y"}`}>
      {unreadBadge(unread)}
    </span>
  );
}

/** `/issues/:project/:number` from the old Issues tab: the list, searched for `#number` in that project. */
function OldIssue() {
  const { project = "", number = "" } = useParams();
  return <Navigate to={`/issues?q=${encodeURIComponent(`#${number}`)}&project=${encodeURIComponent(project)}`} replace />;
}

function OldInterview() {
  const { id = "" } = useParams();
  return <Navigate to={interviewPath(id)} replace />;
}

function OldTask() {
  const { id } = useParams();
  return <Navigate to={oldTasksTarget(id, window.location.search)} replace />;
}

/** The Issues tab: from an agent's page, on that agent's group (the Issues page turns `from` into it). */
function issuesLink(path: string): string {
  const id = /^\/agents\/([^/]+)/.exec(path)?.[1];
  return id ? `/issues?from=${encodeURIComponent(id)}` : "/issues";
}

/** `/simulator`, also opened from a link: the Simulator where the server offers it, else a note that it's Mac-only. */
function SimulatorRoute() {
  const page = useSimulatorPage();
  if (page === "show") return <SimulatorPage />;
  if (page === "wait") return null;
  return (
    <div className="mx-auto max-w-3xl px-4 py-5">
      <h1 className="text-[15px] font-medium tracking-tight">Simulator</h1>
      <p className="mt-3 text-[13px] text-fg-3">The iOS Simulator is a Mac-only feature: it shows here when Loft runs on a Mac.</p>
    </div>
  );
}

export default function App() {
  const location = useLocation();
  const live = useLiveConnection();
  const offers = useOffered();
  const showSimulator = useNavSetting("show_simulator") && offers.simulator;
  const showLiveView = useNavSetting("show_live_view");
  // Six tabs (both optional ones on) need more room: their labels wait for lg, as six labelled tabs don't fit beside the
  // meters from 768 to about 850 px, and the bar tightens from 27rem, as six icons don't fit a 390 px phone's bar with a
  // permission pending (and once more below 24rem, for a 320-380 px phone).
  const six = showLiveView && showSimulator;
  const tab = ({ isActive }: { isActive: boolean }) =>
    cx(
      "relative flex items-center gap-1.5 whitespace-nowrap rounded-full px-3 py-1.5 text-[13px] transition-colors max-lg:px-2",
      six ? "max-[27rem]:px-1.5 max-[24rem]:px-1" : "max-[24rem]:px-1.5",
      isActive ? "text-fg" : "text-fg-3 hover:text-fg",
    );
  const label = six ? "max-lg:hidden" : "max-md:hidden";
  return (
    <div className="flex h-full flex-col">
      <header className="sticky top-0 z-40 border-b border-line bg-ink-950/80 backdrop-blur-xl">
        <div className="mx-auto flex h-14 max-w-[1600px] items-center gap-6 px-5 max-md:gap-3 max-md:px-4 max-[21rem]:gap-2 max-[21rem]:px-3">
          <NavLink to="/" className="flex items-center gap-2.5">
            <Logo />
            <span className="text-[15px] font-medium tracking-tight max-sm:hidden">loft</span>
          </NavLink>
          <nav className={cx("relative flex items-center gap-1 rounded-full border border-line bg-ink-900 p-1", six ? "max-[27rem]:gap-0 max-[27rem]:p-0.5" : "max-[24rem]:gap-0 max-[24rem]:p-0.5")}>
            {/* Off any tab's route (the Home), the pill fades out. */}
            <ElasticPill className={cx("inset-y-1 bg-white/[0.08]", six ? "max-[27rem]:inset-y-0.5" : "max-[24rem]:inset-y-0.5")} />
            <Tip left name="Projects" keys={goKeys("/projects")}>
              <NavLink to="/projects" className={tab} data-tab aria-label="Projects">
                <FolderGit2 className="size-3.5" /> <span className={label}>Projects</span>
              </NavLink>
            </Tip>
            <Tip left name="Agents" keys={goKeys("/agents")}>
              <NavLink to="/agents" className={tab} data-tab aria-label="Agents">
                {/* The dot sits on the icon so it still shows on phones, where the label hides. */}
                <span className="relative">
                  <Bot className="size-3.5" />
                  <UnreadDot />
                </span>{" "}
                <span className={label}>Agents</span>
              </NavLink>
            </Tip>
            <Tip left name="Issues" keys={goKeys("/issues")}>
              <NavLink to={issuesLink(location.pathname)} className={tab} data-tab aria-label="Issues">
                <ListTodo className="size-3.5" /> <span className={label}>Issues</span>
              </NavLink>
            </Tip>
            <Tip left name="Saved">
              <NavLink to="/saved" className={tab} data-tab aria-label="Saved">
                <Bookmark className="size-3.5" /> <span className={label}>Saved</span>
              </NavLink>
            </Tip>
            {showLiveView && (
              <Tip left name="Live view">
                <NavLink to="/live" className={tab} data-tab aria-label="Live view">
                  <Waypoints className="size-3.5" /> <span className={label}>Live view</span>
                </NavLink>
              </Tip>
            )}
            {showSimulator && (
              <Tip left name="Simulator" keys={goKeys("/simulator")}>
                <NavLink to="/simulator" className={tab} data-tab aria-label="Simulator">
                  <Smartphone className="size-3.5" /> <span className={label}>Simulator</span>
                </NavLink>
              </Tip>
            )}
          </nav>
          <div className="ml-auto flex min-w-0 items-center gap-4 whitespace-nowrap max-lg:gap-2 max-[21rem]:gap-1">
            <PendingBadge />
            <NeedsYouBadge live={live} />
            {/* The meters and the clock don't fit on a phone, nor the live dot: Help takes its place and says it. */}
            <div className="flex min-w-0 items-center gap-4 max-xl:hidden">
              <UpdateStatus live={live} />
              <UsageMeter live={live} />
              {/* Six tabs leave "Update to <sha>" no room at 1280-1439 even without the clock: TempMeter (RAM and
                  temperature) makes way. */}
              <TempMeter live={live} className={six ? "max-[90rem]:hidden" : undefined} />
            </div>
            <span className="flex items-center gap-1.5 font-mono text-[11px] text-fg-3 max-sm:hidden" title={live ? "Live event stream connected" : "Reconnecting to backend…"}>
              <span className={cx("size-1.5 rounded-full", live ? "bg-good animate-pulse-soft" : "bg-bad")} />
              <span>{live ? "live" : "offline"}</span>
            </span>
            {/* Five or six tabs leave "Update to <sha>" no room at 1280-1439: the clock makes way, after the branch and the
                Update label. */}
            <span className={showLiveView || showSimulator ? "max-[90rem]:hidden" : "max-xl:hidden"}>
              <Clock />
            </span>
            <HelpMenu live={live} />
            <Tip name="Settings" keys={goKeys("/settings")}>
              <NavLink to="/settings" aria-label="Settings" className={({ isActive }) => cx("rounded-full p-1.5 transition-colors", isActive ? "bg-white/[0.08] text-fg" : "text-fg-3 hover:text-fg")}>
                <SettingsIcon className="size-4" />
              </NavLink>
            </Tip>
          </div>
        </div>
      </header>
      <UpdateBanner live={live} />
      <Shortcuts />
      <Toaster />
      <Talk />
      <VoiceSetup />
      <main className="min-h-0 flex-1">
        <Routes>
          <Route path="/" element={<HomePage />} />
          <Route path="/stats" element={<HomePage />} />
          <Route path="/projects" element={<ProjectsPage />} />
          <Route path="/projects/:name" element={<ProjectPage />} />
          <Route path="/projects/:name/settings" element={<ProjectPage />} />
          <Route path="/agents" element={<AgentsPage />} />
          <Route path="/agents/:id" element={<AgentsPage />} />
          {/* The interview's old page, and the apps' deep links: now a modal over the chat. */}
          <Route path="/agents/:id/interview" element={<OldInterview />} />
          {/* The old GitHub Issues tab's links: each opens that issue, found in the list. */}
          <Route path="/issues" element={<TasksPage />} />
          <Route path="/issues/:id" element={<TasksPage />} />
          <Route path="/issues/:project/:number" element={<OldIssue />} />
          {/* Issues were once "tasks": old links keep working. */}
          <Route path="/tasks" element={<OldTask />} />
          <Route path="/tasks/:id" element={<OldTask />} />
          <Route path="/needs-you" element={<NeedsYouPage />} />
          <Route path="/saved" element={<SavedPage />} />
          <Route path="/saved/:id" element={<SavedPage />} />
          <Route path="/simulator" element={<SimulatorRoute />} />
          {/* Offered only while Settings → Navigation's "Show Live view" is on; otherwise it goes Home. */}
          {showLiveView !== null && <Route path="/live" element={showLiveView ? <LiveViewPage /> : <Navigate to="/" replace />} />}
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/settings/clean" element={<CleanPage />} />
        </Routes>
      </main>
    </div>
  );
}
