// Minimal on purpose: typescript-eslint's recommended set, the unused-name
// rule kept in step with tsconfig's noUnusedLocals, and React's hook-order
// rule. No stylistic rulesets.
import tseslint from "typescript-eslint";
import reactHooks from "eslint-plugin-react-hooks";

export default tseslint.config(
  { ignores: ["dist"] },
  ...tseslint.configs.recommended,
  {
    plugins: { "react-hooks": reactHooks },
    rules: {
      // A leading underscore is the one way to say "kept for the signature".
      "@typescript-eslint/no-unused-vars": [
        "error",
        { argsIgnorePattern: "^_", varsIgnorePattern: "^_", caughtErrorsIgnorePattern: "^_" },
      ],
      // One hook list per component, on every render. A hook below an early
      // return runs only once a value arrives, which React refuses at runtime
      // with error #310 and a blank screen, so the pattern fails here instead.
      // Only this rule is on: the plugin's other rules would police effects
      // and memoisation the codebase has not adopted.
      "react-hooks/rules-of-hooks": "error",
    },
  },
);
