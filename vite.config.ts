import { defineConfig } from "vite";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({

  plugins: [
    {
      // Vite marks the entry module and stylesheet with `crossorigin`, which turns
      // them into CORS requests. Under Tauri's custom protocol on Windows that can
      // fail and leave the window blank, so drop the attribute from the built HTML.
      name: "strip-crossorigin",
      transformIndexHtml(html: string) {
        return html.replace(/\s+crossorigin(="[^"]*")?/g, "");
      },
    },
  ],
  // Relative asset URLs so the bundled app loads under Tauri's custom protocol.
  base: "./",

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
