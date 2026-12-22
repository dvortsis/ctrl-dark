# Specialist D — Security, delivery and governance

- **Baseline:** AUD-2026-12-22, revision `c798a8b` (`main`), clean tree.
- **Execution mode:** Completed / pre-release. Single-user personal Windows utility, built from source, no installer, no published release.
- **Assigned audit IDs:** 07, 29, 31, 32, 33, 34, 36, 37, 38, 39.
- **Method:** Static inspection only (evidence class E2 unless stated). No cargo, npm, scanner or Windows execution was performed, so nothing here is E1.

## Summary

The local attack surface is well controlled. The three REVIEW-5 security fixes in my scope (#1 pipe identity and URL allowlist, #2 lock failure surfaced, #6 no host-wide cookie) are present in code. I found no P0 or P1 issue and no confirmed exploitable vulnerability.

The material findings are about delivery and upgrade safety rather than attack:

| ID | Severity | Finding |
|---|---|---|
| D-01 | P2 | An unparsable `config.toml` is silently replaced by defaults, then overwritten by the next tray toggle or panel save |
| D-02 | P2 | Public repository has no licence and no third-party notices (decision required) |
| D-03 | P3 | No version identity in binaries, IPC, log or persisted files; mixed builds are undetectable |
| D-04 | P3 | Daemon panics abort the process without a log line |
| D-05 | P3 | Security hardening gaps (five small items, none exploitable as found) |
| D-06 | P3 | No uninstall path; autostart reports "on" when its target executable is gone |
| D-07 | P3 | Documentation drift in README and `assets/README.md` |
| D-08 | P3 | CI and supply-chain governance gaps |
| D-09 | P4 | Two unused `windows-sys` features |
| D-10 | P3 | ARM64, WebView2-absent and env-var-missing behaviour is claimed or implied but unverified |

## Scope inspected

- `src/web_server.rs` (all request handling, token, headers, actions), `src/ipc.rs` (all non-test code), `src/bin/ui.rs`, `src/bin/launcher.rs`, `src/bin/daemon.rs`, `src/launcher.rs`, `src/autostart.rs`, `src/logging.rs`, `src/config.rs`, `src/input_guard.rs` (hook procedure and logging), `src/win_util.rs` (`write_atomic`), `src/display/snapshot.rs` (format and load), and targeted parts of `src/controller.rs` and `src/bin/cli.rs`.
- `src/ui/app.js`, `index.html`, `theme.js` for DOM sinks and token handling.
- `Cargo.toml`, `Cargo.lock`, `build.rs`, `package.json`, `package-lock.json`, `.github/workflows/check.yml`, `.gitignore`, `README.md`, `assets/README.md`, `docs/REVIEW*.md`.
- The local cargo registry cache (`~/.cargo/registry/src`) for `wry 0.58.1` defaults and crate licence fields.

## Exclusions and limitations

- No runtime verification. Windows-only behaviour (ACL enforcement, WebView2 fallback, PowerShell shortcut creation, ARM64) is reasoned from source.
- No live advisory lookup (RustSec, OSV, npm audit). REVIEW-5 records zero matches on 27 Nov 2026; that has not been refreshed.
- Remote repository settings (branch protection, required checks, secret scanning) are not visible from the checkout.
- Licence families come from the `license` field of the 174 crates present in the local registry cache, not from a full `cargo deny` or `cargo about` run. Treat them as unverified.
- Display, recovery and controller logic outside the security-relevant paths belongs to other specialists.

## Coverage

| audit_id | applicability | maturity | disposition | evidence | findings | limitations |
|---|---|---|---|---|---|---|
| 07 Security and privacy | Applicable: loopback HTTP, named pipe, WebView2 host, keyboard hook, PowerShell and registry use | Implemented | Reviewed, findings recorded | E2: `web_server.rs:166`, `:232-249`, `:277-350`, `:408-429`, `:1212-1247`; `ipc.rs:213-291`, `:295-336`, `:510-536`, `:741-818`; `bin/ui.rs:173-181`; `launcher.rs:385-406`; `input_guard.rs:322-398`; `app.js:4-27` | D-05 | No runtime ACL or cross-account test |
| 29 Dependency and supply chain | Applicable | Implemented | Reviewed, findings recorded | E2: `Cargo.toml:26-52`, `Cargo.lock` (279 packages, 278 registry with checksums), `package-lock.json` | D-08, D-09 | No live advisory lookup; no SBOM tool run |
| 31 Workflow and quality governance | Applicable | Partial | Reviewed, findings recorded | E2: `.github/workflows/check.yml:1-33`, git log (10 commits), `.github/` contents | D-08 | Remote branch protection not visible |
| 32 Documentation | Applicable | Implemented, some drift | Reviewed, findings recorded | E2: `README.md:40-54`, `:184-204`, `:372-387`; `assets/README.md` | D-07, D-06 | — |
| 33 Cross-platform and portability | Applicable to Windows 10/11 x64 and ARM64 only; other OSes are out of product scope | Implemented for x64 | Partially reviewed | E2: `build.rs:8-10`, `:76-96`; `config.rs:335-351`; `launcher.rs:238-247`; E4 for ARM64 and Windows 10 | D-10 | No ARM64 or Windows 10 build or run evidence exists |
| 34 Deployment, installation, packaging | Applicable in reduced form: build from source, no installer | Implemented (source build), uninstall missing | Reviewed, findings recorded | E2: `README.md:58-110`; `autostart.rs:129-209`; `launcher.rs:420-469`; `bin/ui.rs:169` | D-06 | Clean-install test not run |
| 36 Updates, migrations, compatibility | Applicable: persisted config and snapshot, pipe protocol, rebuild-in-place upgrade | Minimal | Reviewed, findings recorded | E2: `daemon.rs:48-54`; `controller.rs:264`, `:1263-1295`, `:1352-1361`; `config.rs:263-333`; `snapshot.rs:66-70`, `:185-194`; `ipc.rs:228`, `:410-470` | D-01, D-03 | No update channel exists, so update authenticity is not applicable |
| 37 Operations and supportability | Applicable in reduced form: one local daemon, log file, CLI status | Implemented | Reviewed, findings recorded | E2: `logging.rs:8`, `:73-93`; `Cargo.toml:54-59`; no `set_hook` anywhere in `src/` | D-04, D-03 | — |
| 38 Cost and operational efficiency | Applicable only to CI minutes; no paid services, hosting or telemetry | n/a | Reviewed, no material findings | E2: `check.yml` runs an uncached LTO release build on both `push` and `pull_request` | Noted in D-08 | Cost is projected, not measured |
| 39 Legal, regulatory, licensing | Applicable: public source repo, permissive dependencies, AI-derived artwork. No personal data leaves the machine, so privacy regulation is not engaged | Missing | Reviewed, findings recorded | E2: no `LICENSE*` file in the tree; `Cargo.toml` has no `license` field; `assets/README.md` QA section | D-02 | Not legal advice; licence families unverified |

## Verification of REVIEW-5 security fixes

| REVIEW-5 # | Status | Evidence |
|---|---|---|
| 1 Pipe identity, ACL and URL allowlist | Landed and complete | Pipe name scoped to session and SID (`ipc.rs:213-234`). Owner-only SDDL `D:(A;;GA;;;<SID>)` (`ipc.rs:236-256`); the server aborts if the descriptor cannot be built (`ipc.rs:492-498`). `FILE_FLAG_FIRST_PIPE_INSTANCE` on the first instance and refusal on `ERROR_ACCESS_DENIED` (`ipc.rs:515-542`). `PIPE_REJECT_REMOTE_CLIENTS` (`ipc.rs:529`). Client opens with `SECURITY_SQOS_PRESENT \| SECURITY_IDENTIFICATION` (`ipc.rs:759-762`) and checks server session and SID before writing (`ipc.rs:798`, `:258-291`). `validate_loopback_ui_url` is applied before ShellExecute (`autostart.rs:52`), before WebView load (`bin/ui.rs:108`, `:118`, `:219`) and on every launcher path (`launcher.rs:128`, `:170`, `:191`). |
| 2 Lock failure | Landed in the paths I checked | Full sleep aborts before blanking when `LockWorkStation` fails (`controller.rs:2151-2159`). `last_lock_error` is set and exposed in status (`controller.rs:830`, `:1504`). The behavioural completeness of the selective path belongs to the controller owner. |
| 6 Credential in host-wide cookie | Landed; residue remains | Single-use, 60-second, 256-bit launch credential (`web_server.rs:38-71`). API token injected into the page only after a successful exchange (`web_server.rs:358-370`), kept in `sessionStorage`, sent as `X-MT-Token` (`app.js:4-17`, `:409`). `?launch=` stripped with `replaceState` (`app.js:19-25`). No `Set-Cookie` is ever emitted: every caller passes `None`. The dead cookie parameter and the `?token=` alias remain (see D-05). |

## Findings

### D-01: Unparsable config.toml is silently replaced by defaults and then overwritten
- Primary audit ID / related IDs: 36 / 37, 06 (owner B)
- Type / severity / confidence / evidence class: Defect / Medium (P2) / high / E2
- Affected requirements, components, platforms and implementation maturity: README "Data locations and backups" and "Settings reference" (hand editing is a supported workflow, `README.md:210`); daemon startup, tray menu, panel save; all platforms; implemented.
- Observed condition: On a parse or validation error the daemon logs one line and continues with `AppConfig::default()` (`daemon.rs:48-54`). Nothing tells the user. The tray menu handlers and the panel save path then call `self.config.save()` (`controller.rs:1263-1295`, `:1381-1386`, `:1439`), which atomically replaces the user's file with defaults plus the one changed value. No backup is kept. `reload_config` on failure also only logs (`controller.rs:1352-1361`).
- Expected condition and source of expectation: A file the user was told to edit and back up must not be destroyed because of one typo or one value a newer or older build rejects. User-data preservation is part of audit area 36.
- Evidence references and reproduction steps (if applicable): Put `settle_timeout_ms = 40000` (rejected by `config.rs:301-306`) or a TOML syntax error in `config.toml`, start the daemon, then toggle wake mode from the tray. By the code path above the file is rewritten with default hotkeys and no custom profiles. Not executed here.
- Impact, likelihood/exposure and preconditions: Loss of all custom hotkeys and profiles. Default global hotkeys (`Ctrl+Alt+M` and others) become active without the user knowing. Likelihood is moderate: hand editing is documented, and any future build that tightens validation or renames an enum value triggers the same path on upgrade.
- Root cause or suspected cause (label uncertainty): Fallback to defaults is treated as a normal loaded state; the controller has no "config invalid" flag.
- Simplest recommended remedy: In `AppConfig::load_or_create_default` (or the daemon's error arm), copy the bad file to `config.toml.invalid-<unix_ms>` before continuing. Add `config_load_error: Option<String>` to `Controller`, set it in `daemon.rs` and `reload_config`, expose it in `DaemonStatus` with `#[serde(default)]`, and show it in the panel's existing alert area and a tray balloon. Clear it on the next successful load or explicit save.
- Alternatives and tradeoffs (when consequential): Refusing all saves while the flag is set is safer but blocks the panel, which is the easiest way to repair settings. The backup copy is enough.
- Dependencies, migration/compatibility risks, relative effort: Adds one optional status field; old clients ignore it. Effort S.
- Acceptance criteria and verification procedure: Unit test: loading an invalid file leaves a `.invalid-*` copy with identical bytes. Unit test: `build_status` carries the error text after a failed load. Playwright test: a mocked status with `config_load_error` renders a persistent alert.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now.
- Limitations / open questions: Whether the panel already surfaces anything for this case was checked only by searching for the log string; no UI path was found.

### D-02: Public repository has no licence and no third-party notices
- Primary audit ID / related IDs: 39 / 32, 34
- Type / severity / confidence / evidence class: Unexpected gap / Medium (P2) / high for the absence, low for legal effect / E2
- Affected requirements, components, platforms and implementation maturity: Whole repository (`github.com/dvortsis/ctrl-dark`, cloned by the README's own instructions at `README.md:64`); missing.
- Observed condition: No `LICENSE`, `COPYING` or `NOTICE` file exists. `Cargo.toml` has no `license` field. The README has no licence section. The built binaries statically link roughly 170 crates. In the local registry cache these are almost all MIT, Apache-2.0 or dual (148), Unicode-3.0 (18, ICU data and `unicode-ident`), with one MPL-2.0 crate (`option-ext`, which on Windows is probably not compiled because `wry` only uses `dirs` on Linux and Apple targets). `webview2-com-sys` (MIT) embeds Microsoft's WebView2 loader, which has its own redistribution terms. `assets/README.md` says the mascot is a vector reconstruction of "the original AI artwork".
- Expected condition and source of expectation: A public repository that invites others to clone and build states the terms. MIT and Apache-2.0 require their notices to accompany binary redistribution.
- Evidence references and reproduction steps (if applicable): `ls` of the repository root; `Cargo.toml:1-5`; licence tally from `~/.cargo/registry/src/*/*/Cargo.toml`.
- Impact, likelihood/exposure and preconditions: Without a licence, others have no permission to use, modify or redistribute the code. The notice obligation is not triggered today because no binary is published; it becomes real the moment a release artefact is uploaded.
- Root cause or suspected cause (label uncertainty): Never decided.
- Simplest recommended remedy: The owner chooses a licence (MIT OR Apache-2.0 matches the dependency tree and adds no obligations) or states "all rights reserved, personal use" explicitly. Add the file, set `license` in `Cargo.toml`, add a one-paragraph README section that also states who owns the mascot artwork and how it was produced. Before any binary release, generate `THIRD-PARTY-NOTICES` with `cargo about` or `cargo deny` and ship it beside the executables.
- Alternatives and tradeoffs (when consequential): Leaving the repo unlicensed is legitimate for a personal tool but should be stated, not implied.
- Dependencies, migration/compatibility risks, relative effort: Owner decision. Effort XS for the file, S for generated notices.
- Acceptance criteria and verification procedure: `LICENSE` present; `cargo metadata` shows a licence; `cargo deny check licenses` passes against an allow-list.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Decision required. I cannot choose the licence for the owner.
- Limitations / open questions: Not legal advice. Copyright status of AI-derived artwork varies by jurisdiction. Licence families are unverified.

### D-03: No version identity in binaries, IPC, log or persisted files
- Primary audit ID / related IDs: 36 / 37, 34
- Type / severity / confidence / evidence class: Design risk / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: All four executables, `DaemonStatus`, `daemon.log`, `config.toml`, `last-known-good.json`; implemented without versioning.
- Observed condition: `build.rs:42` writes a resource script containing only `1 ICON`, so the executables have no VERSIONINFO. Only the CLI exposes a version (`cli.rs:29`). The daemon's start line does not include one (`daemon.rs:46`). `DaemonStatus` has no version field (`ipc.rs:435-455`). The pipe name carries a hand-maintained `v1` (`ipc.rs:228`). `AppConfig` and `TopologySnapshot` have no schema version (`config.rs:263-277`, `snapshot.rs:66-70`). A snapshot that fails to parse is dropped without any log entry (`controller.rs:264`, `unwrap_or(None)`). Cargo version is `0.1.0` and there is no changelog or tag.
- Expected condition and source of expectation: After a rebuild, a user or a bug report must be able to tell which build is running and whether the CLI, UI and daemon match. The README already acknowledges that a running daemon survives rebuilds (`README.md:385`).
- Evidence references and reproduction steps (if applicable): As cited.
- Impact, likelihood/exposure and preconditions: A stale daemon keeps running after `cargo build --target-dir` or a partial copy. A newer CLI then gets "Invalid IPC request JSON" for any new command, with no hint that versions differ. Log files cannot be tied to a commit. A future snapshot field added without `#[serde(default)]` silently discards the saved layout.
- Root cause or suspected cause (label uncertainty): Versioning was never needed for a single build.
- Simplest recommended remedy: (1) Add `pub version: String` with `#[serde(default)]` to `DaemonStatus`, filled from `env!("CARGO_PKG_VERSION")`; print it in `monitor-toggle status` and warn when it differs from the CLI's own. (2) Log the version in the daemon start line. (3) Extend the `.rc` text in `build.rs` with a `VERSIONINFO` block built from `CARGO_PKG_VERSION`. (4) Replace `unwrap_or(None)` at `controller.rs:264` with a match that logs the parse error. (5) Start a `CHANGELOG.md`.
- Alternatives and tradeoffs (when consequential): A build hash from `git rev-parse` in `build.rs` gives exact identity but adds a git dependency to the build; the crate version is enough if it is bumped per change.
- Dependencies, migration/compatibility risks, relative effort: Optional field is backward compatible. Effort S.
- Acceptance criteria and verification procedure: Unit test round-trips `DaemonStatus` JSON with and without `version`. Manual: executable Properties shows the version; `daemon.log` first line shows it.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Before release.
- Limitations / open questions: Schema version fields for config and snapshot are optional at this size; logging the snapshot parse failure is the part that matters.

### D-04: Daemon panics abort the process without a log line
- Primary audit ID / related IDs: 37 / 08 (owner B)
- Type / severity / confidence / evidence class: Unexpected gap / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: `monitor-toggled.exe`, `monitor-toggle-ui.exe`; implemented.
- Observed condition: The release profile sets `panic = "abort"` (`Cargo.toml:59`). The daemon is a windowless subsystem binary (`daemon.rs:1`), so the default panic message goes nowhere. No `std::panic::set_hook` exists in `src/`. There are reachable `expect` and index operations on daemon threads (for example `web_server.rs:584`, `:741`, `ipc.rs:602`).
- Expected condition and source of expectation: The README sends users to `daemon.log` for diagnosis (`README.md:348`). A crash should leave a record there.
- Evidence references and reproduction steps (if applicable): `grep -rn "set_hook" src` returns nothing.
- Impact, likelihood/exposure and preconditions: If the daemon panics while displays are disabled, the tray icon vanishes and the log ends mid-operation with no cause. Diagnosis depends on Windows Error Reporting.
- Root cause or suspected cause (label uncertainty): Not considered.
- Simplest recommended remedy: In `daemon.rs` immediately after `logging::init`, install `std::panic::set_hook(Box::new(|info| logging::error(format!("PANIC: {info}"))))`. The hook runs before the abort. Do the same in `bin/ui.rs` if logging is initialised there.
- Alternatives and tradeoffs (when consequential): None needed.
- Dependencies, migration/compatibility risks, relative effort: `logging::log` takes a mutex; if the panic happens while that mutex is held on the same thread the hook would block. Use `try_lock` in a small `logging::log_panic` helper to avoid that. Effort XS.
- Acceptance criteria and verification procedure: A test that installs the hook against a temp log path, triggers `catch_unwind` on a panicking closure, and asserts the log contains `PANIC`.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now.
- Limitations / open questions: Whether to attempt display recovery on panic is a reliability question for the controller owner.

### D-05: Security hardening gaps (no exploit path found)
- Primary audit ID / related IDs: 07
- Type / severity / confidence / evidence class: Security/privacy risk / Low (P3) / medium / E2; each item is a hardening gap, not a confirmed vulnerability
- Affected requirements, components, platforms and implementation maturity: `web_server.rs`, `ipc.rs`, `bin/ui.rs`, `launcher.rs`; implemented.
- Observed condition:
  1. Token comparisons use ordinary equality: API token at `web_server.rs:429`, launch token at `web_server.rs:65`.
  2. The pre-fix `?token=` query alias is still accepted by the server (`web_server.rs:427`), the URL validator (`ipc.rs:328`) and the page script (`app.js:20-22`). `write_response` still has a `set_cookie` parameter that no caller uses (`web_server.rs:1217`, `:1239-1241`).
  3. The WebView has a navigation allowlist (`bin/ui.rs:179`) but no new-window handler. In `wry 0.58.1` a missing handler leaves WebView2's default popup behaviour in place (`wry-0.58.1/src/webview2/mod.rs:817-823`); a popup is not covered by the navigation handler.
  4. Shortcut creation runs `Command::new("powershell.exe")` by bare name (`launcher.rs:386`). Rust's Windows process lookup tries the application's own directory before System32.
  5. The CSP allows `style-src 'unsafe-inline'` (`web_server.rs:1235`). `index.html` has no `style=` attribute or `<style>` element, and `app.js` only sets styles through the CSSOM (`app.js:604-634`), which CSP does not restrict.
- Expected condition and source of expectation: Least privilege and removal of unused credential surface; README claims "strict Content Security Policy" and exact-origin navigation (`README.md:186`).
- Evidence references and reproduction steps (if applicable): As cited. No reproduction attempted.
- Impact, likelihood/exposure and preconditions: (1) A timing attack on a 256-bit token over loopback is not practical; this is a cheap correctness fix. (2) Dead surface that a later change could reactivate. (3) Needs script execution or a `target=_blank` link in the page; neither exists today and the CSP blocks injected script. (4) Needs write access to the executable folder, which already implies full compromise of the app. (5) Only matters if an HTML injection sink is ever added.
- Root cause or suspected cause (label uncertainty): Leftovers from the REVIEW-5 rework and library defaults.
- Simplest recommended remedy:
  1. Add a small `fn ct_eq(a: &[u8], b: &[u8]) -> bool` (length check, then XOR-fold) and use it at both sites.
  2. Remove the `token` alias from all three places, drop the `set_cookie` parameter, and update the test at `ipc.rs:941`.
  3. Add `.with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)` in `bin/ui.rs` (confirm the exact signature against wry 0.58 docs).
  4. Build the path from `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`, falling back to the bare name only if `SystemRoot` is unset.
  5. Change the directive to `style-src 'self'` and run the Playwright suite against the real server headers once.
- Alternatives and tradeoffs (when consequential): Item 4 could instead use the `IShellLinkW` COM interface directly and remove the PowerShell dependency, at the cost of more unsafe code. Not justified now.
- Dependencies, migration/compatibility risks, relative effort: Item 5 could break a style injected by a test helper; verify. Effort S in total.
- Acceptance criteria and verification procedure: Unit tests for `ct_eq`; `validate_loopback_ui_url("…/?token=ab")` is rejected; existing launch-exchange test still passes; manual check on Windows that shortcut install still works and the panel renders unchanged.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now (all are small).
- Limitations / open questions: Item 3's default popup behaviour was read from library source, not observed.

### D-06: No uninstall path; autostart reports enabled when its target is missing
- Primary audit ID / related IDs: 34 / 32
- Type / severity / confidence / evidence class: Unexpected gap / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: README install steps, `autostart.rs`, `launcher.rs`; install implemented, uninstall absent.
- Observed condition: The README installs a Run value and two shortcuts that point at absolute paths inside `target\release\` (`README.md:96-103`; `autostart.rs:151-165`; `launcher.rs:428`). There is no uninstall section and no single command to undo it. Artefacts left behind: `HKCU\…\Run\CtrlDark` (and legacy `MonitorToggle`), `Ctrl + Dark.lnk` in Start Menu and Desktop, `%APPDATA%\monitor-toggle\`, `%LOCALAPPDATA%\monitor-toggle\` including the `webview2` profile directory (`bin/ui.rs:169`), which the README's data table omits. `is_enabled` only checks that the Run value exists (`autostart.rs:145-148`), so after `cargo clean` or moving the folder the panel still shows autostart as on while Windows silently starts nothing.
- Expected condition and source of expectation: Audit area 34 includes uninstall cleanup; the README's data table presents itself as the list of files the app writes.
- Evidence references and reproduction steps (if applicable): As cited.
- Impact, likelihood/exposure and preconditions: Stale Run entry and dead shortcuts after the build folder is removed; a user who wants the tool gone has to find five locations by hand.
- Root cause or suspected cause (label uncertainty): The build directory doubles as the install directory.
- Simplest recommended remedy: Add a README "Uninstall" section with the exact commands (`daemon stop`, `autostart disable`, `shortcut remove --start-menu --desktop`, delete the two data folders) and add the `webview2` folder to the data table. In `collect_state`, treat autostart as on only when the stored command's executable exists, or return a third "broken" state and show it. Recommend in the README copying the four executables to a stable folder before enabling autostart.
- Alternatives and tradeoffs (when consequential): A `monitor-toggle uninstall [--purge]` subcommand is a reasonable enhancement but not required.
- Dependencies, migration/compatibility risks, relative effort: Effort S.
- Acceptance criteria and verification procedure: Unit test for a helper that extracts the executable path from a quoted Run command; README section reviewed against the artefact list above.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Before release.
- Limitations / open questions: None.

### D-07: Documentation drift in README and assets/README.md
- Primary audit ID / related IDs: 32
- Type / severity / confidence / evidence class: Defect / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: `README.md`, `assets/README.md`, source doc comments; implemented.
- Observed condition:
  1. `README.md:54` gives the pipe as `\\.\pipe\monitor-toggle-v1`; the real name is session- and SID-scoped (`ipc.rs:228`), as `README.md:187` says.
  2. `README.md:195` says "these two per-user files" above a table of four.
  3. `README.md:188` says the app "never connects outside `127.0.0.1`". That is true of the project's code. The WebView2 runtime and the default-browser fallback are Microsoft or third-party components with their own network behaviour.
  4. `assets/README.md` describes files that are not in the repository: `requirements.txt`, `manifest.json`, `build.log`, `icons/taskbar.ico`, sleeping/disabled/alert tray icons, mascot variation PNG/SVG sets, and an "installer" use. Its rebuild instructions cannot be followed as written.
  5. Doc comments still name `MonitorToggle.exe` (`launcher.rs:50`, `:419`); the binary is `CtrlDark.exe`.
  6. No `SECURITY.md`, `CONTRIBUTING.md` or `CHANGELOG.md`. For a personal project only the changelog has practical value (see D-03).
- Expected condition and source of expectation: README is the stated requirements source of truth.
- Evidence references and reproduction steps (if applicable): As cited; `ls assets/*/`.
- Impact, likelihood/exposure and preconditions: Misleads anyone scripting against the pipe name or trying to rebuild the artwork; weakens the precision of the privacy statement.
- Root cause or suspected cause (label uncertainty): `assets/README.md` was written for a larger asset package than was committed.
- Simplest recommended remedy: Fix items 1, 2 and 5 in place. Reword item 3 to "Ctrl + Dark's own code makes no network connections outside `127.0.0.1`; the WebView2 runtime is a Microsoft component governed by its own settings." Trim `assets/README.md` to the files that exist, or add `assets/requirements.txt` and state which outputs are intentionally not committed.
- Alternatives and tradeoffs (when consequential): None.
- Dependencies, migration/compatibility risks, relative effort: Effort XS.
- Acceptance criteria and verification procedure: Every path named in either README exists in the tree; a grep for `monitor-toggle-v1` outside the scoped form returns nothing in docs.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now.
- Limitations / open questions: Naming drift between `monitor-toggle` (crate, pipe, data folder) and "Ctrl + Dark" (product) is consistent and documented; renaming would need a data migration and is not recommended.

### D-08: CI and supply-chain governance gaps
- Primary audit ID / related IDs: 31 / 29, 38
- Type / severity / confidence / evidence class: Design risk / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: `.github/workflows/check.yml`; implemented.
- Observed condition: Actions are referenced by mutable tags (`actions/checkout@v4`, `dtolnay/rust-toolchain@stable`, `actions/setup-node@v4`, `actions/upload-artifact@v4`; `check.yml:14-29`). The toolchain floats on `stable` with `-D warnings`, and there is no `rust-toolchain.toml` or `rust-version`, so a new Clippy lint can fail an unchanged commit. No Dependabot or Renovate config and no `cargo audit`/`cargo deny` step exist. No Cargo cache, so the LTO release build runs cold each time. The workflow triggers on both `push` and `pull_request` with no `concurrency` group, so a PR branch runs twice. No job uploads the release executables. Working well: `permissions: contents: read`, `--locked` on every cargo step, `npm ci --ignore-scripts`, exact npm versions with integrity hashes, lockfile committed with checksums for all 278 registry crates.
- Expected condition and source of expectation: Reproducible gates and timely dependency advisories for a project that installs a low-level keyboard hook.
- Evidence references and reproduction steps (if applicable): `check.yml:1-33`; `.github/` contains only `workflows/`.
- Impact, likelihood/exposure and preconditions: Spurious CI failures on toolchain releases; advisories in `wry`, `tao`, `webview2-com`, `toml` or `serde_json` go unnoticed; wasted CI minutes. The tag-pinning risk is limited because the job has read-only permissions and no secrets.
- Root cause or suspected cause (label uncertainty): Minimal initial workflow.
- Simplest recommended remedy: Add `.github/dependabot.yml` for `cargo`, `npm` and `github-actions` (weekly). Add `rust-toolchain.toml` pinning a specific stable release with `rustfmt` and `clippy`, and set `rust-version` in `Cargo.toml`. Add `Swatinem/rust-cache`. Restrict `push` to `main` and add `concurrency: { group: ${{ github.ref }}, cancel-in-progress: true }`. Add a `cargo deny check advisories licenses` step (or `cargo audit`). Upload `target/release/*.exe` as a workflow artefact on success. Pin third-party actions to commit SHAs once Dependabot is in place to maintain them.
- Alternatives and tradeoffs (when consequential): SHA pinning without Dependabot creates stale pins; do them together or not at all.
- Dependencies, migration/compatibility risks, relative effort: `cargo deny` needs the licence decision from D-02 for its allow-list. Effort S.
- Acceptance criteria and verification procedure: A PR produces one workflow run, restores a cache, and shows an advisories step; Dependabot opens its first PR.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now for Dependabot, toolchain pin and cache; the rest before release.
- Limitations / open questions: Branch protection and required checks could not be inspected. Advisory status of the current lockfile was not checked live.

### D-09: Two unused windows-sys features
- Primary audit ID / related IDs: 29
- Type / severity / confidence / evidence class: Optimization / Optional (P4) / medium / E2
- Affected requirements, components, platforms and implementation maturity: `Cargo.toml:44`, `:49`.
- Observed condition: `Win32_System_Console` and `Win32_System_SystemServices` are enabled but no source file references `Console` or `SystemServices`. All other listed features have at least one use. The other direct dependencies (`clap`, `serde`, `serde_json`, `toml`, `tao`, `wry`) are all used.
- Expected condition and source of expectation: Minimal feature set.
- Evidence references and reproduction steps (if applicable): `grep -rn "Console\|SystemServices" src` returns nothing.
- Impact, likelihood/exposure and preconditions: Slightly longer compile; no runtime effect.
- Root cause or suspected cause (label uncertainty): Leftover from removed code.
- Simplest recommended remedy: Delete the two lines and let the parent's `cargo check` confirm. A type from one module can require another module's feature, so restore a line if the check fails.
- Alternatives and tradeoffs (when consequential): None.
- Dependencies, migration/compatibility risks, relative effort: XS.
- Acceptance criteria and verification procedure: `cargo clippy --locked --all-targets -- -D warnings` passes.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now if the check passes; otherwise drop.
- Limitations / open questions: Not compiled by me.

### D-10: ARM64, WebView2-absent and missing-environment behaviour is unverified
- Primary audit ID / related IDs: 33 / 34
- Type / severity / confidence / evidence class: Validation gap / Low (P3) / medium / E4
- Affected requirements, components, platforms and implementation maturity: README platform statement (`README.md:40-42`), `build.rs`, `config.rs`, `launcher.rs`, `bin/ui.rs`.
- Observed condition:
  1. The README says "Windows 10 or Windows 11" and does not mention CPU architecture. CI builds only on `windows-latest` x64. Nothing in the source is x64-specific that I could find, and the dependencies publish ARM64 support, but there is no build or run evidence for `aarch64-pc-windows-msvc`.
  2. If `rc.exe` is not found, `build.rs` prints a warning and produces executables with no icon (`build.rs:29-32`). Cargo does not fail on build-script warnings, so CI would not notice. The fallback search looks only in `…\x64\rc.exe` (`build.rs:90`).
  3. The WebView2 fallback (`bin/ui.rs:83-86`) has no automated or recorded manual test. By reading, a failed `build()` leaves the launch credential unused, so the browser fallback should work.
  4. `config_dir` and `start_menu_shortcut_path` fall back to the relative path `.` when `APPDATA` is unset (`config.rs:335-340`, `launcher.rs:238-241`). Config or a `Microsoft\Windows\Start Menu` tree would then be created under the current directory.
  5. Building on a non-Windows host fails with raw `std::os::windows` errors; there is no `compile_error!` with a clear message. About 100 of the 279 locked packages are for other operating systems and are never compiled for Windows.
- Expected condition and source of expectation: Each supported target has test evidence or a documented limitation (audit area 33).
- Evidence references and reproduction steps (if applicable): As cited.
- Impact, likelihood/exposure and preconditions: An ARM64 user (Surface, Snapdragon laptops) has no stated support position. Item 4 needs a stripped environment, which is rare for an interactive session.
- Root cause or suspected cause (label uncertainty): Single-machine development.
- Simplest recommended remedy: State in the README "Tested on Windows 11 x64; ARM64 and Windows 10 are expected to work but untested", or add `cargo build --release --locked --target aarch64-pc-windows-msvc` to CI as a compile-only job. In `build.rs`, fail the build when `CI` is set and `rc.exe` is missing. Replace the `"."` fallbacks with an error return. Add `#[cfg(not(windows))] compile_error!("Ctrl + Dark builds only for Windows targets");` to `lib.rs`. Record one manual WebView2-absent test in the README's validation notes.
- Alternatives and tradeoffs (when consequential): `SHGetKnownFolderPath` is more correct than environment variables under folder redirection but adds FFI; only worth it if redirection is a real use case.
- Dependencies, migration/compatibility risks, relative effort: Changing `config_dir` to return `Result` touches several callers; a smaller change is to fall back to `USERPROFILE\AppData\Roaming` and only then error. Effort S.
- Acceptance criteria and verification procedure: CI shows an ARM64 compile job or the README states the limitation; a non-Windows `cargo check` prints the single clear error.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Before release; the README statement can be made now.
- Limitations / open questions: All items are inferred from source.

## Positive assurances (leave as they are)

- **Loopback HTTP boundary.** Bound to `127.0.0.1:0` (`web_server.rs:166`). `Host` must equal the socket's own `127.0.0.1:<port>` and `Origin`, when present, must match exactly (`web_server.rs:408-423`). This defeats DNS rebinding. Every `/api/*` route requires the custom `X-MT-Token` header, which a cross-origin page cannot send without a preflight the server never grants. An unauthenticated caller can fetch only static assets and a token-less index page.
- **Request framing.** 16 KiB header cap, 1 MiB body cap, 5-second absolute deadline, duplicate singleton headers and `Transfer-Encoding` rejected, eight concurrent connections (`web_server.rs:189`, `:277-350`). Static assets are matched by exact path from `include_str!`; there is no filesystem path handling to traverse.
- **Token generation.** 32 bytes from `BCryptGenRandom` with the system-preferred RNG, failure propagated (`web_server.rs:232-249`).
- **Response headers.** `no-store`, `no-referrer`, `nosniff`, `X-Frame-Options: DENY`, CSP with `script-src 'self'`, `frame-ancestors 'none'`, `base-uri 'none'` on every response (`web_server.rs:1228-1236`).
- **No DOM XSS sinks.** `app.js`, `index.html` and `theme.js` contain no `innerHTML`, `insertAdjacentHTML`, `outerHTML`, `document.write`, `eval` or `new Function`. Monitor EDID names and profile labels can only reach the DOM as text.
- **Launch credential never on a command line for the native window.** `monitor-toggle-ui.exe` is spawned without arguments and fetches its URL over the authenticated pipe (`autostart.rs:39-46`, `bin/ui.rs:104-109`). The CLI does not print the URL.
- **Named pipe.** As listed under REVIEW-5 #1. Messages are capped at 1 MiB with deadlines on every read and write (`ipc.rs:605`, `:658-706`). Requests deserialize into a closed tagged enum.
- **PowerShell invocation.** The script is a constant; every variable value (paths, arguments, description) is passed through environment variables, not interpolated into the command text (`launcher.rs:385-403`). No injection path through paths or `APPDATA`.
- **Run value quoting.** The executable path is quoted and the only argument is a constant (`autostart.rs:154`, `:164`).
- **Keyboard hook.** Installed only while displays are in hotkey-only sleep. It keeps a set of currently held virtual-key codes and Esc timestamps in memory and writes nothing about keys to the log or disk (`input_guard.rs:322-398`). It fails open if either hook cannot be installed (`input_guard.rs:161-162`).
- **Logging.** No token, launch URL, SID or window title is logged. The log lives under `%LOCALAPPDATA%` (user-only by default ACL) and is capped at about 2 MiB across two files (`logging.rs:8`, `:80-86`).
- **Release WebView.** DevTools are off in release builds because `wry`'s `devtools` feature is not enabled and `default-features = false` (`Cargo.toml:32`; `wry-0.58.1/src/lib.rs:874-876`).
- **Dependency hygiene.** Lockfiles committed, all registry sources with checksums, no git or path dependencies, `--locked` and `npm ci --ignore-scripts` in CI, least-privilege workflow token.
- **Atomic persistence.** Config and snapshot are written through a temp file, `sync_all`, and `MoveFileExW` with write-through (`win_util.rs:9-60`).

## Cross-domain notes

- **To B (config, error handling, reliability):** D-01 and D-04 touch your areas. `panic = "abort"` means any panic on an HTTP or IPC thread ends the whole daemon; the `.expect("controller lock")` calls in `web_server.rs` cannot fire from poisoning under abort, but index and `expect` sites such as `web_server.rs:741` deserve a look for reachability from authenticated input.
- **To B or C (performance):** `logging::log` reopens the file and stats it on every line (`logging.rs:80-89`). `install_shortcuts` runs PowerShell synchronously on an HTTP connection thread (`web_server.rs:1154-1160`); it does not hold the controller lock, so it only delays that one response.
- **To A (requirements, architecture):** There is no plan or roadmap file. D-02, D-03, D-06 and D-08 are the natural first entries of a release checklist if the owner wants one.
- **To C (tests):** No test exercises the real server's headers together with the real page; the Playwright suite uses mocked routes, so the CSP is never applied during UI tests. Dropping `'unsafe-inline'` (D-05 item 5) should be checked against the real daemon once.
- **Other local users.** The HTTP port is reachable by any account on the machine. They can hold the eight connection slots for 5 seconds at a time and deny the panel, nothing more. Named mutexes and the focus event use `Local\` names with default security; a process in the same session can pre-create them and stop the daemon or launcher from starting. Both need code already running as the user or in the user's session, so I recorded them here rather than as findings.

## Blockers

None for this static review. Runtime confirmation of D-05 item 3, D-10 and the uninstall steps needs a Windows machine.
