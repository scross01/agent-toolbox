import { useEffect, useMemo, useRef, useState } from "react";
import { NAV } from "./destinations";
import { useFocusTrap } from "./focus";
import type { Selection, Snapshot, View } from "./types";
import { providerKey } from "./view-shared";

interface PaletteEntry {
  id: string;
  label: string;
  kind: string;
  run: () => void;
}

export function CommandPalette({
  snapshot,
  onClose,
  onNavigate,
  onSelect,
  onRescan,
}: {
  snapshot: Snapshot;
  onClose: () => void;
  onNavigate: (view: View) => void;
  onSelect: (selection: Selection) => void;
  onRescan: () => void;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const { ref, trap } = useFocusTrap<HTMLDivElement>();
  const listId = "palette-results";

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const entries = useMemo<PaletteEntry[]>(() => {
    // The same destinations the rail shows, in the same order. Overview is not
    // one of them (it is the landing canvas), so the palette names it first,
    // where the rail masthead would take a reader back to it.
    const list: PaletteEntry[] = [
      {
        id: "view-overview",
        label: "Overview",
        kind: "Destination",
        run: () => onNavigate("overview"),
      },
      ...NAV.map(({ view, label }) => ({
        id: `view-${view}`,
        label,
        kind: "Destination",
        run: () => onNavigate(view),
      })),
    ];
    for (const agent of snapshot.agents.filter((a) => a.state !== "not_found")) {
      list.push({
        id: `agent-${agent.id}`,
        label: agent.name,
        kind: "Agent",
        run: () => {
          onNavigate("agents");
          onSelect({ kind: "agent", id: agent.id });
        },
      });
    }
    const seen = new Set<string>();
    for (const server of snapshot.mcp) {
      if (seen.has(server.name)) continue;
      seen.add(server.name);
      list.push({
        id: `server-${server.name}`,
        label: server.name,
        kind: "MCP server",
        run: () => {
          onNavigate("mcp");
          onSelect({
            kind: "server",
            name: server.name,
            agent: server.agent,
            file: server.source.file,
          });
        },
      });
    }
    for (const provider of snapshot.providers ?? []) {
      const key = providerKey(provider);
      list.push({
        id: `provider-${key}`,
        label: provider.endpoint ?? provider.name,
        kind: "Model provider",
        run: () => {
          onNavigate("providers");
          onSelect({ kind: "provider", key });
        },
      });
    }
    for (const skill of snapshot.skills) {
      list.push({
        id: `skill-${skill.name}`,
        label: skill.name,
        kind: "Skill",
        run: () => {
          onNavigate("skills");
          onSelect({ kind: "skill", name: skill.name });
        },
      });
    }
    list.push({ id: "action-rescan", label: "Rescan", kind: "Action", run: onRescan });
    return list;
  }, [snapshot, onNavigate, onSelect, onRescan]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return entries.slice(0, 40);
    return entries
      .filter((entry) => entry.label.toLowerCase().includes(q) || entry.kind.toLowerCase().includes(q))
      .slice(0, 40);
  }, [entries, query]);

  const groups = useMemo(() => {
    const map = new Map<string, PaletteEntry[]>();
    for (const entry of filtered) {
      if (!map.has(entry.kind)) map.set(entry.kind, []);
      map.get(entry.kind)!.push(entry);
    }
    return Array.from(map.entries());
  }, [filtered]);

  const flat = groups.flatMap(([, items]) => items);

  const commit = (entry: PaletteEntry | undefined) => {
    if (!entry) return;
    entry.run();
    onClose();
  };

  return (
    <div className="scrim" onMouseDown={onClose}>
      <div
        className="palette"
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        onMouseDown={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          trap(event);
          if (event.key === "Escape") onClose();
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setActive((index) => Math.min(flat.length - 1, index + 1));
          }
          if (event.key === "ArrowUp") {
            event.preventDefault();
            setActive((index) => Math.max(0, index - 1));
          }
          if (event.key === "Enter") {
            event.preventDefault();
            commit(flat[active]);
          }
        }}
      >
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
          placeholder="Search agents, MCP servers, skills, actions…"
          aria-label="Search"
          role="combobox"
          aria-expanded="true"
          aria-autocomplete="list"
          aria-controls={listId}
          aria-activedescendant={flat[active] ? `palette-option-${active}` : undefined}
        />
        <div className="palette-results" id={listId} role="listbox" aria-label="Results">
          {groups.length === 0 ? (
            <div className="palette-group dim">No match for “{query}”.</div>
          ) : (
            groups.map(([kind, items]) => (
              <div key={kind} role="group" aria-label={kind}>
                <div className="palette-group" aria-hidden="true">
                  <span className="micro">{kind}</span>
                </div>
                {items.map((entry) => {
                  const index = flat.indexOf(entry);
                  return (
                    <div
                      key={entry.id}
                      id={`palette-option-${index}`}
                      role="option"
                      aria-selected={index === active}
                      tabIndex={-1}
                      className={`palette-item ${index === active ? "active" : ""}`}
                      onMouseEnter={() => setActive(index)}
                      // Keep the caret in the input so typing continues.
                      onMouseDown={(event) => event.preventDefault()}
                      onClick={() => commit(entry)}
                    >
                      {entry.label}
                      <span className="kind">{entry.kind}</span>
                    </div>
                  );
                })}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
