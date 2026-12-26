import react from "@vitejs/plugin-react";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { defineConfig } from "vite";
import { GlowTape, Logo } from "./src/ui/brand";

/** The page on the web. It shows the app itself, so it has no copy of anything in `src`. */
export default defineConfig({
  root: "site",
  base: "./",
  plugins: [
    react(),
    {
      name: "drawings-from-the-app",
      transformIndexHtml: (html) =>
        html
          .replaceAll("<!-- logo -->", renderToStaticMarkup(createElement(Logo)))
          .replace("<!-- glow tape -->", renderToStaticMarkup(createElement(GlowTape))),
    },
  ],
  // The phone's page asks the laptop for its font. It is beside the page's own style sheet.
  resolve: { alias: { "/atkinson.woff2": "./atkinson.woff2" } },
  server: { port: 1421, strictPort: true },
  build: {
    outDir: "../dist-site",
    emptyOutDir: true,
    target: ["chrome111", "safari16.4"],
    // The whole app is in there, and it is only loaded once for all frames.
    chunkSizeWarningLimit: 700,
    rolldownOptions: { input: ["site/index.html", "site/demo.html", "site/phone.html"] },
  },
});
