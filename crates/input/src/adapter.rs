//! Mock input adapter for phase-2 product/UI development (spec §3.1 `input`).
//!
//! The [`MockInputAdapter`] stands in for real platform adapters while the
//! product state machine and UI are built. It simulates latency with
//! configurable delays and lets the caller mark selected devices as failing on
//! `start`. Recovery always succeeds at this layer: recovery *failures* are
//! injected by the app controller (Task 4).

use inputdoze_core::device::DeviceKind;
use inputdoze_core::device::DeviceStatus;
use inputdoze_core::input_adapter::InputAdapter;
use inputdoze_core::input_adapter::InputAdapterError;
use inputdoze_core::state_machine::DeviceResult;
use std::time::Duration;

/// A deterministic mock adapter that simulates per-device start latency and
/// start failures without touching any real input device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockInputAdapter {
    /// Devices that report [`DeviceStatus::Failed`] on `start`; all other
    /// devices report [`DeviceStatus::Active`].
    pub fail_devices: Vec<DeviceKind>,
    /// Simulated one-shot latency for each `start` call.
    pub start_delay: Duration,
    /// Simulated one-shot latency for each `stop` call.
    pub stop_delay: Duration,
}

impl Default for MockInputAdapter {
    fn default() -> Self {
        Self {
            fail_devices: Vec::new(),
            start_delay: Duration::from_millis(150),
            stop_delay: Duration::from_millis(150),
        }
    }
}

impl InputAdapter for MockInputAdapter {
    fn start(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
        std::thread::sleep(self.start_delay);
        Ok(devices
            .iter()
            .map(|device| DeviceResult {
                device: *device,
                status: if self.fail_devices.contains(device) {
                    DeviceStatus::Failed
                } else {
                    DeviceStatus::Active
                },
            })
            .collect())
    }

    fn stop(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
        std::thread::sleep(self.stop_delay);
        Ok(devices
            .iter()
            .map(|device| DeviceResult {
                device: *device,
                status: DeviceStatus::Restored,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inputdoze_core::device::DeviceStatus;

    /// A mock with zero latencies so tests stay fast; all devices succeed.
    fn instant_mock() -> MockInputAdapter {
        MockInputAdapter {
            start_delay: Duration::ZERO,
            stop_delay: Duration::ZERO,
            ..Default::default()
        }
    }

    // (a) All-success start returns every requested device as `Active`.
    #[test]
    fn start_with_no_failures_activates_all_devices() {
        let devices = [
            DeviceKind::Keyboard,
            DeviceKind::Mouse,
            DeviceKind::Touchpad,
            DeviceKind::Touchscreen,
        ];
        let results = instant_mock().start(&devices).unwrap();

        assert_eq!(results.len(), devices.len());
        for (device, result) in devices.iter().zip(&results) {
            assert_eq!(result.device, *device);
            assert_eq!(result.status, DeviceStatus::Active);
        }
    }

    // (b) `stop` always restores every requested device.
    #[test]
    fn stop_restores_all_devices() {
        let devices = [DeviceKind::Keyboard, DeviceKind::Mouse];
        let results = instant_mock().stop(&devices).unwrap();

        assert_eq!(results.len(), devices.len());
        for result in &results {
            assert_eq!(result.status, DeviceStatus::Restored);
        }
    }

    // (c) A device listed in `fail_devices` reports `Failed` on start;
    //     every other device still reports `Active`.
    #[test]
    fn start_with_fail_devices_marks_only_those_failed() {
        let mut mock = instant_mock();
        mock.fail_devices = vec![DeviceKind::Keyboard];
        let devices = [
            DeviceKind::Keyboard,
            DeviceKind::Mouse,
            DeviceKind::Touchpad,
        ];
        let results = mock.start(&devices).unwrap();

        assert_eq!(results.len(), devices.len());
        let keyboard = results
            .iter()
            .find(|r| r.device == DeviceKind::Keyboard)
            .unwrap();
        assert_eq!(keyboard.status, DeviceStatus::Failed);
        let mouse = results
            .iter()
            .find(|r| r.device == DeviceKind::Mouse)
            .unwrap();
        assert_eq!(mouse.status, DeviceStatus::Active);
        let touchpad = results
            .iter()
            .find(|r| r.device == DeviceKind::Touchpad)
            .unwrap();
        assert_eq!(touchpad.status, DeviceStatus::Active);
    }
}
