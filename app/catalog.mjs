// Writes app/catalog.json from the UI catalog, so the app knows secret fields and download files.
// Run after the catalog changes: node app/catalog.mjs
import { readFileSync, writeFileSync } from "node:fs";
const { connectors } = await import("../ui/src/catalog/connectors.ts");
const { downloads } = await import("../ui/src/catalog/downloads.ts");
const out = {
  connectors: connectors.map((c) => ({ id: c.id, kind: c.kind, local: c.local, roles: c.roles ?? [], unsupported: c.unsupported, fields: c.fields.map((f) => ({ key: f.key, secret: f.secret, help: f.help })) })),
  downloads: downloads.map((d) => ({ id: d.id, role: d.role, files: d.files, ...(d.ollama ? { ollama: d.ollama } : {}) })),
};
const file = new URL("./catalog.json", import.meta.url), text = JSON.stringify(out, null, 1) + "\n";
// The same but for its line endings (git's checkout): left alone, or a release leaves a changed file behind.
let old = "";
try { old = readFileSync(file, "utf8"); } catch { /* made new */ }
if (old.replaceAll("\r\n", "\n") !== text) writeFileSync(file, text);
console.log(out.connectors.length, "connectors,", out.downloads.length, "downloads");
