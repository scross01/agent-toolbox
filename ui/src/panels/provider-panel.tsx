import { useState } from "react";
import { AgentMark } from "../agent-mark";
import { CopyPath, Dash, MonoBlock } from "../mono";
import { AUTH_DETAIL } from "../provider-auth";
import type { ModelProvider, Selection, Snapshot, View } from "../types";
import { agentName as agentNameIn } from "../view-shared";
import { REVEAL_LABEL, desktopInvoke, openOnDisk } from "./desktop";

/// One provider as a whole: every agent's own declaration behind it, each
/// with its file and the snippet the core read there. Credentials arrive
/// redacted or not at all — the panel renders only what the core sent.
export function ProviderPanel({
  snapshot,
  provider,
  onSelect,
  onNavigate,
}: {
  snapshot: Snapshot;
  provider: ModelProvider;
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View) => void;
}) {
  const [openError, setOpenError] = useState<string | null>(null);
  const agentName = (id: string) => agentNameIn(snapshot.agents, id);
  const open = (path: string) => {
    setOpenError(null);
    openOnDisk("reveal", path).catch((error) => {
      setOpenError(error instanceof Error ? error.message : String(error));
    });
  };

  return (
    <>
      <div className="field">
        <span className="micro">Endpoint</span>
        <span className="value mono" style={{ wordBreak: "break-all" }}>
          {provider.endpoint ?? <Dash />}
        </span>
        {!provider.endpoint ? (
          <span className="dim">
            No endpoint is declared for this provider; it groups under its name.
          </span>
        ) : null}
      </div>

      {(provider.declarations ?? []).map((decl, index) => (
        <div key={`${decl.agent}-${decl.source.file}-${index}`} className="provider-decl">
          <div className="chiprow">
            <button
              type="button"
              className="agent-head"
              title={`Open ${agentName(decl.agent)}`}
              aria-label={`Open ${agentName(decl.agent)}`}
              onClick={() => {
                onSelect({ kind: "agent", id: decl.agent });
                onNavigate("agents");
              }}
            >
              <AgentMark id={decl.agent} size={16} title={agentName(decl.agent)} />
            </button>
            <span className="value plain" style={{ fontWeight: 600 }}>
              {agentName(decl.agent)}
            </span>
            {/* The panel already titles with the provider's name; only a
                declaration that names it differently adds information. */}
            {decl.name !== provider.name ? (
              <span className="micro">{decl.name}</span>
            ) : null}
            {decl.active && decl.configured !== false ? (
              <span className="stamp installed">Default</span>
            ) : null}
            {decl.enabled === false ? (
              <span className="stamp off" title="Turned off in the app">
                Off
              </span>
            ) : null}
            {decl.configured === false ? (
              <span className="stamp off" title="In the auth store but not declared in this provider's config">
                Not configured
              </span>
            ) : null}
          </div>

          <div className="field">
            <span className="micro">Source</span>
            <span className="pathrow">
              <span className="value" style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}>
                {decl.source.file}
                {decl.source.line ? `:${decl.source.line}` : ""}
              </span>
              <CopyPath
                text={`${decl.source.file}${decl.source.line ? `:${decl.source.line}` : ""}`}
                label="source path"
              />
            </span>
          </div>

          <div className="field">
            <span className="micro">Auth</span>
            <span className="value">
              {decl.from_database && decl.auth === "api_key"
                ? "API key in database"
                : AUTH_DETAIL[decl.auth]}
              {decl.auth_ref ? (
                <>
                  {" "}
                  · <span className="mono">{decl.auth_ref}</span>
                </>
              ) : null}
              {decl.redacted && decl.redacted.length > 0 ? (
                <>
                  {" "}
                  ·{" "}
                  <span className="mono" title="Credential fields redacted from the snippet">
                    {decl.redacted.join(", ")}
                  </span>
                </>
              ) : null}
            </span>
          </div>

          <div className="field">
            <span className="micro">
              {decl.source.line
                ? "Native snippet · values redacted"
                : "Normalised form · values redacted"}
            </span>
            <MonoBlock text={decl.snippet} lines={decl.source.line ?? undefined} />
          </div>

          {desktopInvoke ? (
            <div className="actions">
              <button
                className="btn"
                title={`Show ${decl.source.file} in the file manager`}
                onClick={() => open(decl.source.path ?? decl.source.file)}
              >
                {REVEAL_LABEL}
              </button>
            </div>
          ) : null}
        </div>
      ))}

      {openError ? (
        <p
          role="alert"
          className="mono"
          style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}
        >
          {openError}
        </p>
      ) : null}
    </>
  );
}
