# Nexzora Planner Desktop (`nexzora-planner-desktop`)

A Tauri v2 Windows app that shows `https://plan.nexzora.lk` and gives it the typed bridge `window.__NEXZORA_DESKTOP__`. README.md has the user-facing overview, the security model, and the release / updater-key steps.

## How to work with me

- Explain in **Sinhala**. Write all code, comments, commit messages, and UI text in **English**.
- Ask before adding a dependency, a plugin, or a capability permission, and before deleting files.
- After changes, run `node scripts/validate.mjs` and (where Rust is installed) `cargo check --all-targets` and `cargo test` in `src-tauri`. Fix every error before saying you are done.
- Never put a secret in this repository or the binary (keys, tokens, passwords). Updater private keys live only in GitHub secrets.

## Layout

```
src-tauri/
  Cargo.toml            hardened release profile; no devtools feature
  build.rs              app manifest: every command listed = each needs an allow-<command> permission
  tauri.conf.json       NSIS bundle, CSP for bundled pages, updater (Ed25519 public key), deep-link scheme
  capabilities/         default.json (main window, remote https://plan.nexzora.lk/* only, local: false),
                        mini-focus.json, offline.json (local windows, their own commands only)
  capabilities-dev/     dev.json: http://localhost:3002/*, added at runtime in debug builds only
  icons/                generated with `npx tauri icon ../nexzora-planner/public/icons/icon-512.png -o src-tauri/icons`
  src/
    main.rs             plugins (single-instance first), commands, close-to-tray, keep running in tray
    shell.rs            AppState, startup, connectivity (DNS + TCP), main / offline / mini windows, tray,
                        Ctrl+Shift+N, deep links, autostart, notifications, updater
    commands.rs         IPC commands (window label + planner origin checked in each)
    pkce.rs             PKCE S256, AuthSlots (pending login -> single-use exchange), zeroize, constant-time state
    deeplink.rs         strict nexzora-planner://auth parser
    policy.rs           main-window navigation decision, openExternal validation
    focus.rs            FocusSyncState (deny_unknown_fields, clamped), clock, tray tooltip
    config.rs           public URLs (planner, LMS from NEXZORA_LMS_URL, dev planner)
    bridge.rs + bridge.js   the initialization script defining the frozen bridge
ui/                     bundled pages: mini-focus.*, offline.*, shared.js (IPC wrapper + key / context-menu guard), logo.svg
scripts/validate.mjs    config / capability / bridge-contract / asset / workflow / secret checks (no Rust needed)
.github/workflows/      ci.yml (validate + cargo check + cargo test on Windows), release.yml (tag v* -> NSIS release)
```

## Bridge contract (must match nexzora-planner exactly)

`nexzora-planner/src/lib/desktop-bridge.ts` reads the global once and refuses the whole bridge if any member is missing. The required members are `version` (string ≤ 64), `platform` ('windows'), and these 14 functions: `startDesktopLogin`, `consumePendingAuth`, `onAuthReady`, `onQuickAdd`, `onOpenFocus`, `syncFocusState`, `setMiniFocusVisible`, `onMiniFocusAction`, `notify`, `getAutostart`, `setAutostart`, `checkForUpdate`, `installUpdate`, `openExternal`. `BRIDGE_MEMBERS` in bridge.rs and the validate script check this; with a `nexzora-planner` checkout next to this repo, the validate script compares against its `METHODS` list. To change the contract, change the planner first, then `bridge.js`, `BRIDGE_MEMBERS`, and the matching command + permission.

| Bridge member | Command / event | Returns |
|---|---|---|
| startDesktopLogin() | `start_desktop_login` (opens `${LMS}/login?desktop=1&challenge&state`) | void |
| consumePendingAuth() | `consume_pending_auth` | `{ code, codeVerifier, state }` once, then `null` |
| onAuthReady(cb) | event `nexzora:auth-ready` (after a valid deep link) | unsubscribe |
| onQuickAdd(cb) / onOpenFocus(cb) | events `nexzora:quick-add` / `nexzora:open-focus` (shortcut, tray) | unsubscribe |
| syncFocusState(state) | `sync_focus_state { focus }` -> mini bar event `nexzora:focus-state` + tray tooltip | void |
| setMiniFocusVisible(v) | `set_mini_focus_visible { visible }` | void |
| onMiniFocusAction(cb) | event `nexzora:mini-focus-action` ('toggle' / 'stop' / 'open-main') | unsubscribe |
| notify(title, body) | `notify` (cleaned, 10 / min) | void |
| getAutostart() / setAutostart(b) | `get_autostart` / `set_autostart { enabled }` (tray check item kept in sync) | boolean (the real state) |
| checkForUpdate() | `check_for_update` | `{ available, version?, notes? }` (fails while the pubkey is the placeholder) |
| installUpdate() | `install_update` (download, verify signature, install, restart) | void |
| openExternal(url) | `open_external { url }` (https only) | void |

Events use Tauri's event plugin from JS (`plugin:event|listen` with target `Any`); Rust broadcasts them with `app.emit`. None of them carries a secret: the auth payload only travels through `consume_pending_auth`.

## Rules

- The main window only ever loads the planner origin. Never add a local page or another site to it, and never add `remote` URLs other than the planner to a capability (debug-only localhost stays in `capabilities-dev/`).
- Never give a page plugin permissions (shell, fs, http, opener, updater, process, ...). Plugins are used from Rust only. A new command needs: the function in `commands.rs` (with its window / origin check), an entry in `generate_handler!`, an entry in `build.rs` `COMMANDS`, and an `allow-<command>` permission in exactly the capability that needs it. The validate script checks all four.
- Secrets in memory: keep them in `ZeroizeOnDrop` types, take them out with `Option::take`, compare with `pkce::ct_eq`, and never log or persist them.
- Versions: `tauri.conf.json`, `Cargo.toml`, and `package.json` must match (the release workflow refuses a tag `vX` that differs).

## Status (2026-11-28)

- Written without a local Rust toolchain. `cargo check` and `cargo test` run in GitHub Actions (`ci.yml`, windows-latest). Two CI fixes followed: tray menu bindings shadowed `quit()`, and a bridge.js comment tripped the placeholder test. `src-tauri/Cargo.lock` is committed and the updater public key is configured (2026-11-28).
- SignPath Foundation code signing (2026-11-29): MIT `LICENSE`, `SECURITY.md` (private GitHub advisories; certificate misuse also to SignPath Foundation), and README "Code Signing Policy" / "Privacy Policy" / "Installation" / "Uninstallation". The application is pending, and releases stay unsigned until it is approved; then the signing step goes into release.yml with manual approval per release. Keep the README's network list true: the shell itself contacts only plan.nexzora.lk and GitHub Releases.
- Not yet tried on a real Windows machine: sign-in round trip, tray, shortcut, mini bar, notifications, autostart, installer.
