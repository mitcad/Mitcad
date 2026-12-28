// SPDX-License-Identifier: MIT
//! The named nodes of a configuration's feature tree
//! (`Contents/Config-<id>-ResolvedFeatures`, mitcad#2930).
//!
//! The stream is an object archive: a class is written once, as `ff ff`,
//! a u16 schema, a u16 length and its ASCII name, and every later object
//! of it as a u16 `0x8000 | index` (or `ff 7f` and a u32 `0x80000000 |
//! index` for large indices), the index counting classes and objects in
//! the order they were first written. Objects have no length and no end
//! marker, so the reader does not walk them object by object: it finds the
//! tree's named nodes by their name, which every one of them starts with —
//! the name object's class tag (the same in the whole stream: the tag
//! before the stream's first string), `ff fe ff`, a u8 length and the name
//! in UTF-16 *(seen on every one of the 1536 feature streams of the
//! private corpus)*. A node's class is declared right before it, or it is
//! a later object of a class declared at an earlier node: the indices grow
//! in declaration order, which ties each reference to its declaration
//! ([`resolve`]).
//!
//! After the name come a u32 (0) and a u32 whose low 16 bits tell an
//! extrusion's operation: `0x140` adds material, `0x1ca` cuts *(every one
//! of the 1416 and 2517 extrusions with their default names)*.

/// The class of a node that may be of any of several classes, each of them
/// reference geometry (a plane, an axis, a point, a coordinate system) or an
/// annotation: whichever it is, it changes no body ([`resolve`]).
pub(crate) const REFERENCE_GEOMETRY: &str = "reference_geometry";
/// The low bits of the code of an extrusion that adds material.
pub const BOSS_EXTRUDE: u32 = 0x140;
/// The low bits of the code of an extrusion that cuts.
pub const CUT_EXTRUDE: u32 = 0x1ca;

/// A named node of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    /// Its class, declared before it or resolved from its reference.
    pub class: Option<String>,
    /// The class index it refers to, when it is not a declaration.
    pub reference: Option<u32>,
    /// Where its class tag (or declaration) starts.
    pub start: usize,
    /// Where its name ends.
    pub end: usize,
    /// The u32 after the name (see the module docs).
    pub code: u32,
    /// The node's feature id: the u32 after its code (`ff ff ff ff` on
    /// dimensions and parameters). The face ids the file keeps name the
    /// feature that made a face by it (see [`feature_ids_after`]).
    pub id: u32,
}

impl Node {
    /// Whether it adds or removes material as an extrusion.
    pub fn extrusion(&self) -> Option<bool> {
        match self.code & 0xffff {
            BOSS_EXTRUDE => Some(false),
            CUT_EXTRUDE => Some(true),
            _ => None,
        }
    }

    /// Whether its name is a dimension's (`D1`, `D12`).
    pub fn is_dimension_name(&self) -> bool {
        dimension_name(&self.name)
    }
}

/// Whether a node is a dimension its user named (`Width` for `D1`,
/// mitcad#6526): it has no feature id and a dimension's code, its class is a
/// parameter's or stays open, and its name is no default one *(the private
/// corpus: 40 such nodes in ten parts, of an unknown type before)*.
pub(crate) fn renamed_dimension(node: &Node) -> bool {
    node.id == u32::MAX
        && matches!(node.code >> 24, 0x40 | 0x50)
        && node
            .class
            .as_deref()
            .is_none_or(|c| c.ends_with("Parameter_c") || c.ends_with("Dim_c"))
        && !node.name.ends_with('>')
        && !node.name.is_empty()
        && hint(&node.name).is_none()
        && !passive_name(&node.name)
}

pub(crate) fn dimension_name(name: &str) -> bool {
    name.len() > 1 && name.starts_with('D') && name[1..].bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

pub(crate) fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn i32_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn f64_at(d: &[u8], at: usize) -> Option<f64> {
    Some(f64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// Where `needle` first occurs in `hay` from `from` on.
pub(crate) fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from >= hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

const STRING: [u8; 3] = [0xff, 0xfe, 0xff];

/// The class declared right before `at` (`ff ff`, schema, length, name
/// ending at `at`).
pub(crate) fn declaration_before(d: &[u8], at: usize) -> Option<String> {
    for back in 6..=6 + 80 {
        let q = at.checked_sub(back)?;
        if d[q] == 0xff && d[q + 1] == 0xff {
            let len = usize::from(u16_at(d, q + 4)?);
            if q + 6 + len == at && len > 2 {
                let name = &d[q + 6..at];
                if name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') {
                    return Some(String::from_utf8_lossy(name).into_owned());
                }
            }
        }
    }
    None
}

/// The class index a reference before `at` names.
pub(crate) fn reference_before(d: &[u8], at: usize) -> Option<u32> {
    if at >= 6 && d[at - 6] == 0xff && d[at - 5] == 0x7f {
        let big = u32_at(d, at - 4)?;
        if big & 0x8000_0000 != 0 {
            return Some(big & 0x7fff_ffff);
        }
    }
    let tag = u16_at(d, at.checked_sub(2)?)?;
    (tag & 0x8000 != 0).then_some(u32::from(tag & 0x7fff))
}

/// Whether `d` is a configuration's model stream (`Contents/Config-<id>`)
/// rather than its feature stream: it starts with the declaration of the
/// part's class `moPart_c`. Parts saved before the feature stream was kept
/// (`_MO_VERSION_3100`, a part of 2006; `_MO_VERSION_1950`) keep their
/// feature tree inside this stream, between the part's header and its
/// relations (mitcad#5441).
pub fn model_stream(d: &[u8]) -> bool {
    d.get(..2) == Some(&[0xff, 0xff][..])
        && u16_at(d, 4) == Some(8)
        && d.get(6..14) == Some(&b"moPart_c"[..])
}

/// Where the feature tree a model stream keeps ([`model_stream`]) ends:
/// at the declaration of the part's relations (`moRelMgr_c`), which comes
/// after the tree's last feature and before the part's units and views
/// *(the reported part of 2006 and the corpus's part of `_MO_VERSION_1950`:
/// the last feature's objects, then the part's visual properties, then
/// it)*; the whole stream where it is not found.
pub fn model_tree_end(d: &[u8]) -> usize {
    const RELATIONS: &[u8] = b"moRelMgr_c";
    let mut from = 0;
    while let Some(at) = find(d, RELATIONS, from) {
        from = at + 1;
        if at >= 6
            && d[at - 6] == 0xff
            && d[at - 5] == 0xff
            && u16_at(d, at - 2) == Some(RELATIONS.len() as u16)
        {
            return at - 6;
        }
    }
    d.len()
}

/// The first string a tree node of a model stream starts with: the first
/// `ff fe ff` whose tag (the two bytes before it) is a class reference
/// (`0x8000 | index`) right after a class declaration (the tree's first
/// node, a folder, declares its class). The part's header before it keeps
/// strings of its own (the authors, the history's log) whose tags are not
/// references.
fn first_model_node(d: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = find(d, &STRING, from) {
        from = at + 1;
        if at >= 2 && d[at - 1] & 0x80 != 0 && declaration_before(d, at - 2).is_some() {
            return Some(at);
        }
    }
    None
}

/// The tree's named nodes in the stream's order, their classes resolved.
/// A model stream ([`model_stream`]) gives the nodes of the tree it keeps.
pub fn nodes(d: &[u8]) -> Vec<Node> {
    let first = if model_stream(d) {
        first_model_node(d)
    } else {
        find(d, &STRING, 0)
    };
    let Some(first) = first.filter(|&f| f >= 2) else {
        return Vec::new();
    };
    let mut anchor = d[first - 2..first].to_vec();
    if anchor[1] & 0x80 == 0 {
        return Vec::new();
    }
    anchor.extend_from_slice(&STRING);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = find(d, &anchor, from) {
        from = at + 1;
        let Some(&len) = d.get(at + 5) else {
            break;
        };
        let start = at + 6;
        let end = start + 2 * usize::from(len);
        let Some(bytes) = d.get(start..end) else {
            break;
        };
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let Ok(name) = String::from_utf16(&units) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let (class, reference, tag_start) = match declaration_before(d, at) {
            Some(c) => {
                let len = c.len();
                (Some(c), None, at - 6 - len)
            }
            None => {
                let r = reference_before(d, at);
                let back = if at >= 6 && d[at - 6] == 0xff && d[at - 5] == 0x7f {
                    6
                } else {
                    2
                };
                (None, r, at.saturating_sub(back))
            }
        };
        let code = u32_at(d, end + 4).unwrap_or(0);
        let id = u32_at(d, end + 8).unwrap_or(u32::MAX);
        out.push(Node {
            name,
            class,
            reference,
            start: tag_start,
            end,
            code,
            id,
        });
    }
    resolve(&mut out);
    out
}

/// The class a default name belongs to, as a hint where the order alone
/// leaves a choice.
fn hint(name: &str) -> Option<fn(&str) -> bool> {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '<' || c == '>');
    let parameter: fn(&str) -> bool = |c| c.ends_with("Parameter_c") || c.ends_with("Dim_c");
    if dimension_name(name)
        || digits(name)
        || ["Dia.", "Depth", "Angle"].iter().any(|w| name.contains(w))
        || russian_parameter(name)
    {
        return Some(parameter);
    }
    // The default names of Russian parts (mitcad#4551: a sheet metal part
    // whose 84 nodes stayed of an unknown type, its planes among them).
    if name.starts_with("Листовой металл") {
        return Some(|c| c == "moSheetMetal_c" || c == "moTemplateSheetMetal_c");
    }
    if name.starts_with("Развертка") {
        return Some(|c| c == "moFlatPattern_c" || c == "moTemplateFlatPattern_c");
    }
    if name.starts_with("Плоское состояние-<") {
        return Some(|c| c == "moUiBend_c");
    }
    // A hole's or a mirrored hole's cosmetic thread.
    if name.starts_with("Hole Thread") {
        return Some(|c| c == "moCosmeticThread_c" || c == "moDerivedCosmeticThread_c");
    }
    // A cosmetic thread of a revolution's or an extrusion's face
    // (mitcad#2930: a part's second one stayed of an unknown type).
    if name.starts_with("Cosmetic Thread") {
        return Some(|c| c == "moCosmeticThread_c" || c == "moDerivedCosmeticThread_c");
    }
    // Sheet metal's parameter nodes and flat pattern items of other
    // configurations (`Sheet-Metal4`, `Flat-Pattern3`, `Flatten-<Bend1>1`,
    // mitcad#2930).
    if name.starts_with("Sheet-Metal") {
        return Some(|c| c == "moSheetMetal_c" || c == "moTemplateSheetMetal_c");
    }
    if name.starts_with("Flat-Pattern") {
        return Some(|c| c == "moFlatPattern_c" || c == "moTemplateFlatPattern_c");
    }
    if name.starts_with("Flatten-<") {
        return Some(|c| c == "moUiBend_c");
    }
    if name.contains("Hole") || hole_type_name(name) {
        return Some(|c| c == "moHoleWzd_c");
    }
    if name.ends_with("___EndTag___") {
        return Some(|c| c.ends_with("Folder_c"));
    }
    if name.starts_with("CW Face-")
        || name.starts_with("CW Edge-")
        || ["BodyAttrib", "FaceAttrib", "EdgeAttrib"].contains(&base)
    {
        return Some(|c| c.starts_with("moAttribute"));
    }
    if base.ends_with(" Plane") {
        return Some(|c| c == "moRefPlane_c");
    }
    Some(match base {
        "Sketch" => |c| c == "moProfileFeature_c",
        "3DSketch" => |c| c == "mo3DProfileFeature_c",
        "Fillet" => |c| c == "Fillet_c",
        "Chamfer" => |c| c == "Chamfer_c",
        "Revolve" => |c| c == "moRevolution_c",
        "Cut-Revolve" => |c| c == "moRevCut_c",
        // Every class the corpus declares at these names: older saves
        // declare `moBoss_c` and `moCut_c` too (mitcad#2930: a later
        // extrusion of theirs found no class, or a cut took a class
        // declared before its own).
        "Boss-Extrude" | "Cut-Extrude" => {
            |c| matches!(c, "moExtrusion_c" | "moICE_c" | "moBoss_c" | "moCut_c")
        }
        "Plane" => |c| c == "moRefPlane_c",
        "Axis" => |c| c == "moRefAxis_c",
        "Point" => |c| c == "moRefPoint_c",
        "LPattern" => |c| c == "moLPattern_c",
        "CirPattern" => |c| c == "moCirPattern_c",
        "Mirror" => |c| c == "moMirrorPattern_c" || c == "moMirrorSolid_c",
        "Shell" => |c| c == "moShell_c",
        "Draft" => |c| c == "moDraft_c",
        "Split Line" => |c| c == "moPLine_c",
        "Detail Folder" => |c| c == "moDetailFolder_c",
        "DetailItem" => annotation,
        // Sweeps, lofts, helices, composite curves and thin extrusions
        // (mitcad#2930).
        "Sweep" => |c| c == "moSweep_c",
        "Cut-Sweep" => |c| c == "moSweepCut_c",
        "Loft" => |c| c == "moBlend_c",
        "Cut-Loft" => |c| c == "moBlendCut_c",
        "Helix/Spiral" => |c| c == "moHelix_c",
        "CompCurve" => |c| c == "moCompositeCurve_c",
        "Curve" => |c| c == "moRefCurve_c",
        "Extrude-Thin" => |c| c == "moExtruThin_c" || c == "moBossThin_c",
        "Cut-Extrude-Thin" => |c| c == "moCutThin_c",
        // A part's later imported features (`Imported2`, …, in Spanish
        // `Sólido importado2`): the class the first one declared
        // (mitcad#2929, 22 parts' second imported bodies stayed of an
        // unknown type).
        "Imported" | "Sólido importado" => |c| c == "moBaseBody_c",
        // The three planes by their names in older and in Spanish and
        // French parts (`Top`, `Planta`, `Dessus`, …).
        "Top" | "Front" | "Right" | "Planta" | "Alzado" | "Vista lateral" | "Dessus" | "Droite" => {
            |c| c == "moRefPlane_c"
        }
        // Italian parts' planes (`Piano frontale`, `Piano superiore`,
        // `Piano destro`, `Piano1`, mitcad#2930: an Italian part's planes
        // and a plane it shares a class with stayed of an unknown type).
        "Piano" | "Piano frontale" | "Piano superiore" | "Piano destro" => |c| c == "moRefPlane_c",
        // Russian parts' planes (`Спереди`, `Сверху`, `Справа`, `Плоскость`),
        // axes, points, sketches, fillets and chamfers (mitcad#4551).
        "Спереди" | "Сверху" | "Справа" | "Плоскость" => {
            |c| c == "moRefPlane_c"
        }
        "Ось" => |c| c == "moRefAxis_c",
        "Точка" => |c| c == "moRefPoint_c",
        "Эскиз" => |c| c == "moProfileFeature_c",
        "Скругление" => |c| c == "Fillet_c",
        "Фаска" => |c| c == "Chamfer_c",
        // Japanese parts' planes (`正面`, `平面`, `右側面`; `平面1` a plane
        // of the user's), sketches (`ｽｹｯﾁ1`) and extrusions (`押し出し1`,
        // `ｶｯﾄ - 押し出し1`) *(the reported part of 2006: its second and
        // third plane, a later object of the plane class, stayed of an
        // unknown type, mitcad#5441)*.
        "正面" | "平面" | "右側面" => |c| c == "moRefPlane_c",
        "ｽｹｯﾁ" => |c| c == "moProfileFeature_c",
        "押し出し" | "ｶｯﾄ - 押し出し" => {
            |c| matches!(c, "moExtrusion_c" | "moICE_c" | "moBoss_c" | "moCut_c")
        }
        // Japanese parts' fillets (`ﾌｨﾚｯﾄ1`), chamfers (`面取り1`) and shells
        // (`ｼｪﾙ2`) *(the reporter's parts of GitHub #1840, mitcad#5923: a
        // second fillet refers to the class the first declared)*.
        "ﾌｨﾚｯﾄ" => |c| c == "Fillet_c",
        "面取り" => |c| c == "Chamfer_c",
        "ｼｪﾙ" => |c| c == "moShell_c",
        // The sketches of insert bends' sharp and flat states and a flat
        // pattern's bend lines and bounding box (mitcad#5444: two cones'
        // insert bends whose sketches stayed of an unknown type).
        "Sharp-Sketch" | "Flat-Sketch" | "Bend-Lines" | "Bounding-Box" => {
            |c| c == "moProfileFeature_c"
        }
        _ => return None,
    })
}

/// Whether a name is a hole wizard's default name by its hole type rather
/// than the word hole: a counterbore's or countersink's for its fastener
/// (`CBORE for M8 Hex Socket Head Cap Screw1`, `CSK for M5 SFHCS1`), their
/// slots (`CBORE SLOT for M6 Hex Head Bolt1`), a slot by its size (`Ø5.2
/// (5.2) Diameter Slot1`, `Ø6mm Dowel Slot1`), and an Italian part's holes
/// (`Foro filettato M4-1`, `Foro lamato per Vite M4 …`) *(the private
/// corpus: 13 such holes whose class stayed unresolved, every other node's
/// class the same with and without this, mitcad#2930)*.
fn hole_type_name(name: &str) -> bool {
    [
        "CBORE for ",
        "CSK for ",
        "CBORE SLOT for ",
        "CSK SLOT for ",
        "Foro ",
    ]
    .iter()
    .any(|p| name.starts_with(p))
        || [" Diameter Slot", " Dowel Slot", " Tapped Slot"]
            .iter()
            .any(|w| name.contains(w))
}

/// Whether a name is a Russian part's default name of a hole's parameter
/// (`Диаметр сквозного отверстия`, `Глубина сквозного отверстия`, a
/// countersink's `Угол …`): it starts with the word for diameter, depth or
/// angle and, unlike a hole wizard's hole (`Диаметр отверстия Ø6.1
/// (6.1)1`), does not end with a number (mitcad#4551).
pub(crate) fn russian_parameter(name: &str) -> bool {
    ["Диаметр", "Глубина", "Угол"]
        .iter()
        .any(|w| name.starts_with(w))
        && !name.ends_with(|c: char| c.is_ascii_digit())
}

/// A name without its numbers (ASCII digits and points): the default names
/// of one class, in any language, are alike so (`Эскиз1`, `Эскиз6`;
/// `Диаметр отверстия Ø6.1 (6.1)1`, `Диаметр отверстия Ø3.0 (3)1`).
fn unnumbered(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_ascii_digit() && *c != '.')
        .collect()
}

/// Whether a node's default name marks it as one that changes no body (a
/// plane, axis or point, a folder's end, an attribute, an annotation, a
/// parameter, a 3D sketch), for a node whose class stays unresolved.
pub fn passive_name(name: &str) -> bool {
    // A coordinate system, a reference dimension (`RD2`), an attribute's
    // name, an equation's value: no body changes (mitcad#2929).
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if base == "Coordinate System"
        || name == "Value"
        || name == "Name"
        || (base == "RD" && base.len() < name.len())
    {
        return true;
    }
    hint(name).is_some_and(|fits| {
        [
            "moRefPlane_c",
            "moRefAxis_c",
            "moRefPoint_c",
            "moFtrFolder_c",
            "moAttribute_c",
            "moNoteData_c",
            "moDetailFolder_c",
            "moLengthParameter_c",
            "mo3DProfileFeature_c",
            "moCosmeticThread_c",
            "moSheetMetal_c",
            "moFlatPattern_c",
            "moUiBend_c",
        ]
        .iter()
        .any(|c| fits(c))
    })
}

/// Whether a name is all digits (a parameter's, or a feature's the user
/// named so).
fn digits(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
}

/// Whether a node's default name is a dimension's or a parameter's (`D1`,
/// `4`, `Hole Dia.`), for a node whose class stays unresolved.
pub fn parameter_name(name: &str) -> bool {
    hint(name).is_some_and(|fits| fits("moLengthParameter_c"))
}

/// Classes of annotations (notes, datums, tolerances): they change no body.
pub(crate) fn annotation(class: &str) -> bool {
    [
        "moNote",
        "moDatum",
        "moGtol",
        "moDetail",
        "moDimXpert",
        "moSFSymbol",
        "moWeld",
    ]
    .iter()
    .any(|p| class.starts_with(p))
}

/// Ties each reference to a class declared at an earlier node. The
/// archive numbers classes in the order it declares them, so the
/// references, by their indices, take declared classes in that order, each
/// class one index, each declared before the reference's first node. Of
/// those assignments the ones whose classes fit the most default names
/// (no name may contradict its class; a reference may stay untied, its
/// class one declared where no named node is) are taken: a reference whose
/// nodes' names suggest a class takes its class in the one that ties the
/// latest classes to the latest references; one without a suggestion only
/// where every such assignment ties it to the same class. A name no default
/// name of [`hint`] knows suggests the class of an earlier node named alike
/// but for its numbers ([`unnumbered`]: a part's tree in a language the
/// hints do not know, mitcad#4551), without excluding the others. Else it
/// is left unresolved: a wrong class would also misplace the references
/// after it.
///
/// A feature's code tells some classes apart ([`code_allows`]). A feature
/// whose class stays open among planes, axes, points, coordinate systems
/// and annotations only is [`REFERENCE_GEOMETRY`] *(NIST's CTC 2, CTC 4 and
/// FTC 8: coordinate systems named after their datums, `DEF`, a point's or
/// an axis's class as likely)*.
/// *(Taking one reference at a time, the last suggested class: a circular
/// pattern's angle tied to the integer class declared after it, which left
/// no class for a later fillet's reference, of an unknown type,
/// mitcad#2929.)*
pub(crate) fn resolve(nodes: &mut [Node]) {
    // (node position, class) of the declarations in order.
    let declarations: Vec<(usize, String)> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| n.class.clone().map(|c| (i, c)))
        .collect();
    let mut refs: Vec<u32> = nodes
        .iter()
        .filter(|n| n.class.is_none())
        .filter_map(|n| n.reference)
        .collect();
    refs.sort_unstable();
    refs.dedup();
    let (m, n) = (refs.len(), declarations.len());
    if m == 0 || n == 0 {
        return;
    }
    // How well each reference fits each class: None where it may not take
    // it, 1 where its nodes' names suggest it, a little where they suggest
    // nothing.
    let score: Vec<Vec<Option<f64>>> = refs
        .iter()
        .map(|&r| {
            let users: Vec<(usize, &Node)> = nodes
                .iter()
                .enumerate()
                .filter(|(_, x)| x.class.is_none() && x.reference == Some(r))
                .collect();
            let first = users.iter().map(|(k, _)| *k).min().unwrap_or(0);
            // A feature (it has an id) whose name merely looks like a
            // parameter's, all digits (a cut named `1`, mitcad#2930): no
            // hint.
            let hints: Vec<fn(&str) -> bool> = users
                .iter()
                .filter_map(|(_, x)| {
                    hint(&x.name).filter(|_| !(x.id != u32::MAX && digits(&x.name)))
                })
                .collect();
            // The names of its nodes without their numbers, for a class
            // declared at a node named alike (mitcad#4551).
            let own: Vec<String> = users
                .iter()
                .map(|(_, x)| unnumbered(&x.name))
                .filter(|o| !o.is_empty())
                .collect();
            declarations
                .iter()
                .map(|(pos, class)| {
                    if *pos >= first
                        || !hints.iter().all(|fits| fits(class))
                        || !users.iter().all(|(_, x)| code_allows(x, class))
                    {
                        None
                    } else if hints.is_empty() && !own.contains(&unnumbered(&nodes[*pos].name)) {
                        Some(0.01)
                    } else {
                        Some(1.0)
                    }
                })
                .collect()
        })
        .collect();
    // best[i][j]: the most for the first i references, their classes
    // below j; rest[i][j]: for references i.. on, their classes from j on.
    let mut best = vec![vec![0.0_f64; n + 1]; m + 1];
    for i in 0..m {
        for j in 1..=n {
            let taken = score[i][j - 1].map_or(f64::NEG_INFINITY, |s| best[i][j - 1] + s);
            best[i + 1][j] = best[i + 1][j - 1].max(best[i][j]).max(taken);
        }
    }
    let mut rest = vec![vec![0.0_f64; n + 1]; m + 1];
    for i in (0..m).rev() {
        rest[i][n] = rest[i + 1][n];
        for j in (0..n).rev() {
            let taken = score[i][j].map_or(f64::NEG_INFINITY, |s| s + rest[i + 1][j + 1]);
            rest[i][j] = rest[i][j + 1].max(rest[i + 1][j]).max(taken);
        }
    }
    let total = best[m][n];
    let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
    // The classes each reference takes in some best assignment.
    let options: Vec<Vec<usize>> = (0..m)
        .map(|i| {
            (0..n)
                .filter(|&j| {
                    score[i][j].is_some_and(|s| same(best[i][j] + s + rest[i + 1][j + 1], total))
                })
                .collect()
        })
        .collect();
    // One best assignment, the latest classes to the latest references.
    let mut chosen: Vec<Option<usize>> = vec![None; m];
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 {
        let v = best[i][j];
        if score[i - 1][j - 1].is_some_and(|s| same(best[i - 1][j - 1] + s, v)) {
            chosen[i - 1] = Some(j - 1);
            i -= 1;
            j -= 1;
        } else if same(best[i][j - 1], v) {
            j -= 1;
        } else {
            i -= 1;
        }
    }
    for node in nodes.iter_mut().filter(|x| x.class.is_none()) {
        let Some(k) = node.reference.and_then(|r| refs.binary_search(&r).ok()) else {
            continue;
        };
        let hinted = score[k].iter().flatten().any(|&s| s >= 1.0);
        let passive = |&j: &usize| {
            let class = declarations[j].1.as_str();
            annotation(class)
                || matches!(
                    class,
                    "moCoordSys_c" | "moRefPoint_c" | "moRefAxis_c" | "moRefPlane_c"
                )
        };
        // (An extrusion, a cut and the like have low bits in their codes.)
        let open = node.id != u32::MAX
            && node.code != 0
            && node.code & 0xffff == 0
            && options[k].len() > 1
            && options[k].iter().all(passive);
        let pick = match (&options[k][..], chosen[k]) {
            ([only], _) => Some(*only),
            (_, Some(c)) if hinted && options[k].contains(&c) => Some(c),
            _ => None,
        };
        node.class = pick
            .map(|c| declarations[c].1.clone())
            .or_else(|| open.then(|| REFERENCE_GEOMETRY.to_owned()));
    }
}

/// Whether a feature node's code goes with a class: the lowest bit is set
/// for a split line and a chamfer, never for a fillet, a draft, a point, an
/// axis or a coordinate system *(the declared nodes of 1598 parts, mitcad#2930)*.
/// Every class goes with a node without a code or a feature id.
fn code_allows(node: &Node, class: &str) -> bool {
    if node.id == u32::MAX || node.code == 0 {
        return true;
    }
    match class {
        "moPLine_c" | "Chamfer_c" => node.code & 1 == 1,
        "Fillet_c" | "moDraft_c" | "moRefPoint_c" | "moRefAxis_c" | "moCoordSys_c" => {
            node.code & 1 == 0
        }
        _ => true,
    }
}

/// A dimension node's value (metres or radians): after its name a u32, a
/// u32, `ff ff ff ff`, a u32, in newer files an empty string, a u16, then
/// the value.
pub fn dimension_value(d: &[u8], node: &Node) -> Option<f64> {
    f64_at(d, value_offset(d, node)?).filter(|v| v.is_finite())
}

/// Where a dimension node's value is (see [`dimension_value`]). In a
/// model stream ([`model_stream`]) a u32 0 more comes before the u16
/// *(the reported part of 2006: the value 22 bytes after the name, 0.05 m
/// for its square's sides, 0.03 m for its extrusion's depth and 0.02 m for
/// its hole's diameter, mitcad#5441)*, except in a node laid out as parts
/// saved before 2006 lay it out ([`earlier_model_node`]): there the value
/// lies where a feature stream keeps it, 18 bytes after the name.
pub(crate) fn value_offset(d: &[u8], node: &Node) -> Option<usize> {
    let mut at = node.end + 16;
    if model_stream(d) {
        return Some(if earlier_model_node(d, node) {
            at + 2
        } else {
            at + 6
        });
    }
    if d.get(at..at + 3) == Some(&STRING[..]) {
        at += 4 + 2 * usize::from(*d.get(at + 3)?);
    } else if short_node(d, node) {
        return Some(node.end + 14);
    }
    Some(at + 2)
}

/// Whether a dimension node of a feature stream keeps no u32 before the u16
/// that its value follows: its value lies 14 bytes after the name, then come
/// three zero bytes, the running number and 8 zero bytes *(one part of the
/// private corpus, its four dimensions; no other node of 1349 parts looks
/// so, mitcad#6526)*.
fn short_node(d: &[u8], node: &Node) -> bool {
    let e = node.end;
    let zeros = |from: usize, to: usize| d.get(from..to).is_some_and(|z| z.iter().all(|&b| b == 0));
    f64_at(d, e + 14).is_some_and(|v| v.is_finite() && (1e-9..1e3).contains(&v.abs()))
        && zeros(e + 22, e + 25)
        && u32_at(d, e + 25).is_some_and(|n| (1..1 << 20).contains(&n))
        && zeros(e + 29, e + 37)
}

/// Where a dimension node of a feature stream keeps the points it is
/// measured between (f64, metres): after its value three zero bytes, a
/// running number (u32) and 14 bytes, 16 in newer files, whose nodes keep an
/// empty string before the value *(every face move of the private corpus and
/// NIST's CTC 3, mitcad#6526)*.
pub fn measured_offset(d: &[u8], node: &Node) -> Option<usize> {
    let newer = d.get(node.end + 16..node.end + 19) == Some(&STRING[..]);
    Some(value_offset(d, node)? + 8 + 7 + if newer { 16 } else { 14 })
}

/// Whether a dimension node of a model stream ([`model_stream`]) is laid
/// out as parts saved before 2006 lay it out (`_MO_VERSION_1950`,
/// mitcad#5458) rather than as the part of 2006 (mitcad#5441). After the
/// value both keep three zero bytes and a u32 that runs on through the
/// part; the part of 2006 keeps a u32 0 more before its value (22 bytes
/// after the name) and 8 zero bytes after the running number, the earlier
/// parts neither (the value 18 bytes after the name, as in a feature
/// stream). A node with both runs of zeros is the 2006 layout; else one
/// with the three zero bytes after a value 18 bytes on is the earlier one
/// *(the corpus's part of `_MO_VERSION_1950`: every sketch dimension, the
/// extrusions' depths and the draft's angle; the reported part of 2006:
/// every node the 2006 layout)*. A node with neither is read as 2006's.
pub fn earlier_model_node(d: &[u8], node: &Node) -> bool {
    let zeros = |from: usize, to: usize| d.get(from..to).is_some_and(|z| z.iter().all(|&b| b == 0));
    let e = node.end;
    if !model_stream(d) || (zeros(e + 16, e + 22) && zeros(e + 37, e + 45)) {
        return false;
    }
    zeros(e + 16, e + 18) && zeros(e + 26, e + 29)
}

/// Whether a feature node is suppressed in the configuration the stream
/// is of: after its name a u32 0, its code, its id, a u32 0, in newer
/// saves an empty string (4 bytes), 6 zero bytes, a u16 count of 6-byte
/// entries, then (after 4 more bytes when there is none) a u16 1 *(the
/// private corpus's 241 parts with patterns: set on 24 patterns, 5
/// fillets, a chamfer, 64 extrusions and 9 holes' cosmetic threads, none
/// of which a stored face names, and on no feature that one names; with
/// another count, or a value other than 0 and 1 there, it is not read)*.
pub fn suppressed(d: &[u8], node: &Node) -> bool {
    let e = node.end;
    // The word right after the name, else 0, is 1 on a feature suppressed
    // in every configuration and on the sketch it consumes *(the private
    // corpus: 17 parts; on flat patterns, and on extrusions, cuts, a
    // revolution, a wrap and 24 chamfers none of which leaves material or
    // a face in the stored bodies, mitcad#2930)*; another value there (2, 4)
    // is not read.
    if u32_at(d, e) == Some(1) && matches!(node.code >> 24, 0x40 | 0xc0) {
        return true;
    }
    let shift = if d.get(e + 16..e + 20) == Some(&[0xff, 0xfe, 0xff, 0x00][..]) {
        4
    } else {
        0
    };
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|z| z.iter().all(|&x| x == 0));
    if !zero(e + 12, e + 16) || !zero(e + 16 + shift, e + 22 + shift) {
        return false;
    }
    match u16_at(d, e + 22 + shift) {
        Some(0) => u16_at(d, e + 28 + shift) == Some(1),
        Some(1) => u16_at(d, e + 30 + shift) == Some(1),
        _ => false,
    }
}

/// Whether a hole wizard's hole is suppressed, by the flag in its data
/// `from..to` (after its sizes), where its node's own place
/// ([`suppressed`]) holds its sketches: the first block `04 00 00 00 fb ff
/// ff ff`, a u32 0, a u16 and two zero bytes, then 12 zero bytes and the
/// flag, a u32 0 or 1. None where the block is not found or something else
/// follows it (a tapped hole's cosmetic thread object: its threads carry
/// the flag) *(the private corpus's 241 parts with patterns: 1 on 4 holes
/// and 0 on 164; none of the four is named by a stored face, 162 of the
/// others are)*.
pub fn hole_suppressed(d: &[u8], from: usize, to: usize) -> Option<bool> {
    const BLOCK: [u8; 12] = [4, 0, 0, 0, 0xfb, 0xff, 0xff, 0xff, 0, 0, 0, 0];
    let span = d.get(from..to.min(d.len()))?;
    let at = from + span.windows(BLOCK.len()).position(|w| w == BLOCK)?;
    let tail = d.get(at + 14..at + 32)?;
    if tail[..2] != [0, 0] || tail[2..14].iter().any(|&b| b != 0) {
        return None;
    }
    match u32_at(d, at + 28)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// The depths a hole wizard's hole was cut to (metres), one for each of its
/// points, from its record after its sizes, looked for in `from..to`: a u32
/// type (200 to 299: 200s and 210s counterbores, 220s drilled holes, 230s
/// through holes, 240s and 250s tapped ones), two u32s and a string (its
/// standard); then further strings, and after an empty one and a u32 0 a
/// count and that many pairs of a point's number (rising) and its depth.
/// None where the record keeps no such list *(NIST's models and 700 parts
/// of the private corpus: the depth equals the hole's `… Depth` on every
/// blind hole and on every through one that leaves by a flat face; 7
/// through holes of CTC 2, FTC 7 and FTC 10 that leave by a round or an
/// open one have a larger one, mitcad#2930)*.
pub fn hole_depths(d: &[u8], from: usize, to: usize) -> Option<Vec<f64>> {
    /// How far after the record's start its list lies at most.
    const REACH: usize = 1200;
    let to = to.min(d.len());
    (from..to)
        .filter(|&q| {
            d.get(q + 12..q + 15) == Some(&STRING[..])
                && d.get(q + 15).is_some_and(|&n| n > 0)
                && u32_at(d, q).is_some_and(|kind| (200..300).contains(&kind))
        })
        .find_map(|start| {
            (start + 12..to.min(start + REACH)).find_map(|q| point_depths_at(d, q, to))
        })
}

/// The list of [`hole_depths`] at `q`: an empty string, a u32 0, the count,
/// then each point's number and depth, all before `to`.
fn point_depths_at(d: &[u8], q: usize, to: usize) -> Option<Vec<f64>> {
    if d.get(q..q + 3) != Some(&STRING[..]) || d.get(q + 3..q + 8)?.iter().any(|&b| b != 0) {
        return None;
    }
    let count = u32_at(d, q + 8)? as usize;
    if !(1..=4096).contains(&count) || q + 12 + 12 * count > to {
        return None;
    }
    let mut last = None;
    let mut depths = Vec::with_capacity(count);
    for k in 0..count {
        let at = q + 12 + 12 * k;
        let (point, depth) = (u32_at(d, at)?, f64_at(d, at + 4)?);
        if last.is_some_and(|l| point <= l) || !(1e-6..10.0).contains(&depth) {
            return None;
        }
        last = Some(point);
        depths.push(depth);
    }
    Some(depths)
}

/// An integer parameter's value (a pattern's count): a u32 where a length
/// keeps its double *(NIST's models: every linear and circular pattern's
/// counts)*.
pub fn integer_value(d: &[u8], node: &Node) -> Option<u32> {
    u32_at(d, value_offset(d, node)?)
}

/// The feature ids the face ids in `d[from..to]` derive from the feature
/// `id`: a face id is the id of the feature that made the face, a u32
/// stamp of that feature (neither 0 nor all ones) and the face's number;
/// a face a feature made as a copy of another (a pattern's) is written as
/// its own face id, and 8 bytes after the stamp the id and stamp of the
/// feature whose face it copies *(NIST's models: every linear and
/// circular pattern names the features it copies so, a pattern of a
/// pattern both the inner pattern and its feature)*. In the order first
/// seen, without `id`.
pub fn feature_ids_after(d: &[u8], id: u32, from: usize, to: usize) -> Vec<u32> {
    let mut out = Vec::new();
    if id == 0 || id == u32::MAX {
        return out;
    }
    let to = to.min(d.len());
    let stamp = |at: usize| u32_at(d, at).filter(|s| *s != 0 && *s != u32::MAX);
    let key = id.to_le_bytes();
    let mut at = from;
    while let Some(k) = find(d, &key, at) {
        if k + 24 > to {
            break;
        }
        at = k + 1;
        if stamp(k + 4).is_none() || stamp(k + 20).is_none() {
            continue;
        }
        if let Some(x) = u32_at(d, k + 16).filter(|x| *x != id && *x != 0 && *x != u32::MAX)
            && !out.contains(&x)
        {
            out.push(x);
        }
    }
    out
}

/// Whether a node is one of the tree's planes or axes: by its class, or by
/// its name where its class stays unresolved or another (the default
/// names, `Plane1`, `Axis2`). A feature stream may refer to the plane
/// class without declaring it anywhere in the stream *(NIST's public test
/// model CTC 2: its planes refer to a class the stream never declares;
/// mitcad#5448)*.
pub(crate) fn plane_or_axis(node: &Node) -> bool {
    let reference = |c: &str| c == "moRefPlane_c" || c == "moRefAxis_c";
    node.class.as_deref().is_some_and(reference)
        || hint(&node.name).is_some_and(|fits| fits("moRefPlane_c") || fits("moRefAxis_c"))
}

#[cfg(test)]
mod hint_tests {
    /// Insert bends' sketches and a flat pattern's, whose class reference
    /// stays open, are sketches by their default names (mitcad#5444); the
    /// classes declared after them are not theirs.
    #[test]
    fn insert_bends_sketches_by_their_names() {
        let node = |name: &str, class: Option<&str>, reference: Option<u32>| super::Node {
            name: name.into(),
            class: class.map(Into::into),
            reference,
            start: 0,
            end: 0,
            code: 0,
            id: 0,
        };
        let mut nodes = vec![
            node("Sketch1", Some("moProfileFeature_c"), None),
            node("Revolve1", Some("moRevolution_c"), None),
            node("Flatten-Bends2", Some("moFlattenBends_c"), None),
            node("Sharp-Sketch2", None, Some(10)),
            node("RoundBend1", Some("moOneBend_c"), None),
            node("Process-Bends2", Some("moProcessBends_c"), None),
            node("Flat-Sketch2", None, Some(10)),
            node("Bend-Lines4", None, Some(10)),
            node("Bounding-Box4", None, Some(10)),
        ];
        super::resolve(&mut nodes);
        for n in &nodes[3..] {
            if n.reference.is_some() {
                assert_eq!(n.class.as_deref(), Some("moProfileFeature_c"), "{}", n.name);
            }
        }
    }
}

#[cfg(test)]
mod model_stream_tests {
    use super::*;

    fn declare(d: &mut Vec<u8>, class: &str) {
        d.extend_from_slice(&[0xff, 0xff, 0x01, 0x00]);
        d.extend_from_slice(&(class.len() as u16).to_le_bytes());
        d.extend_from_slice(class.as_bytes());
    }

    fn string(d: &mut Vec<u8>, tag: u16, text: &str) {
        d.extend_from_slice(&tag.to_le_bytes());
        d.extend_from_slice(&STRING);
        let units: Vec<u16> = text.encode_utf16().collect();
        d.push(units.len() as u8);
        for u in units {
            d.extend_from_slice(&u.to_le_bytes());
        }
    }

    /// A model stream of a part saved before the feature stream was kept
    /// (mitcad#5441): the part's header with strings of its own, its tree
    /// (a folder, a dimension whose value lies 4 bytes further on than in
    /// a feature stream), then its relations and what follows them.
    fn model() -> Vec<u8> {
        let mut d = Vec::new();
        declare(&mut d, "moPart_c");
        declare(&mut d, "moHeader_c");
        // The header's log: a string of no reference tag, and one of a
        // reference that follows no declaration.
        string(&mut d, 0x0002, "author");
        d.extend_from_slice(&[0; 8]);
        string(&mut d, 0x803e, "");
        d.extend_from_slice(&[0; 8]);
        declare(&mut d, "moDetailCabinet_c");
        string(&mut d, 0x8041, "Annotations");
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
        d.extend_from_slice(&[0; 16]);
        declare(&mut d, "moLengthParameter_c");
        string(&mut d, 0x8041, "D1");
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
        d.extend_from_slice(&[0; 10]);
        d.extend_from_slice(&0.03f64.to_le_bytes());
        d.extend_from_slice(&[0; 16]);
        declare(&mut d, "moRelMgr_c");
        string(&mut d, 0x8041, "Units");
        d.extend_from_slice(&[0; 16]);
        d
    }

    #[test]
    fn a_model_stream_s_tree_and_its_dimension() {
        let d = model();
        assert!(model_stream(&d));
        let end = model_tree_end(&d);
        assert_eq!(&d[end + 6..end + 16], b"moRelMgr_c");
        let tree = &d[..end];
        let found = nodes(tree);
        let names: Vec<&str> = found.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Annotations", "D1"]);
        assert_eq!(found[0].class.as_deref(), Some("moDetailCabinet_c"));
        assert_eq!(found[0].id, 1);
        assert_eq!(found[1].class.as_deref(), Some("moLengthParameter_c"));
        assert_eq!(dimension_value(tree, &found[1]), Some(0.03));
        // A feature stream is no model stream; a model stream without the
        // relations' declaration is its tree whole.
        assert!(!model_stream(&d[2..]));
        assert_eq!(model_tree_end(&d[..end]), end);
        assert!(!earlier_model_node(tree, &found[1]));
    }

    /// A model stream whose dimension nodes are laid out as parts saved
    /// before 2006 lay them out (mitcad#5458): the value 18 bytes after
    /// the name, then three zero bytes, the running number and at once the
    /// sketch dimension's kind, the u16 2 and its flag; also a value whose
    /// low four bytes are zero (0.5 m).
    #[test]
    fn a_model_stream_s_dimension_laid_out_as_before_2006() {
        for value in [0.1f64, 0.5] {
            let mut d = Vec::new();
            declare(&mut d, "moPart_c");
            declare(&mut d, "moHeader_c");
            string(&mut d, 0x0002, "author");
            d.extend_from_slice(&[0; 8]);
            declare(&mut d, "moDetailCabinet_c");
            string(&mut d, 0x8048, "Annotations");
            d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
            d.extend_from_slice(&[0; 16]);
            declare(&mut d, "moLengthParameter_c");
            string(&mut d, 0x8048, "D1");
            d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
            d.extend_from_slice(&[0; 6]);
            d.extend_from_slice(&value.to_le_bytes());
            d.extend_from_slice(&[0, 0, 0, 0x3c, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
            d.extend_from_slice(&[0, 0, 0, 0, 0x66, 0x80, 1, 0, 0x66, 0x80, 3, 0]);
            d.extend_from_slice(&[1, 0, 1, 0, 1, 0, 0, 0]);
            let found = nodes(&d);
            assert_eq!(found[1].name, "D1");
            assert!(earlier_model_node(&d, &found[1]));
            assert_eq!(dimension_value(&d, &found[1]), Some(value));
        }
    }
}
