//! Metadata extraction, pure-Rust TIFF IFD (`II`/`MM`) GPS stripper & Orientation normalizer,
//! XMP `exif:GPS*` stripper, and `img-parts` container injection for JPEG, PNG, and WebP.

use std::io::Cursor;

use img_parts::jpeg::{Jpeg, JpegSegment, markers};
use img_parts::png::{Png, PngChunk};
use img_parts::riff::{RiffChunk, RiffContent};
use img_parts::webp::{CHUNK_XMP, WebP};
use img_parts::{Bytes, ImageEXIF, ImageICC};

use crate::error::CoreError;
use crate::presets::{InputFormat, MetadataMode, TargetFormat};

const EXIF_HEADER_PREFIX: &[u8] = b"Exif\0\0";
const JPEG_XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const JPEG_IPTC_PREFIX: &[u8] = b"Photoshop 3.0\0";
const PNG_XMP_KEYWORD: &[u8] = b"XML:com.adobe.xmp";

const TAG_ORIENTATION: u16 = 0x0112;
const TAG_GPS_IFD: u16 = 0x8825;

/// Extracted raw metadata payloads carried alongside a decoded image.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawMetadata {
    /// Raw TIFF EXIF bytes (starting with `II\x2A\0` or `MM\0\x2A`, without `Exif\0\0`).
    pub exif: Option<Vec<u8>>,
    /// Raw UTF-8 XMP XML packet bytes.
    pub xmp: Option<Vec<u8>>,
    /// Raw IPTC/Photoshop APP13 payload bytes.
    pub iptc: Option<Vec<u8>>,
    /// Raw uncompressed ICC color profile bytes.
    pub icc_profile: Option<Vec<u8>>,
}

/// Defensively strips an optional leading `Exif\0\0` prefix so callers always get raw TIFF bytes.
#[must_use]
pub fn strip_exif_prefix(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(EXIF_HEADER_PREFIX).unwrap_or(bytes)
}

/// Extracts raw `ICC`, `EXIF`, `XMP`, and `IPTC` metadata from container bytes.
pub fn extract_metadata(format: InputFormat, bytes: &[u8]) -> RawMetadata {
    match format {
        InputFormat::Jpeg => extract_jpeg_metadata(bytes),
        InputFormat::Png => extract_png_metadata(bytes),
        InputFormat::Webp => extract_webp_metadata(bytes),
        InputFormat::Heic => extract_heic_metadata(bytes),
        InputFormat::Bmp => RawMetadata::default(),
    }
}

fn extract_jpeg_metadata(bytes: &[u8]) -> RawMetadata {
    let Ok(jpeg) = Jpeg::from_bytes(Bytes::copy_from_slice(bytes)) else {
        return RawMetadata::default();
    };
    let exif = jpeg
        .exif()
        .map(|b| strip_exif_prefix(b.as_ref()).to_vec())
        .filter(|b| !b.is_empty());
    let icc_profile = jpeg
        .icc_profile()
        .map(|b| b.to_vec())
        .filter(|b| !b.is_empty());

    let mut xmp = None;
    let mut iptc = None;
    for seg in jpeg.segments() {
        let content = seg.contents();
        if seg.marker() == markers::APP1
            && xmp.is_none()
            && let Some(payload) = content.strip_prefix(JPEG_XMP_PREFIX)
            && !payload.is_empty()
        {
            xmp = Some(payload.to_vec());
        } else if seg.marker() == markers::APP13
            && iptc.is_none()
            && content.starts_with(JPEG_IPTC_PREFIX)
        {
            iptc = Some(content.to_vec());
        }
    }

    RawMetadata {
        exif,
        xmp,
        iptc,
        icc_profile,
    }
}

fn extract_png_metadata(bytes: &[u8]) -> RawMetadata {
    let Ok(png) = Png::from_bytes(Bytes::copy_from_slice(bytes)) else {
        return RawMetadata::default();
    };
    let exif = png
        .exif()
        .map(|b| strip_exif_prefix(b.as_ref()).to_vec())
        .filter(|b| !b.is_empty());
    let icc_profile = png
        .icc_profile()
        .map(|b| b.to_vec())
        .filter(|b| !b.is_empty());

    let mut xmp = None;
    for chunk in png.chunks() {
        if chunk.kind() == *b"iTXt"
            && xmp.is_none()
            && let Some(parsed) = parse_png_xmp_itxt(chunk.contents())
        {
            xmp = Some(parsed);
        }
    }

    RawMetadata {
        exif,
        xmp,
        iptc: None,
        icc_profile,
    }
}

fn parse_png_xmp_itxt(data: &[u8]) -> Option<Vec<u8>> {
    // Format: keyword \0 compression_flag(1) compression_method(1) language_tag \0 translated_keyword \0 text
    let nul = data.iter().position(|&b| b == 0)?;
    if &data[..nul] != PNG_XMP_KEYWORD {
        return None;
    }
    let rest = data.get(nul + 1..)?;
    let comp_flag = *rest.first()?;
    if comp_flag != 0 {
        return None;
    }
    // Skip compression_flag (1) + compression_method (1).
    let after_comp = rest.get(2..)?;
    let lang_nul = after_comp.iter().position(|&b| b == 0)?;
    let after_lang = after_comp.get(lang_nul + 1..)?;
    let trans_nul = after_lang.iter().position(|&b| b == 0)?;
    let payload = after_lang.get(trans_nul + 1..)?;
    if payload.is_empty() {
        None
    } else {
        Some(payload.to_vec())
    }
}

fn extract_webp_metadata(bytes: &[u8]) -> RawMetadata {
    let Ok(webp) = WebP::from_bytes(Bytes::copy_from_slice(bytes)) else {
        return RawMetadata::default();
    };
    let exif = webp
        .exif()
        .map(|b| strip_exif_prefix(b.as_ref()).to_vec())
        .filter(|b| !b.is_empty());
    let icc_profile = webp
        .icc_profile()
        .map(|b| b.to_vec())
        .filter(|b| !b.is_empty());
    let xmp = webp
        .chunk_by_id(CHUNK_XMP)
        .and_then(|c| c.content().data())
        .map(|b| b.to_vec())
        .filter(|b| !b.is_empty());

    RawMetadata {
        exif,
        xmp,
        iptc: None,
        icc_profile,
    }
}

fn extract_heic_metadata(bytes: &[u8]) -> RawMetadata {
    let Ok(meta) = heifer::read_metadata(bytes) else {
        return RawMetadata::default();
    };
    RawMetadata {
        exif: meta
            .exif
            .map(|b| strip_exif_prefix(&b).to_vec())
            .filter(|b| !b.is_empty()),
        xmp: meta.xmp.filter(|b| !b.is_empty()),
        iptc: meta.iptc.filter(|b| !b.is_empty()),
        icc_profile: meta.icc_profile.filter(|b| !b.is_empty()),
    }
}

/// Reads EXIF Orientation (`1..=8`) from raw EXIF/TIFF bytes using `kamadak-exif`
/// with a bounds-checked TIFF IFD0 fallback. Defaults to `1` if missing or unreadable.
#[must_use]
pub fn read_exif_orientation(exif_bytes: &[u8]) -> u16 {
    let raw = strip_exif_prefix(exif_bytes);
    if raw.len() < 8 {
        return 1;
    }

    if let Ok(parsed) = exif::Reader::new().read_raw(raw.to_vec())
        && let Some(field) = parsed.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        && let Some(val) = field.value.get_uint(0)
        && (1..=8).contains(&val)
    {
        return val as u16;
    }

    // Fallback: direct bounds-checked TIFF IFD0 lookup.
    read_tiff_orientation_direct(raw).unwrap_or(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TiffEndian {
    Little,
    Big,
}

impl TiffEndian {
    fn from_header(tiff: &[u8]) -> Result<Self, CoreError> {
        if tiff.len() < 8 {
            return Err(CoreError::Metadata(
                "TIFF header truncated (expected at least 8 bytes)".into(),
            ));
        }
        match &tiff[0..4] {
            [b'I', b'I', 0x2A, 0x00] => Ok(Self::Little),
            [b'M', b'M', 0x00, 0x2A] => Ok(Self::Big),
            _ => Err(CoreError::Metadata(
                "invalid TIFF byte-order or magic header".into(),
            )),
        }
    }

    #[inline]
    fn read_u16(self, bytes: &[u8]) -> Option<u16> {
        let arr: [u8; 2] = bytes.get(0..2)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(arr),
            Self::Big => u16::from_be_bytes(arr),
        })
    }

    #[inline]
    fn read_u32(self, bytes: &[u8]) -> Option<u32> {
        let arr: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(arr),
            Self::Big => u32::from_be_bytes(arr),
        })
    }

    #[inline]
    fn write_u16(self, dst: &mut [u8], value: u16) -> Result<(), CoreError> {
        let target = dst
            .get_mut(0..2)
            .ok_or_else(|| CoreError::Metadata("TIFF write_u16 out of bounds".into()))?;
        let bytes = match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        };
        target.copy_from_slice(&bytes);
        Ok(())
    }

    /// Encodes a single `SHORT` value (`1`) left-aligned inside a 4-byte TIFF value field:
    /// `01 00 00 00` for Little-Endian (`II`) and `00 01 00 00` for Big-Endian (`MM`).
    #[inline]
    fn encode_short_in_4bytes(self, value: u16) -> [u8; 4] {
        match self {
            Self::Little => {
                let b = value.to_le_bytes();
                [b[0], b[1], 0, 0]
            }
            Self::Big => {
                let b = value.to_be_bytes();
                [b[0], b[1], 0, 0]
            }
        }
    }
}

/// Byte size of one element for a standard TIFF field type (`1..=12`).
const fn tiff_type_size(field_type: u16) -> Option<usize> {
    match field_type {
        1 | 2 | 6 | 7 => Some(1), // BYTE, ASCII, SBYTE, UNDEFINED
        3 | 8 => Some(2),         // SHORT, SSHORT
        4 | 9 | 11 => Some(4),    // LONG, SLONG, FLOAT
        5 | 10 | 12 => Some(8),   // RATIONAL, SRATIONAL, DOUBLE
        _ => None,
    }
}

fn parse_ifd0_bounds(tiff: &[u8]) -> Result<(TiffEndian, usize, usize), CoreError> {
    let endian = TiffEndian::from_header(tiff)?;
    let ifd0_offset = endian
        .read_u32(&tiff[4..8])
        .ok_or_else(|| CoreError::Metadata("failed to read TIFF IFD0 offset".into()))?
        as usize;

    if ifd0_offset < 8
        || ifd0_offset
            .checked_add(2)
            .is_none_or(|end| end > tiff.len())
    {
        return Err(CoreError::Metadata(format!(
            "TIFF IFD0 offset {ifd0_offset} out of bounds (len={})",
            tiff.len()
        )));
    }

    let entry_count = endian
        .read_u16(&tiff[ifd0_offset..ifd0_offset + 2])
        .ok_or_else(|| CoreError::Metadata("failed to read TIFF IFD0 entry count".into()))?
        as usize;

    let entries_bytes = entry_count
        .checked_mul(12)
        .ok_or_else(|| CoreError::Metadata("TIFF IFD0 entry count overflow".into()))?;
    let ifd0_end = ifd0_offset
        .checked_add(2)
        .and_then(|v| v.checked_add(entries_bytes))
        .and_then(|v| v.checked_add(4))
        .ok_or_else(|| CoreError::Metadata("TIFF IFD0 end offset overflow".into()))?;

    if ifd0_end > tiff.len() {
        return Err(CoreError::Metadata(format!(
            "TIFF IFD0 table extends past buffer (end={ifd0_end}, len={})",
            tiff.len()
        )));
    }

    Ok((endian, ifd0_offset, entry_count))
}

fn read_tiff_orientation_direct(tiff: &[u8]) -> Option<u16> {
    let (endian, ifd0_offset, entry_count) = parse_ifd0_bounds(tiff).ok()?;
    for i in 0..entry_count {
        let entry_start = ifd0_offset + 2 + i * 12;
        let tag = endian.read_u16(&tiff[entry_start..entry_start + 2])?;
        if tag == TAG_ORIENTATION {
            let val = endian.read_u16(&tiff[entry_start + 8..entry_start + 10])?;
            if (1..=8).contains(&val) {
                return Some(val);
            }
        }
    }
    None
}

/// Rewrites EXIF `Orientation` (`0x0112`) to `1` (left-aligned inside the 4-byte value field)
/// in both Little-Endian (`II`) and Big-Endian (`MM`) TIFF blocks without shifting offsets.
///
/// Accepts optional leading `Exif\0\0` and returns raw TIFF bytes.
pub fn normalize_exif_orientation(exif_bytes: &[u8]) -> Result<Vec<u8>, CoreError> {
    let raw = strip_exif_prefix(exif_bytes);
    let (endian, ifd0_offset, entry_count) = parse_ifd0_bounds(raw)?;
    let mut out = raw.to_vec();

    for i in 0..entry_count {
        let entry_start = ifd0_offset + 2 + i * 12;
        let tag = endian
            .read_u16(&out[entry_start..entry_start + 2])
            .ok_or_else(|| CoreError::Metadata("failed to read IFD0 tag".into()))?;
        if tag == TAG_ORIENTATION {
            let encoded = endian.encode_short_in_4bytes(1);
            out[entry_start + 8..entry_start + 12].copy_from_slice(&encoded);
        }
    }

    Ok(out)
}

/// Strips the GPS IFD pointer (`0x8825`) and zeroes its GPS IFD table & out-of-line GPS values
/// in both Little-Endian (`II`) and Big-Endian (`MM`) TIFF blocks, while also normalizing
/// `Orientation` (`0x0112`) to `1`.
///
/// Shifts remaining IFD0 entries left by 12 bytes, copies `next_ifd_offset` to the new end,
/// decrements the IFD0 entry count, and zero-fills the vacated 12 bytes without truncating the
/// buffer so all existing TIFF offsets (SubIFD, `Make`/`Model`, MakerNotes) remain valid.
pub fn strip_gps_from_exif(exif_bytes: &[u8]) -> Result<Vec<u8>, CoreError> {
    let raw = strip_exif_prefix(exif_bytes);
    let (endian, ifd0_offset, mut entry_count) = parse_ifd0_bounds(raw)?;
    let mut out = raw.to_vec();

    let mut i = 0usize;
    while i < entry_count {
        let entry_start = ifd0_offset + 2 + i * 12;
        let tag = endian
            .read_u16(&out[entry_start..entry_start + 2])
            .ok_or_else(|| CoreError::Metadata("failed to read IFD0 tag".into()))?;

        if tag == TAG_ORIENTATION {
            let encoded = endian.encode_short_in_4bytes(1);
            out[entry_start + 8..entry_start + 12].copy_from_slice(&encoded);
            i += 1;
        } else if tag == TAG_GPS_IFD {
            // 1. Read GPS IFD offset and safely zero GPS IFD table + out-of-line GPS tag payloads.
            let gps_offset = endian
                .read_u32(&out[entry_start + 8..entry_start + 12])
                .unwrap_or(0) as usize;
            let ifd0_end = ifd0_offset + 2 + entry_count * 12 + 4;
            zero_gps_ifd_safely(&mut out, endian, gps_offset, ifd0_offset, ifd0_end);

            // 2. Shift remaining IFD0 entries + 4-byte next_ifd_offset left by 12 bytes.
            let src_start = entry_start + 12;
            let src_end = ifd0_offset + 2 + entry_count * 12 + 4;
            out.copy_within(src_start..src_end, entry_start);

            // 3. Zero-fill the vacated 12 bytes at the old end (do NOT truncate buffer).
            let vacated_start = src_end - 12;
            out[vacated_start..src_end].fill(0);

            // 4. Decrement IFD0 entry count.
            entry_count -= 1;
            endian.write_u16(&mut out[ifd0_offset..ifd0_offset + 2], entry_count as u16)?;
            // Do not increment `i` so we inspect the shifted-in entry at index `i`.
        } else {
            i += 1;
        }
    }

    Ok(out)
}

/// Bounds-checked zeroing of a GPS IFD and its out-of-line value payloads.
/// Never touches the TIFF header (`0..8`) or IFD0 (`ifd0_start..ifd0_end`).
fn zero_gps_ifd_safely(
    buf: &mut [u8],
    endian: TiffEndian,
    gps_offset: usize,
    ifd0_start: usize,
    ifd0_end: usize,
) {
    if gps_offset < 8 || gps_offset.checked_add(2).is_none_or(|e| e > buf.len()) {
        return;
    }
    let Some(gps_count) = endian.read_u16(&buf[gps_offset..gps_offset + 2]) else {
        return;
    };
    let gps_count = gps_count as usize;
    let Some(gps_table_end) = gps_count
        .checked_mul(12)
        .and_then(|n| gps_offset.checked_add(2)?.checked_add(n)?.checked_add(4))
    else {
        return;
    };
    if gps_table_end > buf.len() {
        return;
    }
    // Never overwrite IFD0 if a corrupt file points GPS IFD into IFD0.
    if ranges_overlap(gps_offset, gps_table_end, ifd0_start, ifd0_end) {
        return;
    }

    // Collect out-of-line GPS value ranges first, then zero them if safe.
    let mut value_ranges: Vec<(usize, usize)> = Vec::new();
    for idx in 0..gps_count {
        let entry = gps_offset + 2 + idx * 12;
        let Some(field_type) = endian.read_u16(&buf[entry + 2..entry + 4]) else {
            continue;
        };
        let Some(count) = endian.read_u32(&buf[entry + 4..entry + 8]) else {
            continue;
        };
        let Some(elem_size) = tiff_type_size(field_type) else {
            continue;
        };
        let Some(total_bytes) = (count as usize).checked_mul(elem_size) else {
            continue;
        };
        if total_bytes > 4
            && let Some(val_off) = endian.read_u32(&buf[entry + 8..entry + 12])
        {
            let start = val_off as usize;
            if let Some(end) = start.checked_add(total_bytes)
                && start >= 8
                && end <= buf.len()
                && !ranges_overlap(start, end, ifd0_start, ifd0_end)
            {
                value_ranges.push((start, end));
            }
        }
    }

    for (start, end) in value_ranges {
        buf[start..end].fill(0);
    }
    buf[gps_offset..gps_table_end].fill(0);
}

#[inline]
const fn ranges_overlap(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    a_start < b_end && b_start < a_end
}

/// Strips `exif:GPS*` XML elements and attributes from an XMP packet without corrupting
/// any remaining XMP tags or namespaces.
#[must_use]
pub fn strip_gps_from_xmp(xmp_bytes: &[u8]) -> Vec<u8> {
    let Ok(input) = std::str::from_utf8(xmp_bytes) else {
        return xmp_bytes.to_vec();
    };

    let without_elements = strip_xmp_gps_elements(input);
    let without_attrs = strip_xmp_gps_attributes(&without_elements);
    without_attrs.into_bytes()
}

fn strip_xmp_gps_elements(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;

    while let Some(rel_pos) = input[cursor..].find("<exif:GPS") {
        let start = cursor + rel_pos;
        out.push_str(&input[cursor..start]);

        // Extract tag name (`exif:GPS...`) up to whitespace, `/`, or `>`.
        let name_start = start + 1;
        let name_len = input[name_start..]
            .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .unwrap_or(input.len() - name_start);
        let tag_name = &input[name_start..name_start + name_len];

        // Find end of opening tag `>`.
        let Some(open_end_rel) = input[start..].find('>') else {
            // Malformed unclosed tag: stop stripping to avoid corrupting tail.
            out.push_str(&input[start..]);
            return out;
        };
        let open_end = start + open_end_rel;

        if open_end > start && input.as_bytes()[open_end - 1] == b'/' {
            // Self-closing `<exif:GPS.../>`.
            cursor = open_end + 1;
            continue;
        }

        // Paired `<exif:GPS...>...</exif:GPS...>`.
        let close_tag = format!("</{tag_name}>");
        if let Some(close_rel) = input[open_end + 1..].find(&close_tag) {
            cursor = open_end + 1 + close_rel + close_tag.len();
        } else {
            // Unclosed element: drop just the opening tag rather than losing trailing XML.
            cursor = open_end + 1;
        }
    }

    out.push_str(&input[cursor..]);
    out
}

fn strip_xmp_gps_attributes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut cursor = 0usize;

    while let Some(rel_pos) = input[cursor..].find("exif:GPS") {
        let attr_start = cursor + rel_pos;
        // Verify this is an attribute (preceded by ASCII whitespace, not `<` or `</`).
        let preceded_by_ws = attr_start > 0 && bytes[attr_start - 1].is_ascii_whitespace();
        if !preceded_by_ws {
            let next = attr_start + "exif:GPS".len();
            out.push_str(&input[cursor..next]);
            cursor = next;
            continue;
        }

        // Find `=` after attribute name.
        let mut idx = attr_start + "exif:GPS".len();
        while idx < bytes.len()
            && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_' || bytes[idx] == b'-')
        {
            idx += 1;
        }
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= bytes.len() || bytes[idx] != b'=' {
            out.push_str(&input[cursor..idx]);
            cursor = idx;
            continue;
        }
        idx += 1;
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= bytes.len() || (bytes[idx] != b'"' && bytes[idx] != b'\'') {
            out.push_str(&input[cursor..idx]);
            cursor = idx;
            continue;
        }
        let quote = bytes[idx];
        idx += 1;
        while idx < bytes.len() && bytes[idx] != quote {
            idx += 1;
        }
        if idx >= bytes.len() {
            out.push_str(&input[cursor..]);
            return out;
        }
        // Include closing quote; trim the single leading space before the attribute.
        let copy_end = attr_start - 1;
        out.push_str(&input[cursor..copy_end]);
        cursor = idx + 1;
    }

    out.push_str(&input[cursor..]);
    out
}

/// Applies the configured [`MetadataMode`] to [`RawMetadata`].
///
/// - ICC profile is ALWAYS preserved across all 3 modes.
/// - `StripGps`: removes GPS IFD (`0x8825`) + `exif:GPS*` XMP, normalizes `Orientation = 1`,
///   retains remaining EXIF/XMP/IPTC.
/// - `StripAll`: drops EXIF, XMP, and IPTC.
/// - `KeepAll`: retains EXIF (with `Orientation = 1`), XMP, and IPTC.
pub fn process_metadata(raw: &RawMetadata, mode: MetadataMode) -> Result<RawMetadata, CoreError> {
    let icc_profile = raw.icc_profile.clone();

    match mode {
        MetadataMode::StripAll => Ok(RawMetadata {
            exif: None,
            xmp: None,
            iptc: None,
            icc_profile,
        }),
        MetadataMode::StripGps => {
            let exif = match &raw.exif {
                Some(bytes) => Some(strip_gps_from_exif(bytes)?),
                None => None,
            };
            let xmp = raw.xmp.as_deref().map(strip_gps_from_xmp);
            Ok(RawMetadata {
                exif,
                xmp,
                iptc: raw.iptc.clone(),
                icc_profile,
            })
        }
        MetadataMode::KeepAll => {
            let exif = match &raw.exif {
                Some(bytes) => Some(normalize_exif_orientation(bytes)?),
                None => None,
            };
            Ok(RawMetadata {
                exif,
                xmp: raw.xmp.clone(),
                iptc: raw.iptc.clone(),
                icc_profile,
            })
        }
    }
}

/// Injects processed [`RawMetadata`] into an encoded JPEG, PNG, or WebP container using `img-parts`.
pub fn inject_metadata(
    format: TargetFormat,
    encoded_bytes: Vec<u8>,
    meta: &RawMetadata,
) -> Result<Vec<u8>, CoreError> {
    let has_any = meta.icc_profile.is_some()
        || meta.exif.is_some()
        || meta.xmp.is_some()
        || meta.iptc.is_some();
    if !has_any {
        return Ok(encoded_bytes);
    }

    match format {
        TargetFormat::Jpeg => inject_jpeg_metadata(encoded_bytes, meta),
        TargetFormat::Png => inject_png_metadata(encoded_bytes, meta),
        TargetFormat::Webp => inject_webp_metadata(encoded_bytes, meta),
    }
}

fn inject_jpeg_metadata(encoded_bytes: Vec<u8>, meta: &RawMetadata) -> Result<Vec<u8>, CoreError> {
    let mut jpeg = Jpeg::from_bytes(Bytes::from(encoded_bytes))
        .map_err(|e| CoreError::Metadata(format!("failed to parse encoded JPEG container: {e}")))?;

    jpeg.set_icc_profile(meta.icc_profile.clone().map(Bytes::from));
    jpeg.set_exif(
        meta.exif
            .as_deref()
            .map(|b| Bytes::copy_from_slice(strip_exif_prefix(b))),
    );

    if let Some(xmp) = &meta.xmp {
        let mut payload = Vec::with_capacity(JPEG_XMP_PREFIX.len() + xmp.len());
        payload.extend_from_slice(JPEG_XMP_PREFIX);
        payload.extend_from_slice(xmp);
        let seg = JpegSegment::new_with_contents(markers::APP1, Bytes::from(payload));
        let insert_idx = jpeg.segments().len().min(1);
        jpeg.segments_mut().insert(insert_idx, seg);
    }

    if let Some(iptc) = &meta.iptc {
        let seg = JpegSegment::new_with_contents(markers::APP13, Bytes::copy_from_slice(iptc));
        let insert_idx = jpeg.segments().len().min(1);
        jpeg.segments_mut().insert(insert_idx, seg);
    }

    let mut out = Cursor::new(Vec::new());
    jpeg.encoder()
        .write_to(&mut out)
        .map_err(|e| CoreError::Metadata(format!("failed to write JPEG metadata: {e}")))?;
    Ok(out.into_inner())
}

fn inject_png_metadata(encoded_bytes: Vec<u8>, meta: &RawMetadata) -> Result<Vec<u8>, CoreError> {
    let mut png = Png::from_bytes(Bytes::from(encoded_bytes))
        .map_err(|e| CoreError::Metadata(format!("failed to parse encoded PNG container: {e}")))?;

    png.set_icc_profile(meta.icc_profile.clone().map(Bytes::from));
    png.set_exif(
        meta.exif
            .as_deref()
            .map(|b| Bytes::copy_from_slice(strip_exif_prefix(b))),
    );

    if let Some(xmp) = &meta.xmp {
        // iTXt chunk: "XML:com.adobe.xmp\0" + comp_flag(0) + comp_method(0) + lang(\0) + trans(\0) + xmp
        let mut payload = Vec::with_capacity(PNG_XMP_KEYWORD.len() + 5 + xmp.len());
        payload.extend_from_slice(PNG_XMP_KEYWORD);
        payload.extend_from_slice(&[0, 0, 0, 0, 0]);
        payload.extend_from_slice(xmp);
        let chunk = PngChunk::new(*b"iTXt", Bytes::from(payload));
        let insert_idx = png
            .chunks()
            .iter()
            .position(|c| c.kind() == *b"IDAT")
            .unwrap_or_else(|| png.chunks().len().saturating_sub(1));
        png.chunks_mut().insert(insert_idx, chunk);
    }

    let mut out = Cursor::new(Vec::new());
    png.encoder()
        .write_to(&mut out)
        .map_err(|e| CoreError::Metadata(format!("failed to write PNG metadata: {e}")))?;
    Ok(out.into_inner())
}

fn inject_webp_metadata(encoded_bytes: Vec<u8>, meta: &RawMetadata) -> Result<Vec<u8>, CoreError> {
    let mut webp = WebP::from_bytes(Bytes::from(encoded_bytes))
        .map_err(|e| CoreError::Metadata(format!("failed to parse encoded WebP container: {e}")))?;

    // Insert XMP chunk first so subsequent `set_icc_profile`/`set_exif` calls update VP8X flags
    // including the XMP flag (`0x04`).
    if let Some(xmp) = &meta.xmp {
        webp.chunks_mut().retain(|c| c.id() != CHUNK_XMP);
        webp.chunks_mut().push(RiffChunk::new(
            CHUNK_XMP,
            RiffContent::Data(Bytes::copy_from_slice(xmp)),
        ));
    }

    webp.set_icc_profile(meta.icc_profile.clone().map(Bytes::from));
    webp.set_exif(
        meta.exif
            .as_deref()
            .map(|b| Bytes::copy_from_slice(strip_exif_prefix(b))),
    );

    let mut out = Cursor::new(Vec::new());
    webp.encoder()
        .write_to(&mut out)
        .map_err(|e| CoreError::Metadata(format!("failed to write WebP metadata: {e}")))?;
    Ok(out.into_inner())
}
