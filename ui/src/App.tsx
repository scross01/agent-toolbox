import React, { Component, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  applyPlan,
  loadSnapshot,
  mergeUsage,
  planMcpDelete,
  planMcpToggle,
  planSkillDelete,
  planSkillUnlink,
  setFindingIgnored,
  undoWrite,
  type Loaded,
} from "./api";
import type { IgnoredFinding, McpServer, Plan, Selection, Snapshot, View } from "./types";
import { Toast, type ToastState } from "./toast";
import { HistorySheet } from "./history-sheet";
import {
  INITIAL_NAV,
  back,
  canGoBack,
  canGoForward,
  forward,
  initialHistory,
  record,
  replacePresent,
  type NavState,
} from "./history";
import { NAV } from "./destinations";
import { DiffSheet } from "./diff-sheet";
import { relativeTime } from "./format";
import { Dash } from "./mono";
import { escapeAction, followView, jumpTo } from "./navigation";
import { Inspector } from "./inspector";
import { reconcileSelection } from "./selection";
import { CommandPalette } from "./palette";
import { AgentsView } from "./views/agents-view";
import { FindingsView } from "./views/findings-view";
import { McpView } from "./views/mcp-view";
import { ProvidersView } from "./views/providers-view";
import { Overview } from "./views/overview";
import { SkillsView } from "./views/skills-view";
import { UsageView } from "./views/usage-view";

/// A render error in one region must not blank the panel: the shell, the rail
/// and every other destination stay usable.
class Boundary extends Component<
  { label: string; className?: string; children: React.ReactNode },
  { error: Error | null }
> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error) {
    console.error("Agent Toolbox render error", error);
  }

  render() {
    if (this.state.error) {
      return (
        <div className={this.props.className ?? "canvas-inner"}>
          <div className="empty">
            <span className="title">{this.props.label} could not be rendered</span>
            <p className="mono prewrap">
              {String(this.state.error)}
            </p>
            <button className="btn" onClick={() => this.setState({ error: null })}>
              Retry
            </button>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

/// The palette opens on ⌘K on macOS and Ctrl K everywhere else, so the hint in
/// the search box names the key the platform actually has.
const SEARCH_SHORTCUT = /Mac|iPhone|iPad|iPod/.test(navigator.userAgent) ? "⌘K" : "Ctrl K";

/// The theme the app opens with: the user's saved choice, else the OS
/// preference. A chosen theme persists across launches.
const THEME_KEY = "atb.theme";
function initialTheme(): "dark" | "light" {
  try {
    const saved = window.localStorage.getItem(THEME_KEY);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // Storage can be unavailable; fall back to the OS preference.
  }
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

/// What the strip and the note call each source. `tauri` and `server` need no
/// note; the rest must say where their rows came from, or that there are none.
/// One map, so the word and its note cannot drift apart.
const SOURCE: Record<Loaded["source"], { word: string | null; note: string | null }> = {
  tauri: { word: null, note: null },
  server: { word: null, note: null },
  static: {
    word: "Saved snapshot",
    note: "Loaded a saved snapshot; Rescan needs the local server or the desktop app.",
  },
  demo: {
    word: "Sample data",
    note: "No snapshot source answered. Run `atb serve` or open the desktop app for real files.",
  },
  empty: {
    word: "No data",
    note: "No snapshot source answered. Run `atb serve` or open the desktop app for real files.",
  },
};

export default function App() {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  // One navigation state: destination, selection, Escape return point and
  // whether the inspector is open. A history entry is a whole one of these,
  // so Back reverses exactly what one action changed.
  const [history, setHistory] = useState(() => initialHistory(INITIAL_NAV));
  const nav = history.present;
  const { view, selection, returnView, inspectorOpen } = nav;
  const [palette, setPalette] = useState(false);
  const [density, setDensity] = useState<"compact" | "comfortable">("compact");
  const [theme, setTheme] = useState<"dark" | "light">(initialTheme);
  const [scanning, setScanning] = useState(false);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [applying, setApplying] = useState(false);
  // A failure is an alert, a confirmation a status: a screen reader should not
  // read "Apply failed" as quietly as "Applied".
  const [toast, setToast] = useState<ToastState | null>(null);
  // The plan the current toast can undo, if any. A separate binding so a
  // callback can use it without re-reading a narrowed property.
  const undo = toast?.undo;
  const [historyOpen, setHistoryOpen] = useState(false);
  // Only the newest request of each kind may install its result: an older
  // response arriving late must not replace a newer snapshot or diff.
  const scanGeneration = useRef(0);
  const planGeneration = useRef(0);

  /// Every navigation goes through here; one call is one block.
  const navigate = useCallback((change: Partial<NavState>) => {
    setHistory((current) => record(current, { ...current.present, ...change }));
  }, []);

  /// Selection-only changes: a table row, a finding, a link in the inspector.
  const select = useCallback(
    (next: Selection) => navigate({ selection: next }),
    [navigate],
  );

  const toggleInspector = useCallback(() => {
    setHistory((current) =>
      record(current, {
        ...current.present,
        inspectorOpen: !current.present.inspectorOpen,
      }),
    );
  }, []);

  // The snapshot a restored selection is checked against. A ref because the
  // key listener is registered once and the snapshot arrives later.
  const snapshotRef = useRef<Snapshot | null>(null);
  if (loaded) snapshotRef.current = loaded.snapshot;

  /// One back/forward step. A restored entry is reconciled against the current
  /// snapshot: the view stays, a selection that no longer exists is dropped.
  const stepHistory = useCallback((direction: "back" | "forward") => {
    setHistory((current) => {
      const moved = direction === "back" ? back(current) : forward(current);
      if (moved === current) return current;
      const snapshot = snapshotRef.current;
      const selection = snapshot
        ? reconcileSelection(moved.present.selection, snapshot)
        : moved.present.selection;
      return selection === moved.present.selection
        ? moved
        : { ...moved, present: { ...moved.present, selection } };
    });
  }, []);

  const refresh = useCallback(async (fresh = false) => {
    const mine = ++scanGeneration.current;
    setScanning(true);
    try {
      // The snapshot already carries usage, read once by the core. Only the
      // per-agent `monitored` flag is added here, from that same answer; asking
      // Agents View again would double every probe on open.
      const next = await loadSnapshot(fresh);
      if (mine !== scanGeneration.current) return;
      setLoaded(
        next.snapshot.usage
          ? { ...next, snapshot: mergeUsage(next.snapshot, next.snapshot.usage) }
          : next,
      );
      // A rescan can remove a finding; its id decides whether the selection
      // still names one. This updates the present block in place: a rescan is
      // not a navigation and must not add a history entry.
      setHistory((current) =>
        replacePresent(current, {
          ...current.present,
          selection: reconcileSelection(current.present.selection, next.snapshot),
        }),
      );
    } catch (error) {
      if (mine !== scanGeneration.current) return;
      const detail = error instanceof Error ? error.message : String(error);
      setToast({ text: `Scan failed: ${detail}`, error: true });
    } finally {
      if (mine === scanGeneration.current) setScanning(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      window.localStorage.setItem(THEME_KEY, theme);
    } catch {
      // Storage can be unavailable in a locked-down webview; the choice still
      // applies for this session.
    }
  }, [theme]);

  useEffect(() => {
    document.documentElement.style.setProperty("--row", density === "compact" ? "28px" : "36px");
  }, [density]);

  useKeyboardShortcuts({
    palette,
    planOpen: plan !== null,
    returnView,
    historyOpen,
    setPalette,
    setPlan,
    toggleInspector,
    stepHistory,
    navigate,
  });

  /// Every plan request goes through here: only the latest may open the sheet,
  /// so clicking two rows quickly cannot preview the older one.
  const requestPlan = useCallback(async (build: () => Promise<Plan>) => {
    const mine = ++planGeneration.current;
    setToast(null);
    try {
      const next = await build();
      if (mine === planGeneration.current) setPlan(next);
    } catch (error) {
      if (mine === planGeneration.current) {
        const detail = error instanceof Error ? error.message : String(error);
        setToast({ text: `Cannot compute a diff: ${detail}`, error: true });
      }
    }
  }, []);

  const startToggle = useCallback(
    (server: McpServer, enabled: boolean) =>
      requestPlan(() => planMcpToggle(server.agent, server.name, server.source.file, enabled)),
    [requestPlan],
  );

  const startDelete = useCallback(
    (server: McpServer) =>
      requestPlan(() => planMcpDelete(server.agent, server.name, server.source.file)),
    [requestPlan],
  );

  /// A skill file and every link to it: one plan, so the sheet lists the whole
  /// change before anything moves.
  const startSkillDelete = useCallback(
    (path: string) => requestPlan(() => planSkillDelete(path)),
    [requestPlan],
  );

  const startSkillUnlink = useCallback(
    (path: string) => requestPlan(() => planSkillUnlink(path)),
    [requestPlan],
  );

  const commitPlan = useCallback(async () => {
    if (!plan) return;
    setApplying(true);
    try {
      const op = plan.op;
      const applied = await applyPlan(plan.id);
      setPlan(null);
      setToast({
        text: `Applied ${op}. Backup kept${applied.backup ? ` at ${applied.backup}` : ""}; you can undo this, or run atb undo.`,
        error: false,
        undo: { id: applied.id, label: op },
      });
      await refresh();
    } catch (error) {
      setToast({ text: `Apply failed: ${String(error)}`, error: true });
    } finally {
      setApplying(false);
    }
  }, [plan, refresh]);

  /// Restore one applied plan. The core decides: it refuses when the file changed
  /// after the preview, and its message is shown verbatim rather than retried.
  const undoApplied = useCallback(
    async (undo: { id: string; label: string }) => {
      try {
        const restored = await undoWrite(undo.id);
        if (restored === 0) {
          // The id was already consumed or is unknown: not a success.
          setToast({ text: "Nothing to undo", error: false });
          return;
        }
        setToast({ text: `Undone (${undo.label}).`, error: false });
        await refresh();
      } catch (error) {
        setToast({
          text: error instanceof Error ? error.message : String(error),
          error: true,
        });
      }
    },
    [refresh],
  );

  /// The one place an ignore is written. The core owns the store; a rescan
  /// then updates every count, badge and list from the same snapshot.
  const setIgnored = useCallback(
    async (target: IgnoredFinding, ignored: boolean) => {
      try {
        await setFindingIgnored({ ...target, ignored });
        await refresh();
      } catch (error) {
        setToast({
          text: error instanceof Error ? error.message : String(error),
          error: true,
        });
      }
    },
    [refresh],
  );

  const counts = useMemo<RailCounts | null>(() => {
    if (!loaded) return null;
    const c = loaded.snapshot.counters;
    return {
      // The Agents badge counts what this machine actually has: installed or
      // config-only (residual configuration). A not-found row is registry
      // knowledge, not an agent here.
      agents: loaded.snapshot.agents.filter((agent) => agent.state !== "not_found").length,
      mcp: c.mcp_servers,
      providers: c.model_providers,
      skills: c.skills,
      findings: c.findings,
      ignored: c.ignored ?? 0,
      broken: c.broken,
      credentials: c.credentials,
      usage: loaded.snapshot.usage?.total_sessions ?? null,
    };
  }, [loaded]);

  // A rail or palette jump is a fresh destination, not a place to come back
  // to; a name click in the panel is, and records the view it leaves. The
  // decision lives here alone, so the inspector only asks for a view.
  //
  // These two hooks sit above the early returns: the first render has no
  // snapshot, so a hook after them would run in a later render only and React
  // would refuse to render the app at all.
  const goTo = useCallback((next: View, opened?: Selection) => {
    setHistory((current) => {
      const step = jumpTo(next);
      return record(current, {
        ...current.present,
        ...step,
        // A navigation that names a row must not select it invisibly.
        ...(opened !== undefined ? { selection: opened, inspectorOpen: true } : {}),
      });
    });
  }, []);
  // The Overview tiles promise details, not just a selection: the inspector
  // may have been closed with ⌘I, and a selection it does not show is not what
  // the tile meant. Only the landing canvas reopens it; a table row keeps the
  // reader's choice.
  const selectInInspector = useCallback(
    (next: Selection) => {
      navigate({ selection: next, inspectorOpen: true });
    },
    [navigate],
  );
  const followFromPanel = useCallback((next: View, opened?: Selection) => {
    setHistory((current) => {
      const step = followView(current.present.view, next, current.present.returnView);
      return record(current, {
        ...current.present,
        ...step,
        ...(opened !== undefined ? { selection: opened } : {}),
      });
    });
  }, []);

  // One block per step, disabled at each end. Text glyphs, not an icon: the
  // mark set has no arrow. An overlay owns the keys and the pointer while it
  // is open, so the buttons are disabled with it, exactly like the shortcuts.
  const overlayOpen = palette || plan !== null || historyOpen;
  const historyControls = (
    <div className="history-nav">
      <button
        type="button"
        className="iconbtn"
        aria-label="Back"
        title="Back (⌘[)"
        disabled={overlayOpen || !canGoBack(history)}
        onClick={() => stepHistory("back")}
      >
        ←
      </button>
      <button
        type="button"
        className="iconbtn"
        aria-label="Forward"
        title="Forward (⌘])"
        disabled={overlayOpen || !canGoForward(history)}
        onClick={() => stepHistory("forward")}
      >
        →
      </button>
    </div>
  );

  // Before the first snapshot (and when no source answers), the rail and its
  // destinations stay: an empty shell with one Retry button hides where the app
  // can go, and a failed retry has no toast to appear in.
  const firstRunChrome = (main: React.ReactNode) => (
    <div className="app inspector-closed">
      <div className="topstrip">{historyControls}</div>
      <Rail
        view={view}
        counts={null}
        host={null}
        firstRun
        scanning={scanning}
        foot={scanning ? "Scanning…" : "No scan yet"}
        onNavigate={goTo}
        onRescan={() => void refresh(true)}
      />
      <main className="canvas">{main}</main>
      {toast ? (
        <Toast
          toast={toast}
          onDismiss={() => setToast(null)}
          onUndo={undo ? () => void undoApplied(undo) : undefined}
        />
      ) : null}
    </div>
  );

  if (!loaded) {
    return firstRunChrome(
      <div className="canvas-inner">
        <h1 className="page-title">Inventorying this machine…</h1>
        <p className="dim">Probing registry paths and reading configuration on disk.</p>
      </div>,
    );
  }

  // An empty snapshot is not a machine with zero agents and no findings. Say
  // that no source answered, and offer the one action that can change it.
  if (loaded.source === "empty") {
    return firstRunChrome(
      <div className="canvas-inner">
        <h1 className="page-title">No data source</h1>
        <p className="dim">
          Agent Toolbox could not read this machine. Run <code>atb serve</code> or open the
          desktop app, then retry.
        </p>
        <button className="btn primary" onClick={() => void refresh(true)} disabled={scanning}>
          {scanning ? "Retrying…" : "Retry"}
        </button>
      </div>,
    );
  }

  const { snapshot } = loaded;
  const { word, note } = SOURCE[loaded.source];

  const shared = {
    snapshot,
    selection,
    onSelect: select,
    onToggleServer: startToggle,
    onRescan: () => void refresh(true),
    onNavigate: goTo,
    onOpenHistory: () => setHistoryOpen(true),
    onSetIgnored: (target: IgnoredFinding, ignored: boolean) =>
      void setIgnored(target, ignored),
  };

  return (
    // The grid lives in CSS so the 1100px breakpoint can win: an inline column
    // style beats the media query and kept a 336px empty column.
    <div className={`app ${inspectorOpen ? "" : "inspector-closed"}`}>
      <TopStrip
        history={historyControls}
        view={view}
        word={word}
        density={density}
        theme={theme}
        scanning={scanning}
        onNavigate={goTo}
        onSearch={() => setPalette(true)}
        onDensity={() =>
          setDensity((d) => (d === "compact" ? "comfortable" : "compact"))
        }
        onTheme={() => setTheme((t) => (t === "dark" ? "light" : "dark"))}
        onRescan={() => {
          // A new scan may clear a stale error; the toast an apply just wrote
          // survives, because refresh no longer touches it.
          setToast(null);
          void refresh(true);
        }}
      />

      <Rail
        view={view}
        counts={counts}
        host={snapshot.host}
        firstRun={false}
        scanning={scanning}
        foot={
          scanning
            ? "Scanning…"
            : `Scanned ${snapshot.probes.length} locations · ${relativeTime(snapshot.generated_at)}`
        }
        onNavigate={goTo}
        onRescan={() => void refresh(true)}
      />

      <main className="canvas">
        {scanning ? <div className="scanbar" role="status" aria-label="Scanning" /> : null}
        {note ? (
          <div className="canvas-inner pb-0">
            <div className="filterbar stack-0">
              <b>{word}</b>
              <span className="dim">· {note}</span>
            </div>
          </div>
        ) : null}

        {/* Keyed by the destination: a caught render error belongs to the
            view that threw and must not follow the user to the next one. */}
        <Boundary label="This view" key={view}>
          {view === "overview" ? <Overview {...shared} onSelect={selectInInspector} /> : null}
          {view === "agents" ? <AgentsView {...shared} /> : null}
          {view === "mcp" ? <McpView {...shared} /> : null}
          {view === "providers" ? <ProvidersView {...shared} /> : null}
          {view === "skills" ? <SkillsView {...shared} /> : null}
          {view === "usage" ? <UsageView {...shared} /> : null}
          {view === "findings" ? <FindingsView {...shared} /> : null}
        </Boundary>
      </main>

      {inspectorOpen ? (
        <Boundary label="The inspector" key={selection?.kind ?? "none"}>
          <Inspector
            snapshot={snapshot}
            selection={selection}
            onClose={() => {
              if (selection) select(null);
              else navigate({ inspectorOpen: false });
            }}
            onToggleServer={startToggle}
            onDeleteServer={startDelete}
            onSkillDelete={startSkillDelete}
            onSkillUnlink={startSkillUnlink}
            onSelect={select}
            onNavigate={followFromPanel}
            onSetIgnored={setIgnored}
          />
        </Boundary>
      ) : null}

      {palette ? (
        <CommandPalette
          snapshot={snapshot}
          onClose={() => setPalette(false)}
          onNavigate={goTo}
          onRescan={() => void refresh(true)}
        />
      ) : null}

      {plan ? (
        <DiffSheet plan={plan} busy={applying} onClose={() => setPlan(null)} onApply={commitPlan} />
      ) : null}

      {toast ? (
        <Toast
          toast={toast}
          onDismiss={() => setToast(null)}
          onUndo={undo ? () => void undoApplied(undo) : undefined}
        />
      ) : null}

      {historyOpen ? (
        <HistorySheet
          onClose={() => setHistoryOpen(false)}
          onUndo={(id, op) => undoApplied({ id, label: op })}
        />
      ) : null}
    </div>
  );
}

export interface RailCounts {
  agents: number;
  mcp: number;
  providers: number;
  skills: number;
  findings: number;
  ignored: number;
  broken: number;
  credentials: number;
  usage: number | null;
}

export interface RailEntry {
  view: View;
  label: string;
  count: number | null;
  title?: string;
}

/// The rail's data: one entry per destination with its count (null = unknown)
/// and the findings tooltip. First run has no counts and no host.
export function railItems(
  counts: RailCounts | null,
  host: string | null,
): { entries: RailEntry[]; host: string | null } {
  const entries = NAV.map((item) => {
    const count =
      counts === null
        ? null
        : item.view === "agents"
          ? counts.agents
          : item.view === "mcp"
            ? counts.mcp
            : item.view === "providers"
              ? counts.providers
              : item.view === "skills"
                ? counts.skills
                : item.view === "usage"
                  ? counts.usage
                  : item.view === "findings"
                    ? counts.findings
                    : null;
    return {
      view: item.view,
      label: item.label,
      count,
      title:
        item.view === "findings" && counts?.ignored
          ? `${counts.findings} active, ${counts.ignored} ignored`
          : undefined,
    };
  });
  return { entries, host };
}

/// The one rail: the first-run shell and the normal shell differ only in what
/// the entries say, never in the markup.
function Rail({
  view,
  counts,
  host,
  firstRun,
  scanning,
  foot,
  onNavigate,
  onRescan,
}: {
  view: View;
  counts: RailCounts | null;
  host: string | null;
  firstRun: boolean;
  scanning: boolean;
  foot: string;
  onNavigate: (next: View) => void;
  onRescan: () => void;
}) {
  const { entries, host: shownHost } = railItems(counts, host);
  return (
    <aside className="rail" aria-label="Navigation rail">
      {firstRun ? (
        <div className="rail-brand">
          <span className="name">Agent Toolbox</span>
          <span className="ver">atb 0.2.0</span>
        </div>
      ) : (
        <button
          type="button"
          className="rail-brand"
          title="Back to Overview"
          aria-label="Overview"
          onClick={() => onNavigate("overview")}
        >
          <span className="name">Agent Toolbox</span>
          <span className="ver">atb 0.2.0 · {shownHost}</span>
        </button>
      )}
      <nav className="rail-nav" aria-label="Destinations">
        {entries.map((item) => (
          <button
            key={item.view}
            className={`rail-item ${view === item.view ? "active" : ""}`}
            aria-current={view === item.view ? "page" : undefined}
            title={item.title}
            onClick={() => onNavigate(item.view)}
          >
            {item.label}
            {!firstRun && (item.count !== null || item.view === "usage") ? (
              <span className="count">
                {item.count === null ? <Dash /> : item.count.toLocaleString()}
              </span>
            ) : null}
          </button>
        ))}
      </nav>
      <div className="rail-foot">
        <span>{foot}</span>
        {/* Only the first-run shell owns a Retry here; the normal shell's Rescan
            is the primary control in the top strip, so it is not repeated. */}
        {firstRun ? (
          <button
            className="iconbtn"
            onClick={onRescan}
            disabled={scanning}
          >
            {scanning ? "Scanning…" : "Retry"}
          </button>
        ) : null}
      </div>
    </aside>
  );
}

/// The top strip: history, breadcrumb, search and the view switches. One
/// component, so the first-run shell and the normal one cannot drift.
function TopStrip({
  history,
  view,
  word,
  density,
  theme,
  scanning,
  onNavigate,
  onSearch,
  onDensity,
  onTheme,
  onRescan,
}: {
  history: React.ReactNode;
  view: View;
  word: string | null;
  density: "compact" | "comfortable";
  theme: "dark" | "light";
  scanning: boolean;
  onNavigate: (next: View) => void;
  onSearch: () => void;
  onDensity: () => void;
  onTheme: () => void;
  onRescan: () => void;
}) {
  return (
    <header className="topstrip">
      {history}
      <div className="breadcrumb">
        {/* The brand is the way back to the landing canvas: the rail's six
            destinations leave it, and Escape only undoes a name click. */}
        {view === "overview" ? (
          <span>Agent Toolbox</span>
        ) : (
          <button
            type="button"
            className="crumb-home"
            title="Back to Overview"
            onClick={() => onNavigate("overview")}
          >
            Agent Toolbox
          </button>
        )}
        <span aria-hidden="true">/</span>
        <b>{NAV.find((item) => item.view === view)?.label ?? "Overview"}</b>
        {word ? <span className="micro">· {word.toLowerCase()}</span> : null}
      </div>

      <button className="searchbox" onClick={onSearch} aria-label="Search">
        <span>Search agents, servers, skills…</span>
        <kbd>{SEARCH_SHORTCUT}</kbd>
      </button>

      <button
        className="iconbtn"
        onClick={onDensity}
        title="Row density"
        aria-label="Row density"
        aria-pressed={density === "compact"}
      >
        {density === "compact" ? "Compact" : "Comfortable"}
      </button>
      <button
        className="iconbtn"
        onClick={onTheme}
        title="Theme"
        aria-label="Theme"
        aria-pressed={theme === "light"}
      >
        {theme === "dark" ? "Dark" : "Light"}
      </button>
      <button className="btn primary" onClick={onRescan} disabled={scanning}>
        {scanning ? "Scanning…" : "Rescan"}
      </button>
    </header>
  );
}

/// The one key listener. It is subscribed once: what Escape should do is read
/// from a ref, so opening the palette does not tear down and rebuild it.
function useKeyboardShortcuts({
  palette,
  planOpen,
  returnView,
  historyOpen,
  setPalette,
  setPlan,
  toggleInspector,
  stepHistory,
  navigate,
}: {
  palette: boolean;
  planOpen: boolean;
  returnView: View | null;
  historyOpen: boolean;
  setPalette: React.Dispatch<React.SetStateAction<boolean>>;
  setPlan: React.Dispatch<React.SetStateAction<Plan | null>>;
  toggleInspector: () => void;
  stepHistory: (step: "back" | "forward") => void;
  navigate: (change: Partial<NavState>) => void;
}) {
  const keyState = useRef({ palette, plan: planOpen, returnView, historyOpen });
  useEffect(() => {
    keyState.current = { palette, plan: planOpen, returnView, historyOpen };
  });

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const meta = event.metaKey || event.ctrlKey;
      const { palette, plan, returnView, historyOpen } = keyState.current;
      if (meta && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPalette((open) => !open);
      }
      if (meta && event.key.toLowerCase() === "i") {
        event.preventDefault();
        toggleInspector();
      }
      // Browser conventions: ⌘[ / ⌘] and Alt+←/→. An overlay or a text field
      // keeps the keys for itself.
      const typing =
        event.target instanceof HTMLElement &&
        event.target.closest("input, textarea, [contenteditable='true']") !== null;
      if (!palette && !plan && !historyOpen && !typing) {
        if ((meta && event.key === "[") || (event.altKey && event.key === "ArrowLeft")) {
          event.preventDefault();
          stepHistory("back");
        } else if ((meta && event.key === "]") || (event.altKey && event.key === "ArrowRight")) {
          event.preventDefault();
          stepHistory("forward");
        }
      }
      if (event.key === "Escape") {
        const action = escapeAction(palette, plan, returnView);
        if (!action) return;
        if (action.kind === "palette") {
          setPalette(false);
          return;
        }
        if (action.kind === "plan") {
          setPlan(null);
          return;
        }
        // One level back, to the view a name click left. A rail or palette
        // jump clears the return point, so this never rewinds past one.
        navigate({ view: action.view, returnView: null });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate, stepHistory, toggleInspector, setPalette, setPlan]);
}
