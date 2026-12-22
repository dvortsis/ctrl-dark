# Specialist A — Product, UX and completion

- **Baseline:** AUD-2026-12-22, revision `c798a8b` (branch `claude/project-thread-zazp4l` == `main`), clean tree.
- **Execution mode:** Completed / pre-release single-user Windows utility (no installer, no published release, no telemetry).
- **Assigned IDs:** 01, 02, 03, 11, 12, 13, 14, 15, 16, 17, 43, 50, 51, 56, 58.
- **Scope inspected:** `README.md` (requirements baseline), `docs/REVIEW-5.md`, `src/config.rs`, `src/hotkey.rs`, `src/display/mod.rs` (scope resolution), `src/controller.rs` (toggle/off/preview decision logic, planner, session lock/unlock, display-change handler, worker completion, tray command handling, config apply/reload, IPC dispatch), `src/web_server.rs` (state, validation, action handlers), `src/tray.rs` (menu), `src/bin/cli.rs` (commands/flags, bench), `src/bin/daemon.rs` (config load, tray messages), `src/ui/index.html`, `src/ui/app.js` (all), `src/ui/styles.css` (tokens, focus, motion, forced-colors, target sizes), `tests/ui/control-panel.spec.js` (test inventory), `playwright.config.js`.
- **Exclusions:** Windows-only runtime behaviour (CCD/DDC/input hooks/WebView2) could not be executed; display recovery internals, IPC/HTTP security, launcher and window-restore internals belong to specialists B–D. No cargo/npm/Playwright run (parent runs them). No assistive-technology or live-WebView testing.
- **Commands/tests run:** read-only `git`, `grep`, `sed` only. No tests executed by this specialist. All evidence is **E2 (verified static)** unless marked otherwise.

## Summary

The product is feature-complete against the README and the REVIEW-5 fixes in my areas landed (verified below; one only partially). The Control Panel is unusually mature for a personal utility: draft safety, optimistic concurrency, focus preservation, reduced-motion / forced-colors / coarse-pointer CSS, alert precedence and a confirm step on delete.

Three material (P2) defects remain, all in state-combination or recovery paths rather than the happy path:

1. **A-01** — a keep-layout profile can still put *every* display to sleep (default: input-locked) when the daemon is in `ActiveOn` but the display to keep is currently inactive. The REVIEW-5 #7/#8 fixes only cover the `SelectiveOff` phase.
2. **A-02** — a `config.toml` that fails to parse is silently replaced by defaults in memory, and the next save from the tray or panel overwrites the user's file (profiles and hotkeys lost). The README actively encourages hand-editing.
3. **A-03** — "Test Layout Now" loses its 15-second auto-revert for the rest of the dialog session after any earlier in-dialog error (REVIEW-5 #16 partially regressed in that path).

The remainder are P3 behaviour/UX consistency items, P4 documentation drift, and a missing roadmap (now proposed in §58).

## Coverage

| audit_id | applicability | maturity | disposition | evidence | findings | limitations |
|---|---|---|---|---|---|---|
| 01 Product requirements and functionality | Applicable | Complete, pre-release | Reviewed, findings recorded | README §Everyday use/Wake mode/Settings/CLI vs `config.rs:193-291`, `controller.rs:363-448,474-738`, `cli.rs:38-134`, `tray.rs:172-312` | A-01, A-04, A-12 | README is the only requirements source; no acceptance criteria exist beyond it. |
| 02 Feature necessity and scope | Applicable | Complete | Reviewed, findings recorded (proposals only) | `cli.rs:123-134,523-548` (bench), `ipc.rs:412-432` + `controller.rs:1706-1724` (unused IPC verbs), `config.rs:48-51,66-122` (legacy selector forms) | A-11, A-12 | No usage data; proposals are not removal recommendations. |
| 03 Competitive analysis and best practices | Applicable (brief) | n/a | Reviewed, no material findings | Own knowledge of NirSoft MultiMonitorTool/ControlMyMonitor, DisplayFusion monitor profiles, Twinkle Tray (DDC power), Windows `Win+P` (E3/E4, no browsing) | Notes in §03 below; A-04 | Not verified against current competitor releases. |
| 11 UX/UI design | Applicable | Complete | Reviewed, findings recorded | `index.html`, `app.js:487-520,527-655,742-833,1405-1456`, `tray.rs:172-312` | A-03, A-04, A-06, A-07, A-09 | Static review; no rendered inspection by this specialist. |
| 12 Accessibility | Applicable | Complete; automated axe suite exists | Partially reviewed, findings recorded | `styles.css:174,1317-1364`, `index.html:15,48-53,331-456`, `app.js:205-262,1405-1445`, spec tests at `control-panel.spec.js:313,585` | A-10 | Manual keyboard/screen-reader/WebView2 checks not possible here; axe results are the parent's (E5 for AT behaviour). |
| 13 Feature interoperability and behavioural consistency | Applicable | Complete | Reviewed, findings recorded | `controller.rs:474-511,526-738,1759-1812`, `display/mod.rs:158-237`, `web_server.rs:601-617`, `controller.rs:1513-1530` | A-01, A-04, A-07, A-09 | Planner traced by hand; not executed. |
| 14 Business logic and functional accuracy | Applicable | Complete, unit-tested planner | Reviewed, findings recorded | Same as 13 plus planner tests `controller.rs:2486-3100`, `hotkey.rs:22-83` | A-01, A-05 | No Windows run; boundary cases reasoned from source. |
| 15 Automation and intelligent defaults | Applicable | Complete | Reviewed, findings recorded | `config.rs:193-291,362-408`, `daemon.rs:48-54`, `controller.rs:264-286` | A-02, A-07, A-11 | — |
| 16 User control and error prevention | Applicable | Complete | Reviewed, findings recorded | `app.js:1070-1100,1405-1456,1586-1611`, `controller.rs:1245-1361,1384-1389`, `hotkey.rs:56-61` | A-02, A-03, A-05, A-06 | — |
| 17 Internationalization | Partially applicable — English-only personal tool with no localization requirement; Unicode handling, locale formats and keyboard layouts still apply | Complete | Reviewed, findings recorded | `app.js:981-999,512-514`, `display/mod.rs:134-155`, `config.rs:415-433` (Unicode selector test) | A-08 | No string-resource/RTL review needed (no localization in scope). |
| 43 Requirements reconciliation and traceability | Applicable | Complete | Reviewed, findings recorded | Traceability table below | A-04, A-12 | Spot-checked numeric claims only (HPD constants, log rotation, Esc×3, DDC budget). |
| 50 Feature utilization | Applicable in intent only | Pre-release, single user | Partially reviewed | Code reachability only: `ipc.rs:427-430` unused by any client; `always_bounce_monitors` has no panel control | A-12 | No usage evidence exists (no telemetry by design); production utilization unverified. |
| 51 Implementation completeness and gaps | Applicable | Complete | Reviewed, findings recorded | No TODO/placeholder paths found in inspected files; gaps listed in A-04, A-06, A-12, A-13 | A-04, A-06, A-12, A-13 | — |
| 56 Requirement-to-implementation alignment | Applicable | Complete | Reviewed, findings recorded | Traceability table below | A-01, A-04, A-07, A-12 | — |
| 58 Remaining development roadmap | Applicable | No plan file exists | Reviewed, findings recorded | Repo has no plan/roadmap; `docs/REVIEW*.md` are retrospective only | A-13 (+ proposed roadmap §58) | Must be merged with B–D findings by the parent. |

### REVIEW-5 fixes verified in my areas

| REVIEW-5 # | Status | Evidence |
|---|---|---|
| 7 factory profile / unmatched keep | Landed | `config.rs:193-201` (no default rule), `controller.rs:1766-1783` (`UnmatchedKeep`), test `controller.rs:2987` |
| 8 profile switch waking excluded monitor | Landed | `controller.rs:502` (`is_explicit_keep_layout` routes to planner), test `:3003` |
| 9 partially matched keep list | Landed | `controller.rs:647-666` (refuses when a keep display is absent from the snapshot) |
| 13 autostart overwritten by unrelated save | Landed | `app.js:1716-1721`, `controller.rs:1416-1424` |
| 15 rename changes selectors | Landed | `app.js:1159-1186,1232-1246` (original selectors preserved on untouched rows) |
| 16 Test Layout leaves change/lock after Cancel | **Partially** — lock suppressed (`controller.rs:513-515`), deterministic apply, timed revert present, but see **A-03** | `app.js:1405-1445` |
| 17 errors disappearing | Landed | `app.js:56-59,228-262` |
| 18 misleading failed/recovering actions | Landed | `app.js:506-510,104-123,1741-1750` |
| 19 mirrored displays overlap | Landed | `app.js:565-655` |
| 20 theme reset after restart | Landed | `config.rs:269-270`, `web_server.rs:1071-1078` |

### Requirement → implementation traceability (43/56)

| README claim | Implementation | Status |
|---|---|---|
| Default hotkeys `Ctrl+Alt+M` / `Ctrl+Alt+E` / `Ctrl+Alt+Shift+M` | `config.rs:193-201`, `controller.rs:367-389` | Aligned |
| `Esc`×3 within 2 s unlocks `hotkey_only` | `input_guard.rs:367-374` | Aligned (window value not re-derived line by line) |
| Settings defaults table (all 15 rows) | `config.rs:217-291` | Aligned |
| `settle_timeout_ms` 0–30000 | `config.rs:301-306`, `app.js:1668-1674` | Aligned |
| `action` is `"toggle"` or `"off"`; empty hotkey = tray-only | `config.rs:30-36`, `controller.rs:391-409`, `tray.rs:191-198` | Aligned |
| Additive selective off | `controller.rs:702-721,1794-1811`, test `:2486` | Aligned |
| Last-screen safety guard | `controller.rs:1808-1810` (sleep-all instead of zero active), HPD guard tests `:2704` | Aligned |
| HPD 500 ms settle / 3 s window / 400 ms cooldown / max 2 | `controller.rs:70-72,1115` | Aligned |
| Lock on sleep; `hotkey_only` stands down under lock | `controller.rs:591-595` | Aligned in code; not visible in UI (**A-07**) |
| Wake on unlock from full sleep and `SelectiveOff` | `controller.rs:1004-1010,2118-2120` | Aligned |
| Snapshot rejected unless all displays active | `controller.rs:1209-1218` | Aligned; tray rejection is silent (**A-06**) |
| "`Ctrl+Alt+M` … wake and recover all monitors"; Common mistakes: "Run **Wake All** (`Ctrl+Alt+M`)" (README:332) | `controller.rs:474-511` — in `SelectiveOff`, toggle-all sleeps the remaining displays | **Contradiction (A-04)** |
| "Reload Config (`monitor-toggle daemon` / tray menu)" (README:210) | CLI has only `daemon start\|stop\|status` (`cli.rs:158-162`); `IpcRequest::ReloadConfig` has no client | **Unsupported claim (A-12)** |
| CLI reference table | `cli.rs:38-134` | Aligned; `config path\|init` and `launch` are undocumented (**A-12**) |
| "edit them from the Control Panel…" (all settings) | No panel control for `recovery.always_bounce_monitors` | Minor gap (**A-12**) |
| Default template in README `<details>` | `config.rs:367-406` differs in key order and example rule | Doc drift (**A-12**) |
| Pipe name `\\.\pipe\monitor-toggle-v1` (README:54) vs `…-v1-s<session>-<sid>` (security section) | Session/SID-scoped name per security section | Doc inconsistency (**A-12**) |
| Draft safety, Discard, Record/Esc, theme immediate | `app.js:61-68,479,1004-1012,176-197,1639-1647` | Aligned |
| Test Layout preview with Keep/Revert | `app.js:1405-1456` | Aligned with defect **A-03** |

### 03 — Competitive notes (brief, own knowledge, E3/E4)

- Comparable tools: NirSoft MultiMonitorTool (CLI enable/disable + saved configs), DisplayFusion (monitor profiles with hotkeys), Twinkle Tray / ControlMyMonitor (DDC/CI power-off without topology change), Windows `Win+P`.
- Ctrl + Dark's differentiators are real and worth protecting: staged recovery, window-bounds restore, `hotkey_only` input guard with failsafe, lock/unlock integration, HPD re-enforcement.
- Meaningful gaps versus mature peers, all optional (P4, backlog): (a) a way to turn **on** a single display or return to "all on" from the tray without hard recovery (see A-04); (b) distribution — signed installer / winget, versioned release (planned work, §58); (c) idle/scheduled triggers. None is required by the README scope.

## Findings

### A-01: Keep-layout profile sleeps every display when its keep target is inactive in the `ActiveOn` phase
- Primary audit ID / related IDs: 14 / 13, 15, 16, 56
- Type / severity / confidence / evidence class: Defect / Medium (P2) / High for the planner path, Medium for reachability on real hardware / E2
- Affected requirements, components, platforms and implementation maturity: README "protecting against black screens"; REVIEW-5 #7 intent ("keep list with zero *usable* matches must not sleep all"); `plan_selective_off`, `trigger_toggle`, `on_display_change`; complete code.
- Observed condition: `plan_selective_off` only takes the `ApplyFilteredKeep` branch when `*phase == DaemonPhase::SelectiveOff` (`controller.rs:1784-1792`). In `ActiveOn` with displays A (active) and B (available, inactive), a profile `include = [B]` gives `off_keys=[A]`, `keep_displays=[B]`, falls through to `active_off_keys=[A]`, and because that equals every active display returns `SleepAll` (`:1808-1810`). With default `wake_mode = hotkey_only` the input guard arms. The same phase mismatch makes the panel's "Restore All" button on an OFF monitor card (`app.js:757`) and the tray "Toggle X [OFF]" item a silent no-op: `trigger_toggle` has no `ActiveOn` branch (`controller.rs:474-510`) so it calls `trigger_off(Monitor(B))` → `NoOp` (`:732-734`), while the API answers "Display toggle queued".
- Expected condition and source of expectation: A profile whose purpose is "keep B on" must either activate B or refuse with an explanation; it must never blank the last screen. Source: README last-screen guard and REVIEW-5 #7/#8 remediation.
- Evidence references and reproduction steps: `ActiveOn` with an inactive available display is reachable because `on_display_change` in `ActiveOn` only refreshes the snapshot and never re-derives the phase (`controller.rs:1078-1091`), whereas startup does (`:277-286`). Repro (Windows): start daemon with two displays on → `Win+P` → "PC screen only" (or disable the external in Settings) → trigger a profile that includes only the external. Unit repro: call `plan_selective_off(&DaemonPhase::ActiveOn, &[A active, B inactive], &Profile{include:[B]}, true)` → `SleepAll`.
- Impact, likelihood/exposure and preconditions: All screens go dark and input is suppressed until Esc×3 / hotkey; user sees the opposite of what the profile promises. Requires a display disabled outside the app while the daemon runs — plausible for a laptop/dock user who also uses `Win+P`.
- Root cause or suspected cause: Planner and toggle logic key off the daemon's phase instead of the live topology; phase is not re-synchronised on external topology changes.
- Simplest recommended remedy: (1) In `plan_selective_off`, drop the `*phase == SelectiveOff` condition so an explicit keep layout with any inactive keep display returns `ApplyFilteredKeep` when `has_snapshot`, and returns a new refusal (reuse `UnmatchedKeep` message path, e.g. "keep display is off and no snapshot is available") when not; an explicit keep layout must never reach the `SleepAll` return at `:1808`. (2) In `trigger_toggle`, run the existing `SelectiveOff` branch whenever the live list contains an available inactive display, not only when `phase == SelectiveOff` (so an OFF monitor's "Restore All" maps to `trigger_on`).
- Alternatives and tradeoffs: Re-derive `phase`/`disabled_keys` in `on_display_change` while `ActiveOn` (mirrors startup). Broader behavioural change: HPD re-enforcement would then start "defending" a display the user disabled in Windows; not recommended without specialist C's review.
- Dependencies, migration/compatibility risks, relative effort: Touches the planner covered by tests at `controller.rs:2486-3020`; S.
- Acceptance criteria and verification procedure: New unit tests: (a) `ActiveOn`, A on / B off, `Profile{include:[B]}`, snapshot present → `ApplyFilteredKeep([B])`; (b) same without snapshot → refusal, never `SleepAll`; (c) `Except`/`Profile` keep scopes can only yield `SleepAll` when the user's scope explicitly resolves to all displays without a keep list. Existing planner tests stay green. Manual: `Win+P` scenario above activates the external instead of blanking.
- Recommended disposition: Fix now.
- Limitations / open questions: Whether `ApplyFilteredSnapshot` copes with a display that Windows (not the app) disabled is a runtime question for specialist C.

### A-02: An unparseable `config.toml` is silently replaced by defaults and then overwritten on the next save
- Primary audit ID / related IDs: 16 / 15, 01, 51
- Type / severity / confidence / evidence class: Defect (data-loss path) / Medium (P2) / High / E2
- Affected requirements, components, platforms and implementation maturity: README "Settings reference" (edit in a text editor, then Reload Config) and "Data locations and backups"; `daemon.rs`, `Controller::reload_config`, `AppConfig::save`; complete code.
- Observed condition: At startup a parse/validation error is only logged and `AppConfig::default()` is used (`daemon.rs:48-54`). Nothing marks the config as "not loaded". Every later write path serialises the in-memory defaults over the user's file: tray toggles (`controller.rs:1259-1296`), panel theme change (`:1384-1389`, fired by a single radio click), any panel save (`:1434-1441`). `Reload Config` failure is also log-only (`:1359`) — the tray gives no sign the edit was rejected and the old config stays live.
- Expected condition and source of expectation: A user's hand-edited file (profiles, hotkeys) must not be destroyed because of one syntax error; the user must be told the file was rejected. Source: README invites manual editing and names the file as the thing to back up.
- Evidence references and reproduction steps: Add a stray `[` to `%APPDATA%\monitor-toggle\config.toml`, restart the daemon, right-click tray → toggle "Start Minimized to Tray". File now contains defaults; custom `[[hotkeys.monitor_hotkeys]]` entries are gone.
- Impact, likelihood/exposure and preconditions: Loss of all custom profiles/hotkeys; hotkeys silently revert to defaults in the meantime. Precondition is a manual edit error (or a future schema change that fails validation, e.g. `settle_timeout_ms > 30000`).
- Root cause or suspected cause: Fallback-to-defaults without quarantine or user-visible state.
- Simplest recommended remedy: In `daemon.rs` on load error: copy the bad file to `config.toml.invalid` (overwrite previous) before continuing with defaults, push the error into `Controller.hotkey_warnings` (already rendered by the panel as a warning and by `status`) and show a tray balloon. In `reload_config` on error: keep the running config (current behaviour) and show the same balloon/warning. No schema change needed.
- Alternatives and tradeoffs: Refuse all saves while the on-disk file is invalid (safer, but blocks the panel until the user fixes the file); a `.invalid` copy is simpler and loses nothing.
- Dependencies, migration/compatibility risks, relative effort: None; S.
- Acceptance criteria and verification procedure: Unit test for a helper `load_config_or_quarantine(path)` returning `(AppConfig, Option<warning>)` and leaving `config.toml.invalid` with the original bytes. Manual: repro above shows a balloon, panel warning, and the `.invalid` file; Reload Config with a broken file shows a balloon and keeps hotkeys working.
- Recommended disposition: Fix now.
- Limitations / open questions: Overlaps specialist B's data-integrity area; parent to deduplicate.

### A-03: "Test Layout Now" loses its timed auto-revert after any earlier error in the dialog; revert is also coarse
- Primary audit ID / related IDs: 16 / 11, 13 (REVIEW-5 #16)
- Type / severity / confidence / evidence class: Defect / Medium (P2) / High / E2
- Affected requirements, components, platforms and implementation maturity: README "Test Layout Now if you want to preview before saving"; `app.js` preview flow; complete code.
- Observed condition: The test handler decides whether the preview started by checking `#config-alert` is hidden (`app.js:1423`). That element is un-hidden by any modal error (`showAlert`, `app.js:269-277`) and only re-hidden when the dialog is opened (`:1145`) or on a hotkey save error (`:1569`). After one failed test (e.g. "recovery in progress") or one failed save ("Settings changed since editing began"), every later *successful* test skips the block that sets `previewActive`, shows the Keep/Revert bar and arms the 15 s timer. The real layout change then persists after Cancel, and the stale error stays on screen. Secondary: (a) `revertActivePreview` sets `previewActive=false` before calling `runAction`, which silently returns when `actionBusy/configBusy/submissionBusy` is set (`:1070-1078`, `:922-923`), dropping the revert; (b) revert is `wake_all`, so a user who started in `SelectiveOff` gets all displays back rather than the pre-test layout, and a preview the daemon refused or no-op'd still triggers a full recovery pass 15 s later.
- Expected condition and source of expectation: REVIEW-5 #16 fix: every applied preview offers a timed revert with explicit Keep.
- Evidence references and reproduction steps: Open New Configuration → mark one display Exclude → cause any dialog error (e.g. click Test while phase is `recovering`, or save after changing config elsewhere) → click Test Layout Now again when valid → no preview bar, no countdown, display stays off after Cancel. Reproducible in the mocked Playwright harness.
- Impact, likelihood/exposure and preconditions: A display stays off (or all displays sleep, if the tested layout excludes every active display) with no in-dialog recovery cue; user must know Wake All/hotkey. Precondition is one prior dialog error in the same dialog session.
- Root cause or suspected cause: Success is inferred from unrelated DOM state instead of the action result.
- Simplest recommended remedy: Make `runAction` return `true/false` (resolved response vs caught error) and use that in the test handler; hide `#config-alert` at the start of the handler. In `revertActivePreview`, if `runAction` could not run, retry after 500 ms while `previewActive` remains true (set it false only after the request is accepted).
- Alternatives and tradeoffs: Move the revert timer into the daemon (survives the window being closed mid-preview and can restore the exact prior layout). Better behaviour but M effort and touches controller state; optional follow-up.
- Dependencies, migration/compatibility risks, relative effort: `tests/ui/control-panel.spec.js:556` covers the happy path only; XS–S.
- Acceptance criteria and verification procedure: New Playwright test: first `apply_preview` mocked to 4xx (alert visible), second mocked OK → preview bar visible, alert hidden, and after 15 s (fake timers) a `wake_all` request is observed. Second test: revert fired while an action is in flight is retried, not dropped.
- Recommended disposition: Fix now.
- Limitations / open questions: None.

### A-04: No "all displays on" path in the tray, and `Ctrl+Alt+M` from Selective Off sleeps everything — contradicting the README
- Primary audit ID / related IDs: 13 / 01, 11, 43, 56
- Type / severity / confidence / evidence class: Defect (documentation/behaviour contradiction) + Unexpected gap / Low (P3) / High / E2
- Affected requirements, components, platforms and implementation maturity: README:332 ("Run **Wake All** (`Ctrl+Alt+M`)"), default-hotkeys table ("wake and recover all monitors"); `trigger_toggle`, tray menu.
- Observed condition: In `SelectiveOff`, `trigger_toggle(All)` is never "satisfied" and some target is active, so it calls `trigger_off(All)` (`controller.rs:489-510`) → full sleep (input-locked by default). The tray menu has Toggle All, Toggle Externals, profiles, Force Recover and per-monitor toggles (`tray.rs:172-230`) but no Wake/Restore All; the only tray routes back to "all on" are clicking an OFF monitor (labelled "Toggle X [OFF]", which actually restores every display) or Force Recover (hard bounce).
- Expected condition and source of expectation: README instructs users to press `Ctrl+Alt+M` to wake all before capturing a snapshot.
- Evidence references and reproduction steps: Turn one display off from the panel, press `Ctrl+Alt+M`: remaining displays sleep instead of the off display waking.
- Impact, likelihood/exposure and preconditions: Following the README's troubleshooting advice blanks the screens; mild confusion, recoverable by pressing the hotkey again.
- Root cause or suspected cause: Toggle-all semantics were defined for two states; the third state was documented loosely.
- Simplest recommended remedy: Keep the code semantics (sleeping the rest is a defensible meaning of "toggle all") and (1) add a tray item "Wake All Displays" → `trigger_on()` shown when phase ≠ `ActiveOn`; (2) relabel inactive tray monitor items to "Restore All (… is OFF)" to match the panel wording; (3) correct README:332 and the hotkey table to say `Ctrl+Alt+M` wakes from full sleep, and to use Wake All from Selective Off.
- Alternatives and tradeoffs: Change `trigger_toggle(All)` in `SelectiveOff` to wake all. Simpler mental model ("toggle = get everything back") but removes the quick "now sleep the rest" gesture; owner decision.
- Dependencies, migration/compatibility risks, relative effort: New `MENU_WAKE_ALL` id; XS.
- Acceptance criteria and verification procedure: Tray shows "Wake All Displays" in `selective_off`/sleep phases and it calls `trigger_on`; README no longer equates Wake All with `Ctrl+Alt+M`.
- Recommended disposition: Before release (decision required on which semantics to keep).
- Limitations / open questions: Owner preference.

### A-05: Shift-only shortcuts such as `Shift+A` or `Shift+Tab` are accepted as global hotkeys
- Primary audit ID / related IDs: 16 / 14
- Type / severity / confidence / evidence class: Defect (error prevention) / Low (P3) / High / E2
- Affected requirements, components, platforms and implementation maturity: Hotkey validation (`hotkey.rs`), recorder (`app.js`).
- Observed condition: `ParsedHotkey::parse` only rejects `mods == 0` for non-function keys (`hotkey.rs:56-61`); the recorder applies the same rule (`app.js:1022-1028`). `Shift+A`, `Shift+1`, `Shift+Space`, `Shift+Tab` register via `RegisterHotKey` and are then swallowed system-wide — typing a capital A or `!`, or Shift-tabbing in any app, triggers a display action instead. While recording, a keyboard user who presses `Shift+Tab` to leave the field records it as the shortcut.
- Expected condition and source of expectation: A global hotkey must not shadow ordinary typing; standard practice in hotkey pickers is to require Ctrl, Alt or Win for character keys.
- Evidence references and reproduction steps: Record `Shift+A` for Toggle All, save, type "A" in Notepad.
- Impact, likelihood/exposure and preconditions: Self-inflicted and reversible from the panel with the mouse, but the effect (screens going dark while typing) is alarming.
- Root cause or suspected cause: Modifier rule treats Shift as sufficient.
- Simplest recommended remedy: In `ParsedHotkey::parse`, require at least one of Ctrl/Alt/Win unless the key is F1–F24 (Shift+F-key stays valid); mirror the check in the recorder's keydown handler so the combination is ignored rather than captured.
- Alternatives and tradeoffs: A reserved-combination deny list (Alt+F4, Alt+Tab, Ctrl+C…) is a larger optional follow-up.
- Dependencies, migration/compatibility risks, relative effort: Existing configs with Shift-only hotkeys would produce a hotkey warning rather than register; XS.
- Acceptance criteria and verification procedure: Unit tests: `parse("Shift+A")` and `parse("Shift+Tab")` → `Err`; `parse("Shift+F5")`, `parse("Ctrl+Shift+A")` → `Ok`. Playwright: recorder ignores `Shift+A`.
- Recommended disposition: Fix now.
- Limitations / open questions: None.

### A-06: Several user actions fail or no-op with only a log line while the caller is told "queued"
- Primary audit ID / related IDs: 11 / 16, 51
- Type / severity / confidence / evidence class: Unexpected gap / Low (P3) / High / E2
- Affected requirements, components, platforms and implementation maturity: Controller feedback paths; tray.
- Observed condition: (a) `SelectiveOffPlan::NoOp` only logs (`controller.rs:732-734`) — e.g. "Toggle Externals" on a machine with no external display, or an exclude-only profile whose selectors match nothing: panel toast says "External-display toggle queued" (`web_server.rs:1126-1127`) and nothing happens. (b) Tray "Snapshot Current Layout" rejection is log-only (`controller.rs:1300-1304`) although README Troubleshooting describes it as "rejects saving". (c) Tray "Reload Config" failure is log-only (`:1359`, see A-02). (d) `capture_healthy_state` errors from the tray never reach `last_recovery_summary`.
- Expected condition and source of expectation: The app already has the right mechanism — `last_recovery_summary = "Error: …"` plus `show_tray_balloon` — used for `UnmatchedKeep` (`:723-731`).
- Evidence references and reproduction steps: As listed.
- Impact, likelihood/exposure and preconditions: User cannot tell an ignored command from a slow one.
- Root cause or suspected cause: Feedback added per-fix rather than as a common path.
- Simplest recommended remedy: Add a small `Controller::notify_user(&mut self, msg)` that logs, sets `last_recovery_summary = Some(format!("Error: {msg}"))` and shows a balloon; call it from the `NoOp` arm ("No connected display matched …"), tray snapshot rejection, and reload failure.
- Alternatives and tradeoffs: None consequential.
- Dependencies, migration/compatibility risks, relative effort: XS–S.
- Acceptance criteria and verification procedure: Unit test that a `NoOp` plan sets an "Error:" summary; manual tray check for snapshot in `selective_off`.
- Recommended disposition: Before release.
- Limitations / open questions: Balloon delivery is OS-dependent (Focus Assist).

### A-07: "Lock computer when turning off monitors" silently overrides "Stay off until hotkey", and the panel shows both as active
- Primary audit ID / related IDs: 13 / 11, 15, 56
- Type / severity / confidence / evidence class: Design risk (ambiguous precedence in UI) / Low (P3) / High / E2
- Affected requirements, components, platforms and implementation maturity: `trigger_off_with_lock`, settings form, tray check marks.
- Observed condition: With `lock_workstation_on_sleep = true`, full sleep always uses `AnyInput` regardless of `wake_mode` and even of the CLI `--mode hotkey-only` override (`controller.rs:591-595`). The panel still shows "Stay off until hotkey (recommended)" selected and the tray item checked; the README mentions the stand-down, the UI does not.
- Expected condition and source of expectation: A setting shown as active should be in effect, or the UI should state why it is not.
- Evidence references and reproduction steps: Enable both; Sleep All → phase badge "Sleeping", any mouse bump wakes the (locked) displays.
- Impact, likelihood/exposure and preconditions: Users who enable lock lose bump protection without being told; no safety impact.
- Root cause or suspected cause: Necessary technical precedence not surfaced.
- Simplest recommended remedy: Add a one-line hint under the wake-mode fieldset, shown when `#opt-lock-on-sleep` is checked: "While Lock computer is enabled, full sleep uses normal Windows sleep so the sign-in screen accepts input." Make the CLI print a note when `--mode hotkey-only` is ignored.
- Alternatives and tradeoffs: Disable the radio when lock is on — more explicit but hides the stored preference.
- Dependencies, migration/compatibility risks, relative effort: XS.
- Acceptance criteria and verification procedure: Playwright: checking lock shows the hint, unchecking hides it; axe still clean.
- Recommended disposition: Before release.
- Limitations / open questions: None.

### A-08: The shortcut recorder captures the physical key position, not the key the user pressed, on non-QWERTY layouts
- Primary audit ID / related IDs: 17 / 14
- Type / severity / confidence / evidence class: Defect / Low (P3) / Medium (standard `KeyboardEvent.code` semantics; not run on a non-US layout) / E2 + E3
- Affected requirements, components, platforms and implementation maturity: `keyTokenFromEvent` (`app.js:981-999`), `RegisterHotKey` (virtual-key based, `hotkey.rs:153-160`).
- Observed condition: Letters are derived from `e.code` (`KeyQ` → `Q`), which is layout-independent, while the daemon registers the layout-dependent virtual key `VK_Q`. On AZERTY, pressing the key labelled **A** records `…+Q`, and the hotkey then fires on the key labelled Q. QWERTZ (Y/Z) and Dvorak are affected the same way.
- Expected condition and source of expectation: Recording a shortcut binds the key that was pressed.
- Evidence references and reproduction steps: Switch Windows to French (AZERTY), Record, press Ctrl+Alt+A → field shows `Ctrl+Alt+Q`.
- Impact, likelihood/exposure and preconditions: Only non-QWERTY users; typed entry still works. Owner appears to use a US layout.
- Root cause or suspected cause: `e.code` chosen to avoid AltGr/dead-key characters.
- Simplest recommended remedy: Prefer `e.key` when it is a single ASCII letter or digit (`/^[a-z0-9]$/i` → upper-case), fall back to the existing `e.code` mapping otherwise (keeps Ctrl+Alt/AltGr combinations working).
- Alternatives and tradeoffs: None consequential.
- Dependencies, migration/compatibility risks, relative effort: XS.
- Acceptance criteria and verification procedure: Playwright keydown with `{code:'KeyQ', key:'a', ctrlKey, altKey}` records `Ctrl+Alt+A`; with `{code:'KeyE', key:'€'}` records `…+E`.
- Recommended disposition: Fix when convenient (bundle with A-05).
- Limitations / open questions: Unverified on real hardware.

### A-09: The builder's live preview disagrees with the daemon for unmatched keep lists, and "Auto" has two meanings
- Primary audit ID / related IDs: 13 / 11
- Type / severity / confidence / evidence class: Defect (inconsistent representation) / Low (P3) / High / E2
- Affected requirements, components, platforms and implementation maturity: `updateOutcomePreview` (`app.js:1299-1364`) vs `plan_selective_off` (`controller.rs:1766-1783`).
- Observed condition: When an Include list leaves nothing on, the preview says "Stays ON: None (all displays enter power-off sleep)" (`app.js:1339`), but since REVIEW-5 #7 the daemon refuses that profile ("Keep profile matched no connected displays…"). Also "Auto" means "unchanged" when no row is Included and "turns OFF" as soon as any row is Included; this is explained only in a hint sentence and the README example.
- Expected condition and source of expectation: Preview is described as the live outcome; it should match what will happen.
- Evidence references and reproduction steps: New Configuration → Advanced → Extra Included `NoSuchMonitor` → preview promises sleep; Test Layout produces a refusal alert on the next poll.
- Impact, likelihood/exposure and preconditions: Misleading text in an edge case; "Auto" ambiguity is a learnability cost only.
- Root cause or suspected cause: Preview text predates the planner fix.
- Simplest recommended remedy: When `include.length > 0 && staysOn.length === 0`, render a warning row "No connected display matches the Include list — this profile will be refused until one is connected." Keep the "all displays sleep" text only for exclude-only selections. Optionally relabel the per-row Auto option dynamically ("Auto (turns OFF)" when any Include exists, "Auto (unchanged)" otherwise).
- Alternatives and tradeoffs: None consequential.
- Dependencies, migration/compatibility risks, relative effort: XS.
- Acceptance criteria and verification procedure: Playwright assertion on both texts in `builder validates selection…` test.
- Recommended disposition: Before release.
- Limitations / open questions: None.

### A-10: Preview countdown is invisible to screen readers; the alert banner is rewritten on every poll
- Primary audit ID / related IDs: 12 / 11
- Type / severity / confidence / evidence class: Validation gap + minor defect / Low (P3) / Medium for the countdown (E2), Low for re-announcement (E4 — depends on Chromium/AT behaviour, not tested)
- Affected requirements, components, platforms and implementation maturity: `#config-preview-bar` (`index.html:445-451`), `renderTopAlert` (`app.js:232-256`).
- Observed condition: (a) When a test layout is applied the bar with "Reverting automatically in 15s" appears with no live region, no focus move, and the toast path is diverted to `#config-status` only for the action message — a screen-reader user is not told a timed revert is running or that Keep Preview exists (WCAG 2.2.1 expects the user to be informed and able to extend). (b) While any alert is active, every 1.5 s poll reassigns `text.textContent` inside the `role="alert"` container (`app.js:245`) even when unchanged; some screen-reader/browser combinations re-announce on node replacement.
- Expected condition and source of expectation: WCAG 2.1 AA target stated in README; 4.1.3 Status Messages, 2.2.1 Timing Adjustable.
- Evidence references and reproduction steps: Static only. Needs NVDA/Narrator verification on WebView2.
- Impact, likelihood/exposure and preconditions: Assistive-technology users only.
- Root cause or suspected cause: Automated axe checks cannot detect either condition.
- Simplest recommended remedy: (a) On preview start, write one message to `#config-status` ("Preview applied. It reverts in 15 seconds unless you choose Keep Preview.") and leave the per-second text non-live. (b) In `renderTopAlert`, skip DOM writes when `currentAlertSource`/`currentAlertKey` are unchanged.
- Alternatives and tradeoffs: None.
- Dependencies, migration/compatibility risks, relative effort: XS.
- Acceptance criteria and verification procedure: Playwright: `#config-status` contains the preview message once; a MutationObserver on `#alert-text` records zero mutations across three identical polls. Manual Narrator pass before release.
- Recommended disposition: Before release.
- Limitations / open questions: (b) is unverified with real assistive technology.

### A-11: `bench` defaults to the author's monitor names, so a live run on other hardware targets every display
- Primary audit ID / related IDs: 15 / 02
- Type / severity / confidence / evidence class: Design risk (unsafe default) / Low (P3) / High for the default, Medium for the runtime outcome / E2
- Affected requirements, components, platforms and implementation maturity: `cli.rs:127` (`default_value = "P27h-20,J560T09"`), `run_bench` (`cli.rs:545-548`), README:309.
- Observed condition: With no `--except`, the keep list is two specific monitor models (the same hardware-specific default REVIEW-5 #7 removed from the config). On any other machine `Except([...])` matches nothing, `resolve_scope_keys` returns every active display, and the only guard is `keys.is_empty()`. A live benchmark then attempts to deactivate all active displays.
- Expected condition and source of expectation: Same principle as REVIEW-5 #7: a keep list with zero matches is an error.
- Evidence references and reproduction steps: `monitor-toggle.exe bench` (daemon stopped) on hardware without those models.
- Impact, likelihood/exposure and preconditions: Developer-only command, documented with a `--dry-run` warning; worst case is a brief full blank followed by recovery or a failed `SetDisplayConfig`.
- Root cause or suspected cause: Leftover personal default.
- Simplest recommended remedy: Remove the default (make `--except` required for live runs; for `--dry-run` default to keeping the primary display) and fail when `keys.len() >= active.len()` with "keep list matched no active display".
- Alternatives and tradeoffs: Move `bench` behind a cargo feature or into `examples/` (scope reduction proposal; owner decision).
- Dependencies, migration/compatibility risks, relative effort: README row update; XS.
- Acceptance criteria and verification procedure: `bench` without `--except` exits non-zero with guidance; `bench --except Nope` exits non-zero before any display change.
- Recommended disposition: Before release.
- Limitations / open questions: Exact failure mode of deactivating all paths not traced (specialist C).

### A-12: README and surface-area drift (unsupported claim, undocumented commands, unused verbs)
- Primary audit ID / related IDs: 43 / 01, 02, 50, 51, 56
- Type / severity / confidence / evidence class: Defect (documentation) + Optional enhancement / Optional–Low (P4, one P3 item) / High / E2
- Affected requirements, components, platforms and implementation maturity: README; CLI; IPC.
- Observed condition:
  1. (P3) README:210 says settings can be reloaded via "`monitor-toggle daemon`"; the CLI has no reload action (`cli.rs:158-162`). `IpcRequest::ReloadConfig` and `IpcRequest::SetWakeMode` (`ipc.rs:427-430`, handled at `controller.rs:1706-1724`) have no client anywhere in the repo.
  2. `monitor-toggle config path|init` and `monitor-toggle launch` exist (`cli.rs:86-104`) but are not in the CLI reference.
  3. README:54 gives the pipe as `\\.\pipe\monitor-toggle-v1`; the security section gives the session/SID-scoped name.
  4. The README "Default commented config.toml template" differs from `config.rs:367-406` (key order, example rule `Ctrl+Alt+2`/"Desk Focus" vs `Ctrl+Alt+D`/"Dual 27\" Focus").
  5. `recovery.always_bounce_monitors` cannot be edited in the Control Panel although README says all settings can be.
  6. Saved-file header says "Hotkey changes take effect after Reload Config or daemon restart" (`config.rs:330`) although panel saves apply immediately — true only for manual edits.
- Expected condition and source of expectation: README is the requirements baseline and should match the binaries.
- Evidence references and reproduction steps: As cited.
- Impact, likelihood/exposure and preconditions: A user following README:210 finds no command; otherwise cosmetic.
- Root cause or suspected cause: Documentation not regenerated after CLI/IPC changes.
- Simplest recommended remedy: Add `Reload` to `DaemonAction` (sends the existing `IpcRequest::ReloadConfig`) — this both fixes the README claim and gives the unused verb a client; document `config path|init`; delete `launch` from the CLI or document it; either add `monitor-toggle wake-mode <mode>` or remove `SetWakeMode`; align the README template with `config.rs` (ideally include the template via a test that asserts the README block equals the constant); correct the pipe name; add a comma-separated text field for `always_bounce_monitors` or state it is file-only.
- Alternatives and tradeoffs: Remove the README claim instead of adding `daemon reload` (smaller, but leaves manual-edit users tray-only).
- Dependencies, migration/compatibility risks, relative effort: S in total.
- Acceptance criteria and verification procedure: `monitor-toggle daemon reload` re-registers hotkeys; a unit test compares the README template block with `write_default_commented_toml` output; README CLI table lists every `Commands` variant.
- Recommended disposition: Before release.
- Limitations / open questions: None.

### A-13: No plan or roadmap exists; release packaging is undefined
- Primary audit ID / related IDs: 58 / 51, 03
- Type / severity / confidence / evidence class: Planned work / Low (P3) / High / E2
- Affected requirements, components, platforms and implementation maturity: Repository documentation; distribution.
- Observed condition: `docs/` holds five retrospective reviews and nothing forward-looking. Version is `0.1.0`, there is no tagged release, installer, changelog or signed binary; users must build from source. The README validation commands and CI exist, but no manual hardware acceptance checklist (lock/unlock, dock/undock, HPD power-button) is recorded even though three post-REVIEW-5 commits changed exactly that behaviour.
- Expected condition and source of expectation: Owner request for a plan; packet states "there is no plan file".
- Evidence references and reproduction steps: `ls docs`; `Cargo.toml` version.
- Impact, likelihood/exposure and preconditions: Remaining work is tracked only in chat history; regressions in hardware-dependent paths are caught only by daily use.
- Root cause or suspected cause: Project grew through audit/fix rounds.
- Simplest recommended remedy: Create `docs/PLAN.md` from the roadmap below after the parent merges all specialists' findings.
- Alternatives and tradeoffs: GitHub issues/milestones instead of a file; owner preference.
- Dependencies, migration/compatibility risks, relative effort: S.
- Acceptance criteria and verification procedure: `docs/PLAN.md` exists, lists each accepted finding with a status, and is linked from README.
- Recommended disposition: Planned (create with this audit's remediation).
- Limitations / open questions: Whether the owner wants public distribution at all.

## 58 — Proposed remaining-work roadmap (input for `docs/PLAN.md`)

Ordered by dependency and user impact; items from other specialists should be slotted in by the parent.

**Milestone 1 — Correctness and data safety (mandatory before calling it 1.0)**
1. A-01 planner fix + tests (keep layout never sleeps all; OFF-monitor restore works in `ActiveOn`).
2. A-02 config quarantine + visible load/reload errors.
3. A-03 preview success detection + revert retry + tests.
4. A-05 hotkey modifier rule; A-08 recorder key mapping (same code area, one change).

**Milestone 2 — Feedback and consistency (small, high value)**
5. A-06 common `notify_user` path for no-op/refused actions (tray + panel).
6. A-04 tray "Wake All Displays" + README correction (owner decision on toggle-all semantics).
7. A-07 lock/wake-mode hint; A-09 preview wording; A-10 preview announcement and alert write-guard.
8. A-11 bench default removal.

**Milestone 3 — Documentation and traceability**
9. A-12 README/CLI alignment (`daemon reload`, undocumented commands, template test, pipe name).
10. Add a manual hardware acceptance checklist (`docs/ACCEPTANCE.md`): full sleep/wake in both wake modes, lock-on-sleep + unlock wake, selective off with monitor power-button, dock/undock with snapshot preservation, Esc×3, Force Recover, WebView2-missing fallback, Narrator pass over the panel. Run it once against HEAD because commits `c910d21`, `c210270`, `c798a8b` are unaudited at runtime.

**Milestone 4 — Release (planned work, only if distribution is wanted)**
11. Versioning + changelog, tagged GitHub release with the four executables zipped by CI; optional code signing / winget later.

**Deferred proposals (not required; do not schedule without a decision)**
- Daemon-side preview revert timer restoring the exact prior layout (A-03 alternative).
- Per-display "turn on only this display" action.
- Reserved-shortcut deny list; idle/scheduled triggers; DDC-based soft power-off mode.
- Retire legacy `selector`/`except` rule forms (pre-release, no external users) — saves code but risks the owner's own old config; low value.

## Positive assurances (leave alone)

- Draft safety and optimistic concurrency in the panel (`settingsBase`, `expected_config`, `expected_rule`, `stateVersion`) are coherent and tested (`control-panel.spec.js:129-257`).
- Alert precedence/dismissal model (`ALERT_ORDER`, `dismissedAlerts`) correctly resolves REVIEW-5 #17.
- Delete confirmation with safe default focus (`index.html:461-468`), `beforeunload` guard for dirty settings, Esc isolation during recording.
- CSS accessibility foundations: global `:focus-visible`, `prefers-reduced-motion`, `forced-colors`, 44 px coarse-pointer targets, light/dark tokens (`styles.css:174,1317-1364`).
- Additive selective-off, last-screen guard and `UnmatchedKeep` refusal in `SelectiveOff` are correct and unit-tested.
- Server-side validation mirrors client validation (duplicate hotkeys, canonicalisation, settle range) — `web_server.rs:885-927`.
- Preview suppresses workstation lock (`controller.rs:513-515`).
- Defaults in code match the README settings table exactly.

## Cross-domain notes

- **To B (data/config integrity):** A-02 (config overwrite after parse failure) likely overlaps; also `SetWakeMode` IPC path ignores the save error (`controller.rs:1381`).
- **To C (display/recovery):** A-01 remedy relies on `ApplyFilteredSnapshot` activating a display that Windows, not the app, disabled — please confirm. `on_display_change` never re-derives phase while `ActiveOn` (`controller.rs:1078-1091`). Tray per-monitor commands index into `tray_displays`, which `on_display_change` can replace between menu open and click (`controller.rs:1076,1342`) — low-probability wrong-target toggle.
- **To D (testing/CI):** `playwright.config.js:9` uses the `msedge` channel unless `CI` is set; the ignored local `test-results/.last-run.json` shows every test failing with "Chromium distribution 'msedge' is not found" — set `CI=1` (or install Edge) when running in this container. New tests are specified in A-01/A-03/A-05/A-08/A-09/A-10 acceptance criteria. `matches_selector` uses substring matching on `stable_key` (`display/mod.rs:151`), so a full key that is a prefix of another key would match both; an exact-match-first rule would be safer (no real-world collision demonstrated).
- **To parent (44):** `test-results/` is git-ignored but present locally; not a repo defect.

## Blockers

None for static review. Runtime confirmation of A-01, A-08 and A-10(b) requires Windows hardware / assistive technology.
