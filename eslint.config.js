import js from "@eslint/js"
import globals from "globals"
import reactHooks from "eslint-plugin-react-hooks"
import tseslint from "typescript-eslint"

export default tseslint.config(
  // src-tauri/** 由后端负责；其 target/ 是 Rust 构建产物（生成 JS/二进制），不纳入前端 lint
  { ignores: ["dist", "node_modules", "src-tauri", ".pnpm-store", ".xdg-runtime"] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  reactHooks.configs.flat.recommended,
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      ecmaVersion: 2023,
      sourceType: "module",
      globals: {
        ...globals.browser,
        ...globals.node,
      },
    },
  },
  {
    files: ["eslint.config.js"],
    languageOptions: {
      globals: { ...globals.node },
    },
  }
)
