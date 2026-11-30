// SPDX-License-Identifier: MIT
//! `mitcad-thumbnailer <design.mitcad> <out.png> [<size>]` (mitcad#1539):
//! writes the design's preview as a PNG of at most `size` pixels a side
//! (256 when left out), for a file manager's thumbnailer entry
//! (`Exec=mitcad-thumbnailer %i %o %s`).
//!
//! Exit status: 0 when the thumbnail was written; 1, silently and with
//! nothing written, for a design without a preview (saved before MitCad
//! kept them: the file manager shows the file type's icon); 2 with a
//! message for anything else (no design file, a preview that cannot be
//! read, the output not writable, wrong arguments).

use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

// Bound memory use when a file manager browses a directory of designs.
const MAX_DESIGN_BYTES: u64 = 64 << 20;

const USAGE: &str = "usage: mitcad-thumbnailer <design.mitcad> <out.png> [<size>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        println!("{USAGE}");
        println!(
            "Writes the preview a MitCad design file carries as a PNG of at most <size> \
             pixels a side (default {}).",
            mitcad_thumbnailer::DEFAULT_SIZE
        );
        println!("Exit status: 0 written, 1 the design has no preview, 2 an error.");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("mitcad-thumbnailer: {message}");
            ExitCode::from(2)
        }
    }
}

/// Writes the thumbnail; false for a design without a preview.
fn run(args: &[String]) -> Result<bool, String> {
    let (design, out, size) = match args {
        [design, out] => (design, out, mitcad_thumbnailer::DEFAULT_SIZE),
        [design, out, size] => {
            let size = size
                .parse::<u32>()
                .map_err(|_| format!("the size `{size}` is no number of pixels\n{USAGE}"))?;
            (design, out, size)
        }
        _ => return Err(USAGE.to_owned()),
    };
    let text = File::open(design)
        .and_then(|file| {
            if file.metadata()?.len() > MAX_DESIGN_BYTES {
                return Err(design_too_large(MAX_DESIGN_BYTES));
            }
            read_design(file, MAX_DESIGN_BYTES)
        })
        .map_err(|e| format!("cannot read {design}: {e}"))?;
    let Some(png) =
        mitcad_thumbnailer::thumbnail(&text, size).map_err(|e| format!("{design}: {e}"))?
    else {
        return Ok(false);
    };
    std::fs::write(out, png).map_err(|e| format!("cannot write {out}: {e}"))?;
    Ok(true)
}

fn read_design(file: impl Read, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(design_too_large(limit));
    }
    Ok(text)
}

fn design_too_large(limit: u64) -> io::Error {
    io::Error::other(format!(
        "the design is larger than the {limit}-byte thumbnail limit"
    ))
}

#[cfg(test)]
mod tests {
    use super::read_design;

    #[test]
    fn reads_at_most_one_byte_over_the_limit() {
        assert_eq!(read_design(&b"design"[..], 6).unwrap(), "design");
        let mut data = &b"design preview"[..];
        assert!(read_design(&mut data, 6).is_err());
        assert_eq!(data, b"preview");
    }
}
