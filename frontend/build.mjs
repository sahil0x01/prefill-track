import { build } from "esbuild";
import { cp, mkdir, copyFile } from "node:fs/promises";
import { existsSync } from "node:fs";

const root = new URL(".", import.meta.url).pathname;
const staticDir = new URL("../static/", import.meta.url).pathname;

await mkdir(`${staticDir}dist`, { recursive: true });
await mkdir(`${staticDir}fonts`, { recursive: true });
await mkdir(`${staticDir}katex/fonts`, { recursive: true });

const mono = ["400", "500", "600", "700"];
for (const weight of mono) {
  await copyFile(
    `${root}node_modules/@fontsource/jetbrains-mono/files/jetbrains-mono-latin-${weight}-normal.woff2`,
    `${staticDir}fonts/jetbrains-mono-${weight}.woff2`,
  );
}
for (const weight of ["400", "500", "600"]) {
  await copyFile(
    `${root}node_modules/@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-${weight}-normal.woff2`,
    `${staticDir}fonts/ibm-plex-sans-${weight}.woff2`,
  );
}
await copyFile(
  `${root}node_modules/material-symbols/material-symbols-outlined.woff2`,
  `${staticDir}fonts/material-symbols-outlined.woff2`,
);
await copyFile(
  `${root}node_modules/katex/dist/katex.min.css`,
  `${staticDir}katex/katex.min.css`,
);
if (existsSync(`${root}node_modules/katex/dist/fonts`)) {
  await cp(`${root}node_modules/katex/dist/fonts`, `${staticDir}katex/fonts`, {
    recursive: true,
    force: true,
  });
}

await build({
  entryPoints: {
    app: `${root}src/app.js`,
    editor: `${root}src/editor.js`,
  },
  bundle: true,
  minify: true,
  format: "iife",
  target: ["es2020"],
  outdir: `${staticDir}dist`,
  loader: { ".woff2": "file", ".woff": "file", ".ttf": "file" },
  logLevel: "info",
});

console.log("frontend assets written to static/");
