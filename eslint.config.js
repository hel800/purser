import svelte from "eslint-plugin-svelte";
import ts from "typescript-eslint";
import svelteConfig from "./svelte.config.js";

// typescript-eslint sees imported .svelte components as `any`; svelte-check
// knows their real types and covers these. Only components and their tests
// touch component instances, so plain .ts files keep the rules.
const unsafeAnyOff = {
  "@typescript-eslint/no-unsafe-assignment": "off",
  "@typescript-eslint/no-unsafe-call": "off",
  "@typescript-eslint/no-unsafe-member-access": "off",
  "@typescript-eslint/no-unsafe-return": "off",
};

export default ts.config(
  ...ts.configs.recommendedTypeChecked,
  ...svelte.configs.recommended,
  {
    languageOptions: {
      parserOptions: { projectService: true, extraFileExtensions: [".svelte"] },
    },
    rules: {
      // async event callbacks (listen, setTimeout, onkeydown) are normal here
      "@typescript-eslint/no-misused-promises": ["error", { checksVoidReturn: false }],
    },
  },
  {
    files: ["**/*.svelte", "**/*.svelte.ts"],
    languageOptions: { parserOptions: { parser: ts.parser, svelteConfig } },
  },
  {
    files: ["**/*.svelte"],
    rules: unsafeAnyOff,
  },
  {
    files: ["src/**/*.test.ts"],
    rules: {
      ...unsafeAnyOff,
      // Tauri commands reject with plain strings, and so do their mocks
      "@typescript-eslint/only-throw-error": "off",
      "@typescript-eslint/prefer-promise-reject-errors": "off",
    },
  }
);
