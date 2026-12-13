import { useEffect, useState } from "react";
import { loadJournal } from "./api";
import { useFocusTrap } from "./focus";
import { relativeTime } from "./format";
import type { JournalEntry } from "./types";

/// The journal stores epoch seconds; show how long ago, or the raw value when
/// it is not a number.
function when(at: string): string {
  const seconds = Number(at);
  if (!Number.isFinite(seconds) || seconds <= 0) return at;
  return relativeTime(new Date(seconds * 1000).toISOString());
}

/// One row per entry, newest first. Pure so a render test can hold two fake
/// entries without a DOM or a journal on disk. `expected` is a fingerprint of
/// the bytes undo must replace: it is never rendered. A pending entry is shown
/// as incomplete (a vendor action that never finished), never hidden.
export function JournalRows({
  entries,
  onUndo,
  busy,
}: {
  entries: JournalEntry[];
  onUndo: (entry: JournalEntry) => void;
  busy?: string | null;
}) {
  return (
    <>
      {[...entries].reverse().map((entry) => (
        <div className="history-row" key={`${entry.id}-${entry.target}`}>
          <span className="value">{entry.op}</span>
          <span className="path">{entry.target}</span>
          <span className="micro">
            {when(entry.at)}
            {entry.backup ? ` · backup ${entry.backup}` : ""}
          </span>
          {entry.state === "done" ? (
            <button
              type="button"
              className="btn"
              disabled={busy === entry.id}
              onClick={() => onUndo(entry)}
            >
              {busy === entry.id ? "Undoing…" : "Undo"}
            </button>
          ) : (
            <span className="micro" title="The vendor action never finished">
              incomplete
            </span>
          )}
        </div>
      ))}
    </>
  );
}

/// Every applied plan the core can still restore. It reads the same journal
/// `atb undo` does.
export function HistorySheet({
  onClose,
  onUndo,
}: {
  onClose: () => void;
  onUndo: (id: string, op: string) => Promise<void>;
}) {
  const [entries, setEntries] = useState<JournalEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const { ref, trap } = useFocusTrap<HTMLDivElement>();

  const reload = async () => {
    try {
      setEntries(await loadJournal());
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  useEffect(() => {
    void reload();
  }, []);

  const undo = async (entry: JournalEntry) => {
    setBusy(entry.id);
    try {
      await onUndo(entry.id, entry.op);
      await reload();
    } finally {
      setBusy(null);
    }
  };

  return (
    <div
      className="diffsheet historysheet"
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-label="Recent edits"
      onKeyDown={(event) => {
        trap(event);
        if (event.key === "Escape") {
          // The app's window listener must not also step a view back.
          event.stopPropagation();
          onClose();
        }
      }}
    >
      <div className="diffsheet-head">
        <span className="micro">Recent edits</span>
        <span className="micro meta">
          {entries === null ? "reading…" : `${entries.length} journal entries`}
        </span>
        <button className="iconbtn" style={{ marginLeft: "auto" }} onClick={onClose}>
          Close
        </button>
      </div>
      <div className="diffsheet-body history-body">
        {error ? (
          <p role="alert" className="mono" style={{ color: "var(--lamp-broken)" }}>
            {error}
          </p>
        ) : entries === null ? (
          <p className="dim">Reading the journal…</p>
        ) : entries.length === 0 ? (
          <p className="dim">No edits yet. Applied changes appear here until they are undone.</p>
        ) : (
          <JournalRows entries={entries} onUndo={(entry) => void undo(entry)} busy={busy} />
        )}
      </div>
    </div>
  );
}
