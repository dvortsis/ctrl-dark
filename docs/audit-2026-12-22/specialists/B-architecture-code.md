# Specialist B — Architecture, data and maintainability

- **Baseline:** AUD-2026-12-22, revision `c798a8b` (clean tree), crate `monitor-toggle` 0.1.0
- **Execution mode:** Completed / pre-release (single-user Windows utility, built from source)
- **Assigned IDs:** 04, 05, 06, 08, 09, 21, 27, 28, 30, 42, 45, 46, 47, 49, 52, 53, 54, 57
- **Scope inspected (read in full unless noted):** `src/controller.rs` (non-test code 1–2387, test names only), `src/display/{ccd,snapshot,recovery,ddc,mod}.rs`, `src/window_restore.rs`, `src/config.rs`, `src/ipc.rs` (50–840), `src/win_util.rs`, `src/logging.rs`, `src/hotkey.rs`, `src/input_guard.rs`, `src/tray.rs`, `src/autostart.rs`, `src/bin/daemon.rs`, `build.rs`, `Cargo.toml`; parts of `src/web_server.rs` (160–350, 576–975, action dispatch outline), `src/bin/cli.rs` (recover/standalone/list), `src/launcher.rs` (env expansion, shortcut writer); `README.md` behaviour sections; `docs/REVIEW-5.md`.
- **Exclusions:** UI assets (`src/ui`), Playwright tests, HTTP/pipe security semantics (owner C/D), test adequacy (owner C), `src/bin/ui.rs`.
- **Commands run:** read-only `git log`, `git diff --stat 6994e74..HEAD`, `grep`, file reads. No cargo, npm or tests were run (per packet). Nothing was executed on Windows.
- **Evidence classes used:** every finding is E2 (static, traceable) unless marked E4. Nothing is E1: the code is Windows-only and could not be run here.

## Summary

The codebase is small, coherent and carefully written. FFI usage is sound: I found no struct-size, buffer-length, handle-lifetime or null-check defect, and no release-reachable panic on external data. The REVIEW-5 fixes in my areas (#4, #5, #7, #8, #9, #10, #11, #12) are present in code.

The material problems are in state and data design, not in unsafe code:

| ID | Sev | Finding |
|---|---|---|
| B-01 | P1 | "Wake all" silently leaves a display off when the connected set is smaller than the saved snapshot and contains a monitor that is not in it (a side effect of the REVIEW-5 #4 fix) |
| B-02 | P2 | The window procedure can re-enter a non-reentrant `Mutex<Controller>` on its own thread and hang the daemon (E4 for the trigger) |
| B-03 | P2 | An automatic hot-plug re-disable that finds no other active display escalates to full sleep, lock and input guard, contradicting the documented last-screen guard |
| B-04 | P3 | Numeric index selectors change meaning after a toggle; key selectors match by substring |
| B-05 | P3 | Invalid `config.toml` at startup is replaced by defaults and later overwritten (same as D-01; merge) |
| B-06 | P3 | `InputGuardHandle::stop` posts a second `WM_QUIT` to a thread id that may already be recycled |
| B-07 | P3 | Four small state-machine residuals (lock-failure phase, cooldown dead end, tray cache as HPD baseline, unlock wake in `ActiveOn`) |
| B-08 | P3 | Automatic snapshot capture in `ActiveOn` is not debounced (E4) |
| B-09 | P3 | The daemon process is DPI-unaware although the tray module says it is DPI-aware |
| B-10 | P3 | Win32 error codes are classified by substring matching on message text |
| B-11 | P4 | Idle polling: pipe accept loop recreated four times a second; two CCD queries per 1.5 s UI poll |
| B-12 | P4 | Optional clean-up: dead items, wndproc boilerplate, no declared MSRV |

## Coverage

| audit_id | applicability | maturity | disposition | evidence | findings | limitations |
|---|---|---|---|---|---|---|
| 04 Architecture, topology, simplicity | Applicable | Implemented | Reviewed, findings recorded | `bin/daemon.rs`, `controller.rs`, `ipc.rs`, `web_server.rs` threading model | B-02 | Runtime behaviour not observed |
| 05 Technology stack and reuse | Applicable | Implemented | Reviewed, no material findings | `Cargo.toml`, `Cargo.lock` (279 packages, almost all via `wry`/`tao`), hand-written `extern` blocks | B-12 (optional) | Licence and advisory checks belong to D |
| 06 Data architecture and integrity | Applicable | Implemented | Reviewed, findings recorded | `snapshot.rs`, `win_util.rs:9-60`, `controller.rs:264-275, 773-776, 1232-1243, 1749-1757` | B-01, B-04, B-08 | No real snapshot files available |
| 08 Protocol / standards compatibility | Applicable | Implemented | Partially reviewed | `ccd.rs`, `snapshot.rs:609-658`, `ddc.rs`, `ipc.rs:605-729`, `web_server.rs:277-350` | B-04, B-09 | CCD/DDC behaviour on real drivers is E3/E5; `SetDisplayConfig` with a source mode but no target mode (relaxed pass) could not be confirmed against hardware |
| 09 Algorithmic efficiency | Applicable | Implemented | Reviewed, no material findings | all loops are O(n²) at most over fewer than 10 monitors; window scan bounded by top-level windows | B-11 (optional) | No measurements taken |
| 21 Search / query / data access | Not applicable | — | Not applicable | The product has no database, index, query layer or paginated data set. Persistent data is one TOML file and one JSON file, each read whole (`config.rs:309-318`, `snapshot.rs:185-194`) | — | — |
| 27 Code quality, unsafe/FFI | Applicable | Implemented | Reviewed, findings recorded | every `unsafe` block in the scope files read line by line; unwrap/expect/index census | B-02, B-03, B-06, B-10 | Clippy and tests are run by the parent |
| 28 Maintainability | Applicable | Implemented | Reviewed, findings recorded | `controller.rs` structure, pure planner functions and their tests | B-10, B-12 | — |
| 30 Configuration and state management | Applicable | Implemented | Reviewed, findings recorded | `config.rs`, phase machine in `controller.rs:474-1207` | B-01, B-03, B-05, B-07 | — |
| 42 Complexity and technical debt | Applicable | Implemented | Reviewed, no material findings | 17 HPD/lock fields on `Controller` (`controller.rs:212-223`) drive one planner | B-07, B-12 | — |
| 45 Implementation / architecture drift | Applicable | Implemented | Reviewed, findings recorded | README 156-160, 175-182, 316-322 against code | B-03, B-07(d), B-09 | README is the only architecture source |
| 46 Dead code and redundancy | Applicable | Implemented | Reviewed, no material findings | grep census of public items | B-12 | `pub` items in a lib crate are not linted as dead |
| 47 Legacy modernization | Applicable | Implemented | Reviewed, no material findings | Edition 2021, `windows-sys` 0.59, `toml` 0.9, `wry` 0.58; legacy config keys migrated in `config.rs:65-139`; legacy autostart value removed in `autostart.rs:197` | B-12 | — |
| 49 Refactoring opportunities | Applicable | Implemented | Reviewed, findings recorded | — | B-02 (helper), B-10, B-12 | Only targeted items; no rewrite proposed |
| 52 Sequencing | Applicable | Implemented | Reviewed, findings recorded | see "Suggested fix order" | — | There is no plan or roadmap file |
| 53 Feasibility / proof of concept | Applicable | Implemented | Partially reviewed | commit messages cite measured timings on the author's hardware | — | No recorded proof for other GPU/dock vendors; DPI and re-entrancy items need a Windows check |
| 54 Rework prevention | Applicable | Implemented | Reviewed, findings recorded | B-01 remedy changes which snapshot recovery uses; do it before further hot-plug work | B-01 | — |
| 57 Premature optimization / abstraction | Applicable | Implemented | Reviewed, no material findings | Stage 4 thread fan-out (`window_restore.rs:445-474`) and per-stage timings are cheap and measured in logs; no speculative abstraction found | — | — |

## Findings

### B-01: "Wake all" leaves a display off when the connected set is smaller than the saved snapshot and includes a monitor not in it
- Primary audit ID / related IDs: 06 / 30, 27, 54
- Type / severity / confidence / evidence class: Defect / P1 / high for the logic, medium for prevalence / E2
- Affected requirements, components, platforms and implementation maturity: README "Restore All", toggle hotkeys; `controller.rs`, `snapshot.rs`, `recovery.rs`; implemented.
- Observed condition: The durable snapshot is replaced only when the live monitor count is at least the saved count (`controller.rs:1749-1757`, also `264-275` and `1080-1088`). Recovery always prefers the durable snapshot; the exact pre-action baseline is used only if no durable snapshot exists (`controller.rs:773-776`). `plan_restore` builds paths only for saved monitors that are connected (`snapshot.rs:326-376`), and `needs_topology_restore` checks only those (`snapshot.rs:266-298`). A connected display that is absent from the snapshot is therefore never activated and never checked.
- Expected condition and source of expectation: README line 129: "Restore All to wake displays"; toggling a display off and on again returns it to its previous state.
- Evidence references and reproduction steps: Saved snapshot {Internal, B, C} from a dock. Laptop now has {Internal, E} (two displays, E not in the snapshot). (1) Press Toggle Externals. `capture_pre_action_state` stores {Internal, E} in `operation_rollback_snapshot` but keeps the durable three-monitor snapshot (`controller.rs:1232-1243`). E is deactivated. (2) Press Toggle Externals again. `trigger_toggle` calls `trigger_on` (`controller.rs:489-494`). The worker gets the durable snapshot. Stage 2 plans only Internal, finds it correct and applies nothing (`recovery.rs:243`). The final check passes (`recovery.rs:372-374`). `RecoveryFinished` records E as disabled and sets `SelectiveOff` with a success summary (`controller.rs:915-927`). (3) Capture Snapshot is refused because the phase is not `ActiveOn` (`controller.rs:1209-1215`).
- Impact, likelihood/exposure and preconditions: The core function fails without an error. The user must re-enable the display in Windows Settings, then capture a snapshot manually. Preconditions are common for laptops: a larger dock layout saved, then a different single monitor elsewhere. A related effect: on an undocked laptop every non-selective wake waits the full `settle_timeout_ms` (4 s default) for the absent dock monitors (`recovery.rs:222-240`), during which Off requests are ignored.
- Root cause or suspected cause: The REVIEW-5 #4 fix protected the dock layout with a count comparison, and recovery was not taught to fall back to the per-operation baseline.
- Simplest recommended remedy: In `trigger_recover_with_context` (`controller.rs:773-776`) choose the snapshot by coverage instead of by presence. Query the available displays. Use the durable snapshot if every available display matches one of its monitors by `stable_key`. Otherwise use `operation_rollback_snapshot` if it covers every available display. Otherwise keep the durable snapshot. Put the rule in a pure function `pick_recovery_snapshot(durable, operation, available_keys)`. In the `RecoveryFinished` handler, when the request was a full wake and an available display is still inactive, append "N connected display(s) are not in the saved layout and were left off" to `last_recovery_summary`.
- Alternatives and tradeoffs: (a) Store one snapshot per connected-monitor set; more robust, medium effort and a file-format change. (b) For displays outside the snapshot, call `SetDisplayConfig(0, NULL, 0, NULL, SDC_APPLY | SDC_USE_DATABASE_CURRENT)`, since selective-off never saves to the Windows database; needs a hardware experiment.
- Dependencies, migration/compatibility risks, relative effort: No file-format change. Effort S.
- Acceptance criteria and verification procedure: Unit tests for the picker: durable {A,B,C}, operation {A,E}, available {A,E} returns operation; available {A,B,C} returns durable; available {A,B} returns durable. On Windows, repeat the three steps above: E returns and the phase is `active_on`.
- Recommended disposition: Fix now.
- Limitations / open questions: Not reproduced on Windows.

### B-02: The window procedure can re-enter a non-reentrant `Mutex<Controller>` on its own thread
- Primary audit ID / related IDs: 04 / 27, 49
- Type / severity / confidence / evidence class: Design risk / P2 / high that re-entry deadlocks, medium-low that re-entry happens in practice / E2 for the structure, E4 for the trigger
- Affected requirements, components, platforms and implementation maturity: daemon liveness; `bin/daemon.rs`, `tray.rs`, `controller.rs`; implemented.
- Observed condition: Every handled message locks `CONTROLLER` (a `std::sync::Mutex`) inside `daemon_wndproc` (`bin/daemon.rs:163-307`). While the lock is held, controller methods call Win32 APIs that wait on another thread or pump messages: `Shell_NotifyIconW` in `add_or_update` and `show_balloon` (`tray.rs:126, 154`), reached from `update_tray_visual` in almost every transition and from every `WM_SETTINGCHANGE` (`bin/daemon.rs:254-261`); `ShellExecuteW` (`controller.rs:1312-1321`, `autostart.rs:56-64` via `controller.rs:1249`); `DefWindowProcW(WM_SYSCOMMAND)` (`controller.rs:977`). There is no re-entrancy guard.
- Expected condition and source of expectation: A window procedure must tolerate re-entry. Windows delivers messages sent from other threads (`WM_DISPLAYCHANGE`, `WM_SETTINGCHANGE`, `WM_DEVICECHANGE`, `WM_POWERBROADCAST`) while a thread waits inside a cross-thread send, and `ShellExecuteW` can run a message pump. A second `lock()` on the same thread never returns (Rust `Mutex` documentation).
- Evidence references and reproduction steps: Static only. Candidate trigger: a display change produces `WM_DISPLAYCHANGE`, `WM_SETTINGCHANGE` and `DBT_DEVNODES_CHANGED` from different senders within milliseconds while Explorer is busy; the first handler is inside `Shell_NotifyIconW` when the second arrives.
- Impact, likelihood/exposure and preconditions: The window thread hangs for good. Hotkeys, tray, timers and worker completions stop. If it happens in `LockedOff`, the input guard keeps swallowing input and `Esc` × 3 posts to a dead thread; only Ctrl+Alt+Del and killing the process recover. Whether the tray call actually admits inbound messages depends on shell internals I could not check here.
- Root cause or suspected cause: Shared state is guarded by a plain mutex taken at the top of the window procedure, and Win32 calls that can re-enter are made beneath it.
- Simplest recommended remedy: Add one helper in `bin/daemon.rs`, `with_controller(hwnd, msg, wparam, lparam, f)`, backed by a thread-local `Cell<bool>`. If the flag is already set, do not lock: re-post the message with `PostMessageW` and return. This is safe for `WM_HOTKEY`, the `WM_APP_*` messages, `WM_DISPLAYCHANGE`, `WM_DEVICECHANGE`, `WM_TIMER`, `WM_SETTINGCHANGE` (post `lparam` 0), `WM_WTSSESSION_CHANGE`, `WM_COMMAND` and the taskbar-created message. For `WM_POWERBROADCAST`, read the event and the `u32` display state before locking and re-post them as a private `WM_APP` message, because the pointer is invalid after return. Route all fifteen handlers through the helper.
- Alternatives and tradeoffs: Move tray updates and `ShellExecuteW` outside the lock (set a dirty flag, act after the guard drops). Narrower, but leaves future calls exposed.
- Dependencies, migration/compatibility risks, relative effort: None. Effort S–M. Removes about 100 lines of repeated lock boilerplate.
- Acceptance criteria and verification procedure: On Windows, a test tool sends `WM_SETTINGCHANGE` to the daemon window from two threads in a tight loop while a third toggles a display every second for five minutes; the daemon still answers `monitor-toggle status` and hotkeys. Code review confirms no handler locks outside the helper.
- Recommended disposition: Before release.
- Limitations / open questions: Confirm on Windows whether `Shell_NotifyIconW` dispatches inbound sent messages (a debug log line on re-entry would settle it).

### B-03: Automatic hot-plug re-disable can escalate to full sleep, workstation lock and input guard
- Primary audit ID / related IDs: 27 / 30, 45
- Type / severity / confidence / evidence class: Defect / P2 / medium (depends on hot-plug event ordering) / E2 for the path, E4 for the timing
- Affected requirements, components, platforms and implementation maturity: README line 160 "Last-screen safety guard" and line 179 "automatic hot-plug re-disables do not re-lock"; `controller.rs`; implemented.
- Observed condition: `plan_selective_display_change` guards the last screen using the display list read on the window thread (`controller.rs:1888-1903`). The worker re-reads the topology later. If the last other display has gone by then, `deactivate_targets_timed` returns `WouldDisableAll`, and for an unlocked session the worker returns `SelectiveNeedsFullSleep` (`controller.rs:2203-2215`). The handler then calls `trigger_off(TargetScope::All, None, None)` (`controller.rs:898-901`), which applies `lock_workstation_on_sleep` and, in the default `hotkey_only` mode, arms the input guard (`controller.rs:586-617`). The job carries no marker that it was automatic (`controller.rs:1164-1172`).
- Expected condition and source of expectation: README: "If disconnecting external monitors leaves zero other active displays … keeps the last remaining screen active so you never hit a black screen when undocking a laptop."
- Evidence references and reproduction steps: Internal panel selectively off, two dock monitors on. Undock. The first monitor disappears, Windows reactivates the internal panel, the handler dispatches `ReDeactivate([internal])` while the second monitor is still listed. The second monitor disappears before the worker's query. Result: the only screen goes dark, input is swallowed and the session may lock.
- Impact, likelihood/exposure and preconditions: Black laptop screen on undock until the hotkey or `Esc` × 3. Needs staggered removal, which docks commonly produce.
- Root cause or suspected cause: `SelectiveNeedsFullSleep` was designed for user-requested selective off and is reused for automatic re-enforcement.
- Simplest recommended remedy: Add `auto_reenforce: bool` to `WorkerJob::DeactivateSelective`. Set it at `controller.rs:1164` and `1044`. In the `WouldDisableAll` arm, when `auto_reenforce && !session_locked`, query displays and return `SelectiveApplied { live_displays }` so the handler reconciles `disabled_keys` and leaves the screen on.
- Alternatives and tradeoffs: None needed.
- Dependencies, migration/compatibility risks, relative effort: None. Effort XS.
- Acceptance criteria and verification procedure: Extract the worker's result mapping into a pure function and unit-test `(WouldDisableAll, auto=true, locked=false)` → reconcile, `(…, auto=false, locked=false)` → full sleep, `(…, locked=true)` → DPMS fallback. Manual undock test with the internal panel selectively off.
- Recommended disposition: Fix now.
- Limitations / open questions: Event ordering not observed.

### B-04: Numeric index selectors change meaning after a toggle; key selectors match by substring
- Primary audit ID / related IDs: 06 / 08, 45
- Type / severity / confidence / evidence class: Defect / P3 / high / E2
- Affected requirements, components, platforms and implementation maturity: README line 300 ("1-based index"); CLI and hand-written config rules; `display/ccd.rs`, `display/mod.rs`.
- Observed condition: `query_displays` sorts active displays first (`ccd.rs:369-376`) and `matches_selector` compares a numeric selector with the position in that list (`mod.rs:147-149`). After display 2 of three is turned off it moves to position 3, and "2" now names the former display 3. `toggle 2` twice therefore turns off two displays instead of toggling one (`controller.rs:490-510`). Separately, a full `stable_key` passed by the tray and the panel is matched with `contains` (`mod.rs:151`), so a key that is a prefix of another key (for example `…uid256` and `…uid2560`, or `edid:30ae:61e9:2` and `…:21`) selects both.
- Expected condition and source of expectation: A selector identifies the same display before and after a toggle.
- Evidence references and reproduction steps: As above; the indices printed by `monitor-toggle monitors` come from the same sorted list (`bin/cli.rs:700-725`).
- Impact, likelihood/exposure and preconditions: Wrong display turned off for users of numeric selectors. The substring collision needs two near-identical keys and is unlikely.
- Root cause or suspected cause: Index is derived from a state-dependent order.
- Simplest recommended remedy: Make the order state-independent: sort by `stable_key` (or by role, then key) in `query_displays`, and let callers that need "active first" sort locally. In `matches_selector`, if the selector equals any display's `stable_key` exactly, treat it as an exact match only (resolve in `resolve_scope_keys`, which sees the whole list).
- Alternatives and tradeoffs: Remove index selectors from the CLI and README; simpler but a small breaking change.
- Dependencies, migration/compatibility risks, relative effort: Display order in CLI output and the tray menu changes. Effort S.
- Acceptance criteria and verification procedure: Unit test: three displays, resolve "2", mark it inactive, resolve "2" again, same key. Unit test: two keys where one is a prefix of the other, exact selector returns one key.
- Recommended disposition: Before release.
- Limitations / open questions: None.

### B-05: Invalid `config.toml` at startup is replaced by defaults and later overwritten
- Primary audit ID / related IDs: 30 / 06
- Type / severity / confidence / evidence class: Defect / P3 here (D rated P2) / high / E2
- Affected requirements, components, platforms and implementation maturity: `bin/daemon.rs:48-54`, `controller.rs:1263, 1281, 1288, 1295, 1381, 1386`, `config.rs:321-332`.
- Observed condition: A parse or validation error at startup is only logged and defaults are used in memory. Any later tray toggle or panel save writes those defaults over the user's file. Unknown keys are ignored silently (no `deny_unknown_fields`), and `save` drops the comments of the generated template.
- Expected condition and source of expectation: Invalid configuration fails safely and visibly; user data is not destroyed.
- Evidence references and reproduction steps: Break a quote in `config.toml`, restart the daemon, toggle "Start Minimized to Tray" in the tray.
- Impact, likelihood/exposure and preconditions: Loss of custom rules after a hand edit, which the tray's "Open config.toml" invites.
- Root cause or suspected cause: Load failure is not carried into controller state.
- Simplest recommended remedy: Same as D-01. On load failure copy the file to `config.toml.invalid-<unix_ms>` before the first save, push the error into `hotkey_warnings` and show a tray balloon.
- Alternatives and tradeoffs: Refuse all saves until a reload succeeds; stricter but blocks the panel.
- Dependencies, migration/compatibility risks, relative effort: None. Effort S.
- Acceptance criteria and verification procedure: With a broken file, the daemon shows a warning, and after a tray toggle the original text still exists on disk under the backup name.
- Recommended disposition: Before release. Merge with D-01.
- Limitations / open questions: None.

### B-06: `InputGuardHandle::stop` posts a second `WM_QUIT` after the thread has been joined
- Primary audit ID / related IDs: 27
- Type / severity / confidence / evidence class: Defect / P3 / high for the code path, low probability of harm / E2
- Affected requirements, components, platforms and implementation maturity: `input_guard.rs:123-146`.
- Observed condition: `stop(mut self)` posts `WM_QUIT`, joins the thread, then `self` is dropped. `Drop` sees `thread_id != 0` and calls `PostThreadMessageW(thread_id, WM_QUIT, …)` again. The join closed the last handle, so the id can already belong to another thread in the session.
- Expected condition and source of expectation: A thread id is not used after the thread object is released.
- Evidence references and reproduction steps: Code reading.
- Impact, likelihood/exposure and preconditions: If the id was reused by a thread with a message queue, that thread's message loop exits. The window is microseconds wide.
- Root cause or suspected cause: `stop` does not clear the id.
- Simplest recommended remedy: Set `self.thread_id = 0` in `stop` after the join, or reduce `stop` to `drop(self)` and keep the logic only in `Drop` with the id cleared after posting.
- Alternatives and tradeoffs: None.
- Dependencies, migration/compatibility risks, relative effort: None. Effort XS.
- Acceptance criteria and verification procedure: Code review: exactly one `PostThreadMessageW` per guard lifetime.
- Recommended disposition: Fix now.
- Limitations / open questions: None.

### B-07: Four small state-machine residuals
- Primary audit ID / related IDs: 30 / 42, 45
- Type / severity / confidence / evidence class: Defect (a, b), Design risk (c), drift (d) / P3 / medium-high / E2
- Affected requirements, components, platforms and implementation maturity: `controller.rs`.
- Observed condition:
  - (a) A failed lock before full sleep sets `phase = ActiveOn` unconditionally (`controller.rs:832-834`). If the sleep was requested from `SelectiveOff`, displays stay disabled while the phase says active; a per-monitor toggle then reports "No active display matched" and cannot turn the display on.
  - (b) After a mid-flight reactivation the handler arms a 300 ms timer (`controller.rs:874-877`). If the 400 ms cooldown has not elapsed the planner returns `None` (`controller.rs:1916-1918`) and no further timer is armed, so `disabled_keys` keeps a display that is on.
  - (c) `tray_displays` is both the tray menu cache and the baseline for hot-plug diffs (`controller.rs:1076`, `1514`). Opening the tray menu between a hot-plug and its `WM_DISPLAYCHANGE` hides the change from `other_topology_changed`.
  - (d) `should_wake_on_session_unlock` is true in every phase except `Recovering` (`controller.rs:2118-2120`), so with the option on, each unlock in `ActiveOn` runs a full recovery (wake pulse, mouse nudge, DDC write, settle wait). README line 180 says "from full sleep or SelectiveOff".
- Expected condition and source of expectation: Phase reflects display state; README for (d).
- Evidence references and reproduction steps: As cited.
- Impact, likelihood/exposure and preconditions: Minor and mostly self-healing on the next display event; (a) needs `LockWorkStation` to fail.
- Root cause or suspected cause: Edge transitions added incrementally.
- Simplest recommended remedy: (a) derive the phase from a fresh display query, as the `Failed` arm does (`controller.rs:809-819`). (b) when the planner returns `None` because of cooldown inside the HPD window, arm `TIMER_HPD_SETTLE` for the remaining cooldown. (c) add a separate `hpd_baseline: Vec<DisplayInfo>` field updated only in `on_display_change` and the worker-result handlers. (d) restrict to `LockedOff | SleepingNormal | SelectiveOff | RecoveryFailed`, or change the README.
- Alternatives and tradeoffs: None.
- Dependencies, migration/compatibility risks, relative effort: None. Effort S in total.
- Acceptance criteria and verification procedure: Unit tests on the pure planners for (b) and (d); code review for (a) and (c).
- Recommended disposition: Before release; (d) decision required.
- Limitations / open questions: None.

### B-08: Automatic snapshot capture in `ActiveOn` is not debounced
- Primary audit ID / related IDs: 06 / 30
- Type / severity / confidence / evidence class: Design risk / P3 / low-medium / E4
- Affected requirements, components, platforms and implementation maturity: `controller.rs:1078-1090`.
- Observed condition: Every `WM_DISPLAYCHANGE` in `ActiveOn` (session unlocked) captures the live topology and replaces the saved one if the monitor count is not lower. There is no settle delay and no check of `last_console_display_state`.
- Expected condition and source of expectation: The saved layout is a known-good layout (file name `last-known-good.json`).
- Evidence references and reproduction steps: Assumed sequence: monitors re-enumerate after a display wake before the console-display-on notification reaches the daemon, or with `recover_on_system_wake = false`. A transient layout with the full count is saved, and the following recovery restores that layout.
- Impact, likelihood/exposure and preconditions: The saved layout can be replaced by a transient one. Depends on driver event order.
- Root cause or suspected cause: Capture on the event itself.
- Simplest recommended remedy: On `WM_DISPLAYCHANGE` in `ActiveOn`, arm a second timer (for example `TIMER_SNAPSHOT_SETTLE`, 3000 ms) and capture in `on_timer` only if the phase is still `ActiveOn`, the session is unlocked and the console display is on.
- Alternatives and tradeoffs: Leave as is and rely on manual Capture Snapshot.
- Dependencies, migration/compatibility risks, relative effort: None. Effort XS.
- Acceptance criteria and verification procedure: Log shows one capture per burst of display changes, 3 s after the last one.
- Recommended disposition: Defer or fix with B-01.
- Limitations / open questions: Needs observation on DisplayPort monitors that drop hot-plug detect in standby.

### B-09: The daemon process is DPI-unaware
- Primary audit ID / related IDs: 45 / 08
- Type / severity / confidence / evidence class: Unexpected gap / P3 / medium-high / E2
- Affected requirements, components, platforms and implementation maturity: `tray.rs:1` ("DPI- & taskbar-theme-aware"), `tray.rs:82`, `build.rs:42-43`, `window_restore.rs`.
- Observed condition: `build.rs` embeds only an icon resource. No manifest is embedded and no source file calls a DPI-awareness API (grep for "dpi" in `src` finds only the comment). A process without either is DPI-unaware, so `GetSystemMetrics(SM_CXSMICON)` returns 16 at any scale, and `GetWindowRect`, `GetMonitorInfoW` and `SetWindowPos` use virtualized coordinates.
- Expected condition and source of expectation: The module comment; a tool that moves other applications' windows across monitors should work in physical pixels.
- Evidence references and reproduction steps: As cited.
- Impact, likelihood/exposure and preconditions: Blurry tray icon above 100 % scaling. Window restore stays self-consistent but rounds through virtualized coordinates on mixed-DPI setups (the 12-pixel tolerance at `window_restore.rs:238-243` absorbs most of it).
- Root cause or suspected cause: No manifest.
- Simplest recommended remedy: Call `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` at the top of `main` in `bin/daemon.rs` and in the CLI before standalone recovery (feature `Win32_UI_HiDpi`), or embed a manifest through the existing `.rc` file.
- Alternatives and tradeoffs: Correct the comment and accept the behaviour.
- Dependencies, migration/compatibility risks, relative effort: Changes the coordinate space of window capture and restore; needs a mixed-DPI test. Effort S.
- Acceptance criteria and verification procedure: Tray icon is sharp at 150 % and 200 %. A window on a 150 % monitor returns to the same physical rectangle after an off/on cycle next to a 100 % monitor.
- Recommended disposition: Decision required.
- Limitations / open questions: Not observed on hardware.

### B-10: Win32 error codes are classified by substring matching on message text
- Primary audit ID / related IDs: 28 / 27, 49
- Type / severity / confidence / evidence class: Design risk / P3 / high / E2
- Affected requirements, components, platforms and implementation maturity: `controller.rs:2259`, `recovery.rs:50-52`, `ipc.rs:801-803`.
- Observed condition: Locked-session handling tests `e.contains("error 5")`, which also matches errors 50–59 and 500–599 and depends on the wording of `ccd.rs:552-555`. The unlock retry uses `ends_with("error 5")`. The IPC client maps timeouts with `msg.contains("timed out")`.
- Expected condition and source of expectation: Control flow depends on a typed code.
- Evidence references and reproduction steps: As cited.
- Impact, likelihood/exposure and preconditions: A reworded message or another code silently changes locked-session behaviour, the area changed most recently.
- Root cause or suspected cause: `Result<_, String>` throughout.
- Simplest recommended remedy: Introduce `pub struct CcdError { pub code: Option<u32>, pub message: String }` with `Display`, return it from `deactivate_targets_timed` and `apply_snapshot_with_targets`, and compare `code == Some(5)` or `Some(31)`. Leave other `String` errors alone.
- Alternatives and tradeoffs: Keep strings but match `"error 5 ["` exactly; cheaper, still brittle.
- Dependencies, migration/compatibility risks, relative effort: Local signature changes. Effort S.
- Acceptance criteria and verification procedure: No `contains("error` or `ends_with("error` remains; existing tests updated.
- Recommended disposition: Before the next change to locked-session logic.
- Limitations / open questions: None.

### B-11: Idle polling in the pipe server and the status path
- Primary audit ID / related IDs: 09 / 57
- Type / severity / confidence / evidence class: Optimization / P4 / high / E2
- Affected requirements, components, platforms and implementation maturity: `ipc.rs:551-566`, `web_server.rs:580, 593`, `controller.rs:1466`, `ui/app.js:1775`.
- Observed condition: The pipe server cancels `ConnectNamedPipe` after 250 ms, closes the instance and creates a new one, four times a second for the life of the daemon, although `poke_pipe_for_shutdown` already exists to unblock it. Between close and create no instance exists when no client is being served. Each panel poll (every 1.5 s) queries `QDC_ALL_PATHS` twice, the second time while holding the controller lock.
- Expected condition and source of expectation: An idle tray utility does no periodic work.
- Evidence references and reproduction steps: As cited.
- Impact, likelihood/exposure and preconditions: Small wake-up and CPU cost; window thread briefly blocked during polls.
- Root cause or suspected cause: Bounded waits used as the shutdown mechanism.
- Simplest recommended remedy: Give the connect wait a long deadline (the poke ends it at shutdown). Pass the already-queried display list into `build_status_for_http`.
- Alternatives and tradeoffs: Leave as is.
- Dependencies, migration/compatibility risks, relative effort: None. Effort XS.
- Acceptance criteria and verification procedure: Daemon shutdown still completes within one second; one CCD query per poll in a debug log.
- Recommended disposition: Defer.
- Limitations / open questions: Not measured.

### B-12: Optional clean-up
- Primary audit ID / related IDs: 46 / 28, 42, 47, 49, 05
- Type / severity / confidence / evidence class: Optional enhancement / P4 / high / E2
- Affected requirements, components, platforms and implementation maturity: see below.
- Observed condition: Unused items: `hotkey::current_modifiers_pressed` (`hotkey.rs:202`), `WM_APP_EXIT` (`controller.rs:50`), `TrayManager::show_context_menu` (`tray.rs:160`), `Controller.ui_url`, which is never assigned (`controller.rs:198, 292`). `Cargo.toml` declares no `rust-version` although `Option::is_none_or` (`tray.rs:449`) needs Rust 1.82. About fifteen `extern` declarations are hand-written (`ipc.rs:62-95`, `controller.rs:57-66`, `logging.rs:26-29`, `recovery.rs:19-22`); I checked each signature and all are correct.
- Expected condition and source of expectation: None; no deficiency established.
- Evidence references and reproduction steps: grep census.
- Impact, likelihood/exposure and preconditions: Negligible.
- Root cause or suspected cause: Normal residue.
- Simplest recommended remedy: Delete the four unused items; add `rust-version = "1.82"`. Splitting `controller.rs` (2 387 lines of code plus 700 of tests) is not recommended now: its pure planners are already separated and tested, and a split has no concrete benefit beyond the helper in B-02.
- Alternatives and tradeoffs: Do nothing.
- Dependencies, migration/compatibility risks, relative effort: None. Effort XS.
- Acceptance criteria and verification procedure: `cargo clippy -D warnings` still passes.
- Recommended disposition: Defer.
- Limitations / open questions: None.

## Suggested fix order (ID 52)

1. B-01 and B-03 first: both change what the recovery and hot-plug paths do, and later hot-plug work should build on the corrected behaviour.
2. B-02 next: it touches only `bin/daemon.rs` and is independent.
3. B-06 and B-07(a, b) are one-line to ten-line changes and can go with step 1.
4. B-10 before any further locked-session change.
5. B-04, B-05 (with D-01), B-09 and B-07(d) need a product decision each; B-08, B-11 and B-12 can wait.

## Positive assurances (leave alone)

- **CCD FFI.** `QueryDisplayConfig` retry on `ERROR_INSUFFICIENT_BUFFER` with truncation to returned counts (`ccd.rs:81-114`); correct size fields on every `DISPLAYCONFIG_*` packet; virtual-mode index decoding (`ccd.rs:239-273`); mode remapping that checks type, id and adapter before reuse (`ccd.rs:572-620`); `SDC_SAVE_TO_DATABASE` deliberately omitted for selective off.
- **No release-reachable panic on external data.** The two `expect` calls in `snapshot.rs:249, 283` and the one in `web_server.rs:741` are guarded by construction; every `clamp` in `window_restore.rs:263-280, 302-305` has `min <= max`; string slicing in `config.rs:80-84` and `mod.rs:105-113` is boundary-checked; snapshot arithmetic in `web_server.rs:650-664` is widened to `i64`. `lock().expect` can only fire after another panic, which already aborts.
- **Stale-completion protection.** Operation ids with `should_apply_completion` and the worker's three supersede checks (`controller.rs:350-361, 793-799, 2140, 2184, 2191, 2221`) correctly close REVIEW-5 #5.
- **Atomic persistence.** `write_atomic` uses a unique temp file, `sync_all`, `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` and a process-wide writer lock (`win_util.rs:9-60`).
- **Lock ordering.** Controller → `ACTIVE_SHARED` → guard state, and Controller → writer/logger, are the only nestings; the hook thread never takes the controller lock. No inversion found.
- **Bounded external waits.** DDC workers are capped at eight with a shared 750 ms budget (`ddc.rs:30-53, 150-178`); pipe I/O drains cancelled overlapped operations before freeing buffers (`ipc.rs:635-641`); the input guard fails open if a hook cannot be installed (`input_guard.rs:160-185`).
- **Restore planner.** Exact-identity reservation before model fallback, refusal of ambiguous same-model matches, and augmenting-path source assignment (`snapshot.rs:322-496`) are correct and well tested.
- **Dependency surface.** A hand-rolled loopback HTTP server and pipe protocol are justified here: adding an async runtime would cost more than the 300 lines they replace.

## Cross-domain notes

- **For D (merge):** B-05 is the same condition as D-01.
- **For C (tests):** B-01, B-03 and B-07(b, d) each come with a pure-function unit test in the acceptance criteria; none exists today. There is no test of worker result mapping.
- **For C/D (IPC):** between `CloseHandle` and the next `CreateNamedPipeW` in the 250 ms accept cycle (`ipc.rs:563-566`) no pipe instance exists, and `FILE_FLAG_FIRST_PIPE_INSTANCE` is used only on the first creation. The client's server-identity check limits the consequence; B-11's remedy also removes the gap.
- **For A (UX):** after B-01's failure the panel shows `selective_off` with a success summary; the remedy adds a message. Exiting the daemon while displays are selectively off leaves them off (`controller.rs:1563-1588`); no restore-on-exit option exists.
- **For the parent (ID 44):** all Windows behaviour here is unverified at runtime. B-02 and B-03 depend on message and hot-plug ordering that only a Windows session can confirm.

## Blockers

None for the static review. Runtime confirmation of B-01, B-02, B-03, B-08 and B-09 requires a Windows machine with at least two external displays.
