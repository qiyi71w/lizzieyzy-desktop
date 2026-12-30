//! Read the helper's managed RBG2 format. Only fresh encodings of RGB samples
//! can leave this module; the original PNG (including any metadata) never does.
use flate2::{Decompress, FlushDecompress, Status};
use sha2::{Digest, Sha256};
use std::io::{self, Read};

use super::invalid;

const MAX_BYTES: u64 = 64 << 20;
const MAX_PIXELS: u64 = 4096 * 4096;
const UNIX_EPOCH: u64 = 621355968000000000;

pub struct Group {
    pub name: String,
    pub peer: (u64, u64),
    guid: [u8; 16],
    first: u64,
}

fn number(text: &str) -> Option<u64> {
    let n = text.parse::<i64>().ok()?;
    (n > 0 && !text.starts_with(['+', '0'])).then_some(n as u64)
}

impl Group {
    pub fn parse(name: String) -> Option<Self> {
        let mut parts = name.strip_prefix("rb-")?.strip_suffix(".rbg")?.split('-');
        let peer = (number(parts.next()?)?, number(parts.next()?)?);
        number(parts.next()?)?; // permission generation
        let hex = parts.next()?;
        if hex.len() != 32 || !hex.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
            return None;
        }
        let mut guid = u128::from_str_radix(hex, 16).ok()?.to_be_bytes();
        // Guid.ToByteArray stores the first three components little-endian.
        guid[..4].reverse();
        guid[4..6].reverse();
        guid[6..8].reverse();
        let first = number(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            name,
            peer,
            guid,
            first,
        })
    }

    pub fn read(&self, file: std::fs::File) -> io::Result<Sealed> {
        let len = file.metadata()?.len();
        if !(89..=MAX_BYTES).contains(&len) {
            return Err(invalid());
        }
        let mut bytes = Vec::with_capacity(len as usize);
        file.take(len + 1).read_to_end(&mut bytes)?;
        if bytes.len() != len as usize {
            return Err(invalid());
        }
        let body = bytes.len() - 32;
        let digest: [u8; 32] = Sha256::digest(&bytes[..body]).into();
        if bytes[body..] != digest || &bytes[..4] != b"RBG\x02" || bytes[4..20] != self.guid {
            return Err(invalid());
        }
        bytes.truncate(body);
        let width = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
        let height = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
        let mut records = Vec::new();
        let (mut at, mut last, mut elapsed) = (28, 0, 0);
        while at < body {
            let h = bytes.get(at..at + 29).ok_or_else(invalid)?;
            let n = u64::from_le_bytes(h[..8].try_into().unwrap());
            let utc = u64::from_le_bytes(h[8..16].try_into().unwrap());
            let ticks = u64::from_le_bytes(h[16..24].try_into().unwrap());
            let kind = h[24];
            let len = u32::from_le_bytes(h[25..29].try_into().unwrap()) as usize;
            at += 29;
            if records.len() >= 32
                || n <= last
                || n > i64::MAX as u64
                || (last == 0 && n != self.first)
                || ticks < elapsed
                || ticks > i64::MAX as u64
                || utc > 3155378975999999999
                || len > body - at
            {
                return Err(invalid());
            }
            match kind {
                0 if len == 0 && at == body && (last != 0 || (width == 0 && height == 0)) => (),
                1 if last == 0 && len > 0 && (1..=MAX_PIXELS).contains(&(width as u64 * height as u64)) => (),
                2 if last != 0 && len > 0 => (),
                3 if last != 0 && len == 0 => (),
                _ => return Err(invalid()),
            }
            records.push(Record {
                n,
                utc,
                ticks,
                kind,
                payload: at..at + len,
            });
            last = n;
            elapsed = ticks;
            at += len;
        }
        Ok(Sealed {
            bytes,
            digest,
            width,
            height,
            records,
        })
    }
}

pub struct Record {
    pub n: u64,
    utc: u64,
    pub ticks: u64,
    kind: u8,
    payload: std::ops::Range<usize>,
}

impl Record {
    pub fn missing(&self) -> bool {
        self.kind == 0
    }
    pub fn ms(&self) -> Option<u64> {
        self.utc.checked_sub(UNIX_EPOCH).map(|t| t / 10000)
    }
}

pub struct Sealed {
    bytes: Vec<u8>,
    pub digest: [u8; 32],
    width: u32,
    height: u32,
    pub records: Vec<Record>,
}

impl Sealed {
    // Validate even the tail. A broken chain makes the entire group unavailable.
    pub fn png(&self, number: u64) -> io::Result<Vec<u8>> {
        let mut pixels = vec![0; self.width as usize * self.height as usize * 3];
        let mut result = Vec::new();
        for record in &self.records {
            let payload = &self.bytes[record.payload.clone()];
            match record.kind {
                1 => {
                    let mut decoder = png::Decoder::new(std::io::Cursor::new(payload));
                    decoder.set_ignore_text_chunk(true);
                    decoder.set_ignore_iccp_chunk(true);
                    let mut reader = decoder.read_info().map_err(|_| invalid())?;
                    let h = reader.info();
                    if h.width != self.width
                        || h.height != self.height
                        || h.bit_depth != png::BitDepth::Eight
                        || h.color_type != png::ColorType::Rgb
                        || h.animation_control.is_some()
                        || h.trns.is_some()
                    {
                        return Err(invalid());
                    }
                    reader.next_frame(&mut pixels).map_err(|_| invalid())?;
                    reader.finish().map_err(|_| invalid())?;
                }
                2 => delta(payload, &mut pixels)?,
                3 => (),
                _ => break,
            }
            if number == record.n {
                let mut encoder = png::Encoder::new(&mut result, self.width, self.height);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_compression(png::Compression::Fast);
                encoder.write_header()?.write_image_data(&pixels)?;
            }
        }
        if result.is_empty() {
            return Err(invalid());
        }
        Ok(result)
    }
}

// A raw stream must actually terminate: EOF in a truncated deflate stream is
// not the same as StreamEnd. Aligned increasing offsets bound expansion.
fn delta(input: &[u8], pixels: &mut [u8]) -> io::Result<()> {
    let mut decoder = Decompress::new(false);
    let mut block = [0; 52];
    let (mut end, mut filled) = (0, 0);
    loop {
        let pos = decoder.total_in() as usize;
        let out = decoder.total_out();
        let status = decoder.decompress(&input[pos..], &mut block[filled..], FlushDecompress::None)?;
        let n = (decoder.total_out() - out) as usize;
        filled += n;
        let done = status == Status::StreamEnd;
        if filled == 52 || (done && filled != 0) {
            let start = u32::from_le_bytes(block[..4].try_into().unwrap()) as usize;
            if start < end || start >= pixels.len() || start % 48 != 0 {
                return Err(invalid());
            }
            end = pixels.len().min(start + 48);
            if filled != 4 + end - start {
                return Err(invalid());
            }
            pixels[start..end].copy_from_slice(&block[4..filled]);
            filled = 0;
        }
        if done {
            return if end > 0 && decoder.total_in() as usize == input.len() {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        if n == 0 && decoder.total_in() as usize == pos {
            return Err(invalid());
        }
    }
}
