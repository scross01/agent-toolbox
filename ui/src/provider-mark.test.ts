import { describe, expect, it } from "vitest";
import { BRAND_PATHS, BRAND_SHAPES } from "./agent-marks";
import { PROVIDER_MARKS, providerMarkKey } from "./provider-mark";

describe("providerMarkKey", () => {
  it("resolves by endpoint host first", () => {
    expect(providerMarkKey("https://api.openai.com/v1", "whatever")).toBe("openai");
    expect(providerMarkKey("https://api.anthropic.com/v1", "claude")).toBe("anthropic");
    expect(providerMarkKey("https://generativelanguage.googleapis.com/v1beta", "gemini")).toBe("google");
    expect(providerMarkKey("https://api.z.ai/api/paas/v4", "glm")).toBe("zai");
    expect(providerMarkKey("https://openrouter.ai/api/v1", "openrouter")).toBe("openrouter");
  });

  it("resolves the named local servers", () => {
    expect(providerMarkKey("http://127.0.0.1:11434/v1", "ollama")).toBe("ollama");
    expect(providerMarkKey("http://ollama.home.lan:11434", "ollama")).toBe("ollama");
    expect(providerMarkKey("http://127.0.0.1:8080/v1", "llamacpp")).toBe("llamacpp");
    expect(providerMarkKey("http://127.0.0.1:8080/v1", "llama.cpp")).toBe("llamacpp");
    expect(providerMarkKey(undefined, "llamacpp")).toBe("llamacpp");
  });

  it("resolves the audited providers by name and host", () => {
    expect(providerMarkKey("https://inference.poolside.ai", "Poolside")).toBe("poolside");
    expect(providerMarkKey(undefined, "Poolside")).toBe("poolside");
    expect(providerMarkKey("https://api.together.ai", "Together AI")).toBe("together");
    expect(providerMarkKey("https://api.together.xyz", "together")).toBe("together");
    expect(providerMarkKey("https://api.inceptionlabs.ai", "Inception")).toBe("inception");
    expect(providerMarkKey("https://llm.onerouter.pro", "Infron")).toBe("infron");
    expect(providerMarkKey("https://aihubmix.com", "AIHubMix")).toBe("aihubmix");
    expect(providerMarkKey("https://api.subq.ai", "SubQ")).toBe("subq");
    expect(providerMarkKey("https://api.hanzo.ai", "Hanzo")).toBe("hanzo");
    expect(providerMarkKey("https://models.inference.ai.azure.com", "Github Models")).toBe("github");
    expect(providerMarkKey(undefined, "CherryAI")).toBe("cherrystudio");
    expect(providerMarkKey("http://127.0.0.1:23333/v1", "cherry-gateway")).toBe("cherrystudio");
    expect(providerMarkKey(undefined, "Cherry Gateway")).toBe("cherrystudio");
    expect(providerMarkKey("https://api.augureai.ca", "Augure")).toBe("augure");
    expect(providerMarkKey(undefined, "Augure")).toBe("augure");
    expect(providerMarkKey(undefined, "Devin")).toBe("devin");
    expect(providerMarkKey(undefined, "Rovo Dev")).toBe("atlassian");
    expect(providerMarkKey("https://open.cherryin.net", "CherryIN")).toBe("cherryin");
    expect(providerMarkKey(undefined, "CherryIN")).toBe("cherryin");
    expect(providerMarkKey("https://xx.us-chicago-1.oraclecloud.com", "OCI Generative AI")).toBe("oracle");
    expect(providerMarkKey(undefined, "OCI")).toBe("oracle");
    expect(providerMarkKey(undefined, "Augment")).toBe("augment");
    expect(providerMarkKey(undefined, "Tabnine")).toBe("tabnine");
    expect(providerMarkKey(undefined, "Cline")).toBe("cline");
  });

  it("resolves declared names and embedded provider ids", () => {
    expect(providerMarkKey(undefined, "openai")).toBe("openai");
    expect(providerMarkKey(undefined, "anthropic")).toBe("anthropic");
    expect(providerMarkKey(undefined, "deepseek")).toBe("deepseek");
    expect(providerMarkKey(undefined, "groq")).toBe("groq");
    expect(providerMarkKey(undefined, "zai-coding-plan")).toBe("zai");
    expect(providerMarkKey(undefined, "custom_z_ai_glm_coding_plan")).toBe("zai");
    expect(providerMarkKey("https://llm.onerouter.pro/v1", "infron")).toBe("infron");
  });

  it("every resolvable mark exists in the brand sets", () => {
    for (const mark of PROVIDER_MARKS) {
      expect(
        BRAND_PATHS[mark]?.length || BRAND_SHAPES[mark]?.length,
        `mark ${mark} is mapped but not drawn`,
      ).toBeTruthy();
    }
  });
});

