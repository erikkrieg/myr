use std::{fmt, sync::Arc};

/// Keep the encoded image. Kitty decodes it once, independently of pane redraws.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Wallpaper {
    pub(crate) bytes: Arc<[u8]>,
    width: u32,
    height: u32,
}

impl fmt::Debug for Wallpaper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Wallpaper")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

impl Wallpaper {
    #[cfg(feature = "layout-config")]
    pub(crate) fn setting(
        setting: &myr_layout::Setting<Option<String>>,
    ) -> Option<myr_layout::Setting<String>> {
        Some(myr_layout::Setting {
            value: setting.value.clone()?,
            source: setting.source.clone(),
            layer: setting.layer,
        })
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn load(file: &myr_layout::Setting<String>) -> Result<Self, myr_layout::Error> {
        use std::{fs, io::Read};
        const LIMIT: u64 = 16 * 1024 * 1024;
        let path = myr_language::themes::path(file)?;
        let error = |reason: &str| {
            myr_layout::Error::new(
                &file.source,
                format!("Cannot use background image {}. {reason}", path.display()),
            )
        };
        let io_error = |e: std::io::Error| error(&e.to_string());
        let meta = fs::metadata(&path).map_err(io_error)?;
        if !meta.is_file() {
            return Err(error("Choose a regular PNG file."));
        }
        let mut bytes = Vec::new();
        if meta.len() <= LIMIT {
            fs::File::open(&path)
                .map_err(io_error)?
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(io_error)?;
        }
        if meta.len() > LIMIT || bytes.len() as u64 > LIMIT {
            return Err(error("The PNG exceeds 16 MiB."));
        }
        Self::from_png(bytes).map_err(error)
    }

    #[cfg(any(feature = "layout-config", test))]
    fn from_png(bytes: Vec<u8>) -> Result<Self, &'static str> {
        const INVALID: &str = "Choose a complete PNG file.";
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") || bytes.len() < 57 {
            return Err(INVALID);
        }
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        if width == 0
            || height == 0
            || width.max(height) > 16384
            || u64::from(width) * u64::from(height) > 24_000_000
        {
            return Err("Use a PNG up to 24 megapixels and 16384 pixels per side.");
        }
        // Reject truncated or unrelated files before forwarding bytes to the terminal.
        let mut rest = &bytes[33..];
        let mut pixels = false;
        while rest.len() >= 12 {
            let len = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
            let kind = &rest[4..8];
            rest = rest[12..].get(len..).ok_or(INVALID)?;
            if kind == b"IDAT" && len > 0 {
                pixels = true;
            }
            if kind == b"IEND" {
                if pixels && len == 0 && rest.is_empty() {
                    return Ok(Self {
                        bytes: bytes.into(),
                        width,
                        height,
                    });
                }
                break;
            }
        }
        Err(INVALID)
    }

    pub(super) fn crop(&self, aspect: f64) -> [u32; 4] {
        let width = (f64::from(self.height) * aspect).round() as u32;
        let height = (f64::from(self.width) / aspect).round() as u32;
        let width = width.clamp(1, self.width);
        let height = height.clamp(1, self.height);
        [
            (self.width - width) / 2,
            (self.height - height) / 2,
            width,
            height,
        ]
    }

    #[cfg(test)]
    pub(crate) fn sample() -> Self {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let png = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        Self::from_png(png).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_truncation_non_png_and_large_dimensions_before_upload() {
        let mut bytes = Wallpaper::sample().bytes.to_vec();
        for end in 0..bytes.len() {
            assert!(Wallpaper::from_png(bytes[..end].to_vec()).is_err());
        }
        bytes[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Wallpaper::from_png(bytes).is_err());
        assert!(Wallpaper::from_png(vec![0; 100]).is_err());
    }

    #[test]
    fn crop_preserves_aspect_ratio_and_centers_on_both_axes() {
        let image = Wallpaper {
            width: 800,
            height: 600,
            ..Wallpaper::sample()
        };
        assert_eq!(image.crop(2.0), [0, 100, 800, 400]);
        assert_eq!(image.crop(1.0), [100, 0, 600, 600]);
        assert_eq!(image.crop(4.0 / 3.0), [0, 0, 800, 600]);
    }
}
