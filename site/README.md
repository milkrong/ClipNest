# ClipNest downloads

This directory owns the static site at https://clipnest.cattenbox.com/. Run these commands from `site/` with Python 3, curl, Node.js 22 and Wrangler 4.

```sh
python3 build.py
node --test *.test.mjs
python3 verify.py
wrangler deploy --dry-run
```

The build reads the latest published stable release from GitHub and copies the desktop icon and screenshot. It stops if a package or the checksum file is missing. The page contains ordinary download links, so visitors can download files with JavaScript disabled. The platform script highlights the first compatible package.

Both `/en/` and `/zh/` work without JavaScript. The root uses an English fallback. With JavaScript, it follows `?lang=en` or `?lang=zh`, then the last selected language, then the browser language. Edit `en.json` and `zh.json` together. The English preview is an illustration, the Chinese preview is the app screenshot.

Use `wrangler dev --local` to preview. The verifier downloads the three packages linked in `dist/index.html` and checks the file signatures and SHA-256 sums without running them.

After each desktop release, review the requirements and installation steps in both translation files against the release notes. Repeat the checks and publish with `wrangler deploy` in the Cloudflare account that owns cattenbox.com. Wrangler runs the build on every deployment. Publishing a GitHub release alone does not update the site or its `/version.json` feed. The desktop app checks this feed on request. Check the live version and all three download links before pointing the Cattenbox homepage at the site.
