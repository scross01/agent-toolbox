import { createElement, memo } from "react";
import { BRAND_PATHS, BRAND_SHAPES, MARK_TRANSFORM } from "./agent-marks";

/// Only marks that belong to the product itself. "amp", "pi" and "hermes" exist
/// in Simple Icons as an amplifier, a maths symbol and a fashion house, so
/// those agents get a generated mark instead of a borrowed or wrong logo.
/// The 2026 audit added the remaining agents from the same sets, from vendor
/// favicon glyphs (Hanzo, JCode), and — where neither exists — marks authored
/// from each product's branding (see `agent-marks.ts`). Rovo Dev and Nod wear
/// their parent brands, Atlassian; Nod carries its own mark; DeepSeek
/// Harness wears DeepSeek.
export const BRAND_FOR_AGENT: Record<string, string> = {
  claude: "claude",
  codex: "codex",
  codebuff: "codebuff",
  freebuff: "codebuff",
  "freebuff-cli": "codebuff",
  "augure-cli": "augure",
  "augure-desktop": "augure",
  crush: "crush",
  aider: "aider",
  iflow: "iflow",
  omp: "omp",
  chatgpt: "openai",
  copilot: "copilot",
  cursor: "cursor",
  zed: "zedindustries",
  // Windsurf was renamed Devin Desktop; the stable row wears the Devin mark.
  windsurf: "devin",
  cline: "cline",
  roocode: "roocode",
  kiro: "kiro",
  amp: "amp",
  goose: "goose",
  openhands: "openhands",
  opencode: "opencode",
  vibe: "mistral",
  kimi: "kimi",
  qwen: "qwen",
  trae: "trae",
  zencoder: "zencoder",
  poolside: "poolside",
  cherry: "cherrystudio",
  kilo: "kilocode",
  unsloth: "unsloth",
  antigravity: "antigravity",
  "antigravity-cli": "antigravity",
  gemini: "geminicli",
  pi: "pi",
  ollama: "ollama",
  qoder: "qoder",
  commandcode: "commandcode",
  codebuddy: "codebuddy",
  mimocode: "xiaomimimo",
  hermes: "hermesagent",
  zcode: "zai",
  junie: "junie",
  warp: "warp",
  muse: "meta",
  vscode: "vscode",
  grok: "grok",
  minimax: "minimax",
  devin: "devin",
  rovodev: "atlassian",
  openclaw: "openclaw",
  gptme: "gptme",
  zot: "zot",
  continue: "continue",
  augment: "augment",
  factory: "factory",
  forge: "forge",
  nanocoder: "nanocoder",
  jan: "jan",
  openworker: "openworker",
  nod: "nod",
  jcode: "jcode",
  smallcode: "smallcode",
  hanzo: "hanzo",
  "deepseek-harness": "deepseek",
  tabnine: "tabnine",
  "aider-desk": "aiderdesk",
  openinterpreter: "openinterpreter",
  raycast: "raycast",
  cody: "sourcegraph",
  t3code: "t3code",
  paseo: "paseo",
  freemilk: "freemilk",
  zero: "zero",
  lmstudio: "lmstudio",
  bionic: "bionic",
  codenomad: "codenomad",
  openchamber: "openchamber",
  intent: "intent",
};

function hash(text: string): number {
  let value = 0x811c9dc5;
  for (let i = 0; i < text.length; i += 1) {
    value ^= text.charCodeAt(i);
    value = Math.imul(value, 0x01000193) >>> 0;
  }
  return value;
}

/// A 5x5 mirrored grid seeded by the agent id: distinct per agent, no letters,
/// and it reads as one family with the real brand marks at 14px. The viewBox is
/// the grid's inked rows and columns, so a seed that inks two rows does not draw
/// at two fifths of the size of one that inks five.
function GeneratedMark({ id, size }: { id: string; size: number }) {
  let seed = hash(id) || 1;
  const cells: React.ReactElement[] = [];
  // Start at the whole grid and shrink to the ink, so even an empty seed keeps
  // a valid viewBox.
  let top = 0;
  let left = 0;
  let bottom = 4;
  let right = 4;
  const ink = (row: number, col: number) => {
    cells.push(<rect key={`${row}-${col}`} x={col} y={row} width={1} height={1} />);
    top = Math.min(top, row);
    left = Math.min(left, col);
    bottom = Math.max(bottom, row);
    right = Math.max(right, col);
  };
  for (let row = 0; row < 5; row += 1) {
    for (let col = 0; col < 3; col += 1) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      if ((seed >>> 29) & 1) {
        ink(row, col);
        if (col !== 2) ink(row, 4 - col);
      }
    }
  }
  return (
    <svg
      viewBox={`${left} ${top} ${right - left + 1} ${bottom - top + 1}`}
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
    >
      {cells}
    </svg>
  );
}

/// One mark in a square box: the source's shapes or paths where it has them,
/// else the generated grid. Marks that sit inside the 24 box take their fit
/// from `MARK_TRANSFORM`, applied here to the group that holds the glyph.
export function MarkSvg({ mark, id, size }: { mark: string; id: string; size: number }) {
  const shapes = BRAND_SHAPES[mark];
  const paths = BRAND_PATHS[mark];
  // One element per path, as the source draws it: logos such as Cherry Studio's
  // are several paths, and keeping only the first leaves a fragment of the mark.
  // Some marks are rects, or paths that only land in the box through a
  // transform, so those are drawn as the source shapes instead of path data.
  const glyph = shapes?.length
    ? shapes.map((shape, index) => createElement(shape.tag, { key: index, ...shape.attrs }))
    : paths?.map((d, index) => <path key={index} d={d} />);
  if (!glyph?.length) return <GeneratedMark id={id} size={size} />;
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
    >
      <g transform={MARK_TRANSFORM[mark]}>{glyph}</g>
    </svg>
  );
}

function AgentMarkInner({
  id,
  size = 14,
  title,
}: {
  id: string;
  size?: number;
  title?: string;
}) {
  return (
    <span className="agentmark" title={title} aria-label={title} role={title ? "img" : undefined}>
      <MarkSvg mark={BRAND_FOR_AGENT[id] ?? ""} id={id} size={size} />
    </span>
  );
}

/// A mark in the built-in tint: the skill ships inside the agent's own
/// installation rather than having been installed by the reader. `off` is the
/// vendor's own setting switching that skill off, which mutes the tint instead
/// of removing the mark — the skill still ships.
///
/// The tint is a class, not a colour prop, so the palette stays in the
/// stylesheet with every other lamp.
function BuiltInAgentMarkInner({
  id,
  size = 11,
  off = false,
}: {
  id: string;
  size?: number;
  off?: boolean;
}) {
  return (
    <span className={`agentmark builtin${off ? " off" : ""}`}>
      <MarkSvg mark={BRAND_FOR_AGENT[id] ?? ""} id={id} size={size} />
    </span>
  );
}

/// An agent carrying one skill both ways, drawn as one wider mark: the built-in
/// copy sits behind and slightly to the right of the installed one, as two
/// sheets of a doubled page. Each layer keeps its own tint, so the pair says
/// which copy is which, and an off built-in mutes only its own layer.
///
/// One mark and not two: the row is one skill, seen once per agent, and a wider
/// glyph keeps the strip a provenance line instead of a list of agents.
function DualAgentMarkInner({
  id,
  size = 11,
  off = false,
}: {
  id: string;
  size?: number;
  off?: boolean;
}) {
  const mark = BRAND_FOR_AGENT[id] ?? "";
  return (
    <span
      className={`agentmark dual${off ? " off" : ""}`}
      // inline: the mark's width and height follow its size prop.
      style={{ width: size + 3, height: size }}
    >
      <span className="layer behind">
        <MarkSvg mark={mark} id={id} size={size} />
      </span>
      <span className="layer">
        <MarkSvg mark={mark} id={id} size={size} />
      </span>
    </span>
  );
}

export const AgentMark = memo(AgentMarkInner);
export const BuiltInAgentMark = memo(BuiltInAgentMarkInner);
export const DualAgentMark = memo(DualAgentMarkInner);
