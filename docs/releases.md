# Publishing ClipNest Desktop

## Glass 1.1.1-alpha.1 candidate

See the [user-facing bilingual changelog](../desktop/RELEASE-glass-alpha.1.md).
The dedicated test branch uses a source prerelease version and manual dispatch
with `glass_candidate=true` and empty `publish_tag`. It builds macOS with
`glass-default` and Windows/Linux with the original UI, then verifies packages.
It never creates a tag or release. The reviewed tag suggestion is
`glass-1.1.1-alpha.1`, published manually as a GitHub prerelease with
`--latest=false`; it does not match the `v*.*.*` stable push trigger. The version
gate rejects prerelease versions for stable publication. Do not merge this
candidate branch into dev/main as a promotion. No download-site manifest belongs
in this prerelease. Stable update checks only read the stable site on user action.
CI uses Rust 1.101.0, above the declared 1.100 minimum. The Debian package uses
`1.1.1~alpha.1` so it sorts before 1.1.1; filenames keep `1.1.1-alpha.1`.

For isolated verification of the actual macOS package, invoke its `clipnest`
with `--startup-check` (no state or native service initialization) and then
`--demo --glass-smoke --glass-check <temporary-output.json>` (sample data only).
The first command reports the same renderer selector used by normal launch;
the second exercises the actual host/Core/renderer child without accessing real
history, preferences or system clipboard. Repeat the first check with `--legacy`
to verify recovery. These checks neither install the app nor grant permissions.

[Latest downloads](https://github.com/milkrong/ClipNest/releases/latest) · [Desktop release workflow](https://github.com/milkrong/ClipNest/actions/workflows/release.yml)

Pushes to `dev` publish [prereleases](https://github.com/milkrong/ClipNest/releases). Merging a reviewed PR from the same repository’s `dev` branch into `main` publishes a new stable version and refreshes the download site. Direct branch pushes to `main` and other PRs do not trigger promotion. Each release includes the app, the MCP helper for each platform, and a file named `SHA256SUMS.txt`. GitHub also provides source archives.

## Test changes on dev

1. Open feature and fix PRs against `dev`. For stacked PRs, target the dependency first and switch to `dev` when the dependency lands.
2. Each merge or direct push to `dev` runs the three-platform build and tests. After verification the workflow publishes a prerelease tagged `dev-<version>-<run number>-<short SHA>` at the exact commit. Rerunning the same build does not replace a published release. A manual run with an empty tag only tests the build.
3. Check the prerelease badge, commit, packages and checksums. Download names include `dev.<run number>.<short SHA>`. The application and Debian package keep the source version and share data with the stable app. Quit other copies and back up local data before testing. The stable download page and GitHub Latest stay on the stable release.
4. Before merging a release PR, wait for the exact head commit’s dev prerelease and test its downloads. Keep `dev` up to date with `main` so the merged tree matches the tested tree.

If a preview is faulty, use the latest stable download and revert the offending change through a PR to `dev`. To pause automatic publication, remove the `dev` push trigger on that branch. Leave the stable tag trigger in place.

## Prepare a stable version

1. On `dev`, increment the stable version number of the `clipnest` package in [Cargo.toml](../desktop/Cargo.toml). Run `cargo check --manifest-path desktop/Cargo.toml` to update [Cargo.lock](../desktop/Cargo.lock). Review and commit both files.
2. Review the English [release notes](../desktop/RELEASE.md) and update the guides for changes in requirements or behavior. The workflow uses the notes at the tagged commit.
3. Run the [desktop checks](../desktop/README.md#tests). With Python 3.11 or newer, run `python3 desktop/scripts/release.py version` at the repository root to verify that both files agree.
4. Merge the reviewed version from `dev` into `main` via a pull request. [Promote desktop release](../.github/workflows/promote.yml) checks the commit trees, successful dev run, prerelease tag and checksums before publishing the same binaries under stable filenames. The tag points to the merge result. Reusing the current version skips publication. Older versions and conflicting tags fail.
5. The promotion checks the live update feed and all three download pages. If the site check fails after publication, fix the site and retry the original run. An existing release will not be replaced.

## Manual recovery only

From a clean, up-to-date checkout of the intended commit on `main`, run the following commands. Review the version and commit before pushing. Pushing the tag starts a public release.

```sh
version=$(python3 desktop/scripts/release.py version) &&
git tag -a "v$version" -m "ClipNest Desktop v$version" &&
git push origin "refs/tags/v$version"
```

Alternatively, choose **Run workflow** on `main` and enter the exact new tag, such as `v0.4.1`, in **publish_tag**. This path creates the tag at the selected commit when the builds pass. Use one publication method per version.

## What the workflow checks

A version mismatch stops the run before building. The three build jobs use read-only repository access. They each run the interface, storage, and MCP stdio tests.

| Runner | Download | Checks |
| --- | --- | --- |
| macOS on Apple Silicon | `macOS-arm64.zip` | Native architecture of both binaries, ad hoc code signature, ZIP contents |
| Windows x64 | `Windows-x64.zip` | PE architecture of both executables, ZIP contents |
| Linux ARM64 | `Linux-arm64.deb` | Debian package version, architecture, and both installed binary paths |

The final job checks all three packages, computes SHA-256 digests, and runs the publication command only for a push to `dev` or a requested version tag. Only that job has repository write access. The workflow uses the repository's built-in GitHub token. It does not use a personal token, Apple notarization credentials, or a Windows signing certificate.

## Recovery and verification

- If a build fails, inspect the failed step in Actions. Retry transient failures on the original run. A fix that changes source needs a new reviewed commit. Do not move a published tag.
- A rerun leaves an existing release or draft untouched. If an upload was interrupted, review the draft and verify its assets before publishing. Build artifacts are retained for three days.
- Confirm the release points to the intended commit and check the download links in a signed-out session. In a directory containing the three downloads and the checksum file, run `shasum -a 256 -c SHA256SUMS.txt` on macOS or `sha256sum --check SHA256SUMS.txt` on Linux. For a single Windows download, compare `Get-FileHash -Algorithm SHA256 .\ClipNest-Desktop-*-Windows-x64.zip` with the matching line in the checksum file.

## Download page

Stable releases include `clipnest-site.json` with the version and three file sizes. The [download site](../site/README.md) reads it from GitHub Latest. A separate site deployment is needed for changes to text, templates, images, or the static fallback.
