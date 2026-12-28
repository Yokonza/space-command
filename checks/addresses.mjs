// Is every file the app offers to download still there, and still the same? node checks/addresses.mjs [catalog.json]
// Also Microsoft's C++ runtime, which app/src/runtime/server.rs fetches for our own AI.
// Asks the servers about the files, never loads one. Size always; the sum where the server tells it (GitHub's digest,
// Hugging Face's x-linked-etag). On 25 Dec 2026 Parakeet's archive was replaced at its address, so nobody could load it.
import { readFileSync } from "node:fs";

const { downloads } = JSON.parse(readFileSync(process.argv[2] ?? new URL("../app/catalog.json", import.meta.url), "utf8"));
const parts = /PARTS_FROM.*?"(https:[^"]+)",\s*"([0-9a-f]{64})",\s*([\d_]+)/s.exec(readFileSync(new URL("../app/src/runtime/server.rs", import.meta.url), "utf8"));
downloads.push({ id: "C++ runtime", files: [{ url: parts[1], sha256: parts[2], size: +parts[3].replaceAll("_", "") }] });
const ask = async (url, init = {}) => {
  for (let again = 0; ; again++) {
    try {
      const r = await fetch(url, { ...init, signal: AbortSignal.timeout(20000) });
      if (r.status < 500 || again) return r;
    } catch (e) {
      if (again) throw new Error(`no answer (${e.cause?.code ?? e.message})`);
    }
  }
};
const releases = new Map();
/** GitHub's own list of a release's files, asked once; null when it does not say (it answers 60 questions an hour). */
const release = (repo, tag) => {
  const key = `https://api.github.com/repos/${repo}/releases/tags/${tag}`;
  if (!releases.has(key)) releases.set(key, ask(key).then((r) => (r.ok ? r.json() : null), () => null));
  return releases.get(key);
};
/** What the server says about the file: its size, and its sha256 or null. */
async function told(url) {
  let r, at = url, linked = {};
  for (let hop = 0; hop < 6; hop++) {
    r = await ask(at, { method: "HEAD", redirect: "manual", headers: { "accept-encoding": "identity" } });
    if (r.headers.get("x-linked-size")) linked = { size: +r.headers.get("x-linked-size"), sum: r.headers.get("x-linked-etag")?.replaceAll('"', "") };
    if (r.status < 300 || r.status >= 400) break;
    at = new URL(r.headers.get("location"), at).href;
  }
  if (!r.ok) throw new Error(`the server says ${r.status}`);
  const size = linked.size ?? +r.headers.get("content-length");
  const [, repo, tag, name] = /^https:\/\/github\.com\/([^/]+\/[^/]+)\/releases\/download\/([^/]+)\/(.+)$/.exec(url) ?? [];
  const digest = repo && (await release(repo, tag))?.assets.find((a) => a.name === decodeURIComponent(name))?.digest;
  const sum = digest?.replace("sha256:", "") ?? linked.sum;
  return { size, sum: /^[0-9a-f]{64}$/.test(sum) ? sum : null };
}

const files = new Map(downloads.flatMap((d) => d.files.map((f) => [f.url + f.sha256, { ...f, id: d.id }])));
let bad = 0, sums = 0;
await Promise.all([...files.values()].map(async (f) => {
  try {
    const t = await told(f.url);
    if (t.size !== f.size) throw new Error(`${t.size} bytes there, the catalog says ${f.size}`);
    if (t.sum && t.sum !== f.sha256.toLowerCase()) throw new Error(`another file of the same size: sha256 ${t.sum}`);
    sums += !!t.sum;
  } catch (e) {
    bad++;
    console.log(`BAD  ${f.id}: ${e.message}\n     ${f.url}`);
  }
}));
console.log(`${files.size - bad} of ${files.size} files are there with the right size, ${sums} of them with the right sha256 as told by the server`);
process.exitCode = bad ? 1 : 0;
