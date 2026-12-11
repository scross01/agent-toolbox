import { createElement } from "react";
import { GeneratedMark } from "./agent-mark";
import { BRAND_PATHS, BRAND_SHAPES } from "./agent-marks";

/// Which brand mark a declared name resolves to. Keys are the mark names in
/// `agent-marks.ts`; a provider with no real mark falls back to the same
/// generated grid the agents without one use. Host matching comes first:
/// the endpoint is the identifier, and a gateway that merely *names* itself
/// after a provider must not borrow its mark.
const MARK_BY_HOST: Array<[hostSuffix: string, mark: string]> = [
  ["api.openai.com", "openai"],
  ["api.anthropic.com", "anthropic"],
  ["generativelanguage.googleapis.com", "google"],
  ["api.githubcopilot.com", "copilot"],
  ["api.mistral.ai", "mistral"],
  ["api.deepseek.com", "deepseek"],
  ["api.groq.com", "groq"],
  ["openrouter.ai", "openrouter"],
  ["api.x.ai", "grok"],
  ["api.z.ai", "zai"],
  ["api.moonshot.ai", "kimi"],
  ["api.minimax.io", "minimax"],
  ["agent.minimax.io", "minimax"],
  ["xiaomimimo.com", "xiaomimimo"],
  ["charm.land", "crush"],
  ["api.cline.bot", "cline"],
  ["api.commandcode.ai", "commandcode"],
  ["api.meta.ai", "meta"],
  ["codebuff.com", "codebuff"],
  ["opencode.ai", "opencode"],
  ["inference.poolside.ai", "poolside"],
  ["api.together.ai", "together"],
  ["api.together.xyz", "together"],
  ["api.inceptionlabs.ai", "inception"],
  ["llm.onerouter.pro", "infron"],
  ["aihubmix.com", "aihubmix"],
  ["api.cherry-ai.com", "cherrystudio"],
  ["models.inference.ai.azure.com", "github"],
  ["api.subq.ai", "subq"],
  ["open.bigmodel.cn", "zai"],
  ["open.cherryin.net", "cherryin"],
  ["oraclecloud.com", "oracle"],
  ["api.augureai.ca", "augure"],
];

/// Name spellings agents use for one provider, matched on the name with
/// separators removed, so `llama.cpp`, `llama-cpp` and `llamacpp` agree.
const MARK_BY_NAME: Record<string, string> = {
  openai: "openai",
  chatgpt: "openai",
  anthropic: "anthropic",
  claude: "anthropic",
  google: "google",
  gemini: "google",
  googlegemini: "google",
  vertexai: "google",
  githubcopilot: "copilot",
  copilot: "copilot",
  mistral: "mistral",
  ollama: "ollama",
  llamacpp: "llamacpp",
  llama: "llamacpp",
  zai: "zai",
  zhipu: "zai",
  zhipuai: "zai",
  moonshot: "kimi",
  moonshotai: "kimi",
  kimi: "kimi",
  deepseek: "deepseek",
  groq: "groq",
  xai: "grok",
  grok: "grok",
  minimax: "minimax",
  qwen: "qwen",
  xiaomi: "xiaomimimo",
  mimo: "xiaomimimo",
  xiaomimimo: "xiaomimimo",
  meta: "meta",
  metaai: "meta",
  hyper: "crush",
  charmhyper: "crush",
  openrouter: "openrouter",
  poolside: "poolside",
  together: "together",
  togetherai: "together",
  inception: "inception",
  inceptionlabs: "inception",
  infron: "infron",
  aihubmix: "aihubmix",
  commandcode: "commandcode",
  cline: "cline",
  hanzo: "hanzo",
  hanzoai: "hanzo",
  augment: "augment",
  devin: "devin",
  tabnine: "tabnine",
  rovodev: "atlassian",
  githubmodels: "github",
  subq: "subq",
  cherryai: "cherrystudio",
  cherry: "cherrystudio",
  cherrygateway: "cherrystudio",
  cherryin: "cherryin",
  oracle: "oracle",
  oci: "oracle",
  augure: "augure",
  augureai: "augure",
  glm: "zai",
};

function squashed(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/// The brand mark for a provider declaration, or `null` when neither its
/// endpoint host nor its declared name names a known provider.
export function providerMarkKey(endpoint: string | undefined, name: string): string | null {
  if (endpoint) {
    let host = "";
    try {
      host = new URL(endpoint).hostname.toLowerCase();
    } catch {
      host = "";
    }
    if (host) {
      for (const [suffix, mark] of MARK_BY_HOST) {
        if (host === suffix || host.endsWith(`.${suffix}`)) return mark;
      }
      // A local Ollama server is named by its port wherever it runs; the
      // same port is also llama.cpp's most common, so the declared name
      // decides there (handled below) and only Ollama claims it outright.
      if (host.includes("ollama")) return "ollama";
    }
  }
  const key = squashed(name);
  if (MARK_BY_NAME[key]) return MARK_BY_NAME[key];
  // Declared ids often carry a plan or product suffix around the provider
  // name (`zai-coding-plan`, `custom_z_ai_glm_coding_plan`): a known name
  // embedded in a longer id still names that provider.
  for (const [needle, mark] of Object.entries(MARK_BY_NAME)) {
    // `zai` is three letters but no other provider name contains it.
    if ((needle.length >= 4 || needle === "zai") && key.includes(needle)) return mark;
  }
  if (endpoint && /:11434(\/|$)/.test(endpoint)) return "ollama";
  // Cherry Studio's local API server (the Echo gateway CherryIN/CherryAI
  // rows point at) listens on 23333 by default.
  if (endpoint && /:23333(\/|$)/.test(endpoint)) return "cherrystudio";
  return null;
}

/// Every mark the resolution above can return, for the test that holds the
/// map to `agent-marks.ts`.
export const PROVIDER_MARKS: string[] = [
  ...new Set([...MARK_BY_HOST.map(([, mark]) => mark), ...Object.values(MARK_BY_NAME)]),
];

const AUTH_WORD: Record<string, string> = {
  oauth: "OAuth",
  api_key: "API key",
  env_key: "Env key",
  command: "Command",
  none: "No auth",
  unknown: "Unknown",
};

/// The one auth vocabulary every provider surface uses.
export function providerAuthWord(auth: string): string {
  return AUTH_WORD[auth] ?? auth;
}

/// A model provider's mark, drawn exactly as the agent marks are: the
/// vendor's own monochrome glyph where one exists, else a generated grid
/// seeded by the endpoint (or name), so an unnamed gateway still has a
/// stable face that is identical wherever it appears.
export function ProviderMark({
  endpoint,
  name,
  size = 14,
  title,
}: {
  endpoint?: string;
  name: string;
  size?: number;
  title?: string;
}) {
  const mark = providerMarkKey(endpoint, name) ?? "";
  const paths = BRAND_PATHS[mark];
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
        <GeneratedMark id={endpoint ?? name} size={size} />
      )}
    </span>
  );
}
