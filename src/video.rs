use std::time::Instant;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// Matches the Pocket 4's built-in webcam by USB hardware ID in its Media Foundation link.
pub fn is_builtin_camera(id: &str) -> bool {
    let mut sections = id.split('#');
    let bus = sections.next().unwrap_or_default();
    let hardware = sections.next().unwrap_or_default();
    let mut parts = hardware.split('&');
    bus.eq_ignore_ascii_case(r"\\?\usb")
        && parts
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("vid_1e08"))
        && parts
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("pid_5520"))
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Mode {
    pub size: [u32; 2],
    pub rate: [u32; 2],
    pub format: String,
}

impl std::fmt::Display for Mode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [width, height] = self.size;
        let [numerator, denominator] = self.rate;
        write!(formatter, "{width} × {height} · ")?;
        match denominator {
            0 => write!(formatter, "? fps")?,
            1 => write!(formatter, "{numerator} fps")?,
            _ => write!(
                formatter,
                "{:.2} fps",
                f64::from(numerator) / f64::from(denominator)
            )?,
        }
        write!(formatter, " · {}", self.format)
    }
}

pub struct Frame {
    pub size: [u32; 2],
    pub pixel_aspect: f32,
    pub timestamp_100ns: i64,
    pub received_at: Instant,
    pub rgba: Vec<u8>,
}

/// RGB32 uses BGRX bytes. `first` is the offset of the displayed top scanline.
pub fn bgrx_to_rgba(
    input: &[u8],
    first: usize,
    pitch: i32,
    [width, height]: [u32; 2],
    output: &mut Vec<u8>,
) -> Option<()> {
    let row_bytes = (width as usize).checked_mul(4)?;
    let height = height as usize;
    let pitch_bytes = pitch.unsigned_abs() as usize;
    if row_bytes == 0 || height == 0 || pitch_bytes < row_bytes {
        return None;
    }

    let span = (height - 1).checked_mul(pitch_bytes)?;
    let last = if pitch < 0 {
        first.checked_sub(span)?
    } else {
        first.checked_add(span)?
    };
    if first.max(last).checked_add(row_bytes)? > input.len() {
        return None;
    }

    output.resize(row_bytes.checked_mul(height)?, 0);
    for (index, target) in output.chunks_exact_mut(row_bytes).enumerate() {
        let offset = index * pitch_bytes;
        let start = if pitch < 0 {
            first - offset
        } else {
            first + offset
        };
        let source = &input[start..start + row_bytes];
        let (target, _) = target.as_chunks_mut::<4>();
        let (source, _) = source.as_chunks::<4>();
        for (target, source) in target.iter_mut().zip(source) {
            *target = [source[2], source[1], source[0], 255];
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_only_the_verified_builtin_webcam() {
        assert!(is_builtin_camera(r"\\?\USB#VID_1E08&PID_5520&MI_00#test"));
        assert!(is_builtin_camera(
            r"\\?\usb#vid_1e08&pid_5520&mi_02#other-instance"
        ));
        assert!(!is_builtin_camera(r"\\?\usb#vid_3188&pid_1000&mi_00#test"));
        assert!(!is_builtin_camera(r"\\?\usb#vid_1e08&pid_55200#test"));
        assert!(!is_builtin_camera(
            r"\\?\usb#vid_1234&pid_5678#vid_1e08&pid_5520"
        ));
        assert!(!is_builtin_camera("Integrated Camera"));
    }

    #[test]
    fn converts_padded_bottom_up_rgb32_to_top_down_rgba() {
        let mut result = Vec::new();
        let source = [3, 2, 1, 0, 88, 88, 88, 88, 6, 5, 4, 0];
        assert_eq!(bgrx_to_rgba(&source, 8, -8, [1, 2], &mut result), Some(()));
        assert_eq!(result, [4, 5, 6, 255, 1, 2, 3, 255]);
        assert_eq!(
            bgrx_to_rgba(&source[..11], 8, -8, [1, 2], &mut result),
            None
        );
        assert_eq!(bgrx_to_rgba(&source, 0, 8, [1, 2], &mut result), Some(()));
        assert_eq!(result, [1, 2, 3, 255, 4, 5, 6, 255]);
    }
}
