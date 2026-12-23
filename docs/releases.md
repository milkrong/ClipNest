# Publishing ClipNest Desktop

[Latest downloads](https://github.com/milkrong/ClipNest/releases/latest) · [Desktop release workflow](https://github.com/milkrong/ClipNest/actions/workflows/release.yml)

A push of a matching stable version tag publishes a release. Ordinary branch pushes and pull requests do not publish. Each release includes the app, the MCP helper for each platform, and a file named `SHA256SUMS.txt`. GitHub also provides source archives.

## Prepare a version

1. Use the same stable version number for the `clipnest` package in [Cargo.toml](../desktop/Cargo.toml). Run `cargo check --manifest-path desktop/Cargo.toml` to update [Cargo.lock](../desktop/Cargo.lock). Review and commit both files.
2. Review the English [release notes](../desktop/RELEASE.md) and update the guides for changes in requirements or behavior. The workflow uses the notes at the tagged commit.
3. Run the [desktop checks](../desktop/README.md#tests). With Python 3.11 or newer, run `python3 desktop/scripts/release.py version` at the repository root to verify that both files agree.
4. Push the reviewed changes to `main`. In **Actions → Desktop release → Run workflow**, leave **publish_tag** blank to test the build without creating a tag or a release.

## Publish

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

The final job checks all three packages, computes SHA-256 digests, and runs the publication command only when a version tag was requested. Only that job has repository write access. The workflow uses the repository's built-in GitHub token. It does not use a personal token, Apple notarization credentials, or a Windows signing certificate.

## Recovery and verification

- If a build fails, inspect the failed step in Actions. Retry transient failures on the original run. A fix that changes source needs a new reviewed commit. Do not move a published tag.
- A rerun leaves an existing release or draft untouched. If an upload was interrupted, review the draft and verify its assets before publishing. Build artifacts are retained for three days.
- Confirm the release points to the intended commit and check the download links in a signed-out session. In a directory containing the three downloads and the checksum file, run `shasum -a 256 -c SHA256SUMS.txt` on macOS or `sha256sum --check SHA256SUMS.txt` on Linux. For a single Windows download, compare `Get-FileHash -Algorithm SHA256 .\ClipNest-Desktop-*-Windows-x64.zip` with the matching line in the checksum file.

## Download page

After publishing a stable release, [verify and redeploy the download page](../site/README.md). Check the package requirements against the release notes.
