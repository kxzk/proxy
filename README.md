# PROXY

PROXY maps an [8BitDo Ultimate 2C Wired Controller](https://www.8bitdo.com/ultimate-2c-wired-controller/) to Codex and macOS actions.

## Remember

- Use Android/DInput mode: unplug the controller, hold B, reconnect it, then release B when the light is steady.
- The installed app is `~/Applications/PROXY.app`.
- The LaunchAgent label is `com.kadekillary.proxy` and starts PROXY automatically.
- A rebuild changes the ad-hoc signature. Remove and re-add PROXY under **Privacy & Security → Accessibility** after each rebuild.
- R3 sends Command+A and Delete to the focused Codex field. Confirm that the composer has focus first.
- Right-stick scrolling follows the pointer. Keep the pointer over the conversation.
- The daemon reconnects automatically after the controller is unplugged.

## Mappings

| Input | Action |
| --- | --- |
| L4 | Bring Codex forward |
| B, held | Hold-to-dictate |
| LT | Toggle realtime voice |
| LB | End realtime voice |
| A | Send message |
| X | New task |
| Y | New standalone task |
| L3 | Open the most recent pinned task |
| Plus | Pin the current task |
| Minus | Unpin the current task |
| RB | Bring Chrome forward |
| R3 | Clear focused Codex text |
| R4 | Bring Slack forward |
| Left stick up/down | Move through pinned tasks |
| Right stick up/down | Scroll the conversation |
| D-pad up/down | Move through projects |
| RT | Unmapped |

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --bin proxy
```

## Architecture

- `controller` parses raw HID reports into controller state.
- `mappings` converts controller-state transitions into typed action events.
- `actions` coordinates actions without owning platform or persistence details.
- `actions/macos` owns application activation, keyboard events, scrolling, and held-input cleanup.
- `actions/codex_state` discovers the newest local Codex state database, validates its required schema, and reads typed global state.
- `actions/navigation` contains pure task and project selection logic.

PROXY handles `Control-C` as a graceful shutdown. It releases an active dictation shortcut before the process exits.

Pin and navigation actions depend on private local Codex state. PROXY isolates this dependency behind a validated adapter. A schema mismatch stops startup with a compatibility error instead of using unknown state.

Logs:

- `~/Library/Logs/proxy.log`
- `~/Library/Logs/proxy.error.log`

See [CONTROLLER_MAPPING.md](CONTROLLER_MAPPING.md), [controller_mappings.csv](controller_mappings.csv), and [codex_controls.md](codex_controls.md) for details.
