use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use windows::{
    Win32::Foundation::E_ACCESSDENIED,
    core::{Error, HRESULT},
};

use crate::{
    mf,
    notifications::Notifications,
    video::{Device, Frame, Mode},
};

#[cfg(test)]
pub(crate) mod tests;

const RETRY_DELAY: Duration = Duration::from_millis(900);
const SCAN_INTERVAL: Duration = Duration::from_secs(3);
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(3);
const FRAME_TIMEOUT: Duration = Duration::from_millis(1700);
const SHARING_VIOLATION: HRESULT = HRESULT(0x8007_0020u32 as i32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Status {
    #[default]
    Select,
    Missing,
    Opening,
    Waiting,
    Live,
    Reconnecting,
    Busy,
    Denied,
    Stopped,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub device: Device,
    pub mode: Option<Mode>,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub status: Status,
    pub devices: Vec<Device>,
    pub modes: Vec<Mode>,
    pub native: Option<Mode>,
    pub output: Option<Mode>,
    pub received: u64,
    pub dropped: u64,
    pub last_error: Option<String>,
    pub events: VecDeque<(Duration, Status, Option<String>)>,
}

#[derive(Clone, Default)]
struct Control {
    generation: u64,
    selection: Option<Selection>,
    scan: u64,
    quit: bool,
}

struct Shared {
    control: Control,
    state: Snapshot,
    frame: Option<Frame>,
    started: Instant,
    fatal: bool,
}

impl Shared {
    fn report(&mut self, status: Status, error: Option<String>) {
        let state = &mut self.state;
        if status == state.status && (error.is_none() || error == state.last_error) {
            return;
        }
        state.status = status;
        if error.is_some() {
            state.last_error.clone_from(&error);
        }
        if state.events.len() == 12 {
            state.events.pop_front();
        }
        state
            .events
            .push_back((self.started.elapsed(), status, error));
    }
}

pub struct Capture {
    shared: Arc<Mutex<Shared>>,
    spare: mf::SpareBuffer,
    wake: mpsc::SyncSender<()>,
}

impl Capture {
    pub fn new(context: egui::Context) -> std::io::Result<Self> {
        Self::spawn(context, "Media Foundation", MediaFoundationSource::start)
    }

    fn spawn<S: Source>(
        context: egui::Context,
        thread_name: &str,
        start: impl FnOnce(mpsc::SyncSender<()>) -> windows::core::Result<S> + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Mutex::new(Shared {
            control: Control::default(),
            state: Snapshot::default(),
            frame: None,
            started: Instant::now(),
            fatal: false,
        }));
        let spare = mf::SpareBuffer::default();
        let (wake, wake_receiver) = mpsc::sync_channel(1);
        let worker = Worker {
            shared: Arc::clone(&shared),
            spare: Arc::clone(&spare),
            wake_receiver,
            context,
        };
        let notify = wake.clone();
        thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || match start(notify) {
                Ok(source) => worker.run(source),
                Err(error) => {
                    let mut shared = worker.shared.lock().unwrap();
                    shared.fatal = true;
                    shared.report(Status::Failed, Some(error.to_string()));
                    drop(shared);
                    worker.context.request_repaint();
                }
            })?;
        Ok(Self {
            shared,
            spare,
            wake,
        })
    }

    pub fn select(&self, selection: Option<Selection>) -> Snapshot {
        let mut shared = self.shared.lock().unwrap();
        if shared.fatal {
            return shared.state.clone();
        }
        let status = if selection.is_some() {
            Status::Opening
        } else {
            Status::Stopped
        };
        shared.control.generation += 1;
        shared.control.selection = selection;
        let frame = shared.frame.take();
        shared.state = Snapshot {
            devices: std::mem::take(&mut shared.state.devices),
            events: std::mem::take(&mut shared.state.events),
            ..Snapshot::default()
        };
        shared.report(status, None);
        let snapshot = shared.state.clone();
        drop(shared);
        if let Some(frame) = frame {
            self.recycle(frame.rgba);
        }
        let _ = self.wake.try_send(());
        snapshot
    }

    pub fn scan(&self) {
        self.shared.lock().unwrap().control.scan += 1;
        let _ = self.wake.try_send(());
    }

    pub fn read(&self) -> (Snapshot, Option<Frame>) {
        let mut shared = self.shared.lock().unwrap();
        (shared.state.clone(), shared.frame.take())
    }

    pub fn recycle(&self, bytes: Vec<u8>) {
        recycle(&self.spare, bytes);
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.shared.lock().unwrap().control.quit = true;
        let _ = self.wake.try_send(());
    }
}

fn recycle(spare: &mf::SpareBuffer, bytes: Vec<u8>) {
    let mut spare = spare.lock().unwrap();
    if bytes.capacity() > spare.capacity() {
        *spare = bytes;
    }
}

#[derive(Default)]
struct SourceEvents {
    devices_changed: bool,
    resumed: bool,
}

trait Stream {
    fn poll(&mut self, wait: Duration) -> windows::core::Result<mf::Poll>;
    fn formats(&self) -> (Option<&Mode>, &Mode);
}

trait Source {
    type Stream: Stream;

    fn events(&self) -> SourceEvents;
    fn devices(&self) -> windows::core::Result<Vec<Device>>;
    fn open(
        &self,
        selection: &Selection,
        modes: &mut Vec<Mode>,
        spare: mf::SpareBuffer,
    ) -> windows::core::Result<Self::Stream>;
}

struct MediaFoundationSource {
    notifications: Notifications,
    _runtime: mf::Runtime,
}

impl MediaFoundationSource {
    fn start(wake: mpsc::SyncSender<()>) -> windows::core::Result<Self> {
        let runtime = mf::Runtime::start()?;
        Ok(Self {
            notifications: Notifications::register(wake),
            _runtime: runtime,
        })
    }
}

impl Source for MediaFoundationSource {
    type Stream = mf::Session;

    fn events(&self) -> SourceEvents {
        SourceEvents {
            devices_changed: self.notifications.devices_changed(),
            resumed: self.notifications.resumed(),
        }
    }

    fn devices(&self) -> windows::core::Result<Vec<Device>> {
        mf::devices()
    }

    fn open(
        &self,
        selection: &Selection,
        modes: &mut Vec<Mode>,
        spare: mf::SpareBuffer,
    ) -> windows::core::Result<Self::Stream> {
        mf::Session::open(&selection.device.id, selection.mode.as_ref(), modes, spare)
    }
}

impl Stream for mf::Session {
    fn poll(&mut self, wait: Duration) -> windows::core::Result<mf::Poll> {
        Self::poll(self, wait)
    }

    fn formats(&self) -> (Option<&Mode>, &Mode) {
        (self.native.as_ref(), &self.output)
    }
}

struct Worker {
    shared: Arc<Mutex<Shared>>,
    spare: mf::SpareBuffer,
    wake_receiver: mpsc::Receiver<()>,
    context: egui::Context,
}

impl Worker {
    fn run<S: Source>(self, source: S) {
        let mut generation = 0;
        let mut scans = 0;
        let mut next_attempt = Instant::now();
        let mut session: Option<S::Stream> = None;
        let mut opened_at = Instant::now();
        let mut last_frame = None;
        let mut has_received_frame = false;

        loop {
            let control = self.shared.lock().unwrap().control.clone();
            if control.quit {
                return;
            }
            if control.generation != generation {
                generation = control.generation;
                session = None;
                last_frame = None;
                has_received_frame = false;
                next_attempt = Instant::now();
            }
            let events = source.events();
            let waiting = if has_received_frame {
                Status::Reconnecting
            } else {
                Status::Waiting
            };
            if events.resumed {
                if session.take().is_some() {
                    self.report(generation, waiting, None);
                }
                next_attempt = Instant::now();
            }
            if control.scan != scans || events.devices_changed {
                scans = control.scan;
                if session.is_some() {
                    if let (Some(selection), Ok(devices)) = (
                        &control.selection,
                        self.refresh_devices(&source, generation),
                    ) && !contains_device(&devices, &selection.device.id)
                    {
                        session = None;
                        self.report(generation, Status::Missing, None);
                        next_attempt = Instant::now() + RETRY_DELAY;
                    }
                } else {
                    next_attempt = Instant::now();
                }
            }

            let Some(selection) = control.selection else {
                if Instant::now() >= next_attempt {
                    if let Ok(devices) = self.refresh_devices(&source, generation) {
                        let status = if generation != 0 {
                            Status::Stopped
                        } else if devices.is_empty() {
                            Status::Missing
                        } else {
                            Status::Select
                        };
                        self.report(generation, status, None);
                    }
                    next_attempt = Instant::now() + SCAN_INTERVAL;
                }
                let _ = self
                    .wake_receiver
                    .recv_timeout(next_attempt.saturating_duration_since(Instant::now()));
                continue;
            };

            if let Some(active) = session.as_mut() {
                match active.poll(Duration::from_millis(35)) {
                    Ok(mf::Poll::Frame(frame)) => {
                        last_frame = Some(frame.received_at);
                        has_received_frame = true;
                        self.publish(generation, frame);
                        continue;
                    }
                    Ok(mf::Poll::FormatChanged) => {
                        self.set_formats(generation, active, waiting, None);
                    }
                    Ok(mf::Poll::Idle) => {}
                    Err(error) => {
                        session = None;
                        self.report_error(generation, error, waiting);
                        next_attempt = Instant::now() + RETRY_DELAY;
                        continue;
                    }
                }

                let (since, timeout) = last_frame
                    .map_or((opened_at, FIRST_FRAME_TIMEOUT), |last| {
                        (last, FRAME_TIMEOUT)
                    });
                if since.elapsed() > timeout {
                    session = None;
                    self.report(generation, waiting, None);
                    next_attempt = Instant::now() + RETRY_DELAY;
                }
                continue;
            }

            if Instant::now() < next_attempt {
                let _ = self
                    .wake_receiver
                    .recv_timeout(next_attempt.saturating_duration_since(Instant::now()));
                continue;
            }
            let devices = self.refresh_devices(&source, generation);
            next_attempt = Instant::now() + RETRY_DELAY;
            let Ok(devices) = devices else {
                continue;
            };
            if !self.is_current(generation) {
                continue;
            }
            if !contains_device(&devices, &selection.device.id) {
                self.report(generation, Status::Missing, None);
                continue;
            }
            let mut modes = Vec::new();
            let open = source.open(&selection, &mut modes, Arc::clone(&self.spare));
            if !self.is_current(generation) {
                continue;
            }
            match open {
                Ok(active) => {
                    self.set_formats(generation, &active, waiting, Some(modes));
                    opened_at = Instant::now();
                    last_frame = None;
                    session = Some(active);
                }
                Err(error) => {
                    if !modes.is_empty() {
                        self.update(generation, |shared| shared.state.modes = modes);
                    }
                    let fallback = if has_received_frame {
                        waiting
                    } else {
                        Status::Failed
                    };
                    self.report_error(generation, error, fallback);
                    next_attempt = Instant::now() + RETRY_DELAY;
                }
            }
        }
    }

    fn refresh_devices(
        &self,
        source: &impl Source,
        generation: u64,
    ) -> windows::core::Result<Vec<Device>> {
        match source.devices() {
            Ok(devices) => {
                let mut shared = self.shared.lock().unwrap();
                if shared.state.devices != devices {
                    shared.state.devices = devices.clone();
                    drop(shared);
                    self.context.request_repaint();
                }
                Ok(devices)
            }
            Err(error) => {
                self.report_error(generation, error.clone(), Status::Failed);
                Err(error)
            }
        }
    }

    fn is_current(&self, generation: u64) -> bool {
        let control = &self.shared.lock().unwrap().control;
        !control.quit && control.generation == generation
    }

    fn set_formats(
        &self,
        generation: u64,
        stream: &impl Stream,
        status: Status,
        modes: Option<Vec<Mode>>,
    ) {
        let (native, output) = stream.formats();
        self.update(generation, |shared| {
            shared.state.native = native.cloned();
            shared.state.output = Some(output.clone());
            if let Some(modes) = modes {
                shared.state.modes = modes;
            }
            shared.report(status, None);
        });
    }

    fn publish(&self, generation: u64, frame: Frame) {
        let mut shared = self.shared.lock().unwrap();
        if shared.control.quit || shared.control.generation != generation {
            recycle(&self.spare, frame.rgba);
            return;
        }
        shared.state.received += 1;
        if let Some(discarded) = shared.frame.replace(frame) {
            shared.state.dropped += 1;
            recycle(&self.spare, discarded.rgba);
        }
        shared.report(Status::Live, None);
        drop(shared);
        self.context.request_repaint();
    }

    fn report_error(&self, generation: u64, error: Error, fallback: Status) {
        let status = match error.code() {
            E_ACCESSDENIED => Status::Denied,
            SHARING_VIOLATION => Status::Busy,
            _ => fallback,
        };
        self.report(generation, status, Some(error.to_string()));
    }

    fn report(&self, generation: u64, status: Status, error: Option<String>) {
        self.update(generation, |shared| shared.report(status, error));
    }

    fn update(&self, generation: u64, apply: impl FnOnce(&mut Shared)) {
        let mut shared = self.shared.lock().unwrap();
        if shared.control.quit || shared.control.generation != generation {
            return;
        }
        apply(&mut shared);
        drop(shared);
        self.context.request_repaint();
    }
}

fn contains_device(devices: &[Device], id: &str) -> bool {
    devices
        .iter()
        .any(|device| device.id.eq_ignore_ascii_case(id))
}
