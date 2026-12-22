# Ctrl + Dark plan

Last updated 22 December 2026, after the [sixth audit](audit-2026-12-22/FINAL_AUDIT_REPORT.md). This file is the single list of remaining work. Finding numbers (`F-0xx`) refer to that audit; earlier reviews are in `REVIEW.md` to `REVIEW-5.md` and all of their findings are closed.

## Where things stand

- Every README feature is implemented. Nothing is stubbed.
- The sixth audit found 35 items. 20 are fixed, 9 partly fixed, 5 open, 1 deferred.
- No fix in the display, lock or hot-plug paths has been checked on real monitors yet. That is step 1.

## 1. Verify on hardware (next)

Run [RELEASE-CHECKLIST.md](RELEASE-CHECKLIST.md) on the dock and monitors and record the results there. It covers the audit fixes and the three commits made after REVIEW-5 (`c910d21`, `c210270`, `c798a8b`), which no review has exercised at runtime. A failed row becomes a new item here before anything else.

## 2. Make the emergency unlock independent of the main thread (F-009)

Esc x3 and the wake hotkey only post a message to the daemon window. If that thread stalls while input is blocked, nothing releases the hooks.

- [ ] Experiment: log nested entries into `daemon_wndproc` while switching theme and hot-plugging. Record whether nesting ever happens.
- [ ] Add a self-release timer on the input-guard thread (unhook 2 s after an unlock request that was not served).
- [ ] If nesting was seen, re-post re-entrant messages instead of taking the controller lock.

Done when Esc x3 restores input within 2.5 s with the main thread deliberately stalled.

## 3. Test seams before more state-machine changes

Four of the last six code commits fixed lock or hot-plug state bugs. Add the seams first.

- [ ] Extract and test `classify_key` (Esc x3 window, held keys, hotkey match) in `input_guard.rs` (F-010).
- [ ] Extract and test `select_bounce_keys` in `recovery.rs` and `next_phase` for `on_worker_done` (F-010).
- [ ] Return a typed error with the Win32 code from the CCD calls; remove `contains("error 5")` (F-016).
- [ ] Re-arm the settle timer when a re-enforcement is skipped for cooldown (F-014b).
- [ ] Keep a hot-plug baseline separate from the tray menu cache (F-014c).
- [ ] Retry the hard-bounce restore up to three times (F-023).

## 4. Owner decisions (settled 22 December 2026)

All five were decided and implemented. Each still needs its hardware row in the release checklist.

| Decision | Outcome | Finding |
|---|---|---|
| Licence | MIT. `LICENSE` and a generated `THIRD-PARTY-NOTICES.md` added | F-011 |
| Resume while monitors are selectively off | They stay off; resume recovery is skipped in `SelectiveOff` (checklist row 20) | F-019 |
| Unlock wake when nothing is asleep | Code kept; README now says it runs on every unlock | F-014d |
| Per-monitor DPI awareness | Daemon declares per-monitor v2 at start (checklist row 21) | F-015 |
| Stable display order | Internal first, then name, then key; a full `stable_key` matches exactly (checklist row 22) | F-012 |

## 5. Snapshot safety and diagnostics

- [ ] Skip automatic snapshot capture for a few seconds after wake, resume or unlock; confirm the period on the dock (F-008).
- [ ] Log files for the CLI, launcher and UI host; show a message box when the UI host cannot start (F-021).
- [ ] Version in `status`, in the saved snapshot and in `config.toml` (F-021).

## 6. Documentation, hardening and CI

- [ ] Test that the README's default `config.toml` block equals the generated template; document `config path|init` and `launch`; state that `always_bounce_monitors` is file-only or add a field; trim `assets/README.md` (F-030).
- [ ] Remove the legacy `?token=` alias and the unused cookie parameter; deny new windows in the WebView; resolve `powershell.exe` from System32; tighten `style-src` after checking against real response headers (F-031).
- [ ] Pin actions to commit SHAs and the toolchain to a release; add a cache, an advisory check and an upload of the built executables; add a non-blocking smoke step that starts the daemon and runs `status` (F-033, F-017).
- [ ] Replace `waitForTimeout` in the browser suite with request waits; load the fixture from a file that a Rust test also deserialises (F-022).
- [ ] `monitor-toggle uninstall` or a README section that removes the Run key, shortcuts and data folders (F-032).
- [ ] Check the default-browser fallback on a machine without WebView2; state ARM64 as untested or add a build job (F-034).
- [ ] Print a note when `--mode hotkey-only` is ignored because lock-on-sleep is on (F-027).
- [ ] One Narrator pass over the control panel (F-028).

## 7. Release (only if you want to distribute it)

Needs steps 1 and 2 and the licence decision.

- [ ] Version scheme and changelog.
- [ ] Tagged GitHub release with the four executables built by CI.
- [ ] Optional: code signing, winget.

## Not planned

Recorded so they are not rediscovered: splitting `controller.rs`, replacing the hand-written HTTP server or pipe protocol, a daemon-side preview timer, per-display turn-on, idle or scheduled triggers, a reserved-shortcut list, and the optional clean-ups in F-035. None has a demonstrated benefit yet.
