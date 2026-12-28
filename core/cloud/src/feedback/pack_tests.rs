// SPDX-License-Identifier: MIT
//! The paths in the zip of an imported assembly's files, and the zip
//! (mitcad#7096).

use super::*;
use crate::tests::scratch;

fn files(main: &str, others: &[(&str, &str)]) -> ImportedFiles {
    ImportedFiles {
        zip: String::new(),
        name: "machine.zip".to_owned(),
        main: main.to_owned(),
        files: others
            .iter()
            .map(|(path, saved)| ImportedFile {
                path: (*path).to_owned(),
                saved: (*saved).to_owned(),
            })
            .collect(),
    }
}

/// The names in the zip, the main file's first.
fn names(main: &str, others: &[&str], home: Option<&str>) -> Vec<String> {
    let others: Vec<(&str, &str)> = others.iter().map(|path| (*path, "")).collect();
    let names: Vec<String> = plan(&files(main, &others), home)
        .into_iter()
        .map(|file| file.name)
        .collect();
    for name in &names {
        for word in ["ada", "home", "users", ":", "..", "\\"] {
            assert!(!name.to_lowercase().contains(word), "{name} shows {word}");
        }
    }
    names
}

#[test]
fn files_beside_below_and_above_the_main_file() {
    assert_eq!(
        names(
            "/home/ada/work/machine/asm/top.iam",
            &[
                "/home/ada/work/machine/asm/plate.ipt",
                "/home/ada/work/machine/asm/sub/frame.iam",
                "/home/ada/work/machine/parts/pin.ipt",
            ],
            None,
        ),
        [
            "asm/top.iam",
            "asm/plate.ipt",
            "asm/sub/frame.iam",
            "parts/pin.ipt"
        ]
    );
    assert_eq!(
        names(
            r"C:\Users\Ada\Work\Machine\Asm\Top.iam",
            &[
                r"c:\users\ada\work\machine\Asm\Plate.ipt",
                r"C:\Users\Ada\Work\Machine\Asm\..\Parts\Pin.ipt"
            ],
            None,
        ),
        ["Asm/Top.iam", "Asm/Plate.ipt", "Parts/Pin.ipt"]
    );
    // Alone in its folder: the file and nothing of its path.
    assert_eq!(names("/home/ada/top.iam", &[], None), ["top.iam"]);
}

#[test]
fn each_file_goes_once_and_two_of_one_name_both_go() {
    assert_eq!(
        names(
            r"D:\Machine\Top.iam",
            &[
                r"D:\Machine\left\Arm.ipt",
                r"D:\Machine\right\Arm.ipt",
                r"d:\machine\LEFT\arm.ipt",
                r"D:\Machine\Top.iam",
            ],
            None,
        ),
        ["Top.iam", "left/Arm.ipt", "right/Arm.ipt"]
    );
}

#[test]
fn another_drive_goes_into_a_folder_of_its_own_beside_the_main_file() {
    assert_eq!(
        names(
            r"C:\Users\Ada\Machine\Asm\Top.iam",
            &[
                r"C:\Users\Ada\Machine\Parts\Pin.ipt",
                r"D:\Library\Bolts\M8.ipt",
                r"D:\Library\Nuts\M8.ipt",
                r"\\server\share\Ada\Motor.ipt",
                // Outside the user's folder on the same drive: a common
                // folder would show it.
                r"C:\Standard\Washer.ipt",
            ],
            None,
        ),
        [
            "Asm/Top.iam",
            "Parts/Pin.ipt",
            "Asm/other-folder-1/Bolts/M8.ipt",
            "Asm/other-folder-1/Nuts/M8.ipt",
            "Asm/other-folder-2/Motor.ipt",
            "Asm/other-folder-3/Washer.ipt",
        ]
    );
    assert_eq!(
        names(
            "/opt/machine/top.iam",
            &[
                "/home/ada/parts/pin.ipt",
                "/media/ada/stick/bolt.ipt",
                "/opt/machine/other-folder-1/plate.ipt",
            ],
            None,
        ),
        [
            "top.iam",
            "other-folder-2/pin.ipt",
            "other-folder-3/bolt.ipt",
            "other-folder-1/plate.ipt",
        ]
    );
}

#[test]
fn a_home_in_an_unusual_place_is_not_shown() {
    assert_eq!(
        names(
            "/data/people/ada/machine/top.iam",
            &["/data/library/pin.ipt"],
            Some("/data/people/ada"),
        ),
        ["top.iam", "other-folder-1/pin.ipt"]
    );
}

#[test]
fn the_list_says_only_what_the_zip_shows() {
    let planned = plan(
        &files(
            "/home/ada/machine/asm/top.iam",
            &[
                (
                    "/home/ada/machine/parts/pin.ipt",
                    r"C:\Users\bo\old\Parts\Pin.ipt",
                ),
                ("/home/ada/machine/asm/plate.ipt", r"D:\bo\Plate-old.ipt"),
                ("/home/ada/machine/parts/pin.ipt", "pin.ipt"),
            ],
        ),
        None,
    );
    let saved: Vec<Vec<String>> = planned.iter().map(|file| file.saved.clone()).collect();
    assert_eq!(
        saved,
        [
            vec![],
            vec![r"Parts\Pin.ipt".to_owned(), "pin.ipt".to_owned()],
            // Chosen under another name: the name the assembly uses.
            vec!["Plate-old.ipt".to_owned()],
        ]
    );
}

/// A folder with a main file, a part below and one gone since the import.
fn project(dir: &Path) -> ImportedFiles {
    std::fs::create_dir_all(dir.join("machine/parts")).expect("folders");
    std::fs::write(dir.join("machine/top.iam"), b"the assembly").expect("the main file");
    // Bytes that do not compress.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let part: Vec<u8> = (0..300_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect();
    std::fs::write(dir.join("machine/parts/pin.ipt"), part).expect("a part");
    std::fs::write(dir.join("machine/not-read.ipt"), b"beside").expect("another file");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    ImportedFiles {
        zip: path("reports/machine.zip"),
        name: "machine.zip".to_owned(),
        main: path("machine/top.iam"),
        files: vec![
            ImportedFile {
                path: path("machine/parts/pin.ipt"),
                saved: r"C:\Work\parts\pin.ipt".to_owned(),
            },
            ImportedFile {
                path: path("machine/parts/gone.ipt"),
                saved: r"C:\Work\parts\gone.ipt".to_owned(),
            },
        ],
    }
}

#[test]
fn the_zip_has_the_files_read_and_nothing_else() {
    let dir = scratch("feedback-pack");
    let files = project(&dir);
    let packed = pack(&files, 10_000_000, 10_000_000, None, None).expect("packed");
    assert_eq!((packed.files, packed.left_out), (2, 1));
    let bytes = std::fs::read(&files.zip).expect("the zip");
    assert_eq!(bytes.len() as u64, packed.size);
    let archive = mitcad_zip::Archive::new(bytes).expect("an archive");
    let names: Vec<&str> = archive.entries().iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["top.iam", "parts/pin.ipt", LIST_FILE]);
    assert_eq!(archive.read_by_name("top.iam").unwrap(), b"the assembly");
    assert_eq!(
        archive.read_by_name("parts/pin.ipt").unwrap(),
        std::fs::read(&files.files[0].path).unwrap()
    );
    let list: serde_json::Value =
        serde_json::from_slice(&archive.read_by_name(LIST_FILE).unwrap()).expect("the list");
    assert_eq!(
        list,
        json!({"main": "top.iam", "files": [
            {"file": "top.iam"},
            {"file": "parts/pin.ipt", "saved": r"parts\pin.ipt"}]})
    );
}

#[test]
fn over_the_limit_the_size_is_told_and_nothing_is_kept() {
    let dir = scratch("feedback-pack-over");
    let files = project(&dir);
    let whole = pack(&files, 10_000_000, 10_000_000, None, None).expect("packed");
    let error = pack(&files, 100_000, 120_000, None, None).expect_err("too large");
    assert_eq!(error.class, ErrorClass::TooLarge);
    assert_eq!(error.code(), Some("files_too_large"));
    let detail = error.detail.expect("the size");
    assert_eq!(detail["size"], whole.size);
    assert_eq!(detail["limit"], 120_000);
    assert!(!Path::new(&files.zip).exists(), "nothing is left");
}

#[test]
fn cancelled_leaves_nothing() {
    let dir = scratch("feedback-pack-cancel");
    let files = project(&dir);
    let control = Control::new();
    control.cancel();
    let error = pack(&files, 10_000_000, 10_000_000, None, Some(&control)).expect_err("cancelled");
    assert_eq!(error.class, ErrorClass::Cancelled);
    assert!(!Path::new(&files.zip).exists());
}
