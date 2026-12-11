import { useCallback, useMemo, useState } from "react";
import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { ProviderMark } from "../provider-mark";
import { AUTH_WORD, PROVIDER_AUTHS, authWord } from "../provider-auth";
import { reveal } from "../reveal";
import type { ModelProvider, ProviderAuth } from "../types";
import {
  FilterBar,
  providerKey,
  FilterChips,
  ViewProps,
  useRowKeys,
} from "../view-shared";

export type ProviderSortKey = "endpoint" | "name";
export type ProviderAuthFilter = "all" | ProviderAuth;

const AUTH_FILTERS: Array<{ id: ProviderAuthFilter; word: string }> = [
  { id: "all", word: "All auth" },
  ...PROVIDER_AUTHS.map((id) => ({ id, word: AUTH_WORD[id] })),
];

/// Whether a provider carries the filtered kind of auth in any of its
/// declarations. `all` is the unfiltered view.
export function providerMatchesAuth(provider: ModelProvider, filter: ProviderAuthFilter): boolean {
  if (filter === "all") return true;
  return (provider.declarations ?? []).some((decl) => decl.auth === filter);
}

/// Rows in the table's order. An endpoint-less provider sorts after every
/// known endpoint in either direction — unknown is not a small string —
/// and name ties break on the endpoint so the order stays stable.
export function sortProviders(
  providers: ModelProvider[],
  key: ProviderSortKey,
  dir: 1 | -1,
): ModelProvider[] {
  const copy = [...providers];
  copy.sort((a, b) => {
    if (key === "endpoint") {
      if (!a.endpoint && !b.endpoint) return a.name.localeCompare(b.name) * dir;
      if (!a.endpoint) return 1;
      if (!b.endpoint) return -1;
      return a.endpoint.localeCompare(b.endpoint) * dir;
    }
    return (
      a.name.localeCompare(b.name) * dir ||
      (a.endpoint ?? "").localeCompare(b.endpoint ?? "")
    );
  });
  return copy;
}

function authWords(provider: ModelProvider): string {
  const words: string[] = [];
  for (const decl of provider.declarations ?? []) {
    const word = authWord(decl.auth);
    if (!words.includes(word)) words.push(word);
  }
  return words.join(", ") || "Unknown";
}

function modelList(provider: ModelProvider): string[] {
  const models: string[] = [];
  for (const decl of provider.declarations ?? []) {
    for (const model of decl.models ?? []) {
      if (!models.includes(model)) models.push(model);
    }
  }
  return models;
}

/// Whether an agent's only declarations for this provider are auth-store
/// residuals (`configured === false`): the credential exists, but the
/// provider is not declared in that agent's config, so it is not usable
/// until configured. Such agents are dimmed in the row.
function isResidual(provider: ModelProvider, id: string): boolean {
  const decls = (provider.declarations ?? []).filter((d) => d.agent === id);
  return decls.length > 0 && decls.every((d) => d.configured === false);
}

/// Model providers, one row per provider. The normalised endpoint is the
/// row's identity: agents that spell the same endpoint differently in their
/// own files land on the one row, and the agents column says who they are.
export function ProvidersView({ snapshot, selection, onSelect, onNavigate }: ViewProps) {
  const [query, setQuery] = useState("");
  const [authFilter, setAuthFilter] = useState<ProviderAuthFilter>("all");
  const [sort, setSort] = useState<{ key: ProviderSortKey; dir: 1 | -1 }>({
    key: "endpoint",
    dir: 1,
  });
  const all = useMemo(() => snapshot.providers ?? [], [snapshot.providers]);
  // The name lookup is a memo too, so a change to the agent list is a real
  // dependency of the filter below rather than a closed-over value.
  const names = useMemo(
    () => new Map(snapshot.agents.map((agent) => [agent.id, agent.name])),
    [snapshot.agents],
  );
  const agentName = useCallback((id: string) => names.get(id) ?? id, [names]);

  const rows = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const filtered = all.filter(
      (provider) =>
        providerMatchesAuth(provider, authFilter) &&
        (!needle ||
          [
            provider.endpoint ?? "",
            provider.name,
            ...provider.agents.map(agentName),
            ...modelList(provider),
          ]
            .join(" ")
            .toLowerCase()
            .includes(needle)),
    );
    return sortProviders(filtered, sort.key, sort.dir);
  }, [all, query, authFilter, sort, agentName]);

  const selectedIndex = rows.findIndex(
    (provider) => selection?.kind === "provider" && selection.key === providerKey(provider),
  );
  useRowKeys(rows.length, selectedIndex, (index) =>
    onSelect({ kind: "provider", key: providerKey(rows[index]) }),
  );

  const narrowed = query.trim().length > 0 || authFilter !== "all";

  const header = (key: ProviderSortKey, label: string) => (
    <th
      scope="col"
      aria-sort={sort.key === key ? (sort.dir === 1 ? "ascending" : "descending") : "none"}
    >
      <button
        type="button"
        className="th-sort"
        onClick={() => setSort((s) => ({ key, dir: s.key === key ? (s.dir === 1 ? -1 : 1) : 1 }))}
      >
        {label}
        {sort.key === key ? (
          <span aria-hidden="true">{sort.dir === 1 ? " ↑" : " ↓"}</span>
        ) : null}
      </button>
    </th>
  );

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Model providers</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.counters.model_providers} identified by endpoint
        </span>
      </div>

      <FilterChips
        query={query}
        onQuery={setQuery}
        label="Filter model providers"
        placeholder="Filter by endpoint, agent or model"
      >
        <span className="micro" style={{ alignSelf: "center", color: "var(--ink-faint)" }}>
          auth
        </span>
        {AUTH_FILTERS.map((filter) => (
          <button
            key={filter.id}
            className={`chip ${authFilter === filter.id ? "on" : ""}`}
            onClick={() => setAuthFilter(filter.id)}
            aria-pressed={authFilter === filter.id}
          >
            {filter.word}
          </button>
        ))}
      </FilterChips>

      {narrowed ? (
        <FilterBar shown={rows.length} total={snapshot.counters.model_providers}>
          Filter
          {authFilter !== "all" ? (
            <>
              {" "}
              on <b>{authWord(authFilter)}</b>
            </>
          ) : null}
          {query.trim() ? (
            <>
              {" "}matching <b>“{query.trim()}”</b>
            </>
          ) : null}
        </FilterBar>
      ) : null}

      <div className="section" style={{ marginTop: "var(--space-5)" }}>
        {rows.length === 0 ? (
          <EmptyState title={narrowed ? "No provider matches this filter" : "No model providers configured"}>
            {narrowed
              ? "No configured provider matches that auth kind and search. Clear the filter to see them all."
              : "No agent on this machine declares a model provider in a file Agent Toolbox can query. Providers that live only in an agent's cloud account are not listed, because there is no local file to name."}
          </EmptyState>
        ) : (
          <div className="tablewrap">
            <table className="data">
              <thead>
                <tr>
                  {header("name", "Name")}
                  {header("endpoint", "Endpoint")}
                  <th scope="col">Agents</th>
                  <th scope="col">Auth</th>
                  <th scope="col">Models</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((provider) => {
                  const key = providerKey(provider);
                  const isSelected = selection?.kind === "provider" && selection.key === key;
                  const models = modelList(provider);
                  return (
                    <tr
                      key={key}
                      ref={isSelected ? reveal : undefined}
                      className={isSelected ? "selected" : undefined}
                      tabIndex={0}
                      aria-label={`${provider.name}, ${provider.endpoint ?? "no declared endpoint"}, configured in ${provider.agents.map(agentName).join(", ")}`}
                      onClick={() => onSelect({ kind: "provider", key })}
                      onKeyDown={(event) => {
                        // Keys pressed on a nested mark button stay with it.
                        if (event.target !== event.currentTarget) return;
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          onSelect({ kind: "provider", key });
                        }
                      }}
                    >
                      <td className="strong">
                        <span className="namecell">
                          <ProviderMark
                            endpoint={provider.endpoint}
                            name={provider.name}
                            size={14}
                          />
                          {provider.name}
                        </span>
                      </td>
                      <td className="mono">
                        {provider.endpoint ?? <span className="dim">—</span>}
                      </td>
                      <td>
                        <span className="namecell">
                          {[...provider.agents]
                            .sort((a, b) => {
                              const ra = isResidual(provider, a);
                              const rb = isResidual(provider, b);
                              if (ra !== rb) return ra ? 1 : -1;
                              return agentName(a).localeCompare(agentName(b));
                            })
                            .map((id) => {
                              const residual = isResidual(provider, id);
                              return (
                                <span
                                  key={id}
                                  className={`provideragent${residual ? " residual" : ""}`}
                                >
                                  <button
                                    type="button"
                                    className="agent-head"
                                    title={
                                      residual
                                        ? `Open ${agentName(id)} · auth store only, not configured`
                                        : `Open ${agentName(id)}`
                                    }
                                    aria-label={`Open ${agentName(id)}`}
                                    onClick={(event) => {
                                      event.stopPropagation();
                                      onSelect({ kind: "agent", id });
                                      onNavigate("agents");
                                    }}
                                  >
                                    <AgentMark id={id} size={14} />
                                  </button>
                                  <span>{agentName(id)}</span>
                                </span>
                              );
                            })}
                        </span>
                      </td>
                      <td>{authWords(provider)}</td>
                      <td>
                        {models.length === 0 ? (
                          <span className="dim">—</span>
                        ) : (
                          <span className="mono" title={models.join("\n")}>
                            {models.slice(0, 3).join(", ")}
                            {models.length > 3 ? ` +${models.length - 3}` : ""}
                          </span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
