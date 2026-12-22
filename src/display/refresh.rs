//! Refreshes one display without power-cycling the others: re-detects it if Windows lost it,
//! turns its path off and on to retrain the link, and brings back its proper resolution.

use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Devices::Display::{
    DISPLAYCONFIG_PIXELFORMAT_32BPP, DISPLAYCONFIG_ROTATION_IDENTITY,
    DISPLAYCONFIG_ROTATION_ROTATE270, DISPLAYCONFIG_ROTATION_ROTATE90,
    DISPLAYCONFIG_SCALING_PREFERRED,
};

use crate::config::{self, AppConfig};
use crate::display::ccd::{
    deactivate_targets, force_mode_recommit, query_available_targets, query_displays,
    query_preferred_mode, AvailableCcdTarget, DeactivateResult, PreferredMode,
};
use crate::display::snapshot::{
    apply_snapshot, capture_active_snapshot, load_snapshot, SavedMonitorMode, TopologySnapshot,
};
use crate::display::{ddc, matching_displays, DisplayInfo};
use crate::logging;
use crate::window_restore::{self, SavedWindow};

const PATH_OFF_MS: u64 = 450;
const POLL_MS: u64 = 100;
const REDETECT_WAIT_MS: u64 = 4000;
const VERIFY_WAIT_MS: u64 = 2000;
const APPLY_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshReport {
    /// Identity after the refresh; it changes when Windows had lost the monitor's EDID.
    pub stable_key: String,
    pub summary: String,
}

/// The display a refresh acts on, as chosen by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshTarget {
    pub stable_key: String,
    pub friendly_name: String,
}

/// Resolves `selector` to exactly one display. Displays Windows currently reports win; a
/// saved display that is missing from that list can still be chosen so it can be re-detected.
pub fn find_refresh_target(
    live: &[DisplayInfo],
    saved: Option<&TopologySnapshot>,
    selector: &str,
) -> Result<RefreshTarget, String> {
    let matched = matching_displays(live, selector);
    let mut found: Vec<RefreshTarget> = matched
        .iter()
        .map(|d| RefreshTarget {
            stable_key: d.stable_key.clone(),
            friendly_name: d.friendly_name.clone(),
        })
        .collect();
    let sel = selector.trim().to_ascii_lowercase();
    if found.is_empty() && !sel.is_empty() && sel.parse::<usize>().is_err() {
        let missing: Vec<&SavedMonitorMode> = saved
            .iter()
            .flat_map(|s| &s.monitors)
            .filter(|m| {
                !live
                    .iter()
                    .any(|d| d.stable_key.eq_ignore_ascii_case(&m.stable_key))
            })
            .collect();
        let exact = missing
            .iter()
            .find(|m| m.stable_key.eq_ignore_ascii_case(&sel));
        found = match exact {
            Some(m) => vec![*m],
            None => missing
                .into_iter()
                .filter(|m| {
                    m.stable_key.to_ascii_lowercase().contains(&sel)
                        || m.friendly_name.to_ascii_lowercase().contains(&sel)
                })
                .collect(),
        }
        .into_iter()
        .map(|m| RefreshTarget {
            stable_key: m.stable_key.clone(),
            friendly_name: m.friendly_name.clone(),
        })
        .collect();
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!(
            "No display matches '{}'. Run `monitor-toggle monitors` to list them.",
            selector.trim()
        )),
        _ => Err(format!(
            "'{}' matches more than one display ({}). Refresh works on one display; use its number or stable key.",
            selector.trim(),
            found
                .iter()
                .map(|t| t.friendly_name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Resolutions Windows falls back to when it cannot read a monitor's capabilities.
pub fn is_fallback_resolution(width: u32, height: u32) -> bool {
    width.max(height) <= 1024 && width.min(height) <= 768
}

fn area(m: &SavedMonitorMode) -> u64 {
    m.width as u64 * m.height as u64
}

fn same_key(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Finds the target in a saved layout by key, or by model when that is unambiguous.
fn saved_mode_for<'a>(
    snap: &'a TopologySnapshot,
    target: &AvailableCcdTarget,
    active: &TopologySnapshot,
) -> Option<&'a SavedMonitorMode> {
    if let Some(m) = snap
        .monitors
        .iter()
        .find(|m| same_key(&m.stable_key, &target.stable_key))
    {
        return Some(m);
    }
    if target.edid_mfg == 0 && target.edid_product == 0 {
        return None;
    }
    let mut same_model = snap.monitors.iter().filter(|m| {
        m.edid_mfg == target.edid_mfg
            && m.edid_product == target.edid_product
            && !active
                .monitors
                .iter()
                .any(|a| same_key(&a.stable_key, &m.stable_key))
    });
    match (same_model.next(), same_model.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// Picks the mode the display should run at. A layout that remembers a higher resolution
/// than the live one wins; the monitor's own preferred mode is used only when nothing
/// better than a fallback resolution is known.
fn choose_mode(
    live: Option<&SavedMonitorMode>,
    known: &[&SavedMonitorMode],
    preferred: Option<&SavedMonitorMode>,
) -> Option<SavedMonitorMode> {
    let is_fallback = |m: &SavedMonitorMode| is_fallback_resolution(m.width, m.height);
    let mut good = known.iter().copied().filter(|m| !is_fallback(m));
    match live {
        Some(live) => good
            .find(|m| area(m) > area(live))
            .or_else(|| preferred.filter(|p| is_fallback(live) && area(p) > area(live)))
            .or(Some(live))
            .cloned(),
        None => good
            .next()
            .or(preferred)
            .or(known.first().copied())
            .cloned(),
    }
}

fn mode_from_preferred(
    preferred: &PreferredMode,
    target: &AvailableCcdTarget,
    template: Option<&SavedMonitorMode>,
) -> SavedMonitorMode {
    let rotation = template.map_or(DISPLAYCONFIG_ROTATION_IDENTITY, |t| t.rotation);
    // The preferred mode describes the panel; the desktop is turned for portrait displays.
    let portrait = matches!(
        rotation,
        DISPLAYCONFIG_ROTATION_ROTATE90 | DISPLAYCONFIG_ROTATION_ROTATE270
    );
    let (width, height) = if portrait {
        (preferred.height, preferred.width)
    } else {
        (preferred.width, preferred.height)
    };
    SavedMonitorMode {
        stable_key: target.stable_key.clone(),
        friendly_name: target.friendly_name.clone(),
        role: crate::display::ccd::classify_display_role(target.output_technology, ""),
        edid_mfg: target.edid_mfg,
        edid_product: target.edid_product,
        preferred_source_id: template.map_or(0, |t| t.preferred_source_id),
        source_group: None,
        position_x: 0,
        position_y: 0,
        width,
        height,
        pixel_format: DISPLAYCONFIG_PIXELFORMAT_32BPP,
        rotation,
        scaling: DISPLAYCONFIG_SCALING_PREFERRED,
        refresh_num: preferred.signal.v_sync_num,
        refresh_den: preferred.signal.v_sync_den,
        scanline_ordering: preferred.signal.scanline_ordering,
        target_video_signal: Some(preferred.signal.clone()),
    }
}

/// Builds the layout to apply: the active layout as it is, with only the target added or
/// corrected. `active` must already use the target's current key.
fn plan_refresh_layout(
    active: &TopologySnapshot,
    target: &AvailableCcdTarget,
    saved: Option<&TopologySnapshot>,
    previous: Option<&TopologySnapshot>,
    preferred: Option<&PreferredMode>,
) -> Option<TopologySnapshot> {
    let live = active
        .monitors
        .iter()
        .find(|m| same_key(&m.stable_key, &target.stable_key));
    if let Some(group) = live.and_then(|m| m.source_group) {
        // Mirrored displays share one mode, so correcting one would change its partners.
        if active
            .monitors
            .iter()
            .filter(|m| m.source_group == Some(group))
            .count()
            > 1
        {
            return Some(active.clone());
        }
    }

    let saved_mode = saved.and_then(|s| saved_mode_for(s, target, active));
    let known: Vec<&SavedMonitorMode> = saved_mode
        .into_iter()
        .chain(previous.and_then(|p| saved_mode_for(p, target, active)))
        .collect();
    let preferred = preferred.map(|p| mode_from_preferred(p, target, live.or(saved_mode)));
    let mut wanted = choose_mode(live, &known, preferred.as_ref())?;
    wanted.stable_key = target.stable_key.clone();
    wanted.edid_mfg = target.edid_mfg;
    wanted.edid_product = target.edid_product;

    if live.is_some_and(|l| (l.width, l.height) == (wanted.width, wanted.height)) {
        return Some(active.clone());
    }

    // Prefer the saved arrangement when it describes exactly the displays that will be on.
    if let (Some(snap), Some(entry)) = (saved, saved_mode) {
        if (entry.width, entry.height, entry.rotation)
            == (wanted.width, wanted.height, wanted.rotation)
        {
            let mut monitors = Vec::with_capacity(active.monitors.len() + 1);
            for m in &active.monitors {
                if same_key(&m.stable_key, &target.stable_key) {
                    continue;
                }
                let Some(s) = snap.monitors.iter().find(|s| {
                    same_key(&s.stable_key, &m.stable_key)
                        && (s.width, s.height, s.rotation) == (m.width, m.height, m.rotation)
                        && s.refresh_num as u64 * m.refresh_den as u64
                            == m.refresh_num as u64 * s.refresh_den as u64
                }) else {
                    break;
                };
                monitors.push(s.clone());
            }
            let others = active.monitors.len() - usize::from(live.is_some());
            if monitors.len() == others {
                let mut entry = entry.clone();
                entry.stable_key = target.stable_key.clone();
                monitors.push(entry);
                return Some(TopologySnapshot {
                    captured_at_unix_ms: active.captured_at_unix_ms,
                    monitors,
                });
            }
        }
    }

    // Otherwise keep every other display where it is, making room if the target grows.
    let next_group = active
        .monitors
        .iter()
        .filter_map(|m| m.source_group)
        .max()
        .map_or(0, |g| g + 1);
    wanted.source_group = Some(next_group);
    let mut monitors: Vec<SavedMonitorMode> = active
        .monitors
        .iter()
        .filter(|m| !same_key(&m.stable_key, &target.stable_key))
        .cloned()
        .collect();
    if let Some(live) = live {
        wanted.position_x = live.position_x;
        wanted.position_y = live.position_y;
        let right = live.position_x + live.width as i32;
        let bottom = live.position_y + live.height as i32;
        for m in &mut monitors {
            if m.position_x >= right {
                m.position_x += wanted.width as i32 - live.width as i32;
            }
            if m.position_y >= bottom {
                m.position_y += wanted.height as i32 - live.height as i32;
            }
        }
    } else if let Some(rightmost) = monitors
        .iter()
        .max_by_key(|m| m.position_x + m.width as i32)
    {
        wanted.position_x = rightmost.position_x + rightmost.width as i32;
        wanted.position_y = rightmost.position_y;
    }
    monitors.push(wanted);
    Some(TopologySnapshot {
        captured_at_unix_ms: active.captured_at_unix_ms,
        monitors,
    })
}

/// Display calls the refresh sequence needs, separated so the sequence can be tested.
trait RefreshOps {
    fn displays(&mut self) -> Result<Vec<DisplayInfo>, String>;
    fn targets(&mut self) -> Result<Vec<AvailableCcdTarget>, String>;
    fn capture(&mut self) -> Result<TopologySnapshot, String>;
    fn preferred(&mut self, target: &AvailableCcdTarget) -> Option<PreferredMode>;
    /// Re-enumerates monitors; the only step that may make other displays flicker.
    fn redetect(&mut self) -> Result<(), String>;
    fn turn_off(&mut self, key: &str) -> Result<bool, String>;
    fn apply(&mut self, layout: &TopologySnapshot, save_to_db: bool) -> Result<(), String>;
    fn recommit(&mut self, gdi_name: &str) -> Result<(), String>;
    fn ddc_wake(&mut self, display: &DisplayInfo);
    fn pause(&mut self, ms: u64);
}

struct LiveOps {
    ddc_assist: bool,
}

impl RefreshOps for LiveOps {
    fn displays(&mut self) -> Result<Vec<DisplayInfo>, String> {
        query_displays(true)
    }
    fn targets(&mut self) -> Result<Vec<AvailableCcdTarget>, String> {
        query_available_targets()
    }
    fn capture(&mut self) -> Result<TopologySnapshot, String> {
        capture_active_snapshot()
    }
    fn preferred(&mut self, target: &AvailableCcdTarget) -> Option<PreferredMode> {
        query_preferred_mode(target.adapter_id, target.target_id)
    }
    fn redetect(&mut self) -> Result<(), String> {
        force_mode_recommit(&[])
    }
    fn turn_off(&mut self, key: &str) -> Result<bool, String> {
        deactivate_targets(&[key.to_string()])
            .map(|r| matches!(r, DeactivateResult::Deactivated(n) if n > 0))
    }
    fn apply(&mut self, layout: &TopologySnapshot, save_to_db: bool) -> Result<(), String> {
        apply_snapshot(layout, save_to_db).map(|_| ())
    }
    fn recommit(&mut self, gdi_name: &str) -> Result<(), String> {
        force_mode_recommit(&[gdi_name.to_string()])
    }
    fn ddc_wake(&mut self, display: &DisplayInfo) {
        if self.ddc_assist {
            ddc::wake_external_monitors(std::slice::from_ref(display));
        }
    }
    fn pause(&mut self, ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }
}

fn wait_for<T>(
    ops: &mut dyn RefreshOps,
    max_ms: u64,
    mut check: impl FnMut(&mut dyn RefreshOps) -> Option<T>,
) -> Option<T> {
    let mut waited = 0;
    loop {
        if let Some(value) = check(ops) {
            return Some(value);
        }
        if waited >= max_ms {
            return None;
        }
        ops.pause(POLL_MS);
        waited += POLL_MS;
    }
}

type Connector = (u32, i32, u32);

fn connector(t: &AvailableCcdTarget) -> Connector {
    (t.adapter_id.LowPart, t.adapter_id.HighPart, t.target_id)
}

/// Finds the connected target by key, then by connector: a monitor that lost its EDID comes
/// back on the same connector under its real identity.
fn find_target(
    ops: &mut dyn RefreshOps,
    key: &str,
    at: Option<Connector>,
) -> Option<AvailableCcdTarget> {
    let targets = ops.targets().ok()?;
    targets
        .iter()
        .find(|t| t.target_available && same_key(&t.stable_key, key))
        .or_else(|| {
            targets
                .iter()
                .find(|t| t.target_available && Some(connector(t)) == at)
        })
        .cloned()
}

fn is_active(displays: &[DisplayInfo], key: &str) -> bool {
    displays
        .iter()
        .any(|d| d.active && same_key(&d.stable_key, key))
}

/// True when every display of `layout` that is still connected is on.
fn layout_is_on(displays: &[DisplayInfo], layout: &TopologySnapshot) -> bool {
    layout.monitors.iter().all(|m| {
        is_active(displays, &m.stable_key)
            || !displays
                .iter()
                .any(|d| d.available && same_key(&d.stable_key, &m.stable_key))
    })
}

fn roll_back(ops: &mut dyn RefreshOps, baseline: &TopologySnapshot) -> bool {
    for _ in 0..APPLY_ATTEMPTS {
        let applied = ops.apply(baseline, false);
        if let Err(e) = &applied {
            logging::warn(format!("Refresh rollback attempt failed: {e}"));
        }
        let restored = wait_for(ops, VERIFY_WAIT_MS, |ops| {
            let live = ops.displays().ok()?;
            layout_is_on(&live, baseline).then_some(())
        });
        if applied.is_ok() && restored.is_some() {
            return true;
        }
    }
    false
}

fn refresh_with(
    ops: &mut dyn RefreshOps,
    chosen: &RefreshTarget,
    saved: Option<&TopologySnapshot>,
    previous: Option<&TopologySnapshot>,
) -> Result<RefreshReport, String> {
    let name = chosen.friendly_name.as_str();
    let mut target = find_target(ops, &chosen.stable_key, None);
    let redetected = target.is_none();
    if redetected {
        logging::info(format!("Refresh: {name} is not detected; re-enumerating"));
        ops.redetect()?;
        target = wait_for(ops, REDETECT_WAIT_MS, |ops| {
            find_target(ops, &chosen.stable_key, None)
        });
    }
    let Some(mut target) = target else {
        return Err(format!(
            "Windows does not detect {name}. Check its power and input, unplug the video cable for a few seconds, then refresh again."
        ));
    };

    let mut baseline = ops.capture()?;
    let display = ops
        .displays()?
        .into_iter()
        .find(|d| d.active && same_key(&d.stable_key, &target.stable_key));
    let was_on = display.is_some();
    let has_others = baseline
        .monitors
        .iter()
        .any(|m| !same_key(&m.stable_key, &target.stable_key));

    let mut cycled = false;
    if let Some(display) = display.as_ref().filter(|_| !redetected) {
        ops.ddc_wake(display);
        // Windows rejects a layout with no active display, so a lone screen stays on.
        if has_others {
            cycled = ops.turn_off(&target.stable_key)?;
        }
    }
    if cycled {
        ops.pause(PATH_OFF_MS);
        let at = Some(connector(&target));
        let old_key = target.stable_key.clone();
        if let Some(back) = wait_for(ops, REDETECT_WAIT_MS, |ops| find_target(ops, &old_key, at)) {
            if !same_key(&back.stable_key, &old_key) {
                logging::info(format!(
                    "Refresh: {name} came back as {}",
                    back.friendly_name
                ));
                for m in &mut baseline.monitors {
                    if same_key(&m.stable_key, &old_key) {
                        m.stable_key = back.stable_key.clone();
                        m.friendly_name = back.friendly_name.clone();
                        m.edid_mfg = back.edid_mfg;
                        m.edid_product = back.edid_product;
                    }
                }
            }
            target = back;
        }
    }

    let preferred = ops.preferred(&target);
    let layout = plan_refresh_layout(&baseline, &target, saved, previous, preferred.as_ref());
    let Some(layout) = layout else {
        return Err(format!(
            "No usable resolution is known for {name}. Turn it on once in Windows Display settings, then refresh again."
        ));
    };
    let mode_in = |snap: &TopologySnapshot| {
        snap.monitors
            .iter()
            .find(|m| same_key(&m.stable_key, &target.stable_key))
            .map(|m| (m.width, m.height))
    };
    let old_size = mode_in(&baseline);
    let new_size = mode_in(&layout).unwrap_or_default();
    let resized = old_size.is_some_and(|old| old != new_size);

    let needs_apply = cycled || !was_on || resized;
    let mut last_error = String::new();
    let mut result: Option<DisplayInfo> = None;
    for _ in 0..APPLY_ATTEMPTS {
        if needs_apply {
            // Remember a corrected mode in Windows so the low one does not return.
            if let Err(e) = ops.apply(&layout, resized) {
                logging::warn(format!("Refresh of {name}: {e}"));
                last_error = e;
                ops.pause(POLL_MS * 3);
                continue;
            }
        }
        result = wait_for(ops, VERIFY_WAIT_MS, |ops| {
            let live = ops.displays().ok()?;
            let on = live
                .iter()
                .find(|d| d.active && same_key(&d.stable_key, &target.stable_key))?;
            (on.resolution == new_size && layout_is_on(&live, &layout)).then(|| on.clone())
        });
        if result.is_some() {
            break;
        }
    }

    let Some(display) = result else {
        let live = ops.displays().unwrap_or_default();
        let on = live
            .iter()
            .find(|d| d.active && same_key(&d.stable_key, &target.stable_key));
        if let Some(on) = on.filter(|_| layout_is_on(&live, &baseline)) {
            return Err(format!(
                "{name} is on, but Windows kept it at {}x{} instead of {}x{}. Check the cable or dock, then refresh again.",
                on.resolution.0, on.resolution.1, new_size.0, new_size.1
            ));
        }
        let restored = roll_back(ops, &baseline);
        let reason = if last_error.is_empty() {
            "it did not come back on".to_string()
        } else {
            last_error
        };
        return Err(format!(
            "Could not refresh {name}: {reason}. {}",
            if restored {
                "The previous layout was put back."
            } else {
                "The previous layout could not be confirmed; run Force Recover."
            }
        ));
    };

    if was_on && !cycled && !redetected {
        ops.recommit(&display.gdi_name)?;
    } else if !was_on {
        ops.ddc_wake(&display);
    }

    let size = format!("{}x{}", new_size.0, new_size.1);
    let summary = match old_size {
        None => format!("Refreshed {name}: turned on at {size}"),
        Some(old) if resized => format!(
            "Refreshed {name}: resolution restored from {}x{} to {size}",
            old.0, old.1
        ),
        Some(_) if redetected => format!("Refreshed {name}: detected again at {size}"),
        Some(_) => format!("Refreshed {name} at {size}"),
    };
    Ok(RefreshReport {
        stable_key: display.stable_key,
        summary,
    })
}

/// Refreshes one display and returns windows that Windows moved during the refresh.
/// `earlier_windows` are positions saved when the display was turned off, if any.
pub fn run_refresh(
    chosen: &RefreshTarget,
    config: &AppConfig,
    saved: Option<&TopologySnapshot>,
    earlier_windows: &[SavedWindow],
) -> Result<RefreshReport, String> {
    let started = Instant::now();
    logging::info(format!("Refreshing display {}", chosen.friendly_name));
    let before = query_displays(false)?;
    let mut windows = Vec::new();
    if config.recovery.restore_windows {
        windows = window_restore::capture_windows(&before);
        if !is_active(&before, &chosen.stable_key) {
            let returning: Vec<SavedWindow> = earlier_windows
                .iter()
                .filter(|w| same_key(&w.monitor_stable_key, &chosen.stable_key))
                .cloned()
                .collect();
            windows.retain(|w| !returning.iter().any(|r| r.hwnd == w.hwnd));
            windows.extend(returning);
        }
    }
    let previous = load_snapshot(&config::previous_snapshot_path())
        .ok()
        .flatten();
    let mut ops = LiveOps {
        ddc_assist: config.recovery.ddc_assist,
    };
    let result = refresh_with(&mut ops, chosen, saved, previous.as_ref());

    if !windows.is_empty() {
        if let Ok(report) = &result {
            for w in &mut windows {
                if same_key(&w.monitor_stable_key, &chosen.stable_key) {
                    w.monitor_stable_key = report.stable_key.clone();
                }
            }
        }
        let live = query_displays(false).unwrap_or_default();
        let (_, work) = window_restore::wait_for_gdi_monitors(&live, 200);
        window_restore::restore_windows(&windows, &live, &work);
    }
    let ms = started.elapsed().as_millis();
    match &result {
        Ok(report) => logging::info(format!("{} [{ms}ms]", report.summary)),
        Err(e) => logging::warn(format!("Refresh failed after {ms}ms: {e}")),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::snapshot::SavedVideoSignalInfo;
    use crate::display::DisplayRole;
    use windows_sys::Win32::Foundation::LUID;

    fn mode(key: &str, x: i32, size: (u32, u32), group: u32) -> SavedMonitorMode {
        SavedMonitorMode {
            stable_key: key.into(),
            friendly_name: key.to_uppercase(),
            role: DisplayRole::External,
            edid_mfg: 1,
            edid_product: key.bytes().map(u16::from).sum(),
            preferred_source_id: group,
            source_group: Some(group),
            position_x: x,
            position_y: 0,
            width: size.0,
            height: size.1,
            pixel_format: 4,
            rotation: 1,
            scaling: 1,
            refresh_num: 60,
            refresh_den: 1,
            scanline_ordering: 1,
            target_video_signal: None,
        }
    }

    fn snap(monitors: Vec<SavedMonitorMode>) -> TopologySnapshot {
        TopologySnapshot {
            captured_at_unix_ms: 1,
            monitors,
        }
    }

    fn preferred(width: u32, height: u32) -> PreferredMode {
        PreferredMode {
            width,
            height,
            signal: SavedVideoSignalInfo {
                pixel_rate: 1,
                h_sync_num: 1,
                h_sync_den: 1,
                v_sync_num: 60,
                v_sync_den: 1,
                active_cx: width,
                active_cy: height,
                total_cx: width,
                total_cy: height,
                video_standard: 0,
                scanline_ordering: 1,
            },
        }
    }

    fn chosen(key: &str) -> RefreshTarget {
        RefreshTarget {
            stable_key: key.into(),
            friendly_name: key.to_uppercase(),
        }
    }

    /// A small model of the Windows display state.
    #[derive(Default)]
    struct Fake {
        /// `(key, connected)` in connector order.
        panels: Vec<(String, bool)>,
        on: Vec<SavedMonitorMode>,
        preferred: Option<PreferredMode>,
        redetect_finds: Option<usize>,
        key_after_cycle: Option<(usize, String)>,
        lost_after_cycle: Option<usize>,
        fail_next_applies: u32,
        forced_size: Option<(u32, u32)>,
        log: Vec<String>,
    }

    impl Fake {
        fn new(keys: &[&str], on: Vec<SavedMonitorMode>) -> Self {
            Fake {
                panels: keys.iter().map(|k| (k.to_string(), true)).collect(),
                on,
                ..Default::default()
            }
        }
        fn on_keys(&self) -> Vec<&str> {
            let mut keys: Vec<&str> = self.on.iter().map(|m| m.stable_key.as_str()).collect();
            keys.sort_unstable();
            keys
        }
        fn count(&self, what: &str) -> usize {
            self.log.iter().filter(|l| l.starts_with(what)).count()
        }
    }

    impl RefreshOps for Fake {
        fn displays(&mut self) -> Result<Vec<DisplayInfo>, String> {
            Ok(self
                .panels
                .iter()
                .filter(|(_, connected)| *connected)
                .map(|(key, _)| {
                    let on = self.on.iter().find(|m| m.stable_key == *key);
                    DisplayInfo {
                        friendly_name: key.to_uppercase(),
                        stable_key: key.clone(),
                        gdi_name: format!("gdi-{key}"),
                        adapter_path: String::new(),
                        edid_code: String::new(),
                        role: DisplayRole::External,
                        active: on.is_some(),
                        available: true,
                        is_primary: false,
                        position: on.map_or((0, 0), |m| (m.position_x, m.position_y)),
                        resolution: on.map_or((0, 0), |m| (m.width, m.height)),
                        refresh_hz: 60.0,
                        rotation: 1,
                    }
                })
                .collect())
        }
        fn targets(&mut self) -> Result<Vec<AvailableCcdTarget>, String> {
            Ok(self
                .panels
                .iter()
                .enumerate()
                .filter(|(_, (_, connected))| *connected)
                .map(|(id, (key, _))| AvailableCcdTarget {
                    adapter_id: LUID {
                        LowPart: 1,
                        HighPart: 0,
                    },
                    target_id: id as u32,
                    active_source_id: None,
                    available_source_ids: vec![0, 1, 2],
                    stable_key: key.clone(),
                    friendly_name: key.to_uppercase(),
                    edid_mfg: 1,
                    edid_product: key.bytes().map(u16::from).sum(),
                    output_technology: 5,
                    target_available: true,
                    is_active: self.on.iter().any(|m| m.stable_key == *key),
                })
                .collect())
        }
        fn capture(&mut self) -> Result<TopologySnapshot, String> {
            Ok(snap(self.on.clone()))
        }
        fn preferred(&mut self, _: &AvailableCcdTarget) -> Option<PreferredMode> {
            self.preferred.clone()
        }
        fn redetect(&mut self) -> Result<(), String> {
            self.log.push("redetect".into());
            if let Some(i) = self.redetect_finds {
                self.panels[i].1 = true;
            }
            Ok(())
        }
        fn turn_off(&mut self, key: &str) -> Result<bool, String> {
            self.log.push(format!("off {key}"));
            self.on.retain(|m| m.stable_key != key);
            if let Some((i, new_key)) = self.key_after_cycle.take() {
                self.panels[i].0 = new_key;
            }
            if let Some(i) = self.lost_after_cycle {
                self.panels[i].1 = false;
            }
            Ok(true)
        }
        fn apply(&mut self, layout: &TopologySnapshot, save: bool) -> Result<(), String> {
            self.log.push(format!("apply save={save}"));
            if self.fail_next_applies > 0 {
                self.fail_next_applies -= 1;
                return Err("SetDisplayConfig failed with error 31".into());
            }
            self.on = layout
                .monitors
                .iter()
                .filter(|m| self.panels.iter().any(|(k, c)| *c && *k == m.stable_key))
                .cloned()
                .collect();
            if let Some(size) = self.forced_size {
                for m in &mut self.on {
                    (m.width, m.height) = size;
                }
            }
            Ok(())
        }
        fn recommit(&mut self, gdi: &str) -> Result<(), String> {
            self.log.push(format!("recommit {gdi}"));
            Ok(())
        }
        fn ddc_wake(&mut self, d: &DisplayInfo) {
            self.log.push(format!("ddc {}", d.stable_key));
        }
        fn pause(&mut self, _: u64) {}
    }

    const QHD: (u32, u32) = (2560, 1440);
    const FHD: (u32, u32) = (1920, 1080);
    const LOW: (u32, u32) = (1024, 768);

    #[test]
    fn cycles_only_the_chosen_display_and_keeps_its_mode() {
        let layout = vec![mode("a", 0, FHD, 0), mode("b", 1920, QHD, 1)];
        let mut ops = Fake::new(&["a", "b"], layout.clone());
        let saved = snap(layout.clone());
        let report = refresh_with(&mut ops, &chosen("b"), Some(&saved), None).unwrap();
        assert_eq!(ops.log, ["ddc b", "off b", "apply save=false"]);
        assert_eq!(ops.on, layout);
        assert_eq!(report.summary, "Refreshed B at 2560x1440");
    }

    #[test]
    fn restores_a_low_resolution_and_the_saved_arrangement() {
        let good = vec![
            mode("a", 0, FHD, 0),
            mode("b", 1920, QHD, 1),
            mode("c", 4480, FHD, 2),
        ];
        let mut low = good.clone();
        (low[1].width, low[1].height) = LOW;
        low[2].position_x = 1920 + 1024;
        let mut ops = Fake::new(&["a", "b", "c"], low);
        let saved = snap(good.clone());
        let report = refresh_with(&mut ops, &chosen("b"), Some(&saved), None).unwrap();
        for m in &good {
            assert!(ops.on.contains(m), "{} changed", m.stable_key);
        }
        assert!(report.summary.contains("1024x768 to 2560x1440"));
        assert_eq!(ops.count("apply save=true"), 1);
    }

    #[test]
    fn a_low_resolution_that_was_already_saved_falls_back_to_better_sources() {
        let low = vec![mode("a", 0, FHD, 0), mode("b", 1920, LOW, 1)];
        let active = snap(low.clone());
        let mut ops = Fake::new(&["a", "b"], low.clone());
        let target = ops.targets().unwrap().remove(1);

        let earlier = snap(vec![mode("a", 0, FHD, 0), mode("b", 1920, QHD, 1)]);
        let plan =
            plan_refresh_layout(&active, &target, Some(&active), Some(&earlier), None).unwrap();
        assert_eq!((plan.monitors[1].width, plan.monitors[1].height), QHD);

        let own = preferred(3840, 2160);
        let plan = plan_refresh_layout(&active, &target, Some(&active), None, Some(&own)).unwrap();
        assert_eq!(
            (plan.monitors[1].width, plan.monitors[1].height),
            (3840, 2160)
        );
    }

    #[test]
    fn an_ordinary_resolution_below_the_panel_maximum_is_left_alone() {
        let active = snap(vec![mode("a", 0, FHD, 0), mode("b", 1920, FHD, 1)]);
        let target = Fake::new(&["a", "b"], vec![]).targets().unwrap().remove(1);
        let own = preferred(3840, 2160);
        let plan = plan_refresh_layout(&active, &target, Some(&active), None, Some(&own)).unwrap();
        assert_eq!(plan, active);
    }

    #[test]
    fn growing_a_display_never_overlaps_its_neighbours() {
        let active = snap(vec![mode("a", 0, LOW, 0), mode("b", 1024, FHD, 1)]);
        let target = Fake::new(&["a"], vec![]).targets().unwrap().remove(0);
        let own = preferred(2560, 1440);
        let plan = plan_refresh_layout(&active, &target, None, None, Some(&own)).unwrap();
        let find = |k: &str| plan.monitors.iter().find(|m| m.stable_key == k).unwrap();
        assert_eq!(find("a").position_x, 0);
        assert_eq!(find("b").position_x, 2560);
        assert_ne!(find("a").source_group, find("b").source_group);
    }

    #[test]
    fn a_portrait_display_gets_its_preferred_mode_turned() {
        let mut live = mode("a", 0, (768, 1024), 0);
        live.rotation = DISPLAYCONFIG_ROTATION_ROTATE90;
        let target = Fake::new(&["a"], vec![]).targets().unwrap().remove(0);
        let own = preferred(2560, 1440);
        let plan = plan_refresh_layout(&snap(vec![live]), &target, None, None, Some(&own)).unwrap();
        assert_eq!(
            (plan.monitors[0].width, plan.monitors[0].height),
            (1440, 2560)
        );
    }

    #[test]
    fn turns_on_one_off_display_and_leaves_other_off_displays_off() {
        let good = vec![
            mode("a", 0, FHD, 0),
            mode("b", 1920, QHD, 1),
            mode("c", 4480, FHD, 2),
        ];
        let mut ops = Fake::new(&["a", "b", "c"], vec![good[0].clone()]);
        let saved = snap(good);
        let report = refresh_with(&mut ops, &chosen("b"), Some(&saved), None).unwrap();
        assert_eq!(ops.on_keys(), ["a", "b"]);
        assert_eq!(ops.count("off"), 0);
        assert!(report.summary.contains("turned on at 2560x1440"));
    }

    #[test]
    fn an_off_display_without_a_saved_mode_uses_its_own_and_sits_beside_the_rest() {
        let mut ops = Fake::new(&["a", "b"], vec![mode("a", 0, FHD, 0)]);
        ops.preferred = Some(preferred(2560, 1440));
        refresh_with(&mut ops, &chosen("b"), None, None).unwrap();
        let b = ops.on.iter().find(|m| m.stable_key == "b").unwrap();
        assert_eq!((b.position_x, b.width), (1920, 2560));
    }

    #[test]
    fn re_detects_a_display_windows_lost_and_explains_when_it_stays_lost() {
        let good = vec![mode("a", 0, FHD, 0), mode("b", 1920, QHD, 1)];
        let saved = snap(good.clone());
        let mut ops = Fake::new(&["a", "b"], vec![good[0].clone()]);
        ops.panels[1].1 = false;
        let err = refresh_with(&mut ops, &chosen("b"), Some(&saved), None).unwrap_err();
        assert!(err.contains("does not detect B"));
        assert_eq!(ops.on, vec![good[0].clone()]);

        ops.redetect_finds = Some(1);
        refresh_with(&mut ops, &chosen("b"), Some(&saved), None).unwrap();
        assert_eq!(ops.on_keys(), ["a", "b"]);
    }

    #[test]
    fn follows_a_display_that_returns_under_its_real_identity() {
        let saved = snap(vec![mode("a", 0, FHD, 0), mode("real", 1920, QHD, 1)]);
        let mut ops = Fake::new(
            &["a", "generic"],
            vec![mode("a", 0, FHD, 0), mode("generic", 1920, LOW, 1)],
        );
        ops.key_after_cycle = Some((1, "real".into()));
        let report = refresh_with(&mut ops, &chosen("generic"), Some(&saved), None).unwrap();
        assert_eq!(report.stable_key, "real");
        let real = ops.on.iter().find(|m| m.stable_key == "real").unwrap();
        assert_eq!((real.width, real.height), QHD);
    }

    #[test]
    fn a_lone_display_is_never_turned_off() {
        let mut ops = Fake::new(&["a"], vec![mode("a", 0, FHD, 0)]);
        refresh_with(&mut ops, &chosen("a"), None, None).unwrap();
        assert_eq!(ops.log, ["ddc a", "recommit gdi-a"]);
    }

    #[test]
    fn retries_and_then_rolls_back_so_no_display_is_left_off() {
        let layout = vec![mode("a", 0, FHD, 0), mode("b", 1920, QHD, 1)];
        let mut ops = Fake::new(&["a", "b"], layout.clone());
        ops.fail_next_applies = 2;
        refresh_with(&mut ops, &chosen("b"), None, None).unwrap();
        assert_eq!(ops.on, layout);

        ops.fail_next_applies = APPLY_ATTEMPTS + 1;
        let err = refresh_with(&mut ops, &chosen("b"), None, None).unwrap_err();
        assert!(err.contains("error 31"));
        assert!(err.contains("previous layout was put back"));
        assert_eq!(ops.on, layout);
    }

    #[test]
    fn a_display_that_drops_off_during_the_cycle_leaves_the_others_on() {
        let layout = vec![mode("a", 0, FHD, 0), mode("b", 1920, QHD, 1)];
        let mut ops = Fake::new(&["a", "b"], layout);
        ops.lost_after_cycle = Some(1);
        let err = refresh_with(&mut ops, &chosen("b"), None, None).unwrap_err();
        assert!(err.contains("did not come back on"));
        assert_eq!(ops.on_keys(), ["a"]);
    }

    #[test]
    fn reports_when_windows_refuses_the_higher_resolution() {
        let saved = snap(vec![mode("a", 0, LOW, 0), mode("b", 1024, QHD, 1)]);
        let mut ops = Fake::new(
            &["a", "b"],
            vec![mode("a", 0, LOW, 0), mode("b", 1024, LOW, 1)],
        );
        ops.forced_size = Some(LOW);
        let err = refresh_with(&mut ops, &chosen("b"), Some(&saved), None).unwrap_err();
        assert!(err.contains("kept it at 1024x768 instead of 2560x1440"));
        assert_eq!(ops.on_keys(), ["a", "b"]);
    }

    #[test]
    fn mirrored_displays_keep_their_shared_mode() {
        let mut b = mode("b", 0, LOW, 0);
        b.source_group = Some(0);
        let active = snap(vec![mode("a", 0, LOW, 0), b]);
        let target = Fake::new(&["a", "b"], vec![]).targets().unwrap().remove(1);
        let own = preferred(2560, 1440);
        let plan = plan_refresh_layout(&active, &target, None, None, Some(&own)).unwrap();
        assert_eq!(plan, active);
    }

    #[test]
    fn selection_needs_exactly_one_display_and_can_reach_a_lost_one() {
        let mut ops = Fake::new(&["desk-left", "desk-right"], vec![]);
        let live = ops.displays().unwrap();
        let saved = snap(vec![mode("travel", 0, FHD, 0)]);
        let pick = |s: &str| find_refresh_target(&live, Some(&saved), s);
        assert_eq!(pick("DESK-LEFT").unwrap().stable_key, "desk-left");
        assert_eq!(pick("2").unwrap().stable_key, "desk-right");
        assert_eq!(pick("travel").unwrap().friendly_name, "TRAVEL");
        assert!(pick("desk").unwrap_err().contains("more than one"));
        assert!(pick("all").unwrap_err().contains("more than one"));
        assert!(pick("nope").unwrap_err().contains("No display matches"));
        assert!(pick("9").unwrap_err().contains("No display matches"));
        assert!(pick(" ").is_err());
    }
}
