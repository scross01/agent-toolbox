import { shortPath } from "./format";
import type { Hook, Plugin } from "./types";

/// The agent panel's plugin rows. Read-only: there is no toggle or delete here,
/// and no reveal control for a redacted value.
export function PluginList({ entries }: { entries: Plugin[] }) {
  return (
    <>
      {entries.map((plugin) => (
        <span
          className="inspectrow"
          key={`${plugin.agent}:${plugin.name}:${plugin.source.file}`}
        >
          <span className="inspecttop">
            <span className="listname">{plugin.name}</span>
            {plugin.marketplace ? (
              <span className="micro dim">{plugin.marketplace}</span>
            ) : null}
            {plugin.enabled === false ? <span className="stamp off">Off</span> : null}
          </span>
          <span className="inspectpath" title={plugin.source.file}>
            {shortPath(plugin.source.file, "file")}
          </span>
        </span>
      ))}
    </>
  );
}

/// The agent panel's hook rows. The command is the core's already-redacted
/// text; this renders it verbatim and never rebuilds it from fields.
export function HookList({ entries }: { entries: Hook[] }) {
  return (
    <>
      {entries.map((hook) => (
        <span
          className="inspectrow"
          key={`${hook.agent}:${hook.event}:${hook.source.file}:${hook.command ?? ""}`}
        >
          <span className="inspecttop">
            <span className="listname">{hook.event}</span>
            {hook.matcher ? <span className="micro dim">{hook.matcher}</span> : null}
            <span className="micro dim">{hook.kind}</span>
            {hook.enabled === false ? <span className="stamp off">Off</span> : null}
          </span>
          {hook.command ? (
            <span className="inspectpath mono" title={hook.command}>
              {hook.command}
            </span>
          ) : null}
          <span className="inspectpath" title={hook.source.file}>
            {shortPath(hook.source.file, "file")}
          </span>
        </span>
      ))}
    </>
  );
}
