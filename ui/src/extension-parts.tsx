import { groupByPath, PathRow } from "./mono";
import type { Hook, Plugin } from "./types";

/// Rows grouped by the file that declared them. Agents differ: some keep
/// every plugin in one settings file, others spread them across several, so
/// the same layout gives one heading for the first and one per file for the
/// second.
const byFile = <T extends { source: { file: string } }>(entries: T[]) =>
  groupByPath(entries, (entry) => entry.source.file);

/// The agent panel's plugin rows. The file is the group's heading, so it is
/// read and copied once instead of under every entry. Read-only: there is no
/// toggle or delete here, and no reveal control for a redacted value.
export function PluginList({ entries }: { entries: Plugin[] }) {
  return (
    <>
      {byFile(entries).map(([file, rows]) => (
        <div className="extgroup" key={file}>
          <PathRow path={file} label="config file" />
          {rows.map((plugin) => (
            <span
              className="inspectrow"
              key={`${plugin.agent}:${plugin.name}:${plugin.marketplace ?? ""}`}
            >
              <span className="inspecttop">
                <span className="listname">{plugin.name}</span>
                {plugin.marketplace ? (
                  <span className="micro dim">{plugin.marketplace}</span>
                ) : null}
                {plugin.enabled === false ? <span className="stamp off">Off</span> : null}
              </span>
            </span>
          ))}
        </div>
      ))}
    </>
  );
}

/// The agent panel's hook rows. Presence only: the core does not extract the
/// command or matcher, so there is nothing here to render or reveal. Grouped
/// by file for the same reason as plugins.
export function HookList({ entries }: { entries: Hook[] }) {
  return (
    <>
      {byFile(entries).map(([file, rows]) => (
        <div className="extgroup" key={file}>
          <PathRow path={file} label="config file" />
          {rows.map((hook) => (
            <span
              className="inspectrow"
              key={`${hook.agent}:${hook.event}:${hook.enabled ?? ""}`}
            >
              <span className="inspecttop">
                <span className="listname">{hook.event}</span>
                {hook.enabled === false ? <span className="stamp off">Off</span> : null}
              </span>
            </span>
          ))}
        </div>
      ))}
    </>
  );
}
