// SPDX-License-Identifier: MIT
//! The annotative decomposition's mark left out of a written file
//! (mitcad#5154): a layer (`Dim @ 48`), an entity and a record kept as the
//! file has it with the `AcadAnnotativeDecomposition` application's
//! extended data are written without it in every version, R2000 to R2018,
//! and in the drawing's own, the other applications' extended data as they
//! were. A strict reader opened such a layer in a file of R2000 to R2013
//! only after an errors prompt.

use super::tests::dxf;
use super::{DxfVersion, WriteOptions, read, write};

const DECOMPOSITION: &str = "AcadAnnotativeDecomposition";

/// A file of R2007 with a view (a record kept as it is), a layer and a
/// line each marked by the decomposition, before and after another
/// application's extended data.
const FILE: &str = "
    0|SECTION|2|HEADER|9|$ACADVER|1|AC1021|0|ENDSEC
    0|SECTION|2|TABLES
    0|TABLE|2|VIEW|5|6|330|0|100|AcDbSymbolTable|70|1
    0|VIEW|5|30|330|6|100|AcDbSymbolTableRecord|100|AcDbViewTableRecord|2|Plan|70|0
    40|100|10|0|20|0|41|100|11|0|21|0|31|1|12|0|22|0|32|0|42|50|43|0|44|0|50|0|71|0
    1001|AcadAnnotativeDecomposition|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
    1001|KEEP_APP|1000|kept view
    0|ENDTAB
    0|TABLE|2|APPID|5|9|330|0|100|AcDbSymbolTable|70|3
    0|APPID|5|12|330|9|100|AcDbSymbolTableRecord|100|AcDbRegAppTableRecord|2|ACAD|70|0
    0|APPID|5|31|330|9|100|AcDbSymbolTableRecord|100|AcDbRegAppTableRecord
    2|AcadAnnotativeDecomposition|70|0
    0|APPID|5|32|330|9|100|AcDbSymbolTableRecord|100|AcDbRegAppTableRecord|2|KEEP_APP|70|0
    0|ENDTAB
    0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|2
    0|LAYER|5|10|330|2|100|AcDbSymbolTableRecord|100|AcDbLayerTableRecord|2|0|70|0
    62|7|6|Continuous|370|-3
    0|LAYER|5|33|330|2|100|AcDbSymbolTableRecord|100|AcDbLayerTableRecord|2|Dim @ 48|70|0
    62|7|6|Continuous|370|-3
    1001|KEEP_APP|1000|kept layer
    1001|AcadAnnotativeDecomposition|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
    0|ENDTAB
    0|ENDSEC
    0|SECTION|2|ENTITIES
    0|LINE|5|34|100|AcDbEntity|8|Dim @ 48|100|AcDbLine|10|0|20|0|30|0|11|40|21|0|31|0
    1001|AcadAnnotativeDecomposition|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
    1001|KEEP_APP|1000|kept line
    0|ENDSEC
    0|EOF";

/// A written file's records: each kind with its groups.
fn records(text: &str) -> Vec<(String, Vec<(i32, String)>)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<(String, Vec<(i32, String)>)> = Vec::new();
    for pair in lines.chunks(2) {
        let [code, value] = pair else {
            continue;
        };
        let code: i32 = code.trim().parse().expect("a group code");
        if code == 0 {
            out.push((value.to_string(), Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push((code, value.to_string()));
        }
    }
    out
}

/// The record of a kind with a name (DXF 2), or with a layer (DXF 8) for
/// an entity.
fn named<'r>(
    all: &'r [(String, Vec<(i32, String)>)],
    kind: &str,
    code: i32,
    name: &str,
) -> &'r [(i32, String)] {
    all.iter()
        .find(|r| r.0 == kind && r.1.iter().any(|g| g.0 == code && g.1 == name))
        .map(|r| r.1.as_slice())
        .unwrap_or_else(|| panic!("no {kind} with {code} {name}"))
}

/// A record's extended data: its groups from the first 1001 on.
fn xdata(groups: &[(i32, String)]) -> Vec<(i32, &str)> {
    let from = groups
        .iter()
        .position(|g| g.0 == 1001)
        .unwrap_or(groups.len());
    groups[from..].iter().map(|g| (g.0, g.1.as_str())).collect()
}

#[test]
fn the_annotative_decomposition_is_not_written_in_any_version() {
    let d = read(&dxf(FILE)).unwrap().drafting;
    let versions = DxfVersion::ALL.into_iter().map(Some).chain([None]);
    for version in versions {
        let options = WriteOptions {
            version,
            ..WriteOptions::default()
        };
        let text = write(&d, &options);
        let all = records(&text);
        let at = format!("{version:?}");
        for (kind, groups) in &all {
            if kind == "APPID" {
                continue;
            }
            assert!(
                !groups.iter().any(|g| g.0 == 1001 && g.1 == DECOMPOSITION),
                "{at}: a {kind} keeps the decomposition: {groups:?}"
            );
            assert!(
                !groups
                    .iter()
                    .any(|g| g.0 == 1000 && g.1 == "AnnotativeData"),
                "{at}: a {kind} keeps the decomposition's data: {groups:?}"
            );
        }
        // The layer and the line written, with the other application's
        // extended data whole and nothing of the decomposition's left
        // over before or after it.
        let layer = named(&all, "LAYER", 2, "Dim @ 48");
        assert_eq!(
            xdata(layer),
            [(1001, "KEEP_APP"), (1000, "kept layer")],
            "{at}"
        );
        let line = named(&all, "LINE", 8, "Dim @ 48");
        assert_eq!(
            xdata(line),
            [(1001, "KEEP_APP"), (1000, "kept line")],
            "{at}"
        );
        // The view, kept as the file has it, but for the decomposition.
        let view = named(&all, "VIEW", 2, "Plan");
        assert_eq!(
            xdata(view),
            [(1001, "KEEP_APP"), (1000, "kept view")],
            "{at}"
        );
        assert!(view.iter().any(|g| g.0 == 42 && g.1.trim() == "50"), "{at}");
    }
}
