use std::{
    ptr,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{E_FAIL, E_UNEXPECTED},
    Media::MediaFoundation::*,
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
};
use windows_core::{Error, GUID, HRESULT, HSTRING, Interface, PWSTR, Ref, Result, implement};

use crate::video::{Device, Frame, Mode, bgrx_to_rgba, is_builtin_camera};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const CURRENT_NATIVE: u32 = MF_SOURCE_READER_CURRENT_TYPE_INDEX.0 as u32;
const MEDIA_TYPE_CHANGED: u32 = (MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0
    | MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED.0) as u32;

pub struct Runtime;

impl Runtime {
    pub fn start() -> Result<Self> {
        // The capture worker owns COM and starts and stops Media Foundation on this thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                CoUninitialize();
                return Err(error);
            }
        }
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub fn devices() -> Result<Vec<Device>> {
    unsafe {
        let attributes = video_source_attributes()?;
        let mut list = ptr::null_mut();
        let mut count = 0;
        MFEnumDeviceSources(&attributes, &mut list, &mut count)?;
        if list.is_null() {
            return Ok(Vec::new());
        }

        // MF allocates the array. Each populated slot owns one COM reference.
        let activations = std::slice::from_raw_parts_mut(list, count as usize);
        let mut devices = Vec::new();
        for activation in activations.iter_mut().filter_map(Option::take) {
            if let Ok(id) = attribute_string(
                &activation,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            ) && !id.is_empty()
                && !is_builtin_camera(&id)
            {
                let name = attribute_string(&activation, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                    .unwrap_or_else(|_| id.clone());
                devices.push(Device { id, name });
            }
        }
        CoTaskMemFree(Some(list.cast()));
        devices.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        Ok(devices)
    }
}

fn attributes(count: u32) -> Result<IMFAttributes> {
    let mut result = None;
    unsafe { MFCreateAttributes(&mut result, count)? };
    result.ok_or_else(|| Error::from_hresult(E_UNEXPECTED))
}

fn video_source_attributes() -> Result<IMFAttributes> {
    let attributes = attributes(2)?;
    unsafe {
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
    }
    Ok(attributes)
}

fn attribute_string(attributes: &IMFAttributes, key: &GUID) -> Result<String> {
    let mut value = PWSTR::null();
    let mut len = 0;
    unsafe {
        attributes.GetAllocatedString(key, &mut value, &mut len)?;
        let result = if len == 0 || value.is_null() {
            String::new()
        } else {
            String::from_utf16_lossy(std::slice::from_raw_parts(value.0, len as usize))
        };
        CoTaskMemFree(Some(value.0.cast()));
        Ok(result)
    }
}

struct MediaSource(IMFMediaSource);

impl Drop for MediaSource {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Shutdown();
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    size: [u32; 2],
    pixel_aspect: f32,
    stride: i32,
}

pub type SpareBuffer = Arc<Mutex<Vec<u8>>>;

struct ReadEvent {
    flags: u32,
    frame: Option<Frame>,
}

#[implement(IMFSourceReaderCallback)]
struct ReaderCallback {
    results: mpsc::SyncSender<Result<ReadEvent>>,
    layout: Arc<Mutex<Option<Layout>>>,
    spare: SpareBuffer,
}

#[allow(non_snake_case)]
impl IMFSourceReaderCallback_Impl for ReaderCallback_Impl {
    fn OnReadSample(
        &self,
        status: HRESULT,
        _: u32,
        flags: u32,
        timestamp: i64,
        sample: Ref<IMFSample>,
    ) -> Result<()> {
        let received_at = Instant::now();
        let result = status.ok().and_then(|()| {
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                return Err(Error::new(E_FAIL, "Media Foundation capture stream closed"));
            }
            let layout = *self.layout.lock().unwrap();
            let frame = match (layout, sample.as_ref()) {
                (Some(layout), Some(sample)) if flags & MEDIA_TYPE_CHANGED == 0 => {
                    let mut rgba = std::mem::take(&mut *self.spare.lock().unwrap());
                    if let Err(error) = copy_sample(sample, layout, &mut rgba) {
                        *self.spare.lock().unwrap() = rgba;
                        return Err(error);
                    }
                    Some(Frame {
                        size: layout.size,
                        pixel_aspect: layout.pixel_aspect,
                        timestamp_100ns: timestamp,
                        received_at,
                        rgba,
                    })
                }
                _ => None,
            };
            Ok(ReadEvent { flags, frame })
        });
        // The worker submits only one pending ReadSample per session.
        let _ = self.results.try_send(result);
        Ok(())
    }

    fn OnFlush(&self, _: u32) -> Result<()> {
        Ok(())
    }

    fn OnEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Ok(())
    }
}

pub struct Session {
    // Drop the reader before shutting down its explicitly owned source.
    reader: IMFSourceReader,
    _source: MediaSource,
    results: mpsc::Receiver<Result<ReadEvent>>,
    layout: Arc<Mutex<Option<Layout>>>,
    read_pending: bool,
    pub native: Option<Mode>,
    pub output: Mode,
}

pub enum Poll {
    Idle,
    Frame(Frame),
    FormatChanged,
}

impl Session {
    pub fn open(
        id: &str,
        requested: Option<&Mode>,
        modes: &mut Vec<Mode>,
        spare: SpareBuffer,
    ) -> Result<Self> {
        let source_attributes = video_source_attributes()?;
        let reader_attributes = attributes(3)?;
        let layout = Arc::new(Mutex::new(None));
        let (sender, results) = mpsc::sync_channel(1);
        let callback: IMFSourceReaderCallback = ReaderCallback {
            results: sender,
            layout: Arc::clone(&layout),
            spare,
        }
        .into();
        unsafe {
            source_attributes.SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                &HSTRING::from(id),
            )?;
            reader_attributes.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback)?;
            reader_attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            reader_attributes.SetUINT32(&MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN, 1)?;
            let source = MediaSource(MFCreateDeviceSource(&source_attributes)?);
            let reader = MFCreateSourceReaderFromMediaSource(&source.0, &reader_attributes)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;

            let candidates = native_types(&reader)?;
            for (mode, _) in &candidates {
                if !modes.contains(mode) {
                    modes.push(mode.clone());
                }
            }

            let current = current_native(&reader);
            let candidates = candidates
                .iter()
                .filter(|(mode, _)| requested.is_none_or(|requested| mode == requested));
            // Until module-specific modes are verified, try the driver's current mode first.
            let candidates = candidates
                .clone()
                .filter(|(mode, _)| current.as_ref() == Some(mode))
                .chain(candidates.filter(|(mode, _)| current.as_ref() != Some(mode)));
            let mut last_error = Error::new(E_FAIL, "No matching native capture format");
            for (candidate, media_type) in candidates {
                match negotiate(&reader, candidate, media_type) {
                    Ok((output, new_layout)) => {
                        *layout.lock().unwrap() = Some(new_layout);
                        let native = current_native(&reader);
                        return Ok(Self {
                            reader,
                            _source: source,
                            results,
                            layout,
                            read_pending: false,
                            native,
                            output,
                        });
                    }
                    Err(error) => last_error = error,
                }
            }
            Err(last_error)
        }
    }

    pub fn poll(&mut self, wait: Duration) -> Result<Poll> {
        if !self.read_pending {
            unsafe {
                self.reader.ReadSample(VIDEO, 0, None, None, None, None)?;
            }
            self.read_pending = true;
        }
        let event = match self.results.recv_timeout(wait) {
            Ok(result) => {
                self.read_pending = false;
                result?
            }
            Err(mpsc::RecvTimeoutError::Timeout) => return Ok(Poll::Idle),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Error::from_hresult(E_UNEXPECTED));
            }
        };
        if event.flags & MEDIA_TYPE_CHANGED != 0 {
            unsafe {
                let media = self.reader.GetCurrentMediaType(VIDEO)?;
                self.output = mode_of(&media)?;
                self.native = current_native(&self.reader);
                *self.layout.lock().unwrap() = Some(layout_of(&media, &self.output)?);
            }
            return Ok(Poll::FormatChanged);
        }
        Ok(event.frame.map_or(Poll::Idle, Poll::Frame))
    }
}

fn native_types(reader: &IMFSourceReader) -> Result<Vec<(Mode, IMFMediaType)>> {
    let mut types = Vec::new();
    for index in 0.. {
        let media = match unsafe { reader.GetNativeMediaType(VIDEO, index) } {
            Ok(media) => media,
            Err(error) if error.code() == MF_E_NO_MORE_TYPES => break,
            Err(error) => return Err(error),
        };
        if let Ok(mode) = mode_of(&media) {
            types.push((mode, media));
        }
    }
    Ok(types)
}

fn current_native(reader: &IMFSourceReader) -> Option<Mode> {
    unsafe { reader.GetNativeMediaType(VIDEO, CURRENT_NATIVE) }
        .and_then(|media| mode_of(&media))
        .ok()
}

fn negotiate(
    reader: &IMFSourceReader,
    candidate: &Mode,
    media: &IMFMediaType,
) -> Result<(Mode, Layout)> {
    unsafe {
        reader.SetCurrentMediaType(VIDEO, None, media)?;
        if media.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_RGB32 {
            let rgb = MFCreateMediaType()?;
            rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            rgb.SetUINT64(&MF_MT_FRAME_SIZE, packed_pair(candidate.size))?;
            if candidate.rate[1] > 0 {
                rgb.SetUINT64(&MF_MT_FRAME_RATE, packed_pair(candidate.rate))?;
            }
            reader.SetCurrentMediaType(VIDEO, None, &rgb)?;
        }
        let output = reader.GetCurrentMediaType(VIDEO)?;
        let mode = mode_of(&output)?;
        let layout = layout_of(&output, &mode)?;
        Ok((mode, layout))
    }
}

fn mode_of(media: &IMFMediaType) -> Result<Mode> {
    unsafe {
        let size = unpack_pair(media.GetUINT64(&MF_MT_FRAME_SIZE)?);
        if size.contains(&0) {
            return Err(Error::new(E_FAIL, "Media type has empty dimensions"));
        }
        let rate = unpack_pair(media.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0));
        let subtype = media.GetGUID(&MF_MT_SUBTYPE)?;
        let fourcc = subtype.data1.to_le_bytes();
        let format = if subtype == MFVideoFormat_RGB32 {
            "RGB32".to_owned()
        } else if fourcc.iter().all(u8::is_ascii_graphic) {
            String::from_utf8_lossy(&fourcc).into_owned()
        } else {
            format!("{subtype:?}")
        };
        Ok(Mode { size, rate, format })
    }
}

fn layout_of(media: &IMFMediaType, mode: &Mode) -> Result<Layout> {
    unsafe {
        if media.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_RGB32 {
            return Err(Error::new(E_FAIL, "Expected an RGB32 output media type"));
        }
        let stride = match media.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
            Ok(stride) => stride as i32,
            Err(_) => MFGetStrideForBitmapInfoHeader(MFVideoFormat_RGB32.data1, mode.size[0])?,
        };
        let [horizontal, vertical] =
            unpack_pair(media.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).unwrap_or(0));
        let pixel_aspect = if horizontal == 0 || vertical == 0 {
            1.0
        } else {
            horizontal as f32 / vertical as f32
        };
        Ok(Layout {
            size: mode.size,
            pixel_aspect,
            stride,
        })
    }
}

fn unpack_pair(value: u64) -> [u32; 2] {
    [(value >> 32) as u32, value as u32]
}

fn packed_pair([high, low]: [u32; 2]) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn copy_sample(sample: &IMFSample, layout: Layout, rgba: &mut Vec<u8>) -> Result<()> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        if let Ok(buffer) = buffer.cast::<IMF2DBuffer2>() {
            let (mut first, mut start, mut pitch, mut len) =
                (ptr::null_mut(), ptr::null_mut(), 0, 0);
            if buffer
                .Lock2DSize(
                    MF2DBuffer_LockFlags_Read,
                    &mut first,
                    &mut pitch,
                    &mut start,
                    &mut len,
                )
                .is_ok()
            {
                let result = (first as usize)
                    .checked_sub(start as usize)
                    .and_then(|offset| convert(start, len, offset, pitch, layout, rgba));
                buffer.Unlock2D()?;
                return result.ok_or_else(invalid_buffer);
            }
        }

        let (mut start, mut len) = (ptr::null_mut(), 0);
        buffer.Lock(&mut start, None, Some(&mut len))?;
        let first = if layout.stride < 0 {
            (layout.size[1].saturating_sub(1) as usize)
                .checked_mul(layout.stride.unsigned_abs() as usize)
        } else {
            Some(0)
        };
        let result =
            first.and_then(|offset| convert(start, len, offset, layout.stride, layout, rgba));
        buffer.Unlock()?;
        result.ok_or_else(invalid_buffer)
    }
}

unsafe fn convert(
    start: *const u8,
    len: u32,
    first: usize,
    pitch: i32,
    layout: Layout,
    rgba: &mut Vec<u8>,
) -> Option<()> {
    if start.is_null() || len == 0 {
        return None;
    }
    // The caller holds a Media Foundation buffer lock through the conversion.
    let input = unsafe { std::slice::from_raw_parts(start, len as usize) };
    bgrx_to_rgba(input, first, pitch, layout.size, rgba)
}

fn invalid_buffer() -> Error {
    Error::new(E_FAIL, "Incomplete RGB32 frame")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_a_media_foundation_rgb32_sample_without_a_camera() -> Result<()> {
        let _runtime = Runtime::start()?;
        let mut rgba = Vec::new();
        unsafe {
            let buffer = MFCreateMemoryBuffer(8)?;
            let mut start = ptr::null_mut();
            buffer.Lock(&mut start, None, None)?;
            let bgrx = [25u8, 50, 75, 0, 100, 125, 150, 0];
            ptr::copy_nonoverlapping(bgrx.as_ptr(), start, bgrx.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bgrx.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            copy_sample(
                &sample,
                Layout {
                    size: [1, 2],
                    pixel_aspect: 1.0,
                    stride: -4,
                },
                &mut rgba,
            )?;
        }
        assert_eq!(rgba, [150, 125, 100, 255, 75, 50, 25, 255]);
        Ok(())
    }
}
