//! Central daemon state machine coordinating hotkeys, power broadcasts, IPC, and async worker jobs.

use std::collections::HashSet;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::Power::{
    RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY,
    POWERBROADCAST_SETTING,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    KillTimer, PostMessageW, PostQuitMessage, SetTimer, DEVICE_NOTIFY_WINDOW_HANDLE,
    PBT_APMRESUMEAUTOMATIC, PBT_POWERSETTINGCHANGE, SW_SHOWNORMAL, WM_APP,
};

use crate::autostart;
use crate::config::{
    self, AppConfig, HotkeyRuleAction, MonitorHotkeyRule, ThemePreference, WakeMode,
};
use crate::display::ccd::{
    deactivate_targets_timed, force_mode_recommit, has_live_gdi_mode, query_displays,
    DeactivateOutcome, DeactivateResult,
};
use crate::display::recovery::{
    run_recovery, send_monitors_off_power, RecoveryLevel, RecoveryReport, WakeContext,
};
use crate::display::refresh::{
    find_refresh_target, is_fallback_resolution, run_refresh, RefreshReport, RefreshTarget,
};
use crate::display::snapshot::{
    apply_snapshot, capture_active_snapshot, load_snapshot, save_snapshot_atomic, TopologySnapshot,
};
use crate::display::{
    is_scope_satisfied_in_selective_off, resolve_scope_keys, DisplayInfo, TargetScope,
};
use crate::hotkey::{self, ParsedHotkey};
use crate::input_guard::InputGuardHandle;
use crate::ipc::{DaemonStatus, DisplayOpGuard, IpcRequest, IpcResponse};
use crate::logging;
use crate::tray::{TrayManager, TrayMenuData, TrayVisualState};
use crate::web_server::LaunchUrlMinter;
use crate::win_util::to_wide_null;
use crate::window_restore::{capture_windows, SavedWindow};

pub const WM_APP_WORKER_DONE: u32 = WM_APP + 20;
pub const WM_APP_IPC_ACTION: u32 = WM_APP + 21;
pub const WM_APP_EXIT: u32 = WM_APP + 22;
pub const WM_WTSSESSION_CHANGE: u32 = 0x02B1;

const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;
const PBT_APMSUSPEND: u32 = 0x0004;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;

#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> i32;
}

#[link(name = "wtsapi32")]
extern "system" {
    fn WTSRegisterSessionNotification(hwnd: HWND, flags: u32) -> i32;
    fn WTSUnRegisterSessionNotification(hwnd: HWND) -> i32;
}

pub const TIMER_HPD_SETTLE: usize = 1;
const DBT_DEVNODES_CHANGED: usize = 0x0007;
const HPD_ENFORCE_WINDOW: Duration = Duration::from_secs(3);
const HPD_REENFORCE_COOLDOWN: Duration = Duration::from_millis(400);
const HPD_MAX_REENFORCE_ATTEMPTS: u32 = 2;

const HOTKEY_TOGGLE_ALL: i32 = 1;
const HOTKEY_TOGGLE_EXTERNALS: i32 = 2;
const HOTKEY_FORCE_RECOVER: i32 = 3;
const HOTKEY_MONITOR_BASE: i32 = 100;

/// `GUID_CONSOLE_DISPLAY_STATE` (`{6FE69556-704A-47A0-8F24-C28D936FDA47}`).
const GUID_CONSOLE_DISPLAY_STATE: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x6fe69556,
    data2: 0x704a,
    data3: 0x47a0,
    data4: [0x8f, 0x24, 0xc2, 0x8d, 0x93, 0x6f, 0xda, 0x47],
};

fn guids_eq(a: &windows_sys::core::GUID, b: &windows_sys::core::GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonPhase {
    ActiveOn,
    LockedOff,
    SleepingNormal,
    SelectiveOff,
    Recovering,
    RecoveryFailed,
}

impl DaemonPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            DaemonPhase::ActiveOn => "active_on",
            DaemonPhase::LockedOff => "locked_off",
            DaemonPhase::SleepingNormal => "sleeping_normal",
            DaemonPhase::SelectiveOff => "selective_off",
            DaemonPhase::Recovering => "recovering",
            DaemonPhase::RecoveryFailed => "recovery_failed",
        }
    }
}

struct QueuedJob {
    op_id: u64,
    job: WorkerJob,
}

struct CompletedJob {
    op_id: u64,
    result: WorkerResult,
}

#[derive(Clone)]
enum WorkerJob {
    SleepAll {
        trigger_vk: Option<u16>,
        wake_mode: WakeMode,
        lock_workstation: bool,
    },
    DeactivateSelective {
        target_keys: Vec<String>,
        target_names: String,
        trigger_vk: Option<u16>,
        lock_workstation: bool,
        session_locked: bool,
        allow_dpms_fallback_on_error5: bool,
        /// True for automatic hot-plug re-enforcement, which must never blank the last screen.
        auto_reenforce: bool,
    },
    ApplyFilteredSnapshot {
        filtered_snapshot: TopologySnapshot,
        expected_keep_keys: Vec<String>,
        config: AppConfig,
        trigger_vk: Option<u16>,
        lock_workstation: bool,
    },
    Recover {
        level: RecoveryLevel,
        config: AppConfig,
        snapshot: Option<TopologySnapshot>,
        saved_windows: Vec<SavedWindow>,
        wake_ctx: WakeContext,
    },
    Refresh {
        target: RefreshTarget,
        config: Box<AppConfig>,
        snapshot: Option<TopologySnapshot>,
        saved_windows: Vec<SavedWindow>,
        after_failed_recovery: bool,
    },
}

#[derive(Debug)]
pub enum WorkerResult {
    SleepAllArmed {
        wake_mode: WakeMode,
    },
    SelectiveApplied {
        live_displays: Vec<DisplayInfo>,
    },
    SelectiveLockedDpmsFallback,
    SelectiveNeedsFullSleep,
    LockFailed {
        message: String,
        selective_applied: bool,
        live_displays: Option<Vec<DisplayInfo>>,
    },
    Failed(String),
    RecoveryFinished(Result<RecoveryReport, String>),
    RefreshFinished {
        outcome: Result<RefreshReport, String>,
        after_failed_recovery: bool,
    },
    NoOp,
}

#[derive(Debug)]
pub enum DeferredUiAction {
    Toggle(TargetScope, Option<u16>),
    Off(TargetScope, Option<WakeMode>),
    PreviewProfile(TargetScope),
    On,
    Recover(bool),
    Refresh(RefreshTarget),
    SetWakeMode(WakeMode),
    SetTheme(ThemePreference),
    ReloadConfig,
    ApplyConfig {
        config: Box<AppConfig>,
        expected_config: Option<Box<AppConfig>>,
        autostart: Option<bool>,
        expected_autostart: Option<bool>,
        deadline: Instant,
        reply: mpsc::SyncSender<Result<DaemonStatus, String>>,
    },
    Shutdown,
}

pub struct Controller {
    pub hwnd: usize,
    pub ui_url: Option<String>,
    launch_minter: Option<LaunchUrlMinter>,
    pub config: AppConfig,
    pub phase: DaemonPhase,
    pub snapshot: Option<TopologySnapshot>,
    pub operation_rollback_snapshot: Option<TopologySnapshot>,
    pub saved_windows: Vec<SavedWindow>,
    pub disabled_keys: Vec<String>,
    pub last_recovery_summary: Option<String>,
    pub last_lock_error: Option<String>,
    pub hotkey_warnings: Vec<String>,
    /// Set when `config.toml` could not be loaded; surfaced with the hotkey warnings.
    pub config_warning: Option<String>,
    registered_hotkeys: Vec<(i32, ParsedHotkey, TargetScope, HotkeyRuleAction, String)>,
    power_notify: HPOWERNOTIFY,
    input_guard: Option<InputGuardHandle>,
    last_console_display_state: u32,
    console_off_since: Option<Instant>,
    last_resleep_pulse: Option<Instant>,
    selective_job_in_flight: bool,
    locked_hpd_reenforce_pending: bool,
    last_hpd_change_at: Option<Instant>,
    last_hpd_diff: String,
    last_hpd_was_disconnect: bool,
    last_reenforce_at: Option<Instant>,
    reenforce_attempts_for_hpd: u32,
    wts_registered: bool,
    session_locked: bool,
    next_op_id: u64,
    active_op_id: u64,
    latest_dispatched_op: Arc<AtomicU64>,
    shutting_down: bool,
    pub tray: Option<TrayManager>,
    pub tray_displays: Vec<DisplayInfo>,
    worker_tx: Option<Sender<QueuedJob>>,
    worker_res_rx: Receiver<CompletedJob>,
    worker_join: Option<thread::JoinHandle<()>>,
    pending_ipc_actions: Vec<DeferredUiAction>,
}

impl Controller {
    pub fn new(hwnd_raw: usize, config: AppConfig) -> Self {
        let hwnd = hwnd_raw as HWND;
        let (job_tx, job_rx) = mpsc::channel::<QueuedJob>();
        let (res_tx, res_rx) = mpsc::channel::<CompletedJob>();
        let latest_dispatched_op = Arc::new(AtomicU64::new(0));
        let worker_latest_op = latest_dispatched_op.clone();

        let worker_join = thread::Builder::new()
            .name("display-worker".to_string())
            .spawn(move || worker_loop(hwnd_raw, job_rx, res_tx, worker_latest_op))
            .expect("spawn display-worker thread");

        let power_notify = unsafe {
            RegisterPowerSettingNotification(
                hwnd,
                &GUID_CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        };
        let wts_registered =
            unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } != 0;
        if !wts_registered {
            logging::warn(
                "WTSRegisterSessionNotification failed; unlock wake detection unavailable",
            );
        }

        if power_notify == 0 {
            logging::warn(
                "RegisterPowerSettingNotification failed; display wake detection unavailable",
            );
        }

        let mut snapshot = match load_snapshot(&config::snapshot_path()) {
            Ok(snap) => snap,
            Err(e) => {
                let kept = crate::win_util::quarantine_file(&config::snapshot_path(), "invalid");
                logging::warn(format!(
                    "Saved display snapshot could not be read ({e}); starting without it{}",
                    kept.map(|p| format!(" (original kept as {})", p.display()))
                        .unwrap_or_default()
                ));
                None
            }
        };
        let displays = query_displays(true).unwrap_or_default();
        if let Ok(live_snap) = capture_active_snapshot() {
            if should_replace_durable_snapshot(snapshot.as_ref(), &live_snap) {
                persist_durable_snapshot(snapshot.as_ref(), &live_snap);
                snapshot = Some(live_snap);
            }
        }

        let initial_disabled: Vec<String> = displays
            .iter()
            .filter(|d| d.available && !d.active)
            .map(|d| d.stable_key.clone())
            .collect();
        let initial_phase = if initial_disabled.is_empty() {
            DaemonPhase::ActiveOn
        } else {
            DaemonPhase::SelectiveOff
        };

        let tray = TrayManager::new(hwnd_raw, "Ctrl + Dark — Active");

        let mut ctrl = Self {
            hwnd: hwnd_raw,
            ui_url: None,
            launch_minter: None,
            config,
            phase: initial_phase,
            snapshot,
            operation_rollback_snapshot: None,
            saved_windows: Vec::new(),
            disabled_keys: initial_disabled,
            last_recovery_summary: None,
            last_lock_error: None,
            hotkey_warnings: Vec::new(),
            config_warning: None,
            registered_hotkeys: Vec::new(),
            power_notify,
            input_guard: None,
            last_console_display_state: 1,
            console_off_since: None,
            last_resleep_pulse: None,
            selective_job_in_flight: false,
            locked_hpd_reenforce_pending: false,
            last_hpd_change_at: None,
            last_hpd_diff: String::new(),
            last_hpd_was_disconnect: false,
            last_reenforce_at: None,
            reenforce_attempts_for_hpd: 0,
            wts_registered,
            session_locked: false,
            next_op_id: 0,
            active_op_id: 0,
            latest_dispatched_op,
            shutting_down: false,
            tray: Some(tray),
            tray_displays: displays,
            worker_tx: Some(job_tx),
            worker_res_rx: res_rx,
            worker_join: Some(worker_join),
            pending_ipc_actions: Vec::new(),
        };

        ctrl.register_all_hotkeys();
        ctrl.update_tray_visual();
        ctrl
    }

    pub fn set_launch_minter(&mut self, minter: LaunchUrlMinter) {
        self.launch_minter = Some(minter);
    }

    pub fn mint_ui_url(&self) -> Option<String> {
        self.launch_minter
            .as_ref()
            .and_then(|m| m.mint_launch_url().ok())
            .or_else(|| self.ui_url.clone())
    }

    pub fn take_worker_join(&mut self) -> Option<thread::JoinHandle<()>> {
        self.worker_join.take()
    }

    fn dispatch_worker(&mut self, job: WorkerJob) {
        if self.shutting_down {
            return;
        }
        self.next_op_id = self.next_op_id.wrapping_add(1).max(1);
        let op_id = self.next_op_id;
        self.active_op_id = op_id;
        self.latest_dispatched_op.store(op_id, Ordering::Release);
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(QueuedJob { op_id, job });
        }
    }

    pub fn register_all_hotkeys(&mut self) {
        self.unregister_all_hotkeys();
        self.hotkey_warnings.clear();

        let mut specs = vec![
            (
                HOTKEY_TOGGLE_ALL,
                self.config.hotkeys.toggle_all.clone(),
                TargetScope::All,
                HotkeyRuleAction::Toggle,
                "Toggle All Monitors".to_string(),
            ),
            (
                HOTKEY_TOGGLE_EXTERNALS,
                self.config.hotkeys.toggle_externals.clone(),
                TargetScope::ExternalsOnly,
                HotkeyRuleAction::Toggle,
                "Toggle External Monitors".to_string(),
            ),
            (
                HOTKEY_FORCE_RECOVER,
                self.config.hotkeys.force_recover.clone(),
                TargetScope::All,
                HotkeyRuleAction::Toggle,
                "Force Recover Displays".to_string(),
            ),
        ];

        for (i, rule) in self.config.hotkeys.monitor_hotkeys.iter().enumerate() {
            match rule.to_scope() {
                Ok(scope) => {
                    if !rule.hotkey.trim().is_empty() {
                        specs.push((
                            HOTKEY_MONITOR_BASE + i as i32,
                            rule.hotkey.clone(),
                            scope,
                            rule.action,
                            rule.display_label(),
                        ));
                    }
                }
                Err(e) => {
                    logging::warn(&e);
                    self.hotkey_warnings.push(e);
                }
            }
        }

        for (id, raw_spec, scope, action, label) in specs {
            if raw_spec.trim().is_empty() {
                continue;
            }
            match ParsedHotkey::parse(&raw_spec) {
                Ok(parsed) => match hotkey::register_with_hwnd(self.hwnd, id, &parsed) {
                    Ok(()) => {
                        logging::info(format!(
                            "Registered hotkey {} ({label}, id={id})",
                            parsed.canonical
                        ));
                        self.registered_hotkeys
                            .push((id, parsed, scope, action, label));
                    }
                    Err(e) => {
                        logging::warn(&e);
                        self.hotkey_warnings.push(e);
                    }
                },
                Err(e) => {
                    logging::warn(&e);
                    self.hotkey_warnings.push(e);
                }
            }
        }
        if self.phase == DaemonPhase::LockedOff {
            if let Some(guard) = &self.input_guard {
                let hk_pairs: Vec<(i32, ParsedHotkey)> = self
                    .registered_hotkeys
                    .iter()
                    .map(|(id, hk, _, _, _)| (*id, hk.clone()))
                    .collect();
                guard.update_hotkeys(hk_pairs);
            } else {
                self.arm_input_guard();
            }
        }
    }

    pub fn unregister_all_hotkeys(&mut self) {
        for (id, _, _, _, _) in self.registered_hotkeys.drain(..) {
            hotkey::unregister_with_hwnd(self.hwnd, id);
        }
    }

    pub fn handle_hotkey(&mut self, id: i32) {
        if id == HOTKEY_FORCE_RECOVER {
            self.trigger_recover(true);
            return;
        }
        if let Some((_, hk, scope, action, _)) = self
            .registered_hotkeys
            .iter()
            .find(|(reg_id, _, _, _, _)| *reg_id == id)
            .cloned()
        {
            match action {
                HotkeyRuleAction::Toggle => self.trigger_toggle(scope, Some(hk.vk)),
                HotkeyRuleAction::Off => self.trigger_off(scope, None, Some(hk.vk)),
            }
        }
    }

    pub fn trigger_toggle(&mut self, scope: TargetScope, trigger_vk: Option<u16>) {
        match (&self.phase, &scope) {
            (DaemonPhase::RecoveryFailed, _) => {
                self.trigger_on();
                return;
            }
            (DaemonPhase::LockedOff | DaemonPhase::SleepingNormal, TargetScope::All) => {
                self.trigger_on();
                return;
            }
            (DaemonPhase::LockedOff | DaemonPhase::SleepingNormal, _) => {
                // Any toggle while all screens are sleeping wakes everything safely first.
                self.trigger_on();
                return;
            }
            (DaemonPhase::SelectiveOff | DaemonPhase::ActiveOn, _) => {
                let live = query_displays(true).unwrap_or_default();
                // A display switched off outside the app (Win+P, Display settings) leaves the
                // phase at ActiveOn; treat that like SelectiveOff so toggling it restores it.
                let has_inactive = live.iter().any(|d| d.available && !d.active);
                if self.phase == DaemonPhase::ActiveOn && !has_inactive {
                    self.trigger_off(scope, None, trigger_vk);
                    return;
                }
                if is_scope_satisfied_in_selective_off(&live, &scope) {
                    self.trigger_on();
                    return;
                }
                let target_keys = resolve_scope_keys(&live, &scope);
                let any_target_active = live.iter().any(|d| {
                    d.active
                        && target_keys
                            .iter()
                            .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
                });
                if !any_target_active && !scope.is_explicit_keep_layout() {
                    self.trigger_on();
                    return;
                }
            }
            _ => {}
        }

        self.trigger_off(scope, None, trigger_vk);
    }

    pub fn trigger_preview(&mut self, scope: TargetScope) {
        self.trigger_off_with_lock(scope, None, None, false);
    }

    pub fn trigger_off(
        &mut self,
        scope: TargetScope,
        wake_override: Option<WakeMode>,
        trigger_vk: Option<u16>,
    ) {
        self.trigger_off_with_lock(scope, wake_override, trigger_vk, true);
    }

    fn trigger_off_with_lock(
        &mut self,
        scope: TargetScope,
        wake_override: Option<WakeMode>,
        trigger_vk: Option<u16>,
        allow_lock: bool,
    ) {
        if self.shutting_down
            || matches!(
                self.phase,
                DaemonPhase::Recovering | DaemonPhase::RecoveryFailed
            )
        {
            return;
        }
        if matches!(
            self.phase,
            DaemonPhase::LockedOff | DaemonPhase::SleepingNormal
        ) {
            // Repeated OFF is idempotent; changing guards while asleep can leave
            // normal-wake mode swallowing all keyboard and mouse input.
            return;
        }
        self.last_lock_error = None;

        let all_connected: Option<Vec<DisplayInfo>> = if matches!(scope, TargetScope::All) {
            None
        } else {
            Some(
                query_displays(true)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|d| d.available)
                    .collect(),
            )
        };

        // Persist the rollback baseline before changing displays when all available
        // monitors are active, preserving any larger multi-monitor dock baseline.
        if self.phase == DaemonPhase::ActiveOn {
            let live_has_inactive = match &all_connected {
                Some(list) => list.iter().any(|d| !d.active),
                None => query_displays(true)
                    .map(|list| list.iter().any(|d| d.available && !d.active))
                    .unwrap_or(false),
            };
            if !live_has_inactive {
                if let Err(e) = self.capture_pre_action_state() {
                    if !matches!(scope, TargetScope::All) {
                        let msg = format!("Pre-action snapshot capture failed: {e}");
                        logging::error(&msg);
                        self.last_recovery_summary = Some(format!("Error: {msg}"));
                        self.show_tray_balloon("Ctrl + Dark", &msg);
                        return;
                    }
                    logging::warn(format!("Pre-sleep snapshot capture warning: {e}"));
                }
            }
        }

        let lock_workstation = allow_lock && self.config.lock_workstation_on_sleep;

        match scope {
            TargetScope::All => {
                // Locking switches to Secure Desktop where low-level input hooks cannot run cleanly.
                let wake_mode = if lock_workstation {
                    WakeMode::AnyInput
                } else {
                    wake_override.unwrap_or(self.config.wake_mode)
                };
                if wake_mode == WakeMode::HotkeyOnly {
                    self.arm_input_guard();
                } else {
                    self.disarm_input_guard();
                }
                self.selective_job_in_flight = false;
                self.locked_hpd_reenforce_pending = false;
                self.last_hpd_change_at = None;
                self.last_hpd_diff.clear();
                self.last_hpd_was_disconnect = false;
                self.last_reenforce_at = None;
                self.reenforce_attempts_for_hpd = 0;
                self.phase = if wake_mode == WakeMode::HotkeyOnly {
                    DaemonPhase::LockedOff
                } else {
                    DaemonPhase::SleepingNormal
                };
                self.dispatch_worker(WorkerJob::SleepAll {
                    trigger_vk,
                    wake_mode,
                    lock_workstation,
                });
                self.update_tray_visual();
            }
            TargetScope::ExternalsOnly
            | TargetScope::Monitor(_)
            | TargetScope::Monitors(_)
            | TargetScope::Except(_)
            | TargetScope::Profile { .. } => {
                let all_connected = all_connected.unwrap_or_default();

                let plan = plan_selective_off(&all_connected, &scope);

                if let SelectiveOffPlan::ApplyFilteredKeep(ref keep_keys) = plan {
                    let keep_displays: Vec<&DisplayInfo> = all_connected
                        .iter()
                        .filter(|d| {
                            keep_keys
                                .iter()
                                .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
                        })
                        .collect();
                    let Some(snap) = &self.snapshot else {
                        let msg = "Cannot switch layout: capture a full topology snapshot first."
                            .to_string();
                        logging::warn(&msg);
                        self.last_recovery_summary = Some(format!("Error: {msg}"));
                        self.show_tray_balloon("Ctrl + Dark", &msg);
                        return;
                    };
                    let filtered = filter_snapshot_for_displays(snap, &keep_displays);
                    if filtered.monitors.len() < keep_displays.len() {
                        let missing: Vec<&str> = keep_displays
                            .iter()
                            .filter(|d| {
                                !filtered
                                    .monitors
                                    .iter()
                                    .any(|m| m.stable_key.eq_ignore_ascii_case(&d.stable_key))
                            })
                            .map(|d| d.friendly_name.as_str())
                            .collect();
                        let msg = format!(
                            "Cannot switch layout: connected display(s) [{}] are absent from the saved snapshot. Wake All and Capture Snapshot first.",
                            missing.join(", ")
                        );
                        logging::warn(&msg);
                        self.last_recovery_summary = Some(format!("Error: {msg}"));
                        self.show_tray_balloon("Ctrl + Dark", &msg);
                        return;
                    }
                    let disabled_keys: Vec<String> = all_connected
                        .iter()
                        .filter(|d| {
                            keep_displays
                                .iter()
                                .all(|k| !k.stable_key.eq_ignore_ascii_case(&d.stable_key))
                        })
                        .map(|d| d.stable_key.clone())
                        .collect();
                    self.phase = DaemonPhase::SelectiveOff;
                    self.disabled_keys = disabled_keys;
                    self.selective_job_in_flight = true;
                    self.dispatch_worker(WorkerJob::ApplyFilteredSnapshot {
                        filtered_snapshot: filtered,
                        expected_keep_keys: keep_keys.clone(),
                        config: self.config.clone(),
                        trigger_vk,
                        lock_workstation,
                    });
                    self.update_tray_visual();
                    return;
                }

                match plan {
                    SelectiveOffPlan::SleepAll => {
                        self.trigger_off_with_lock(
                            TargetScope::All,
                            wake_override,
                            trigger_vk,
                            allow_lock,
                        );
                    }
                    SelectiveOffPlan::DeactivateActive(keys) => {
                        self.phase = DaemonPhase::SelectiveOff;
                        for k in &keys {
                            if !self.disabled_keys.iter().any(|d| d.eq_ignore_ascii_case(k)) {
                                self.disabled_keys.push(k.clone());
                            }
                        }
                        let target_names = describe_keys(&all_connected, &keys);
                        self.selective_job_in_flight = true;
                        self.dispatch_worker(WorkerJob::DeactivateSelective {
                            target_keys: keys,
                            target_names,
                            trigger_vk,
                            lock_workstation,
                            session_locked: false,
                            allow_dpms_fallback_on_error5: false,
                            auto_reenforce: false,
                        });
                        self.update_tray_visual();
                    }
                    SelectiveOffPlan::UnmatchedKeep(off_names) => {
                        let msg = format!(
                            "Keep profile matched no connected displays (would turn off {}). Edit the profile or reconnect the display.",
                            describe_keys(&all_connected, &off_names)
                        );
                        logging::warn(&msg);
                        self.last_recovery_summary = Some(format!("Error: {msg}"));
                        self.show_tray_balloon("Ctrl + Dark", &msg);
                    }
                    SelectiveOffPlan::NoOp | SelectiveOffPlan::ApplyFilteredKeep(_) => {
                        logging::warn(format!("No active display matched scope {scope:?}"));
                        self.notify_user(
                            "Nothing to turn off: no active connected display matched that selection.",
                        );
                    }
                }
            }
        }
    }

    pub fn trigger_on(&mut self) {
        self.trigger_on_with_unlock(false);
    }

    fn trigger_on_with_unlock(&mut self, from_session_unlock: bool) {
        self.disarm_input_guard();
        self.trigger_recover_with_context(false, from_session_unlock);
    }

    pub fn trigger_recover(&mut self, hard: bool) {
        self.trigger_recover_with_context(hard, false);
    }

    fn trigger_recover_with_context(&mut self, hard: bool, from_session_unlock: bool) {
        self.disarm_input_guard();
        if self.shutting_down || self.phase == DaemonPhase::Recovering {
            return;
        }
        let was_selective_off = self.phase == DaemonPhase::SelectiveOff;
        let console_display_off = self.last_console_display_state == 0;
        self.selective_job_in_flight = false;
        self.locked_hpd_reenforce_pending = false;
        self.last_hpd_change_at = None;
        self.last_hpd_diff.clear();
        self.last_reenforce_at = None;
        self.reenforce_attempts_for_hpd = 0;
        self.phase = DaemonPhase::Recovering;

        let level = if hard {
            RecoveryLevel::HardBounce
        } else {
            RecoveryLevel::Standard
        };
        let available_keys: Vec<String> = query_displays(true)
            .unwrap_or_default()
            .into_iter()
            .filter(|d| d.available)
            .map(|d| d.stable_key)
            .collect();
        let rollback_snapshot = pick_recovery_snapshot(
            self.snapshot.as_ref(),
            self.operation_rollback_snapshot.as_ref(),
            &available_keys,
        )
        .cloned();
        self.dispatch_worker(WorkerJob::Recover {
            level,
            config: self.config.clone(),
            snapshot: rollback_snapshot,
            saved_windows: self.saved_windows.clone(),
            wake_ctx: WakeContext {
                was_selective_off,
                console_display_off,
                from_session_unlock,
            },
        });
        self.update_tray_visual();
    }

    /// Refreshes one display. Other actions wait, as they do during a recovery.
    pub fn trigger_refresh(&mut self, target: RefreshTarget) {
        if self.shutting_down {
            return;
        }
        if let Some(reason) = refresh_block_reason(&self.phase) {
            self.show_tray_balloon("Ctrl + Dark", reason);
            return;
        }
        let after_failed_recovery = self.phase == DaemonPhase::RecoveryFailed;
        self.selective_job_in_flight = false;
        self.locked_hpd_reenforce_pending = false;
        self.last_hpd_change_at = None;
        self.last_hpd_diff.clear();
        self.last_reenforce_at = None;
        self.reenforce_attempts_for_hpd = 0;
        self.phase = DaemonPhase::Recovering;
        self.dispatch_worker(WorkerJob::Refresh {
            target,
            config: Box::new(self.config.clone()),
            snapshot: self.snapshot.clone(),
            saved_windows: self.saved_windows.clone(),
            after_failed_recovery,
        });
        self.update_tray_visual();
    }

    pub fn on_worker_done(&mut self) {
        while let Ok(completed) = self.worker_res_rx.try_recv() {
            if !should_apply_completion(completed.op_id, self.active_op_id) {
                logging::info(format!(
                    "Ignoring stale worker completion (op_id={}, active_op_id={})",
                    completed.op_id, self.active_op_id
                ));
                continue;
            }
            match completed.result {
                WorkerResult::NoOp => {
                    self.selective_job_in_flight = false;
                }
                WorkerResult::Failed(error) => {
                    logging::error(&error);
                    self.selective_job_in_flight = false;
                    self.last_recovery_summary = Some(format!("Error: {error}"));
                    if self.phase != DaemonPhase::Recovering {
                        let live = query_displays(true).unwrap_or_default();
                        self.disabled_keys = live
                            .iter()
                            .filter(|d| d.available && !d.active)
                            .map(|d| d.stable_key.clone())
                            .collect();
                        self.phase = if self.disabled_keys.is_empty() {
                            DaemonPhase::ActiveOn
                        } else {
                            DaemonPhase::SelectiveOff
                        };
                        self.update_tray_visual();
                    }
                }
                WorkerResult::LockFailed {
                    message,
                    selective_applied,
                    live_displays,
                } => {
                    logging::error(&message);
                    self.selective_job_in_flight = false;
                    self.last_lock_error = Some(message.clone());
                    self.show_tray_balloon("Ctrl + Dark — Workstation Lock Failed", &message);
                    if !selective_applied {
                        self.disarm_input_guard();
                        let live = query_displays(true).unwrap_or_default();
                        self.disabled_keys = live
                            .iter()
                            .filter(|d| d.available && !d.active)
                            .map(|d| d.stable_key.clone())
                            .collect();
                        self.phase = if self.disabled_keys.is_empty() {
                            DaemonPhase::ActiveOn
                        } else {
                            DaemonPhase::SelectiveOff
                        };
                    } else if let Some(live) = live_displays {
                        self.disabled_keys = reconcile_disabled_keys(&self.disabled_keys, &live);
                        self.phase = if self.disabled_keys.is_empty() {
                            DaemonPhase::ActiveOn
                        } else {
                            DaemonPhase::SelectiveOff
                        };
                        self.tray_displays = live;
                    }
                    self.update_tray_visual();
                }
                WorkerResult::SleepAllArmed { wake_mode } => {
                    self.last_lock_error = None;
                    logging::info(format!("Monitors entered sleep ({wake_mode:?})"));
                }
                WorkerResult::SelectiveApplied { live_displays } => {
                    self.selective_job_in_flight = false;
                    self.last_lock_error = None;
                    let in_hpd_window = self
                        .last_hpd_change_at
                        .is_some_and(|t| t.elapsed() <= HPD_ENFORCE_WINDOW);
                    let midflight_reactivated = in_hpd_window
                        && self.reenforce_attempts_for_hpd < HPD_MAX_REENFORCE_ATTEMPTS
                        && self.disabled_keys.iter().any(|prev_key| {
                            live_displays.iter().any(|d| {
                                d.available
                                    && d.active
                                    && d.stable_key.eq_ignore_ascii_case(prev_key)
                            })
                        })
                        && live_displays.iter().any(|d| {
                            d.available
                                && d.active
                                && !self
                                    .disabled_keys
                                    .iter()
                                    .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
                        });

                    if midflight_reactivated {
                        unsafe {
                            SetTimer(self.hwnd as HWND, TIMER_HPD_SETTLE, 300, None);
                        }
                    } else {
                        self.disabled_keys =
                            reconcile_disabled_keys(&self.disabled_keys, &live_displays);
                        if self.disabled_keys.is_empty() {
                            self.phase = DaemonPhase::ActiveOn;
                            self.last_hpd_diff.clear();
                            self.last_hpd_was_disconnect = false;
                        }
                    }
                    self.tray_displays = live_displays;
                    self.update_tray_visual();
                }
                WorkerResult::SelectiveLockedDpmsFallback => {
                    self.selective_job_in_flight = false;
                    self.locked_hpd_reenforce_pending = true;
                    unsafe {
                        KillTimer(self.hwnd as HWND, TIMER_HPD_SETTLE);
                    }
                    self.update_tray_visual();
                }
                WorkerResult::SelectiveNeedsFullSleep => {
                    self.selective_job_in_flight = false;
                    self.trigger_off(TargetScope::All, None, None);
                }
                WorkerResult::RefreshFinished {
                    outcome,
                    after_failed_recovery,
                } => {
                    let refreshed = outcome.is_ok();
                    match outcome {
                        Ok(report) => self.last_recovery_summary = Some(report.summary),
                        Err(e) => self.notify_user(&e),
                    }
                    let live = query_displays(true).unwrap_or_default();
                    self.disabled_keys = disabled_keys_after_refresh(&self.disabled_keys, &live);
                    self.phase = if after_failed_recovery && !refreshed {
                        DaemonPhase::RecoveryFailed
                    } else if self.disabled_keys.is_empty() {
                        DaemonPhase::ActiveOn
                    } else {
                        DaemonPhase::SelectiveOff
                    };
                    self.tray_displays = live;
                    self.update_tray_visual();
                }
                WorkerResult::RecoveryFinished(outcome) => {
                    self.selective_job_in_flight = false;
                    self.last_lock_error = None;
                    let failed = outcome.is_err();
                    match outcome {
                        Ok(report) => {
                            self.last_recovery_summary = Some(report.summary);
                        }
                        Err(e) => {
                            logging::error(format!("Recovery failed: {e}"));
                            self.last_recovery_summary = Some(format!("Error: {e}"));
                        }
                    }
                    let live = query_displays(true).unwrap_or_default();
                    self.disabled_keys = live
                        .iter()
                        .filter(|d| d.available && !d.active)
                        .map(|d| d.stable_key.clone())
                        .collect();
                    self.phase = if failed {
                        DaemonPhase::RecoveryFailed
                    } else if self.disabled_keys.is_empty() {
                        DaemonPhase::ActiveOn
                    } else {
                        let names = describe_keys(&live, &self.disabled_keys);
                        let note = format!(
                            "{} connected display(s) are still off because they are not in the saved layout [{names}]. Turn them on in Windows Display settings, then Capture Snapshot.",
                            self.disabled_keys.len()
                        );
                        logging::warn(&note);
                        self.last_recovery_summary =
                            Some(match self.last_recovery_summary.take() {
                                Some(prev) => format!("{prev} {note}"),
                                None => note,
                            });
                        DaemonPhase::SelectiveOff
                    };
                    self.tray_displays = live;
                    self.update_tray_visual();
                }
            }
        }
    }

    pub fn on_power_broadcast(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let evt = wparam as u32;
        if evt == PBT_APMSUSPEND {
            // The sign-in screen after resume cannot reach the input guard's hotkeys, so a
            // hotkey-only sleep must not survive a system suspend.
            self.stand_down_hotkey_only_sleep("system suspend");
            return;
        }
        if evt == PBT_APMRESUMEAUTOMATIC {
            if should_recover_on_resume(
                self.config.recovery.recover_on_system_wake,
                &self.phase,
                self.session_locked,
            ) {
                logging::info("System resume detected; verifying display recovery");
                self.trigger_recover(false);
            } else if self.phase == DaemonPhase::SelectiveOff {
                logging::info("System resume detected; keeping selectively-off displays off");
            }
            return;
        }

        if evt == PBT_POWERSETTINGCHANGE && lparam != 0 {
            let setting = unsafe { &*(lparam as *const POWERBROADCAST_SETTING) };
            if guids_eq(&setting.PowerSetting, &GUID_CONSOLE_DISPLAY_STATE)
                && setting.DataLength >= 4
            {
                let state = unsafe { *(setting.Data.as_ptr() as *const u32) };
                let prev = self.last_console_display_state;
                self.last_console_display_state = state;

                if state == 0 {
                    self.console_off_since = Some(Instant::now());
                } else if state == 1 && prev == 0 {
                    let off_duration = self
                        .console_off_since
                        .take()
                        .map(|t| t.elapsed())
                        .unwrap_or_default();

                    if self.phase == DaemonPhase::LockedOff && self.session_locked {
                        // Never fight the Windows sign-in screen: it cannot see our hotkeys.
                        self.stand_down_hotkey_only_sleep("display wake on a locked session");
                    } else if should_resleep_on_console_wake(&self.phase, self.session_locked) {
                        // Mouse bump or raw HID woke console display while locked off -> instant re-sleep.
                        let allow_pulse = self
                            .last_resleep_pulse
                            .map(|t| t.elapsed() >= Duration::from_millis(150))
                            .unwrap_or(true);
                        if allow_pulse {
                            self.last_resleep_pulse = Some(Instant::now());
                            logging::info(
                                "Suppressed unwanted wake in LockedOff mode; re-sleeping",
                            );
                            send_monitors_off_power(Some(self.hwnd));
                        }
                    } else if !self.session_locked
                        && (self.phase == DaemonPhase::SleepingNormal
                            || (self.phase == DaemonPhase::ActiveOn
                                && self.config.recovery.recover_on_system_wake
                                && off_duration >= Duration::from_secs(2)))
                    {
                        logging::info("Display wake detected; running anti-black-screen recovery");
                        self.trigger_recover(false);
                    }
                }
            }
        }
    }

    pub fn on_session_change(&mut self, wparam: WPARAM) {
        match wparam {
            WTS_SESSION_LOCK => {
                self.session_locked = true;
                self.locked_hpd_reenforce_pending = false;
                self.last_hpd_was_disconnect = false;
                logging::info("Windows session locked");
                self.stand_down_hotkey_only_sleep("session lock");
            }
            WTS_SESSION_UNLOCK => {
                self.session_locked = false;
                let pending_reenforce = std::mem::take(&mut self.locked_hpd_reenforce_pending);
                logging::info("Windows session unlocked");
                if should_wake_on_session_unlock(self.config.wake_on_session_unlock, &self.phase) {
                    logging::info(
                        "Session unlock wake enabled; waking monitors and running recovery",
                    );
                    self.trigger_on_with_unlock(true);
                } else if pending_reenforce
                    && self.phase == DaemonPhase::SelectiveOff
                    && !self.disabled_keys.is_empty()
                {
                    let live = query_displays(true).unwrap_or_default();
                    let reactivated: Vec<String> = live
                        .iter()
                        .filter(|d| {
                            d.available
                                && d.active
                                && self
                                    .disabled_keys
                                    .iter()
                                    .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
                        })
                        .map(|d| d.stable_key.clone())
                        .collect();
                    let other_active = live
                        .iter()
                        .filter(|d| {
                            d.available
                                && d.active
                                && !self
                                    .disabled_keys
                                    .iter()
                                    .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
                        })
                        .count();
                    if !reactivated.is_empty() && other_active > 0 {
                        let names = describe_keys(&live, &reactivated);
                        logging::info(format!(
                            "Re-applying selective off on session unlock after locked-session hot-plug [{names}]"
                        ));
                        self.selective_job_in_flight = true;
                        self.dispatch_worker(WorkerJob::DeactivateSelective {
                            target_keys: reactivated,
                            target_names: names,
                            trigger_vk: None,
                            lock_workstation: false,
                            session_locked: false,
                            allow_dpms_fallback_on_error5: false,
                            auto_reenforce: true,
                        });
                    } else if other_active == 0 {
                        self.disabled_keys = live
                            .iter()
                            .filter(|d| d.available && !d.active)
                            .map(|d| d.stable_key.clone())
                            .collect();
                        if self.disabled_keys.is_empty() {
                            self.phase = DaemonPhase::ActiveOn;
                        }
                        self.update_tray_visual();
                    }
                } else if self.phase == DaemonPhase::SleepingNormal
                    && self.last_console_display_state == 1
                {
                    self.phase = DaemonPhase::ActiveOn;
                    self.update_tray_visual();
                }
            }
            _ => {}
        }
    }

    pub fn on_display_change(&mut self) {
        let live = query_displays(true).unwrap_or_default();
        let prev = std::mem::replace(&mut self.tray_displays, live.clone());

        if self.phase == DaemonPhase::ActiveOn {
            if should_auto_capture_snapshot(self.session_locked, self.last_console_display_state) {
                if let Ok(live_snap) = capture_active_snapshot() {
                    if should_replace_durable_snapshot(self.snapshot.as_ref(), &live_snap) {
                        persist_durable_snapshot(self.snapshot.as_ref(), &live_snap);
                        self.snapshot = Some(live_snap);
                    }
                }
            }
        } else if self.phase == DaemonPhase::SelectiveOff && !self.disabled_keys.is_empty() {
            if self.session_locked && self.locked_hpd_reenforce_pending {
                return;
            }
            let other_changed = other_topology_changed(&prev, &live, &self.disabled_keys);
            if other_changed {
                self.last_hpd_change_at = Some(Instant::now());
                self.reenforce_attempts_for_hpd = 0;
                self.last_hpd_was_disconnect =
                    is_disconnect_or_off_hpd(&prev, &live, &self.disabled_keys);
                let diff = describe_other_topology_diff(&prev, &live, &self.disabled_keys);
                if !diff.is_empty() {
                    self.last_hpd_diff = diff;
                }
                if self.selective_job_in_flight {
                    let diff_label = if self.last_hpd_diff.is_empty() {
                        "topology changed"
                    } else {
                        self.last_hpd_diff.as_str()
                    };
                    logging::info(format!(
                        "Monitor hot-plug ({diff_label}) arrived while selective-off job is in flight; deferring follow-up to settle timer"
                    ));
                }
                unsafe {
                    SetTimer(self.hwnd as HWND, TIMER_HPD_SETTLE, 500, None);
                }
            }

            if self.session_locked && self.last_console_display_state == 0 {
                return;
            }

            let within_hpd_window = other_changed
                || self
                    .last_hpd_change_at
                    .is_some_and(|t| t.elapsed() <= HPD_ENFORCE_WINDOW);
            let cooldown_elapsed = self
                .last_reenforce_at
                .map(|t| t.elapsed() >= HPD_REENFORCE_COOLDOWN)
                .unwrap_or(true);

            match plan_selective_display_change(
                &live,
                &self.disabled_keys,
                within_hpd_window,
                self.selective_job_in_flight,
                self.reenforce_attempts_for_hpd,
                cooldown_elapsed,
                self.session_locked,
            ) {
                SelectiveChangeAction::ReDeactivate(keys) => {
                    let names = describe_keys(&live, &keys);
                    let live_diff = describe_other_topology_diff(&prev, &live, &self.disabled_keys);
                    let diff = if !live_diff.is_empty() {
                        live_diff.as_str()
                    } else {
                        self.last_hpd_diff.as_str()
                    };
                    if diff.is_empty() {
                        logging::info(format!(
                            "Re-disabling {} selectively-off display(s) after monitor hot-plug change [{names}]",
                            keys.len()
                        ));
                    } else {
                        logging::info(format!(
                            "Re-disabling {} selectively-off display(s) after monitor hot-plug ({diff}) [{names}]",
                            keys.len()
                        ));
                    }
                    self.selective_job_in_flight = true;
                    self.last_reenforce_at = Some(Instant::now());
                    self.reenforce_attempts_for_hpd += 1;
                    self.dispatch_worker(WorkerJob::DeactivateSelective {
                        target_keys: keys,
                        target_names: names,
                        trigger_vk: None,
                        lock_workstation: false,
                        session_locked: self.session_locked,
                        allow_dpms_fallback_on_error5: self.session_locked
                            && self.last_hpd_was_disconnect,
                        auto_reenforce: true,
                    });
                }
                SelectiveChangeAction::SyncDisabledKeys(next_disabled) => {
                    logging::info(format!(
                        "Synced selective-off state after display change (remaining_disabled={})",
                        next_disabled.len()
                    ));
                    self.disabled_keys = next_disabled;
                    if self.disabled_keys.is_empty() {
                        self.phase = DaemonPhase::ActiveOn;
                        self.last_hpd_diff.clear();
                        self.last_hpd_was_disconnect = false;
                    }
                    self.update_tray_visual();
                }
                SelectiveChangeAction::None => {}
            }
        }
    }

    pub fn on_device_change(&mut self, wparam: WPARAM) {
        if wparam == DBT_DEVNODES_CHANGED && self.phase == DaemonPhase::SelectiveOff {
            self.on_display_change();
        }
    }

    pub fn on_timer(&mut self, timer_id: usize) {
        if timer_id == TIMER_HPD_SETTLE {
            unsafe {
                KillTimer(self.hwnd as HWND, TIMER_HPD_SETTLE);
            }
            if self.phase == DaemonPhase::SelectiveOff {
                self.on_display_change();
            }
        }
    }

    pub fn capture_healthy_state(&mut self) -> Result<usize, String> {
        let recovering_from_failure = self.phase == DaemonPhase::RecoveryFailed;
        let any_inactive = if recovering_from_failure {
            query_displays(true)?
                .iter()
                .any(|d| d.available && !d.active)
        } else {
            false
        };
        can_capture_snapshot(&self.phase, any_inactive)?;
        let _op_guard = DisplayOpGuard::try_acquire(2000)?;
        let count = self.capture_healthy_state_inner()?;
        if recovering_from_failure {
            // The user accepted the current layout as the new baseline.
            logging::info("Snapshot captured after a failed recovery; accepting current layout");
            self.disabled_keys.clear();
            self.phase = DaemonPhase::ActiveOn;
            self.last_recovery_summary = Some(format!(
                "Accepted the current layout ({count} display(s)) as the new snapshot."
            ));
            self.update_tray_visual();
        }
        Ok(count)
    }

    /// Leaves hotkey-only sleep for ordinary sleep so the Windows sign-in screen stays usable.
    fn stand_down_hotkey_only_sleep(&mut self, reason: &str) {
        if self.phase != DaemonPhase::LockedOff {
            return;
        }
        logging::info(format!(
            "Hotkey-only sleep stood down on {reason}; any input now wakes the displays"
        ));
        self.disarm_input_guard();
        self.phase = phase_after_session_lock(&self.phase);
        self.update_tray_visual();
    }

    /// Logs a refused or ignored request and makes it visible in the panel and tray.
    fn notify_user(&mut self, msg: &str) {
        logging::warn(msg);
        self.last_recovery_summary = Some(format!("Error: {msg}"));
        self.show_tray_balloon("Ctrl + Dark", msg);
    }

    fn capture_healthy_state_inner(&mut self) -> Result<usize, String> {
        let live_displays = query_displays(false)?;
        self.saved_windows = capture_windows(&live_displays);
        let snap = capture_active_snapshot()?;
        let count = snap.monitors.len();
        keep_previous_snapshot_generation(self.snapshot.as_ref(), &snap);
        save_snapshot_atomic(&snap, &config::snapshot_path())?;
        self.operation_rollback_snapshot = Some(snap.clone());
        self.snapshot = Some(snap);
        self.tray_displays = live_displays;
        Ok(count)
    }

    fn capture_pre_action_state(&mut self) -> Result<(), String> {
        let live_displays = query_displays(false)?;
        let live_snap = capture_active_snapshot()?;
        self.saved_windows = capture_windows(&live_displays);
        self.operation_rollback_snapshot = Some(live_snap.clone());
        if should_replace_durable_snapshot(self.snapshot.as_ref(), &live_snap) {
            keep_previous_snapshot_generation(self.snapshot.as_ref(), &live_snap);
            save_snapshot_atomic(&live_snap, &config::snapshot_path())?;
            self.snapshot = Some(live_snap);
        }
        self.tray_displays = live_displays;
        Ok(())
    }

    pub fn handle_menu_command(&mut self, cmd_id: usize) {
        match cmd_id {
            crate::tray::MENU_OPEN_UI => {
                let url = self.mint_ui_url();
                if let Err(e) = autostart::launch_ui_window(url.as_deref(), false) {
                    logging::warn(format!("Failed launching Control Panel: {e}"));
                }
            }
            crate::tray::MENU_TOGGLE_ALL => self.trigger_toggle(TargetScope::All, None),
            crate::tray::MENU_TOGGLE_EXTERNALS => {
                self.trigger_toggle(TargetScope::ExternalsOnly, None);
            }
            crate::tray::MENU_WAKE_ALL => self.trigger_on(),
            crate::tray::MENU_FORCE_RECOVER => self.trigger_recover(true),
            crate::tray::MENU_TOGGLE_WAKE_MODE => {
                self.config.wake_mode = match self.config.wake_mode {
                    WakeMode::HotkeyOnly => WakeMode::AnyInput,
                    WakeMode::AnyInput => WakeMode::HotkeyOnly,
                };
                if let Err(e) = self.config.save() {
                    logging::warn(format!("Failed saving wake mode: {e}"));
                }
                self.update_tray_visual();
            }
            crate::tray::MENU_TOGGLE_AUTOSTART => {
                let enabled = autostart::is_enabled().ok().flatten().is_some();
                let res = if enabled {
                    autostart::disable().map(|_| ())
                } else {
                    autostart::enable().map(|_| ())
                };
                if let Err(e) = res {
                    logging::warn(format!("Failed toggling autostart from tray: {e}"));
                }
            }
            crate::tray::MENU_TOGGLE_START_MINIMIZED => {
                self.config.start_minimized_to_tray = !self.config.start_minimized_to_tray;
                if let Err(e) = self.config.save() {
                    logging::warn(format!("Failed saving start_minimized_to_tray: {e}"));
                }
                self.update_tray_visual();
            }
            crate::tray::MENU_TOGGLE_LOCK_ON_SLEEP => {
                self.config.lock_workstation_on_sleep = !self.config.lock_workstation_on_sleep;
                if let Err(e) = self.config.save() {
                    logging::warn(format!("Failed saving lock_workstation_on_sleep: {e}"));
                }
                self.update_tray_visual();
            }
            crate::tray::MENU_TOGGLE_WAKE_ON_UNLOCK => {
                self.config.wake_on_session_unlock = !self.config.wake_on_session_unlock;
                if let Err(e) = self.config.save() {
                    logging::warn(format!("Failed saving wake_on_session_unlock: {e}"));
                }
                self.update_tray_visual();
            }
            crate::tray::MENU_SNAPSHOT_NOW => {
                if let Err(e) = self.capture_healthy_state() {
                    self.notify_user(&format!("Snapshot not saved: {e}"));
                }
            }
            crate::tray::MENU_OPEN_CONFIG => {
                let path = config::config_path();
                if !path.exists() {
                    let _ = config::write_default_commented_toml(&path);
                }
                let op = to_wide_null("open");
                let file_w = to_wide_null(&path.to_string_lossy());
                unsafe {
                    ShellExecuteW(
                        self.hwnd as HWND,
                        op.as_ptr(),
                        file_w.as_ptr(),
                        null_mut(),
                        null_mut(),
                        SW_SHOWNORMAL,
                    );
                }
            }
            crate::tray::MENU_RELOAD_CONFIG => {
                self.reload_config();
            }
            crate::tray::MENU_EXIT => {
                self.shutdown();
            }
            id if id >= crate::tray::MENU_RULE_BASE => {
                let idx = id - crate::tray::MENU_RULE_BASE;
                if let Some(rule) = self.config.hotkeys.monitor_hotkeys.get(idx).cloned() {
                    if let Ok(scope) = rule.to_scope() {
                        match rule.action {
                            HotkeyRuleAction::Toggle => self.trigger_toggle(scope, None),
                            HotkeyRuleAction::Off => self.trigger_off(scope, None, None),
                        }
                    }
                }
            }
            id if id >= crate::tray::MENU_REFRESH_BASE => {
                let idx = id - crate::tray::MENU_REFRESH_BASE;
                if let Some(disp) = self.tray_displays.get(idx).cloned() {
                    self.trigger_refresh(RefreshTarget {
                        stable_key: disp.stable_key,
                        friendly_name: disp.friendly_name,
                    });
                }
            }
            id if id >= crate::tray::MENU_MONITOR_BASE => {
                let idx = id - crate::tray::MENU_MONITOR_BASE;
                if let Some(disp) = self.tray_displays.get(idx).cloned() {
                    if disp.available {
                        self.trigger_toggle(TargetScope::Monitor(disp.stable_key), None);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn reload_config(&mut self) {
        match AppConfig::load_or_create_default() {
            Ok(new_cfg) => {
                self.config = new_cfg;
                self.config_warning = None;
                self.register_all_hotkeys();
                self.update_tray_visual();
            }
            Err(e) => {
                let msg = format!(
                    "config.toml was not reloaded and the previous settings stay in effect: {e}"
                );
                logging::error(&msg);
                self.config_warning = Some(msg.clone());
                self.show_tray_balloon("Ctrl + Dark — Config Error", &msg);
            }
        }
    }

    pub fn enqueue_ui_action(&mut self, action: DeferredUiAction) {
        self.pending_ipc_actions.push(action);
        unsafe {
            PostMessageW(self.hwnd as HWND, WM_APP_IPC_ACTION, 0, 0);
        }
    }

    pub fn drain_ui_actions(&mut self) {
        let actions = std::mem::take(&mut self.pending_ipc_actions);
        for act in actions {
            match act {
                DeferredUiAction::Toggle(scope, vk) => self.trigger_toggle(scope, vk),
                DeferredUiAction::Off(scope, mode) => self.trigger_off(scope, mode, None),
                DeferredUiAction::PreviewProfile(scope) => self.trigger_preview(scope),
                DeferredUiAction::On => self.trigger_on(),
                DeferredUiAction::Recover(hard) => self.trigger_recover(hard),
                DeferredUiAction::Refresh(target) => self.trigger_refresh(target),
                DeferredUiAction::SetWakeMode(mode) => {
                    self.config.wake_mode = mode;
                    if let Err(e) = self.config.save() {
                        logging::warn(format!("Failed saving wake mode: {e}"));
                    }
                    self.update_tray_visual();
                }
                DeferredUiAction::SetTheme(theme) => {
                    self.config.theme = theme;
                    if let Err(e) = self.config.save() {
                        logging::warn(format!("Failed saving appearance theme: {e}"));
                    }
                }
                DeferredUiAction::ReloadConfig => self.reload_config(),
                DeferredUiAction::ApplyConfig {
                    config,
                    expected_config,
                    autostart,
                    expected_autostart,
                    deadline,
                    reply,
                } => {
                    if Instant::now() > deadline {
                        let _ = reply.send(Err(
                            "Configuration save expired after HTTP timeout. Refresh before saving again."
                                .into(),
                        ));
                        continue;
                    }
                    let mut current = self.config.clone();
                    current.hotkeys.monitor_hotkeys = current
                        .hotkeys
                        .monitor_hotkeys
                        .iter()
                        .map(MonitorHotkeyRule::normalized_for_ui)
                        .collect();
                    if expected_config.is_some_and(|expected| *expected != current) {
                        let _ = reply.send(Err("Settings changed since editing began. Refresh and reopen the editor before saving.".into()));
                        continue;
                    }
                    if autostart.is_some() {
                        if let Some(exp_auto) = expected_autostart {
                            let live_auto = autostart::is_enabled().ok().flatten().is_some();
                            if live_auto != exp_auto {
                                let _ = reply.send(Err("Autostart changed since editing began. Refresh and reopen the editor before saving.".into()));
                                continue;
                            }
                        }
                    }
                    let res = self.apply_config_now(*config, autostart);
                    let _ = reply.send(res);
                }
                DeferredUiAction::Shutdown => self.shutdown(),
            }
        }
    }

    pub fn apply_config_now(
        &mut self,
        new_cfg: AppConfig,
        want_autostart: Option<bool>,
    ) -> Result<DaemonStatus, String> {
        new_cfg.save()?;
        // Keep runtime and disk consistent even if the independent autostart update fails.
        self.config = new_cfg;
        self.config_warning = None;
        self.register_all_hotkeys();
        self.update_tray_visual();
        if let Some(enable) = want_autostart {
            let currently_on = autostart::is_enabled().ok().flatten().is_some();
            if enable && !currently_on {
                autostart::enable()
                    .map_err(|e| format!("Settings saved, but enabling autostart failed: {e}"))?;
            } else if !enable && currently_on {
                autostart::disable()
                    .map_err(|e| format!("Settings saved, but disabling autostart failed: {e}"))?;
            }
        }
        Ok(self.build_status_for_http())
    }

    pub fn build_status(&self) -> DaemonStatus {
        self.build_status_inner(true)
    }

    pub fn build_status_for_http(&self) -> DaemonStatus {
        self.build_status_inner(false)
    }

    fn build_status_inner(&self, mint_launch: bool) -> DaemonStatus {
        let live = query_displays(true).unwrap_or_default();
        let active_count = live.iter().filter(|d| d.active).count();
        let avail_count = live.iter().filter(|d| d.available).count();

        let custom_hotkeys = self
            .config
            .hotkeys
            .monitor_hotkeys
            .iter()
            .map(|r| {
                let hk = if r.hotkey.trim().is_empty() {
                    "tray-only"
                } else {
                    r.hotkey.trim()
                };
                format!("{hk} -> {}", r.display_label())
            })
            .collect();

        DaemonStatus {
            pid: std::process::id(),
            state: self.phase.as_str().to_string(),
            wake_mode: self.config.wake_mode,
            toggle_all_hotkey: self.config.hotkeys.toggle_all.clone(),
            toggle_externals_hotkey: self.config.hotkeys.toggle_externals.clone(),
            force_recover_hotkey: self.config.hotkeys.force_recover.clone(),
            custom_hotkeys,
            snapshot_monitors: self
                .snapshot
                .as_ref()
                .map(|s| s.monitors.len())
                .unwrap_or(0),
            snapshot_captured_unix_ms: self.snapshot.as_ref().map(|s| s.captured_at_unix_ms),
            active_monitors: active_count,
            total_available_monitors: avail_count,
            disabled_monitors: self.disabled_keys.clone(),
            hotkey_warnings: self
                .config_warning
                .iter()
                .chain(self.hotkey_warnings.iter())
                .cloned()
                .collect(),
            last_recovery_summary: self.last_recovery_summary.clone(),
            last_lock_error: self.last_lock_error.clone(),
            ui_url: if mint_launch {
                self.mint_ui_url()
            } else {
                None
            },
        }
    }

    pub fn prepare_tray_menu_data(&mut self) -> TrayMenuData {
        self.tray_displays = query_displays(true).unwrap_or_default();
        let autostart_on = autostart::is_enabled().ok().flatten().is_some();
        let is_selective = self.phase == DaemonPhase::SelectiveOff;
        let custom_rules = self
            .config
            .hotkeys
            .monitor_hotkeys
            .iter()
            .map(|r| {
                let active = is_selective
                    && r.to_scope()
                        .map(|s| is_scope_satisfied_in_selective_off(&self.tray_displays, &s))
                        .unwrap_or(false);
                (r.display_label(), r.hotkey.clone(), active)
            })
            .collect();
        TrayMenuData {
            hwnd_raw: self.hwnd,
            displays: self.tray_displays.clone(),
            wake_mode: self.config.wake_mode,
            autostart_on,
            start_minimized_to_tray: self.config.start_minimized_to_tray,
            lock_workstation_on_sleep: self.config.lock_workstation_on_sleep,
            wake_on_session_unlock: self.config.wake_on_session_unlock,
            toggle_all_hk: self.config.hotkeys.toggle_all.clone(),
            toggle_ext_hk: self.config.hotkeys.toggle_externals.clone(),
            recover_hk: self.config.hotkeys.force_recover.clone(),
            custom_rules,
        }
    }

    pub fn show_tray_balloon(&mut self, title: &str, body: &str) {
        if let Some(tray) = &mut self.tray {
            tray.show_balloon(title, body);
        }
    }

    pub fn reattach_tray(&mut self) {
        self.tray.take();
        self.tray = Some(TrayManager::new(self.hwnd, "Ctrl + Dark — Active"));
        self.update_tray_visual();
    }

    pub fn refresh_tray_theme(&mut self) {
        if let Some(tray) = &mut self.tray {
            tray.refresh_theme_icon();
        }
    }

    pub fn shutdown(&mut self) {
        self.shutting_down = true;
        self.disarm_input_guard();
        self.unregister_all_hotkeys();
        unsafe {
            KillTimer(self.hwnd as HWND, TIMER_HPD_SETTLE);
        }
        if self.power_notify != 0 {
            unsafe {
                UnregisterPowerSettingNotification(self.power_notify);
            }
            self.power_notify = 0;
        }
        if self.wts_registered {
            unsafe {
                WTSUnRegisterSessionNotification(self.hwnd as HWND);
            }
            self.wts_registered = false;
        }
        // Close worker channel so an active hard bounce/restore finishes cleanly before exit.
        self.worker_tx.take();
        self.tray.take();
        unsafe {
            PostQuitMessage(0);
        }
    }

    fn arm_input_guard(&mut self) {
        self.disarm_input_guard();
        let hk_pairs: Vec<(i32, ParsedHotkey)> = self
            .registered_hotkeys
            .iter()
            .map(|(id, hk, _, _, _)| (*id, hk.clone()))
            .collect();
        match InputGuardHandle::start(
            self.hwnd,
            hk_pairs,
            self.config.recovery.blackout_curtain_when_locked,
        ) {
            Ok(h) => self.input_guard = Some(h),
            Err(e) => logging::warn(format!("Could not arm InputGuard: {e}")),
        }
    }

    fn disarm_input_guard(&mut self) {
        if let Some(guard) = self.input_guard.take() {
            guard.stop();
        }
    }

    fn update_tray_visual(&mut self) {
        let visual = match self.phase {
            DaemonPhase::ActiveOn => TrayVisualState::Active,
            _ => TrayVisualState::OffOrRecovering,
        };
        let tip = match self.phase {
            DaemonPhase::ActiveOn => {
                format!("Ctrl + Dark — Active ({})", self.config.wake_mode.as_str())
            }
            DaemonPhase::LockedOff => "Ctrl + Dark — Locked Off (Hotkey / Esc x3)".to_string(),
            DaemonPhase::SleepingNormal => "Ctrl + Dark — Sleeping".to_string(),
            DaemonPhase::SelectiveOff => "Ctrl + Dark — Selective Off".to_string(),
            DaemonPhase::Recovering => "Ctrl + Dark — Recovering...".to_string(),
            DaemonPhase::RecoveryFailed => {
                "Ctrl + Dark — Recovery failed; try Force Recover".to_string()
            }
        };
        if let Some(tray) = &mut self.tray {
            tray.add_or_update(visual, &tip);
        }
    }
}

/// Processes IPC requests safely, deferring UI/Win32-thread mutations onto the daemon HWND loop.
pub fn handle_ipc_request(ctrl_arc: &Arc<Mutex<Controller>>, req: IpcRequest) -> IpcResponse {
    match req {
        IpcRequest::Status => {
            let ctrl = ctrl_arc.lock().expect("controller lock");
            IpcResponse::Ok {
                message: "Daemon running".to_string(),
                status: Some(Box::new(ctrl.build_status())),
                monitors: None,
            }
        }
        IpcRequest::ListMonitors => match query_displays(true) {
            Ok(monitors) => IpcResponse::Ok {
                message: format!("{} monitor(s) enumerated", monitors.len()),
                status: None,
                monitors: Some(monitors),
            },
            Err(e) => IpcResponse::Error { message: e },
        },
        IpcRequest::SnapshotNow => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            match ctrl.capture_healthy_state() {
                Ok(n) => IpcResponse::Ok {
                    message: format!("Captured topology snapshot for {n} active display(s)"),
                    status: Some(Box::new(ctrl.build_status())),
                    monitors: None,
                },
                Err(e) => IpcResponse::Error { message: e },
            }
        }
        IpcRequest::Toggle { scope } => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::Toggle(scope, None));
            IpcResponse::Ok {
                message: "Toggle queued".to_string(),
                status: None,
                monitors: None,
            }
        }
        IpcRequest::Off { scope, wake_mode } => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::Off(scope, wake_mode));
            IpcResponse::Ok {
                message: "Monitor off queued".to_string(),
                status: None,
                monitors: None,
            }
        }
        IpcRequest::On => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::On);
            IpcResponse::Ok {
                message: "Monitor wake & recovery queued".to_string(),
                status: None,
                monitors: None,
            }
        }
        IpcRequest::Recover { hard } => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::Recover(hard));
            IpcResponse::Ok {
                message: if hard {
                    "Hard bounce recovery queued".to_string()
                } else {
                    "Standard recovery queued".to_string()
                },
                status: None,
                monitors: None,
            }
        }
        IpcRequest::Refresh { selector } => match queue_refresh(ctrl_arc, &selector) {
            Ok(message) => IpcResponse::Ok {
                message,
                status: None,
                monitors: None,
            },
            Err(message) => IpcResponse::Error { message },
        },
        IpcRequest::SetWakeMode { mode } => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::SetWakeMode(mode));
            IpcResponse::Ok {
                message: format!("Wake mode set to {}", mode.as_str()),
                status: None,
                monitors: None,
            }
        }
        IpcRequest::ReloadConfig => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::ReloadConfig);
            IpcResponse::Ok {
                message: "Configuration reload queued".to_string(),
                status: None,
                monitors: None,
            }
        }
        IpcRequest::Shutdown => {
            let mut ctrl = ctrl_arc.lock().expect("controller lock");
            ctrl.enqueue_ui_action(DeferredUiAction::Shutdown);
            IpcResponse::Ok {
                message: "Daemon shutting down".to_string(),
                status: None,
                monitors: None,
            }
        }
    }
}

/// Validates a refresh request and queues it for the daemon window thread.
pub fn queue_refresh(ctrl_arc: &Arc<Mutex<Controller>>, selector: &str) -> Result<String, String> {
    let live = query_displays(true)?;
    let mut ctrl = ctrl_arc.lock().expect("controller lock");
    if let Some(reason) = refresh_block_reason(&ctrl.phase) {
        return Err(reason.into());
    }
    let target = find_refresh_target(&live, ctrl.snapshot.as_ref(), selector)?;
    let message = format!("Refreshing {}", target.friendly_name);
    ctrl.enqueue_ui_action(DeferredUiAction::Refresh(target));
    Ok(message)
}

fn refresh_block_reason(phase: &DaemonPhase) -> Option<&'static str> {
    match phase {
        DaemonPhase::LockedOff | DaemonPhase::SleepingNormal => {
            Some("All displays are sleeping. Use Wake All first.")
        }
        DaemonPhase::Recovering => {
            Some("Display recovery is currently in progress; wait a moment and try again.")
        }
        DaemonPhase::ActiveOn | DaemonPhase::SelectiveOff | DaemonPhase::RecoveryFailed => None,
    }
}

/// Displays that were already off stay off by intent; only ones that are now on drop out.
fn disabled_keys_after_refresh(disabled: &[String], live: &[DisplayInfo]) -> Vec<String> {
    let mut keys = reconcile_disabled_keys(disabled, live);
    for d in live.iter().filter(|d| d.available && !d.active) {
        if !keys.iter().any(|k| k.eq_ignore_ascii_case(&d.stable_key)) {
            keys.push(d.stable_key.clone());
        }
    }
    keys
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SelectiveOffPlan {
    SleepAll,
    ApplyFilteredKeep(Vec<String>),
    DeactivateActive(Vec<String>),
    UnmatchedKeep(Vec<String>),
    NoOp,
}

fn should_apply_completion(completed_op_id: u64, active_op_id: u64) -> bool {
    completed_op_id == active_op_id
}

fn should_replace_durable_snapshot(
    prev_durable: Option<&TopologySnapshot>,
    live_snap: &TopologySnapshot,
) -> bool {
    match prev_durable {
        None => true,
        Some(prev) => {
            live_snap.monitors.len() >= prev.monitors.len()
                && !has_dropped_to_fallback_resolution(prev, live_snap)
        }
    }
}

/// True when a saved display now runs at a fallback resolution, possibly under a generic
/// identity. Saving that automatically would make the fault the layout every wake restores.
fn has_dropped_to_fallback_resolution(prev: &TopologySnapshot, live: &TopologySnapshot) -> bool {
    let find = |snap: &TopologySnapshot, key: &str| {
        snap.monitors
            .iter()
            .position(|m| m.stable_key.eq_ignore_ascii_case(key))
    };
    live.monitors
        .iter()
        .filter(|m| is_fallback_resolution(m.width, m.height))
        .any(|m| match find(prev, &m.stable_key) {
            Some(i) => !is_fallback_resolution(prev.monitors[i].width, prev.monitors[i].height),
            None => prev
                .monitors
                .iter()
                .any(|p| find(live, &p.stable_key).is_none()),
        })
}

/// Picks the snapshot a wake should restore. The durable (dock) layout wins whenever it
/// knows every connected display; otherwise the baseline captured just before the last
/// operation is used if it does, so a display missing from the dock layout is not left off.
fn pick_recovery_snapshot<'a>(
    durable: Option<&'a TopologySnapshot>,
    operation: Option<&'a TopologySnapshot>,
    available_keys: &[String],
) -> Option<&'a TopologySnapshot> {
    let covers = |snap: &TopologySnapshot| {
        available_keys.iter().all(|key| {
            snap.monitors
                .iter()
                .any(|m| m.stable_key.eq_ignore_ascii_case(key))
        })
    };
    match (durable, operation) {
        (Some(d), Some(op)) if !covers(d) && covers(op) => Some(op),
        (Some(d), _) => Some(d),
        (None, op) => op,
    }
}

/// Keeps one earlier generation of the saved layout whenever the layout itself changes.
fn keep_previous_snapshot_generation(prev: Option<&TopologySnapshot>, next: &TopologySnapshot) {
    if prev.is_some_and(|p| p.monitors != next.monitors) {
        let path = config::snapshot_path();
        if path.exists() {
            if let Err(e) = std::fs::copy(&path, config::previous_snapshot_path()) {
                logging::warn(format!("Could not keep the previous snapshot: {e}"));
            }
        }
    }
}

fn persist_durable_snapshot(prev: Option<&TopologySnapshot>, next: &TopologySnapshot) {
    keep_previous_snapshot_generation(prev, next);
    if let Err(e) = save_snapshot_atomic(next, &config::snapshot_path()) {
        logging::warn(format!("Could not save the display snapshot: {e}"));
    }
}

/// Automatic capture only runs on a visible, unlocked desktop; a powered-down console or
/// the sign-in screen can present a transient layout.
fn should_auto_capture_snapshot(session_locked: bool, console_display_state: u32) -> bool {
    !session_locked && console_display_state != 0
}

fn can_capture_snapshot(phase: &DaemonPhase, any_available_inactive: bool) -> Result<(), String> {
    match phase {
        DaemonPhase::ActiveOn => Ok(()),
        DaemonPhase::RecoveryFailed if !any_available_inactive => Ok(()),
        DaemonPhase::RecoveryFailed => Err(
            "Some connected displays are still off. Turn them on in Windows Display settings, then capture the snapshot"
                .into(),
        ),
        _ => Err(
            "Wake all displays and wait for recovery before replacing the recovery snapshot"
                .into(),
        ),
    }
}

/// A Windows lock or suspend ends hotkey-only sleep: the sign-in screen needs normal wake.
fn phase_after_session_lock(phase: &DaemonPhase) -> DaemonPhase {
    match phase {
        DaemonPhase::LockedOff => DaemonPhase::SleepingNormal,
        other => other.clone(),
    }
}

fn should_resleep_on_console_wake(phase: &DaemonPhase, session_locked: bool) -> bool {
    *phase == DaemonPhase::LockedOff && !session_locked
}

/// Resume runs recovery only when no monitor is off on purpose. In `SelectiveOff` the
/// display-change handler re-disables anything Windows switched back on, as for a hot-plug.
fn should_recover_on_resume(enabled: bool, phase: &DaemonPhase, session_locked: bool) -> bool {
    enabled
        && !matches!(phase, DaemonPhase::LockedOff | DaemonPhase::SelectiveOff)
        && !session_locked
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WouldDisableAllAction {
    /// Locked session: DPMS sleep once until unlock.
    LockedDpmsFallback,
    /// Automatic hot-plug re-enforcement: leave the last screen on.
    KeepLastScreenOn,
    /// The user asked for it: fall through to a full sleep.
    FullSleep,
}

fn would_disable_all_action(session_locked: bool, auto_reenforce: bool) -> WouldDisableAllAction {
    if session_locked {
        WouldDisableAllAction::LockedDpmsFallback
    } else if auto_reenforce {
        WouldDisableAllAction::KeepLastScreenOn
    } else {
        WouldDisableAllAction::FullSleep
    }
}

fn plan_selective_off(all_connected: &[DisplayInfo], scope: &TargetScope) -> SelectiveOffPlan {
    let off_keys = resolve_scope_keys(all_connected, scope);
    if !all_connected.is_empty() && off_keys.len() >= all_connected.len() {
        if scope.is_explicit_keep_layout() {
            return SelectiveOffPlan::UnmatchedKeep(off_keys);
        }
        return SelectiveOffPlan::SleepAll;
    }

    let keep_displays: Vec<&DisplayInfo> = all_connected
        .iter()
        .filter(|d| {
            !off_keys
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
        })
        .collect();
    if scope.is_explicit_keep_layout() && keep_displays.is_empty() && !all_connected.is_empty() {
        return SelectiveOffPlan::UnmatchedKeep(off_keys);
    }
    // A keep layout with an inactive keep display must switch that display on, whatever
    // the daemon phase; it must never fall through to sleeping every screen.
    if scope.is_explicit_keep_layout() && keep_displays.iter().any(|d| !d.active) {
        return SelectiveOffPlan::ApplyFilteredKeep(
            keep_displays.iter().map(|d| d.stable_key.clone()).collect(),
        );
    }

    let active_displays: Vec<&DisplayInfo> = all_connected.iter().filter(|d| d.active).collect();
    let active_off_keys: Vec<String> = active_displays
        .iter()
        .filter(|d| {
            off_keys
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
        })
        .map(|d| d.stable_key.clone())
        .collect();
    if active_off_keys.is_empty() {
        return SelectiveOffPlan::NoOp;
    }
    if active_off_keys.len() >= active_displays.len() {
        return SelectiveOffPlan::SleepAll;
    }

    SelectiveOffPlan::DeactivateActive(active_off_keys)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SelectiveChangeAction {
    None,
    ReDeactivate(Vec<String>),
    SyncDisabledKeys(Vec<String>),
}

fn other_topology_changed(
    prev_displays: &[DisplayInfo],
    curr_displays: &[DisplayInfo],
    disabled_keys: &[String],
) -> bool {
    let build_sig = |list: &[DisplayInfo]| {
        let mut sig: Vec<(String, bool, bool)> = list
            .iter()
            .filter_map(|d| {
                let key = d.stable_key.to_ascii_lowercase();
                let is_disabled = disabled_keys
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(&d.stable_key));
                if is_disabled {
                    // Track physical connect/disconnect transitions of disabled displays
                    // while ignoring active-state-only changes from manual Display Settings.
                    d.available.then_some((key, true, false))
                } else if d.available || d.active {
                    Some((key, d.available, d.active))
                } else {
                    None
                }
            })
            .collect();
        sig.sort();
        sig
    };
    build_sig(prev_displays) != build_sig(curr_displays)
}

fn plan_selective_display_change(
    curr_displays: &[DisplayInfo],
    disabled_keys: &[String],
    within_hpd_window: bool,
    selective_job_in_flight: bool,
    reenforce_attempts: u32,
    cooldown_elapsed: bool,
    session_locked: bool,
) -> SelectiveChangeAction {
    let reactivated: Vec<String> = curr_displays
        .iter()
        .filter(|d| {
            d.available
                && d.active
                && disabled_keys
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
        })
        .map(|d| d.stable_key.clone())
        .collect();
    let still_disabled: Vec<String> = curr_displays
        .iter()
        .filter(|d| d.available && !d.active)
        .map(|d| d.stable_key.clone())
        .collect();

    if reactivated.is_empty() {
        if !session_locked
            && still_disabled.is_empty()
            && !within_hpd_window
            && !selective_job_in_flight
        {
            return SelectiveChangeAction::SyncDisabledKeys(Vec::new());
        }
        return SelectiveChangeAction::None;
    }

    let remaining_other_active = curr_displays
        .iter()
        .filter(|d| {
            d.available
                && d.active
                && !disabled_keys
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(&d.stable_key))
        })
        .count();

    // Never turn off the last remaining active screen when an external monitor disconnects
    // in an unlocked session. While locked, keep disabled keys protected via DPMS fallback.
    if !session_locked && remaining_other_active == 0 {
        return SelectiveChangeAction::SyncDisabledKeys(still_disabled);
    }

    if within_hpd_window {
        if selective_job_in_flight {
            return SelectiveChangeAction::None;
        }
        if reenforce_attempts >= HPD_MAX_REENFORCE_ATTEMPTS {
            return if session_locked {
                SelectiveChangeAction::None
            } else {
                SelectiveChangeAction::SyncDisabledKeys(still_disabled)
            };
        }
        if !cooldown_elapsed {
            return SelectiveChangeAction::None;
        }
        return SelectiveChangeAction::ReDeactivate(reactivated);
    }

    if session_locked || selective_job_in_flight {
        return SelectiveChangeAction::None;
    }
    SelectiveChangeAction::SyncDisabledKeys(still_disabled)
}

fn monitor_edid_token(m: &crate::display::snapshot::SavedMonitorMode) -> String {
    crate::win_util::extract_edid_token(&m.stable_key).unwrap_or_else(|| {
        if m.edid_mfg != 0 || m.edid_product != 0 {
            let mfg = crate::win_util::decode_edid_manufacturer(m.edid_mfg);
            if !mfg.is_empty() {
                return format!("{mfg}{:04X}", m.edid_product);
            }
        }
        String::new()
    })
}

fn filter_snapshot_for_displays(
    snap: &TopologySnapshot,
    keep_displays: &[&DisplayInfo],
) -> TopologySnapshot {
    let mut exact_used_monitors = HashSet::new();
    let mut exact_used_displays = HashSet::new();
    let mut selected = Vec::new();

    for m in &snap.monitors {
        if let Some((disp_idx, _)) = keep_displays
            .iter()
            .enumerate()
            .find(|(_, d)| d.stable_key.eq_ignore_ascii_case(&m.stable_key))
        {
            exact_used_monitors.insert(m.stable_key.to_ascii_lowercase());
            exact_used_displays.insert(disp_idx);
            selected.push(m.clone());
        }
    }

    // Reserve all exact identities before allowing unique model fallback.
    for m in &snap.monitors {
        if exact_used_monitors.contains(&m.stable_key.to_ascii_lowercase()) {
            continue;
        }
        let token = monitor_edid_token(m);
        if token.is_empty() {
            continue;
        }
        let unmatched_saved_same = snap
            .monitors
            .iter()
            .filter(|other| {
                !exact_used_monitors.contains(&other.stable_key.to_ascii_lowercase())
                    && monitor_edid_token(other).eq_ignore_ascii_case(&token)
            })
            .count();
        if unmatched_saved_same != 1 {
            continue;
        }
        let matching_avail: Vec<usize> = keep_displays
            .iter()
            .enumerate()
            .filter(|(idx, d)| {
                !exact_used_displays.contains(idx) && d.edid_code.eq_ignore_ascii_case(&token)
            })
            .map(|(idx, _)| idx)
            .collect();
        if matching_avail.len() == 1 {
            exact_used_displays.insert(matching_avail[0]);
            selected.push(m.clone());
        }
    }

    TopologySnapshot {
        captured_at_unix_ms: snap.captured_at_unix_ms,
        monitors: selected,
    }
}

fn describe_keys(displays: &[DisplayInfo], keys: &[String]) -> String {
    keys.iter()
        .map(|k| {
            displays
                .iter()
                .find(|d| d.stable_key.eq_ignore_ascii_case(k))
                .map(|d| d.friendly_name.as_str())
                .unwrap_or(k.as_str())
                .to_string()
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn topology_diff_events(
    prev_displays: &[DisplayInfo],
    curr_displays: &[DisplayInfo],
    disabled_keys: &[String],
) -> Vec<(String, &'static str)> {
    let state_map = |list: &[DisplayInfo]| {
        let mut map = std::collections::BTreeMap::new();
        for d in list {
            let is_disabled = disabled_keys
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&d.stable_key));
            let active = if is_disabled { false } else { d.active };
            map.insert(
                d.stable_key.to_ascii_lowercase(),
                (d.friendly_name.clone(), d.available, active),
            );
        }
        map
    };
    let prev = state_map(prev_displays);
    let curr = state_map(curr_displays);
    let mut keys: Vec<String> = prev
        .keys()
        .chain(curr.keys())
        .cloned()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    keys.sort();
    let mut events = Vec::new();
    for key in keys {
        match (prev.get(&key), curr.get(&key)) {
            (Some((_, p_avail, p_act)), Some((name, c_avail, c_act))) => {
                if (*p_avail, *p_act) != (*c_avail, *c_act) {
                    let event = if !*c_avail && *p_avail {
                        "disconnected"
                    } else if *c_avail && !*p_avail {
                        "connected"
                    } else if *c_act && !*p_act {
                        "turned on"
                    } else {
                        "turned off"
                    };
                    events.push((name.clone(), event));
                }
            }
            (Some((name, p_avail, _)), None) if *p_avail => {
                events.push((name.clone(), "disconnected"));
            }
            (None, Some((name, c_avail, _))) if *c_avail => {
                events.push((name.clone(), "connected"));
            }
            _ => {}
        }
    }
    events
}

fn describe_other_topology_diff(
    prev_displays: &[DisplayInfo],
    curr_displays: &[DisplayInfo],
    disabled_keys: &[String],
) -> String {
    topology_diff_events(prev_displays, curr_displays, disabled_keys)
        .into_iter()
        .map(|(name, event)| format!("{name} {event}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_disconnect_or_off_hpd(
    prev_displays: &[DisplayInfo],
    curr_displays: &[DisplayInfo],
    disabled_keys: &[String],
) -> bool {
    let events = topology_diff_events(prev_displays, curr_displays, disabled_keys);
    !events.is_empty()
        && events
            .iter()
            .all(|(_, ev)| *ev == "disconnected" || *ev == "turned off")
}

fn reconcile_disabled_keys(
    intended_disabled: &[String],
    live_displays: &[DisplayInfo],
) -> Vec<String> {
    let mut reconciled = Vec::new();
    for key in intended_disabled {
        if reconciled
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(key))
        {
            continue;
        }
        let is_now_active = live_displays
            .iter()
            .any(|d| d.available && d.active && d.stable_key.eq_ignore_ascii_case(key));
        if !is_now_active {
            reconciled.push(key.clone());
        }
    }
    reconciled
}

fn should_wake_on_session_unlock(wake_on_unlock: bool, phase: &DaemonPhase) -> bool {
    wake_on_unlock && !matches!(phase, DaemonPhase::Recovering)
}

fn lock_workstation_after_action(trigger_vk: Option<u16>, action_desc: &str) -> bool {
    hotkey::wait_for_keys_released(trigger_vk, 800, 0);
    if unsafe { LockWorkStation() } != 0 {
        logging::info(format!("Locked workstation {action_desc}"));
        true
    } else {
        logging::warn(format!("LockWorkStation failed {action_desc}"));
        false
    }
}

fn worker_loop(
    hwnd_raw: usize,
    rx: Receiver<QueuedJob>,
    tx: Sender<CompletedJob>,
    latest_op: Arc<AtomicU64>,
) {
    while let Ok(queued) = rx.recv() {
        if queued.op_id != latest_op.load(Ordering::Acquire) {
            continue;
        }
        let result = match queued.job {
            WorkerJob::SleepAll {
                trigger_vk,
                wake_mode,
                lock_workstation,
            } => {
                hotkey::wait_for_keys_released(trigger_vk, 800, 80);
                if lock_workstation {
                    if unsafe { LockWorkStation() } != 0 {
                        logging::info("Locked workstation prior to monitor sleep");
                        // Give Winlogon time to switch to Secure Desktop before powering off displays.
                        thread::sleep(Duration::from_millis(500));
                        send_monitors_off_power(Some(hwnd_raw));
                        WorkerResult::SleepAllArmed { wake_mode }
                    } else {
                        logging::warn(
                            "LockWorkStation failed before monitor sleep; aborting blank",
                        );
                        WorkerResult::LockFailed {
                            message: "Windows rejected the workstation lock request, so monitors were kept on.".into(),
                            selective_applied: false,
                            live_displays: None,
                        }
                    }
                } else {
                    send_monitors_off_power(Some(hwnd_raw));
                    WorkerResult::SleepAllArmed { wake_mode }
                }
            }
            WorkerJob::DeactivateSelective {
                target_keys,
                target_names,
                trigger_vk,
                lock_workstation,
                session_locked,
                allow_dpms_fallback_on_error5,
                auto_reenforce,
            } => {
                let t = Instant::now();
                let t_guard = Instant::now();
                let _op_guard = DisplayOpGuard::try_acquire(2000).ok();
                let guard_ms = t_guard.elapsed().as_millis();
                if queued.op_id != latest_op.load(Ordering::Acquire) {
                    logging::info(format!(
                        "Selective off skipped after guard wait (superseded by newer operation) [guard={guard_ms}ms; targets: {target_names}]"
                    ));
                    WorkerResult::NoOp
                } else {
                    match deactivate_targets_timed(&target_keys, || {
                        queued.op_id != latest_op.load(Ordering::Acquire)
                    }) {
                        Ok(DeactivateOutcome {
                            result: DeactivateResult::Superseded,
                            timings,
                        }) => {
                            logging::info(format!(
                                "Selective off skipped before SetDisplayConfig (superseded by newer operation) [guard={guard_ms}ms, query={}ms, meta={}ms, plan={}ms; targets: {target_names}]",
                                timings.query_ms, timings.meta_ms, timings.plan_ms
                            ));
                            WorkerResult::NoOp
                        }
                        Ok(DeactivateOutcome {
                            result: DeactivateResult::WouldDisableAll,
                            ..
                        }) => match would_disable_all_action(session_locked, auto_reenforce) {
                            WouldDisableAllAction::LockedDpmsFallback => {
                                logging::info(format!(
                                    "Locked-session HPD left no other active display; putting displays into DPMS sleep once until unlock [guard={guard_ms}ms; {target_names}]"
                                ));
                                send_monitors_off_power(Some(hwnd_raw));
                                WorkerResult::SelectiveLockedDpmsFallback
                            }
                            WouldDisableAllAction::KeepLastScreenOn => {
                                logging::info(format!(
                                    "Hot-plug re-disable would turn off the last active display; leaving it on [guard={guard_ms}ms; {target_names}]"
                                ));
                                WorkerResult::SelectiveApplied {
                                    live_displays: query_displays(true).unwrap_or_default(),
                                }
                            }
                            WouldDisableAllAction::FullSleep => {
                                WorkerResult::SelectiveNeedsFullSleep
                            }
                        },
                        Ok(DeactivateOutcome {
                            result: DeactivateResult::Deactivated(n),
                            timings,
                        }) => {
                            if queued.op_id != latest_op.load(Ordering::Acquire) {
                                let ms = t.elapsed().as_millis();
                                logging::info(format!(
                                    "Selective off deactivated {n} display(s) in {ms}ms (superseded after apply; skipping post-query) [guard={guard_ms}ms, query={}ms, meta={}ms, plan={}ms, apply={}ms; targets: {target_names}]",
                                    timings.query_ms, timings.meta_ms, timings.plan_ms, timings.apply_ms
                                ));
                                WorkerResult::NoOp
                            } else {
                                let t_post = Instant::now();
                                let live_displays = query_displays(true).unwrap_or_default();
                                let post_ms = t_post.elapsed().as_millis();
                                let total_ms = t.elapsed().as_millis();
                                logging::info(format!(
                                    "Selective off deactivated {n} display(s) in {total_ms}ms [guard={guard_ms}ms, query={}ms, meta={}ms, plan={}ms, apply={}ms, post={post_ms}ms; targets: {target_names}]",
                                    timings.query_ms, timings.meta_ms, timings.plan_ms, timings.apply_ms
                                ));
                                if lock_workstation
                                    && !lock_workstation_after_action(
                                        trigger_vk,
                                        "after selective monitor off",
                                    )
                                {
                                    WorkerResult::LockFailed {
                                        message: "Monitors changed selectively, but Windows rejected locking the workstation.".into(),
                                        selective_applied: true,
                                        live_displays: Some(live_displays),
                                    }
                                } else {
                                    WorkerResult::SelectiveApplied { live_displays }
                                }
                            }
                        }
                        Ok(DeactivateOutcome {
                            result: DeactivateResult::NothingMatched,
                            ..
                        }) => WorkerResult::Failed(
                            "No active display matched the requested selection".into(),
                        ),
                        Err(e) if session_locked && e.contains("error 5") => {
                            if allow_dpms_fallback_on_error5 {
                                logging::info(format!(
                                    "Windows blocked selective CCD re-disable while session locked (error 5) [guard={guard_ms}ms]; putting displays into DPMS sleep once until unlock [{target_names}]"
                                ));
                                send_monitors_off_power(Some(hwnd_raw));
                            } else {
                                logging::info(format!(
                                    "Windows blocked selective CCD re-disable while session locked (error 5) [guard={guard_ms}ms]; deferring until session unlock so lock screen stays visible [{target_names}]"
                                ));
                            }
                            WorkerResult::SelectiveLockedDpmsFallback
                        }
                        Err(e) => WorkerResult::Failed(format!("DeactivateSelective failed: {e}")),
                    }
                }
            }
            WorkerJob::ApplyFilteredSnapshot {
                filtered_snapshot,
                expected_keep_keys,
                config,
                trigger_vk,
                lock_workstation,
            } => {
                let _op_guard = DisplayOpGuard::try_acquire(2000).ok();
                if queued.op_id != latest_op.load(Ordering::Acquire) {
                    logging::info(
                        "ApplyFilteredSnapshot skipped after guard wait (superseded by newer operation)",
                    );
                    WorkerResult::NoOp
                } else {
                    let t = Instant::now();
                    match apply_snapshot(&filtered_snapshot, false) {
                        Err(e) => {
                            WorkerResult::Failed(format!("ApplyFilteredSnapshot failed: {e}"))
                        }
                        Ok(outcome) => {
                            let mut retrained_usb = 0usize;
                            if config.recovery.retrain_usb_displays_on_wake {
                                let live = query_displays(false).unwrap_or_default();
                                let usb_gdis: Vec<String> = live
                                    .into_iter()
                                    .filter(|d| {
                                        d.role == crate::display::DisplayRole::UsbIndirect
                                            && !d.gdi_name.is_empty()
                                            && !has_live_gdi_mode(&d.gdi_name)
                                    })
                                    .map(|d| d.gdi_name)
                                    .collect();
                                if !usb_gdis.is_empty() {
                                    retrained_usb = usb_gdis.len();
                                    let _ = force_mode_recommit(&usb_gdis);
                                }
                            }
                            let live_after = query_displays(true).unwrap_or_default();
                            let active_after: Vec<&DisplayInfo> =
                                live_after.iter().filter(|d| d.active).collect();
                            let required_keys = if expected_keep_keys.is_empty() {
                                &outcome.restored_keys
                            } else {
                                &expected_keep_keys
                            };
                            let verified = required_keys.iter().all(|k| {
                                active_after
                                    .iter()
                                    .any(|d| d.stable_key.eq_ignore_ascii_case(k))
                            });
                            if !verified {
                                WorkerResult::Failed(
                                "ApplyFilteredSnapshot left one or more target displays inactive"
                                    .into(),
                            )
                            } else {
                                let ms = t.elapsed().as_millis();
                                logging::info(format!(
                                "Selective profile applied in {ms}ms [kept={}, relaxed={}, retrained_usb={retrained_usb}]",
                                outcome.restored_keys.len(),
                                outcome.used_relaxed_timings,
                            ));
                                if lock_workstation
                                    && !lock_workstation_after_action(
                                        trigger_vk,
                                        "after applying selective profile",
                                    )
                                {
                                    WorkerResult::LockFailed {
                                    message: "Layout switched, but Windows rejected locking the workstation.".into(),
                                    selective_applied: true,
                                    live_displays: Some(live_after),
                                }
                                } else {
                                    WorkerResult::SelectiveApplied {
                                        live_displays: live_after,
                                    }
                                }
                            }
                        }
                    }
                }
            }
            WorkerJob::Recover {
                level,
                config,
                snapshot,
                saved_windows,
                wake_ctx,
            } => {
                let _op_guard = DisplayOpGuard::try_acquire(2000).ok();
                let res = run_recovery(
                    level,
                    &config,
                    snapshot.as_ref(),
                    &saved_windows,
                    Some(hwnd_raw),
                    wake_ctx,
                );
                WorkerResult::RecoveryFinished(res)
            }
            WorkerJob::Refresh {
                target,
                config,
                snapshot,
                saved_windows,
                after_failed_recovery,
            } => {
                let outcome = DisplayOpGuard::try_acquire(2000).and_then(|_op_guard| {
                    run_refresh(&target, &config, snapshot.as_ref(), &saved_windows)
                });
                WorkerResult::RefreshFinished {
                    outcome,
                    after_failed_recovery,
                }
            }
        };

        let _ = tx.send(CompletedJob {
            op_id: queued.op_id,
            result,
        });
        unsafe {
            PostMessageW(hwnd_raw as HWND, WM_APP_WORKER_DONE, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::snapshot::SavedMonitorMode;
    use crate::display::DisplayRole;

    #[test]
    fn filtered_snapshot_uses_unique_edid_fallback_without_stealing_exact_matches() {
        let saved = TopologySnapshot {
            captured_at_unix_ms: 1,
            monitors: vec![
                SavedMonitorMode {
                    stable_key: "display#len61e9#old".into(),
                    friendly_name: "P27h-20".into(),
                    role: DisplayRole::External,
                    edid_mfg: 0x30AE,
                    edid_product: 0x61E9,
                    preferred_source_id: 0,
                    source_group: None,
                    position_x: 0,
                    position_y: 0,
                    width: 2560,
                    height: 1440,
                    pixel_format: 3,
                    rotation: 1,
                    scaling: 1,
                    refresh_num: 60000,
                    refresh_den: 1000,
                    scanline_ordering: 1,
                    target_video_signal: None,
                },
                SavedMonitorMode {
                    stable_key: "display#boe2775#exact".into(),
                    friendly_name: "J560T09".into(),
                    role: DisplayRole::External,
                    edid_mfg: 0x09E5,
                    edid_product: 0x2775,
                    preferred_source_id: 1,
                    source_group: None,
                    position_x: 2560,
                    position_y: 0,
                    width: 2560,
                    height: 1600,
                    pixel_format: 3,
                    rotation: 1,
                    scaling: 1,
                    refresh_num: 120000,
                    refresh_den: 1000,
                    scanline_ordering: 1,
                    target_video_signal: None,
                },
            ],
        };
        let keep = [DisplayInfo {
            friendly_name: "P27h-20".into(),
            stable_key: "display#len61e9#newport".into(),
            gdi_name: r"\\.\DISPLAY2".into(),
            adapter_path: String::new(),
            edid_code: "LEN61E9".into(),
            role: DisplayRole::External,
            active: false,
            available: true,
            is_primary: false,
            position: (0, 0),
            resolution: (0, 0),
            refresh_hz: 0.0,
            rotation: 1,
        }];
        let keep_refs: Vec<&DisplayInfo> = keep.iter().collect();
        let filtered = filter_snapshot_for_displays(&saved, &keep_refs);
        assert_eq!(filtered.monitors.len(), 1);
        assert_eq!(filtered.monitors[0].stable_key, "display#len61e9#old");
    }

    fn make_disp(key: &str, name: &str, role: DisplayRole, active: bool) -> DisplayInfo {
        DisplayInfo {
            friendly_name: name.into(),
            stable_key: key.into(),
            gdi_name: if active {
                r"\\.\DISPLAY1".into()
            } else {
                String::new()
            },
            adapter_path: String::new(),
            edid_code: crate::win_util::extract_edid_token(key).unwrap_or_default(),
            role,
            active,
            available: true,
            is_primary: false,
            position: (0, 0),
            resolution: if active { (2560, 1600) } else { (0, 0) },
            refresh_hz: if active { 60.0 } else { 0.0 },
            rotation: 1,
        }
    }

    #[test]
    fn turning_off_another_monitor_keeps_existing_off_monitors_off() {
        let displays = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, true),
            make_disp(
                "display#aus1641#3",
                "ASUS MB16AC",
                DisplayRole::UsbIndirect,
                true,
            ),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];

        assert_eq!(
            plan_selective_off(&displays, &TargetScope::Monitor("display#aus1641#3".into()),),
            SelectiveOffPlan::DeactivateActive(vec!["display#aus1641#3".into()])
        );
        assert_eq!(
            plan_selective_off(
                &displays,
                &TargetScope::Monitors(vec!["ASUS MB16AC".into(), "P27h-20".into()]),
            ),
            SelectiveOffPlan::DeactivateActive(vec![
                "display#len61e9#2".into(),
                "display#aus1641#3".into(),
            ])
        );
        assert_eq!(
            plan_selective_off(
                &displays,
                &TargetScope::Profile {
                    include: Vec::new(),
                    exclude: vec!["display#aus1641#3".into()],
                },
            ),
            SelectiveOffPlan::DeactivateActive(vec!["display#aus1641#3".into()])
        );
        assert_eq!(
            plan_selective_off(&displays, &TargetScope::Monitor("display#len8aa5#4".into()),),
            SelectiveOffPlan::NoOp
        );
    }

    #[test]
    fn turning_off_last_active_monitor_sleeps_all_instead_of_waking_others() {
        let all_externals_remaining = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        assert_eq!(
            plan_selective_off(&all_externals_remaining, &TargetScope::ExternalsOnly,),
            SelectiveOffPlan::SleepAll
        );

        let one_remaining = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, false),
            make_disp(
                "display#aus1641#3",
                "ASUS MB16AC",
                DisplayRole::UsbIndirect,
                false,
            ),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        assert_eq!(
            plan_selective_off(
                &one_remaining,
                &TargetScope::Monitor("display#boe2775#1".into()),
            ),
            SelectiveOffPlan::SleepAll
        );
    }

    #[test]
    fn explicit_keep_layout_profile_still_switches_between_profiles() {
        let displays = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, false),
            make_disp(
                "display#aus1641#3",
                "ASUS MB16AC",
                DisplayRole::UsbIndirect,
                false,
            ),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];
        assert_eq!(
            plan_selective_off(
                &displays,
                &TargetScope::Profile {
                    include: vec!["P27h-20".into(), "J560T09".into()],
                    exclude: Vec::new(),
                },
            ),
            SelectiveOffPlan::ApplyFilteredKeep(vec![
                "display#boe2775#1".into(),
                "display#len61e9#2".into(),
            ])
        );
        assert_eq!(
            plan_selective_off(
                &displays,
                &TargetScope::Except(vec!["P27h-20".into(), "J560T09".into()]),
            ),
            SelectiveOffPlan::ApplyFilteredKeep(vec![
                "display#boe2775#1".into(),
                "display#len61e9#2".into(),
            ])
        );
    }

    #[test]
    fn hpd_power_off_or_on_of_external_monitor_re_disables_internal_display() {
        let disabled = vec!["display#len8aa5#4".to_string()];

        // Case 1: Power button OFF on 27" P27h-20 while Internal Display was off;
        // Windows drops P27h-20 and reactivates Internal Display.
        let prev_off = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        let curr_off = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];
        assert!(other_topology_changed(&prev_off, &curr_off, &disabled));
        assert_eq!(
            plan_selective_display_change(&curr_off, &disabled, true, false, 0, true, false),
            SelectiveChangeAction::ReDeactivate(vec!["display#len8aa5#4".into()])
        );

        // Case 2: Power button ON on 27" P27h-20 while Internal Display was off;
        // Windows reconnects P27h-20 and loads persisted topology with Internal Display ON.
        let prev_on = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        let curr_on = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];
        assert!(other_topology_changed(&prev_on, &curr_on, &disabled));
        assert_eq!(
            plan_selective_display_change(&curr_on, &disabled, true, false, 0, true, false),
            SelectiveChangeAction::ReDeactivate(vec!["display#len8aa5#4".into()])
        );
    }

    #[test]
    fn unplugging_last_active_external_keeps_internal_display_on_for_safety() {
        let disabled = vec!["display#len8aa5#4".to_string()];
        let prev = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        let curr = vec![make_disp(
            "display#len8aa5#4",
            "Internal Display",
            DisplayRole::Internal,
            true,
        )];
        assert!(other_topology_changed(&prev, &curr, &disabled));
        assert_eq!(
            plan_selective_display_change(&curr, &disabled, true, false, 0, true, false),
            SelectiveChangeAction::SyncDisabledKeys(Vec::new())
        );
    }

    #[test]
    fn locked_session_hpd_keeps_disabled_keys_and_reenforces_even_if_all_externals_power_off() {
        let disabled = vec![
            "display#len8aa5#4".to_string(),
            "display#aus1641#3".to_string(),
        ];
        let curr_only_internal_left = vec![make_disp(
            "display#len8aa5#4",
            "Internal Display",
            DisplayRole::Internal,
            true,
        )];
        assert_eq!(
            plan_selective_display_change(
                &curr_only_internal_left,
                &disabled,
                true,
                false,
                0,
                true,
                true
            ),
            SelectiveChangeAction::ReDeactivate(vec!["display#len8aa5#4".into()])
        );
        // Never drops disabled keys when HPD retries finish or outside HPD window while locked.
        assert_eq!(
            plan_selective_display_change(
                &curr_only_internal_left,
                &disabled,
                true,
                false,
                2,
                true,
                true
            ),
            SelectiveChangeAction::None
        );
        assert_eq!(
            plan_selective_display_change(
                &curr_only_internal_left,
                &disabled,
                false,
                false,
                0,
                true,
                true
            ),
            SelectiveChangeAction::None
        );
    }

    #[test]
    fn manual_windows_reenable_without_hpd_is_respected_and_retry_cap_prevents_loops() {
        let disabled = vec!["display#len8aa5#4".to_string()];
        let curr = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];

        assert_eq!(
            plan_selective_display_change(&curr, &disabled, false, false, 0, true, false),
            SelectiveChangeAction::SyncDisabledKeys(Vec::new())
        );
        assert_eq!(
            plan_selective_display_change(&curr, &disabled, true, false, 2, true, false),
            SelectiveChangeAction::SyncDisabledKeys(Vec::new())
        );
        assert_eq!(
            plan_selective_display_change(&curr, &disabled, true, true, 0, true, false),
            SelectiveChangeAction::None
        );
    }

    #[test]
    fn other_topology_diff_describes_connect_and_disconnect() {
        let disabled = vec!["display#len8aa5#4".to_string()];
        let prev = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        let after_power_off = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];
        assert_eq!(
            describe_other_topology_diff(&prev, &after_power_off, &disabled),
            "P27h-20 disconnected"
        );
        assert_eq!(
            describe_other_topology_diff(&after_power_off, &prev, &disabled),
            "P27h-20 connected"
        );
    }

    #[test]
    fn reconcile_disabled_keys_never_claims_unrelated_powered_off_monitor() {
        let intended = vec![
            "display#len8aa5#4".to_string(),
            "display#aus1641#3".to_string(),
        ];
        let mut p27 = make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, false);
        p27.available = true; // Powered off externally, still reporting available=true.
        let mut usb = make_disp(
            "display#aus1641#3",
            "ASUS MB16AC",
            DisplayRole::UsbIndirect,
            false,
        );
        usb.available = false; // Dropped from available set while disabled.

        let live = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            p27.clone(),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
            usb,
        ];
        assert_eq!(
            reconcile_disabled_keys(&intended, &live),
            vec![
                "display#len8aa5#4".to_string(),
                "display#aus1641#3".to_string(),
            ]
        );

        let reactivated_live = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            p27,
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];
        assert_eq!(
            reconcile_disabled_keys(&intended, &reactivated_live),
            vec!["display#aus1641#3".to_string()]
        );
    }

    #[test]
    fn session_unlock_wake_decision_respects_flag_and_phase() {
        assert!(!should_wake_on_session_unlock(
            false,
            &DaemonPhase::SleepingNormal
        ));
        assert!(!should_wake_on_session_unlock(
            false,
            &DaemonPhase::ActiveOn
        ));

        assert!(should_wake_on_session_unlock(
            true,
            &DaemonPhase::SleepingNormal
        ));
        assert!(should_wake_on_session_unlock(true, &DaemonPhase::LockedOff));
        assert!(should_wake_on_session_unlock(true, &DaemonPhase::ActiveOn));
        assert!(should_wake_on_session_unlock(
            true,
            &DaemonPhase::RecoveryFailed
        ));
        assert!(should_wake_on_session_unlock(
            true,
            &DaemonPhase::SelectiveOff
        ));
        assert!(!should_wake_on_session_unlock(
            false,
            &DaemonPhase::SelectiveOff
        ));
        assert!(!should_wake_on_session_unlock(
            true,
            &DaemonPhase::Recovering
        ));
    }

    #[test]
    fn stale_worker_completion_is_ignored_after_newer_dispatch() {
        assert!(!should_apply_completion(1, 2));
        assert!(should_apply_completion(2, 2));
    }

    #[test]
    fn undocked_sleep_preserves_larger_dock_baseline() {
        let dock = TopologySnapshot {
            captured_at_unix_ms: 1,
            monitors: vec![
                SavedMonitorMode {
                    stable_key: "a".into(),
                    friendly_name: "A".into(),
                    role: DisplayRole::Internal,
                    edid_mfg: 0,
                    edid_product: 0,
                    preferred_source_id: 0,
                    source_group: None,
                    position_x: 0,
                    position_y: 0,
                    width: 1920,
                    height: 1080,
                    pixel_format: 3,
                    rotation: 1,
                    scaling: 1,
                    refresh_num: 60,
                    refresh_den: 1,
                    scanline_ordering: 1,
                    target_video_signal: None,
                },
                SavedMonitorMode {
                    stable_key: "b".into(),
                    friendly_name: "B".into(),
                    role: DisplayRole::External,
                    edid_mfg: 0,
                    edid_product: 0,
                    preferred_source_id: 0,
                    source_group: None,
                    position_x: 1920,
                    position_y: 0,
                    width: 2560,
                    height: 1440,
                    pixel_format: 3,
                    rotation: 1,
                    scaling: 1,
                    refresh_num: 60,
                    refresh_den: 1,
                    scanline_ordering: 1,
                    target_video_signal: None,
                },
            ],
        };
        let undocked = TopologySnapshot {
            captured_at_unix_ms: 2,
            monitors: vec![dock.monitors[0].clone()],
        };
        assert!(!should_replace_durable_snapshot(Some(&dock), &undocked));
        assert!(should_replace_durable_snapshot(Some(&undocked), &dock));
        assert!(should_replace_durable_snapshot(None, &undocked));
    }

    #[test]
    fn unmatched_keep_profile_never_sleeps_all_displays() {
        let connected = vec![
            make_disp("display#other#1", "Other 1", DisplayRole::External, true),
            make_disp("display#int#2", "Internal", DisplayRole::Internal, true),
        ];
        let profile = TargetScope::Profile {
            include: vec!["P27h-20".into(), "J560T09".into()],
            exclude: Vec::new(),
        };
        assert!(matches!(
            plan_selective_off(&connected, &profile),
            SelectiveOffPlan::UnmatchedKeep(_)
        ));
    }

    #[test]
    fn toggling_unsatisfied_keep_profile_routes_to_apply_filtered_keep() {
        let displays = vec![
            make_disp("display#a#1", "A", DisplayRole::External, true),
            make_disp("display#b#2", "B", DisplayRole::External, false),
            make_disp("display#c#3", "C", DisplayRole::Internal, false),
        ];
        let scope = TargetScope::Profile {
            include: vec!["A".into(), "B".into()],
            exclude: vec!["C".into()],
        };
        assert!(!is_scope_satisfied_in_selective_off(&displays, &scope));
        assert!(matches!(
            plan_selective_off(&displays, &scope),
            SelectiveOffPlan::ApplyFilteredKeep(_)
        ));
    }

    #[test]
    fn disconnecting_an_already_disabled_monitor_triggers_hpd_reenforcement() {
        let disabled = vec![
            "display#len8aa5#4".to_string(),
            "display#aus1641#3".to_string(),
        ];
        let prev = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#aus1641#3",
                "ASUS MB16AC",
                DisplayRole::UsbIndirect,
                false,
            ),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                false,
            ),
        ];
        // User physically powers off ASUS MB16AC (already in disabled_keys), causing Windows
        // to reactivate Internal Display.
        let curr = vec![
            make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true),
            make_disp(
                "display#len8aa5#4",
                "Internal Display",
                DisplayRole::Internal,
                true,
            ),
        ];
        assert!(other_topology_changed(&prev, &curr, &disabled));
        assert_eq!(
            describe_other_topology_diff(&prev, &curr, &disabled),
            "ASUS MB16AC disconnected"
        );
        assert_eq!(
            plan_selective_display_change(&curr, &disabled, true, false, 0, true, true),
            SelectiveChangeAction::ReDeactivate(vec!["display#len8aa5#4".into()])
        );
    }

    #[test]
    fn disconnect_vs_connect_hpd_controls_locked_dpms_fallback() {
        let disabled = vec![
            "display#len8aa5#4".to_string(),
            "display#aus1641#3".to_string(),
        ];
        let j560_on = make_disp("display#boe2775#1", "J560T09", DisplayRole::External, true);
        let p27_on = make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, true);
        let p27_off = make_disp("display#len61e9#2", "P27h-20", DisplayRole::External, false);
        let internal_off = make_disp(
            "display#len8aa5#4",
            "Internal Display",
            DisplayRole::Internal,
            false,
        );
        let internal_on = make_disp(
            "display#len8aa5#4",
            "Internal Display",
            DisplayRole::Internal,
            true,
        );

        // Disconnecting P27h-20 while Internal Display reactivates -> disconnect HPD (DPMS fallback allowed once on error 5).
        assert!(is_disconnect_or_off_hpd(
            &[j560_on.clone(), p27_on.clone(), internal_off.clone()],
            &[j560_on.clone(), internal_on.clone()],
            &disabled,
        ));

        // Turning P27h-20 back on / connecting it while Internal Display reactivates -> connect HPD (must keep lock screen visible on error 5).
        assert!(!is_disconnect_or_off_hpd(
            &[j560_on.clone(), p27_off, internal_off.clone()],
            &[j560_on.clone(), p27_on.clone(), internal_on.clone()],
            &disabled,
        ));
        assert!(!is_disconnect_or_off_hpd(
            &[j560_on.clone(), internal_off],
            &[j560_on, p27_on, internal_on],
            &disabled,
        ));
    }
}

#[cfg(test)]
mod safety_invariant_tests {
    use super::*;
    use crate::display::snapshot::SavedMonitorMode;
    use crate::display::DisplayRole;

    fn disp(key: &str, active: bool) -> DisplayInfo {
        DisplayInfo {
            friendly_name: key.into(),
            stable_key: key.into(),
            gdi_name: String::new(),
            adapter_path: String::new(),
            edid_code: String::new(),
            role: DisplayRole::External,
            active,
            available: true,
            is_primary: false,
            position: (0, 0),
            resolution: (0, 0),
            refresh_hz: 0.0,
            rotation: 1,
        }
    }

    fn snap(keys: &[&str]) -> TopologySnapshot {
        TopologySnapshot {
            captured_at_unix_ms: 1,
            monitors: keys
                .iter()
                .map(|key| SavedMonitorMode {
                    stable_key: (*key).into(),
                    friendly_name: (*key).into(),
                    role: DisplayRole::External,
                    edid_mfg: 0,
                    edid_product: 0,
                    preferred_source_id: 0,
                    source_group: None,
                    position_x: 0,
                    position_y: 0,
                    width: 1920,
                    height: 1080,
                    pixel_format: 3,
                    rotation: 1,
                    scaling: 1,
                    refresh_num: 60000,
                    refresh_den: 1000,
                    scanline_ordering: 1,
                    target_video_signal: None,
                })
                .collect(),
        }
    }

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|k| (*k).to_string()).collect()
    }

    #[test]
    fn recovery_prefers_the_durable_layout_when_it_knows_every_connected_display() {
        let durable = snap(&["a", "b", "c"]);
        let operation = snap(&["a", "e"]);
        let picked = |available: &[&str]| {
            pick_recovery_snapshot(Some(&durable), Some(&operation), &keys(available))
                .map(|s| s.monitors.len())
        };
        assert_eq!(picked(&["a", "b", "c"]), Some(3));
        assert_eq!(picked(&["A", "B"]), Some(3));
        // Neither snapshot knows display "z": keep the durable layout.
        assert_eq!(picked(&["a", "z"]), Some(3));
        // A failed display query yields no keys and must not change the choice.
        assert_eq!(picked(&[]), Some(3));
    }

    #[test]
    fn recovery_uses_the_pre_action_baseline_for_a_display_missing_from_the_dock_layout() {
        let durable = snap(&["a", "b", "c"]);
        let operation = snap(&["a", "e"]);
        let picked =
            pick_recovery_snapshot(Some(&durable), Some(&operation), &keys(&["a", "e"])).unwrap();
        assert_eq!(picked.monitors.len(), 2);
        assert!(pick_recovery_snapshot(None, Some(&operation), &keys(&["a"])).is_some());
        assert!(pick_recovery_snapshot(None, None, &keys(&["a"])).is_none());
    }

    #[test]
    fn session_lock_ends_hotkey_only_sleep_and_never_resleeps_the_sign_in_screen() {
        assert_eq!(
            phase_after_session_lock(&DaemonPhase::LockedOff),
            DaemonPhase::SleepingNormal
        );
        for phase in [
            DaemonPhase::ActiveOn,
            DaemonPhase::SleepingNormal,
            DaemonPhase::SelectiveOff,
            DaemonPhase::Recovering,
            DaemonPhase::RecoveryFailed,
        ] {
            assert_eq!(phase_after_session_lock(&phase), phase);
            assert!(!should_resleep_on_console_wake(&phase, false));
        }
        assert!(should_resleep_on_console_wake(
            &DaemonPhase::LockedOff,
            false
        ));
        assert!(!should_resleep_on_console_wake(
            &DaemonPhase::LockedOff,
            true
        ));
    }

    #[test]
    fn resume_recovery_respects_setting_lock_and_hotkey_only_sleep() {
        assert!(should_recover_on_resume(
            true,
            &DaemonPhase::ActiveOn,
            false
        ));
        assert!(should_recover_on_resume(
            true,
            &DaemonPhase::SleepingNormal,
            false
        ));
        assert!(!should_recover_on_resume(
            false,
            &DaemonPhase::ActiveOn,
            false
        ));
        assert!(!should_recover_on_resume(
            true,
            &DaemonPhase::ActiveOn,
            true
        ));
        assert!(!should_recover_on_resume(
            true,
            &DaemonPhase::LockedOff,
            false
        ));
        // Monitors the user turned off stay off across a resume.
        assert!(!should_recover_on_resume(
            true,
            &DaemonPhase::SelectiveOff,
            false
        ));
    }

    #[test]
    fn automatic_re_disable_never_blanks_the_last_screen() {
        assert_eq!(
            would_disable_all_action(false, true),
            WouldDisableAllAction::KeepLastScreenOn
        );
        assert_eq!(
            would_disable_all_action(false, false),
            WouldDisableAllAction::FullSleep
        );
        assert_eq!(
            would_disable_all_action(true, true),
            WouldDisableAllAction::LockedDpmsFallback
        );
        assert_eq!(
            would_disable_all_action(true, false),
            WouldDisableAllAction::LockedDpmsFallback
        );
    }

    #[test]
    fn keep_layout_with_an_inactive_keep_display_switches_it_on_instead_of_sleeping_all() {
        // "b" was switched off outside the app, so the daemon phase is still ActiveOn.
        let displays = vec![disp("a", true), disp("b", false)];
        let scope = TargetScope::Profile {
            include: vec!["b".into()],
            exclude: Vec::new(),
        };
        assert_eq!(
            plan_selective_off(&displays, &scope),
            SelectiveOffPlan::ApplyFilteredKeep(vec!["b".into()])
        );
        // A plain exclude of the only active display still means full sleep.
        assert_eq!(
            plan_selective_off(&displays, &TargetScope::Monitor("a".into())),
            SelectiveOffPlan::SleepAll
        );
    }

    #[test]
    fn snapshot_capture_is_allowed_after_failed_recovery_only_with_every_display_on() {
        assert!(can_capture_snapshot(&DaemonPhase::ActiveOn, false).is_ok());
        assert!(can_capture_snapshot(&DaemonPhase::RecoveryFailed, false).is_ok());
        assert!(can_capture_snapshot(&DaemonPhase::RecoveryFailed, true).is_err());
        for phase in [
            DaemonPhase::SelectiveOff,
            DaemonPhase::SleepingNormal,
            DaemonPhase::LockedOff,
            DaemonPhase::Recovering,
        ] {
            assert!(can_capture_snapshot(&phase, false).is_err());
        }
    }

    #[test]
    fn automatic_snapshot_capture_needs_a_visible_unlocked_desktop() {
        assert!(should_auto_capture_snapshot(false, 1));
        assert!(should_auto_capture_snapshot(false, 2));
        assert!(!should_auto_capture_snapshot(false, 0));
        assert!(!should_auto_capture_snapshot(true, 1));
    }

    #[test]
    fn automatic_capture_never_saves_a_fallback_resolution_over_a_good_one() {
        let good = snap(&["a", "b"]);
        let mut low = good.clone();
        (low.monitors[1].width, low.monitors[1].height) = (1024, 768);
        assert!(!should_replace_durable_snapshot(Some(&good), &low));
        assert!(should_replace_durable_snapshot(Some(&low), &good));
        assert!(should_replace_durable_snapshot(Some(&low), &low));

        low.monitors[1].stable_key = "generic".into();
        assert!(!should_replace_durable_snapshot(Some(&good), &low));

        let mut added = good.clone();
        added.monitors.push(low.monitors[1].clone());
        assert!(should_replace_durable_snapshot(Some(&good), &added));

        let mut smaller = good.clone();
        (smaller.monitors[1].width, smaller.monitors[1].height) = (1600, 900);
        assert!(should_replace_durable_snapshot(Some(&good), &smaller));
    }

    #[test]
    fn refresh_keeps_other_displays_off_and_waits_for_other_operations() {
        let live = vec![disp("a", true), disp("b", true), disp("c", false)];
        assert_eq!(
            disabled_keys_after_refresh(&keys(&["b", "c", "unplugged"]), &live),
            keys(&["c", "unplugged"])
        );
        assert_eq!(disabled_keys_after_refresh(&[], &live), keys(&["c"]));

        assert!(refresh_block_reason(&DaemonPhase::LockedOff).is_some());
        assert!(refresh_block_reason(&DaemonPhase::SleepingNormal).is_some());
        assert!(refresh_block_reason(&DaemonPhase::Recovering).is_some());
        assert!(refresh_block_reason(&DaemonPhase::ActiveOn).is_none());
        assert!(refresh_block_reason(&DaemonPhase::SelectiveOff).is_none());
        assert!(refresh_block_reason(&DaemonPhase::RecoveryFailed).is_none());
    }
}
