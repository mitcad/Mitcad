// SPDX-License-Identifier: MIT
//! Kept objects as a strict reader takes them (mitcad#5165). A raw object
//! of the OBJECTS section is written under its own type only with the
//! subclass groups (DXF 100) of its type, in their order. One without
//! them (an object the `.dwg` conversion keeps as stored: its head and
//! its stored bytes, `{MITCAD_DWG`, nothing more) goes as an
//! `ACAD_PROXY_OBJECT` with its `AcDbProxyObject` part, as the conversion
//! itself writes the objects whose groups it does not know. DWG TrueView
//! discarded a drawing with a `MATERIAL` or a `VISUALSTYLE` kept so, in
//! every version, unless a proxy object happened to come before it.
//!
//! The layouts checked ([`LAYOUTS`]) are those of real files' OBJECTS
//! sections (the R2018 `.dxf` files among the test files) and of the
//! kinds the conversion decodes (`mitcad-dwg`'s `to_dxf/objects.rs`); a
//! kind not among them is written as it is when it has a subclass marker
//! at all. A proxy's class number (DXF 91) is its class's place among the
//! classes written, from 500: the file's own class, else one of
//! [`CLASSES`] written after the file's, else, for a kind of the format's
//! own, its fixed type, as the conversion numbers one. A kind with none of
//! these is written as it is.

use std::collections::HashSet;

use mitcad_dwg::objects::fixed_type_name;

use super::{W, first, g, gi};
use crate::raw::{RawGroup, RawObject};

/// The proxy object's DXF type.
const PROXY: &str = "ACAD_PROXY_OBJECT";

/// The subclass markers of the object kinds whose layout is known, in
/// their order: from real files' OBJECTS sections (`MATERIAL`,
/// `VISUALSTYLE`, the cell style map and the view styles, the
/// placeholder, which has none) and from the kinds the `.dwg` conversion
/// decodes.
const LAYOUTS: &[(&str, &[&str])] = &[
    ("ACDBPLACEHOLDER", &[]),
    ("DICTIONARY", &["AcDbDictionary"]),
    (
        "ACDBDICTIONARYWDFLT",
        &["AcDbDictionary", "AcDbDictionaryWithDefault"],
    ),
    ("DICTIONARYVAR", &["DictionaryVariables"]),
    ("LAYOUT", &["AcDbPlotSettings", "AcDbLayout"]),
    ("GROUP", &["AcDbGroup"]),
    ("MLINESTYLE", &["AcDbMlineStyle"]),
    ("IMAGEDEF", &["AcDbRasterImageDef"]),
    ("SCALE", &["AcDbScale"]),
    ("XRECORD", &["AcDbXrecord"]),
    ("MLEADERSTYLE", &["AcDbMLeaderStyle"]),
    ("TABLESTYLE", &["AcDbTableStyle"]),
    ("MATERIAL", &["AcDbMaterial"]),
    ("VISUALSTYLE", &["AcDbVisualStyle"]),
    ("CELLSTYLEMAP", &["AcDbCellStyleMap"]),
    (
        "ACDBDETAILVIEWSTYLE",
        &["AcDbModelDocViewStyle", "AcDbDetailViewStyle"],
    ),
    (
        "ACDBSECTIONVIEWSTYLE",
        &["AcDbModelDocViewStyle", "AcDbSectionViewStyle"],
    ),
    // The images' reactors and raster variables (mitcad#5219).
    ("IMAGEDEF_REACTOR", &["AcDbRasterImageDefReactor"]),
    ("RASTERVARIABLES", &["AcDbRasterVariables"]),
    // A block's draw order and the named page setups (mitcad#6406).
    ("SORTENTSTABLE", &["AcDbSortentsTable"]),
    ("PLOTSETTINGS", &["AcDbPlotSettings"]),
];

/// The classes of kinds an object may be kept of, as real files' CLASSES
/// sections have them: the DXF name, the C++ name and the flags (90).
/// Written for a proxy of such a kind when the file has no class of it.
/// The dynamic blocks' objects (mitcad#5205): the evaluation graph and
/// its nodes, by the names the sample drawings' classes give them
/// (`mitcad_testfiles` `dwg/samples/a`), with flags 1025; a drawing whose
/// file had none of their classes (a DXF file holding them as the
/// conversion keeps them) was discarded by a strict reader, "Class
/// separator for class AcDbEvalGraph expected".
const CLASSES: &[(&str, &str, i64)] = &[
    ("MATERIAL", "AcDbMaterial", 1153),
    ("VISUALSTYLE", "AcDbVisualStyle", 4095),
    ("CELLSTYLEMAP", "AcDbCellStyleMap", 1152),
    ("ACDBDETAILVIEWSTYLE", "AcDbDetailViewStyle", 1025),
    ("ACDBSECTIONVIEWSTYLE", "AcDbSectionViewStyle", 1025),
    ("ACAD_EVALUATION_GRAPH", "AcDbEvalGraph", 1025),
    (
        "ACDB_BLOCKREPRESENTATION_DATA",
        "AcDbBlockRepresentationData",
        1025,
    ),
    (
        "ACDB_DYNAMICBLOCKPROXYNODE",
        "AcDbDynamicBlockProxyNode",
        1025,
    ),
    (
        "ACDB_DYNAMICBLOCKPURGEPREVENTER_VERSION",
        "AcDbDynamicBlockPurgePreventer",
        1025,
    ),
    (
        "BLOCKALIGNEDCONSTRAINTPARAMETER",
        "AcDbBlockAlignedConstraintParameter",
        1025,
    ),
    ("BLOCKALIGNMENTGRIP", "AcDbBlockAlignmentGrip", 1025),
    (
        "BLOCKALIGNMENTPARAMETER",
        "AcDbBlockAlignmentParameter",
        1025,
    ),
    (
        "BLOCKANGULARCONSTRAINTPARAMETER",
        "AcDbBlockAngularConstraintParameter",
        1025,
    ),
    ("BLOCKARRAYACTION", "AcDbBlockArrayAction", 1025),
    (
        "BLOCKBASEPOINTPARAMETER",
        "AcDbBlockBasepointParameter",
        1025,
    ),
    (
        "BLOCKDIAMETRICCONSTRAINTPARAMETER",
        "AcDbBlockDiametricConstraintParameter",
        1025,
    ),
    ("BLOCKFLIPACTION", "AcDbBlockFlipAction", 1025),
    ("BLOCKFLIPGRIP", "AcDbBlockFlipGrip", 1025),
    ("BLOCKFLIPPARAMETER", "AcDbBlockFlipParameter", 1025),
    ("BLOCKGRIPLOCATIONCOMPONENT", "AcDbBlockGripExpr", 1025),
    (
        "BLOCKHORIZONTALCONSTRAINTPARAMETER",
        "AcDbBlockHorizontalConstraintParameter",
        1025,
    ),
    (
        "BLOCKLINEARCONSTRAINTPARAMETER",
        "AcDbBlockLinearConstraintParameter",
        1025,
    ),
    ("BLOCKLINEARGRIP", "AcDbBlockLinearGrip", 1025),
    ("BLOCKLINEARPARAMETER", "AcDbBlockLinearParameter", 1025),
    ("BLOCKLOOKUPACTION", "AcDbBlockLookupAction", 1025),
    ("BLOCKLOOKUPGRIP", "AcDbBlockLookupGrip", 1025),
    ("BLOCKLOOKUPPARAMETER", "AcDbBlockLookupParameter", 1025),
    ("BLOCKMOVEACTION", "AcDbBlockMoveAction", 1025),
    (
        "BLOCKPARAMDEPENDENCYBODY",
        "AcDbBlockParameterDependencyBody",
        1025,
    ),
    ("BLOCKPOINTPARAMETER", "AcDbBlockPointParameter", 1025),
    ("BLOCKPOLARGRIP", "AcDbBlockPolarGrip", 1025),
    ("BLOCKPOLARPARAMETER", "AcDbBlockPolarParameter", 1025),
    (
        "BLOCKPOLARSTRETCHACTION",
        "AcDbBlockPolarStretchAction",
        1025,
    ),
    ("BLOCKPROPERTIESTABLE", "AcDbBlockPropertiesTable", 1025),
    (
        "BLOCKPROPERTIESTABLEGRIP",
        "AcDbBlockPropertiesTableGrip",
        1025,
    ),
    (
        "BLOCKRADIALCONSTRAINTPARAMETER",
        "AcDbBlockRadialConstraintParameter",
        1025,
    ),
    ("BLOCKROTATEACTION", "AcDbBlockRotateAction", 1025),
    ("BLOCKROTATIONGRIP", "AcDbBlockRotationGrip", 1025),
    ("BLOCKROTATIONPARAMETER", "AcDbBlockRotationParameter", 1025),
    ("BLOCKSCALEACTION", "AcDbBlockScaleAction", 1025),
    ("BLOCKSTRETCHACTION", "AcDbBlockStretchAction", 1025),
    ("BLOCKUSERPARAMETER", "AcDbBlockUserParameter", 1025),
    (
        "BLOCKVERTICALCONSTRAINTPARAMETER",
        "AcDbBlockVerticalConstraintParameter",
        1025,
    ),
    ("BLOCKVISIBILITYGRIP", "AcDbBlockVisibilityGrip", 1025),
    (
        "BLOCKVISIBILITYPARAMETER",
        "AcDbBlockVisibilityParameter",
        1025,
    ),
    ("BLOCKXYGRIP", "AcDbBlockXYGrip", 1025),
    ("BLOCKXYPARAMETER", "AcDbBlockXYParameter", 1025),
];

/// Whether a kept object lacks the subclass groups of its kind: a kind of
/// [`LAYOUTS`] without its markers in their order, any other without a
/// subclass marker at all. A proxy object is never made another.
pub(super) fn needs_proxy(o: &RawObject) -> bool {
    let kind = o.kind.trim();
    if kind.eq_ignore_ascii_case(PROXY) {
        return false;
    }
    let markers: Vec<&str> = o
        .groups
        .iter()
        .filter(|x| x.0 == 100)
        .map(|x| x.1.trim())
        .collect();
    match LAYOUTS.iter().find(|(k, _)| k.eq_ignore_ascii_case(kind)) {
        Some((_, want)) => !in_order(want, &markers),
        None => markers.is_empty(),
    }
}

/// Whether the markers `want` are among `markers`, in their order.
fn in_order(want: &[&str], markers: &[&str]) -> bool {
    let mut rest = markers.iter();
    want.iter().all(|w| rest.any(|m| m.eq_ignore_ascii_case(w)))
}

/// The place of a kind's class among classes.
fn class_index(classes: &[Vec<RawGroup>], kind: &str) -> Option<usize> {
    classes
        .iter()
        .position(|c| first(c, 1).is_some_and(|n| n.trim().eq_ignore_ascii_case(kind)))
}

/// A kind of the format's own (not a class) by its fixed type, as the
/// conversion numbers a proxy of one.
fn fixed_type(kind: &str) -> Option<i64> {
    (0u16..0x1f2)
        .find(|c| fixed_type_name(*c).is_some_and(|n| n.eq_ignore_ascii_case(kind)))
        .map(i64::from)
}

/// A kept object as an `ACAD_PROXY_OBJECT` of a class (`class`, DXF 91):
/// its handle, its reactors, extension dictionary and owner first, then
/// its `AcDbProxyObject` part (no data and no handles of its own: its
/// layout is not known), then other applications' groups (the
/// conversion's stored bytes among them) and its extended data, the
/// order the conversion writes a proxy object in. Any other group it has
/// outside a subclass has no place in a proxy and is left out.
pub(super) fn as_proxy(o: &RawObject, class: i64) -> RawObject {
    let groups = &o.groups;
    let mut head: Vec<RawGroup> = Vec::new();
    let mut apps: Vec<RawGroup> = Vec::new();
    let mut xdata: &[RawGroup] = &[];
    let mut i = 0;
    while i < groups.len() {
        let x = &groups[i];
        if x.0 >= 1000 {
            xdata = &groups[i..];
            break;
        }
        if x.0 == 102 && x.1.trim_start().starts_with('{') {
            let end = groups[i + 1..]
                .iter()
                .position(|y| y.0 == 102 && y.1.trim() == "}")
                .map_or(groups.len(), |e| i + e + 2);
            let ours = x.1.trim().to_ascii_uppercase().starts_with("{ACAD_");
            let into = if ours { &mut head } else { &mut apps };
            into.extend_from_slice(&groups[i..end]);
            i = end;
            continue;
        }
        if x.0 == 330 {
            head.push(x.clone());
        }
        i += 1;
    }
    let mut out = head;
    out.extend([
        g(100, "AcDbProxyObject"),
        gi(90, 499),
        gi(91, class),
        gi(93, 0),
        gi(94, 0),
        gi(95, 0),
        gi(70, 0),
    ]);
    out.extend(apps);
    out.extend_from_slice(xdata);
    RawObject {
        kind: PROXY.to_string(),
        handle: o.handle,
        groups: out,
    }
}

impl W<'_> {
    /// A kept object of the OBJECTS section: as it is, or as a proxy
    /// object when it lacks the subclass groups of its kind and its class
    /// has a number.
    pub(super) fn kept_object(&mut self, o: &RawObject) {
        match self.proxy_class(o) {
            Some(class) => self.raw(&as_proxy(o, class)),
            None => self.raw(o),
        }
    }

    /// The class number (DXF 91) of a kept object written as a proxy
    /// object; None to write it as it is.
    fn proxy_class(&self, o: &RawObject) -> Option<i64> {
        if !needs_proxy(o) {
            return None;
        }
        let kind = o.kind.trim();
        let classes = &self.d.tables.classes;
        if let Some(i) = class_index(classes, kind) {
            return Some(500 + i as i64);
        }
        if let Some(i) = self
            .proxy_classes()
            .iter()
            .position(|c| c.0.eq_ignore_ascii_case(kind))
        {
            return Some(500 + (classes.len() + i) as i64);
        }
        fixed_type(kind)
    }

    /// The classes of [`CLASSES`] that kept objects written as proxy
    /// objects need and the file lacks, in the objects' order.
    fn proxy_classes(&self) -> Vec<(&'static str, &'static str, i64)> {
        let classes = &self.d.tables.classes;
        let mut out: Vec<(&'static str, &'static str, i64)> = Vec::new();
        for o in &self.objects {
            if self.dropped.contains(&o.handle) || !needs_proxy(o) {
                continue;
            }
            let kind = o.kind.trim();
            if class_index(classes, kind).is_some()
                || out.iter().any(|c| c.0.eq_ignore_ascii_case(kind))
            {
                continue;
            }
            if let Some(c) = CLASSES.iter().find(|c| c.0.eq_ignore_ascii_case(kind)) {
                out.push(*c);
            }
        }
        out
    }

    /// The CLASS records of [`Self::proxy_classes`], written right after
    /// the file's, so that their numbers are those the proxies name
    /// (`counted`: with an instance count, R2004 on); their names go into
    /// `have`.
    pub(super) fn proxy_class_records(&mut self, counted: bool, have: &mut HashSet<String>) {
        for (name, cpp, flags) in self.proxy_classes() {
            have.insert(name.to_string());
            let mut groups = vec![
                g(1, name),
                g(2, cpp),
                g(3, "ObjectDBX Classes"),
                gi(90, flags),
            ];
            if counted {
                groups.push(gi(91, 0));
            }
            groups.extend([gi(280, 0), gi(281, 0)]);
            self.record("CLASS", &groups);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle::Handle;

    fn object(kind: &str, groups: &[(i32, &str)]) -> RawObject {
        RawObject {
            kind: kind.to_string(),
            handle: Handle(0x40),
            groups: groups.iter().map(|(c, v)| g(*c, *v)).collect(),
        }
    }

    #[test]
    fn an_object_without_its_kind_s_subclass_groups_needs_a_proxy() {
        let bare = [(330, "30"), (102, "{MITCAD_DWG"), (70, "501"), (102, "}")];
        assert!(needs_proxy(&object("MATERIAL", &bare)));
        assert!(needs_proxy(&object("VISUALSTYLE", &bare)));
        // A kind not known: any subclass marker will do.
        assert!(needs_proxy(&object("MITCADDATA", &bare)));
        let own = [(330, "30"), (100, "MitcadData")];
        assert!(!needs_proxy(&object("MITCADDATA", &own)));
        // A known kind with its markers, or with one missing or out of
        // order.
        let material = [(330, "30"), (100, "AcDbMaterial"), (1, "Global")];
        assert!(!needs_proxy(&object("MATERIAL", &material)));
        let both = [(100, "AcDbModelDocViewStyle"), (100, "AcDbDetailViewStyle")];
        assert!(!needs_proxy(&object("ACDBDETAILVIEWSTYLE", &both)));
        let one = [(330, "30"), (100, "AcDbDetailViewStyle")];
        assert!(needs_proxy(&object("ACDBDETAILVIEWSTYLE", &one)));
        let turned = [(100, "AcDbLayout"), (100, "AcDbPlotSettings")];
        assert!(needs_proxy(&object("LAYOUT", &turned)));
        // A placeholder has no subclass; a proxy stays one.
        assert!(!needs_proxy(&object("ACDBPLACEHOLDER", &[(330, "30")])));
        assert!(!needs_proxy(&object("ACAD_PROXY_OBJECT", &[(330, "30")])));
    }

    #[test]
    fn a_proxy_keeps_its_head_first_and_the_rest_after_its_part() {
        let o = object(
            "MATERIAL",
            &[
                (102, "{ACAD_XDICTIONARY"),
                (360, "41"),
                (102, "}"),
                (102, "{ACAD_REACTORS"),
                (330, "30"),
                (102, "}"),
                (330, "30"),
                (102, "{MITCAD_DWG"),
                (70, "501"),
                (90, "64"),
                (310, "00FF"),
                (102, "}"),
                (1001, "MITCAD_APP"),
                (1000, "kept"),
            ],
        );
        let p = as_proxy(&o, 501);
        assert_eq!(p.kind, "ACAD_PROXY_OBJECT");
        assert_eq!(p.handle, o.handle);
        let pairs: Vec<(i32, &str)> = p.groups.iter().map(|x| (x.0, x.1.as_str())).collect();
        assert_eq!(
            pairs,
            [
                (102, "{ACAD_XDICTIONARY"),
                (360, "41"),
                (102, "}"),
                (102, "{ACAD_REACTORS"),
                (330, "30"),
                (102, "}"),
                (330, "30"),
                (100, "AcDbProxyObject"),
                (90, "499"),
                (91, "501"),
                (93, "0"),
                (94, "0"),
                (95, "0"),
                (70, "0"),
                (102, "{MITCAD_DWG"),
                (70, "501"),
                (90, "64"),
                (310, "00FF"),
                (102, "}"),
                (1001, "MITCAD_APP"),
                (1000, "kept"),
            ]
        );
        // A loose group outside a subclass has no place in a proxy.
        let p = as_proxy(&object("MITCADDATA", &[(330, "30"), (1, "loose")]), 500);
        assert!(!p.groups.iter().any(|x| x.0 == 1), "{:?}", p.groups);
    }

    #[test]
    fn a_kind_of_the_format_s_own_is_numbered_by_its_fixed_type() {
        assert_eq!(fixed_type("VBA_PROJECT"), Some(0x51));
        assert_eq!(fixed_type("xrecord"), Some(0x4F));
        assert_eq!(fixed_type("MATERIAL"), None);
    }
}
