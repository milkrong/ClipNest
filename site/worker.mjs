// GitHub Latest excludes prereleases. Accept only version and byte counts,
// never markup, redirects or download URLs supplied by the release.
const source = "https://github.com/milkrong/ClipNest/releases/latest/download/clipnest-site.json";
const platforms = { mac: "macOS-arm64.zip", windows: "Windows-x64.zip", linux: "Linux-arm64.deb" };

export function fields({ version, sizes }) {
  if (typeof version !== "string" || !/^\d+\.\d+\.\d+$/.test(version)) throw Error("Invalid stable version");
  const tag = "v" + version;
  const base = "https://github.com/milkrong/ClipNest/releases/download/" + tag + "/";
  const values = { version, tag, checksums: base + "SHA256SUMS.txt" };
  for (const [key, suffix] of Object.entries(platforms)) {
    const name = "ClipNest-Desktop-" + version + "-" + suffix;
    const size = sizes[name];
    if (!Number.isSafeInteger(size) || size <= 0) throw Error("Missing package " + name);
    values[key] = base + name;
    values[key + "_size"] = (size / 1e6).toFixed(1) + " MB";
  }
  return values;
}

async function latest(request) {
  const cache = caches.default;
  const key = new URL("/.clipnest/latest", request.url).href;
  const cached = await cache.match(key);
  if (cached) return cached.status === 204 ? null : fields(await cached.json());
  const response = await fetch(source, { signal: AbortSignal.timeout(4000) });
  const headers = { "Cache-Control": "public, max-age=60" };
  if (response.status === 404) {
    await cache.put(key, new Response(null, { status: 204, headers }));
    return null;
  }
  if (!response.ok) throw Error("No release metadata");
  const data = await response.json();
  const values = fields(data);
  await cache.put(key, Response.json(data, { headers }));
  return values;
}

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    const feed = pathname === "/version.json";
    if (!["GET", "HEAD"].includes(request.method) || !(feed || ["/", "/en/", "/zh/"].includes(pathname))) {
      return env.ASSETS.fetch(request);
    }
    try {
      const values = await latest(request);
      if (!values) return env.ASSETS.fetch(request);
      let content = JSON.stringify({ version: values.version });
      if (!feed) {
        const url = new URL(pathname === "/zh/" ? "/zh.template.txt" : "/en.template.txt", request.url);
        const template = await env.ASSETS.fetch(url);
        if (!template.ok) throw Error("Template unavailable");
        content = (await template.text()).replace(/\$([a-z_]+)/g, (_, key) => {
          if (!Object.hasOwn(values, key)) throw Error("Unknown template field");
          return values[key];
        });
      }
      return new Response(request.method === "HEAD" ? null : content, { headers: {
        "Content-Type": (feed ? "application/json" : "text/html") + "; charset=utf-8",
        "Cache-Control": "no-store",
        "Content-Security-Policy": "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'",
        "Referrer-Policy": "no-referrer",
        "X-Content-Type-Options": "nosniff",
      } });
    } catch {
      return env.ASSETS.fetch(request);
    }
  },
};
