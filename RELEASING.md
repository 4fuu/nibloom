# Releasing Nibloom

The [Release workflow](https://github.com/4fuu/nibloom/actions/workflows/release.yml) stops at an unpublished GitHub draft with three archives, optional incremental patches, the NSH updater manifest `latest.json` and `SHA256SUMS`. The agent handling this release must inspect that draft, write its release notes and publish it. A green workflow means the draft is ready, not that the release is live.

## Prepare the release

Use `YYYY.MDD.REVISION` in Asia/Hong_Kong time. Omit the month's leading zero, keep both day digits and start each day at revision zero. For example, the first two releases on September 3 are `2026.903.0` and `2026.903.1`. The port's version is independent of upstream Winc.

1. Set the same calendar version in `Cargo.toml` and `nsh.json`, increment the NSH build number, run `python3 scripts/prepare.py`, then run `cargo check` to refresh both package versions in `Cargo.lock`.
2. Check licenses and notices for changed assets or dependencies. Run `cargo check --workspace --all-targets --locked` and `cargo test --workspace --locked`. Launch `cargo run --locked -- README.md` and check the editor, settings and terminal. Push the reviewed changes to `main`.
3. Check `gh release list` for an existing draft before running `gh workflow run release.yml --ref main`. Resume an existing draft only if its target matches the intended commit. Rerun failed jobs for transient build failures.

The release build caches Cargo downloads and compiled third-party dependencies on each platform. The cache key ignores package versions and path packages while depending on the Rust toolchain, build environment and external packages in `Cargo.lock`: calendar version bumps keep the same cache, and external dependency changes restore the previous cache so Cargo rebuilds only what changed. Cache entries are branch-scoped, so after merging, the first release on `main` warms the cache and later releases reuse it. Caching does not change the three platform builds, signature checks, Windows checks or the manual draft release gate.

## Verify the draft

Set `tag` to the intended tag, including `v`. Compare the draft's target with the workflow SHA. In an empty directory, download the actual files and check their hashes:

```sh
gh release view "$tag" -R 4fuu/nibloom --json isDraft,targetCommitish,assets
gh release download "$tag" -R 4fuu/nibloom
sha256sum -c SHA256SUMS
```

Inspect all three archives for the editor, `nibloom-pty`, licenses and notices. Check Windows for `conpty.dll`, `OpenConsole.exe` and `winc-server-Linux-x86_64` beside `nibloom.exe`. Open a folder in a fresh x64 WSL distribution offline and verify that a file saved in the editor appears inside the distribution. Launch the packaged editor with a file on each available platform. Distinguish a successful build from a tested desktop session.

Verify `latest.json` names the intended GitHub repository, version, platform archives, byte sizes and SHA-256 hashes. NSH uses the GitHub HTTPS feed, without a separate manifest signing key. Each archive must contain one top-level app directory with `nsh/app.json` and `nsh/assets/nsh-updater.json` (under `Contents/Resources` on macOS). The Windows ZIP no longer includes `target/package` above that directory. After changing `assets/icon.svg`, regenerate the Windows and Mac icons with `uv run --with resvg-py --with pillow scripts/icons.py` before building.

Check that every `deltas` entry references the previous public version and an attached patch with the matching size and SHA-256. NSH omits patches that save less than 10%. Keep the full archives for fresh installs, older versions and installations that no longer match the patch base. To reproduce the manifest locally on Linux with NSH 0.11.0, put the three new archives in a clean `dist/` and run `bash scripts/update-manifest.sh previous` with the previous release's `latest.json` and three verified archives in `previous/`.

## Write the notes on GitHub, then publish

After verifying the draft, compare its commit with the previous published tag. Read the relevant changes and test results. For the first release, describe what users can do with the shipped editor and where it differs from upstream Winc.

Write the notes yourself in English for people installing or upgrading. Lead with the most useful change and how to try it. Include migration steps when needed, the actual downloads and architectures, launch instructions, signing status, and limitations or workarounds that affect this version. Omit internal work and commit lists. Do not use GitHub-generated notes, a workflow, or a prewritten repository file to supply the release body.

From the repository, pass your text to `gh release edit "$tag" --notes-file -` on stdin. Read it back with `gh release view "$tag" --json body,isDraft,assets,targetCommitish`. Only after checking the saved text and files, run `gh release edit "$tag" --draft=false`. Verify the public page, tag commit and downloads. Never move a published tag or replace published binaries. Ship fixes under a new version.

## Update installers after publication

For the first Nibloom release, replace the legacy archive and binary names in both manifests and the Windows installer check. The new archives contain `Nibloom.app/Contents/MacOS/nibloom` and `nibloom.exe`, so remove the old aliases and the `target/package` prefix. Update the README release status.

Update the version and verified SHA-256 in `Casks/nibloom.rb` and `bucket/nibloom.json`. Match the Scoop URL and `extract_dir` to the published Windows archive. Push both manifests together to `main` only once their downloads are public. Linux reads the latest public `SHA256SUMS` directly. Check the installer workflow on all three systems before announcing the install commands.
