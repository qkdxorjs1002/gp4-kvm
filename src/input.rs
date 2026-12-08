use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use eframe::egui;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_Device_ID_List_SizeW,
    CM_Get_Device_ID_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows_core::w;

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum LocalInput {
    #[default]
    Unknown,
    Detected {
        keyboard: bool,
        mouse: bool,
    },
}

pub(crate) struct Monitor {
    changes: Receiver<LocalInput>,
    // Dropping the app disconnects this channel and wakes the worker.
    _stop: Sender<()>,
}

impl Monitor {
    pub(crate) fn spawn(context: egui::Context) -> Option<Self> {
        let (updates, changes) = mpsc::channel();
        let (stop, shutdown) = mpsc::channel();
        thread::Builder::new()
            .name("Pocket 4 local input monitor".into())
            .spawn(move || {
                let mut previous = LocalInput::Unknown;
                loop {
                    let current = local_input();
                    if current != previous {
                        if updates.send(current).is_err() {
                            break;
                        }
                        previous = current;
                        context.request_repaint();
                    }
                    if shutdown.recv_timeout(POLL_INTERVAL) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            changes,
            _stop: stop,
        })
    }

    pub(crate) fn latest(&self) -> Option<LocalInput> {
        self.changes.try_iter().last()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Devices {
    keyboard: bool,
    mouse: bool,
}

impl Devices {
    fn both(self) -> bool {
        self.keyboard && self.mouse
    }
}

fn local_input() -> LocalInput {
    let Some(present) = read_devices(CM_GETIDLIST_FILTER_PRESENT) else {
        return LocalInput::Unknown;
    };
    // Include detached devnodes when deciding if this system has the verified input pair.
    let registered = if present.both() {
        present
    } else {
        read_devices(0).unwrap_or_default()
    };
    input_status(present, registered)
}

fn input_status(present: Devices, registered: Devices) -> LocalInput {
    if !present.both() && !registered.both() {
        return LocalInput::Unknown;
    }
    LocalInput::Detected {
        keyboard: present.keyboard,
        mouse: present.mouse,
    }
}

fn read_devices(filter: u32) -> Option<Devices> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | filter;
    // Windows writes the required UTF-16 length, then the list of NUL-separated instance IDs.
    // The list can grow between the two calls when the module changes its input route.
    for _ in 0..3 {
        let mut length = 0;
        if unsafe { CM_Get_Device_ID_List_SizeW(&mut length, w!("HID"), flags) } != CR_SUCCESS {
            return None;
        }
        let mut ids = vec![0; length as usize];
        match unsafe { CM_Get_Device_ID_ListW(w!("HID"), &mut ids, flags) } {
            CR_SUCCESS => return Some(verified_devices(&ids)),
            CR_BUFFER_SMALL => continue,
            _ => return None,
        }
    }
    None
}

fn verified_devices(ids: &[u16]) -> Devices {
    let mut devices = Devices::default();
    for id in ids.split(|unit| *unit == 0).take_while(|id| !id.is_empty()) {
        let id = String::from_utf16_lossy(id);
        let mut fields = id.split('\\');
        if !fields
            .next()
            .is_some_and(|bus| bus.eq_ignore_ascii_case("HID"))
        {
            continue;
        }
        let Some(hardware_id) = fields.next() else {
            continue;
        };
        // These two interfaces disappeared together and returned on the Pocket 4 hardware.
        devices.keyboard |= hardware_id.eq_ignore_ascii_case("VID_258A&PID_000C&MI_00");
        devices.mouse |= hardware_id.eq_ignore_ascii_case("VID_258A&PID_000C&MI_01&COL01");
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_the_verified_keyboard_and_mouse_interfaces() {
        let ids: Vec<u16> = concat!(
            "HID\\VID_258A&PID_000C&MI_01&Col03\\other-collection\0",
            "HID\\VID_258A&PID_000D&MI_00\\unrelated-keyboard\0",
            "ROOT\\VID_258A&PID_000C&MI_00\\not-hid\0\0",
        )
        .encode_utf16()
        .collect();
        assert_eq!(verified_devices(&ids), Devices::default());

        let ids: Vec<u16> = concat!(
            "hid\\vid_258a&pid_000c&mi_00\\keyboard\0",
            "HID\\VID_258A&PID_000C&MI_01&Col01\\mouse\0\0",
        )
        .encode_utf16()
        .collect();
        assert!(verified_devices(&ids).both());
    }

    #[test]
    fn distinguishes_connected_partial_detached_and_unknown_input() {
        let both = Devices {
            keyboard: true,
            mouse: true,
        };
        for keyboard in [true, false] {
            for mouse in [true, false] {
                assert_eq!(
                    input_status(Devices { keyboard, mouse }, both),
                    LocalInput::Detected { keyboard, mouse },
                );
            }
        }
        let absent = Devices::default();
        assert_eq!(input_status(absent, absent), LocalInput::Unknown);
        assert_eq!(
            input_status(
                Devices {
                    keyboard: false,
                    mouse: true
                },
                absent
            ),
            LocalInput::Unknown,
        );
    }
}
