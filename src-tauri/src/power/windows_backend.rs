//! Windows implementation of [`PowerBackend`]. Only compiled on `cfg(windows)`.
//!
//! All Win32 calls run on one dedicated worker thread (execution-state assertions
//! are thread-affine). See the [module docs](super) for the API list and limits.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired,
    PowerSetRequest, SetThreadExecutionState, EXECUTION_STATE,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, SendInput, INPUT, INPUT_0, LASTINPUTINFO, MOUSEEVENTF_MOVE, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETSCREENSAVEACTIVE, SPI_SETSCREENSAVEACTIVE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use super::{
    execution_state_flags, idle_nudge_plan, IdleNudgePlan, PowerBackend, ES_CONTINUOUS,
    IDLE_NUDGE_DELTAS, REFRESH_INTERVAL,
};

/// `POWER_REQUEST_CONTEXT_VERSION` (lives in `Win32_System_SystemServices`; value is 0).
const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;

type Ack = Sender<()>;

enum Command {
    Apply {
        keep_awake: bool,
        display_on: bool,
        ack: Ack,
    },
    Clear(Ack),
    Shutdown,
}

/// Real Win32 power backend. Spawns a worker thread on first `apply`.
#[derive(Default)]
pub struct WindowsPowerBackend {
    tx: Option<Sender<Command>>,
    worker: Option<JoinHandle<()>>,
}

impl WindowsPowerBackend {
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_worker(&mut self) -> &Sender<Command> {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel();
            let worker = std::thread::Builder::new()
                .name("away-shield-power".into())
                .spawn(move || worker_loop(rx))
                .expect("spawn power worker thread");
            self.tx = Some(tx);
            self.worker = Some(worker);
        }
        self.tx.as_ref().expect("worker sender")
    }

    fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Command::Shutdown);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn send_and_wait(tx: &Sender<Command>, make: impl FnOnce(Ack) -> Command) -> anyhow::Result<()> {
    let (ack_tx, ack_rx) = mpsc::channel();
    tx.send(make(ack_tx))
        .map_err(|_| anyhow::anyhow!("power worker thread is not running"))?;
    ack_rx
        .recv()
        .map_err(|_| anyhow::anyhow!("power worker thread stopped before acknowledging"))
}

impl PowerBackend for WindowsPowerBackend {
    fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()> {
        if !keep_awake {
            return self.clear();
        }
        let tx = self.ensure_worker().clone();
        send_and_wait(&tx, |ack| Command::Apply {
            keep_awake,
            display_on,
            ack,
        })
    }

    fn clear(&mut self) -> anyhow::Result<()> {
        match self.tx.clone() {
            Some(tx) => send_and_wait(&tx, Command::Clear),
            None => Ok(()),
        }
    }
}

impl Drop for WindowsPowerBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// State owned by the worker thread.
#[derive(Default)]
struct WorkerState {
    active: Option<(bool, bool)>,
    power_request: Option<PowerRequest>,
    /// `Some(previous)` if we disabled the screensaver and must restore it.
    screensaver_restore: Option<bool>,
}

fn worker_loop(rx: Receiver<Command>) {
    let mut state = WorkerState::default();
    loop {
        let received = if state.active.is_some() {
            rx.recv_timeout(REFRESH_INTERVAL)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match received {
            Ok(Command::Apply {
                keep_awake,
                display_on,
                ack,
            }) => {
                state.apply(keep_awake, display_on);
                let _ = ack.send(());
            }
            Ok(Command::Clear(ack)) => {
                state.clear();
                let _ = ack.send(());
            }
            Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                state.clear();
                break;
            }
            Err(RecvTimeoutError::Timeout) => state.refresh(),
        }
    }
}

impl WorkerState {
    fn apply(&mut self, keep_awake: bool, display_on: bool) {
        self.active = Some((keep_awake, display_on));
        set_execution_state(execution_state_flags(keep_awake, display_on));

        // Process-wide power request backstop.
        if self.power_request.is_none() {
            self.power_request = PowerRequest::create();
        }
        if let Some(req) = self.power_request.as_mut() {
            req.set(display_on);
        }

        // Screensaver-lock mitigation: disable only if it was enabled.
        if self.screensaver_restore.is_none() {
            if let Some(true) = screensaver_active() {
                if set_screensaver_active(false) {
                    self.screensaver_restore = Some(true);
                }
            }
        }
    }

    fn refresh(&mut self) {
        let Some((keep_awake, display_on)) = self.active else {
            return;
        };
        set_execution_state(execution_state_flags(keep_awake, display_on));
        // Best-effort idle-lock mitigation: nudge while keep-awake is active,
        // independent of display-on (see `idle_nudge_plan`).
        if idle_nudge_plan(keep_awake, display_on, idle_for()) == IdleNudgePlan::Nudge {
            nudge_last_input();
        }
    }

    fn clear(&mut self) {
        if self.active.is_none()
            && self.power_request.is_none()
            && self.screensaver_restore.is_none()
        {
            return;
        }
        self.active = None;
        set_execution_state(ES_CONTINUOUS);
        if let Some(req) = self.power_request.take() {
            drop(req); // clears requests and closes the handle
        }
        if let Some(previous) = self.screensaver_restore.take() {
            set_screensaver_active(previous);
        }
    }
}

fn set_execution_state(flags: u32) {
    // Returns 0 on failure; best-effort, nothing actionable here.
    let _previous = unsafe { SetThreadExecutionState(EXECUTION_STATE(flags)) };
}

/// Power requests are reference-counted by the kernel: every `PowerSetRequest`
/// must be balanced by exactly one `PowerClearRequest`. The `*_set` flags make
/// `set` idempotent so repeated applies do not stack counts.
struct PowerRequest {
    handle: HANDLE,
    system_set: bool,
    display_set: bool,
}

impl PowerRequest {
    fn create() -> Option<Self> {
        let mut reason: Vec<u16> = "Away Shield: shield active, keeping system awake\0"
            .encode_utf16()
            .collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        let handle = unsafe { PowerCreateRequest(&context) }.ok()?;
        if handle.is_invalid() {
            return None;
        }
        Some(Self {
            handle,
            system_set: false,
            display_set: false,
        })
    }

    fn set(&mut self, display_on: bool) {
        unsafe {
            if !self.system_set && PowerSetRequest(self.handle, PowerRequestSystemRequired).is_ok()
            {
                self.system_set = true;
            }
            if display_on && !self.display_set {
                if PowerSetRequest(self.handle, PowerRequestDisplayRequired).is_ok() {
                    self.display_set = true;
                }
            } else if !display_on && self.display_set {
                let _ = PowerClearRequest(self.handle, PowerRequestDisplayRequired);
                self.display_set = false;
            }
        }
    }
}

impl Drop for PowerRequest {
    fn drop(&mut self) {
        unsafe {
            if self.system_set {
                let _ = PowerClearRequest(self.handle, PowerRequestSystemRequired);
            }
            if self.display_set {
                let _ = PowerClearRequest(self.handle, PowerRequestDisplayRequired);
            }
            let _ = CloseHandle(self.handle);
        }
    }
}

fn screensaver_active() -> Option<bool> {
    let mut active = windows::core::BOOL(0);
    unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENSAVEACTIVE,
            0,
            Some(&mut active as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    Some(active.as_bool())
}

fn set_screensaver_active(enabled: bool) -> bool {
    // uiParam carries TRUE/FALSE; no SPIF_UPDATEINIFILE → session-only change.
    unsafe {
        SystemParametersInfoW(
            SPI_SETSCREENSAVEACTIVE,
            u32::from(enabled),
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
}

fn idle_for() -> Option<Duration> {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return None;
    }
    let now = unsafe { GetTickCount() };
    Some(Duration::from_millis(u64::from(
        now.wrapping_sub(info.dwTime),
    )))
}

/// Inject [`IDLE_NUDGE_DELTAS`] (relative `+1` px, then `-1` px) as one `SendInput`
/// batch, best-effort attempt to reset the last-input tick without net pointer motion.
fn nudge_last_input() {
    let inputs = IDLE_NUDGE_DELTAS.map(|(dx, dy)| INPUT {
        r#type: windows::Win32::UI::Input::KeyboardAndMouse::INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                dwFlags: MOUSEEVENTF_MOVE,
                ..Default::default()
            },
        },
    });
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}
