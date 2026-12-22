# Remediation roadmap — AUD-2026-12-22

Work packages in dependency order. Status is as of the audit branch. The living version is [docs/PLAN.md](../PLAN.md).

## WP0 — Done in the audit change

F-001, F-002, F-003, F-004, F-005, F-006, F-007, F-013, F-018, F-020, F-024, F-025, F-026, F-027, F-028, F-029 fixed. F-008, F-010, F-014, F-017, F-021, F-022, F-030, F-031, F-033 partly fixed.

Acceptance: Windows CI green on the branch; then WP1.

## WP1 — Hardware verification (gate for everything else)

- Run `docs/RELEASE-CHECKLIST.md` against the audit branch and record the results in the file.
- Prerequisite: a release build on the owner's machine with the dock and monitors attached.
- Covers F-001, F-002, F-003, F-004, F-005, F-007, F-018 and the three unaudited commits `c910d21`, `c210270`, `c798a8b`.
- Any failed row becomes a new finding before further work.

## WP2 — Main-thread failsafe (F-009)

1. Experiment: add a thread-local depth counter to `daemon_wndproc` that logs when depth exceeds 1; switch the Windows theme and hot-plug a monitor repeatedly. Pass or fail is whether a nested entry is ever logged.
2. Add the guard-thread self-release timer (works whatever the experiment shows).
3. If nesting was observed, re-post re-entrant messages instead of locking.

Acceptance: Esc x3 restores input within 2.5 s with the main thread deliberately stalled.

## WP3 — Test seams before more state-machine work (F-010, F-016, F-014b, F-014c, F-023)

- Extract and test `classify_key`, `select_bounce_keys`, `next_phase`.
- Typed CCD error with the Win32 code.
- Re-arm the settle timer after a cooldown skip; separate hot-plug baseline; bounce restore retry.

Prerequisite: WP1. Acceptance: deleting the guard-disarm call or the bounce keep-one rule fails a test; no `contains("error` control flow remains.

## WP4 — Owner decisions

F-011 licence, F-019 resume and selective off, F-014d unlock wake in ActiveOn, F-015 DPI awareness, F-012 stable display order. Each is small once decided.

## WP5 — Snapshot quiet period and observability (F-008, F-021)

- Skip automatic capture for a few seconds after wake, resume or unlock; confirm the period on the owner's dock.
- Log files for the CLI, launcher and UI host; version in `status` and persisted files.

## WP6 — Documentation, hardening and CI (F-030, F-031, F-033, F-022, F-032, F-034)

- README template test, undocumented commands, `assets/README.md`.
- Remove the legacy token alias, deny WebView new windows, resolve `powershell.exe` from System32, tighten `style-src` after a check against real headers.
- Pin actions and toolchain, cache, advisory check, upload executables, CI smoke step.
- Replace timing waits in the browser suite; tie the fixture to `StateResponse`.
- Uninstall command; WebView2-absent check; ARM64 statement.

## WP7 — Release (only if distribution is wanted)

Version and changelog, tagged release built by CI, optional signing. Prerequisites: WP1, WP2, F-011.

## Optional backlog

F-035, and the proposals in specialist A's report (daemon-side preview revert, per-display turn-on, reserved-shortcut list).
