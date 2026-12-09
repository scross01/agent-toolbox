import type { Counters, InstallState, Skill } from "./types";

type Tone = "ok" | "attention" | "broken" | "faint";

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

const STATE_COPY: Record<InstallState, { tone: Tone; glyph: string; word: string }> = {
  installed: { tone: "ok", glyph: "●", word: "Installed" },
  config_only: { tone: "attention", glyph: "◐", word: "Config only" },
  not_found: { tone: "faint", glyph: "○", word: "Not found" },
};

export function StateLamp({ state }: { state: InstallState }) {
  const copy = STATE_COPY[state] ?? STATE_COPY.not_found;
  return (
    <Lamp tone={copy.tone} glyph={copy.glyph}>
      {copy.word}
    </Lamp>
  );
}

export function Stamp({ state }: { state: InstallState }) {
  const word = state === "config_only" ? "Config only" : state === "installed" ? "Installed" : "Not found";
  return <span className={`stamp ${state}`}>{word}</span>;
}

export function StateStrip({ counters }: { counters: Counters }) {
  const items = [
    {
      label: "Agents",
      value: String(counters.agents_installed),
      note: `of ${counters.agents} scanned agents · ${counters.agents_cli} CLI · ${counters.agents_desktop} desktop`,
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
      note: `${counters.blockers} blocker · ${counters.attention} attention`,
      className: counters.blockers > 0 ? "broken" : counters.attention > 0 ? "attention" : "",
    },
  ];
  return (
    <div className="state-strip">
      {items.map((item) => (
        <div className="counter" key={item.label}>
          <span className="micro">{item.label}</span>
          <span className={`num ${item.className}`}>{item.value}</span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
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
  if ((skill.copies ?? []).some((copy) => !copy.valid)) {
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
