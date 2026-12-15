import { defineConfig } from "vitest/config";

// Pure helpers and server-rendered strings only: no DOM, so no clicking —
// component tests assert what renders, not what a click does.
export default defineConfig({
  test: {
    environment: "node",
    include: ["src/**/*.test.{ts,tsx}"],
  },
});
