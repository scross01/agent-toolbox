import { useState } from "react";
import { AgentMark } from "../agent-mark";
import { SEVERITY_GLYPH, SEVERITY_WORD } from "../format";
import { agentName } from "../view-shared";
import { Lamp } from "../lamps";
import { CopyPath, copyText } from "../mono";
import type { Finding, Selection, Snapshot, View } from "../types";
import { REVEAL_LABEL, desktopInvoke, openOnDisk } from "./desktop";

/// The vendor whose own database holds a finding's evidence, if any: those rows
/// cannot be edited from here, so the panel says where the change belongs. The
/// core names the app on the row; this never derives it from an agent name.
function appDatabaseFor(snapshot: Snapshot, file: string): string | null {
  return snapshot.mcp.find((entry) => entry.read_only && entry.source.file === file)?.app ?? null;
}

/// One finding: what it is, where the evidence is, and what to do about it.
export function FindingPanel({
  snapshot,
  finding,
  onSelect,
  onNavigate,
}: {
  snapshot: Snapshot;
  finding: Finding;
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View) => void;
}) {
  const appDatabase = appDatabaseFor(snapshot, finding.evidence.file);
  const [openError, setOpenError] = useState<string | null>(null);
  const open = (action: "reveal" | "edit") => {
    openOnDisk(action, finding.evidence.file).catch((error) =>
      setOpenError(error instanceof Error ? error.message : String(error)),
    );
  };

  return (
    <>
      <Lamp
        tone={finding.severity === "blocker" ? "broken" : finding.severity === "attention" ? "attention" : "faint"}
        glyph={SEVERITY_GLYPH[finding.severity]}
      >
        {SEVERITY_WORD[finding.severity]}
      </Lamp>
      <p style={{ margin: 0, color: "var(--ink-muted)", fontSize: "var(--font-body)", lineHeight: "19px" }}>{finding.detail}</p>
      <div className="field">
        <span className="micro">Evidence</span>
        <span className="pathrow">
          <span className="value" style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}>
            {finding.evidence.file}
            {finding.evidence.line ? `:${finding.evidence.line}` : ""}
          </span>
          <CopyPath
            text={`${finding.evidence.file}${finding.evidence.line ? `:${finding.evidence.line}` : ""}`}
            label="evidence path"
          />
        </span>
      </div>
      {appDatabase ? (
        <div className="field">
          <span className="micro" style={{ color: "var(--lamp-attention)" }}>
            app database
          </span>
          <span className="value plain">
            Change this server inside {appDatabase} — its settings live in the app's own
            database, so Agent Toolbox cannot rewrite them.
          </span>
        </div>
      ) : null}
      <div className="field">
        <span className="micro">Kind</span>
        <span className="value">{finding.kind.replace(/_/g, " ")}</span>
      </div>
      {finding.agents?.length ? (
        <div className="field">
          <span className="micro">Agents</span>
          <div className="finding-agentlist">
            {finding.agents.map((id) => {
              const name = agentName(snapshot.agents, id);
              return (
                <button
                  type="button"
                  className="finding-agent"
                  key={id}
                  title={`Open ${name}`}
                  onClick={() => {
                    onSelect({ kind: "agent", id });
                    onNavigate("agents");
                  }}
                >
                  <AgentMark id={id} size={12} title={name} />
                  <span className="value">{name}</span>
                </button>
              );
            })}
          </div>
        </div>
      ) : null}
      {finding.remediation ? (
        <div className="field">
          <span className="micro">Remediation</span>
          <span className="value plain">{finding.remediation}</span>
        </div>
      ) : null}
      {openError ? (
        <p role="alert" className="mono" style={{ color: "var(--lamp-broken)" }}>
          {openError}
        </p>
      ) : null}
      <div className="actions">
        <button
          className="btn"
          onClick={() => copyText(finding.remediation ?? finding.evidence.file)}
        >
          {finding.remediation ? "Copy fix" : "Copy path"}
        </button>
        {desktopInvoke ? (
          <button
            className="btn"
            title={`Show ${finding.evidence.file} in the file manager`}
            onClick={() => open("reveal")}
          >
            {REVEAL_LABEL}
          </button>
        ) : null}
      </div>
    </>
  );
}
