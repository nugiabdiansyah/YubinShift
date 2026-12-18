import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  // Tauri membaca log Vite lewat terminal; port tetap karena `devUrl` di tauri.conf.json.
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  test: { environment: "node", include: ["src/**/*.test.{ts,tsx}"] },
});
