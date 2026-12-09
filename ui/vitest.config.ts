import { defineConfig } from "vitest/config";

// Pure helpers only: no DOM, no component rendering.
export default defineConfig({
  test: {
    environment: "node",
    include: ["src/**/*.test.ts"],
  },
});
