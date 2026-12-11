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

  it("resolves declared names and embedded provider ids", () => {
    expect(providerMarkKey(undefined, "openai")).toBe("openai");
    expect(providerMarkKey(undefined, "anthropic")).toBe("anthropic");
    expect(providerMarkKey(undefined, "deepseek")).toBe("deepseek");
    expect(providerMarkKey(undefined, "groq")).toBe("groq");
    expect(providerMarkKey(undefined, "zai-coding-plan")).toBe("zai");
    expect(providerMarkKey(undefined, "custom_z_ai_glm_coding_plan")).toBe("zai");
    expect(providerMarkKey("https://llm.onerouter.pro/v1", "infron")).toBeNull();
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
