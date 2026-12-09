// Minimal on purpose: typescript-eslint's recommended set plus the unused-name
// rule, kept in step with tsconfig's noUnusedLocals. No stylistic rulesets.
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["dist"] },
  ...tseslint.configs.recommended,
  {
    rules: {
      // A leading underscore is the one way to say "kept for the signature".
      "@typescript-eslint/no-unused-vars": [
        "error",
        { argsIgnorePattern: "^_", varsIgnorePattern: "^_", caughtErrorsIgnorePattern: "^_" },
      ],
    },
  },
);
