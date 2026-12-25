// Bundles the static site into dist/. Pass --serve to preview it on http://127.0.0.1:4173.
import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import esbuild from "esbuild";

const serve = process.argv.includes("--serve");
await rm("dist", { recursive: true, force: true });
await mkdir("dist", { recursive: true });
// Link previews need a full address: SITE_URL=https://example.org/tempera/ npm run build
const siteUrl = (process.env.SITE_URL ?? "").replace(/\/?$/, (end) => (process.env.SITE_URL ? "/" : end));
if (!siteUrl && !serve) console.warn("SITE_URL is not set, so shared links will show no preview image.");
const page = await readFile("src/index.html", "utf8");
await writeFile("dist/index.html", page.replaceAll("{{SITE_URL}}", siteUrl));
await cp("src/preview.png", "dist/preview.png");
await cp("engine/target/wasm32-unknown-unknown/release/tempera_engine.wasm", "dist/engine.wasm");
await cp("node_modules/@fontsource/jetbrains-mono/LICENSE", "dist/font-license.txt");
await cp("src/fonts/OFL.txt", "dist/icons-license.txt");

const context = await esbuild.context({
  entryPoints: ["src/app.js", "src/styles.css"],
  bundle: true,
  minify: true,
  format: "esm",
  target: "es2022",
  outdir: "dist",
  legalComments: "linked",
  loader: { ".woff2": "file", ".woff": "file", ".rs": "text", ".tsx": "text", ".py": "text", ".md": "text", ".lua": "text", ".diff": "text" },
});
await context.rebuild();
if (serve) {
  await context.serve({ host: "127.0.0.1", port: 4173, servedir: "dist" });
  console.log("http://127.0.0.1:4173");
} else {
  await context.dispose();
}
