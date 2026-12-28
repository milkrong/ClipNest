# ClipNest downloads

This directory owns the download site at https://clipnest.cattenbox.com/. Run these commands from `site/` with Python 3, curl, Node.js 22 and Wrangler 4.

```sh
python3 build.py
node --test *.test.mjs
python3 verify.py
wrangler deploy --dry-run
```

The build reads the latest published stable release from GitHub and copies the desktop icon and screenshot. It stops if a package or the checksum file is missing. The page contains ordinary download links, so visitors can download files with JavaScript disabled. The platform script highlights the first compatible package.

Both `/en/` and `/zh/` work without JavaScript. The root uses an English fallback. With JavaScript, it follows `?lang=en` or `?lang=zh`, then the last selected language, then the browser language. Edit `en.json` and `zh.json` together. The English preview is an illustration, the Chinese preview is the app screenshot.

Use `wrangler dev --local` to preview. The verifier downloads the three packages linked in `dist/index.html` and checks the file signatures and SHA-256 sums without running them.

The Worker reads `clipnest-site.json` only from GitHub Releases Latest. The stable publication job produces that file from the verified packages. The Worker accepts a stable version and three positive byte counts, builds fixed GitHub URLs, and renders both languages and `/version.json` without client scripting. It caches metadata for 60 seconds. If GitHub is unavailable or the metadata is invalid, it serves the snapshot bundled at deployment. Releases predating this mechanism (including v1.0.0) use that snapshot.

The promotion workflow runs `python3 check-live.py X.Y.Z` against production. To update templates, requirements, screenshots or the fallback snapshot, review both translations, run the checks above, then use `wrangler deploy` in the account that owns cattenbox.com. Verify the live version again. Roll back a faulty site deployment with `wrangler rollback <previous-version-id>` after checking `wrangler deployments list`.
