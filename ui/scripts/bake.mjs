// Writes fitted shape numbers (JSON on stdin, from iou.mjs's fit line) into SHAPE in body3d.ts.
import { readFileSync, writeFileSync } from "node:fs";
const line = readFileSync(0, "utf8").split("\n").find((l) => l.startsWith('{"best"'));
if (!line) process.exit(console.log("no fit line"));
const f = new URL("../src/overlay/body3d.ts", import.meta.url);
let s = readFileSync(f, "utf8");
for (const [k, v] of Object.entries(JSON.parse(line).shape)) s = s.replace(new RegExp(`(\\b${k}: )-?[\\d.]+`), `$1${+v.toFixed(3)}`);
writeFileSync(f, s);
console.log(line);
