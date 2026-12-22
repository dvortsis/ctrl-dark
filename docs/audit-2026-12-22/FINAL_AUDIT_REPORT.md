# Ctrl + Dark — comprehensive audit, 22 December 2026

Baseline `AUD-2026-12-22`, revision `c798a8b`. Sixth review of this repository; first one run against the 58-area audit catalog.

## 1. Executive summary

Ctrl + Dark is a finished, pre-release Windows utility for one user, built from source. The code is small and carefully written. No unsound FFI, no release-reachable panic on external data and no exploitable security defect was found. All 20 REVIEW-5 fixes are present in the code; one (#16, Test Layout) was incomplete.

The audit recorded 35 unique findings: 2 high, 9 medium, 23 low and 1 optional. The two high findings were both ways to end up with a dark or wrong screen in normal use:

- **F-001:** an idle lock or a suspend while monitors were off in the default `hotkey_only` mode re-slept the displays at the sign-in screen.
- **F-002:** Wake All left a display off when it was not part of the saved dock layout.

The owner authorised fixes with the audit. 16 findings are fixed in this change, 9 are partly fixed, 9 remain open and 1 optional item is deferred. Five items need an owner decision (section 11). Everything open is in [docs/PLAN.md](../PLAN.md).

**What was not done.** Nothing was run on Windows hardware. Every display, lock and hot-plug conclusion comes from reading the code, and every fix in those paths is unverified on real monitors until [docs/RELEASE-CHECKLIST.md](../RELEASE-CHECKLIST.md) is run. Release readiness was assessed and the answer is: not yet (section 9).

## 2. Scope and baseline

- **Revision:** `c798a8b` on `main`, clean tree. The owner's local folder matches it apart from line endings (E-014).
- **Mode:** completed, pre-release. No installer, tagged release, telemetry or incident data exists.
- **Requirements baseline:** `README.md`. There was no plan or roadmap file. The owner confirmed that the open items of `docs/REVIEW*.md` are the plan.
- **Environment:** Linux container. `cargo fmt --check` and `cargo clippy --all-targets -D warnings` ran against the `x86_64-pc-windows-msvc` target, which type-checks all code and tests but cannot run them. The Playwright and axe suite ran with Chromium against mocked daemon routes.
- **Baseline results:** fmt clean, clippy clean, `npm ci` reported 0 vulnerabilities, 30 of 30 browser tests passed (E-001 to E-004). The Rust tests could not run here; they run in Windows CI (E-013).
- **Excluded:** physical monitors, docks, DisplayLink, the secure desktop, WebView2 on a live host, screen readers, ARM64, live dependency advisory lookup.
- **Changes made:** application code, tests, README, CI configuration and new documents, all on branch `claude/project-thread-zazp4l`. The baseline is preserved as `c798a8b`.

## 3. Current-state assessment

Four executables share one library crate. `CtrlDark.exe` starts `monitor-toggled.exe`, the tray daemon. The daemon owns one hidden window whose message loop drives a `Controller` behind a mutex, one worker thread that serialises every display change, a loopback HTTP server for the control panel, and a session- and user-scoped named pipe for the CLI and the WebView2 host. Persistent state is `config.toml` and `last-known-good.json`, both written atomically.

Trust boundaries are local: other processes of the same user, other users on the machine, and web pages in the default browser. The pipe ACL, server identity check, single-use launch credential, per-session token, Host and Origin checks and CSP hold up under static review.

The weak area is the phase state machine in `src/controller.rs`. Four of the last six code commits fixed a lock or hot-plug state combination there, and F-001, F-003, F-004, F-007 and F-014 are more of the same class. The pure planner functions are well tested; the code that applies their results is not (F-010).

All README features are implemented. Nothing is stubbed, skipped or marked TODO.

## 4. Audit coverage summary

58 of 58 areas have a disposition: 41 reviewed with findings, 10 reviewed with no material findings, 6 partially reviewed, 1 not applicable. This is a count of areas examined, not a quality score.

| ID | Area | Owner | Disposition | Findings | Limitations |
|---|---|---|---|---|---|
| 01 | Product requirements and functionality | A | Reviewed, findings recorded | F-024, F-030 | Static review; Windows runtime not exercised |
| 02 | Feature necessity and scope optimization | A | Reviewed, findings recorded | F-029, F-030 | Static review; Windows runtime not exercised |
| 03 | Competitive analysis and industry best practices | A | Reviewed, no material findings | — | From specialist knowledge of comparable tools; no browsing |
| 04 | Overall architecture, topology and design simplicity | B | Reviewed, findings recorded | F-009 | Static review; Windows runtime not exercised |
| 05 | Technology stack and open-source reuse | B | Reviewed, no material findings | F-035 | Licence and advisory checks under 29 and 39; only optional F-035 |
| 06 | Data architecture and integrity | B | Reviewed, findings recorded | F-002, F-005, F-008, F-012 | Static review; Windows runtime not exercised |
| 07 | Security and privacy | D | Reviewed, findings recorded | F-031 | Static review; Windows runtime not exercised |
| 08 | Protocol, standards and ecosystem compatibility | B | Partially reviewed | F-012, F-015 | CCD and DDC behaviour on real drivers not observed |
| 09 | Algorithmic efficiency and computational complexity | B | Reviewed, no material findings | F-035 | No measurements taken; only optional F-035 |
| 10 | Testing and quality assurance strategy | C | Reviewed, findings recorded | F-010, F-017, F-022 | Static review; Windows runtime not exercised |
| 11 | Human-centric UX/UI design | A | Reviewed, findings recorded | F-006, F-024, F-026, F-027, F-028 | Static review; Windows runtime not exercised |
| 12 | Accessibility and inclusive design | A | Partially reviewed | F-028 | Automated axe checks only; no screen-reader or physical keyboard pass |
| 13 | Feature interoperability and behavioral consistency | A | Reviewed, findings recorded | F-004, F-006, F-024, F-027, F-028 | Static review; Windows runtime not exercised |
| 14 | Business logic and functional accuracy | A | Reviewed, findings recorded | F-004, F-025 | Static review; Windows runtime not exercised |
| 15 | Automation and intelligent defaults | A | Reviewed, findings recorded | F-004, F-027, F-029 | Static review; Windows runtime not exercised |
| 16 | User control and error prevention | A | Reviewed, findings recorded | F-004, F-005, F-006, F-025, F-026 | Static review; Windows runtime not exercised |
| 17 | Internationalization and localization | A | Reviewed, findings recorded | F-025 | Static review; Windows runtime not exercised |
| 18 | Performance, throughput and responsiveness | C | Partially reviewed | F-035 | No measurements possible in this environment; no targets exist |
| 19 | Scalability and capacity planning | C | Reviewed, no material findings | — | Scale is a handful of monitors, profiles and local clients |
| 20 | Resource management and scheduling | C | Reviewed, findings recorded | F-009, F-035 | Static review; Windows runtime not exercised |
| 21 | Search, query and data-access optimization | B | Not applicable | — | No database, index or query layer: one TOML file and one JSON file read whole |
| 22 | Data retrieval, processing and caching | C | Reviewed, findings recorded | F-008, F-035 | Static review; Windows runtime not exercised |
| 23 | Storage and resource lifecycle | C | Reviewed, findings recorded | F-008, F-035 | Static review; Windows runtime not exercised |
| 24 | Edge cases and failure modes | C | Reviewed, findings recorded | F-001, F-007, F-009, F-018, F-019 | Static review; Windows runtime not exercised |
| 25 | Fault tolerance, resilience and recovery | C | Reviewed, findings recorded | F-001, F-007, F-008, F-009, F-018, F-023 | Static review; Windows runtime not exercised |
| 26 | Backup and disaster recovery | C | Reviewed, findings recorded | F-008, F-021 | Static review; Windows runtime not exercised |
| 27 | Code quality and engineering standards | B | Reviewed, findings recorded | F-002, F-003, F-009, F-013, F-016 | Static review; Windows runtime not exercised |
| 28 | Maintainability and extensibility | B | Reviewed, findings recorded | F-016, F-035 | Static review; Windows runtime not exercised |
| 29 | Dependency and software supply-chain management | D | Reviewed, findings recorded | F-033, F-035 | Static review; Windows runtime not exercised |
| 30 | Configuration and state management | B | Reviewed, findings recorded | F-002, F-003, F-005, F-014 | Static review; Windows runtime not exercised |
| 31 | Development workflow and quality governance | D | Reviewed, findings recorded | F-033 | Static review; Windows runtime not exercised |
| 32 | Documentation and knowledge management | D | Reviewed, findings recorded | F-011, F-030, F-032 | Static review; Windows runtime not exercised |
| 33 | Cross-platform compatibility and portability | D | Partially reviewed | F-034 | ARM64 and WebView2-absent paths have no test evidence |
| 34 | Deployment, installation and packaging | D | Reviewed, findings recorded | F-011, F-032, F-034 | Static review; Windows runtime not exercised |
| 35 | Observability, logging and diagnostics | C | Reviewed, findings recorded | F-020, F-021 | Static review; Windows runtime not exercised |
| 36 | Updates, migrations and backward compatibility | D | Reviewed, findings recorded | F-005, F-021 | Static review; Windows runtime not exercised |
| 37 | Operational management and supportability | D | Reviewed, findings recorded | F-021 | Static review; Windows runtime not exercised |
| 38 | Cost and operational efficiency | D | Reviewed, no material findings | F-033 | No paid services, hosting or telemetry |
| 39 | Legal, regulatory and licensing compliance | D | Reviewed, findings recorded | F-011 | Static review; Windows runtime not exercised |
| 40 | Production readiness and release qualification | C | Reviewed, findings recorded | F-017 | Static review; Windows runtime not exercised |
| 41 | End-to-end integration and system consistency | C | Reviewed, findings recorded | F-017, F-020 | Static review; Windows runtime not exercised |
| 42 | Architectural complexity and technical debt reassessment | B | Reviewed, no material findings | F-014, F-035 | Related items F-014 and F-035 only |
| 43 | Requirements reconciliation and traceability | A | Reviewed, findings recorded | F-024, F-030 | Static review; Windows runtime not exercised |
| 44 | Independent comprehensive final review | Parent | Reviewed, findings recorded | — | Parent re-read the code for F-001 and F-002 only; other findings rest on one specialist each; no Windows runtime |
| 45 | Implementation and architecture drift | B | Reviewed, findings recorded | F-003, F-012, F-014, F-015 | Static review; Windows runtime not exercised |
| 46 | Dead code and redundancy elimination | B | Reviewed, findings recorded | F-035 | Static review; Windows runtime not exercised |
| 47 | Legacy modernization | B | Reviewed, no material findings | F-035 | Only optional F-035 |
| 48 | Historical defect and regression analysis | C | Reviewed, findings recorded | F-001, F-008, F-010 | Static review; Windows runtime not exercised |
| 49 | Refactoring and consolidation opportunities | B | Reviewed, findings recorded | F-009, F-016, F-035 | Static review; Windows runtime not exercised |
| 50 | Feature utilization and effectiveness | A | Partially reviewed | F-030 | No usage data exists for a single-user pre-release tool |
| 51 | Implementation completeness and gap analysis | A | Reviewed, findings recorded | F-017, F-026, F-030 | Static review; Windows runtime not exercised |
| 52 | Development sequencing and dependency analysis | B | Reviewed, no material findings | — | Sequencing is recorded in REMEDIATION_ROADMAP.md |
| 53 | Architectural feasibility and proof of concept | B | Partially reviewed | — | No recorded proof on other GPU or dock vendors |
| 54 | Rework prevention and development efficiency | B | Reviewed, findings recorded | F-002 | Static review; Windows runtime not exercised |
| 55 | Temporary implementation and workaround review | C | Reviewed, no material findings | F-022 | No TODO, stub or skipped test found; timing waits tracked under F-022 |
| 56 | Requirement-to-implementation alignment | A | Reviewed, findings recorded | F-004, F-024, F-027, F-030 | Static review; Windows runtime not exercised |
| 57 | Premature optimization and abstraction | B | Reviewed, no material findings | F-035 | Only optional F-035 |
| 58 | Remaining development roadmap optimization | A | Reviewed, findings recorded | F-017 | Static review; Windows runtime not exercised |

## 5. Consolidated findings

Full fields for each finding are in `FINDINGS.csv`; the detailed evidence, reproduction steps and alternatives are in the specialist reports under `specialists/`.

| ID | Sev | Finding | Areas | Status | Source |
|---|---|---|---|---|---|
| F-001 | P1 | Session lock or suspend during hotkey-only sleep re-sleeps the sign-in screen | 24, 25, 48 | Fixed, hardware unverified | C-01 |
| F-002 | P1 | Wake All leaves a display off when it is missing from the saved dock layout | 06, 30, 27, 54 | Fixed, hardware unverified | B-01 |
| F-003 | P2 | Automatic hot-plug re-disable can escalate to full sleep, lock and input guard | 27, 30, 45 | Fixed, hardware unverified | B-03 |
| F-004 | P2 | Keep-layout profile sleeps every display when its keep display is off outside the app | 14, 13, 15, 16, 56 | Fixed, hardware unverified | A-01 |
| F-005 | P2 | An unloadable config.toml is replaced by defaults and overwritten on the next save | 30, 36, 16, 06 | Fixed, Windows check pending | A-02, B-05, D-01 |
| F-006 | P2 | Test Layout Now loses its timed revert after an earlier dialog error | 16, 11, 13 | Fixed and verified | A-03 |
| F-007 | P2 | RecoveryFailed has no in-app exit when the saved layout cannot be matched | 25, 24 | Fixed, hardware unverified | C-03 |
| F-008 | P2 | Automatic snapshot capture can replace the known-good layout and keeps no earlier generation | 26, 22, 23, 25, 48, 06 | Partly fixed | C-04, B-08 |
| F-009 | P2 | Esc x3 failsafe and the daemon window procedure depend on one non-reentrant lock on the main thread | 25, 04, 20, 24, 27, 49 | Open | C-02, B-02 |
| F-010 | P2 | Safety invariants are tested through planners only | 10, 48 | Partly fixed | C-05 |
| F-011 | P2 | Public repository has no licence and no third-party notices | 39, 32, 34 | Open, owner decision | D-02 |
| F-012 | P3 | Numeric index selectors change meaning after a toggle; key selectors match by substring | 06, 08, 45 | Open | B-04 |
| F-013 | P3 | Input guard posts a second WM_QUIT to a thread id after the thread was joined | 27 | Fixed | B-06 |
| F-014 | P3 | State-machine residuals: lock-failure phase, cooldown dead end, tray cache as hot-plug baseline, unlock wake in ActiveOn | 30, 42, 45 | Partly fixed | B-07 |
| F-015 | P3 | Daemon process is DPI-unaware although the tray module says otherwise | 45, 08 | Open, owner decision | B-09 |
| F-016 | P3 | Win32 error codes are classified by substring matching on message text | 28, 27, 49 | Open | B-10 |
| F-017 | P3 | No plan, no recorded hardware qualification, no end-to-end smoke test | 40, 41, 10, 58, 51 | Partly fixed | C-06, A-13 |
| F-018 | P3 | A wake hotkey held past the repeat delay immediately undoes hotkey-only sleep | 24, 25 | Fixed, hardware unverified | C-07 |
| F-019 | P3 | System resume turns selectively-off monitors back on | 24 | Open, owner decision | C-08 |
| F-020 | P3 | CLI reports a hung daemon as stopped or started | 35, 41 | Fixed | C-09 |
| F-021 | P3 | Several failures leave no trace: no version, no panic record, silent snapshot and power-notification failures, no logs outside the daemon | 35, 26, 36, 37 | Partly fixed | C-10, D-03, D-04 |
| F-022 | P3 | Browser suite has vacuous timing waits, required Edge outside CI, and an unchecked fixture contract | 10, 55 | Partly fixed | C-11 |
| F-023 | P3 | Hard-bounce restore is attempted once | 25 | Open | C-12 |
| F-024 | P3 | Ctrl+Alt+M from Selective Off sleeps the rest, contradicting the README; no Wake All in the tray | 13, 01, 11, 43, 56 | Fixed | A-04 |
| F-025 | P3 | Shift-only global hotkeys are accepted and the recorder binds the physical key on non-QWERTY layouts | 16, 14, 17 | Fixed and verified (UI); Rust test pending CI | A-05, A-08 |
| F-026 | P3 | Ignored or refused requests report queued with only a log line | 11, 16, 51 | Fixed, Windows check pending | A-06 |
| F-027 | P3 | Lock on sleep silently overrides hotkey-only wake | 13, 11, 15, 56 | Fixed and verified | A-07 |
| F-028 | P3 | Builder preview contradicts the daemon for unmatched keep lists; preview countdown and alert rewrites are poor for screen readers | 12, 11, 13 | Fixed, AT unverified | A-09, A-10 |
| F-029 | P3 | bench defaults to the author's monitor names and can target every display | 15, 02 | Fixed, Windows check pending | A-11 |
| F-030 | P3 | README and CLI drift: missing reload command, stale pipe name, file list, undocumented commands, template mismatch | 32, 43, 01, 02, 50, 51, 56 | Partly fixed | A-12, D-07 |
| F-031 | P3 | Security hardening gaps with no exploit path found | 07 | Partly fixed | D-05 |
| F-032 | P3 | No uninstall path; autostart reports enabled when its target is missing | 34, 32 | Open | D-06 |
| F-033 | P3 | CI and supply-chain governance gaps | 31, 29, 38 | Partly fixed | D-08 |
| F-034 | P3 | ARM64, missing WebView2 and missing environment variables are unverified | 33, 34 | Open | D-10 |
| F-035 | P4 | Optional efficiency and clean-up items | 46, 09, 18, 20, 22, 23, 28, 42, 47, 49, 57, 05, 29 | Deferred | B-11, B-12, C-13, D-09 |

## 6. Detailed conclusions by area

- **Product and requirements (01, 02, 43, 51, 56):** README claims match the code except where F-024 and F-030 record drift. No feature is recommended for removal.
- **UX and accessibility (11, 12, 16):** the panel's draft safety, alert precedence and focus handling are sound. F-006 was a real defect and is fixed and tested. Accessibility remains verified by axe only.
- **Behaviour and logic (13, 14, 15):** additive selective off, the last-screen guard and the unmatched-keep refusal are correct. F-004 closed the one path where a keep layout could blank everything.
- **Architecture and code (04, 05, 27, 28, 42, 49, 57):** leave the structure alone. Splitting `controller.rs` has no concrete benefit today. The one structural risk is F-009.
- **Data and configuration (06, 30, 36):** atomic writes are correct. F-002, F-005 and F-008 were about which data is trusted and when it is replaced.
- **Reliability (24, 25, 26):** bounded pools, deadlines and stale-completion protection are in place. F-001, F-003 and F-007 were state combinations the tests did not reach.
- **Testing (10, 48, 55):** 90 Rust tests and 30 browser tests existed. This change adds 12 Rust tests and 3 browser tests. The enforcement code for the three safety invariants still needs seams (F-010).
- **Security (07):** no confirmed vulnerability. F-031 is hardening only.
- **Delivery and governance (29, 31, 32, 34, 37, 39):** the missing licence (F-011) is the one item only the owner can settle.
- **Performance and scale (09, 18, 19, 20, 22):** nothing was measured and nothing in the code suggests a bottleneck at this scale. No performance finding is raised.

## 7. Cross-domain synthesis

- **Merged duplicates:** the config overwrite was found by three specialists (F-005). The main-thread dependency was found by two (F-009). Snapshot policy by two (F-008). Documentation drift by two (F-030).
- **Common root cause:** decisions keyed to the daemon's remembered phase when the live display state had changed underneath it (F-001, F-002, F-004, F-014). The fixes consult live state at the decision point.
- **Conflict resolved:** specialist B proposed restricting unlock wake to sleep phases (F-014d). An existing test deliberately asserts wake in `ActiveOn`, so the behaviour was left alone and recorded as an owner decision.
- **Conflict resolved:** specialist A offered two readings of Ctrl+Alt+M in Selective Off. The code's meaning was kept; the tray gained Wake All and the README was corrected (F-024).
- **Risk introduced by a fix:** seeding held keys (F-018) can swallow the first press of a key that was released in the few milliseconds before the hooks installed. The cost is one extra key press; Esc x3 is unaffected unless Esc itself was down.
- **Retain unchanged:** CCD FFI code, the restore planner, operation ids, atomic persistence, the hand-rolled loopback server and pipe protocol, the pipe ACL and launch-credential design, panel draft safety.

## 8. Remediation and roadmap

See `REMEDIATION_ROADMAP.md` for work packages and [docs/PLAN.md](../PLAN.md) for the living plan. Order: run the hardware checklist against this change, then F-009 (experiment first), then F-010 and F-016 before any further lock or hot-plug work, then the owner decisions, then release packaging.

## 9. Requirements and release gates

| Gate | State |
|---|---|
| Format, lint, release build | Pass locally for format and lint (E-011); build and Rust tests in Windows CI (E-013) |
| Browser and axe suite | Pass, 33 of 33 (E-012) |
| Hardware checklist | Not run. Blocks release |
| High findings | Fixed in code, unverified on hardware |
| Main-thread failsafe (F-009) | Open. Blocks release until the experiment is recorded |
| Licence (F-011) | Open, owner decision. Blocks public distribution |
| Screen-reader pass | Not run |
| Uninstall path (F-032) | Open |

**Release assessment: not ready.** The app is usable by its owner today. It should not be published as a release until the checklist has one recorded pass and F-009 and F-011 are settled.

## 10. Verification record

See `EVIDENCE_INDEX.md`. In short: format and lint were run before and after the changes; the browser suite ran before (30 passed) and after (33 passed); Rust unit tests cannot run on Linux and run in Windows CI. No test was skipped, weakened or disabled. One new browser test failed on first run and exposed a real CSS bug in the new lock hint (`.hint` overrode `hidden`), which was fixed.

## 11. Outstanding decisions and residual risks

| Decision (owner) | Why it matters | Recommendation |
|---|---|---|
| Licence for the public repo (F-011) | Without one nobody may legally reuse the code | MIT or Apache-2.0, matching the dependency licences |
| Should resume keep selectively-off monitors off? (F-019) | Today every resume turns them back on | Keep them off, as hot-plug already does |
| Should unlock wake run while already ActiveOn? (F-014d) | README says sleep phases only; a test asserts otherwise | Keep the code, fix the README wording |
| Per-monitor DPI awareness (F-015) | Sharper tray icon, physical coordinates; changes window restore maths | Do it, with a mixed-DPI test |
| Stable display order for numeric selectors (F-012) | `toggle 2` twice can hit two displays | Do it; changes CLI and tray order |

Residual risk: all display-path fixes are unverified on hardware; F-009 remains a low-likelihood, high-consequence hang; dependency advisories were not looked up live.

## 12. Final review and conclusion

- **Reviewers:** four specialist subagents (A product and UX, B architecture and code, C reliability and quality, D security and delivery) and the parent. All ran on the same model, so their independence is limited to separate context and separate assignments.
- **Parent verification:** the parent re-read the baseline code for both high findings (E-009, E-010) and for every finding it fixed. Findings left open rest on one specialist's static reading each. No reciprocal review round was run between specialists.
- **Audit coverage:** complete for static evidence, 58 of 58. Runtime evidence: none on Windows.
- **Remediation:** authorised by the owner, implemented for 16 findings and part of 9, verified by tests where a test can reach (browser suite and type-checking locally, Rust tests in CI), not verified on hardware.
- **Next action:** run `docs/RELEASE-CHECKLIST.md` on the owner's dock and monitors against this branch.
