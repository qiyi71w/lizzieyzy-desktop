//! A damaged problem picture is refused before its frame is allocated: the largest single
//! allocation `decode_image` makes on this thread is measured with a counting allocator (this
//! file is its own test binary, so the allocator is not shared with other tests).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};

use image::{ImageEncoder, RgbaImage};
use lizzie_core::tsumego::image::{decode_image, ImageRejection};

struct Measuring;

thread_local! {
    static LARGEST: Cell<usize> = const { Cell::new(0) };
}

fn note(size: usize) {
    let _ = LARGEST.try_with(|l| l.set(l.get().max(size)));
}

unsafe impl GlobalAlloc for Measuring {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Measuring = Measuring;

/// What decoding `bytes` answers, and the largest single allocation it made.
fn decoded(bytes: &[u8]) -> (Result<(), ImageRejection>, usize) {
    LARGEST.with(|l| l.set(0));
    let result = decode_image(bytes).map(|_| ());
    (result, LARGEST.with(Cell::get))
}

const SIDE: u32 = 1600;
/// The frame of a SIDE x SIDE picture as RGBA.
const FRAME: usize = (SIDE * SIDE * 4) as usize;

#[test]
fn damaged_pictures_are_refused_before_their_frame_is_allocated() {
    let picture = RgbaImage::from_fn(SIDE, SIDE, |x, y| image::Rgba([(x % 251) as u8, (y % 241) as u8, ((x + y) % 7) as u8 * 30, 255]));
    let rgb: Vec<u8> = picture.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let encode = |format: image::ImageFormat| {
        let mut out = Vec::new();
        picture.write_to(&mut Cursor::new(&mut out), format).unwrap();
        out
    };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
        .write_image(&rgb, SIDE, SIDE, image::ExtendedColorType::Rgb8)
        .unwrap();
    let files = [
        ("png", encode(image::ImageFormat::Png)),
        ("webp", encode(image::ImageFormat::WebP)),
        ("bmp", encode(image::ImageFormat::Bmp)),
        ("jpeg", jpeg),
    ];
    for (name, whole) in &files {
        // Whole, the picture decodes, and the measure sees its frame.
        let (result, largest) = decoded(whole);
        assert_eq!(result, Ok(()), "{name}");
        assert!(largest >= FRAME * 3 / 4, "{name}: the whole picture's frame is measured ({largest} bytes)");
        // Cut short at two thirds: refused, with no allocation near the frame's size.
        let (result, largest) = decoded(&whole[..whole.len() * 2 / 3]);
        assert_eq!(result, Err(ImageRejection::Corrupt), "{name} cut short");
        assert!(largest < FRAME / 4, "{name} cut short: allocated {largest} bytes before refusing");
    }
    // A PNG with one byte of its pixel data changed: its checksum no longer matches.
    let mut flipped = files[0].1.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0x5A;
    let (result, largest) = decoded(&flipped);
    assert_eq!(result, Err(ImageRejection::Corrupt), "png with a changed byte");
    assert!(largest < FRAME / 4, "png with a changed byte: allocated {largest} bytes before refusing");
    // A PNG whose checksums all hold but one of whose rows names no filter: damaged inside a whole
    // file, found while its rows are read.
    assert_eq!(decoded(&png_with_bad_filter_at(None)).0, Ok(()), "the same PNG without the bad row");
    let (result, largest) = decoded(&png_with_bad_filter_at(Some(SIDE / 2)));
    assert_eq!(result, Err(ImageRejection::Corrupt), "png with a bad row filter");
    assert!(largest < FRAME / 4, "png with a bad row filter: allocated {largest} bytes before refusing");
}

/// A SIDE x SIDE RGBA PNG, every checksum right, whose row `bad` (if any) has filter 9 (none such).
fn png_with_bad_filter_at(bad: Option<u32>) -> Vec<u8> {
    let mut rows = Vec::new();
    for y in 0..SIDE {
        rows.push(if Some(y) == bad { 9 } else { 0 });
        rows.extend(vec![128u8; SIDE as usize * 4]);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&rows).unwrap();
    let idat = z.finish().unwrap();
    let mut ihdr = Vec::new();
    ihdr.extend(SIDE.to_be_bytes());
    ihdr.extend(SIDE.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [(b"IHDR", ihdr), (b"IDAT", idat), (b"IEND", Vec::new())] {
        out.extend((data.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(&data);
        out.extend(kind);
        out.extend(&data);
        out.extend(crc.sum().to_be_bytes());
    }
    out
}
