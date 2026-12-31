import type { Counters, InstallState, Skill } from "./types";

type Tone = "ok" | "attention" | "broken" | "disabled" | "builtin" | "faint";

export function Lamp({ tone, glyph, children }: { tone: Tone; glyph: string; children: React.ReactNode }) {
  return (
    <span className={`lamp ${tone}`}>
      <span className="dot" aria-hidden="true">
        {glyph}
      </span>
      {children}
    </span>
  );
}

export function Stamp({ state }: { state: InstallState }) {
  const word = state === "config_only" ? "Config only" : state === "installed" ? "Installed" : "Not found";
  return <span className={`stamp ${state}`}>{word}</span>;
}

export function StateStrip({
  counters,
  states,
}: {
  counters: Counters;
  states: Record<InstallState, number>;
}) {
  // The rail's Agents badge counts what this machine has: installed plus
  // config-only. The strip explains the installed number against that same
  // present inventory, so the two cannot disagree; a CLI/desktop split adds
  // surfaces together and says nothing about the remainder.
  const present = counters.agents_installed + states.config_only;
  const items = [
    {
      label: "Agents",
      value: String(counters.agents_installed),
      note: `of ${present} present agents · ${states.config_only} config only`,
      className: "",
    },
    {
      label: "MCP servers",
      value: String(counters.mcp_servers),
      note: `${counters.mcp_declarations} declarations across agents`,
      className: "",
    },
    { label: "Skills", value: String(counters.skills), note: "distinct names", className: "" },
    {
      label: "Findings",
      value: String(counters.findings),
      note: `${counters.broken} broken · ${counters.credentials} credentials · ${counters.attention} attention${counters.ignored ? ` · ${counters.ignored} ignored` : ""}`,
      className:
        counters.broken + counters.credentials > 0
          ? "broken"
          : counters.attention > 0
            ? "attention"
            : "",
    },
  ];
  return (
    <div className="state-strip">
      {items.map((item) => (
        <div className="counter" key={item.label}>
          <span className="micro">{item.label}</span>
          <span className={`num ${item.className}`}>{item.value}</span>
          <span className="micro faint">
            {item.note}
          </span>
        </div>
      ))}
    </div>
  );
}

/// The state word for a skill, shared by the table row and the inspector so the
/// two cannot disagree. An invalid copy wins: without a description the skill
/// cannot load, so a drift or duplicate verdict is beside the point. A name
/// that disagrees with its directory still loads, and leaves the state alone.
export function SkillStateLamp({ skill }: { skill: Skill }) {
  if (skill.copies.some((copy) => !copy.valid)) {
    return (
      <Lamp tone="broken" glyph="✕">
        Broken
      </Lamp>
    );
  }
  if (skill.state === "drift") {
    return (
      <Lamp tone="attention" glyph="⚠">
        Drift
      </Lamp>
    );
  }
  if (skill.state === "duplicate") {
    return (
      <Lamp tone="attention" glyph="◐">
        Duplicate
      </Lamp>
    );
  }
  return (
    <Lamp tone="ok" glyph="●">
      {skill.state === "shared" ? "Shared" : "Single"}
    </Lamp>
  );
}
