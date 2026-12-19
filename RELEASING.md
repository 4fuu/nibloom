# Releasing Winc on NSH

Run [Release](https://github.com/4fuu/winc-nsh/actions/workflows/release.yml) manually from `main`. The workflow builds the selected commit on three native runners. Only the final job can write to the repository. It creates a GitHub Release draft with the archives and checksums, then adds the version's notes and publishes it. GitHub creates the tag at that commit.

## Prepare the release

Use `YYYY.MDD.REVISION` in Asia/Hong_Kong time. Omit the month's leading zero, keep both day digits and start each day at revision zero. For example, the first two releases on September 3 are `2026.903.0` and `2026.903.1`. The port's version is independent of upstream Winc.

1. Set the same calendar version in `Cargo.toml` and `nsh.json`, increment the NSH build number for a new build, and refresh the workspace entry in `Cargo.lock`.
2. Write `releases/vX.Y.Z.md` in English. Include changes users will notice, download and launch instructions, signing status, and known limitations. Check the licenses and notices when changing bundled assets or dependencies.
3. Run `cargo check --workspace --all-targets --locked` and `cargo test --workspace --locked`. Launch `cargo run --locked -- README.md` and check the editor, settings and terminal. Push the reviewed changes to `main`.

## Publish and verify

Run `gh workflow run release.yml --ref main` once. The workflow derives the tag from the manifests and refuses an existing tag. Each package uses the repository's Cargo entry point and the matching `winc-pty` helper. The macOS bundle uses an ad hoc signature. Windows binaries are unsigned.

Check the workflow result and open `gh release view vX.Y.Z --web`. Confirm the release points to the workflow commit, the notes match the version file, and all three downloads are present. From an empty directory, run:

```sh
gh release download vX.Y.Z --repo 4fuu/winc-nsh
sha256sum -c SHA256SUMS
```

Extract each archive on its target machine and open a file. If a build fails, no release is created. Rerun failed jobs for a temporary failure. If publication stops after draft creation, verify the draft's commit and files before finishing it with `gh release edit vX.Y.Z --notes-file releases/vX.Y.Z.md --draft=false`. Never move a published tag or replace published binaries. Ship fixes under a new version.
