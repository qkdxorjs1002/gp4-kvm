use super::*;

impl Capture {
    pub(crate) fn scan_requests(&self) -> u64 {
        self.shared.lock().unwrap().control.scan
    }
}

pub(crate) struct Fixture {
    events: Arc<Mutex<SourceEvents>>,
    devices: Arc<Mutex<Vec<Device>>>,
    opened: mpsc::Receiver<Opened>,
}

pub(crate) struct Opened {
    pub id: String,
    pub input: mpsc::Sender<Input>,
    pub closed: mpsc::Receiver<()>,
}

pub(crate) enum Input {
    Frame(Frame),
    Format([u32; 2]),
    Error(HRESULT),
    HoldFrame {
        entered: mpsc::Sender<()>,
        frame: mpsc::Receiver<Frame>,
    },
}

struct TestSource {
    events: Arc<Mutex<SourceEvents>>,
    devices: Arc<Mutex<Vec<Device>>>,
    opened: mpsc::Sender<Opened>,
}

struct TestStream {
    input: mpsc::Receiver<Input>,
    closed: mpsc::Sender<()>,
    mode: Mode,
}

fn mode(size: [u32; 2]) -> Mode {
    Mode {
        size,
        rate: [60, 1],
        format: "RGB32".into(),
    }
}

impl Source for TestSource {
    type Stream = TestStream;

    fn events(&self) -> SourceEvents {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    fn devices(&self) -> windows::core::Result<Vec<Device>> {
        Ok(self.devices.lock().unwrap().clone())
    }

    fn open(
        &self,
        selection: &Selection,
        modes: &mut Vec<Mode>,
        _: mf::SpareBuffer,
    ) -> windows::core::Result<Self::Stream> {
        modes.extend([mode([67, 35]), mode([89, 57])]);
        let mode = selection.mode.clone().unwrap_or_else(|| modes[0].clone());
        let (input_sender, input) = mpsc::channel();
        let (closed, closed_receiver) = mpsc::channel();
        let _ = self.opened.send(Opened {
            id: selection.device.id.clone(),
            input: input_sender,
            closed: closed_receiver,
        });
        Ok(TestStream {
            input,
            closed,
            mode,
        })
    }
}

impl Stream for TestStream {
    fn poll(&mut self, wait: Duration) -> windows::core::Result<mf::Poll> {
        let result = match self.input.recv_timeout(wait) {
            Ok(Input::Frame(frame)) => mf::Poll::Frame(frame),
            Ok(Input::Format(size)) => {
                self.mode = mode(size);
                mf::Poll::FormatChanged
            }
            Ok(Input::Error(code)) => return Err(Error::from_hresult(code)),
            Ok(Input::HoldFrame { entered, frame }) => {
                let _ = entered.send(());
                frame
                    .recv_timeout(Duration::from_secs(5))
                    .map_or(mf::Poll::Idle, mf::Poll::Frame)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                thread::sleep(wait);
                mf::Poll::Idle
            }
            Err(mpsc::RecvTimeoutError::Timeout) => mf::Poll::Idle,
        };
        Ok(result)
    }

    fn formats(&self) -> (Option<&Mode>, &Mode) {
        (Some(&self.mode), &self.mode)
    }
}

impl Drop for TestStream {
    fn drop(&mut self) {
        let _ = self.closed.send(());
    }
}

impl Fixture {
    pub fn new(context: egui::Context) -> (Capture, Self) {
        let events = Arc::new(Mutex::new(SourceEvents::default()));
        let devices = Arc::new(Mutex::new(vec![device("alpha"), device("beta")]));
        let (sender, opened) = mpsc::channel();
        let source = TestSource {
            events: Arc::clone(&events),
            devices: Arc::clone(&devices),
            opened: sender,
        };
        let capture = Capture::spawn(context, "Test capture source", |_| Ok(source)).unwrap();
        (
            capture,
            Self {
                events,
                devices,
                opened,
            },
        )
    }

    pub fn next_open(&self) -> Opened {
        self.opened
            .recv_timeout(Duration::from_secs(8))
            .expect("capture did not reopen")
    }

    fn devices_changed(&self, capture: &Capture, devices: Vec<Device>) {
        *self.devices.lock().unwrap() = devices;
        self.events.lock().unwrap().devices_changed = true;
        let _ = capture.wake.try_send(());
    }

    fn resume(&self, capture: &Capture) {
        self.events.lock().unwrap().resumed = true;
        let _ = capture.wake.try_send(());
    }
}

pub(crate) fn device(id: &str) -> Device {
    Device {
        id: id.into(),
        name: format!("Test video {id}"),
    }
}

fn choose(capture: &Capture, id: &str) {
    capture.select(Some(Selection {
        device: device(id),
        mode: None,
    }));
}

pub(crate) fn frame(size: [u32; 2], timestamp_100ns: i64, rgba: [u8; 4]) -> Frame {
    Frame {
        size,
        pixel_aspect: 1.0,
        timestamp_100ns,
        received_at: Instant::now(),
        rgba: rgba.repeat(size[0] as usize * size[1] as usize),
    }
}

pub(crate) fn wait_for<T>(description: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {description}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn status(capture: &Capture, expected: Status) -> Snapshot {
    wait_for("capture status", || {
        // Observe status without consuming the frame reserved for the preview.
        let shared = capture.shared.lock().unwrap();
        (shared.state.status == expected).then(|| shared.state.clone())
    })
}

#[test]
fn silent_restarts_keep_recovering_until_a_new_frame_arrives() {
    let (capture, source) = Fixture::new(egui::Context::default());
    choose(&capture, "alpha");
    let first = source.next_open();
    assert_eq!(status(&capture, Status::Waiting).received, 0);
    first
        .input
        .send(Input::Frame(frame([67, 35], 1, [255, 0, 0, 255])))
        .unwrap();
    assert_eq!(status(&capture, Status::Live).received, 1);
    assert_eq!(capture.read().1.unwrap().timestamp_100ns, 1);

    let second = source.next_open();
    assert_eq!(second.id, "alpha");
    assert_eq!(status(&capture, Status::Reconnecting).received, 1);
    assert!(capture.read().1.is_none());
    let third = source.next_open();
    assert_eq!(third.id, "alpha");
    assert_eq!(status(&capture, Status::Reconnecting).received, 1);
    third
        .input
        .send(Input::Frame(frame([67, 35], 2, [0, 255, 0, 255])))
        .unwrap();
    status(&capture, Status::Live);

    let (snapshot, latest) = capture.read();
    assert_eq!(snapshot.received, 2);
    assert_eq!(latest.unwrap().timestamp_100ns, 2);
    let after_first_frame = snapshot
        .events
        .iter()
        .skip_while(|(_, state, _)| *state != Status::Live);
    assert!(
        after_first_frame
            .into_iter()
            .all(|(_, state, _)| *state != Status::Waiting)
    );
}

#[test]
fn format_change_and_resume_update_the_current_stream() {
    let (capture, source) = Fixture::new(egui::Context::default());
    choose(&capture, "alpha");
    let first = source.next_open();
    first
        .input
        .send(Input::Frame(frame([67, 35], 1, [255, 0, 0, 255])))
        .unwrap();
    status(&capture, Status::Live);
    first.input.send(Input::Format([89, 57])).unwrap();

    let (snapshot, pending) = wait_for("new output format", || {
        let (snapshot, pending) = capture.read();
        (snapshot
            .output
            .as_ref()
            .is_some_and(|mode| mode.size == [89, 57]))
        .then_some((snapshot, pending))
    });
    assert_eq!(snapshot.native.as_ref().unwrap().size, [89, 57]);
    assert_eq!(snapshot.status, Status::Reconnecting);
    if let Some(pending) = pending {
        assert_eq!(pending.size, [67, 35]);
    }

    first
        .input
        .send(Input::Frame(frame([89, 57], 2, [0, 255, 0, 255])))
        .unwrap();
    status(&capture, Status::Live);
    assert_eq!(capture.read().1.unwrap().size, [89, 57]);

    source.resume(&capture);
    let reopened = source.next_open();
    assert_eq!(reopened.id, "alpha");
    first.closed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(status(&capture, Status::Reconnecting).received, 2);
    reopened
        .input
        .send(Input::Frame(frame([67, 35], 3, [0, 0, 255, 255])))
        .unwrap();
    assert_eq!(status(&capture, Status::Live).received, 3);
}

#[test]
fn switching_and_stopping_discard_in_flight_frames() {
    let (capture, source) = Fixture::new(egui::Context::default());
    choose(&capture, "alpha");
    let first = source.next_open();
    let delayed = hold_frame(&first);
    choose(&capture, "beta");
    assert!(capture.read().1.is_none());
    delayed.send(frame([67, 35], 1, [255, 0, 0, 255])).unwrap();

    let second = source.next_open();
    assert_eq!(second.id, "beta");
    first.closed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(status(&capture, Status::Waiting).received, 0);
    assert!(capture.read().1.is_none());
    assert!(
        !capture
            .read()
            .0
            .events
            .iter()
            .any(|(_, state, _)| *state == Status::Live)
    );

    let delayed = hold_frame(&second);
    assert_eq!(capture.select(None).status, Status::Stopped);
    delayed.send(frame([67, 35], 2, [0, 255, 0, 255])).unwrap();
    second.closed.recv_timeout(Duration::from_secs(2)).unwrap();
    let (snapshot, pending) = capture.read();
    assert_eq!(snapshot.status, Status::Stopped);
    assert_eq!(snapshot.received, 0);
    assert!(pending.is_none());
    assert!(matches!(
        source
            .opened
            .recv_timeout(RETRY_DELAY + Duration::from_millis(200)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
}

fn hold_frame(stream: &Opened) -> mpsc::Sender<Frame> {
    let (entered, ready) = mpsc::channel();
    let (sender, frame) = mpsc::channel();
    stream
        .input
        .send(Input::HoldFrame { entered, frame })
        .unwrap();
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    sender
}

#[test]
fn updates_missing_device_without_opening_an_unselected_device() {
    let (capture, source) = Fixture::new(egui::Context::default());
    choose(&capture, "alpha");
    let first = source.next_open();
    source.devices_changed(&capture, vec![device("beta")]);
    let missing = status(&capture, Status::Missing);
    assert_eq!(missing.devices, vec![device("beta")]);
    first.closed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(matches!(
        source
            .opened
            .recv_timeout(RETRY_DELAY + Duration::from_millis(200)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));

    source.devices_changed(&capture, vec![device("alpha"), device("beta")]);
    assert_eq!(source.next_open().id, "alpha");
}

#[test]
fn reads_live_status_and_latest_frame_with_accurate_drop_count() {
    let (capture, source) = Fixture::new(egui::Context::default());
    choose(&capture, "alpha");
    let stream = source.next_open();
    for number in 1..=3 {
        stream
            .input
            .send(Input::Frame(frame([67, 35], number, [0, 0, 255, 255])))
            .unwrap();
    }
    wait_for("three frames in the worker", || {
        (capture.shared.lock().unwrap().state.received == 3).then_some(())
    });
    let (snapshot, latest) = capture.read();
    assert_eq!(snapshot.status, Status::Live);
    assert_eq!(snapshot.dropped, 2);
    assert_eq!(latest.unwrap().timestamp_100ns, 3);
    assert!(capture.read().1.is_none());
}

#[test]
fn reports_busy_and_denied_and_recovers_on_retry() {
    let (capture, source) = Fixture::new(egui::Context::default());
    choose(&capture, "alpha");
    let stream = source.next_open();
    stream.input.send(Input::Error(SHARING_VIOLATION)).unwrap();
    let busy = status(&capture, Status::Busy);
    assert!(busy.last_error.is_some());
    assert_eq!(busy.received, 0);

    let stream = source.next_open();
    stream.input.send(Input::Error(E_ACCESSDENIED)).unwrap();
    assert!(status(&capture, Status::Denied).last_error.is_some());
    let stream = source.next_open();
    stream
        .input
        .send(Input::Frame(frame([67, 35], 1, [0, 255, 0, 255])))
        .unwrap();
    assert_eq!(status(&capture, Status::Live).received, 1);
}
