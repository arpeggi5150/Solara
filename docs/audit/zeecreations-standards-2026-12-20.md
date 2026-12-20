# Solara vs ZeeCreations app standards — audit, 2026-12-20

Audited: `main` at `634dcd4` (merge of PR #21), workspace version `0.1.1` (`Cargo.toml:7`).
Published build: Solara 0.1.0 on arpeggi5150/Solara-Releases (MSI + portable zip, Windows x64).
Rule for this audit: no feature is removed or renamed. Every fix below adds or wires up; none drops
anything. Each mark cites the file that shows it. "Unverified" means the code is there but no
recorded test run on R7-Win11 proves it.

GitHub issues are disabled on this repository, so this file is the Next-Update list (the
"Next-Update issue" for Solara). Each FAIL has its fix steps.

## Results

| # | Standard | Mark | Evidence |
|---|---|---|---|
| 1 | Flashy loading with own identity | PASS | `crates/ui-egui/src/splash.rs` embeds `assets/splash/solara-splash-1280x720.png` (Solara artwork from the owner's final assets) and shows it for 2 s at launch; click or key dismisses. It is a still image, not animated. |
| 2 | Readable, categorized menus | PASS | `crates/ui-egui/src/menus.rs` `tree()` (line 251) builds grouped top menus from the command catalog; `catalog_menus()` adds the Solara app menu (About, Preferences, Packages, Session Info, Quit). Each of the six modes has its own menu profile in `crates/ui-egui/src/modes.rs`. |
| 3 | Original icon and theme | PASS | `assets/app-icon/solara.svg/.ico/.icns` (owner's gold-sun icon, `assets/app-icon/README.md`); wordmark in `assets/brand/`; per-mode skins in `crates/ui-egui/src/theme.rs` and `modes.rs`. |
| 4 | Real name in Task Manager | PASS (main app), 2 small gaps | `apps/soundcraft/build.rs` embeds VERSIONINFO: ProductName "Solara", FileDescription "Solara digital audio workstation", OriginalFilename `solara.exe`. `packaging/windows/package.ps1:115-119` ships `solara.exe`, `solara-cli.exe`, `solara-updater.exe`. Gaps: see F4. |
| 5 | One-touch Update in the top menu | **FAIL** | `crates/ui-egui/src/updates_ui.rs:8` `UPDATE_CHECKS_ENABLED = false`; the only entry is "Check for Updates…" inside the Solara app menu and it is hidden while that flag is off (`menus.rs:330`, `modes.rs:1054`). The update source is upstream SoundCraft's (`crates/ui-egui/src/lib.rs:12-19` uses `craft_update::suite::SOUNDCRAFT`, `Cargo.toml:69` storytold/craft-libs), not Solara-Releases. |
| 6 | Windows + Mac + web | **FAIL** | Only Windows x64 is published: `.github/workflows/publish.yml` has one `windows-latest` job running `package.ps1 -Arch x64` (lines 99, 124). Mac and web build scripts exist but are not published for Solara: `packaging/macos/package.sh` (DMG named `soundcraft-<v>-macos-*.dmg`, bundle id `ai.storyteller.soundcraft` in `packaging/macos/Info.plist.in:16`), `packaging/web/package.sh` + `apps/soundcraft-web` (zip named `soundcraft-web-<v>`, page title already "Solara"). `release.yml` (push to `release` branch) can build them but needs Apple/Windows signing secrets that are not set; no `release` branch exists and the repo has 0 releases of its own. |
| 7 | Delta updates | **FAIL** (built, not shipped) | Built and R7-tested in PR #19: `crates/delta`, `crates/ui-egui/src/delta_update.rs`, `cargo xtask delta`, `package.ps1 -DeltaFrom` (see `docs/delta-updates.md`). Not live: `publish.yml` makes no delta and no `delta.json` feed is published, and update checks are off (item 5). |
| 8 | Separate updater | PASS | `apps/soundcraft-updater` ships as `solara-updater.exe` (`package.ps1:116-119`): waits for the app, names a busy process and PID, swaps, relaunches. R7-tested in PR #19. |
| 9 | Headless / silent install | PASS (unverified run) | WiX MSI from `packaging/windows/soundcraft.wxs` accepts `msiexec /i solara-<v>-windows-x64.msi /qn` (per-user) or `/qn ALLUSERS=1` (everyone); `packaging/windows/INSTALLATION.md:7` documents silent machine updates with `ALLUSERS=1`. Portable zip needs no install. No silent install run on R7 is recorded. |
| 10 | First-run wizard | PASS | `crates/ui-egui/src/modes.rs:1392` `first_run()` shows "Welcome to Solara" with the six modes, Pro Tools-style pre-picked, on a fresh install (no saved UI prefs); called from `crates/ui-egui/src/app.rs:408`. R7-tested in PR #18. |
| 11 | Registration / manifest / registry | **FAIL** | AI-Vault `programs/DAWs/solara/app-manifest.json` on main is the Nov 11 pointer (`entry: null`, `release: null`, "No build exists yet"); the refresh is AI-Vault PR #466, open and unmerged since 2026-11-17. Notion "ZeeCreations Software" row Solara: Download = `arpeggi5150/Solara/releases/latest` (that repo has 0 releases; real builds are in `arpeggi5150/Solara-Releases`), Platforms = Windows only, Status "In Progress". Notion "Projects" has two Solara rows; one still says Publish Status "No build yet". `publish.yml` has no register-on-publish step (manifest + Projects row + registry read-back). |
| 12 | Master Board push | **FAIL** (blocked) | See "Blockers". |

## Fix steps for each FAIL (next update)

None of these removes or renames a feature.

**F5 — One-touch Update in the top menu**
1. Add a Solara update source: in `crates/ui-egui/src/lib.rs` `UPDATE_APP`, point the release feed at `arpeggi5150/Solara-Releases` (latest release + `SHA256SUMS`, and `delta.json` once F7 lands) instead of the inherited `suite::SOUNDCRAFT` feed.
2. Add a top-level "Update" button on the menu bar, right side, beside the mode toggle (`menus.rs` `menu_bar`, the `right_to_left` block near line 306). States: "Up to date" (greyed), "Update to X.Y.Z" (one click: download, verify, hand off to `solara-updater.exe`, restart). Keep "Check for Updates…" in the Solara menu as it is.
3. Set `UPDATE_CHECKS_ENABLED = true` (`updates_ui.rs:8`) only after the R7 test: install 0.1.0 MSI, publish 0.1.1, one click updates to 0.1.1 and relaunches. Needs Z's yes, because Z chose to keep checks off until Solara had its own releases (it now has: v0.1.0 on Solara-Releases).

**F6 — Windows + Mac + web**
1. Web: add a `web` job to `publish.yml` (ubuntu-latest, `packaging/web/package.sh`), upload the wasm zip to the same Solara-Releases release. Name the zip `solara-web-<v>.zip` in the publish step (copy, like the Windows exe staging); the crate stays `soundcraft-web`.
2. Mac: add a `macos-latest` job running `packaging/macos/package.sh --arch universal`, upload `solara-<v>-macos-universal.dmg`. Unsigned/ad-hoc until Apple secrets exist; say so in the release notes. Bundle id stays `ai.storyteller.soundcraft` for now (renaming it is a rename, out of scope here; ask Z).
3. Test: Mac DMG opens and plays on Z's Mac; web zip served locally plays the demo session.
4. AGENTS.md rule 11 ("CI stays shared") says CI is not changed in a feature PR, so this goes in its own PR with Z's OK (same exception Z gave for `publish.yml` in PR #17).

**F7 — Delta updates live**
1. In `publish.yml`, before packaging: download the previous release's portable zip from Solara-Releases, unzip, and run `package.ps1 -Arch x64 -DeltaFrom <dir> -DeltaFromVersion <old>`.
2. Upload the delta folder (`delta.json` + payloads) to the new release.
3. The F5 updater reads `delta.json` first and falls back to the full MSI.

**F4 — Task Manager small gaps (optional, not a FAIL)**
1. Add a `build.rs` with VERSIONINFO (ProductName "Solara", FileDescription "Solara updater" / "Solara command line") to `apps/soundcraft-updater` and `apps/soundcraft-cli`, copying `apps/soundcraft/build.rs`. Today they show only their file name.
2. Command Center installs from the AI-Vault `solara-v0.1.0` release, which ships `soundcraft.exe`. Z decided on 2026-11-14 to keep that for 0.1.x; switch that recipe to the Solara-Releases zip (which has `solara.exe`) in the next version.

**F11 — Registration**
1. Refresh and merge AI-Vault PR #466: `entry` = `solara.exe`, `release` = `arpeggi5150/Solara-Releases` tag `v0.1.0`, `install` from the portable zip or MSI, `version` 0.1.0, platforms as published.
2. Fix the Notion "ZeeCreations Software" row: Download → `https://github.com/arpeggi5150/Solara-Releases/releases/latest`, Status → Current (0.1.0 is published). In Notion "Projects", merge the two Solara rows into one and set Publish Status to "Public build live", Public Repo to Solara-Releases.
3. Add a register-on-publish step to `publish.yml` (ZeeCreations/shared-workflows register step: manifest + Projects row + registry sync, with read-back, and fail the run if the manifest is missing). Same CI-change OK as F6.

## Blockers (exact)

- **Master Board push (item 12).** The push contract is either the Muse space action `push_state` on the Muse "Master Board" space (slug `master-board`), which only a Muse chat can call, or `POST /api/v1/push` on the Master Board core on Unraid, which is Tailscale-only and needs a `push:work` token made in the Master Board app (AI-Vault `programs/master-board/master-board-brief.md`, `populate-sync-brief-2026-12-20.md`). This build environment has neither a Muse session nor a Tailscale route nor a token. Needed: Muse pushes the Solara card (lane `waiting_zee`, status "Audit done: 4 FAIL, see docs/audit/zeecreations-standards-2026-12-20.md"), or Z makes a `push:work` token for the Claude pusher once the core is reachable from outside the tailnet.
- **F5 turning update checks on** needs Z's yes (it reverses Z's 2026-11-11 choice).
- **F6, F7, F11 step 3** change CI workflows, which AGENTS.md rule 11 keeps out of feature PRs: they need Z's OK as a stated exception.
- **F11 step 1** is AI-Vault PR #466, which needs a merge in AI-Vault.
