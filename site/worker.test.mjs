import { test } from "node:test";
import assert from "node:assert/strict";
import worker, { fields } from "./worker.mjs";

const version = "2.1.0";
const sizes = Object.fromEntries(["macOS-arm64.zip", "Windows-x64.zip", "Linux-arm64.deb"].map(
  suffix => ["ClipNest-Desktop-" + version + "-" + suffix, 1250000]
));

test("accepts only complete stable packages, constructs trusted links", () => {
  assert.equal(fields({ version, sizes }).mac, "https://github.com/milkrong/ClipNest/releases/download/v2.1.0/ClipNest-Desktop-2.1.0-macOS-arm64.zip");
  assert.throws(() => fields({ version: "2.1.0-dev.45", sizes }));
  assert.throws(() => fields({ version, sizes: {} }));
  assert.throws(() => fields({ version, sizes: { ...sizes, "ClipNest-Desktop-2.1.0-Windows-x64.zip": -1 } }));
});

test("feed and localized HTML use the same release and fall back on failure", async t => {
  const realFetch = globalThis.fetch;
  const realCaches = globalThis.caches;
  t.after(() => {
    globalThis.fetch = realFetch;
    globalThis.caches = realCaches;
  });
  let cached;
  globalThis.caches = { default: {
    match: async () => cached?.clone(),
    put: async (_, response) => { cached = response; },
  }};
  globalThis.fetch = async () => Response.json({ version, sizes });
  const assets = { fetch: async url => new Response(url instanceof URL ? url.pathname + " $tag $mac_size $checksums" : "snapshot") };
  const get = path => worker.fetch(new Request("https://clipnest.cattenbox.com" + path), { ASSETS: assets });
  assert.deepEqual(await (await get("/version.json")).json(), { version });
  globalThis.fetch = async () => { throw Error("offline"); };
  for (const path of ["/", "/zh/", "/en/"]) {
    const page = await (await get(path)).text();
    assert.ok(page.startsWith(path === "/zh/" ? "/zh." : "/en."));
    assert.ok(page.includes("v2.1.0 1.3 MB https://github.com/milkrong/ClipNest/releases/download/v2.1.0/SHA256SUMS.txt"));
  }
  cached = undefined;
  assert.equal(await (await get("/zh/")).text(), "snapshot");
  assert.equal(await (await get("/version.json")).text(), "snapshot");
});
