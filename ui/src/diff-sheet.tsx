import { useFocusTrap } from "./focus";
import type { DiffLine, Plan } from "./types";

export function DiffSheet({
  plan,
  busy,
  onClose,
  onApply,
}: {
  plan: Plan;
  busy: boolean;
  onClose: () => void;
  onApply: () => void;
}) {
  const counts = plan.diff.reduce(
    (acc, line: DiffLine) => {
      if (line.kind === "add") acc.add += 1;
      if (line.kind === "remove") acc.remove += 1;
      return acc;
    },
    { add: 0, remove: 0 },
  );

  const { ref, trap } = useFocusTrap<HTMLDivElement>();
  return (
    <div
      className="diffsheet"
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-label="Diff"
      onKeyDown={trap}
    >
      <div className="diffsheet-head">
        <span className="micro">{plan.op}</span>
        <span className="path">{plan.target}</span>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          +{counts.add} −{counts.remove}
        </span>
        <button className="iconbtn" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="diffsheet-body">
        {plan.diff.map((line, index) => (
          <div className={`diff-line ${line.kind}`} key={index}>
            {line.kind === "add" ? "+ " : line.kind === "remove" ? "- " : line.kind === "skip" ? "  " : "  "}
            {line.text}
          </div>
        ))}
      </div>
      <div className="diffsheet-foot">
        <span className="dim" style={{ fontSize: "var(--font-small)" }}>
          A backup is written before the change and <span className="mono">atb undo</span> restores it.
        </span>
        <span style={{ marginLeft: "auto" }} />
        <button className="btn" onClick={onClose}>
          Cancel
        </button>
        <button className="btn primary" disabled={busy} onClick={onApply}>
          {busy ? "Applying…" : "Apply diff"}
        </button>
      </div>
    </div>
  );
}

export function EmptyState({
  title,
  children,
  action,
}: {
  title: string;
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <div className="empty">
      <span className="title">{title}</span>
      <p>{children}</p>
      {action}
    </div>
  );
}
