#[cfg(debug_assertions)]
use std::borrow::Cow;
#[cfg(debug_assertions)]
use std::path::{Path, PathBuf};
#[cfg(debug_assertions)]
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(debug_assertions)]
use crate::window::WindowError;

#[cfg(debug_assertions)]
#[derive(Clone, Debug, Default)]
pub(crate) struct CaptureConfig {
    pub(crate) logical: bool,
    pub(crate) saved: Arc<Mutex<Vec<PathBuf>>>,
}

#[cfg(debug_assertions)]
static CAPTURE: OnceLock<CaptureConfig> = OnceLock::new();

#[cfg(debug_assertions)]
pub fn configure_capture(logical: bool, saved: Arc<Mutex<Vec<PathBuf>>>) {
    let _ = CAPTURE.set(CaptureConfig { logical, saved });
}

#[cfg(debug_assertions)]
pub(crate) fn config() -> Option<&'static CaptureConfig> {
    CAPTURE.get()
}

pub(crate) fn straight_rgba(pixels: &[u8], premultiplied: bool) -> Vec<u8> {
    if !premultiplied {
        return pixels.to_vec();
    }
    let mut out = Vec::with_capacity(pixels.len());
    for pixel in pixels.as_chunks::<4>().0 {
        let [r, g, b, a] = *pixel;
        if a != 0 && a != 255 {
            let scale = |channel: u8| {
                ((u32::from(channel) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
            };
            out.extend_from_slice(&[scale(r), scale(g), scale(b), a]);
        } else {
            out.extend_from_slice(&[r, g, b, a]);
        }
    }
    out
}

#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PixelFormat {
    Rgba8,
    Bgra8,
}

#[cfg(debug_assertions)]
#[derive(Clone)]
pub(crate) struct CapturedFrame {
    pub(crate) pixels: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: PixelFormat,
    pub(crate) premultiplied: bool,
}

#[cfg(debug_assertions)]
impl CapturedFrame {
    pub(crate) fn rgba(&self) -> Cow<'_, [u8]> {
        if self.format == PixelFormat::Rgba8 && !self.premultiplied {
            return Cow::Borrowed(&self.pixels);
        }
        if self.format == PixelFormat::Rgba8 {
            return Cow::Owned(straight_rgba(&self.pixels, self.premultiplied));
        }
        let mut bgra_to_rgba = Vec::with_capacity(self.pixels.len());
        for pixel in self.pixels.as_chunks::<4>().0 {
            bgra_to_rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
        Cow::Owned(straight_rgba(&bgra_to_rgba, self.premultiplied))
    }
}

#[cfg(debug_assertions)]
fn next_path(directory: &Path, label: &str, index: &mut usize) -> PathBuf {
    loop {
        let path = directory.join(format!("{label}-{index:03}.png"));
        if !path.exists() {
            *index += 1;
            return path;
        }
        *index += 1;
    }
}

#[cfg(debug_assertions)]
pub(crate) fn save(
    label: &str,
    index: &mut usize,
    frame: CapturedFrame,
    saved: &Arc<Mutex<Vec<PathBuf>>>,
) -> Result<PathBuf, WindowError> {
    let directory = Path::new("target").join("screenshots");
    std::fs::create_dir_all(&directory).map_err(|error| {
        WindowError::Capture(format!("cannot create {}: {error}", directory.display()))
    })?;
    let path = next_path(&directory, label, index);
    let rgba = frame.rgba().into_owned();
    let image = image::RgbaImage::from_raw(frame.width, frame.height, rgba)
        .ok_or_else(|| WindowError::Capture("frame buffer has an invalid size".to_owned()))?;
    image.save(&path).map_err(|error| {
        WindowError::Capture(format!("cannot save {}: {error}", path.display()))
    })?;
    let mut saved = saved
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    saved.push(path.clone());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(debug_assertions)]
    #[test]
    fn a_new_capture_skips_existing_files() {
        let directory = std::env::temp_dir().join(format!("brul-capture-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("directory");
        std::fs::write(directory.join("view-000.png"), []).expect("first file");
        std::fs::write(directory.join("view-001.png"), []).expect("second file");

        let mut index = 0;
        let path = next_path(&directory, "view", &mut index);

        assert_eq!(path, directory.join("view-002.png"));
        assert_eq!(index, 3);
        std::fs::remove_dir_all(directory).expect("cleanup");
    }

    #[test]
    fn a_bgra_premultiplied_frame_is_converted_to_straight_rgba() {
        let frame = CapturedFrame {
            pixels: vec![64, 32, 128, 128, 10, 20, 30, 0],
            width: 2,
            height: 1,
            format: PixelFormat::Bgra8,
            premultiplied: true,
        };
        assert_eq!(&*frame.rgba(), &[255, 64, 128, 128, 30, 20, 10, 0]);
    }

    #[test]
    fn an_rgba_premultiplied_frame_is_unpremultiplied() {
        let frame = CapturedFrame {
            pixels: vec![64, 32, 128, 128],
            width: 1,
            height: 1,
            format: PixelFormat::Rgba8,
            premultiplied: true,
        };
        assert_eq!(&*frame.rgba(), &[128, 64, 255, 128]);
    }
}
