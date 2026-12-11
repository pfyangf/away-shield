//! Battery + network status for the lock screen / sink overlays.
//!
//! Platform collection lives behind `cfg(windows)`. Mapping from raw Win32-style
//! flags into the JSON contract is platform-independent so Linux CI can unit-test
//! the "unknown vs missing" rules without a Windows host.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Runtime};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::collect_raw;

/// How often to refresh while the shield is locked.
pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryStatus {
    pub present: bool,
    pub percent: Option<u8>,
    pub charging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkStatus {
    /// `null` = connectivity unknown; `true`/`false` = NLM (or equivalent) result.
    pub connected: Option<bool>,
    /// Whether a WLAN interface is currently associated.
    pub wifi: bool,
    /// WLAN signal quality 0–100, or `null` when unreadable / access denied.
    pub signal: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemStatus {
    pub battery: Option<BatteryStatus>,
    pub network: NetworkStatus,
}

impl SystemStatus {
    /// Non-Windows / fully unreadable baseline (never invents 0% or "disconnected").
    pub fn unknown() -> Self {
        Self {
            battery: None,
            network: NetworkStatus {
                connected: None,
                wifi: false,
                signal: None,
            },
        }
    }
}

/// Raw battery snapshot used by [`map_battery`]. Values mirror Win32
/// `SYSTEM_POWER_STATUS` fields so tests can feed them without linking Win32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawBattery {
    pub battery_flag: u8,
    pub life_percent: u8,
}

/// Raw network snapshot used by [`map_network`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawNetwork {
    /// `None` = connectivity API failed / unavailable.
    pub connectivity: Option<i32>,
    /// `None` = WLAN stack unavailable; `Some(false)` = no associated interface.
    pub wifi_connected: Option<bool>,
    /// `None` = signal unreadable (incl. access denied / no location grant).
    pub signal: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawSystemStatus {
    /// `None` = battery API failed / not implemented.
    pub battery: Option<RawBattery>,
    pub network: RawNetwork,
}

/// BatteryFlag bit: no system battery.
pub const BATTERY_FLAG_NO_BATTERY: u8 = 128;
/// BatteryFlag bit: charging.
pub const BATTERY_FLAG_CHARGING: u8 = 8;
/// BatteryFlag / BatteryLifePercent sentinel: unknown.
pub const BATTERY_UNKNOWN: u8 = 255;

/// Map Win32-style battery flags. Failures and unknowns become `None` (hide icon),
/// never 0% invented from a bad read. No-battery is an explicit `present: false`.
pub fn map_battery(raw: Option<RawBattery>) -> Option<BatteryStatus> {
    let Some(raw) = raw else {
        return None;
    };
    // Desktops commonly report flag 128 together with percent 255, so check
    // "no battery" before treating an unknown percent as unreadable.
    if raw.battery_flag != BATTERY_UNKNOWN && raw.battery_flag & BATTERY_FLAG_NO_BATTERY != 0 {
        return Some(BatteryStatus {
            present: false,
            percent: None,
            charging: false,
        });
    }
    if raw.battery_flag == BATTERY_UNKNOWN || raw.life_percent == BATTERY_UNKNOWN {
        return None;
    }
    Some(BatteryStatus {
        present: true,
        percent: Some(raw.life_percent.min(100)),
        charging: raw.battery_flag & BATTERY_FLAG_CHARGING != 0,
    })
}

/// Map connectivity + WLAN. Connectivity failure → `connected: null` (not offline).
/// Signal access-denied / missing → `signal: null` while keeping `connected` honest.
pub fn map_network(raw: RawNetwork) -> NetworkStatus {
    let connected = raw.connectivity.map(|c| c != 0);
    let wifi = raw.wifi_connected.unwrap_or(false);
    let signal = raw.signal.map(|s| s.min(100));
    NetworkStatus {
        connected,
        wifi,
        signal,
    }
}

pub fn map_system_status(raw: RawSystemStatus) -> SystemStatus {
    SystemStatus {
        battery: map_battery(raw.battery),
        network: map_network(raw.network),
    }
}

/// Collect the current system status for this platform.
pub fn get_system_status() -> SystemStatus {
    #[cfg(windows)]
    {
        map_system_status(collect_raw())
    }
    #[cfg(not(windows))]
    {
        SystemStatus::unknown()
    }
}

/// Background poller that emits `system-status-changed` while locked.
pub struct SystemStatusPoller {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Default for SystemStatusPoller {
    fn default() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        }
    }
}

impl SystemStatusPoller {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start (or restart) polling. Emits once immediately, then every [`POLL_INTERVAL`].
    pub fn start<R: Runtime + 'static>(&mut self, app: &AppHandle<R>) {
        self.stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Arc::clone(&stop);
        let app = app.clone();
        self.handle = Some(
            std::thread::Builder::new()
                .name("away-shield-sysstatus".into())
                .spawn(move || {
                    loop {
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        let status = get_system_status();
                        let _ = app.emit("system-status-changed", status);
                        // Sleep in small slices so unlock can stop promptly.
                        let mut waited = Duration::ZERO;
                        while waited < POLL_INTERVAL {
                            if stop.load(Ordering::SeqCst) {
                                return;
                            }
                            let slice = Duration::from_millis(200);
                            std::thread::sleep(slice);
                            waited += slice;
                        }
                    }
                })
                .expect("spawn system-status poller"),
        );
    }

    /// Stop polling (idempotent). Called on unlock.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SystemStatusPoller {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_no_battery_flag() {
        let b = map_battery(Some(RawBattery {
            battery_flag: BATTERY_FLAG_NO_BATTERY,
            life_percent: 0,
        }));
        assert_eq!(
            b,
            Some(BatteryStatus {
                present: false,
                percent: None,
                charging: false,
            })
        );
    }

    #[test]
    fn battery_no_battery_with_unknown_percent() {
        let b = map_battery(Some(RawBattery {
            battery_flag: BATTERY_FLAG_NO_BATTERY,
            life_percent: BATTERY_UNKNOWN,
        }));
        assert_eq!(
            b,
            Some(BatteryStatus {
                present: false,
                percent: None,
                charging: false,
            })
        );
    }

    #[test]
    fn battery_unknown_flag_hides() {
        assert_eq!(
            map_battery(Some(RawBattery {
                battery_flag: BATTERY_UNKNOWN,
                life_percent: 50,
            })),
            None
        );
    }

    #[test]
    fn battery_unknown_percent_hides() {
        assert_eq!(
            map_battery(Some(RawBattery {
                battery_flag: 0,
                life_percent: BATTERY_UNKNOWN,
            })),
            None
        );
    }

    #[test]
    fn battery_api_failure_hides() {
        assert_eq!(map_battery(None), None);
    }

    #[test]
    fn battery_charging_with_percent() {
        let b = map_battery(Some(RawBattery {
            battery_flag: BATTERY_FLAG_CHARGING,
            life_percent: 64,
        }))
        .unwrap();
        assert!(b.present);
        assert_eq!(b.percent, Some(64));
        assert!(b.charging);
    }

    #[test]
    fn battery_normal_not_charging() {
        let b = map_battery(Some(RawBattery {
            battery_flag: 0,
            life_percent: 82,
        }))
        .unwrap();
        assert!(b.present);
        assert_eq!(b.percent, Some(82));
        assert!(!b.charging);
    }

    #[test]
    fn battery_percent_clamped() {
        let b = map_battery(Some(RawBattery {
            battery_flag: 1,
            life_percent: 150,
        }))
        .unwrap();
        assert_eq!(b.percent, Some(100));
    }

    #[test]
    fn network_disconnected() {
        let n = map_network(RawNetwork {
            connectivity: Some(0),
            wifi_connected: Some(false),
            signal: None,
        });
        assert_eq!(n.connected, Some(false));
        assert!(!n.wifi);
        assert_eq!(n.signal, None);
    }

    #[test]
    fn network_online_with_wifi_signal() {
        let n = map_network(RawNetwork {
            connectivity: Some(64), // IPV4_INTERNET
            wifi_connected: Some(true),
            signal: Some(55),
        });
        assert_eq!(n.connected, Some(true));
        assert!(n.wifi);
        assert_eq!(n.signal, Some(55));
    }

    #[test]
    fn network_online_signal_unknown_keeps_connected() {
        // Access denied / no location: signal null, must NOT become disconnected.
        let n = map_network(RawNetwork {
            connectivity: Some(32),
            wifi_connected: Some(true),
            signal: None,
        });
        assert_eq!(n.connected, Some(true));
        assert!(n.wifi);
        assert_eq!(n.signal, None);
    }

    #[test]
    fn network_connectivity_unknown() {
        let n = map_network(RawNetwork {
            connectivity: None,
            wifi_connected: None,
            signal: None,
        });
        assert_eq!(n.connected, None);
        assert!(!n.wifi);
        assert_eq!(n.signal, None);
    }

    #[test]
    fn unknown_baseline_never_fakes_offline_or_empty_battery() {
        let s = SystemStatus::unknown();
        assert!(s.battery.is_none());
        assert_eq!(s.network.connected, None);
        assert!(!s.network.wifi);
        assert_eq!(s.network.signal, None);
    }

    #[test]
    fn system_status_json_shape() {
        let s = map_system_status(RawSystemStatus {
            battery: Some(RawBattery {
                battery_flag: BATTERY_FLAG_CHARGING,
                life_percent: 64,
            }),
            network: RawNetwork {
                connectivity: Some(64),
                wifi_connected: Some(true),
                signal: Some(40),
            },
        });
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["battery"]["present"], true);
        assert_eq!(json["battery"]["percent"], 64);
        assert_eq!(json["battery"]["charging"], true);
        assert_eq!(json["network"]["connected"], true);
        assert_eq!(json["network"]["wifi"], true);
        assert_eq!(json["network"]["signal"], 40);
    }
}
