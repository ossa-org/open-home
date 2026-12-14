import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const portal = {
  target: process.env.OPEN_HOME_PORTAL ?? "http://127.0.0.1:8443",
  headers: { "x-forwarded-proto": "https" },
};

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: { cssTarget: ["chrome123", "firefox120", "safari17.5"] },
  server: {
    host: "127.0.0.1",
    port: 5180,
    proxy: {
      "/api": portal,
      "/plugins": portal,
    },
  },
});
