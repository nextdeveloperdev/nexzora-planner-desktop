# Nexzora Planner for Windows

A hardened [Tauri v2](https://v2.tauri.app) desktop shell around the Nexzora Study Planner (`https://plan.nexzora.lk`). It adds what a browser tab cannot do: a system-browser sign-in with PKCE, an always-on-top mini focus bar, a global **Ctrl + Shift + N** quick add, Windows notifications, start with Windows, a tray icon, and signed auto-updates.

The planner itself is not bundled. The app shows the live site and gives it a small, typed bridge (`window.__NEXZORA_DESKTOP__`), described in `nexzora-planner/src/lib/desktop-bridge.ts`.

## Features

| Feature | How |
|---|---|
| Main window | "Nexzora Planner", `https://plan.nexzora.lk`. Default size 1180 × 780, minimum 420 × 640. Size and position are remembered (`tauri-plugin-window-state`). |
| Sign-in | **Continue with Nexzora** opens `https://beta.nexzora.lk/login?desktop=1&challenge=…&state=…` in the default browser (Google sign-in and 2FA work as on the web). The browser comes back through `nexzora-planner://auth?code=…&state=…`. |
| Tray | Click shows or hides the window. **X** hides to the tray instead of quitting. The menu has: Open Nexzora Planner, Quick Add Task (Ctrl+Shift+N), Open Focus Timer, Toggle Mini Focus Bar, Start with Windows (check item), Check for Updates, Quit Nexzora Planner. While a session runs, the tooltip reads `Nexzora Planner · 24:18 — Physics`. |
| Quick add | **Ctrl + Shift + N** in any app brings the planner up and opens a new task. |
| Mini focus bar | Frameless, rounded, draggable, always on top, not in the taskbar; about 320 × 64 at the top right. It has a pulsing Focus / Break dot, the task name, a countdown, a progress line, and Pause / Resume, Stop (saves the session), and Expand. The planner shows and hides it while a session runs (Settings → Desktop app → Mini focus bar). |
| Notifications | Windows Action Center notifications for the ends of focus sessions and breaks (at most 10 a minute). |
| Start with Windows | `tauri-plugin-autostart`, starts minimised to the tray (`--minimized`). |
| Offline | When `plan.nexzora.lk` cannot be reached at start, a dark "Can't reach Nexzora Planner" screen shows **Retry Now** and checks again every 5 seconds. |
| Updates | `tauri-plugin-updater` checks `https://github.com/nextdeveloperdev/nexzora-planner-desktop/releases/latest/download/latest.json`. Updates must be signed with our Ed25519 key. |
| One instance | A second launch (for example from the sign-in link) hands its link to the running app and brings it to the front (`tauri-plugin-single-instance`). |

## Installation

1. Open the [latest release](https://github.com/nextdeveloperdev/nexzora-planner-desktop/releases/latest) and download **`Nexzora Planner_<version>_x64-setup.exe`**.
2. Run it. It installs for your Windows account only, so it needs no administrator rights. If WebView2 is missing (rare on Windows 10, built into Windows 11), the installer sets it up.
3. Open **Nexzora Planner** from the Start menu and choose **Continue with Nexzora** to sign in through your browser.

Until code signing is approved (see "Code Signing Policy"), the installer is unsigned. Windows SmartScreen may then show "Windows protected your PC": choose **More info → Run anyway**, but only for a file downloaded from this repository's Releases page.

Updates install themselves: the app checks for a newer signed release and installs it after you confirm (Settings → Desktop app → App updates, or tray → Check for Updates).

## Uninstallation

Use either of these:

- **Settings → Apps → Installed apps** (Windows 11) or **Apps & features** (Windows 10): find **Nexzora Planner** and choose **Uninstall**.
- Or run the NSIS uninstaller directly: `%LOCALAPPDATA%\Nexzora Planner\uninstall.exe`.

Quit the app first (tray icon → **Quit Nexzora Planner**). Uninstalling removes the program, its Start menu entry, the `nexzora-planner://` link handler, and the "Start with Windows" entry. The installer may offer to delete app data too. To remove it by hand, delete `%APPDATA%\lk.nexzora.planner` and `%LOCALAPPDATA%\lk.nexzora.planner` (window position and the WebView2 profile with the site's sign-in cookie). Signing out in the app first also ends the session on the server.

## Security model (zero trust)

- **No secrets in the binary.** The only embedded values are public: the planner origin, the LMS origin (`NEXZORA_LMS_URL` at build time, default `https://beta.nexzora.lk`), and the updater's *public* Ed25519 key. Decompiling the `.exe` gives nothing that can sign in, sign updates, or call the API as someone else.
- **Stripped, hardened release build.** The release profile uses `opt-level = "s"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, and `strip = "symbols"`. Tauri's `devtools` feature is off, so release builds have no WebView2 inspector. The pages also swallow F12, Ctrl+Shift+I / J / C / K, and Ctrl+U, and block the page context menu (text fields keep cut, copy, and paste). Debug builds keep DevTools.
- **One origin per window.**
  - The main window may show only `https://plan.nexzora.lk`. A Rust `on_navigation` guard blocks every other address.
  - Links to `nexzora.lk`, its subdomains, or the LMS open in the default browser.
  - Everything else is refused: other sites, look-alikes such as `plan.nexzora.lk.evil.com`, `http://`, other ports, user:password URLs, `javascript:`, `file:`, `data:`, and the app's own local pages.
- **Capabilities.** Every app command needs an explicit permission (`build.rs` app manifest).
  - The planner origin gets only the 12 bridge commands, plus event listening (`capabilities/default.json`, `local: false`).
  - The mini focus bar gets only its two commands and window dragging.
  - The offline screen gets only "retry".
  - No shell, filesystem, HTTP, or other plugin API is exposed to any page.
  - `http://localhost:3002` is granted only in debug builds (`capabilities-dev/dev.json`, added at runtime under `cfg(debug_assertions)`).
  - Each command also checks which window called it and that the main window is really on the planner origin.
- **openExternal** accepts only `https://` URLs with a host, no credentials, no white space or control characters, and at most 2048 characters. This is checked again in Rust.
- **PKCE S256 kept in memory only.**
  - The verifier is 64 bytes from the OS CSPRNG and the state 32 bytes, both base64url.
  - They live in a `Mutex<AuthSlots>` in RAM for at most 15 minutes. They are never written to disk, the registry, or logs.
  - Every holder type derives `ZeroizeOnDrop`.
- **The deep link is checked strictly.**
  - It must be exactly `nexzora-planner://auth`. User info, a port, another path, a fragment, or extra or repeated parameters are refused.
  - `code` must be `[A-Za-z0-9_-]{32,128}` and `state` `[A-Za-z0-9_-]{16,128}`, after percent-decoding.
  - The state is compared in constant time (`subtle`).
  - On a match, the PKCE slot is consumed and `{ code, codeVerifier, state }` moves to a single-use slot. `consume_pending_auth` hands it out once (`Option::take`), then it is zeroized.
  - A forged link with a wrong state never cancels a real sign-in in progress.
- The page trades the code at `POST /auth/desktop-exchange` (nexzora-backend), which re-checks PKCE, burns the code, and sets the usual HttpOnly session cookie. The app never sees a session token.

Limits: the planner page is trusted content, served by us over HTTPS. The protections above keep other sites, local files, and forged links out. They cannot protect against a compromised `plan.nexzora.lk` or malware already running as the same Windows user.

## Code Signing Policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

**Status:** the application to the SignPath Foundation open source program is **pending**. Until it is approved, releases are **unsigned**. Once it is approved, every Windows installer (`.exe`) published on this repository's Releases page will be signed.

**Team roles:**

| Role | Who |
|---|---|
| Author (committer) | [`@nextdeveloperdev`](https://github.com/nextdeveloperdev) |
| Reviewer | [`@nextdeveloperdev`](https://github.com/nextdeveloperdev) |
| Approver | [`@nextdeveloperdev`](https://github.com/nextdeveloperdev) |

- Two-factor authentication is enabled for this account on both GitHub and SignPath.
- Every signing request is approved **manually** for each release. Nothing is signed automatically.

**Build provenance:** signed binaries are built **only** by the public GitHub Actions workflows in this repository (`.github/workflows/release.yml`), from a tagged commit on `main`. No binary built on a personal machine is ever signed. Each release lists the tag and the workflow run it came from.

The Ed25519 key used by the in-app updater is separate from the code-signing certificate. Its public half is in `src-tauri/tauri.conf.json`; the private half exists only as a GitHub Actions secret.

To report a binary signed with our certificate that did not come from this repository, or any other misuse, see [SECURITY.md](SECURITY.md).

## Privacy Policy

The desktop shell collects no telemetry, analytics, or crash reports, and contains no hidden tracking.

- **Network:** the shell itself connects only to:
  - `https://plan.nexzora.lk`, the planner it displays (including a plain connection check at start-up);
  - GitHub Releases (`github.com/nextdeveloperdev/nexzora-planner-desktop`), for signed update checks and downloads.

  The planner web app shown in the window talks to the Nexzora API exactly as it does in a browser; that is covered by Nexzora's own terms and privacy policy. Sign-in happens in your own default browser, not in the app.
- **Sign-in secrets:** the PKCE verifier, the state, and the one-time sign-in code are kept **only in RAM**, for at most 15 minutes. They are wiped (zeroized) when used or expired, and are never written to disk, the registry, or logs. The app never sees your password or a refresh token. The session is the HttpOnly cookie set by the Nexzora API inside the app's WebView2 profile.
- **Stored on your PC:**
  - the window size and position;
  - the "Start with Windows" entry, if you turn it on;
  - the WebView2 profile, holding the planner's cookies and local settings, as any browser would.

  See "Uninstallation" for how to remove them.
- **Windows components:** notifications use the Windows notification system. WebView2 is Microsoft's runtime and follows your Windows diagnostic-data settings.

## License

[MIT](LICENSE) © 2026 NextDeveloper / Nexzora Contributors.

## Development

Requirements: Windows 10/11, [Rust](https://rustup.rs) (stable, MSVC), Node.js 22, and the Microsoft C++ Build Tools. WebView2 is preinstalled on Windows 11.

```bash
npm install
npm run dev          # debug build against https://plan.nexzora.lk (DevTools available)
```

To use a local planner (`nexzora-planner` on port 3002), set the address at build time. Debug builds only accept exactly this value:

```bash
# PowerShell
$env:NEXZORA_DEV_PLANNER_URL = "http://localhost:3002"; npm run dev
```

The sign-in site defaults to `https://beta.nexzora.lk`. For a different one, set `NEXZORA_LMS_URL` when building (https only; `http://localhost` only in debug builds). For the release workflow, use the repository variable `NEXZORA_LMS_URL`.

Checks:

```bash
node scripts/validate.mjs            # config, capabilities, bridge contract, assets, workflows, secret scan
cd src-tauri && cargo test           # PKCE, deep links, navigation / openExternal policy, focus state, bridge script
```

## Releases

1. Bump the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `package.json` (the three must match).
2. Commit, then tag and push: `git tag v1.0.1 && git push origin v1.0.1`. You can also run the **Release** workflow by hand.
3. `.github/workflows/release.yml` builds the NSIS installer (`Nexzora Planner_<version>_x64-setup.exe`, WebView2 bootstrapper embedded, per-user install, no admin rights) on `windows-latest` and publishes the GitHub Release. With the signing secrets set, it also attaches the `.sig` files and `latest.json`.

## Auto-updates (Ed25519)

The public key is configured in `tauri.conf.json` (since 2026-11-28). The steps below are how it was set up, and how to rotate it. While `pubkey` is the `REPLACE_WITH…` placeholder, the updater is switched off: "Check for updates" says so, and the release workflow warns.

1. Generate a key pair once, on a trusted machine (never in CI, never committed):
   ```bash
   npx tauri signer generate -w ~/.tauri/nexzora-planner.key
   ```
   Choose a strong password. This writes `nexzora-planner.key` (private) and `nexzora-planner.key.pub` (public).
2. Put the **public** key (the contents of `.key.pub`) into `src-tauri/tauri.conf.json` → `plugins.updater.pubkey`, replacing `REPLACE_WITH_YOUR_TAURI_UPDATER_PUBLIC_KEY`, and commit it. It is safe to publish.
3. In GitHub → Settings → Secrets and variables → Actions, add:
   - `TAURI_SIGNING_PRIVATE_KEY`: the contents of the private `.key` file.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password.
4. Tag a release. Installed apps whose build has the matching public key will find `latest.json`, verify the signature, install, and restart.

Keep a backup of the private key and password. If they are lost, already installed apps can never be updated again; users would have to reinstall.

## Requirements on the other Nexzora projects

- **nexzora-backend:** `POST /auth/desktop-exchange` (done). `PLANNER_ORIGIN` must include `https://plan.nexzora.lk` (the production default).
- **nexzora-frontend:** `/login?desktop=1` and `/auth/desktop-return` (done). The return page opens exactly `nexzora-planner://auth?code=…&state=…`.
- **nexzora-planner:** the bridge consumer `src/lib/desktop-bridge.ts` (done). Recommended: add `ipc: http://ipc.localhost` to its CSP `connect-src`, so Tauri IPC uses its fast custom protocol instead of the `postMessage` fallback.
