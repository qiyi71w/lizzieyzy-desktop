//! Problem pictures imported into 死活分析 (打开图片, 粘贴图片识图): a file or clipboard image is a
//! trust boundary, so it is decoded only after its format, its byte size and its pixel size are
//! known to be within bounds. An oversized or foreign file, one cut short or with a broken
//! structure, and a PNG damaged anywhere are refused before any buffer for its pixels is
//! allocated; see `container_whole` for what the other formats leave to their decoders.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use serde::Serialize;
use ts_rs::TS;

use super::capture::Picture;
use super::recognize::CalibrationGrid;

/// The most bytes an imported picture may have (32 MiB).
pub const MAX_IMAGE_BYTES: usize = 32 << 20;
/// The widest or tallest an imported picture may be.
pub const MAX_IMAGE_SIDE: u32 = 12_000;
/// The most pixels an imported picture may have (25 megapixels; 100 MB as RGBA).
pub const MAX_IMAGE_PIXELS: u64 = 25_000_000;

/// Why a picture was not imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum ImageRejection {
    /// No bytes at all.
    Empty,
    /// Not a PNG, JPEG, WebP or BMP picture.
    Unsupported,
    /// More than `max_mib` MiB.
    TooLarge { max_mib: u32 },
    /// More than `max_side` pixels across or down, or more than `max_megapixels` million pixels.
    TooManyPixels {
        width: u32,
        height: u32,
        max_side: u32,
        max_megapixels: u32,
    },
    /// The picture's data is damaged or cut short.
    Corrupt,
}

impl ImageRejection {
    fn too_large() -> Self {
        Self::TooLarge {
            max_mib: (MAX_IMAGE_BYTES >> 20) as u32,
        }
    }

    fn too_many_pixels(width: u32, height: u32) -> Self {
        Self::TooManyPixels {
            width,
            height,
            max_side: MAX_IMAGE_SIDE,
            max_megapixels: (MAX_IMAGE_PIXELS / 1_000_000) as u32,
        }
    }
}

/// What reading a problem picture came to, as the page learns it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum PictureLoad {
    /// The picture is held for calibration; `detected` is the grid found in it, if any.
    Loaded {
        width: u32,
        height: u32,
        detected: Option<CalibrationGrid>,
    },
    Rejected { reason: ImageRejection },
    /// The chooser was closed without a file.
    Cancelled,
}

/// A decoded picture, opaque: transparent pixels are laid over white as a viewer shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// `width * height` pixels, 4 bytes each (R, G, B, 255), row-major.
    pub rgba: Vec<u8>,
}

impl DecodedImage {
    pub fn picture(&self) -> Picture<'_> {
        Picture {
            width: self.width,
            height: self.height,
            rgba: &self.rgba,
        }
    }

    /// A picture the system already decoded (the clipboard's), within the same pixel limits.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, ImageRejection> {
        check_dimensions(width, height)?;
        if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
            return Err(ImageRejection::Corrupt);
        }
        Ok(Self::opaque(width, height, rgba))
    }

    fn opaque(width: u32, height: u32, mut rgba: Vec<u8>) -> Self {
        for px in rgba.chunks_exact_mut(4) {
            let a = u32::from(px[3]);
            if a < 255 {
                for c in &mut px[..3] {
                    *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
                }
                px[3] = 255;
            }
        }
        Self { width, height, rgba }
    }
}

/// Whether a file of `len` bytes is worth reading at all.
pub fn check_size(len: u64) -> Result<(), ImageRejection> {
    match len {
        0 => Err(ImageRejection::Empty),
        n if n > MAX_IMAGE_BYTES as u64 => Err(ImageRejection::too_large()),
        _ => Ok(()),
    }
}

fn check_dimensions(width: u32, height: u32) -> Result<(), ImageRejection> {
    if width == 0 || height == 0 {
        return Err(ImageRejection::Corrupt);
    }
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(ImageRejection::too_many_pixels(width, height));
    }
    Ok(())
}

fn rejection(e: &ImageError) -> ImageRejection {
    match e {
        ImageError::Unsupported(_) => ImageRejection::Unsupported,
        _ => ImageRejection::Corrupt,
    }
}

/// Decodes a PNG, JPEG, WebP or BMP picture. The byte size is checked first, then the format
/// from the content (not a file name), then the size the header declares, then that the file is
/// whole; only then are the pixels decoded, with every allocation of the decoder bounded too.
pub fn decode_image(bytes: &[u8]) -> Result<DecodedImage, ImageRejection> {
    check_size(bytes.len() as u64)?;
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ImageRejection::Corrupt)?;
    let format = match reader.format() {
        Some(f @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Bmp)) => f,
        _ => return Err(ImageRejection::Unsupported),
    };
    let mut limits = Limits::no_limits();
    // A 16-bit RGBA PNG of the largest size, the most any decoder asks for.
    limits.max_alloc = Some(MAX_IMAGE_PIXELS * 8);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|e| rejection(&e))?;
    let (width, height) = decoder.dimensions();
    check_dimensions(width, height)?;
    if !container_whole(format, bytes) {
        return Err(ImageRejection::Corrupt);
    }
    let image = DynamicImage::from_decoder(decoder).map_err(|e| match e {
        ImageError::Limits(_) => ImageRejection::too_many_pixels(width, height),
        e => rejection(&e),
    })?;
    Ok(DecodedImage::opaque(width, height, image.into_rgba8().into_raw()))
}

/// Whether the file is whole, so that a picture cut short or damaged is refused before the decoder
/// allocates its frame to find out. A PNG is decoded one row at a time and each row dropped, which
/// checks every checksum, the compressed stream and each row's filter up to IEND. For the other
/// formats the file around the pixels is checked: a JPEG's segments lead to its scan, which ends at
/// EOI; a BMP holds the rows its header declares (run-length and embedded ones are sized by their
/// decoder); a WebP's chunks fit the size its RIFF header gives. Damage inside a whole JPEG, WebP
/// or run-length BMP stream, which carry no checksums, is found by the decoder while it fills the
/// frame, within the pixel limits.
fn container_whole(format: ImageFormat, b: &[u8]) -> bool {
    match format {
        ImageFormat::Png => png_whole(b),
        ImageFormat::Jpeg => jpeg_whole(b),
        ImageFormat::Bmp => bmp_whole(b),
        ImageFormat::WebP => webp_whole(b),
        _ => false,
    }
}

fn field<const N: usize>(b: &[u8], at: usize) -> Option<[u8; N]> {
    b.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn png_whole(b: &[u8]) -> bool {
    let Ok(mut reader) = png::Decoder::new(Cursor::new(b)).read_info() else { return false };
    loop {
        match reader.next_row() {
            Ok(Some(_)) => {}
            Ok(None) => return reader.finish().is_ok(),
            Err(_) => return false,
        }
    }
}

fn jpeg_whole(b: &[u8]) -> bool {
    // After SOI, the segments up to the first scan (SOS); its data and any later segments end
    // at EOI. Entropy-coded data stuffs every 0xFF, so EOI cannot appear inside it.
    let mut at = 2;
    loop {
        if b.get(at) != Some(&0xFF) {
            return false;
        }
        while b.get(at) == Some(&0xFF) {
            at += 1;
        }
        let Some(&marker) = b.get(at) else { return false };
        at += 1;
        match marker {
            0xDA => break,
            0xD9 => return false,
            0x01 | 0xD0..=0xD8 => {}
            _ => match field(b, at).map(u16::from_be_bytes) {
                Some(len) if len >= 2 && at + usize::from(len) <= b.len() => at += usize::from(len),
                _ => return false,
            },
        }
    }
    b[at..].windows(2).any(|w| w == [0xFF, 0xD9])
}

fn bmp_whole(b: &[u8]) -> bool {
    let (Some(offset), Some(header)) = (field(b, 10).map(u32::from_le_bytes), field(b, 14).map(u32::from_le_bytes)) else {
        return false;
    };
    let sizes = if header == 12 {
        // OS/2 core header: 16-bit width and height, no compression.
        field(b, 18).map(u16::from_le_bytes).zip(field(b, 20).map(u16::from_le_bytes)).zip(field(b, 24).map(u16::from_le_bytes))
            .map(|((w, h), bits)| (u64::from(w), u64::from(h), u64::from(bits), 0))
    } else {
        field(b, 18).map(i32::from_le_bytes).zip(field(b, 22).map(i32::from_le_bytes))
            .zip(field(b, 28).map(u16::from_le_bytes)).zip(field(b, 30).map(u32::from_le_bytes))
            .map(|(((w, h), bits), compression)| (u64::from(w.unsigned_abs()), u64::from(h.unsigned_abs()), u64::from(bits), compression))
    };
    let Some((width, height, bits, compression)) = sizes else { return false };
    // Uncompressed and bit-field rows have a known size; run-length rows do not.
    if !matches!(compression, 0 | 3 | 6) {
        return true;
    }
    let row = (width * bits).div_ceil(32) * 4;
    u64::from(offset) + row * height <= b.len() as u64
}

fn webp_whole(b: &[u8]) -> bool {
    // "RIFF", the size of what follows, "WEBP", then chunks: tag, size, data padded to even.
    let Some(end) = field(b, 4).map(|s| u32::from_le_bytes(s) as usize + 8) else { return false };
    if end > b.len() || end < 20 {
        return false;
    }
    let mut at = 12;
    while at < end {
        let Some(size) = field(b, at + 4).map(|s| u32::from_le_bytes(s) as usize) else { return false };
        let data_end = at + 8 + size;
        if data_end > end {
            return false;
        }
        at = data_end + (size & 1);
    }
    true
}
