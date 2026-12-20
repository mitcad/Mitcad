// SPDX-License-Identifier: MIT
//! Tests of Recover (mitcad#5229) through the command line: it asks for
//! the drawing file, takes a `.dxf` or `.dwg` file that is there (a
//! relative path against the design's folder) and finishes with the
//! request for the app, changing no drawing; another file, or one that is
//! not there, is refused in words; without files (an agent's command
//! line) it is refused as the external reference commands are.

use super::{CommandLine, Ending, Input, RecoverRequest, Registry, Response};
use crate::space::{Drafting, SpaceId};
use crate::xref::XrefFiles;

fn typed(cl: &mut CommandLine, d: &mut Drafting, text: &str) -> Response {
    cl.input(
        d,
        &SpaceId::Model,
        Input::Text {
            text: text.to_string(),
            cursor: None,
        },
    )
}

/// A folder of the test's own under the system's temporary folder, with
/// a damaged drawing file and a text file in it.
fn folder(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("mitcad-recover-cmd-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("cut.dxf"),
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n",
    )
    .unwrap();
    std::fs::write(dir.join("notes.txt"), "not a drawing\n").unwrap();
    dir
}

#[test]
fn recover_takes_a_drawing_file_and_asks_the_app_to_open_it() {
    let dir = folder("taken");
    let mut d = Drafting::new();
    let before = d.clone();
    let mut cl = CommandLine::new(Registry::standard());
    cl.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        ..XrefFiles::default()
    }));
    let r = typed(&mut cl, &mut d, "recover");
    assert_eq!(r.command.as_deref(), Some("recover"));
    let prompt = r.prompt.as_ref().expect("a prompt");
    assert_eq!(prompt.prompt, "Drawing file to recover");
    assert!(r.recover.is_none());
    // A relative path, against the design's folder.
    let r = typed(&mut cl, &mut d, "cut.dxf");
    assert!(r.message.is_none(), "{r:?}");
    assert_eq!(r.ended, Some(Ending::Finished));
    let wanted = std::path::absolute(dir.join("cut.dxf")).unwrap();
    assert_eq!(
        r.recover,
        Some(RecoverRequest {
            path: wanted.to_string_lossy().into_owned()
        })
    );
    assert!(r.before.is_none(), "Recover is no undo step");
    assert_eq!(d, before, "Recover changes no drawing");
    // The request goes with the one response.
    assert!(cl.state(&d).recover.is_none());
}

#[test]
fn another_file_or_none_is_refused_in_words() {
    let dir = folder("refused");
    let mut d = Drafting::new();
    let mut cl = CommandLine::new(Registry::standard());
    cl.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        ..XrefFiles::default()
    }));
    typed(&mut cl, &mut d, "recover");
    for file in ["notes.txt", "missing.dwg"] {
        let r = typed(&mut cl, &mut d, file);
        let message = r.message.as_deref().unwrap_or_default();
        assert!(message.contains("is no .dxf or .dwg file"), "{r:?}");
        assert!(r.recover.is_none());
        assert_eq!(r.command.as_deref(), Some("recover"), "asked again");
    }
    // Esc asks for nothing.
    let r = cl.input(&mut d, &SpaceId::Model, Input::Cancel);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    assert!(r.recover.is_none());
}

#[test]
fn without_files_recover_is_refused() {
    let dir = folder("no-files");
    let mut d = Drafting::new();
    let mut cl = CommandLine::new(Registry::standard());
    typed(&mut cl, &mut d, "recover");
    let path = dir.join("cut.dxf");
    let r = typed(&mut cl, &mut d, path.to_str().unwrap());
    let message = r.message.as_deref().unwrap_or_default();
    assert!(message.contains("cannot open here"), "{r:?}");
    assert!(r.recover.is_none());
}
