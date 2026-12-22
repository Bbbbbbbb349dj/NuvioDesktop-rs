import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import svelteConfig from "./svelte.config.js";

// Tauri expects a fixed dev port and leaves the terminal output alone.
export default defineConfig({
  root: "ui",
  publicDir: "public",
  plugins: [svelte({ ...svelteConfig, configFile: false })],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "localhost",
    watch: {
      ignored: ["**/src-tauri/**", "**/player-ui/**", "**/*.tmpdir/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "es2022",
    sourcemap: false,
  },
});
