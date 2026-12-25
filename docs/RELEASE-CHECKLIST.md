# Hardware release checklist

Automated tests cannot power-cycle monitors, lock the session or unplug a dock. Run this list on real hardware before calling a build release-ready, and after any change to `controller.rs`, `input_guard.rs` or `src/display/`. Fill in the result columns and commit the file.

**Setup:** release build, default `config.toml`, all monitors on, **Capture Snapshot** taken, `daemon.log` open with `Get-Content "$env:LOCALAPPDATA\monitor-toggle\daemon.log" -Tail 50 -Wait`.

| Build (commit) | Date | Hardware (PC, dock, monitors) | Tester |
|---|---|---|---|
| | | | |

| # | Step | Expected result | Pass / fail | Notes |
|---|---|---|---|---|
| 1 | Press `Ctrl+Alt+M`, move the mouse, then press `Ctrl+Alt+M` again | Screens go dark and stay dark on mouse movement; the hotkey wakes them and the layout and windows return | | |
| 2 | Press `Ctrl+Alt+M`, then `Esc` three times within 2 seconds | Displays wake; mouse and keyboard work | | |
| 3 | Hold `Ctrl+Alt+M` down for two seconds | Screens go dark once and stay dark | | |
| 4 | Press `Ctrl+Alt+M`, then let Windows lock by itself (or lock from another session), then press a key | The sign-in screen stays visible and accepts input; after sign-in nothing is blocked | | |
| 5 | Press `Ctrl+Alt+M`, put the PC to sleep, resume | The sign-in screen is visible; after sign-in all displays are on | | |
| 6 | Enable **Lock computer when turning off monitors**, press `Ctrl+Alt+M`, sign in | Windows locks, screens sleep, any input shows the sign-in screen | | |
| 7 | Enable **Turn monitors back on when unlocking Windows**, repeat step 6 | Displays wake and the layout is restored on unlock | | |
| 8 | Turn the internal panel off from the panel, then undock the laptop | The internal panel comes on and stays on; no lock, no blocked input | | |
| 9 | With a three-display dock layout saved, connect one monitor that is not in it, press `Ctrl+Alt+E` twice | The monitor goes off and comes back on | | |
| 10 | Disable one display with `Win+P`, then run a profile that includes only that display | That display turns on; the screens never all go dark | | |
| 11 | Force a failed recovery (for example swap two identical monitors between ports and wake), then select **Capture Snapshot** | Capture succeeds, the badge returns to Active, **Sleep All** works again | | |
| 12 | Turn one external off from the panel, then press that monitor's power button off and on | The selectively-off display stays off; other displays are unaffected | | |
| 13 | Break a quote in `config.toml`, restart the daemon, toggle a tray option | A warning appears in the tray and panel; `config.toml.invalid` holds the original text | | |
| 14 | Press `Ctrl+Alt+Shift+M` while everything is on | Externals blink and return; the audio cue plays | | |
| 15 | Choose **Exit** from the tray while a recovery is running | The daemon exits after the recovery completes; no display is left disabled | | |
| 16 | End `monitor-toggled.exe` in Task Manager while screens are dark in `hotkey_only` mode | Input works at once; any input wakes the displays | | |
| 17 | Open **New Configuration**, cause an error, then **Test Layout Now** | The preview bar appears and the layout reverts after 15 seconds | | |
| 18 | Run `monitor-toggle.exe daemon reload`, `status`, and `bench` with no arguments | Reload succeeds; status prints; `bench` refuses without `--except` | | |
| 19 | Turn on Narrator and tab through the control panel and one dialog | Every control is announced with its name and state | | |
| 20 | Turn one external off from the panel, put the PC to sleep, resume and sign in | That monitor is still off; the others are on with the same layout; the log says `keeping selectively-off displays off` | | |
| 21 | Set two monitors to different scaling (for example 100% and 150%), place a window on each, press `Ctrl+Alt+M` twice | Each window returns to the same monitor and rectangle; the tray icon is sharp; no DPI warning in the log | | |
| 22 | Run `monitor-toggle.exe monitors`, then `toggle 2` twice, then `monitors` again | The same monitor goes off and comes back; the numbering is identical in both listings and in the tray menu | | |
| 23 | Select **Refresh** on one external that is working, with a window open on it | Only that monitor goes dark briefly and returns; the others do not blink; the window is back in place | | |
| 24 | Set one external to 1024x768 in Windows Display settings, then select **Refresh** on its card | The monitor returns to its previous resolution and the arrangement of the others is unchanged | | |
| 25 | Turn two externals off from the panel, then select **Refresh** on one | That one comes on; the other stays off | | |
| 26 | Unplug an external, select **Refresh** on its **Offline** card, plug it back in and refresh again | The first attempt says Windows does not detect it; the second brings it back at the right resolution | | |
| 27 | Select the **ⓘ** button in the Control Panel header, then **Source code** and **Open Ko-fi** | The About page shows the version; both links open in the default browser and the Control Panel stays open | | |
| 28 | On the About page select **Donate here**, then start a PayPal payment and cancel it | The Ko-fi form loads inside the page; PayPal opens in its own window and returns to the form | | |
