import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig(({ mode }) => ({
  plugins: [react()],
  clearScreen: false,
  base: "./",
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**"] } },
  // Read by the test that checks that everything can be read.
  test: { css: { include: /tokens\.css/ } },
  build: {
    // WebView2 on Windows and Safari 16.4+ on macOS.
    target: ["chrome111", "safari16.4"],
    outDir: mode === "preview" ? "dist-preview" : "dist",
    assetsInlineLimit: mode === "preview" ? 10_000_000 : 4096,
    rolldownOptions: { output: { codeSplitting: mode !== "preview" } },
  },
}));
