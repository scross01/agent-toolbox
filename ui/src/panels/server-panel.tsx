import { useState } from "react";
import { AgentMark } from "../agent-mark";
import { TRANSPORT_WORD } from "../format";
import { Lamp } from "../lamps";
import { CopyPath, MonoBlock } from "../mono";
import type { McpServer } from "../types";
import { REVEAL_LABEL, desktopInvoke, openOnDisk } from "./desktop";

/// One agent's declaration of one server, with the file or database it came
/// from and the actions that apply to that exact target.
export function ServerPanel({
  server,
  owner,
  onToggle,
  onDelete,
}: {
  server: McpServer;
  owner: string;
  onToggle: (server: McpServer, enabled: boolean) => void;
  onDelete: (server: McpServer) => void;
}) {
  const [openError, setOpenError] = useState<string | null>(null);
  const open = (command: "reveal" | "edit") => {
    setOpenError(null);
    const path = server.source.path ?? server.source.file;
    openOnDisk(command, path).catch((error) => {
      setOpenError(error instanceof Error ? error.message : String(error));
    });
  };
  return (
    <>
      <div className="chiprow">
        <AgentMark id={server.agent} size={16} title={owner} />
        <span className="value plain" style={{ fontWeight: 600 }}>
          {owner}
        </span>
        <Lamp
          tone={server.enabled ? "ok" : "attention"}
          glyph={server.enabled ? "●" : "◐"}
        >
          {server.enabled ? "Wired" : "Disabled"}
        </Lamp>
        <span className="micro">{TRANSPORT_WORD[server.transport]}</span>
      </div>
      <div className="field">
        <span className="micro">Source</span>
        <span className="pathrow">
          <span className="value" style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}>
            {server.source.file}
            {server.source.line ? `:${server.source.line}` : ""}
          </span>
          <CopyPath
            text={`${server.source.file}${server.source.line ? `:${server.source.line}` : ""}`}
            label="source path"
          />
        </span>
      </div>
      {server.command ? (
        <div className="field">
          <span className="micro">Command</span>
          <span className="value">
            {server.command} {(server.args ?? []).join(" ")}
          </span>
        </div>
      ) : null}
      {server.url ? (
        <div className="field">
          <span className="micro">Endpoint</span>
          <span className="value">{server.url}</span>
        </div>
      ) : null}
      {Object.keys(server.env ?? {}).length ? (
        <div className="field">
          <span className="micro">Environment</span>
          {Object.entries(server.env ?? {}).map(([key, value]) => (
            <span className="value" key={key}>
              {key}=
              {value === "⟨redacted⟩" ? <span className="redaction">redacted value</span> : value}
            </span>
          ))}
        </div>
      ) : null}
      {Object.keys(server.headers ?? {}).length ? (
        <div className="field">
          <span className="micro">Headers</span>
          {Object.entries(server.headers ?? {}).map(([key, value]) => (
            <span className="value" key={key}>
              {key}:{" "}
              {value === "⟨redacted⟩" ? (
                <span className="redaction" aria-label="redacted value">
                  ⟨redacted⟩
                </span>
              ) : (
                value
              )}
            </span>
          ))}
        </div>
      ) : null}
      {/* The core read this text from the file and redacted it; the panel
          does not rebuild a declaration from the fields above. */}
      <div className="field">
        <span className="micro">
          {server.source.line
            ? "Native snippet · values redacted"
            : "Normalised form · values redacted"}
        </span>
        <MonoBlock text={server.snippet} />
      </div>
      <div className="actions">
        {desktopInvoke ? (
          <>
            <button
              className="btn"
              title={`Show ${server.source.file} in the file manager`}
              onClick={() => open("reveal")}
            >
              {REVEAL_LABEL}
            </button>
            {/* A database row has no file to edit: the row itself says
                to change it inside the app. */}
            {server.read_only || server.managed ? null : (
              <button
                className="btn"
                title={`Open ${server.source.file}`}
                onClick={() => open("edit")}
              >
                Edit in file
              </button>
            )}
          </>
        ) : null}
        {openError ? (
          <span className="value" role="alert" style={{ color: "var(--lamp-attention)" }}>
            {openError}
          </span>
        ) : null}
        {server.managed ? (
          <span className="value plain" style={{ color: "var(--ink-muted)" }}>
            {owner} runs this server as a bundle. Enable or disable it inside the app; the
            file only records what the app installed.
          </span>
        ) : server.read_only ? (
          <span className="value plain" style={{ color: "var(--ink-muted)" }}>
            {owner} keeps this server in its own database. Enable or disable it inside the
            app — there is no config file for Agent Toolbox to edit.
          </span>
        ) : !server.writable ? (
          <span className="value plain" style={{ color: "var(--ink-muted)" }}>
            {server.shared
              ? `${owner} declares this server; Agent Toolbox edits it in that agent's own file.`
              : `${server.source.file} is a file Agent Toolbox reads but cannot edit. Change it in the file.`}
          </span>
        ) : (
          <>
            <button className="btn" onClick={() => onToggle(server, !server.enabled)}>
              {server.enabled ? "Disable…" : "Enable…"}
            </button>
            <button className="btn danger" onClick={() => onDelete(server)}>
              Delete…
            </button>
          </>
        )}
      </div>
    </>
  );
}
