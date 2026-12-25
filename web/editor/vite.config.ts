import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  // relative: the page may live under any path
  base: "./",
  plugins: [react()],
  worker: { format: "es" },
  build: { target: "es2022", assetsInlineLimit: 0 },
  server: { host: "127.0.0.1", port: 5191, proxy: { "/api": "http://127.0.0.1:5190" } },
});
