import { mergeConfig } from "vite";
import { defineConfig } from "vitest/config";
import app from "./vite.config";

export default mergeConfig(
  app,
  defineConfig({
    test: {
      environment: "happy-dom",
      setupFiles: ["src/testing/setup.ts"],
      restoreMocks: true,
      coverage: {
        provider: "istanbul",
        include: ["src/**/*.{ts,tsx}"],
        exclude: ["src/**/*.test.{ts,tsx}", "src/testing/**", "src/**/*.d.ts"],
        reporter: ["text", "html", "lcov"],
        thresholds: {
          lines: 25,
          functions: 20,
          branches: 20,
          "src/PluginIcon.tsx": { lines: 100, functions: 100, branches: 100 },
        },
      },
    },
  }),
);
