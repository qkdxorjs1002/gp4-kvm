use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
};

use windows::Win32::{
    Devices::DeviceAndDriverInstallation::{
        CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
        CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
        CM_NOTIFY_FILTER_0, CM_NOTIFY_FILTER_0_0, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        CM_Register_Notification, CM_Unregister_Notification, CR_SUCCESS, HCMNOTIFICATION,
    },
    Foundation::{ERROR_SUCCESS, HANDLE},
    Media::KernelStreaming::{KSCATEGORY_CAPTURE, KSCATEGORY_VIDEO_CAMERA},
    System::Power::{
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerRegisterSuspendResumeNotification,
        PowerUnregisterSuspendResumeNotification,
    },
    UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC},
};

struct CallbackState {
    devices_changed: AtomicBool,
    resumed: AtomicBool,
    wake: SyncSender<()>,
}

pub struct Notifications {
    state: Option<Box<CallbackState>>,
    device_subscriptions: Vec<HCMNOTIFICATION>,
    power_subscription: Option<HPOWERNOTIFY>,
    power_parameters: Option<Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>>,
}

impl Notifications {
    pub fn register(wake: SyncSender<()>) -> Self {
        let state = Box::new(CallbackState {
            devices_changed: AtomicBool::new(false),
            resumed: AtomicBool::new(false),
            wake,
        });
        let context = (&*state as *const CallbackState).cast::<c_void>();
        let mut device_subscriptions = Vec::new();
        for class in [KSCATEGORY_VIDEO_CAMERA, KSCATEGORY_CAPTURE] {
            let filter = CM_NOTIFY_FILTER {
                cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
                FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
                u: CM_NOTIFY_FILTER_0 {
                    DeviceInterface: CM_NOTIFY_FILTER_0_0 { ClassGuid: class },
                },
                ..Default::default()
            };
            let mut handle = HCMNOTIFICATION::default();
            if unsafe {
                CM_Register_Notification(&filter, Some(context), Some(device_callback), &mut handle)
            } == CR_SUCCESS
            {
                device_subscriptions.push(handle);
            }
        }
        let mut power_parameters = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(power_callback),
            Context: context.cast_mut(),
        });
        let mut handle = std::ptr::null_mut();
        let power_result = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&mut *power_parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast()),
                &mut handle,
            )
        };
        Self {
            state: Some(state),
            device_subscriptions,
            power_subscription: (power_result == ERROR_SUCCESS)
                .then_some(HPOWERNOTIFY(handle as isize)),
            power_parameters: Some(power_parameters),
        }
    }

    pub fn devices_changed(&self) -> bool {
        self.state
            .as_ref()
            .unwrap()
            .devices_changed
            .swap(false, Ordering::AcqRel)
    }

    pub fn resumed(&self) -> bool {
        self.state
            .as_ref()
            .unwrap()
            .resumed
            .swap(false, Ordering::AcqRel)
    }
}

impl Drop for Notifications {
    fn drop(&mut self) {
        let mut detached = true;
        for handle in self.device_subscriptions.drain(..) {
            detached &= unsafe { CM_Unregister_Notification(handle) } == CR_SUCCESS;
        }
        if let Some(handle) = self.power_subscription.take() {
            let power_detached =
                unsafe { PowerUnregisterSuspendResumeNotification(handle) } == ERROR_SUCCESS;
            if !power_detached && let Some(parameters) = self.power_parameters.take() {
                let _ = Box::leak(parameters);
            }
            detached &= power_detached;
        }
        if !detached && let Some(state) = self.state.take() {
            // A failed unregistration may still allow a callback until process exit.
            let _ = Box::leak(state);
        }
    }
}

unsafe extern "system" fn device_callback(
    _: HCMNOTIFICATION,
    context: *const c_void,
    action: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    if matches!(
        action,
        CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL | CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL
    ) {
        let state = unsafe { &*context.cast::<CallbackState>() };
        state.devices_changed.store(true, Ordering::Release);
        let _ = state.wake.try_send(());
    }
    0
}

unsafe extern "system" fn power_callback(
    context: *const c_void,
    event: u32,
    _: *const c_void,
) -> u32 {
    if event == PBT_APMRESUMEAUTOMATIC {
        let state = unsafe { &*context.cast::<CallbackState>() };
        state.resumed.store(true, Ordering::Release);
        let _ = state.wake.try_send(());
    }
    0
}
