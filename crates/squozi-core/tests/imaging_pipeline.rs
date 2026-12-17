//! Comprehensive integration test suite for `squozi-core` Brief #02:
//! - Magic-byte detection (5 formats + edge cases)
//! - Unified decode & normalization (16-bit PNG, Grayscale JPEG, Adobe CMYK JPEG, BMP, HEIC,
//!   RGBA alpha flattening, EXIF Orientation 1..=8 in II & MM)
//! - Option 2 Presets Truth Table + KeepOriginal fallbacks + LivePreview oxipng skip + WebP exact=1
//! - ICC profile preservation across JPEG, PNG (post-oxipng), WebP in all 3 MetadataModes
//! - Custom TIFF IFD (II & MM) + XMP GPS stripper & malformed TIFF bounds safety
//! - Cooperative cancellation via `AtomicBool`

use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use img_parts::jpeg::Jpeg;
use img_parts::png::Png;
use img_parts::webp::WebP;
use img_parts::{Bytes, ImageICC};

use squozi_core::imaging::metadata::{
    extract_metadata, inject_metadata, normalize_exif_orientation, read_exif_orientation,
    strip_gps_from_exif, strip_gps_from_xmp,
};
use squozi_core::{
    AlphaBackground, ChromaSubsampling, CompressionPreset, CompressionSettings, CoreError,
    ExecutionMode, FormatFallbacks, InputFormat, JpegSettings, MetadataMode, OutputFormat,
    PixelBuffer, PngEffort, PngSettings, RawMetadata, TargetFormat, WebpEffort, WebpSettings,
    compress_bytes, decode_image, detect_format, encode_image,
};

// ============================================================================
// Programmatic Fixture Helpers
// ============================================================================

fn make_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgb).expect("png data");
    drop(writer);
    out
}

fn make_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
    drop(writer);
    out
}

fn make_16bit_rgb_png(width: u32, height: u32, rgb16_be: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Sixteen);
    let mut writer = enc.write_header().expect("16-bit png header");
    writer.write_image_data(rgb16_be).expect("16-bit png data");
    drop(writer);
    out
}

fn make_bmp(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let img = image::RgbImage::from_raw(width, height, rgb.to_vec()).expect("rgb image");
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Bmp)
        .expect("bmp encode");
    out.into_inner()
}

fn make_rgb_jpeg(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    mozjpeg_rs::Encoder::new(mozjpeg_rs::Preset::BaselineBalanced)
        .quality(95)
        .subsampling(mozjpeg_rs::Subsampling::S444)
        .encode_rgb(rgb, width, height)
        .expect("jpeg encode")
}

fn make_gray_jpeg(width: u32, height: u32, gray: &[u8]) -> Vec<u8> {
    mozjpeg_rs::Encoder::new(mozjpeg_rs::Preset::BaselineBalanced)
        .quality(95)
        .encode_gray(gray, width, height)
        .expect("gray jpeg encode")
}

/// Builds a minimal valid 8×8 Adobe APP14 CMYK JPEG (transform = 0, inverted CMYK) where
/// every pixel has `C_inv = 255, M_inv = 0, Y_inv = 0, K_inv = 255` -> pure RGB red `(255, 0, 0)`.
fn make_adobe_cmyk_red_jpeg() -> Vec<u8> {
    // Baseline 8x8 4-component (C, M, Y, K) JPEG with uniform quant table = 1 and DC-only Huffman.
    // For 8-bit sample value `v`, DC coeff = (v - 128) * 8:
    //   255 -> +1016 (category 10, bits 0b1111111000)
    //     0 -> -1024 (category 11, bits 0b01111111111)
    let mut out = Vec::new();
    // SOI
    out.extend_from_slice(&[0xFF, 0xD8]);
    // APP14 Adobe marker (length 14, "Adobe", version 100, flags0=0, flags1=0, transform=0 CMYK)
    out.extend_from_slice(&[
        0xFF, 0xEE, 0x00, 0x0E, b'A', b'd', b'o', b'b', b'e', 0x00, 0x64, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ]);
    // DQT: table 0, 8-bit, all 1s
    out.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
    out.extend_from_slice(&[1u8; 64]);
    // SOF0: 8-bit, 8x8, 4 components (id 1..4, sampling 1x1, qt 0)
    out.extend_from_slice(&[
        0xFF, 0xC0, 0x00, 0x14, 0x08, 0x00, 0x08, 0x00, 0x08, 0x04, 0x01, 0x11, 0x00, 0x02, 0x11,
        0x00, 0x03, 0x11, 0x00, 0x04, 0x11, 0x00,
    ]);
    // DHT DC table 0: symbols 0, 10, 11 with code lengths 2, 2, 2 -> codes 00 (0), 01 (10), 10 (11)
    out.extend_from_slice(&[
        0xFF, 0xC4, 0x00, 0x16, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x0B,
    ]);
    // DHT AC table 0: symbol 0x00 (EOB) with code length 1 -> code 0
    out.extend_from_slice(&[
        0xFF, 0xC4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]);
    // SOS: 4 components, DC/AC table 0
    out.extend_from_slice(&[
        0xFF, 0xDA, 0x00, 0x0E, 0x04, 0x01, 0x00, 0x02, 0x00, 0x03, 0x00, 0x04, 0x00, 0x00, 0x3F,
        0x00,
    ]);

    // Bitstream:
    // Comp 1 (C_inv = 255): DC cat 10 (01) + 1016 (1111111000) + AC EOB (0)
    // Comp 2 (M_inv = 0):   DC cat 11 (10) + -1024 (01111111111) + AC EOB (0)
    // Comp 3 (Y_inv = 0):   DC cat 11 (10) + -1024 (01111111111) + AC EOB (0)
    // Comp 4 (K_inv = 255): DC cat 10 (01) + 1016 (1111111000) + AC EOB (0)
    let bits: &[u8] = &[
        0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, // C_inv = 255
        1, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, // M_inv = 0
        1, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, // Y_inv = 0
        0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, // K_inv = 255
    ];
    let mut byte = 0u8;
    let mut count = 0u8;
    for &b in bits {
        byte = (byte << 1) | b;
        count += 1;
        if count == 8 {
            out.push(byte);
            if byte == 0xFF {
                out.push(0x00); // JPEG byte-stuffing
            }
            byte = 0;
            count = 0;
        }
    }
    if count > 0 {
        byte = (byte << (8 - count)) | ((1u8 << (8 - count)) - 1);
        out.push(byte);
        if byte == 0xFF {
            out.push(0x00);
        }
    }
    // EOI
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

/// Synthesizes a valid TIFF EXIF block in either Little-Endian (`big_endian = false`, `II`)
/// or Big-Endian (`big_endian = true`, `MM`) containing:
/// - `Make` (`0x010F`) = `"SquoziCam\0"`
/// - `Model` (`0x0110`) = `"TestM1\0"`
/// - `Orientation` (`0x0112`) = `orientation`
/// - `GPS IFD` (`0x8825`) pointing to a valid GPS IFD with `GPSLatitudeRef = "N\0"` + `GPSVersionID`
fn make_synthetic_exif(big_endian: bool, orientation: u16, include_gps: bool) -> Vec<u8> {
    let mut buf = Vec::new();
    let push_u16 = |b: &mut Vec<u8>, v: u16| {
        if big_endian {
            b.extend_from_slice(&v.to_be_bytes());
        } else {
            b.extend_from_slice(&v.to_le_bytes());
        }
    };
    let push_u32 = |b: &mut Vec<u8>, v: u32| {
        if big_endian {
            b.extend_from_slice(&v.to_be_bytes());
        } else {
            b.extend_from_slice(&v.to_le_bytes());
        }
    };
    let short_val = |v: u16| -> [u8; 4] {
        let bytes = if big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        };
        [bytes[0], bytes[1], 0, 0]
    };

    // TIFF header (8 bytes)
    if big_endian {
        buf.extend_from_slice(b"MM\x00\x2A");
    } else {
        buf.extend_from_slice(b"II\x2A\x00");
    }
    push_u32(&mut buf, 8); // IFD0 offset = 8

    let entry_count: u16 = if include_gps { 4 } else { 3 };
    let make_bytes = b"SquoziCam\0"; // 10 bytes
    let model_bytes = b"TestM1\0\0"; // 8 bytes (padded even)

    let ifd0_size = 2 + (entry_count as usize) * 12 + 4;
    let make_offset = (8 + ifd0_size) as u32;
    let model_offset = make_offset + make_bytes.len() as u32;
    let gps_ifd_offset = model_offset + model_bytes.len() as u32;

    // IFD0 count
    push_u16(&mut buf, entry_count);

    // Entry 1: Make (0x010F), ASCII (2), count 10
    push_u16(&mut buf, 0x010F);
    push_u16(&mut buf, 2);
    push_u32(&mut buf, make_bytes.len() as u32);
    push_u32(&mut buf, make_offset);

    // Entry 2: Model (0x0110), ASCII (2), count 7
    push_u16(&mut buf, 0x0110);
    push_u16(&mut buf, 2);
    push_u32(&mut buf, 7);
    push_u32(&mut buf, model_offset);

    // Entry 3: Orientation (0x0112), SHORT (3), count 1
    push_u16(&mut buf, 0x0112);
    push_u16(&mut buf, 3);
    push_u32(&mut buf, 1);
    buf.extend_from_slice(&short_val(orientation));

    // Entry 4 (optional): GPS IFD pointer (0x8825), LONG (4), count 1
    if include_gps {
        push_u16(&mut buf, 0x8825);
        push_u16(&mut buf, 4);
        push_u32(&mut buf, 1);
        push_u32(&mut buf, gps_ifd_offset);
    }

    // Next IFD offset = 0
    push_u32(&mut buf, 0);

    // Out-of-line Make & Model strings
    assert_eq!(buf.len() as u32, make_offset);
    buf.extend_from_slice(make_bytes);
    assert_eq!(buf.len() as u32, model_offset);
    buf.extend_from_slice(model_bytes);

    // GPS IFD (2 entries: GPSVersionID + GPSLatitudeRef + GPSLatitude 3x RATIONAL out-of-line)
    if include_gps {
        assert_eq!(buf.len() as u32, gps_ifd_offset);
        let gps_ifd_size = 2 + 3 * 12 + 4;
        let gps_lat_offset = gps_ifd_offset + gps_ifd_size as u32;

        push_u16(&mut buf, 3); // 3 GPS entries
        // 0x0000 GPSVersionID (BYTE, count 4, inline 2.3.0.0)
        push_u16(&mut buf, 0x0000);
        push_u16(&mut buf, 1);
        push_u32(&mut buf, 4);
        buf.extend_from_slice(&[2, 3, 0, 0]);

        // 0x0001 GPSLatitudeRef (ASCII, count 2, inline "N\0")
        push_u16(&mut buf, 0x0001);
        push_u16(&mut buf, 2);
        push_u32(&mut buf, 2);
        buf.extend_from_slice(b"N\0\0\0");

        // 0x0002 GPSLatitude (RATIONAL=5, count 3 = 24 bytes out-of-line)
        push_u16(&mut buf, 0x0002);
        push_u16(&mut buf, 5);
        push_u32(&mut buf, 3);
        push_u32(&mut buf, gps_lat_offset);

        // Next GPS IFD = 0
        push_u32(&mut buf, 0);

        // 24 bytes of GPSLatitude rationals (37/1, 46/1, 29/1)
        assert_eq!(buf.len() as u32, gps_lat_offset);
        for (num, den) in [(37u32, 1u32), (46, 1), (29, 1)] {
            push_u32(&mut buf, num);
            push_u32(&mut buf, den);
        }
    }

    buf
}

fn make_synthetic_xmp() -> Vec<u8> {
    concat!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">"#,
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#,
        r#"<rdf:Description xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" exif:GPSLongitude="122,25.1W" dc:format="image/jpeg">"#,
        r#"<exif:GPSLatitude>37,46.4N</exif:GPSLatitude>"#,
        r#"<exif:GPSAltitudeRef/>"#,
        r#"<dc:creator>Squozi</dc:creator>"#,
        r#"</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
    .as_bytes()
    .to_vec()
}

fn make_synthetic_icc() -> Vec<u8> {
    // Minimal synthetic ICC payload (distinctive bytes for round-trip identity verification).
    let mut icc = vec![0u8; 128];
    icc[0..4].copy_from_slice(&(128u32).to_be_bytes());
    icc[36..40].copy_from_slice(b"acsp");
    icc[40..48].copy_from_slice(b"SQUOZI01");
    icc
}

// ============================================================================
// 1. Magic-Byte Format Detection Tests
// ============================================================================

#[test]
fn magic_byte_detection_covers_all_five_formats_and_errors() {
    let png_bytes = make_rgb_png(2, 2, &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0]);
    let jpg_bytes = make_rgb_jpeg(4, 4, &[120u8; 4 * 4 * 3]);
    let bmp_bytes = make_bmp(2, 2, &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]);
    let webp_bytes = webp::Encoder::from_rgb(&[128u8; 4 * 4 * 3], 4, 4)
        .encode(80.0)
        .to_vec();

    assert_eq!(detect_format(&png_bytes).unwrap(), InputFormat::Png);
    assert_eq!(detect_format(&jpg_bytes).unwrap(), InputFormat::Jpeg);
    assert_eq!(detect_format(&bmp_bytes).unwrap(), InputFormat::Bmp);
    assert_eq!(detect_format(&webp_bytes).unwrap(), InputFormat::Webp);

    // HEIC major brands and compatible brand after `isom`.
    for brand in [
        b"heic", b"heix", b"hevc", b"hevx", b"mif1", b"msf1", b"heim", b"heis", b"hevm", b"hevs",
    ] {
        let mut ftyp = Vec::new();
        ftyp.extend_from_slice(&20u32.to_be_bytes());
        ftyp.extend_from_slice(b"ftyp");
        ftyp.extend_from_slice(brand);
        ftyp.extend_from_slice(&0u32.to_be_bytes());
        ftyp.extend_from_slice(brand);
        assert_eq!(detect_format(&ftyp).unwrap(), InputFormat::Heic);
    }

    let mut compat_heic = Vec::new();
    compat_heic.extend_from_slice(&24u32.to_be_bytes());
    compat_heic.extend_from_slice(b"ftyp");
    compat_heic.extend_from_slice(b"isom");
    compat_heic.extend_from_slice(&0u32.to_be_bytes());
    compat_heic.extend_from_slice(b"iso2");
    compat_heic.extend_from_slice(b"heic");
    assert_eq!(detect_format(&compat_heic).unwrap(), InputFormat::Heic);

    // Error cases: 0-byte, truncated, unsupported (GIF, AVIF, garbage).
    assert!(matches!(detect_format(&[]), Err(CoreError::EmptyInput)));
    assert!(matches!(
        detect_format(&[0xFF, 0xD8]),
        Err(CoreError::TruncatedInput)
    ));
    assert!(matches!(
        detect_format(&[0x89, 0x50, 0x4E]),
        Err(CoreError::TruncatedInput)
    ));
    assert!(matches!(
        detect_format(b"BM12345"),
        Err(CoreError::TruncatedInput)
    ));
    assert!(matches!(
        detect_format(b"GIF89a\x01\x00\x01\x00"),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let mut avif = Vec::new();
    avif.extend_from_slice(&20u32.to_be_bytes());
    avif.extend_from_slice(b"ftyp");
    avif.extend_from_slice(b"avif");
    avif.extend_from_slice(&0u32.to_be_bytes());
    avif.extend_from_slice(b"avif");
    assert!(matches!(
        detect_format(&avif),
        Err(CoreError::UnsupportedFormat(_))
    ));
}

// ============================================================================
// 2. Decode & Normalization Tests
// ============================================================================

#[test]
fn decode_16bit_png_grayscale_jpeg_cmyk_jpeg_and_bmp_to_all_targets() {
    // 16-bit RGB PNG (2x2)
    let rgb16_be: Vec<u8> = [
        65535u16, 0, 0, // red
        0, 65535, 0, // green
        0, 0, 65535, // blue
        32768, 32768, 32768, // mid-gray
    ]
    .iter()
    .flat_map(|v| v.to_be_bytes())
    .collect();
    let png16 = make_16bit_rgb_png(2, 2, &rgb16_be);
    let dec16 = decode_image(&png16, None).expect("16-bit PNG decode");
    assert_eq!((dec16.width, dec16.height), (2, 2));
    assert!(!dec16.has_alpha);
    assert_eq!(&dec16.pixels.as_bytes()[0..3], &[255, 0, 0]);

    // Grayscale JPEG (8x8)
    let gray_jpg = make_gray_jpeg(8, 8, &[200u8; 64]);
    let dec_gray = decode_image(&gray_jpg, None).expect("grayscale JPEG decode");
    assert_eq!((dec_gray.width, dec_gray.height), (8, 8));
    let px0 = &dec_gray.pixels.as_bytes()[0..3];
    assert!((i16::from(px0[0]) - 200).abs() <= 4);
    assert_eq!(px0[0], px0[1]);
    assert_eq!(px0[1], px0[2]);

    // Adobe APP14 CMYK JPEG (8x8 pure red — must NOT be inverted!)
    let cmyk_jpg = make_adobe_cmyk_red_jpeg();
    let dec_cmyk = decode_image(&cmyk_jpg, None).expect("CMYK JPEG decode");
    assert_eq!((dec_cmyk.width, dec_cmyk.height), (8, 8));
    let cmyk_px = &dec_cmyk.pixels.as_bytes()[0..3];
    assert!(
        cmyk_px[0] > 240 && cmyk_px[1] < 15 && cmyk_px[2] < 15,
        "Expected non-inverted pure red from Adobe CMYK JPEG, got {cmyk_px:?}"
    );

    // BMP (4x4)
    let bmp = make_bmp(4, 4, &[40u8, 120, 210].repeat(16));
    let dec_bmp = decode_image(&bmp, None).expect("BMP decode");
    assert_eq!(dec_bmp.format, InputFormat::Bmp);
    assert_eq!(&dec_bmp.pixels.as_bytes()[0..3], &[40, 120, 210]);

    // Re-encode all 4 decoded sources to JPEG, PNG, and WebP cleanly.
    for decoded in [&dec16, &dec_gray, &dec_cmyk, &dec_bmp] {
        for out_fmt in [OutputFormat::Jpeg, OutputFormat::Png, OutputFormat::Webp] {
            let settings = CompressionSettings {
                output_format: out_fmt,
                ..CompressionSettings::default()
            };
            let out = encode_image(decoded, &settings, ExecutionMode::LivePreview, None)
                .expect("encode should succeed");
            assert!(!out.bytes.is_empty());
        }
    }
}

#[test]
fn rgba_alpha_flattening_to_jpeg_matches_white_black_and_custom_backgrounds() {
    // 8x8 RGBA PNG: top-left quadrant fully transparent (0,0,0,0),
    // top-right semi-transparent red (255,0,0,128), bottom opaque green (0,255,0,255).
    let mut rgba = vec![0u8; 8 * 8 * 4];
    for y in 0..8usize {
        for x in 0..8usize {
            let i = (y * 8 + x) * 4;
            let px = if y < 4 && x < 4 {
                [0, 0, 0, 0]
            } else if y < 4 {
                [255, 0, 0, 128]
            } else {
                [0, 255, 0, 255]
            };
            rgba[i..i + 4].copy_from_slice(&px);
        }
    }
    let png_bytes = make_rgba_png(8, 8, &rgba);

    let cases = [
        (AlphaBackground::White, [255u8, 255, 255]),
        (AlphaBackground::Black, [0u8, 0, 0]),
        (
            AlphaBackground::Custom {
                r: 0x20,
                g: 0x80,
                b: 0xE0,
            },
            [0x20u8, 0x80, 0xE0],
        ),
    ];

    for (bg, expected_corner) in cases {
        let mut settings = CompressionSettings {
            preset: CompressionPreset::Custom,
            output_format: OutputFormat::Jpeg,
            ..CompressionSettings::default()
        };
        settings.jpeg = JpegSettings {
            quality: 100,
            progressive: false,
            subsampling: ChromaSubsampling::Yuv444,
            alpha_background: bg,
        };
        let out =
            compress_bytes(&png_bytes, &settings, ExecutionMode::Batch, None).expect("jpeg out");
        assert_eq!(out.output_format, TargetFormat::Jpeg);
        assert!(out.format_changed);

        let redecoded = decode_image(&out.bytes, None).expect("redecode flattened jpeg");
        let corner = &redecoded.pixels.as_bytes()[0..3];
        for c in 0..3 {
            assert!(
                (i16::from(corner[c]) - i16::from(expected_corner[c])).abs() <= 10,
                "bg={bg:?} channel {c}: got {:?}, expected {:?}",
                corner,
                expected_corner
            );
        }
    }
}

#[test]
fn exif_orientation_1_through_8_physically_rotates_and_normalizes_tag_to_1() {
    // 3x2 asymmetric RGB image (6 distinct pixels):
    // Row 0: [R, G, B]
    // Row 1: [Y, C, M]
    let r = [255u8, 0, 0];
    let g = [0u8, 255, 0];
    let b = [0u8, 0, 255];
    let y = [255u8, 255, 0];
    let c = [0u8, 255, 255];
    let m = [255u8, 0, 255];
    let base_rgb: Vec<u8> = [r, g, b, y, c, m].into_iter().flatten().collect();
    let base_png = make_rgb_png(3, 2, &base_rgb);

    // Expected (width, height, top_left_pixel) for each EXIF orientation 1..=8:
    let expected = [
        (1u16, 3u32, 2u32, r), // Identity
        (2, 3, 2, b),          // FlipH -> top-left becomes old top-right (B)
        (3, 3, 2, m),          // Rot180 -> top-left becomes old bottom-right (M)
        (4, 3, 2, y),          // FlipV -> top-left becomes old bottom-left (Y)
        (5, 2, 3, r),          // Transpose -> (0,0) stays R
        (6, 2, 3, y),          // Rot90CW -> old bottom-left (Y) moves to top-left
        (7, 2, 3, m),          // Transverse -> old bottom-right (M) moves to top-left
        (8, 2, 3, b),          // Rot270CW -> old top-right (B) moves to top-left
    ];

    for big_endian in [false, true] {
        for (orient, exp_w, exp_h, exp_tl) in expected {
            let exif = make_synthetic_exif(big_endian, orient, false);
            let meta = RawMetadata {
                exif: Some(exif),
                ..RawMetadata::default()
            };
            let with_exif = inject_metadata(TargetFormat::Png, base_png.clone(), &meta)
                .expect("inject exif into png");

            let decoded = decode_image(&with_exif, None).expect("decode oriented png");
            assert_eq!(
                (decoded.width, decoded.height),
                (exp_w, exp_h),
                "be={big_endian} orient={orient}"
            );
            assert_eq!(
                &decoded.pixels.as_bytes()[0..3],
                &exp_tl,
                "be={big_endian} orient={orient} top-left pixel mismatch"
            );

            // Re-encode with KeepAll and verify output EXIF Orientation is normalized to 1.
            let settings = CompressionSettings {
                output_format: OutputFormat::Png,
                metadata_mode: MetadataMode::KeepAll,
                ..CompressionSettings::default()
            };
            let out = encode_image(&decoded, &settings, ExecutionMode::LivePreview, None)
                .expect("reencode png");
            let out_meta = extract_metadata(InputFormat::Png, &out.bytes);
            let out_exif = out_meta.exif.expect("EXIF preserved in KeepAll");
            assert_eq!(
                read_exif_orientation(&out_exif),
                1,
                "output Orientation must be normalized to 1 (be={big_endian} orig={orient})"
            );
        }
    }
}

// ============================================================================
// 3. HEIC Tests
// ============================================================================

#[test]
fn heic_valid_decode_fallback_conversion_and_malformed_graceful_error() {
    // 1. Malformed HEIC header -> detected as HEIC, fails decode with typed CoreError (no panic).
    let mut bad_heic = Vec::new();
    bad_heic.extend_from_slice(&20u32.to_be_bytes());
    bad_heic.extend_from_slice(b"ftyp");
    bad_heic.extend_from_slice(b"heic");
    bad_heic.extend_from_slice(&0u32.to_be_bytes());
    bad_heic.extend_from_slice(b"heic");
    bad_heic.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    assert_eq!(detect_format(&bad_heic).unwrap(), InputFormat::Heic);
    assert!(matches!(
        decode_image(&bad_heic, None),
        Err(CoreError::Decode(_))
    ));

    // 2. Valid tiny 8x8 HEIC fixture (generated via pure-Rust `heifer::encode_rgb8` for self-contained test).
    let rgb = [30u8, 160, 220].repeat(8 * 8);
    let valid_heic =
        heifer::encode_rgb8(8, 8, &rgb, &heifer::EncodeOptions::default()).expect("encode heic");
    assert_eq!(detect_format(&valid_heic).unwrap(), InputFormat::Heic);

    let decoded = decode_image(&valid_heic, None).expect("decode valid HEIC");
    assert_eq!(decoded.format, InputFormat::Heic);
    assert_eq!((decoded.width, decoded.height), (8, 8));
    let px = &decoded.pixels.as_bytes()[0..3];
    assert!(
        (i16::from(px[0]) - 30).abs() <= 20
            && (i16::from(px[1]) - 160).abs() <= 20
            && (i16::from(px[2]) - 220).abs() <= 20,
        "unexpected decoded HEIC pixel {px:?}"
    );

    // 3. Default KeepOriginal fallback: HEIC -> JPEG.
    let default_settings = CompressionSettings::default();
    let out_jpg = compress_bytes(&valid_heic, &default_settings, ExecutionMode::Batch, None)
        .expect("HEIC -> JPEG");
    assert_eq!(out_jpg.output_format, TargetFormat::Jpeg);
    assert!(out_jpg.format_changed);
    assert_eq!(detect_format(&out_jpg.bytes).unwrap(), InputFormat::Jpeg);

    // 4. Configurable fallback: HEIC -> WebP.
    let custom_fallback = CompressionSettings {
        fallbacks: FormatFallbacks {
            heic: TargetFormat::Webp,
            bmp: TargetFormat::Jpeg,
        },
        ..CompressionSettings::default()
    };
    let out_webp = compress_bytes(&valid_heic, &custom_fallback, ExecutionMode::Batch, None)
        .expect("HEIC -> WebP");
    assert_eq!(out_webp.output_format, TargetFormat::Webp);
    assert_eq!(detect_format(&out_webp.bytes).unwrap(), InputFormat::Webp);
}

// ============================================================================
// 4. Preset Truth Table, LivePreview oxipng Skip, Lossy PNG, & WebP exact=1
// ============================================================================

#[test]
fn preset_truth_table_and_format_fallbacks_match_spec() {
    let mut s = CompressionSettings::default();
    assert_eq!(s.preset, CompressionPreset::Balanced);
    assert_eq!(s.output_format, OutputFormat::KeepOriginal);
    assert_eq!(s.metadata_mode, MetadataMode::StripGps);

    // KeepOriginal fallbacks
    assert_eq!(
        s.resolve_target_format(InputFormat::Jpeg),
        TargetFormat::Jpeg
    );
    assert_eq!(s.resolve_target_format(InputFormat::Png), TargetFormat::Png);
    assert_eq!(
        s.resolve_target_format(InputFormat::Webp),
        TargetFormat::Webp
    );
    assert_eq!(
        s.resolve_target_format(InputFormat::Heic),
        TargetFormat::Jpeg
    );
    assert_eq!(s.resolve_target_format(InputFormat::Bmp), TargetFormat::Png);

    // JPEG truth table
    s.preset = CompressionPreset::Quality;
    let jq = s.resolve_jpeg();
    assert_eq!(
        (jq.quality, jq.progressive, jq.subsampling),
        (90, true, ChromaSubsampling::Yuv444)
    );
    s.preset = CompressionPreset::Balanced;
    let jb = s.resolve_jpeg();
    assert_eq!(
        (jb.quality, jb.progressive, jb.subsampling),
        (82, true, ChromaSubsampling::Yuv420)
    );
    s.preset = CompressionPreset::Smallest;
    let js = s.resolve_jpeg();
    assert_eq!(
        (js.quality, js.progressive, js.subsampling),
        (68, true, ChromaSubsampling::Yuv420)
    );

    // PNG truth table + LivePreview ALWAYS skips oxipng
    for (preset, exp_lossy, exp_batch_level) in [
        (CompressionPreset::Quality, false, Some(2)),
        (CompressionPreset::Balanced, false, Some(4)),
        (CompressionPreset::Smallest, true, Some(2)),
    ] {
        s.preset = preset;
        let p_batch = s.resolve_png(ExecutionMode::Batch);
        let p_preview = s.resolve_png(ExecutionMode::LivePreview);
        assert_eq!(p_batch.lossy, exp_lossy);
        assert_eq!(p_batch.oxipng_level, exp_batch_level);
        assert_eq!(p_preview.oxipng_level, None);
    }

    // Custom PNG Fast skips oxipng even in Batch
    s.preset = CompressionPreset::Custom;
    s.png = PngSettings {
        lossy: false,
        effort: PngEffort::Fast,
        quality: 75,
        dithering: true,
    };
    assert_eq!(s.resolve_png(ExecutionMode::Batch).oxipng_level, None);

    // WebP truth table
    s.preset = CompressionPreset::Quality;
    let wq = s.resolve_webp();
    assert_eq!(
        (
            wq.quality,
            wq.effort,
            wq.smart_subsample,
            wq.alpha_quality,
            wq.lossless
        ),
        (90, 4, true, 100, false)
    );
    s.preset = CompressionPreset::Balanced;
    let wb = s.resolve_webp();
    assert_eq!(
        (
            wb.quality,
            wb.effort,
            wb.smart_subsample,
            wb.alpha_quality,
            wb.lossless
        ),
        (80, 4, true, 90, false)
    );
    s.preset = CompressionPreset::Smallest;
    let ws = s.resolve_webp();
    assert_eq!(
        (
            ws.quality,
            ws.effort,
            ws.smart_subsample,
            ws.alpha_quality,
            ws.lossless
        ),
        (65, 6, false, 80, false)
    );

    // Custom WebP lossless sets exact = true
    s.preset = CompressionPreset::Custom;
    s.webp = WebpSettings {
        lossless: true,
        quality: 100,
        effort: WebpEffort::Balanced,
    };
    let wl = s.resolve_webp();
    assert!(wl.lossless && wl.exact);
}

#[test]
fn lossy_png_uses_indexed_palette_and_lossless_webp_preserves_transparent_rgb_exact() {
    // 1. Lossy PNG (`Smallest`) encodes ColorType::Indexed with PLTE + tRNS.
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16u8 {
        for x in 0..16u8 {
            let alpha = if x < 8 { 128 } else { 255 };
            rgba.extend_from_slice(&[x * 16, y * 16, 120, alpha]);
        }
    }
    let src_png = make_rgba_png(16, 16, &rgba);
    let settings = CompressionSettings {
        preset: CompressionPreset::Smallest,
        output_format: OutputFormat::Png,
        ..CompressionSettings::default()
    };
    let out = compress_bytes(&src_png, &settings, ExecutionMode::LivePreview, None)
        .expect("lossy indexed png");
    let decoder = png::Decoder::new(Cursor::new(&out.bytes));
    let reader = decoder.read_info().expect("read indexed png header");
    assert_eq!(reader.info().color_type, png::ColorType::Indexed);
    assert!(reader.info().palette.is_some());
    assert!(reader.info().trns.is_some());

    // 2. Lossless WebP (`exact = 1`) preserves exact RGB values under alpha = 0!
    let transparent_rgb = [
        123u8, 45, 67, 0, // alpha = 0 with non-zero RGB
        200, 100, 50, 255, // opaque
        12, 34, 56, 0, // alpha = 0 with non-zero RGB
        255, 255, 255, 255,
    ];
    let src_exact_png = make_rgba_png(2, 2, &transparent_rgb);
    let webp_settings = CompressionSettings {
        preset: CompressionPreset::Custom,
        output_format: OutputFormat::Webp,
        webp: WebpSettings {
            lossless: true,
            quality: 100,
            effort: WebpEffort::Balanced,
        },
        ..CompressionSettings::default()
    };
    let out_webp = compress_bytes(&src_exact_png, &webp_settings, ExecutionMode::Batch, None)
        .expect("lossless webp");
    let decoded_webp = decode_image(&out_webp.bytes, None).expect("decode lossless webp");
    assert_eq!(
        decoded_webp.pixels,
        PixelBuffer::Rgba8(transparent_rgb.to_vec()),
        "lossless WebP with exact=1 must preserve RGB channels under alpha=0"
    );
}

// ============================================================================
// 5. ICC Color Profile Preservation Across All 3 Formats & All 3 Metadata Modes
// ============================================================================

#[test]
fn icc_profile_is_preserved_across_all_outputs_and_metadata_modes_including_oxipng() {
    let icc = make_synthetic_icc();
    let base_png = make_rgb_png(16, 16, &[80u8, 140, 200].repeat(16 * 16));
    let src_with_icc = inject_metadata(
        TargetFormat::Png,
        base_png,
        &RawMetadata {
            icc_profile: Some(icc.clone()),
            ..RawMetadata::default()
        },
    )
    .expect("inject synthetic ICC");

    for mode in [
        MetadataMode::StripGps,
        MetadataMode::StripAll,
        MetadataMode::KeepAll,
    ] {
        for (out_fmt, in_fmt) in [
            (OutputFormat::Jpeg, InputFormat::Jpeg),
            (OutputFormat::Png, InputFormat::Png),
            (OutputFormat::Webp, InputFormat::Webp),
        ] {
            let settings = CompressionSettings {
                preset: CompressionPreset::Balanced, // runs oxipng -o 4 on PNG in Batch mode!
                output_format: out_fmt,
                metadata_mode: mode,
                ..CompressionSettings::default()
            };
            let out = compress_bytes(&src_with_icc, &settings, ExecutionMode::Batch, None)
                .expect("compress with ICC");
            let extracted = extract_metadata(in_fmt, &out.bytes);
            assert_eq!(
                extracted.icc_profile.as_deref(),
                Some(icc.as_slice()),
                "ICC profile lost for format={out_fmt:?} metadata_mode={mode:?}"
            );

            // Also verify directly with `img-parts` container parsers.
            match out_fmt {
                OutputFormat::Jpeg => {
                    let j = Jpeg::from_bytes(Bytes::from(out.bytes)).unwrap();
                    assert_eq!(j.icc_profile().as_deref(), Some(icc.as_slice()));
                }
                OutputFormat::Png => {
                    let p = Png::from_bytes(Bytes::from(out.bytes)).unwrap();
                    assert_eq!(p.icc_profile().as_deref(), Some(icc.as_slice()));
                }
                OutputFormat::Webp => {
                    let w = WebP::from_bytes(Bytes::from(out.bytes)).unwrap();
                    assert_eq!(w.icc_profile().as_deref(), Some(icc.as_slice()));
                }
                OutputFormat::KeepOriginal => unreachable!(),
            }
        }
    }
}

// ============================================================================
// 6. Metadata Stripper Tests (II & MM TIFF IFD + XMP + Bounds Safety)
// ============================================================================

#[test]
fn metadata_stripper_handles_ii_and_mm_exif_xmp_and_all_three_modes() {
    let base_jpg = make_rgb_jpeg(8, 8, &[110u8, 150, 190].repeat(64));
    let icc = make_synthetic_icc();
    let xmp = make_synthetic_xmp();

    for big_endian in [false, true] {
        // Test defensive acceptance of optional leading `Exif\0\0` prefix.
        let mut exif_with_prefix = b"Exif\0\0".to_vec();
        exif_with_prefix.extend_from_slice(&make_synthetic_exif(big_endian, 6, true));

        let stripped_exif = strip_gps_from_exif(&exif_with_prefix).expect("strip_gps_from_exif");
        assert!(!stripped_exif.starts_with(b"Exif\0\0"));
        assert_eq!(read_exif_orientation(&stripped_exif), 1);

        // Parse stripped EXIF with kamadak-exif to verify Make/Model intact and GPS gone.
        let parsed = exif::Reader::new()
            .read_raw(stripped_exif.clone())
            .expect("kamadak-exif parses stripped TIFF");
        let make = parsed
            .get_field(exif::Tag::Make, exif::In::PRIMARY)
            .expect("Make preserved");
        assert!(make.display_value().to_string().contains("SquoziCam"));
        let model = parsed
            .get_field(exif::Tag::Model, exif::In::PRIMARY)
            .expect("Model preserved");
        assert!(model.display_value().to_string().contains("TestM1"));
        assert!(
            parsed
                .get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY)
                .is_none(),
            "GPSLatitudeRef must be removed"
        );
        assert!(
            parsed
                .get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)
                .is_none(),
            "GPSLatitude must be removed"
        );

        // Verify XMP GPS stripping keeps non-GPS tags intact.
        let stripped_xmp = strip_gps_from_xmp(&xmp);
        let stripped_xmp_str = std::str::from_utf8(&stripped_xmp).unwrap();
        assert!(!stripped_xmp_str.contains("exif:GPSLatitude"));
        assert!(!stripped_xmp_str.contains("exif:GPSLongitude"));
        assert!(!stripped_xmp_str.contains("exif:GPSAltitudeRef"));
        assert!(stripped_xmp_str.contains("<dc:creator>Squozi</dc:creator>"));
        assert!(stripped_xmp_str.contains(r#"dc:format="image/jpeg""#));

        // End-to-end JPEG round-trip across StripGps, StripAll, KeepAll.
        let src = inject_metadata(
            TargetFormat::Jpeg,
            base_jpg.clone(),
            &RawMetadata {
                exif: Some(exif_with_prefix),
                xmp: Some(xmp.clone()),
                iptc: Some(b"Photoshop 3.0\0test-iptc".to_vec()),
                icc_profile: Some(icc.clone()),
            },
        )
        .expect("inject all metadata");

        // StripGps
        let out_strip_gps = compress_bytes(
            &src,
            &CompressionSettings {
                metadata_mode: MetadataMode::StripGps,
                ..CompressionSettings::default()
            },
            ExecutionMode::Batch,
            None,
        )
        .expect("StripGps compress");
        let m_gps = extract_metadata(InputFormat::Jpeg, &out_strip_gps.bytes);
        assert_eq!(m_gps.icc_profile.as_deref(), Some(icc.as_slice()));
        let e_gps = m_gps.exif.expect("EXIF kept in StripGps");
        assert_eq!(read_exif_orientation(&e_gps), 1);
        let p_gps = exif::Reader::new().read_raw(e_gps).unwrap();
        assert!(
            p_gps
                .get_field(exif::Tag::Make, exif::In::PRIMARY)
                .is_some()
        );
        assert!(
            p_gps
                .get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)
                .is_none()
        );
        let x_gps = std::str::from_utf8(m_gps.xmp.as_deref().unwrap()).unwrap();
        assert!(!x_gps.contains("exif:GPS"));
        assert!(x_gps.contains("Squozi"));

        // StripAll
        let out_strip_all = compress_bytes(
            &src,
            &CompressionSettings {
                metadata_mode: MetadataMode::StripAll,
                ..CompressionSettings::default()
            },
            ExecutionMode::Batch,
            None,
        )
        .expect("StripAll compress");
        let m_all = extract_metadata(InputFormat::Jpeg, &out_strip_all.bytes);
        assert_eq!(m_all.icc_profile.as_deref(), Some(icc.as_slice()));
        assert!(m_all.exif.is_none());
        assert!(m_all.xmp.is_none());
        assert!(m_all.iptc.is_none());

        // KeepAll
        let out_keep_all = compress_bytes(
            &src,
            &CompressionSettings {
                metadata_mode: MetadataMode::KeepAll,
                ..CompressionSettings::default()
            },
            ExecutionMode::Batch,
            None,
        )
        .expect("KeepAll compress");
        let m_keep = extract_metadata(InputFormat::Jpeg, &out_keep_all.bytes);
        assert_eq!(m_keep.icc_profile.as_deref(), Some(icc.as_slice()));
        let e_keep = m_keep.exif.expect("EXIF kept in KeepAll");
        assert_eq!(read_exif_orientation(&e_keep), 1);
        let p_keep = exif::Reader::new().read_raw(e_keep).unwrap();
        assert!(
            p_keep
                .get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY)
                .is_some(),
            "GPS must be preserved in KeepAll (be={big_endian})"
        );
        let x_keep = std::str::from_utf8(m_keep.xmp.as_deref().unwrap()).unwrap();
        assert!(x_keep.contains("exif:GPSLatitude"));
    }
}

#[test]
fn malformed_tiff_offsets_return_error_without_panicking() {
    // Truncated TIFF header
    assert!(matches!(
        strip_gps_from_exif(b"II\x2A\x00"),
        Err(CoreError::Metadata(_))
    ));
    // IFD0 offset beyond buffer
    assert!(matches!(
        strip_gps_from_exif(b"II\x2A\x00\xFF\xFF\xFF\x7F"),
        Err(CoreError::Metadata(_))
    ));
    // Huge entry count exceeding buffer
    assert!(matches!(
        normalize_exif_orientation(b"MM\x00\x2A\x00\x00\x00\x08\xFF\xFF\x00\x00"),
        Err(CoreError::Metadata(_))
    ));
}

// ============================================================================
// 7. Cooperative Cancellation Test
// ============================================================================

#[test]
fn pre_signaled_cancellation_aborts_with_cancelled_error() {
    let png = make_rgb_png(8, 8, &[100u8; 8 * 8 * 3]);
    let cancel = AtomicBool::new(true);

    assert!(matches!(
        decode_image(&png, Some(&cancel)),
        Err(CoreError::Cancelled)
    ));

    let decoded = decode_image(&png, None).expect("decode without cancel");
    for fmt in [OutputFormat::Jpeg, OutputFormat::Png, OutputFormat::Webp] {
        let settings = CompressionSettings {
            output_format: fmt,
            ..CompressionSettings::default()
        };
        assert!(matches!(
            encode_image(&decoded, &settings, ExecutionMode::Batch, Some(&cancel)),
            Err(CoreError::Cancelled)
        ));
    }

    assert!(matches!(
        compress_bytes(
            &png,
            &CompressionSettings::default(),
            ExecutionMode::Batch,
            Some(&cancel)
        ),
        Err(CoreError::Cancelled)
    ));
}
