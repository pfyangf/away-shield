//! Windows collectors for battery (GetSystemPowerStatus), connectivity
//! (INetworkListManager), and WLAN signal (WlanQueryInterface).
//!
//! Wi-Fi current-connection queries can return ERROR_ACCESS_DENIED when location
//! permission is missing; we treat that as signal-unknown and never prompt.

use super::{RawBattery, RawNetwork, RawSystemStatus};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    wlan_intf_opcode_current_connection, wlan_interface_state_connected, WlanCloseHandle,
    WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NetworkListManager, NLM_CONNECTIVITY,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub fn collect_raw() -> RawSystemStatus {
    let wifi = read_wifi();
    RawSystemStatus {
        battery: read_battery(),
        network: RawNetwork {
            connectivity: read_connectivity(),
            wifi_connected: wifi.connected,
            signal: wifi.signal,
        },
    }
}

fn read_battery() -> Option<RawBattery> {
    let mut status = SYSTEM_POWER_STATUS {
        ACLineStatus: 0,
        BatteryFlag: 0,
        BatteryLifePercent: 0,
        SystemStatusFlag: 0,
        BatteryLifeTime: 0,
        BatteryFullLifeTime: 0,
    };
    unsafe {
        GetSystemPowerStatus(&mut status).ok()?;
    }
    Some(RawBattery {
        battery_flag: status.BatteryFlag,
        life_percent: status.BatteryLifePercent,
    })
}

fn read_connectivity() -> Option<i32> {
    // Initialize COM on this thread when needed. S_FALSE (already init) is ok.
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let should_uninit = hr.is_ok() && hr.0 == 0; // S_OK only — not S_FALSE
    let result = (|| -> Option<i32> {
        let manager: INetworkListManager =
            unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL) }.ok()?;
        let connectivity: NLM_CONNECTIVITY = unsafe { manager.GetConnectivity() }.ok()?;
        Some(connectivity.0)
    })();
    if should_uninit {
        unsafe { CoUninitialize() };
    }
    result
}

struct WifiRead {
    connected: Option<bool>,
    signal: Option<u8>,
}

fn read_wifi() -> WifiRead {
    let mut negotiated = 0u32;
    let mut handle = HANDLE::default();
    let open = unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut handle) };
    if open != ERROR_SUCCESS.0 {
        return WifiRead {
            connected: None,
            signal: None,
        };
    }

    let result = read_wifi_with_handle(handle);
    unsafe {
        let _ = WlanCloseHandle(handle, None);
    }
    result
}

fn read_wifi_with_handle(handle: HANDLE) -> WifiRead {
    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    let enum_rc = unsafe { WlanEnumInterfaces(handle, None, &mut list_ptr) };
    if enum_rc != ERROR_SUCCESS.0 || list_ptr.is_null() {
        return WifiRead {
            connected: None,
            signal: None,
        };
    }

    let outcome = unsafe { inspect_interfaces(handle, &*list_ptr) };
    unsafe { WlanFreeMemory(list_ptr as *const _) };
    outcome
}

unsafe fn inspect_interfaces(handle: HANDLE, list: &WLAN_INTERFACE_INFO_LIST) -> WifiRead {
    let count = list.dwNumberOfItems as usize;
    if count == 0 {
        return WifiRead {
            connected: Some(false),
            signal: None,
        };
    }

    // InterfaceInfo is a flexible array allocated by WlanEnumInterfaces.
    let first = list.InterfaceInfo.as_ptr();
    let mut any_associated = false;
    let mut best_signal: Option<u8> = None;

    for i in 0..count {
        let info: WLAN_INTERFACE_INFO = std::ptr::read(first.add(i));
        if info.isState != wlan_interface_state_connected {
            continue;
        }
        any_associated = true;

        let mut data_size = 0u32;
        let mut data: *mut std::ffi::c_void = std::ptr::null_mut();
        let rc = WlanQueryInterface(
            handle,
            &info.InterfaceGuid,
            wlan_intf_opcode_current_connection,
            None,
            &mut data_size,
            &mut data,
            None,
        );
        if rc == ERROR_ACCESS_DENIED.0 {
            // Do not prompt for location; leave signal unknown.
            continue;
        }
        if rc != ERROR_SUCCESS.0 || data.is_null() {
            continue;
        }
        let attrs = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
        if attrs.isState == wlan_interface_state_connected {
            let quality = attrs.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8;
            best_signal = Some(match best_signal {
                Some(prev) => prev.max(quality),
                None => quality,
            });
        }
        WlanFreeMemory(data);
    }

    WifiRead {
        connected: Some(any_associated),
        signal: best_signal,
    }
}
