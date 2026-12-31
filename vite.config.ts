import { defineConfig } from "vite";
import { resolve } from "node:path";

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  build: {
    target: "esnext",
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        settings: resolve(__dirname, "settings.html"),
        pin: resolve(__dirname, "pin.html"),
        history: resolve(__dirname, "history.html"),
        onboarding: resolve(__dirname, "onboarding.html"),
        copied: resolve(__dirname, "copied.html"),
      },
    },
  },
});
