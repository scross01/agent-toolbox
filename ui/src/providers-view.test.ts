import { describe, expect, it } from "vitest";
import { providerMatchesAuth, sortProviders } from "./views/providers-view";
import { providerKey } from "./view-shared";
import type { ModelProvider, ProviderAuth } from "./types";

describe("providerKey", () => {
  it("keys a provider by its normalised endpoint", () => {
    const provider: ModelProvider = {
      endpoint: "https://api.openai.com",
      name: "openai",
      agents: ["codex"],
    };
    expect(providerKey(provider)).toBe("https://api.openai.com");
  });

  it("falls back to the declared name when no endpoint is known", () => {
    const provider: ModelProvider = { name: "Mistral", agents: ["vibe"] };
    expect(providerKey(provider)).toBe("builtin:mistral");
  });

  it("squashes the display name the way the core keys the group", () => {
    const provider: ModelProvider = { name: "Xiaomi MiMo", agents: ["pi"] };
    expect(providerKey(provider)).toBe("builtin:xiaomimimo");
    const dotted: ModelProvider = { name: "Z.ai", agents: ["goose"] };
    expect(providerKey(dotted)).toBe("builtin:zai");
  });
});

const provider = (name: string, endpoint?: string, auth?: string): ModelProvider => ({
  name,
  endpoint,
  agents: ["codex"],
  declarations: auth
    ? [
        {
          agent: "codex",
          name,
          endpoint,
          auth: auth as ProviderAuth,
          source: { file: "~/.codex/config.toml" },
          snippet: "",
        },
      ]
    : [],
});

describe("sortProviders", () => {
  const rows = [
    provider("Z.ai", "https://api.z.ai/api/paas"),
    provider("Builtin", undefined),
    provider("Ollama", "http://127.0.0.1:11434"),
    provider("Anthropic", "https://api.anthropic.com"),
  ];

  it("sorts by endpoint, unknown last in both directions", () => {
    expect(sortProviders(rows, "endpoint", 1).map((p) => p.name)).toEqual([
      "Ollama",
      "Anthropic",
      "Z.ai",
      "Builtin",
    ]);
    expect(sortProviders(rows, "endpoint", -1).map((p) => p.name)).toEqual([
      "Z.ai",
      "Anthropic",
      "Ollama",
      "Builtin",
    ]);
  });

  it("sorts by name", () => {
    expect(sortProviders(rows, "name", 1).map((p) => p.name)).toEqual([
      "Anthropic",
      "Builtin",
      "Ollama",
      "Z.ai",
    ]);
    expect(sortProviders(rows, "name", -1).map((p) => p.name)).toEqual([
      "Z.ai",
      "Ollama",
      "Builtin",
      "Anthropic",
    ]);
  });

  it("does not mutate the input order", () => {
    const before = rows.map((p) => p.name);
    sortProviders(rows, "name", 1);
    expect(rows.map((p) => p.name)).toEqual(before);
  });
});

describe("providerMatchesAuth", () => {
  it("matches any declaration carrying the filtered auth kind", () => {
    const mixed = provider("OpenAI", "https://api.openai.com", "oauth");
    mixed.declarations!.push({
      agent: "codex",
      name: "OpenAI",
      endpoint: "https://api.openai.com",
      auth: "api_key",
      source: { file: "~/.codex/config.toml" },
      snippet: "",
    });
    expect(providerMatchesAuth(mixed, "all")).toBe(true);
    expect(providerMatchesAuth(mixed, "oauth")).toBe(true);
    expect(providerMatchesAuth(mixed, "api_key")).toBe(true);
    expect(providerMatchesAuth(mixed, "env_key")).toBe(false);
  });

  it("an endpoint-only row with no declarations matches only the unfiltered view", () => {
    const bare = provider("Ollama", "http://127.0.0.1:11434");
    expect(providerMatchesAuth(bare, "all")).toBe(true);
    expect(providerMatchesAuth(bare, "none")).toBe(false);
  });
});
