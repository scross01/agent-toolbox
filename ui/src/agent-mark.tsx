import { createElement } from "react";
import { BRAND_PATHS, BRAND_SHAPES } from "./agent-marks";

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
  gemini: "geminicli",
  copilot: "copilot",
  cursor: "cursor",
  zed: "zedindustries",
  windsurf: "windsurf",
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
/// and it reads as one family with the real brand marks at 14px.
export function GeneratedMark({ id, size }: { id: string; size: number }) {
  let seed = hash(id) || 1;
  const cells: React.ReactElement[] = [];
  for (let row = 0; row < 5; row += 1) {
    for (let col = 0; col < 3; col += 1) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      if ((seed >>> 29) & 1) {
        cells.push(<rect key={`${row}-${col}`} x={col} y={row} width={1} height={1} />);
        if (col !== 2) {
          cells.push(<rect key={`${row}-${4 - col}`} x={4 - col} y={row} width={1} height={1} />);
        }
      }
    }
  }
  return (
    <svg viewBox="0 0 5 5" width={size} height={size} fill="currentColor" aria-hidden="true" focusable="false">
      {cells}
    </svg>
  );
}

export function AgentMark({
  id,
  size = 14,
  title,
}: {
  id: string;
  size?: number;
  title?: string;
}) {
  // One element per path, as the source draws it: logos such as Cherry Studio's
  // are several paths, and keeping only the first leaves a fragment of the mark.
  const mark = BRAND_FOR_AGENT[id] ?? "";
  const paths = BRAND_PATHS[mark];
  // Some marks are rects, or paths that only land in the 24x24 box through a
  // transform, so they are drawn as the source shapes instead of path data.
  const shapes = BRAND_SHAPES[mark];
  return (
    <span className="agentmark" title={title} aria-label={title} role={title ? "img" : undefined}>
      {shapes?.length ? (
        <svg
          viewBox="0 0 24 24"
          width={size}
          height={size}
          fill="currentColor"
          aria-hidden="true"
          focusable="false"
        >
          {shapes.map((shape, index) =>
            createElement(shape.tag, { key: index, ...shape.attrs }),
          )}
        </svg>
      ) : paths?.length ? (
        <svg
          viewBox="0 0 24 24"
          width={size}
          height={size}
          fill="currentColor"
          aria-hidden="true"
          focusable="false"
        >
          {paths.map((d, index) => (
            <path key={index} d={d} />
          ))}
        </svg>
      ) : (
        <GeneratedMark id={id} size={size} />
      )}
    </span>
  );
}
