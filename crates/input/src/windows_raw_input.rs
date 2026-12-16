//! Windows-only coexistence fix for toolkits that register keyboard Raw Input.
//!
//! Winit 0.30 registers both mouse and keyboard Raw Input when its event loop
//! is created. While a window of the registering process is foreground, that
//! keyboard registration keeps `WH_KEYBOARD_LL` from firing, so raw-input's
//! keyboard hook receives nothing. Removing the keyboard registration restores
//! hook delivery; raw-input's own mouse registration is separate and is set up
//! when the core starts after the toolkit's event loop exists.

use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};

const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;

/// Removes this process's keyboard Raw Input registration (`RIDEV_REMOVE`).
///
/// Harmless when no keyboard registration is present.
pub(crate) fn release_keyboard_raw_input() -> Result<(), String> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: HID_USAGE_GENERIC_KEYBOARD,
        dwFlags: RIDEV_REMOVE,
        hwndTarget: std::ptr::null_mut(),
    };
    let ok = unsafe {
        RegisterRawInputDevices(&device, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32)
    };
    if ok == 0 {
        return Err(format!(
            "RegisterRawInputDevices(RIDEV_REMOVE, keyboard) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_keyboard_raw_input_is_idempotent() {
        // No keyboard registration in the test process: removing it must be
        // reported as success, and a second call must behave the same.
        assert!(release_keyboard_raw_input().is_ok());
        assert!(release_keyboard_raw_input().is_ok());
    }
}
