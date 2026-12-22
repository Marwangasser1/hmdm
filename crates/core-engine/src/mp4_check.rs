use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use thiserror::Error;

const MAX_BOX_STEPS: usize = 65_536;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum Mp4ValidationError {
    #[error("Empty media file (0 bytes)")]
    EmptyFile,
    #[error("Fragment only (moof/sidx without ftyp/moov) — not a complete playable video")]
    FragmentOnly,
    #[error("Truncated or incomplete MP4 file ({0})")]
    TruncatedOrIncomplete(String),
    #[error("Not a valid MP4 container (missing ftyp header)")]
    MissingFtyp,
    #[error("MP4 container missing moov metadata atom")]
    MissingMoov,
    #[error("I/O error while validating media: {0}")]
    Io(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ImageValidationError {
    #[error("Empty or truncated image file")]
    EmptyOrTooShort,
    #[error("Response is HTML/text instead of an image")]
    NotAnImage,
}

fn read_box_header(
    reader: &mut (impl Read + Seek),
    file_len: u64,
) -> io::Result<Option<(u64, [u8; 4], u64)>> {
    let pos = reader.stream_position()?;
    if pos >= file_len {
        return Ok(None);
    }
    if file_len - pos < 8 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "remaining bytes shorter than 8-byte MP4 box header",
        ));
    }
    let mut hdr = [0u8; 8];
    reader.read_exact(&mut hdr)?;
    let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
    let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
    let box_size = if size32 == 1 {
        if file_len - pos < 16 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "remaining bytes shorter than 16-byte extended MP4 box header",
            ));
        }
        let mut ext = [0u8; 8];
        reader.read_exact(&mut ext)?;
        let sz = u64::from_be_bytes(ext);
        if sz < 16 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "extended MP4 box size < 16",
            ));
        }
        sz
    } else if size32 == 0 {
        // Box extends to EOF.
        file_len - pos
    } else if size32 < 8 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "MP4 box size < 8",
        ));
    } else {
        size32
    };
    Ok(Some((pos, box_type, box_size)))
}

/// Walks top-level ISO-BMFF/MP4 box headers (O(boxes) — reads only a few KB even on multi-GB files).
/// Requires `ftyp` first, `moov` present anywhere, no bare `moof` without `moov`, and exact box-sum coverage.
pub fn validate_mp4_file(path: &Path) -> Result<(), Mp4ValidationError> {
    let mut file = File::open(path).map_err(|e| Mp4ValidationError::Io(e.to_string()))?;
    let file_len = file
        .metadata()
        .map_err(|e| Mp4ValidationError::Io(e.to_string()))?
        .len();
    if file_len == 0 {
        return Err(Mp4ValidationError::EmptyFile);
    }

    let mut seen_ftyp = false;
    let mut seen_moov = false;
    let mut seen_moof = false;
    let mut seen_sidx = false;
    let mut pos = 0u64;

    for step in 0..MAX_BOX_STEPS {
        if pos >= file_len {
            break;
        }
        file.seek(SeekFrom::Start(pos))
            .map_err(|e| Mp4ValidationError::Io(e.to_string()))?;
        let Some((_box_pos, btype, bsize)) = read_box_header(&mut file, file_len)
            .map_err(|e| Mp4ValidationError::TruncatedOrIncomplete(e.to_string()))?
        else {
            break;
        };

        if step == 0 {
            if btype == *b"moof" || btype == *b"sidx" || btype == *b"styp" {
                return Err(Mp4ValidationError::FragmentOnly);
            }
            if btype != *b"ftyp" {
                return Err(Mp4ValidationError::MissingFtyp);
            }
            seen_ftyp = true;
        }

        if btype == *b"moov" {
            seen_moov = true;
        } else if btype == *b"moof" {
            seen_moof = true;
            if !seen_moov {
                return Err(Mp4ValidationError::FragmentOnly);
            }
        } else if btype == *b"sidx" {
            seen_sidx = true;
        }

        let Some(next) = pos.checked_add(bsize) else {
            return Err(Mp4ValidationError::TruncatedOrIncomplete(
                "box offset overflow".to_string(),
            ));
        };
        if next > file_len {
            return Err(Mp4ValidationError::TruncatedOrIncomplete(format!(
                "box {:?} extends past EOF ({next} > {file_len})",
                std::str::from_utf8(&btype).unwrap_or("????")
            )));
        }
        pos = next;
    }

    if !seen_ftyp {
        return Err(Mp4ValidationError::MissingFtyp);
    }
    if seen_moof && !seen_moov {
        return Err(Mp4ValidationError::FragmentOnly);
    }
    if seen_sidx && !seen_moov {
        return Err(Mp4ValidationError::FragmentOnly);
    }
    if !seen_moov {
        return Err(Mp4ValidationError::MissingMoov);
    }
    if pos != file_len {
        return Err(Mp4ValidationError::TruncatedOrIncomplete(format!(
            "parsed {pos} bytes != file size {file_len}"
        )));
    }
    Ok(())
}

/// Fast defense-in-depth check used on HTTP `.mp4` downloads: catches bare DASH fragments
/// starting with `moof`/`sidx`/`styp` without rejecting synthetic non-MP4 byte fixtures in tests.
pub fn is_mp4_fragment_only(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if meta.len() < 8 {
        return false;
    }
    let mut hdr = [0u8; 8];
    if file.read_exact(&mut hdr).is_err() {
        return false;
    }
    let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
    if size32 != 1 && size32 != 0 && size32 < 8 {
        return false;
    }
    let btype = &hdr[4..8];
    btype == b"moof" || btype == b"sidx" || btype == b"styp"
}

/// Validates common raster image magic bytes (JPEG, PNG, GIF, WebP, AVIF/HEIF).
pub fn validate_image_magic(head: &[u8]) -> Result<(), ImageValidationError> {
    if head.len() < 4 {
        return Err(ImageValidationError::EmptyOrTooShort);
    }
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(()); // JPEG
    }
    if head.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Ok(()); // PNG
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Ok(()); // GIF
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Ok(()); // WebP
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        let brand = &head[8..12];
        if matches!(
            brand,
            b"avif" | b"avis" | b"heic" | b"heix" | b"hevc" | b"mif1"
        ) {
            return Ok(());
        }
    }
    Err(ImageValidationError::NotAnImage)
}

/// Defense-in-depth: strips DASH byte-range fragment parameters (`bytestart`/`byteend`)
/// on Meta CDN URLs (`*.fbcdn.net`, `*.cdninstagram.com`) while preserving auth params.
pub fn strip_meta_byte_range_params(raw_url: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(raw_url.trim()) else {
        return raw_url.to_string();
    };
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return raw_url.to_string();
    };
    let is_meta_cdn = host == "fbcdn.net"
        || host.ends_with(".fbcdn.net")
        || host == "cdninstagram.com"
        || host.ends_with(".cdninstagram.com");
    if !is_meta_cdn {
        return raw_url.to_string();
    }
    let has_range_param = parsed
        .query_pairs()
        .any(|(k, _)| k.eq_ignore_ascii_case("bytestart") || k.eq_ignore_ascii_case("byteend"));
    if !has_range_param {
        return raw_url.to_string();
    }
    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("bytestart") && !k.eq_ignore_ascii_case("byteend"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut ser = parsed.query_pairs_mut();
        ser.clear();
        for (k, v) in kept {
            ser.append_pair(&k, &v);
        }
    }
    if parsed.query() == Some("") {
        parsed.set_query(None);
    }
    parsed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn make_box(btype: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let total = (8 + payload.len()) as u32;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(btype);
        out.extend_from_slice(payload);
        out
    }

    fn make_ext_box(btype: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let total = (16 + payload.len()) as u64;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(btype);
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn write_temp(bytes: &[u8]) -> NamedTempFile {
        let mut f = NamedTempFile::new().expect("temp file");
        f.write_all(bytes).expect("write bytes");
        f.flush().expect("flush");
        f
    }

    #[test]
    fn validates_complete_mp4_with_ftyp_moov_and_mdat() {
        let mut data = make_box(b"ftyp", b"mp42\x00\x00\x00\x00mp42isom");
        data.extend(make_box(b"moov", b"mock_moov_atoms"));
        data.extend(make_box(b"mdat", b"video_payload_bytes"));
        let tmp = write_temp(&data);
        assert_eq!(validate_mp4_file(tmp.path()), Ok(()));
        assert!(!is_mp4_fragment_only(tmp.path()));
    }

    #[test]
    fn validates_moov_at_end_with_64bit_extended_mdat_box() {
        let mut data = make_box(b"ftyp", b"isom\x00\x00\x02\x00isom");
        data.extend(make_ext_box(b"mdat", b"0123456789abcdef"));
        data.extend(make_box(b"moov", b"tail_moov"));
        let tmp = write_temp(&data);
        assert_eq!(validate_mp4_file(tmp.path()), Ok(()));
    }

    #[test]
    fn rejects_bare_moof_and_sidx_fragments() {
        let moof = make_box(b"moof", b"mfhd_payload");
        let tmp_moof = write_temp(&moof);
        assert_eq!(
            validate_mp4_file(tmp_moof.path()),
            Err(Mp4ValidationError::FragmentOnly)
        );
        assert!(is_mp4_fragment_only(tmp_moof.path()));

        let sidx = make_box(b"sidx", b"segment_index_only");
        let tmp_sidx = write_temp(&sidx);
        assert_eq!(
            validate_mp4_file(tmp_sidx.path()),
            Err(Mp4ValidationError::FragmentOnly)
        );
        assert!(is_mp4_fragment_only(tmp_sidx.path()));
    }

    #[test]
    fn rejects_truncated_mp4_and_missing_moov() {
        let mut trunc = make_box(b"ftyp", b"mp42\x00\x00\x00\x00mp42isom");
        trunc.extend(make_box(b"moov", b"ok"));
        let mut bad_mdat = make_box(b"mdat", b"short");
        bad_mdat[0..4].copy_from_slice(&500u32.to_be_bytes());
        trunc.extend(bad_mdat);
        let tmp_trunc = write_temp(&trunc);
        assert!(matches!(
            validate_mp4_file(tmp_trunc.path()),
            Err(Mp4ValidationError::TruncatedOrIncomplete(_))
        ));

        let mut no_moov = make_box(b"ftyp", b"mp42\x00\x00\x00\x00mp42isom");
        no_moov.extend(make_box(b"mdat", b"only_data"));
        let tmp_no_moov = write_temp(&no_moov);
        assert_eq!(
            validate_mp4_file(tmp_no_moov.path()),
            Err(Mp4ValidationError::MissingMoov)
        );
    }

    #[test]
    fn validates_image_magic_bytes_and_rejects_html() {
        assert_eq!(validate_image_magic(&[0xFF, 0xD8, 0xFF, 0xE0]), Ok(()));
        assert_eq!(
            validate_image_magic(&[0x89, b'P', b'N', b'G', 0x0D]),
            Ok(())
        );
        assert_eq!(
            validate_image_magic(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
            Ok(())
        );
        assert_eq!(validate_image_magic(b"GIF89a\x01\x00"), Ok(()));
        assert_eq!(
            validate_image_magic(b"\x00\x00\x00\x18ftypavif\x00\x00"),
            Ok(())
        );
        assert_eq!(
            validate_image_magic(b"<!DOCTYPE html>"),
            Err(ImageValidationError::NotAnImage)
        );
        assert_eq!(
            validate_image_magic(b""),
            Err(ImageValidationError::EmptyOrTooShort)
        );
    }
}
