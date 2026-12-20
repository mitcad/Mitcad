// SPDX-License-Identifier: MIT
//! A JPEG-coded TIFF image (compression 7, mitcad#5332) as one JPEG
//! stream, which a PDF holds as it is (`DCTDecode`).
//!
//! Each strip is a JPEG stream of its own, its tables usually left out
//! into the file's `JPEGTables` (a stream of tables alone). One strip is
//! the tables and the strip joined. Strips of one sequential scan each are
//! joined without decoding them: the frame header's height made the
//! image's, and a restart marker between the strips. A restart resets
//! what the coding carries from one block to the next and starts on a
//! byte, which is just where each strip starts, so the restart interval
//! is a strip's blocks (a divisor of them when the strips have restarts of
//! their own; their markers numbered on). This needs each strip but the
//! last to be a whole number of block rows high (as the TIFF format asks)
//! and the strips' headers to be the same but for their heights.
//!
//! Tiles side by side cannot be joined so: a scan runs across the whole
//! image's width. Each tile (and each strip of strips that cannot be
//! joined) is made a JPEG stream of its own ([`single`], mitcad#5349), which
//! the PDF writer draws in its cell of the image.

/// What the TIFF reader passes on: a JPEG stream, its size and its
/// colours.
pub(crate) struct Joined {
    /// The frame's colour components (1, 3 or 4).
    pub components: u8,
    /// The colour transform of the stream's Adobe marker (0 none, 1
    /// YCbCr, 2 YCCK), None without the marker (mitcad#5349).
    pub adobe: Option<u8>,
    /// The frame's size in pixels.
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

const BROKEN: &str = "the TIFF image's JPEG data is broken";

/// A JPEG stream's marker segments up to its first scan, that scan's
/// header and coded data, and what follows the coded data.
struct Parsed<'a> {
    /// Each segment's marker and its contents (its length left out).
    segments: Vec<(u8, &'a [u8])>,
    scan_header: &'a [u8],
    coded: &'a [u8],
    after: &'a [u8],
}

/// A marker that stands alone, without a length.
fn standalone(marker: u8) -> bool {
    matches!(marker, 0x01 | 0xd0..=0xd8)
}

/// A frame header's marker (SOF0 to SOF15 but DHT, JPG and DAC).
fn is_frame(marker: u8) -> bool {
    (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc)
}

/// A JPEG stream from its start of image: its segments up to its first
/// scan (none for a stream of tables, which ends before one).
fn parse(stream: &[u8]) -> Result<Parsed<'_>, String> {
    if !stream.starts_with(&[0xff, 0xd8]) {
        return Err(BROKEN.to_owned());
    }
    let mut segments = Vec::new();
    let mut at = 2;
    loop {
        if at + 2 > stream.len() {
            // A stream of tables may end without its end of image.
            return Ok(Parsed {
                segments,
                scan_header: &[],
                coded: &[],
                after: &[],
            });
        }
        if stream[at] != 0xff {
            return Err(BROKEN.to_owned());
        }
        let marker = stream[at + 1];
        if marker == 0xff {
            at += 1;
            continue;
        }
        if standalone(marker) {
            at += 2;
            continue;
        }
        if marker == 0xd9 {
            return Ok(Parsed {
                segments,
                scan_header: &[],
                coded: &[],
                after: &stream[at..],
            });
        }
        let length = stream
            .get(at + 2..at + 4)
            .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
            .filter(|l| *l >= 2)
            .ok_or(BROKEN)?;
        let contents = stream.get(at + 4..at + 2 + length).ok_or(BROKEN)?;
        at += 2 + length;
        if marker == 0xda {
            // The coded data: up to a marker other than a restart (a 0xff
            // byte of the data is followed by a zero).
            let mut end = at;
            while end + 1 < stream.len() {
                if stream[end] == 0xff {
                    let next = stream[end + 1];
                    if next != 0 && !(0xd0..=0xd7).contains(&next) {
                        break;
                    }
                    end += 2;
                } else {
                    end += 1;
                }
            }
            if end + 1 >= stream.len() {
                end = stream.len();
            }
            return Ok(Parsed {
                segments,
                scan_header: contents,
                coded: &stream[at..end],
                after: &stream[end..],
            });
        }
        segments.push((marker, contents));
    }
}

/// A segment written with its marker and length.
fn put_segment(out: &mut Vec<u8>, marker: u8, contents: &[u8]) {
    out.extend([0xff, marker]);
    out.extend(((contents.len() + 2) as u16).to_be_bytes());
    out.extend(contents);
}

/// A frame header's size of a block row and column in pixels (8 for one
/// component, else 8 times the largest sampling factors) and its
/// components.
fn frame_blocks(frame: &[u8]) -> Result<(usize, usize, u8), String> {
    let components = *frame.get(5).ok_or(BROKEN)?;
    let all = frame
        .get(6..6 + 3 * usize::from(components))
        .ok_or(BROKEN)?;
    if components == 1 {
        return Ok((8, 8, 1));
    }
    let (mut h, mut v) = (1usize, 1usize);
    for c in all.as_chunks::<3>().0 {
        h = h.max(usize::from(c[1] >> 4));
        v = v.max(usize::from(c[1] & 0x0f));
    }
    Ok((8 * h, 8 * v, components))
}

/// The segments of the file's `JPEGTables` (none when it is empty).
fn table_segments(tables: &[u8]) -> Result<Vec<(u8, &[u8])>, String> {
    if tables.is_empty() {
        Ok(Vec::new())
    } else {
        Ok(parse(tables)?.segments)
    }
}

/// A stream's frame header: its marker and contents.
fn frame_of<'a>(parsed: &Parsed<'a>) -> Result<(u8, &'a [u8]), String> {
    parsed
        .segments
        .iter()
        .find(|(m, _)| is_frame(*m))
        .copied()
        .ok_or_else(|| "the TIFF image's JPEG data has no frame header".to_owned())
}

/// A frame header's width and height in pixels.
fn frame_size(frame: &[u8]) -> Result<(usize, usize), String> {
    let at = |k: usize| {
        frame
            .get(k..k + 2)
            .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
            .ok_or(BROKEN)
    };
    Ok((at(3)?, at(1)?))
}

/// The colour transform of an Adobe marker (APP14) among the segments:
/// its byte after "Adobe", a version and two flags (0 when the marker is
/// cut short); None without the marker.
fn adobe_of(segments: &[(u8, &[u8])]) -> Option<u8> {
    segments
        .iter()
        .find(|(m, c)| *m == 0xee && c.starts_with(b"Adobe"))
        .map(|(_, c)| c.get(11).copied().unwrap_or(0))
}

/// One strip or tile (`stream`) with the file's `JPEGTables` (`tables`,
/// empty without them) as a JPEG stream of its own (mitcad#5349): the
/// tables after its start of image, then its own segments and data.
pub(crate) fn single(tables: &[u8], stream: &[u8]) -> Result<Joined, String> {
    let table_segments = table_segments(tables)?;
    let parsed = parse(stream)?;
    let frame = frame_of(&parsed)?;
    let (_, _, components) = frame_blocks(frame.1)?;
    let (width, height) = frame_size(frame.1)?;
    if width == 0 || height == 0 || parsed.scan_header.is_empty() {
        return Err(BROKEN.to_owned());
    }
    Ok(Joined {
        components,
        adobe: adobe_of(&parsed.segments).or_else(|| adobe_of(&table_segments)),
        width,
        height,
        data: with_tables(&table_segments, stream),
    })
}

/// A stream with the tables' segments put after its start of image.
fn with_tables(table_segments: &[(u8, &[u8])], stream: &[u8]) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8];
    for (marker, contents) in table_segments {
        put_segment(&mut out, *marker, contents);
    }
    out.extend(&stream[2..]);
    out
}

/// The strips (`strips`, top to bottom, each `rows` pixel rows high but
/// the last) of an image `width` × `height` pixels with the file's
/// `JPEGTables` (`tables`, empty without them) as one JPEG stream.
pub(crate) fn join(
    tables: &[u8],
    strips: &[&[u8]],
    width: usize,
    height: usize,
    rows: usize,
) -> Result<Joined, String> {
    let table_segments = table_segments(tables)?;
    let parsed: Vec<Parsed> = strips.iter().map(|s| parse(s)).collect::<Result<_, _>>()?;
    let first = parsed.first().ok_or(BROKEN)?;
    let frame = frame_of(first)?;
    let (block_w, block_h, components) = frame_blocks(frame.1)?;
    let frame_width = frame_size(frame.1)?.0;
    if frame_width != width || first.scan_header.is_empty() {
        return Err(BROKEN.to_owned());
    }
    let adobe = adobe_of(&first.segments).or_else(|| adobe_of(&table_segments));
    if parsed.len() == 1 {
        // One strip as it is, after the tables.
        return Ok(Joined {
            components,
            adobe,
            width,
            height,
            data: with_tables(&table_segments, strips[0]),
        });
    }
    let image_height = height;
    let height = u16::try_from(height)
        .map_err(|_| "a JPEG-coded TIFF image of more than 65535 rows".to_owned())?;
    let mut out = vec![0xff, 0xd8];
    for (marker, contents) in &table_segments {
        put_segment(&mut out, *marker, contents);
    }
    // Several strips: one sequential scan each, in whole block rows.
    if !matches!(frame.0, 0xc0 | 0xc1) {
        return Err("a JPEG-coded TIFF image in several strips that is not sequential".to_owned());
    }
    if rows == 0 || !rows.is_multiple_of(block_h) {
        return Err("a JPEG-coded TIFF image whose strips are not whole rows of blocks".to_owned());
    }
    // A header's segments without the frame's height, and its restart
    // interval.
    let without_height = |p: &Parsed| -> Vec<(u8, Vec<u8>)> {
        p.segments
            .iter()
            .map(|(m, c)| {
                let mut c = c.to_vec();
                if is_frame(*m) && c.len() >= 3 {
                    c[1] = 0;
                    c[2] = 0;
                }
                (*m, c)
            })
            .collect()
    };
    let header = without_height(first);
    for p in &parsed {
        let ends = p.after.is_empty() || p.after.starts_with(&[0xff, 0xd9]);
        if without_height(p) != header || p.scan_header != first.scan_header || !ends {
            return Err("a JPEG-coded TIFF image whose strips are coded differently".to_owned());
        }
    }
    let inner = first
        .segments
        .iter()
        .find(|(m, _)| *m == 0xdd)
        .and_then(|(_, c)| c.get(..2))
        .map_or(0, |b| usize::from(u16::from_be_bytes([b[0], b[1]])));
    let per_strip = width.div_ceil(block_w) * (rows / block_h);
    let interval = match inner {
        0 => per_strip,
        n if per_strip.is_multiple_of(n) => n,
        _ => {
            return Err(
                "a JPEG-coded TIFF image whose strips' restarts do not divide them".to_owned(),
            );
        }
    };
    let interval = u16::try_from(interval)
        .map_err(|_| "a JPEG-coded TIFF image of too wide strips".to_owned())?;
    for (marker, contents) in &header {
        if *marker == 0xdd {
            continue;
        }
        if is_frame(*marker) {
            let mut frame = contents.clone();
            frame[1..3].copy_from_slice(&height.to_be_bytes());
            put_segment(&mut out, *marker, &frame);
        } else {
            put_segment(&mut out, *marker, contents);
        }
    }
    put_segment(&mut out, 0xdd, &interval.to_be_bytes());
    put_segment(&mut out, 0xda, first.scan_header);
    // The strips' coded data, their restart markers numbered on and one
    // between each two strips.
    let mut restart = 0u8;
    for (k, p) in parsed.iter().enumerate() {
        if k > 0 {
            out.extend([0xff, 0xd0 + restart]);
            restart = (restart + 1) % 8;
        }
        let mut i = 0;
        while i < p.coded.len() {
            let b = p.coded[i];
            match p.coded.get(i + 1) {
                Some(next) if b == 0xff && (0xd0..=0xd7).contains(next) => {
                    out.extend([0xff, 0xd0 + restart]);
                    restart = (restart + 1) % 8;
                    i += 2;
                }
                _ => {
                    out.push(b);
                    i += 1;
                }
            }
        }
    }
    out.extend([0xff, 0xd9]);
    Ok(Joined {
        components,
        adobe,
        width,
        height: image_height,
        data: out,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The tables of a small grey JPEG stream: a quantisation table and
    /// a DC table of the categories 0 ("0") and 4 ("10"), an AC table of
    /// the end of block alone ("0").
    pub(crate) fn tables() -> Vec<u8> {
        let mut t = vec![0xff, 0xd8];
        let mut q = vec![0u8];
        q.extend([1u8; 64]);
        put_segment(&mut t, 0xdb, &q);
        let mut dc = vec![0x00, 1, 1];
        dc.extend([0u8; 14]);
        dc.extend([0, 4]);
        put_segment(&mut t, 0xc4, &dc);
        let mut ac = vec![0x10, 1];
        ac.extend([0u8; 15]);
        ac.push(0);
        put_segment(&mut t, 0xc4, &ac);
        t.extend([0xff, 0xd9]);
        t
    }

    /// A grey strip `width` × `rows` pixels (one restart every `restart`
    /// blocks when given) and its coded data.
    pub(crate) fn strip(width: u16, rows: u16, restart: Option<u16>, coded: &[u8]) -> Vec<u8> {
        let mut s = vec![0xff, 0xd8];
        let mut frame = vec![8];
        frame.extend(rows.to_be_bytes());
        frame.extend(width.to_be_bytes());
        frame.extend([1, 1, 0x11, 0]);
        put_segment(&mut s, 0xc0, &frame);
        if let Some(r) = restart {
            put_segment(&mut s, 0xdd, &r.to_be_bytes());
        }
        put_segment(&mut s, 0xda, &[1, 1, 0x00, 0, 63, 0]);
        s.extend(coded);
        s.extend([0xff, 0xd9]);
        s
    }

    #[test]
    fn one_strip_is_its_tables_and_its_data() {
        let s = strip(8, 8, None, &[0x3f]);
        let joined = join(&tables(), &[s.as_slice()], 8, 8, 8).unwrap();
        let t = tables();
        let mut expected = t[..t.len() - 2].to_vec();
        expected.extend(&s[2..]);
        assert_eq!(joined.data, expected);
        assert_eq!(joined.components, 1);
    }

    #[test]
    fn strips_are_joined_by_restart_markers_numbered_on() {
        // 16 pixels wide: two blocks a strip, a restart after each block
        // in the strips; the second strip 4 rows high.
        let a = strip(16, 8, Some(1), &[0x3f, 0xff, 0xd0, 0xbd]);
        let b = strip(16, 4, Some(1), &[0xbd, 0xff, 0xd0, 0x3f]);
        let joined = join(&tables(), &[a.as_slice(), b.as_slice()], 16, 12, 8).unwrap();
        let t = tables();
        let mut expected = t[..t.len() - 2].to_vec();
        // The frame of the image's 12 rows, the strips' restart interval.
        expected.extend([0xff, 0xc0, 0, 11, 8, 0, 12, 0, 16, 1, 1, 0x11, 0]);
        expected.extend([0xff, 0xdd, 0, 4, 0, 1]);
        expected.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0]);
        expected.extend([0x3f, 0xff, 0xd0, 0xbd, 0xff, 0xd1, 0xbd, 0xff, 0xd2, 0x3f]);
        expected.extend([0xff, 0xd9]);
        assert_eq!(joined.data, expected);
        // Without restarts in the strips: one a strip's two blocks.
        let a = strip(16, 8, None, &[0x0f]);
        let b = strip(16, 8, None, &[0xbc, 0x7f]);
        let joined = join(&tables(), &[a.as_slice(), b.as_slice()], 16, 16, 8).unwrap();
        let interval = [0xff, 0xdd, 0, 4, 0, 2];
        assert!(joined.data.windows(6).any(|w| w == interval));
        assert!(
            joined
                .data
                .ends_with(&[0x0f, 0xff, 0xd0, 0xbc, 0x7f, 0xff, 0xd9])
        );
    }

    #[test]
    fn a_tile_is_a_stream_of_its_own_with_its_size_and_adobe_marker() {
        let tile = strip(16, 8, None, &[0x0f]);
        let one = single(&tables(), &tile).unwrap();
        let t = tables();
        let mut expected = t[..t.len() - 2].to_vec();
        expected.extend(&tile[2..]);
        assert_eq!(one.data, expected);
        assert_eq!((one.width, one.height, one.components), (16, 8, 1));
        assert_eq!(one.adobe, None);
        // An Adobe marker (APP14) after the start of image: its transform.
        let mut marked = vec![0xff, 0xd8];
        let mut app14 = b"Adobe".to_vec();
        app14.extend([0, 100, 0, 0, 0, 0, 2]);
        put_segment(&mut marked, 0xee, &app14);
        marked.extend(&tile[2..]);
        assert_eq!(single(&[], &marked).unwrap().adobe, Some(2));
        // No scan, or a frame without pixels: broken.
        assert!(single(&tables(), &tables()).is_err());
        assert!(single(&[], &strip(16, 0, None, &[0x0f])).is_err());
    }

    #[test]
    fn strips_that_cannot_be_joined_are_refused() {
        // Not whole block rows.
        let a = strip(8, 6, None, &[0x3f]);
        assert!(join(&tables(), &[a.as_slice(), a.as_slice()], 8, 12, 6).is_err());
        // Coded differently (a restart interval in one strip alone).
        let a = strip(8, 8, None, &[0x3f]);
        let b = strip(8, 8, Some(1), &[0x3f]);
        assert!(join(&tables(), &[a.as_slice(), b.as_slice()], 8, 16, 8).is_err());
        // Restarts that do not divide a strip's blocks.
        let a = strip(24, 8, Some(2), &[0x3f]);
        assert!(join(&tables(), &[a.as_slice(), a.as_slice()], 24, 16, 8).is_err());
    }
}
