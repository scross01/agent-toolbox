import { useState } from "react";
import { AgentMark } from "../agent-mark";
import { SEVERITY_GLYPH, SEVERITY_WORD } from "../format";
import { CATEGORY_WORD, selectionForTarget, targetKey } from "../findings-parts";
import { isCommand } from "../findings-filter";
import { agentName } from "../view-shared";
import { Lamp } from "../lamps";
import { CopyPath, MonoBlock, copyText } from "../mono";
import type { Finding, Selection, Severity, Snapshot, View } from "../types";
import { REVEAL_LABEL, desktopInvoke, openOnDisk } from "./desktop";

/// One generic sentence per rank. The finding's detail names the specific
/// problem; this only explains what the rank means.
const RANK_LINE: Record<Severity, string> = {
  blocker: "not trustworthy until this is resolved",
  attention: "inconsistent or changed; worth a look",
  note: "informational, no action implied",
};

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
  const [openError, setOpenError] = useState<string | null>(null);
  const open = (action: "reveal" | "edit", path: string) => {
    openOnDisk(action, path).catch((error) =>
      setOpenError(error instanceof Error ? error.message : String(error)),
    );
  };
  const target = finding.target;
  const alsoIn = finding.also_in.map((category) => CATEGORY_WORD[category]).join(", ");
  const related = snapshot.findings
    .filter((other) => other.id !== finding.id)
    .filter(
      (other) =>
        other.evidence.file === finding.evidence.file ||
        (targetKey(finding.target) !== "" &&
          targetKey(other.target) === targetKey(finding.target)),
    )
    .slice(0, 3);

  const openAction = () => {
    if (!target) return null;
    const selection = selectionForTarget(snapshot.skills, target);
    switch (target.kind) {
      case "mcp_server":
        return (
          <button
            type="button"
            className="btn"
            onClick={() => {
              onSelect({
                kind: "server",
                agent: target.agent,
                name: target.name,
                file: target.file,
              });
              onNavigate("mcp");
            }}
          >
            Open server
          </button>
        );
      case "mcp_server_overview":
        return (
          <button
            type="button"
            className="btn"
            onClick={() => {
              onSelect({ kind: "server_overview", name: target.name });
              onNavigate("mcp");
            }}
          >
            Open server overview
          </button>
        );
      case "skill":
      case "skill_copy":
        return selection?.kind === "skill" ? (
          <button
            type="button"
            className="btn"
            onClick={() => {
              onSelect(selection);
              onNavigate("skills");
            }}
          >
            Open skill
          </button>
        ) : null;
      case "agent":
        return (
          <button
            type="button"
            className="btn"
            onClick={() => {
              onSelect({ kind: "agent", id: target.id });
              onNavigate("agents");
            }}
          >
            Open agent
          </button>
        );
      case "app_database":
        return (
          <div className="field">
            <span className="micro" style={{ color: "var(--lamp-attention)" }}>
              app database
            </span>
            <span className="value plain">
              Change this inside {target.app} — its settings live in the app's own database,
              so Agent Toolbox cannot rewrite them.
            </span>
            <span className="pathrow">
              <span className="value" style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}>
                {target.path}
              </span>
              <CopyPath text={target.path} label="database path" />
            </span>
          </div>
        );
      case "file":
        return (
          <div className="field">
            <span className="micro">File</span>
            <span className="pathrow">
              <span className="value" style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}>
                {target.path}
              </span>
              <CopyPath text={target.path} label="file path" />
              {desktopInvoke ? (
                <button
                  type="button"
                  className="btn"
                  title={`Show ${target.path} in the file manager`}
                  onClick={() => open("reveal", target.path)}
                >
                  {REVEAL_LABEL}
                </button>
              ) : null}
            </span>
          </div>
        );
    }
  };

  return (
    <>
      <Lamp
        tone={finding.severity === "blocker" ? "broken" : finding.severity === "attention" ? "attention" : "faint"}
        glyph={SEVERITY_GLYPH[finding.severity]}
      >
        {SEVERITY_WORD[finding.severity]}
      </Lamp>
      <p style={{ margin: 0, color: "var(--ink-muted)", fontSize: "var(--font-body)", lineHeight: "19px" }}>
        {RANK_LINE[finding.severity]}.
      </p>
      <div className="field">
        <span className="micro">Category</span>
        <span className="value">
          {CATEGORY_WORD[finding.category]}
          {alsoIn ? ` · also in ${alsoIn}` : ""}
        </span>
      </div>
      <div className="field">
        <span className="micro">What happened</span>
        <span className="value plain">{finding.detail}</span>
      </div>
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
          {desktopInvoke ? (
            <button
              type="button"
              className="btn"
              title={`Show ${finding.evidence.file} in the file manager`}
              onClick={() => open("reveal", finding.evidence.path ?? finding.evidence.file)}
            >
              {REVEAL_LABEL}
            </button>
          ) : null}
        </span>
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
      {target ? (
        <div className="field">
          <span className="micro">What you can do</span>
          {
            openAction() ?? (
              // No action exists for this target; name its path rather than
              // render a disabled button as a promise.
              <span className="pathrow">
                <span
                  className="value"
                  style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}
                >
                  {"path" in target ? target.path : finding.evidence.file}
                </span>
                <CopyPath
                  text={"path" in target ? target.path : finding.evidence.file}
                  label="target path"
                />
              </span>
            )
          }
        </div>
      ) : null}
      {finding.remediation ? (
        <div className="field">
          <span className="micro">Remediation</span>
          {isCommand(finding.remediation) ? (
            <MonoBlock text={finding.remediation} />
          ) : (
            <span className="pathrow">
              <span className="value plain" style={{ flex: 1, minWidth: 0 }}>
                {finding.remediation}
              </span>
              <button
                type="button"
                className="btn"
                onClick={() => copyText(finding.remediation ?? "")}
              >
                Copy
              </button>
            </span>
          )}
        </div>
      ) : null}
      {related.length ? (
        <div className="field">
          <span className="micro">Related</span>
          <div className="finding-related-list">
            {related.map((other) => (
              <button
                type="button"
                className="finding-related"
                key={other.id}
                onClick={() => onSelect({ kind: "finding", id: other.id })}
              >
                <span>{other.title}</span>
                <span className="path">{other.evidence.file}</span>
              </button>
            ))}
          </div>
        </div>
      ) : null}
      {openError ? (
        <p role="alert" className="mono" style={{ color: "var(--lamp-broken)" }}>
          {openError}
        </p>
      ) : null}
    </>
  );
}
