import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { connectors } from "../src/catalog/connectors";
import { downloads } from "../src/catalog/downloads";

const entries = [...connectors, ...downloads];
const ids = new Set<string>();
for (const item of entries) {
  assert(!ids.has(item.id), `Duplicate id: ${item.id}`);
  ids.add(item.id);
  assert(existsSync(fileURLToPath(new URL(item.logo))), `Missing logo: ${item.id}`);
  if ("files" in item) {
    for (const file of item.files) {
      assert(file.size > 0, `Invalid file size: ${item.id}`);
      assert(!file.sha256 || /^[a-f0-9]{64}$/.test(file.sha256), `Invalid SHA-256: ${item.id}`);
    }
    if (item.files.length) {
      const bytes = item.files.reduce((sum, file) => sum + file.size, 0);
      assert.equal(item.size_mb, Math.round(bytes / 1_000_000), `Size mismatch: ${item.id}`);
    }
  }
}

const urls = new Set<string>();
for (const item of downloads) {
  urls.add(item.url);
  item.files.forEach((file) => urls.add(file.url));
}
for (const item of connectors) {
  for (const match of item.docs.matchAll(/https?:\/\/[^\s]+/g)) {
    const url = match[0].replace(/[),.;]+$/, "");
    if (!/^https?:\/\/(localhost|127\.0\.0\.1)(:|\/|$)/.test(url)) urls.add(url);
  }
}

async function status(url: string) {
  let response = await fetch(url, { method: "HEAD", signal: AbortSignal.timeout(20_000) });
  if (!response.ok && response.status !== 401 && response.status !== 403) {
    await response.body?.cancel();
    response = await fetch(url, { headers: { range: "bytes=0-0" }, signal: AbortSignal.timeout(20_000) });
  }
  await response.body?.cancel();
  return response.status;
}

async function main() {
  const queue = [...urls];
  const failures: string[] = [];
  await Promise.all(Array.from({ length: 6 }, async () => {
    while (queue.length) {
      const url = queue.pop()!;
      try {
        const code = await status(url);
        if (code === 404 || code >= 500) failures.push(`${code} ${url}`);
      } catch (error) {
        failures.push(`${url}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  }));
  assert.deepEqual(failures, [], `URL failures:\n${failures.join("\n")}`);
  console.log(`Catalog OK: ${ids.size} unique ids, ${entries.length} logos, ${urls.size} URLs.`);
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
