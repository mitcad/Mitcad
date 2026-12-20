// SPDX-License-Identifier: MIT
//! What a drawing keeps of a file without reading it (file fidelity,
//! follow-up of mitcad#4733 and mitcad#4736): DXF groups as the file has
//! them, so that a writer puts them back unchanged.
//!
//! - [`Attached`]: what any entity, table entry or object may carry for
//!   other applications: its extension dictionary, its reactors and its
//!   extended data (XDATA), per application.
//! - [`RawEntity`]: an entity MitCad does not read (its type, its groups,
//!   the records that follow it), kept with its handle and its common
//!   properties, drawn by nothing.
//! - [`RawObject`]: an object of the file's `OBJECTS` section the drafting
//!   does not model (dictionaries, `XRECORD`s, layouts, applications' own
//!   objects), or a table record it does not model (`APPID`, `VPORT`, a
//!   table's own record), kept by handle in the drawing's object store
//!   ([`crate::Drafting::objects`]).
//!
//! Raw groups are as the file wrote them: in its units and its angles,
//! never converted.

use serde::{Deserialize, Serialize};

use crate::handle::Handle;
use crate::rect::Extent;
use crate::store::StoreItem;
use crate::tables::DxfValue;

/// Whether this is no handle (for `skip_serializing_if`).
pub(crate) fn no_handle(h: &Handle) -> bool {
    h.is_none()
}

/// One DXF group as the file has it: its code and its value's text.
/// Saved as `[code, "value"]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawGroup(pub i32, pub String);

impl RawGroup {
    pub fn new(code: i32, value: impl Into<String>) -> RawGroup {
        RawGroup(code, value.into())
    }

    pub fn code(&self) -> i32 {
        self.0
    }

    pub fn value(&self) -> &str {
        &self.1
    }
}

/// One application's extended data (DXF 1001 and the groups after it up
/// to the next 1001), as the file has them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct XData {
    /// DXF 1001: the application's name (its `APPID` entry).
    pub app: String,
    /// The groups after it (1000 to 1071).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RawGroup>,
}

/// What an entity, a table entry or an object carries for other
/// applications. Each field is left out of the saved form when empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attached {
    /// DXF 102 `{ACAD_XDICTIONARY` with 360: its extension dictionary (a
    /// raw object); none when 0.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub xdictionary: Handle,
    /// DXF 102 `{ACAD_REACTORS` with 330: the objects that follow it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactors: Vec<Handle>,
    /// DXF 1001 on: other applications' extended data, per application.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub xdata: Vec<XData>,
    /// Other applications' DXF 102 groups (`{NAME` … `}`), braces
    /// included, as the file has them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub app_groups: Vec<RawGroup>,
}

impl Attached {
    /// Whether it carries nothing.
    pub fn is_empty(&self) -> bool {
        self.xdictionary.is_none()
            && self.reactors.is_empty()
            && self.xdata.is_empty()
            && self.app_groups.is_empty()
    }

    /// The extended data of an application (names compare without case).
    pub fn xdata_of(&self, app: &str) -> Option<&XData> {
        self.xdata.iter().find(|x| x.app.eq_ignore_ascii_case(app))
    }

    /// The rectangle a drawing sheet's line is a side of (mitcad#5618):
    /// the number after [`SHEET_ITEM_APP`]'s `rectangle` group.
    pub fn sheet_rectangle(&self) -> Option<u64> {
        let groups = &self.xdata_of(SHEET_ITEM_APP)?.groups;
        let at = rectangle_group(groups)?;
        let id = groups.get(at + 1).filter(|g| g.code() == 1071)?;
        id.value().trim().parse().ok()
    }

    /// A copy's tie to its rectangle (mitcad#5618): to the copy of the
    /// rectangle's first side, as `renamed` gives it, or none when that
    /// side was not copied with it (the copy a line of its own).
    pub fn retie_sheet_rectangle(&mut self, renamed: impl Fn(Handle) -> Option<Handle>) {
        let Some(old) = self.sheet_rectangle() else {
            return;
        };
        let Some(x) = self
            .xdata
            .iter_mut()
            .find(|x| x.app.eq_ignore_ascii_case(SHEET_ITEM_APP))
        else {
            return;
        };
        let Some(at) = rectangle_group(&x.groups) else {
            return;
        };
        match renamed(Handle(old)) {
            Some(new) => x.groups[at + 1] = RawGroup::new(1071, new.0.to_string()),
            None => {
                x.groups.drain(at..at + 2);
            }
        }
        self.xdata
            .retain(|x| !(x.app.eq_ignore_ascii_case(SHEET_ITEM_APP) && x.groups.is_empty()));
    }
}

/// MitCad's extended data on a drawing sheet's own item kept in its paper
/// space (mitcad#5618), for what the entity has no field for: a side of a
/// rectangle drawn on the sheet carries a 1000 group `rectangle` and a
/// 1071 group with the rectangle's number (its first side's handle); a
/// text in a style a 1000 group for each of `bold`, `italic` and
/// `underline` it has. Written by the model (`mitcad-model`'s drawing).
pub const SHEET_ITEM_APP: &str = "MITCAD_SHEET_ITEM";

/// Where a sheet item's `rectangle` group is in its extended data.
fn rectangle_group(groups: &[RawGroup]) -> Option<usize> {
    groups
        .iter()
        .position(|g| g.code() == 1000 && g.value().trim().eq_ignore_ascii_case("rectangle"))
}

/// An object or a table record kept as the file has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawObject {
    /// DXF 0: what it is (`DICTIONARY`, `XRECORD`, `LAYOUT`, `APPID`,
    /// `TABLE`, …).
    #[serde(rename = "type")]
    pub kind: String,
    /// DXF 5.
    pub handle: Handle,
    /// Its other groups in the file's order (its owner, 330, among them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RawGroup>,
}

impl RawObject {
    /// The first value of a group.
    pub fn value(&self, code: i32) -> Option<&str> {
        self.groups
            .iter()
            .find(|g| g.0 == code)
            .map(|g| g.1.as_str())
    }
}

/// Objects take no place: the object store's index stays empty.
impl StoreItem for RawObject {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn extent(&self) -> Extent {
        Extent::Empty
    }
}

/// An entity MitCad does not read: its DXF type and groups, kept so that
/// a writer puts it back unchanged. Its handle and common properties are
/// the entity's own ([`crate::Entity`]); its groups are the rest: those of
/// its own subclasses (and any of `AcDbEntity`'s that are not common
/// properties), in the file's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawEntity {
    /// DXF 0: its type as the file names it.
    pub dxf_type: String,
    /// Its groups but its handle (5), owner (330), extension dictionary
    /// and reactors, common properties and extended data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RawGroup>,
    /// The records that follow it as they are, each with its handle (a
    /// 3D `POLYLINE`'s `VERTEX`es, a block reference's `ATTRIB`s, the
    /// `SEQEND`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub followers: Vec<RawObject>,
}

/// The value of a group by DXF's ranges of group codes: whole numbers,
/// real numbers or texts (handles and names are texts).
pub fn dxf_value(code: i32, text: &str) -> DxfValue {
    let t = text.trim();
    let real = matches!(code, 10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059);
    let int = matches!(
        code,
        60..=99
            | 160..=179
            | 270..=299
            | 370..=389
            | 400..=409
            | 420..=429
            | 440..=459
            | 1060..=1071
    );
    if real && let Ok(v) = t.parse::<f64>() {
        return DxfValue::Real(v);
    }
    if int && let Ok(v) = t.parse::<i64>() {
        return DxfValue::Int(v);
    }
    DxfValue::Text(text.to_string())
}
