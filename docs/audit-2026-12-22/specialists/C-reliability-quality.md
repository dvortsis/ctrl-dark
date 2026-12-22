# Specialist C — Performance, reliability and quality

- **Baseline:** AUD-2026-12-22, revision `c798a8b` (branch `claude/project-thread-zazp4l` == `main`), clean tree.
- **Execution mode:** Completed / pre-release. Single-user Windows utility built from source. No telemetry, incident or production data exists.
- **Assigned IDs:** 10, 18, 19, 20, 22, 23, 24, 25, 26, 35, 40, 41, 48, 55.
- **Method:** Static inspection only (evidence class E2 unless stated). The crate is Windows-only and I ran no cargo, npm or npx commands, as instructed. One E1 item comes from a Playwright artifact already on disk from the parent's run.
- **Scope inspected:**
  - Read in full or in all substantive parts: `src/controller.rs`, `src/input_guard.rs`, `src/logging.rs`, `src/display/recovery.rs`, `src/display/ddc.rs`, `src/window_restore.rs`, `src/bin/daemon.rs`, `src/bin/launcher.rs`.
  - Read in the relevant parts: `src/ipc.rs` (guard, server, I/O, client, tests), `src/web_server.rs` (server, framing, state, save, actions), `src/display/snapshot.rs` (capture, save, load, verify, plan, apply), `src/display/ccd.rs` (query, deactivate, retrain), `src/config.rs` (load, save, defaults), `src/launcher.rs`, `src/bin/cli.rs`, `src/bin/ui.rs`, `src/hotkey.rs`, `src/tray.rs`, `src/win_util.rs`, `src/ui/app.js` (fetch and polling only).
  - Tests and delivery: all `#[cfg(test)]` module inventories, `tests/ui/control-panel.spec.js`, `playwright.config.js`, `.github/workflows/check.yml`, `README.md`, `docs/REVIEW*.md`, `git log`, and `git show --stat` for `c910d21`, `c210270`, `c798a8b`.
- **Exclusions:** No hardware, no Windows runtime, no measurements. UI rendering, accessibility, security controls and licensing belong to other specialists. I read `D-security-delivery.md` finding titles only, to avoid duplicates.
- **Commands run:** read-only `git log`, `git show --stat`, `git diff --stat`, `grep`, `awk`, `sed`. Nothing in the repository was changed except this file.

## Summary

The concurrency design is sound for the scale. One worker thread serialises display mutations, operation IDs discard stale completions, and every thread and connection pool is capped. The REVIEW-5 fixes in my areas are present (list under Positive assurances).

The material risks are in state combinations that the pure-logic tests do not reach:

1. **C-01 (P1):** In the default `hotkey_only` mode, a session lock or system resume that arrives while monitors are off leaves the daemon in `LockedOff`. It then re-sleeps the displays every time they wake at the sign-in screen. The README says input locking stands down during session lock; the code does not do that for this path.
2. **C-02 (P2):** The Esc×3 failsafe depends on the daemon's main thread and the controller mutex. If either stalls while the guard is armed, input stays blocked.
3. **C-03 (P2):** `RecoveryFailed` has no in-app exit when the saved layout cannot be matched. Sleep is refused and Capture Snapshot is refused.
4. **C-04 (P2):** Automatic snapshot capture replaces the saved layout whenever the live monitor count is equal or higher, including while the console display is off or just after an unlock that skipped recovery. No previous generation is kept.
5. **C-05 (P2):** The three safety invariants are tested only through planners. The Esc×3 counter, bounce target selection, phase transitions and snapshot policy call sites have no tests.

No performance finding is raised: nothing was measured, and nothing in the code suggests a bottleneck at this scale.

## Coverage

| audit_id | applicability | maturity | disposition | evidence | findings | limitations |
|---|---|---|---|---|---|---|
| 10 Testing and QA | Applicable | Implemented: 90 Rust unit tests (count of `#[test]`), 30 Playwright cases incl. 8 axe runs, Windows CI | Reviewed, findings recorded | Test inventories in all `src` modules; `tests/ui/control-panel.spec.js`; `playwright.config.js`; `check.yml` | C-05, C-06, C-11 | Tests not executed by me. Rust tests cannot run on Linux. |
| 18 Performance | Applicable, small | Implemented with stage timings in logs and a `bench` command (`src/bin/cli.rs:523-660`) | Partially reviewed | Timing instrumentation in `recovery.rs:192-446`, `controller.rs:2180-2236`; UI poll `app.js:1775` | C-13 (optional only) | No measurements possible here. No targets or recorded baselines exist in the repo. |
| 19 Scalability | Applicable, minimal. Scale is monitors (≤ ~16), profiles, 4 pipe clients, 8 HTTP connections, one user | Implemented | Reviewed, no material findings | Caps at `ipc.rs:472`, `web_server.rs:189`, `ddc.rs:35`, `window_restore.rs:224`; O(n²) matching over n monitors in `snapshot.rs:313-372` | — | Profile count has no explicit cap; it is bounded indirectly by the 1 MiB body limit. Tray IDs collide only above 1000 monitors (`tray.rs:46-47`). |
| 20 Resource management | Applicable | Implemented | Reviewed, findings recorded | Thread inventory: main, `display-worker`, `ipc-server` + ≤4 clients, `web-ui-server` + ≤8 connections, `input-guard`, ≤8 DDC workers, ≤8 scoped restore threads. Handles closed in `ipc.rs:381-391`, `608-656`; icons in `tray.rs:333-351` | C-02 | Hook timeout and message re-entrancy need a Windows run. |
| 22 Retrieval and caching | Applicable, minimal. No CCD cache exists by design | Implemented | Reviewed, no material findings | `web_server.rs:579-598` (two CCD queries per poll), `app.js:426-461` (single-flight, hidden-aware 1.5 s poll) | C-04 (snapshot staleness), C-13 | — |
| 23 Storage lifecycle | Applicable, small | Implemented | Reviewed, findings recorded | `logging.rs:80-89` (1 MiB + one backup), `win_util.rs:9-60` (atomic write), `launcher.rs:226-236` (icon compare-then-write) | C-04, C-13 | Full-disk behaviour reasoned, not exercised: log writes fail silently; snapshot and config saves return errors. |
| 24 Edge cases | Applicable | Implemented | Reviewed, findings recorded | Scenario table below | C-01, C-03, C-07, C-08 | Windows message ordering at lock and resume is inferred (E4). |
| 25 Fault tolerance and recovery | Applicable | Implemented | Reviewed, findings recorded | `controller.rs:791-933`, `1563-1588`, `2133-2387`; `recovery.rs:467-521`; `daemon.rs:138-151` | C-01, C-02, C-03, C-12 | No fault injection run. |
| 26 Backup / DR | Applicable at file scale only: `config.toml`, `last-known-good.json` | Partially implemented: atomic writes, no previous generation | Reviewed, findings recorded | `win_util.rs:9-60`, `controller.rs:264-275`, `snapshot.rs:185-194` | C-04, C-10; see also D-01 | — |
| 35 Observability | Applicable | Implemented for the daemon only | Reviewed, findings recorded | `logging.rs`; 76 `logging::` call sites; no token, URL or SID in any logged string (grep) | C-09, C-10; see also D-03, D-04 | Log usefulness judged from format strings, not real logs. |
| 40 Release qualification | Applicable as future gate | Partial: CI gates exist; hardware qualification never recorded | Reviewed, findings recorded | `check.yml`; "validation limits" sections of `docs/REVIEW.md:52-56`, `REVIEW-2.md:35-39`, `REVIEW-5.md:51` | C-06 | — |
| 41 End-to-end integration | Applicable | Implemented | Reviewed, findings recorded | Traced launcher → daemon → pipe → HTTP → UI (`launcher.rs:112-219`, `daemon.rs:95-128`, `ui.rs:104-109`); CLI ↔ daemon (`cli.rs:204-431`); hotkey → controller → worker → display (`daemon.rs:180-212`, `controller.rs:456-789`, `2133-2387`) | C-06, C-09 | Not executed. |
| 48 Defect history | Applicable | 10 commits over 3 days, 5 review documents | Reviewed, findings recorded | `git log`; `docs/REVIEW*.md` | C-01, C-05 (pattern below) | No issue tracker or incident data exists. |
| 55 Temporary implementations | Applicable | — | Reviewed, no material findings | grep for TODO/FIXME/HACK/`#[ignore]`/`test.skip`/`test.only`: none. Sleeps listed below | C-11 (test sleeps) | — |

### Adversarial scenarios traced (IDs 24, 25)

| Scenario | What the code does | Result |
|---|---|---|
| Malformed `config.toml` at start | `daemon.rs:48-54` logs and uses defaults; later saves overwrite the file | Covered by D-01 |
| Malformed or legacy `last-known-good.json` | `controller.rs:264` `unwrap_or(None)` discards it with no log; the live layout replaces it | C-10, C-04 |
| Zero active monitors | `capture_active_snapshot` errors (`snapshot.rs:157-159`); Sleep All proceeds with a warning; recovery returns an error at `recovery.rs:369-371` | Safe |
| Request to disable every display | `ccd.rs:519-524` returns `WouldDisableAll`; planner routes to Sleep All or refuses for keep profiles (`controller.rs:1766-1771`) | Safe, tested |
| Huge HTTP header or body | 16 KiB header cap, 1 MiB body cap, 5 s deadline (`web_server.rs:277-350`, `389-395`) | Safe, tested |
| Pipe peer stalls | 2 s read, 2 s write/ack, 4 instances (`ipc.rs:708-729`); client deadline covers connect, write and read | Safe, tested |
| Rapid repeated hotkeys | Off is idempotent while asleep (`controller.rs:541-548`); recover is ignored while recovering (`:755`); stale jobs skipped at dequeue (`:2140`) | Safe, except C-07 |
| Hot-plug storm in `SelectiveOff` | 500 ms settle timer restarts per change; 3 s window; at most 2 re-enforcements; 400 ms cooldown (`controller.rs:70-72`, `1095-1118`, `1905-1919`) | Bounded, tested |
| Hot-plug during recovery | `on_display_change` acts only in `ActiveOn` and `SelectiveOff` (`:1078`, `:1091`) | Ignored until recovery completes |
| Daemon killed while `LockedOff` | Hooks and curtain die with the process; DPMS wakes on input; restart starts `ActiveOn` | Safe |
| Daemon killed while `SelectiveOff` or mid-bounce | Restart keeps the larger snapshot and starts in `SelectiveOff` (`controller.rs:266-286`); the user must toggle to restore | Acceptable; no auto-restore |
| Quit during recovery | Channel closed, worker joined before exit (`controller.rs:1582-1583`, `daemon.rs:145-151`) | Safe if the worker returns; a hung driver call blocks exit |
| Session lock or resume while `LockedOff` | Guard stays armed; every display wake is re-slept | C-01 |
| Main thread stalls while the guard is armed | Esc×3 and wake hotkey are posted to the stalled window | C-02 |
| Saved layout cannot be matched | `RecoveryFailed` on every attempt; sleep and snapshot refused | C-03 |

### Sleeps and fixed delays (ID 55)

All are commented heuristics, none is a disabled control: `controller.rs:2154` (500 ms after `LockWorkStation`), `hotkey.rs:182-199` (key release wait, 80 ms settle), `recovery.rs:239` (50 ms poll), `:259` (150 ms retry), `:284` (120 ms), `:503` (450 ms bounce hold), `web_server.rs:1174` (80 ms so the UI "often sees the new state"), `app.js:938` (450 ms refresh), `ipc.rs:504` (10 ms slot wait), `launcher.rs:175` (60 ms readiness poll). The two UI delays affect freshness only.

### Defect history (ID 48)

- **Recurring class 1, session lock × display state:** commits `2982646`, `6994e74`, `c910d21`, `c798a8b` (4 of 9 code commits). Each fixed one combination; `c798a8b` fixed a DPMS sleep loop on the lock screen for `SelectiveOff`. C-01 is the same loop for `LockedOff`.
- **Recurring class 2, hot-plug re-enforcement:** `6994e74`, `c210270`, `c798a8b`. Each added one planner test.
- **Recurring class 3, losing the good snapshot:** REVIEW.md ("recovery reported completion… replace the good baseline"), REVIEW-5 #4. C-04 is the remaining path.
- **Recurring class 4, stale async results:** REVIEW-5 #3, #5, #12. Fixed with operation IDs, typed IPC errors and a save deadline.
- **Fixes without a regression test:** REVIEW-5 #10 (quit during bounce), #2 (failed lock aborts blanking), #5 at the controller level (only the one-line predicate `should_apply_completion` is tested, `controller.rs:2925-2928`), REVIEW.md "input guard shutdown raced queue creation". All sit in Win32-bound code; C-05 proposes the seams.
- Every review ends by deferring physical sleep/wake, Esc×3 and dock tests. None records that they were done (C-06).

## Findings

### C-01: Session lock or system resume during `LockedOff` re-sleeps the displays at the sign-in screen
- Primary audit ID / related IDs: 24 / 25, 48
- Type / severity / confidence / evidence class: Defect / High (P1) / medium / E2 for the code path, E4 for Windows event ordering
- Affected requirements, components, platforms and implementation maturity: README.md:179 ("Input locking (`hotkey_only`) stands down during session lock so the Windows sign-in screen accepts your password or PIN"); `src/controller.rs`; default configuration (`wake_mode = "hotkey_only"`, `config.rs:373`). Implemented.
- Observed condition:
  - `WTS_SESSION_LOCK` only sets flags (`controller.rs:995-999`). It does not leave `LockedOff` and does not disarm the input guard.
  - The `LockedOff` branch of the display-on handler re-sleeps the monitors without checking `session_locked` (`controller.rs:966-978`).
  - `PBT_APMRESUMEAUTOMATIC` is ignored in `LockedOff` (`controller.rs:937-946`) and `PBT_APMSUSPEND` is not handled.
  - Low-level hooks do not see input on the secure desktop, so the wake hotkey and Esc×3 do nothing there.
  - With `wake_on_session_unlock = false` (default), unlock leaves the phase at `LockedOff` (`controller.rs:1005-1009`, no matching branch).
- Expected condition and source of expectation: README.md:179, and the invariant "never leave all screens black with no recovery path". A session that Windows has locked should behave like `any_input` sleep.
- Evidence references and reproduction steps (if applicable): Hardware steps, not run: (1) default config; (2) press Ctrl+Alt+M; (3) let the PC auto-lock, or sleep and resume with sign-in required; (4) press a key. Expected from the code: the screen lights and goes dark again within about 150 ms, repeatedly; log line "Suppressed unwanted wake in LockedOff mode; re-sleeping". The app already relies on `SC_MONITORPOWER` working on a locked session (`controller.rs:2151-2156`).
- Impact, likelihood/exposure and preconditions: The user cannot see the sign-in screen. Windows Hello or blind typing gets through; otherwise the likely outcome is a forced power-off. Precondition is leaving the PC in the default mode long enough for an idle lock or sleep, which is the normal use of the feature.
- Root cause or suspected cause (label uncertainty): The lock/unlock work in `2982646`…`c798a8b` covered `SleepingNormal` and `SelectiveOff`; `LockedOff` was assumed unreachable while locked because lock-on-sleep forces `any_input` (`controller.rs:591-595`).
- Simplest recommended remedy:
  1. In `on_session_change`, `WTS_SESSION_LOCK`: if `phase == LockedOff`, call `disarm_input_guard()`, set `phase = SleepingNormal`, call `update_tray_visual()`.
  2. In `on_power_broadcast`, change the `LockedOff` re-sleep condition to `phase == LockedOff && !self.session_locked`.
  3. Handle `PBT_APMSUSPEND` (wparam 4) the same way as step 1, because resume can deliver display-on before the lock notification.
  4. Extract `fn phase_after_session_lock(&DaemonPhase) -> DaemonPhase` and `fn should_resleep_on_console_wake(&DaemonPhase, session_locked: bool) -> bool` and unit-test both.
- Alternatives and tradeoffs (when consequential): Keeping `LockedOff` through the lock and only suppressing the pulse leaves the hooks armed after unlock with a visible desktop, which is confusing. Downgrading is simpler.
- Dependencies, migration/compatibility risks, relative effort: None. S.
- Acceptance criteria and verification procedure: New unit tests pass. Hardware: after the steps above, the sign-in screen stays visible; after sign-in, input is not blocked and the phase is `sleeping_normal` or `active_on`.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now.
- Limitations / open questions: Order of `WTS_SESSION_LOCK`, display-on and resume broadcasts is not verified; the remedy is written to be order-independent.

### C-02: The Esc×3 failsafe and wake hotkey depend on the daemon main thread; a stall leaves input blocked
- Primary audit ID / related IDs: 25 / 20, 24
- Type / severity / confidence / evidence class: Design risk / Medium (P2) / high for the dependency (E2), low for the stall triggers (E4)
- Affected requirements, components, platforms and implementation maturity: README.md:123, 172 (Esc×3 is the "emergency hardware unlock"); `src/input_guard.rs`, `src/bin/daemon.rs`, `src/controller.rs`. Implemented.
- Observed condition:
  - The hook thread only posts a message on Esc×3 or a hotkey match (`input_guard.rs:367-390`). Hooks are removed only when the main thread handles it, takes the controller mutex and joins the guard thread (`daemon.rs:188-204`, `controller.rs:1607-1611`, `input_guard.rs:123-132`).
  - The hook thread itself stays healthy, so Windows never times the hooks out. Mouse and keyboard stay swallowed (`input_guard.rs:257-267`, `:396-397`) and the topmost curtain stays up.
  - Things that can stall the main thread: a pipe or HTTP thread holding the controller mutex across a CCD query (`controller.rs:1640-1643`, `1466`, `web_server.rs:584-593`); `PostThreadMessageW` failing in `stop()` with the result ignored, followed by an unbounded `join` (`input_guard.rs:126-131`); and a possible self-deadlock, below.
  - Unverified hypothesis: every `daemon_wndproc` arm takes the non-re-entrant mutex with a blocking `lock()` (`daemon.rs:180-306`), and controller methods call `Shell_NotifyIconW` (`tray.rs:126`, via `update_tray_visual`) and `ShellExecuteW` (`controller.rs:1313`) while holding it. If either dispatches an inbound sent message (`WM_DISPLAYCHANGE`, `WM_SETTINGCHANGE`, `WM_DEVICECHANGE`) to the same window, the nested `lock()` never returns. The tray-menu path releases the lock before `TrackPopupMenu` (`daemon.rs:272-278`), which shows the hazard was known there.
- Expected condition and source of expectation: Invariant "never leave input blocked": the failsafe should work without the component that may have failed.
- Evidence references and reproduction steps (if applicable): Static trace above. To test the hypothesis on Windows: add a thread-local depth counter to `daemon_wndproc` that logs when depth > 1, then switch Windows theme and hot-plug a monitor several times.
- Impact, likelihood/exposure and preconditions: If it happens, only Ctrl+Alt+Del (sign out, or Task Manager for an admin) recovers. Likelihood is low; no hang is reported in the five reviews.
- Root cause or suspected cause (label uncertainty): The guard has no self-release path.
- Simplest recommended remedy:
  1. Add `unlock_requested_at: Option<Instant>` to `GuardShared`. Set it on Esc×3 and on a hotkey match.
  2. In `run_guard_loop`, call `SetTimer(null, 0, 250, None)` and, on `WM_TIMER`, break the loop when `unlock_requested_at` is older than 2 s. The existing exit path then unhooks and destroys the curtain; also call `send_os_wake_pulse(None)` and log a warning.
  3. In `stop()` and `Drop`, check the `PostThreadMessageW` result and retry briefly before joining.
  4. Add the pure helper `fn should_self_release(requested_at: Option<Instant>, now: Instant) -> bool` with unit tests.
  5. Run the re-entrancy experiment. If nesting is observed, make the wndproc re-post the message when entered re-entrantly instead of locking.
- Alternatives and tradeoffs (when consequential): A watchdog process would also work but adds a binary. The thread-local timer is about 30 lines.
- Dependencies, migration/compatibility risks, relative effort: `handle_hotkey` must tolerate a guard that has already released itself (it does: `disarm_input_guard` is a no-op join). S.
- Acceptance criteria and verification procedure: Unit tests for `should_self_release`. Hardware: with a debug build that sleeps 10 s in the `WM_APP_GUARD_UNLOCK` handler, Esc×3 restores mouse and keyboard within about 2.5 s.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix before release (steps 1–4); step 5 is a validation task.
- Limitations / open questions: Whether `Shell_NotifyIconW` dispatches inbound sent messages was not confirmed.

### C-03: `RecoveryFailed` has no in-app exit when the saved layout cannot be matched
- Primary audit ID / related IDs: 25 / 24
- Type / severity / confidence / evidence class: Defect / Medium (P2) / high / E2
- Affected requirements, components, platforms and implementation maturity: README.md:346; `src/controller.rs`, `src/display/recovery.rs`, `src/display/snapshot.rs`. Implemented.
- Observed condition:
  - Recovery returns an error whenever the live layout still differs from the snapshot after all stages (`recovery.rs:372-400`), even if every display is on. That sets `RecoveryFailed` (`controller.rs:921-923`).
  - In `RecoveryFailed`, sleep is refused (`controller.rs:533-540`), toggle re-runs recovery (`:476-479`), and Capture Snapshot is refused because it requires `ActiveOn` (`:1210-1215`). Display-change handling ignores the phase (`:1078`, `:1091`).
  - Persistent mismatches are realistic: two identical monitors moved to other ports give no unambiguous plan (`snapshot.rs:232-244`, `:361`); a relaxed-timing fallback (`snapshot.rs:626-655`) or a new cable can leave refresh or resolution different from the saved values (`snapshot.rs:285-297`).
  - README.md:346 tells the user to "Select Wake All first", which runs the same failing recovery.
- Expected condition and source of expectation: The user can accept the current layout as the new baseline when displays are on. Source: invariant "always a recovery path", and the purpose of Capture Snapshot.
- Evidence references and reproduction steps (if applicable): Static trace. Unit-level reproduction: `needs_topology_restore` with the fixture from `ambiguous_same_model_monitors_are_not_arbitrarily_reassigned` (`snapshot.rs:757-767`) returns true for any live state.
- Impact, likelihood/exposure and preconditions: The sleep hotkey stops working and the UI shows "Recovery failed" after every wake until the daemon is restarted (restart replaces the snapshot only if the live count is not lower, `controller.rs:267-270`) or the file is deleted by hand.
- Root cause or suspected cause (label uncertainty): `RecoveryFailed` was added to protect the baseline (REVIEW.md) without an accept-current-layout path.
- Simplest recommended remedy:
  1. In `capture_healthy_state`, accept `ActiveOn | RecoveryFailed`. After a successful capture from `RecoveryFailed`, recompute `disabled_keys` from the live query and set the phase to `ActiveOn` or `SelectiveOff`, as the `Failed` branch does (`controller.rs:809-820`).
  2. Keep refusing when no display is active.
  3. Change the recovery error text and README.md:346 to say "Capture Snapshot to accept the current layout".
  4. Add `fn can_capture_snapshot(&DaemonPhase, active_count: usize) -> bool` with unit tests.
- Alternatives and tradeoffs (when consequential): Treating "all displays on but layout differs" as success with a warning would hide real failures; an explicit user action is safer.
- Dependencies, migration/compatibility risks, relative effort: Combine with C-04 item 3 so the replaced snapshot is kept as a previous generation. The Playwright case at `control-panel.spec.js:475` needs the snapshot button enabled in `recovery_failed`. S.
- Acceptance criteria and verification procedure: Unit tests pass. From `recovery_failed` with displays on, Capture Snapshot succeeds and the phase becomes `active_on`; Sleep All works again.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix before release.
- Limitations / open questions: Whether the UI disables the snapshot button in this phase belongs to the UI specialist.

### C-04: Automatic snapshot capture can replace the known-good layout with a degraded one; no previous generation is kept
- Primary audit ID / related IDs: 26 / 22, 23, 25, 48
- Type / severity / confidence / evidence class: Design risk / Medium (P2) / medium / E2 for the policy, E4 for how often Windows presents a degraded same-count layout
- Affected requirements, components, platforms and implementation maturity: README.md:200 (`last-known-good.json`); `src/controller.rs`. Implemented.
- Observed condition:
  - The only replacement rule is "live monitor count ≥ saved count". It is written three times: inline at start-up (`controller.rs:267-270`), inline in `on_display_change` (`:1081-1084`), and as the tested helper `should_replace_durable_snapshot` (`:1749-1757`) used only by `capture_pre_action_state` (`:1237`).
  - `on_display_change` captures in `ActiveOn` on every `WM_DISPLAYCHANGE` when the session is unlocked (`:1078-1090`). It does not check `last_console_display_state`, so it also runs while the displays are powered down by the Windows idle timer and as they re-enumerate on wake, before the delayed recovery at `:979-987` runs.
  - After an unlock with `wake_on_session_unlock = false`, `SleepingNormal` becomes `ActiveOn` with no recovery (`:1063-1067`); the next display change is then captured as the baseline.
  - A snapshot with the same count but wrong positions, resolution or refresh therefore becomes "last known good". Recovery then sees no difference.
  - Each save overwrites the single file (`snapshot.rs:175-183`). A parse failure at start-up discards it silently (`controller.rs:264`).
- Expected condition and source of expectation: Invariant "never lose the good snapshot". REVIEW.md and REVIEW-5 #4 fixed two earlier paths in this class.
- Evidence references and reproduction steps (if applicable): Static. Hardware check, not run: note the layout, let Windows turn the displays off by idle timer, change monitor positions in a way Windows would on re-enumeration, wake, and compare `last-known-good.json` before and after.
- Impact, likelihood/exposure and preconditions: The tool silently stops restoring the intended layout; the user must rebuild it in Windows Settings. Needs Windows to present a same-count degraded layout while the phase is `ActiveOn`.
- Root cause or suspected cause (label uncertainty): Count is used as a proxy for "healthy".
- Simplest recommended remedy:
  1. Use `should_replace_durable_snapshot` at all three sites.
  2. Add `fn should_auto_capture(phase, session_locked, console_display_state, since_last_wake: Option<Duration>) -> bool`. Return false when the console display is off and for 5 s after console-on, resume or unlock. Record `last_wake_at` in `on_power_broadcast` and `on_session_change`. Call it from `on_display_change`.
  3. In `save_snapshot_atomic` callers that replace an existing snapshot with a different layout, first copy the old file to `last-known-good.prev.json` (one generation).
  4. Log a warning when `load_snapshot` fails and rename the bad file to `last-known-good.invalid.json`.
  5. Unit-test items 1, 2 and 4 (item 4 with a temp directory, as `win_util.rs:142` does).
- Alternatives and tradeoffs (when consequential): Never auto-capturing would force the user to capture manually after every intended layout change; the quiet period keeps the convenience.
- Dependencies, migration/compatibility risks, relative effort: None. M.
- Acceptance criteria and verification procedure: Unit tests pass. A display change within 5 s of wake does not alter the file; a later intended change does, and `.prev.json` holds the previous layout.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix before release.
- Limitations / open questions: The 5 s quiet period is a proposal; confirm on the owner's dock.

### C-05: The three safety invariants are tested only through planners; the code that enforces them has no tests
- Primary audit ID / related IDs: 10 / 48
- Type / severity / confidence / evidence class: Validation gap / Medium (P2) / high / E2
- Affected requirements, components, platforms and implementation maturity: `#[cfg(test)]` modules in `src/controller.rs`, `src/input_guard.rs`, `src/display/recovery.rs`. Implemented.
- Observed condition:
  - **All screens black:** planners are tested (`controller.rs:2549`, `2704`, `2987`). Not tested: bounce target selection (`recovery.rs:479-496`), the "no active displays" check (`:369-371`), and any `on_worker_done` transition (`controller.rs:791-933`).
  - **Good snapshot:** one helper test (`controller.rs:2931`); the two inline copies are untested (C-04).
  - **Input blocked:** `input_guard.rs` has two tests, both for modifier tracking (`:403-434`). The Esc×3 window, the held-key rule and hotkey matching live inside `keyboard_proc` (`:322-401`) and cannot be called from a test. No test asserts that every exit from `LockedOff` disarms the guard.
  - `stale_worker_completion_is_ignored_after_newer_dispatch` tests `a == b` (`controller.rs:2925-2928`); it would pass if the call site were removed.
  - Four of the last six code commits fixed lock/hot-plug state bugs in `controller.rs` (ID 48), each with one added planner test.
- Expected condition and source of expectation: Each invariant has at least one test that fails when the enforcing code is changed. Source: audit brief and the project's own practice of pure planners.
- Evidence references and reproduction steps (if applicable): Test inventory by `grep -n "#\[test\]" -A1`.
- Impact, likelihood/exposure and preconditions: Regressions in the highest-consequence paths reach hardware testing undetected, as the commit history shows.
- Root cause or suspected cause (label uncertainty): Decisions are embedded in Win32 callbacks and `&mut self` methods.
- Simplest recommended remedy (all pure, no hardware):
  1. `input_guard.rs`: extract `fn classify_key(state: &mut GuardShared, vk: u16, down: bool, now: Instant) -> GuardDecision { PassThrough, Swallow, Unlock, Hotkey(i32) }` and call it from `keyboard_proc`. Tests: three Esc within 2 s unlocks; spaced Esc does not; Esc with a modifier does not; auto-repeat is swallowed; a matching hotkey returns its ID; a key held before arming is swallowed (C-07).
  2. `recovery.rs`: extract `fn select_bounce_keys(live: &[DisplayInfo]) -> Vec<String>`. Tests: no internal panel and one external returns empty or leaves one active; no internal and two externals keeps one; internal present bounces all externals.
  3. `controller.rs`: extract `fn next_phase(current: &DaemonPhase, result: &WorkerResultKind, live: &[DisplayInfo], disabled: &[String]) -> (DaemonPhase, Vec<String>, bool /*disarm guard*/)` and use it in `on_worker_done`. Table-test every result kind against every phase; assert the guard flag is true whenever the result leaves `LockedOff`.
  4. Add the helpers named in C-01, C-02, C-03, C-04 and C-08 with their tests.
- Alternatives and tradeoffs (when consequential): A fake Win32 layer would cover more but is far larger than these extractions.
- Dependencies, migration/compatibility risks, relative effort: Pure refactors; behaviour must not change except where a finding says so. M.
- Acceptance criteria and verification procedure: `cargo test --locked --all-targets` passes on Windows CI with the new tests; deleting the guard-disarm call or the bounce "keep one" rule makes a test fail.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now, together with C-01 to C-04.
- Limitations / open questions: None.

### C-06: Hardware qualification has never been recorded and CI has no end-to-end smoke test
- Primary audit ID / related IDs: 40 / 41, 10
- Type / severity / confidence / evidence class: Validation gap / Low (P3) / high / E3
- Affected requirements, components, platforms and implementation maturity: `.github/workflows/check.yml`; `docs/REVIEW.md:52-56`, `REVIEW-2.md:35-39`, `REVIEW-5.md:51`. Future release gate.
- Observed condition: Every review lists the same deferred checks (all-screen sleep/wake, Esc×3, dock unplug/replug, DisplayLink, mirrored displays, secure-desktop behaviour). No file records that any was done, on what hardware, or with what result. CI runs fmt, clippy, unit tests, a release build and the mocked UI suite; it never starts the built binaries.
- Expected condition and source of expectation: A short, repeatable checklist with recorded results before a build is called release-qualified (REVIEW.md:54 says this itself), and an automated check that the four binaries talk to each other.
- Evidence references and reproduction steps (if applicable): `check.yml:22-28`; review sections cited above.
- Impact, likelihood/exposure and preconditions: Findings such as C-01 are only discoverable on hardware; without a checklist they recur.
- Root cause or suspected cause (label uncertainty): Not yet written.
- Simplest recommended remedy:
  1. Add `docs/RELEASE-CHECKLIST.md` with about 15 rows (step, expected result, date, hardware, pass/fail): sleep/wake in both wake modes; Esc×3; idle lock and resume while off (C-01); lock-on-sleep; selective off with hot-plug; dock undock–sleep–redock; force recover; quit during recovery; kill the daemon while off; corrupt config and snapshot.
  2. Add a CI step after the release build, marked as an experiment: start `monitor-toggled.exe`, run `monitor-toggle.exe status`, `monitors` and `daemon stop`, then assert `daemon.log` contains "exited cleanly". Keep it non-blocking until it is known to be stable on `windows-latest`.
- Alternatives and tradeoffs (when consequential): None.
- Dependencies, migration/compatibility risks, relative effort: The runner may lack a tray or interactive desktop; the daemon already tolerates tray failure (`tray.rs:125-129`). S.
- Acceptance criteria and verification procedure: Checklist exists with one completed pass on the owner's hardware; the smoke step passes on three consecutive CI runs before it is made blocking.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Before release.
- Limitations / open questions: Whether the runner session allows `RegisterHotKey` and `SetDisplayConfig` queries is unknown.

### C-07: A wake hotkey held past the keyboard repeat delay immediately undoes `LockedOff`
- Primary audit ID / related IDs: 24 / 25
- Type / severity / confidence / evidence class: Defect / Low (P3) / medium / E2
- Affected requirements, components, platforms and implementation maturity: `src/input_guard.rs`, `src/controller.rs`. Implemented.
- Observed condition: The guard is armed inside the `WM_HOTKEY` handler (`controller.rs:596-597`) while the trigger key is still down. It seeds held modifiers but starts `held_keys` empty (`input_guard.rs:63-70`). The first auto-repeat of the trigger key is therefore treated as a new press (`:351-354`), matches the hotkey (`:380-390`) and posts a wake. `MOD_NOREPEAT` (`hotkey.rs:155`) does not apply to the hook path.
- Expected condition and source of expectation: REVIEW.md fix "Held keys counted as repeated escape/hotkey presses"; one press should produce one toggle.
- Evidence references and reproduction steps (if applicable): Hardware, not run: hold Ctrl+Alt+M for about one second in `hotkey_only` mode. Expected from the code: monitors go off, then recovery starts.
- Impact, likelihood/exposure and preconditions: Monitors blink off and on. Needs a hold longer than the repeat delay (250–1000 ms by Windows setting).
- Root cause or suspected cause (label uncertainty): Only modifiers are seeded at start.
- Simplest recommended remedy: In `InputGuardHandle::start`, seed `held_keys` with every non-modifier virtual key that is down, using a pure `fn initial_held_keys(is_pressed: impl Fn(u16) -> bool) -> HashSet<u16>` over `0x08..=0xFE` (mirrors `initial_modifiers`, `input_guard.rs:290-306`). Add a unit test.
- Alternatives and tradeoffs (when consequential): Passing `trigger_vk` into `arm_input_guard` is narrower but misses other held keys.
- Dependencies, migration/compatibility risks, relative effort: None. XS.
- Acceptance criteria and verification procedure: Unit test: a key reported down at start is not returned as a hotkey until it has been released and pressed again.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix now (with C-05 item 1).
- Limitations / open questions: Related: a superseded Sleep All still powers the monitors off after its key-release wait, because supersession is checked only at dequeue (`controller.rs:2140`, `2149`, `2168`). Re-check after `wait_for_keys_released`.

### C-08: System resume turns selectively-off monitors back on
- Primary audit ID / related IDs: 24
- Type / severity / confidence / evidence class: Defect / Low (P3) / medium (intent is not documented) / E2
- Affected requirements, components, platforms and implementation maturity: README.md:228; `src/controller.rs:937-946`. Implemented.
- Observed condition: On `PBT_APMRESUMEAUTOMATIC` the handler calls `trigger_recover(false)` for every phase except `LockedOff` when the session is unlocked. In `SelectiveOff` that restores the full snapshot, so the displays the user turned off come back on. The display-wake path on the next lines deliberately limits itself to `SleepingNormal` and `ActiveOn` (`:979-987`).
- Expected condition and source of expectation: Selective off persists until the user toggles it, as it does across hot-plug (README.md:159).
- Evidence references and reproduction steps (if applicable): Static trace through `trigger_recover_with_context` (`:753-789`) and `needs_topology_restore`.
- Impact, likelihood/exposure and preconditions: A laptop panel or TV the user disabled lights up after each sleep/resume. Needs `recover_on_system_wake = true` (default).
- Root cause or suspected cause (label uncertainty): The resume branch predates `SelectiveOff` handling; suspected oversight.
- Simplest recommended remedy: Restrict the resume branch to `ActiveOn | SleepingNormal | RecoveryFailed` through `fn should_recover_on_resume(&DaemonPhase, session_locked, enabled) -> bool`, unit-tested. State the behaviour in README.md:228.
- Alternatives and tradeoffs (when consequential): If waking everything on resume is intended, document it instead.
- Dependencies, migration/compatibility risks, relative effort: None. XS.
- Acceptance criteria and verification procedure: Unit test; on hardware, selectively-off displays stay off after resume.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Decision required (owner intent), then fix.
- Limitations / open questions: None.

### C-09: The CLI reports a hung or busy daemon as "not running", "stopped" or "started"
- Primary audit ID / related IDs: 35 / 41
- Type / severity / confidence / evidence class: Defect / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: `src/bin/cli.rs`. Implemented.
- Observed condition: `daemon stop` prints "monitor-toggled is not running." on any error, including a timeout (`cli.rs:362-368`). `status` and `daemon status` print "stopped" on any error (`:311-321`, `:369-379`). `daemon start` treats any error as "not running", spawns a second process that exits on the instance mutex, and prints "monitor-toggled started." (`:351-360`). `recover` and `snapshot` already use the typed error (`:238-246`, `:324-332`).
- Expected condition and source of expectation: REVIEW-5 #3 introduced `IpcError` to separate "not running" from "timed out"; diagnostics should use it everywhere.
- Evidence references and reproduction steps (if applicable): Static. The IPC thread blocks on the controller mutex whenever the main thread is busy, so an 800 ms timeout is reachable.
- Impact, likelihood/exposure and preconditions: The user debugging a hung daemon (C-02) is told it is not running and cannot find out why a restart does nothing.
- Root cause or suspected cause (label uncertainty): Call sites not migrated.
- Simplest recommended remedy: Use `send_request_typed` at the four sites. On `TimedOut`, or `NotRunning` with `is_daemon_mutex_active()` true, print "daemon is running but not responding; end monitor-toggled.exe in Task Manager" and return a non-zero exit code.
- Alternatives and tradeoffs (when consequential): None.
- Dependencies, migration/compatibility risks, relative effort: None. XS.
- Acceptance criteria and verification procedure: Extract the mapping into `fn describe_daemon_state(Result<IpcResponse, IpcError>, mutex_active: bool) -> DaemonState` and unit-test the three outcomes.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Fix before release.
- Limitations / open questions: None.

### C-10: Several failures leave no trace in the log
- Primary audit ID / related IDs: 35 / 26
- Type / severity / confidence / evidence class: Unexpected gap / Low (P3) / high / E2
- Affected requirements, components, platforms and implementation maturity: `src/logging.rs`, `src/controller.rs`, `src/bin/ui.rs`, `src/bin/launcher.rs`, `src/display/ddc.rs`. Implemented.
- Observed condition:
  - Only the daemon initialises the logger (`daemon.rs:45`). `logging::*` calls in the CLI, launcher and UI host are silent no-ops (`logging.rs:77`), including a full standalone recovery (`cli.rs:260-267`).
  - The UI host is a GUI-subsystem binary that reports failures with `eprintln!` (`ui.rs:51`, `75`, `84`), which nobody sees. The launcher suppresses its message box under `--autostart` (`launcher.rs:37-38`).
  - A snapshot that fails to parse is dropped with no log (`controller.rs:264`).
  - `RegisterPowerSettingNotification` failure is not logged (`controller.rs:249-255`), although the session-notification failure next to it is. Without it `SleepingNormal` never observes a wake.
  - DDC is skipped with no log when all eight permits are held by stalled workers (`ddc.rs:153-155`, `195-197`).
  - Worker log lines carry no operation ID except the stale-completion line (`controller.rs:794-797`).
- Expected condition and source of expectation: Each silent degradation produces one log line; each process that can fail has somewhere to say so.
- Evidence references and reproduction steps (if applicable): Lines cited.
- Impact, likelihood/exposure and preconditions: Slower diagnosis; no functional effect.
- Root cause or suspected cause (label uncertainty): Logging was built for the daemon only.
- Simplest recommended remedy: Call `logging::init` in the launcher, UI host and CLI standalone paths with `launcher.log`, `ui.log` and `cli.log` in the same folder (separate files avoid cross-process rotation races). Replace the three `eprintln!` calls in `ui.rs` with `logging::error` plus a message box. Add one warning each for the snapshot parse failure, the power-notification failure and DDC permit exhaustion. Prefix worker log lines with `op=<id>`.
- Alternatives and tradeoffs (when consequential): One shared file needs a named mutex; separate files are simpler.
- Dependencies, migration/compatibility risks, relative effort: See D-03 (version stamp) and D-04 (panic hook) for the same file. S.
- Acceptance criteria and verification procedure: Corrupting `last-known-good.json` and starting the daemon produces a WARN line; starting the UI host with the daemon executable missing produces a visible error and a line in `ui.log`.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Before release.
- Limitations / open questions: None. Positive note: no token, launch URL or SID appears in any log format string.

### C-11: Browser suite has vacuous timing waits, requires Edge outside CI, and can drift from the Rust API shape
- Primary audit ID / related IDs: 10 / 55
- Type / severity / confidence / evidence class: Validation gap / Low (P3) / high / E2; E1 for the Edge requirement
- Affected requirements, components, platforms and implementation maturity: `tests/ui/control-panel.spec.js`, `playwright.config.js`. Implemented.
- Observed condition:
  - Four tests sleep 1700–1800 ms to "exercise" the 1500 ms poll, then assert nothing changed (`control-panel.spec.js:76`, `133`, `239`, `293`). If the timer fires late on a loaded runner, the assertion passes without a poll having happened.
  - `playwright.config.js:9` selects the `msedge` channel unless `CI` is set. E1: the artifact from the parent's run at 2026-12-22 06:09 UTC, `test-results/control-panel-refresh-and--2ed63-ve-draft-settings-and-focus/error-context.md`, reads "Chromium distribution 'msedge' is not found"; `test-results/.last-run.json` lists 30 failed tests.
  - The daemon responses are a hand-written fixture (`control-panel.spec.js:6-28`). Nothing ties it to `StateResponse` (`web_server.rs:88-96`) or `DaemonStatus` (`ipc.rs:435`); a renamed field would pass both suites.
  - The config sets no `forbidOnly` for CI.
- Expected condition and source of expectation: A test that claims to cover polling proves a poll happened; the suite runs wherever Chromium is available; UI fixtures match the server contract.
- Evidence references and reproduction steps (if applicable): As cited. I did not run the suite.
- Impact, likelihood/exposure and preconditions: False confidence in polling-related fixes (the area REVIEW.md calls the highest-impact UI correction); contributors without Edge see 30 failures.
- Root cause or suspected cause (label uncertainty): Convenience choices.
- Simplest recommended remedy:
  1. Replace each `waitForTimeout` with `await page.waitForRequest((r) => r.url().endsWith('/api/state'))` issued after the state under test is set up, then assert.
  2. In the config use `channel: process.env.PW_CHANNEL || (process.env.CI ? undefined : 'msedge')` and add `forbidOnly: !!process.env.CI`.
  3. Move the fixture to `tests/ui/fixtures/state.json`, load it in the spec, and add a Rust test `serde_json::from_str::<StateResponse>(include_str!("../tests/ui/fixtures/state.json"))` after making the fixture complete.
- Alternatives and tradeoffs (when consequential): Playwright fake timers (`page.clock`) would also remove the waits and shorten the run.
- Dependencies, migration/compatibility risks, relative effort: Item 3 needs the fixture to carry every non-optional field. S.
- Acceptance criteria and verification procedure: No `waitForTimeout` remains; `PW_CHANNEL=chromium npm test` passes on Linux; the Rust contract test fails when a `StateResponse` field is renamed.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Planned.
- Limitations / open questions: None.

### C-12: Hard-bounce restore is attempted once
- Primary audit ID / related IDs: 25
- Type / severity / confidence / evidence class: Design risk / Low (P3) / medium / E2
- Affected requirements, components, platforms and implementation maturity: `src/display/recovery.rs:467-521`. Implemented.
- Observed condition: After deactivating external paths and waiting 450 ms, `apply_snapshot(&baseline, false)` is called once (`:510`). An error propagates through `?` at `:362`, skips the remaining stages and ends in `RecoveryFailed` with the externals still off. Stage 2 has a retry for transient errors only on session unlock (`:255-275`).
- Expected condition and source of expectation: REVIEW.md "Hard bounce could deactivate paths without a restore baseline… propagate restore failures"; a deliberate deactivation should try harder to undo itself.
- Evidence references and reproduction steps (if applicable): Static.
- Impact, likelihood/exposure and preconditions: At least one display stays on (the internal panel, or the one external kept at `:491-496`), and a normal toggle retries with the saved snapshot. Needs a transient `SetDisplayConfig` failure during the bounce.
- Root cause or suspected cause (label uncertainty): Single call.
- Simplest recommended remedy: Retry the baseline restore up to three times, 200 ms apart, re-querying targets each time; if all fail and a saved snapshot was passed in, try that once before returning the error.
- Alternatives and tradeoffs (when consequential): None.
- Dependencies, migration/compatibility risks, relative effort: `perform_targeted_path_bounce` needs the snapshot parameter. XS.
- Acceptance criteria and verification procedure: Put the retry in `fn retry_restore(mut attempt: impl FnMut() -> Result<(), String>, tries: u32) -> Result<(), String>` and unit-test success on the third call and failure after three.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Planned.
- Limitations / open questions: None.

### C-13: Optional efficiency and hygiene items (not measured)
- Primary audit ID / related IDs: 18 / 20, 22, 23
- Type / severity / confidence / evidence class: Optimization / Optional (P4) / high that the code does this, unmeasured cost / E2
- Affected requirements, components, platforms and implementation maturity: `src/web_server.rs`, `src/ipc.rs`, `src/win_util.rs`, `src/logging.rs`. Implemented.
- Observed condition:
  - Each UI poll runs two full CCD queries, one of them under the controller mutex (`web_server.rs:580`, then `:593` → `controller.rs:1466`).
  - The idle pipe server creates and destroys a pipe instance, an event and a cancelled overlapped operation every 250 ms (`ipc.rs:500-566`). Between instances the pipe name does not exist; clients retry (`:789-791`). Note for D: only the first instance uses `FILE_FLAG_FIRST_PIPE_INSTANCE` (`:517-521`).
  - A crash between temp-file creation and rename leaves `*.<pid>.<seq>.tmp` files that are never removed (`win_util.rs:23-32`).
  - Log rotation deletes the old backup before the rename (`logging.rs:83-84`); if the rename fails the backup is lost and the file keeps growing.
- Expected condition and source of expectation: None established; no target exists.
- Evidence references and reproduction steps (if applicable): Lines cited.
- Impact, likelihood/exposure and preconditions: Negligible at this scale as far as static reading can tell.
- Root cause or suspected cause (label uncertainty): Simplicity.
- Simplest recommended remedy: Pass the already-queried display list into `build_status_for_http`. Wait on the connect event and a stop event with no timeout instead of recycling. Delete stale `*.tmp` files in the data folder at daemon start. Rename over the backup with `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`.
- Alternatives and tradeoffs (when consequential): Leave as is.
- Dependencies, migration/compatibility risks, relative effort: XS each.
- Acceptance criteria and verification procedure: Existing tests still pass; for the first item, the `query=` timing in a `bench --dry-run` before and after.
- Recommended disposition (fix now, before dependency, before release, planned, defer, accept risk, or decision required): Defer.
- Limitations / open questions: Do not treat as a performance finding; nothing was measured.

## Positive assurances (leave alone)

- **Single worker with operation IDs.** One `display-worker` thread serialises every topology mutation; stale completions are dropped on both sides (`controller.rs:350-361`, `793-799`, `2140`, `2184`, `2221`).
- **Lowest-layer "never disable all" check.** `deactivate_targets_timed` refuses when no path would remain (`ccd.rs:519-524`), independent of the planners.
- **Bounce takes its own rollback baseline** and aborts if it cannot (`recovery.rs:470-478`).
- **Fail-open input guard.** Hook installation failure tears down and requests unlock (`input_guard.rs:160-184`); a start timeout cannot leave an orphan guard (`:73-97`); a process abort removes the hooks.
- **Bounded pools and deadlines.** 4 pipe instances with 2 s I/O deadlines and real overlapped cancellation (`ipc.rs:472`, `608-656`); 8 HTTP connections, 16 KiB headers, 1 MiB body, 5 s deadline (`web_server.rs:189`, `277-350`); 8 DDC workers with a 750 ms batch budget (`ddc.rs:28-53`); 8 restore threads (`window_restore.rs:224`).
- **Window restore cannot hang on another application.** It uses `SWP_ASYNCWINDOWPOS` and `ShowWindowAsync` and checks the owning PID before touching a saved `HWND` (`window_restore.rs:295-359`, `398-402`).
- **Atomic, serialised file replacement** with fsync and a concurrency test (`win_util.rs:9-60`, `:142`).
- **Shutdown drains the worker** before the process exits (`controller.rs:1582-1583`, `daemon.rs:145-151`); REVIEW-5 #10 is in place.
- **Other REVIEW-5 fixes verified present:** #3 typed IPC errors for recover and snapshot (`cli.rs:238-246`, `324-332`), #4 larger-baseline preservation (`controller.rs:1237`), #5 stale completion (`:793`), #11 clamped window rectangles (`window_restore.rs:263-280`), #12 save deadline (`controller.rs:1399-1405`), #14 non-UI commands do not wait for HTTP (`launcher.rs:116-131`).
- **UI polling** is single-flight, pauses when hidden and discards responses that predate a write (`app.js:426-461`, `1775`).
- **Tray lifecycle.** Icons are destroyed on drop, a failed add is retried, and `TaskbarCreated` re-adds the icon (`tray.rs:125-129`, `333-351`; `daemon.rs:168-177`).
- **No TODO, FIXME, ignored or skipped tests** anywhere in `src` or `tests`.

## Cross-domain notes

- **For D:** my config-overwrite observation duplicates D-01; I did not raise it again. C-04 item 4 applies the same quarantine idea to the snapshot file. C-10 overlaps D-03 and D-04 on the log file. The pipe-name gap noted in C-13 (name absent between 250 ms instances; later instances created without `FILE_FLAG_FIRST_PIPE_INSTANCE`) is a security question for D.
- **For A and B:** C-08 (resume cancels selective off) and the trap in C-03 are behaviour decisions as much as reliability ones. `AppConfig::save` rewrites `config.toml` without the user's comments (`config.rs:321-332`). Exiting from the tray while in `SelectiveOff` leaves displays disabled with no prompt (`controller.rs:1563-1588`).
- **For the UI owner:** C-03 needs Capture Snapshot enabled in `recovery_failed`, and the alert text changed.
- **For the parent (44):** C-01 to C-05 form one work package in `controller.rs` and `input_guard.rs`: extract the pure helpers first (C-05), then change behaviour behind them.

## Blockers

None for the static review. Runtime confirmation of C-01, C-02 (re-entrancy), C-04 and C-07 needs a Windows machine with at least two monitors.
