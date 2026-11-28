import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { fileURLToPath } from "node:url"
import { defineConfig } from "vite"

const host = process.env.TAURI_DEV_HOST

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    // facets imports `@/components/ui/*` from its host: the same contract the apps use.
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
    // The kit is a path dependency of unbuilt TypeScript. Rollup resolves its
    // imports from its real location, so pin shared runtime to this app's copy.
    dedupe: [
      "react",
      "react-dom",
      "@tauri-apps/api",
      "@preset.nz/facets",
      "@preset.nz/ux-kit",
      "@preset.nz/app-kit",
      "@preset.nz/preferences",
    ],
  },
  // Two pages: the app, and the launch splash (src/splash), which loads none of the app.
  build: {
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL("./index.html", import.meta.url)),
        splash: fileURLToPath(new URL("./splash.html", import.meta.url)),
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1430,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1431 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
})
