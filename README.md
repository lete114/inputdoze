# InputDoze

**Let your inputs take a rest.** Pause keyboard and mouse input for a set time —
clean your keyboard, step away, present, or just focus — without accidental
keystrokes reaching your apps.

**English** | [简体中文](README.zh-CN.md)

![Dashboard](assets/screenshots/dashboard.png)

When the countdown starts, a full-screen overlay takes over. Your keyboard and
mouse stop reaching every other app until the timer runs out:

![Locked](assets/screenshots/locked.png)

## What it does

- **Pauses input system-wide** — keyboard and mouse events are intercepted
  before they reach any application, so nothing can be typed or clicked by
  accident.
- **Counts down, then releases by itself** — pick 5, 10, or 30 minutes, or type
  a custom duration in seconds, minutes, or hours. The countdown always releases
  your inputs at zero.
- **Lets you out any time** — hold **Esc for 3 seconds** to unlock. A thin
  progress bar under the hint shows the hold building up. Quick taps do nothing,
  so you cannot unlock by accident.
- **Optionally waits before locking** — set a start delay (3, 5, or 10 seconds).
  The doze window appears immediately with a large countdown, so you can see how
  long you have before input is taken; holding **Esc for 3 seconds** during the
  delay cancels the start.
- **Two lock presentations** — a full-screen overlay, or a small movable window.
- **Shows only what actually happened** — the paused devices are listed from the
  real result of the interception, not from the switches you toggled.

## Install

### macOS

Download the latest `InputDoze-*.dmg` from the
[Releases page](https://github.com/lete114/inputdoze/releases), open it, and drag
**InputDoze** onto the Applications shortcut. Requires macOS 11 or newer.

Open the app and grant the permission it asks for (see below), and you are ready
to doze.

An update replaces the application with a new signature, so macOS asks for the
Accessibility permission again after upgrading; toggle InputDoze off and on in
System Settings.

### Windows

Download from the [Releases page](https://github.com/lete114/inputdoze/releases):

- `InputDoze-<version>-setup.exe` — installs for the current user, adds a Start
  Menu shortcut and an uninstall entry. No administrator rights needed.
- `InputDoze-<version>-portable.zip` — unzip and run; nothing is installed.

No system permission is required on Windows.

### Build from source

Requires macOS 11 or newer, Xcode Command Line Tools, and
[Rust](https://rustup.rs) 1.92 or newer.

```sh
git clone https://github.com/lete114/inputdoze
cd inputdoze
./release/macos/bundle.sh
open target/InputDoze.app
```

The script builds a release binary, wraps it in `InputDoze.app`, signs it, and
packs both into `target/InputDoze-<version>.dmg`. Signing is ad hoc unless your
login keychain has an `InputDoze Dev` certificate, which keeps the permission
grant across rebuilds. The binary targets the architecture of the Mac that built
it; it is not a universal build.

Running the app bundle matters on macOS: the Dock and Finder icon, and the
system permission record, both come from the bundle. `cargo run` starts a plain
binary with no icon and a permission identity tied to your terminal.

## Permissions

**macOS** — InputDoze needs the **Accessibility** permission (shown as
「设备控制和数据访问」 on macOS 27), because it creates an active event tap that
both observes and blocks input. On first run the app shows a permission card;
click it to register InputDoze and open the settings pane, then switch it on.
The app re-reads the grant whenever its window regains focus, so Start unlocks
without a restart.

**Windows** — nothing to grant. The input hook installs from an ordinary
process.

## Privacy

InputDoze works entirely on your machine.

- It never records, stores, or transmits what you type. No key contents, no
  characters, no pointer coordinates — the log records event categories and
  state changes only.
- No telemetry, no accounts, no background reporting. The only outbound action
  is the About links, which hand a URL to your default browser.
- Preferences and logs stay in your own user directories (see below).

## Where things live

| What | macOS | Windows |
|---|---|---|
| Preferences | `~/.config/inputdoze/preferences.toml` | `%APPDATA%\inputdoze\preferences.toml` |
| Log | `~/Library/Logs/InputDoze/inputdoze.log` | `%LOCALAPPDATA%\InputDoze\logs\inputdoze.log` |

The log defaults to `info`. For more detail launch the bundle with the level
raised:

```sh
open --env INPUTDOZE_LOG=debug target/InputDoze.app
```

This is the first place to look if something misbehaves — for example a session
that never locked, or a permission that stopped working.

## Troubleshooting

**macOS will not open the app the first time.** Use **right-click → Open** once
in Finder, or allow it under **System Settings → Privacy & Security**.

**Start is disabled and a permission card shows.** macOS has not granted the
Accessibility permission. Click the card; if InputDoze does not appear in the
list, trigger it again from the card, then add and enable it. If the switch is
already on but the app still says "permission required", the grant is stale from
a rebuild: remove InputDoze from the list and add it again.

**The keyboard is not blocked during a session.** Check the log for
`session: ... -> Locked`. If the session locked but input still passes through,
the event tap was not granted: re-grant the permission as above.

**Stuck in a session.** Hold **Esc for 3 seconds** — that is the unlock. If the
app stops responding entirely, quit it from the Dock (right-click → Quit) or
from Activity Monitor; quitting releases input immediately, because the
interception ends when the process exits.

## Configuration

Preferences are stored as plain TOML and are written by the app:

```toml
duration_secs = 180
lock_view = "Fullscreen"      # or "Window"
auto_unlock = true            # always on: the countdown always releases input
theme = "System"              # "System" | "Light" | "Dark"
language = "FollowSystem"     # "FollowSystem" | "English" | "SimplifiedChinese"
start_delay_secs = 5
permission_onboarding_done = true
```

Change these from the app where possible: the app rewrites the file on every
save, so hand edits and comments are not preserved.

## Development

```sh
cargo build --workspace      # build every crate
cargo test --workspace       # tests
cargo clippy --workspace --all-targets
cargo xtask icons            # regenerate icons from assets/icon.svg
./release/macos/bundle.sh    # macOS .app and .dmg
```

The workspace is split by layer:

| Crate | Role |
|---|---|
| `crates/app` | lifecycle, windows, logging, bundle entry point |
| `crates/ui` | Dashboard, Settings, Doze View, theme, i18n (CPUI) |
| `crates/core` | session model, state machine, commands |
| `crates/input` | input adapter over [`raw-input`](https://crates.io/crates/raw-input) |
| `crates/platform` | macOS/Windows capability and permission checks |
| `crates/storage` | preferences persistence |

## License

[MIT](LICENSE)

Found a problem or have an idea? [Open an issue](https://github.com/lete114/inputdoze/issues).
