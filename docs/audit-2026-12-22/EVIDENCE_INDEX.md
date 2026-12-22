# Evidence index — AUD-2026-12-22

All commands ran on 22 December 2026 in a Linux container (rustc and clippy stable with the `x86_64-pc-windows-msvc` target added, Node 22, Playwright 1.65.1 with the container's Chromium) unless stated. No secrets appear in any evidence.

| ID | Class | What | Command or source | Result | Limits |
|---|---|---|---|---|---|
| E-001 | E1 | Baseline lint at `c798a8b` | `cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | Exit 0 | Type-checks code and tests; cannot run them. Icon resource step skipped (no `rc.exe`) |
| E-002 | E1 | Baseline format at `c798a8b` | `cargo fmt --all --check` | Exit 0 | — |
| E-003 | E1 | Baseline browser suite at `c798a8b` | `npx playwright test` with a local config pointing at the container's Chromium | 30 passed. The repository config failed first: it needs Edge unless `CI` is set (F-022) | Mocked daemon routes, not a live server or WebView2 |
| E-004 | E1 | npm advisories | `npm ci --ignore-scripts` | "found 0 vulnerabilities" | Cargo advisories were not looked up |
| E-005 | E2 | Specialist A static review | `specialists/A-product-ux.md` | 13 findings | No runtime |
| E-006 | E2/E4 | Specialist B static review | `specialists/B-architecture-code.md` | 12 findings | No runtime |
| E-007 | E2/E4 | Specialist C static review | `specialists/C-reliability-quality.md` | 13 findings | No runtime |
| E-008 | E2/E4 | Specialist D static review | `specialists/D-security-delivery.md` | 10 findings | No scanners, no live advisory lookup |
| E-009 | E2 | Parent check of F-001 | `src/controller.rs` at `c798a8b`: lock handler sets flags only (lines 995-999); `LockedOff` branch re-sleeps without checking `session_locked` (966-978) | Confirmed | Windows event order not observed |
| E-010 | E2 | Parent check of F-002 | `src/controller.rs` at `c798a8b`: recovery prefers the durable snapshot whenever one exists (773-776) | Confirmed | Not reproduced on hardware |
| E-011 | E1 | Lint and format after the changes | Same commands as E-001 and E-002 | Exit 0 | As E-001 |
| E-012 | E1 | Browser suite after the changes | Same command as E-003 | 33 passed (30 existing, 3 new) | As E-003 |
| E-013 | E1 | Windows CI on the pushed branch | `.github/workflows/check.yml` on `windows-latest`: format, lint, `cargo test`, release build, browser suite | See the pull request checks for the result of the final commit | Not hardware |
| E-014 | E1 | Owner's local folder versus `main` | `git diff --ignore-cr-at-eol --stat` in the local checkout | No differences; four files differ only in line endings | — |
