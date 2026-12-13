# Releasing

How the release artifacts are produced. GitHub Actions runs these same scripts
(`.github/workflows/release.yml`), so a local build and a published build differ
only in which machine ran them.

Icons are generated from `assets/icon.svg`; regenerate them after changing it:

```sh
cargo xtask icons
```

## macOS

```sh
release/macos/bundle.sh                    # this machine's architecture
release/macos/bundle.sh --target aarch64-apple-darwin --locked
```

Produces `target/InputDoze.app` and `target/InputDoze-<version>-<arch>.dmg`.

Signing: the script uses the `InputDoze Dev` certificate when the login keychain
has one, and falls back to an ad-hoc signature. A release build without a
certificate is ad-hoc signed, so macOS treats each version as a new app and the
user grants the Accessibility permission again after an update.

## Windows

Requires NSIS (`choco install nsis`). Build the executable first:

```sh
version="$(awk '/^\[workspace.package\]/{flag=1} flag && /^version = /{v=$3; gsub(/[" ,]/,"",v); print v; exit}' Cargo.toml)"

cargo build --release --locked --target x86_64-pc-windows-msvc
pwsh release/windows/package.ps1 -Version "$version" -Task stage
pwsh release/windows/package.ps1 -Version "$version" -Task installer
pwsh release/windows/package.ps1 -Version "$version" -Task portable
```

Produces:

| Artifact | Contents |
|---|---|
| `target/InputDoze-<version>-setup.exe` | per-user installer (`%LOCALAPPDATA%\Programs\InputDoze`), Start Menu shortcut, optional desktop shortcut, uninstall entry |
| `target/InputDoze-<version>-portable.zip` | `inputdoze.exe`, `LICENSE`, `README.txt` |

The installer needs no administrator rights. Settings live in
`%APPDATA%\inputdoze` and are kept on uninstall.

## Version

`workspace.package.version` in `Cargo.toml` is the single source: the dmg name,
the installer version, and the release tag all come from it. The release
workflow refuses a tag that does not match.

## Publishing

Push a tag `v<version>`, or run the release workflow by hand. It builds both
platforms, creates a draft GitHub release, and attaches the artifacts. Review
the draft, then publish it.
