// SPDX-License-Identifier: MIT
//! The stored layouts of a dynamic block's parameters and actions
//! (mitcad#5191), read where the sample drawings of `mitcad_testfiles`
//! (`dwg/samples`, R2010) show them: the linear, XY, flip, alignment,
//! base point, visibility, lookup and horizontal and vertical constraint
//! parameters, and the move, stretch, flip, scale and lookup actions
//! (`core/drafting/README.md`, "Dynamic blocks"). A node of another class,
//! or one whose data does not read to its end in its layout, is not
//! decoded and stays as stored.
//!
//! Every node starts with the same head: an evaluation expression (BL -1,
//! BL, BL, BS -9999, BL the node's id in the graph), then the element
//! (T its name, BL, BL, BL); a parameter then has two flags (B, B). The
//! ids are what nodes name each other by ([`Connection`]); the handles of
//! an action's selection come first in its handle stream.
//!
//! The data is the same in every version from R2004 on (mitcad#5230):
//! [`super::versions`] reads each version's frame around it, and a text
//! (T) is read from the string stream from R2007 on, inline (8-bit
//! characters) before.

use mitcad_dwg::Version;
use mitcad_dwg::bits::BitReader;
use serde::Serialize;

use super::versions::{kept, node_frame};
use crate::handle::Handle;
use crate::raw::RawObject;

/// What a decoded parameter is, by its class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterKind {
    /// `BLOCKLINEARPARAMETER`: a distance between two points.
    Linear,
    /// `BLOCKXYPARAMETER`: a horizontal and a vertical distance.
    Xy,
    /// `BLOCKFLIPPARAMETER`: flipped about its line or not.
    Flip,
    /// `BLOCKALIGNMENTPARAMETER`: no value of its own.
    Alignment,
    /// `BLOCKBASEPOINTPARAMETER`: the block's base point, no value.
    BasePoint,
    /// `BLOCKVISIBILITYPARAMETER`: the visibility state.
    Visibility,
    /// `BLOCKLOOKUPPARAMETER`: a row of its lookup table.
    Lookup,
    /// `BLOCKHORIZONTALCONSTRAINTPARAMETER`: a distance the block's
    /// constraints drive.
    HorizontalConstraint,
    /// `BLOCKVERTICALCONSTRAINTPARAMETER`: a distance the block's
    /// constraints drive.
    VerticalConstraint,
}

impl ParameterKind {
    /// A decoded parameter's kind by its class's DXF name.
    pub fn of(class: &str) -> Option<ParameterKind> {
        Some(match class.trim().to_ascii_uppercase().as_str() {
            "BLOCKLINEARPARAMETER" => ParameterKind::Linear,
            "BLOCKXYPARAMETER" => ParameterKind::Xy,
            "BLOCKFLIPPARAMETER" => ParameterKind::Flip,
            "BLOCKALIGNMENTPARAMETER" => ParameterKind::Alignment,
            "BLOCKBASEPOINTPARAMETER" => ParameterKind::BasePoint,
            "BLOCKVISIBILITYPARAMETER" => ParameterKind::Visibility,
            "BLOCKLOOKUPPARAMETER" => ParameterKind::Lookup,
            "BLOCKHORIZONTALCONSTRAINTPARAMETER" => ParameterKind::HorizontalConstraint,
            "BLOCKVERTICALCONSTRAINTPARAMETER" => ParameterKind::VerticalConstraint,
            _ => return None,
        })
    }

    /// Whether a reference's value of it can be set: a distance, a flip,
    /// the visibility state or a lookup row (a lookup parameter only when
    /// its table looks up in reverse, [`LookupColumn::reverse`]).
    pub fn settable(self) -> bool {
        matches!(
            self,
            ParameterKind::Linear
                | ParameterKind::Xy
                | ParameterKind::Flip
                | ParameterKind::Visibility
                | ParameterKind::Lookup
        )
    }
}

/// The values a distance may take: its flags (8: a list), the range and
/// increment as stored, and the list.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ValueSet {
    pub flags: i32,
    pub min: f64,
    pub max: f64,
    pub increment: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<f64>,
}

impl ValueSet {
    /// The flag of a list of values.
    pub const LIST: i32 = 8;

    /// The list a value must be one of; None when any value goes.
    pub fn allowed(&self) -> Option<&[f64]> {
        (self.flags & ValueSet::LIST != 0 && !self.list.is_empty()).then_some(self.list.as_slice())
    }
}

/// A decoded parameter of a dynamic block.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Parameter {
    /// Its node.
    pub node: Handle,
    /// Its id in the graph.
    pub id: u32,
    pub class: String,
    pub kind: ParameterKind,
    pub name: String,
    /// What a person sees it as (`Door Size`); an XY parameter's
    /// horizontal one.
    pub label: String,
    pub description: String,
    /// An XY parameter's vertical label and description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_description: Option<String>,
    /// Its points in the block's coordinates: base and end, or its one
    /// point.
    pub points: Vec<[f64; 2]>,
    /// Where a distance's change is taken from: 0 its base (the end
    /// moves), 1 its middle (both move).
    pub base_location: i16,
    /// A distance's values (linear, constraint), an XY parameter's
    /// horizontal ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<ValueSet>,
    /// An XY parameter's vertical values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_values: Option<ValueSet>,
    /// A flip's two states (as stored, then flipped) or a visibility
    /// parameter's states.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// A lookup parameter's action, by its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lookup_action: Option<u32>,
    /// A flip parameter's label point (where its grip is), in the block's
    /// coordinates (mitcad#5230).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_at: Option<[f64; 2]>,
}

/// A connection to a node's value: the node's id and the value's name
/// (`EndXDelta`, `UpdatedFlip`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Connection {
    pub node: u32,
    pub name: String,
}

/// A column of a lookup table.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LookupColumn {
    /// The parameter it sets or shows, by id.
    pub node: u32,
    /// The value's type code (40 a number, 1 a text).
    pub code: i32,
    /// The unit type (2 a distance, 0 none).
    pub unit: i32,
    /// Whether it is a lookup property (a lookup parameter's names).
    pub property: bool,
    /// Whether choosing a row of it sets the others.
    pub reverse: bool,
    /// What it shows when no row matches.
    pub unmatched: String,
    /// The value it connects to (`UpdatedDistance`, `lookupString`).
    pub connection: String,
}

/// What a decoded action does, with its own data.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionKind {
    /// Moves its selection by its connections' distances.
    Move {
        x: Connection,
        y: Connection,
        multiplier: f64,
        /// Radians the distance is turned by.
        angle: f64,
        /// 0 both distances, 1 only the horizontal, 2 only the vertical.
        xy: u8,
    },
    /// Stretches what its frame holds of its selection.
    Stretch {
        x: Connection,
        y: Connection,
        /// The frame's corners.
        frame: Vec<[f64; 2]>,
        /// The entities of its selection whose points it stretches (the
        /// others move whole), with the points' indexes as stored.
        stretched: Vec<(Handle, Vec<u32>)>,
        /// The nodes whose points it moves, with the points' indexes.
        nodes: Vec<(u32, Vec<u32>)>,
        multiplier: f64,
        angle: f64,
        xy: u8,
    },
    /// Mirrors its selection about its parameter's line.
    Flip { parameter: u32 },
    /// Scales its selection.
    Scale {
        /// Its own base point.
        base: [f64; 2],
        x: Connection,
        y: Connection,
        /// Whether the base is the parameter's base plus `offset` (else
        /// its own).
        dependent: bool,
        offset: [f64; 2],
        /// The parameter whose distance's ratio is the factor.
        parameter: u32,
        /// 0 uniform; 1 and 2 by one direction only.
        scale_type: u8,
    },
    /// A table of the values other parameters take together.
    Lookup {
        columns: Vec<LookupColumn>,
        /// Its rows, a cell per column.
        rows: Vec<Vec<String>>,
    },
}

/// A decoded action of a dynamic block.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Action {
    pub node: Handle,
    pub id: u32,
    pub class: String,
    pub name: String,
    /// Its selection: entities of the block and nodes of the graph.
    pub selection: Vec<Handle>,
    /// The nodes it depends on, by id.
    pub depends: Vec<u32>,
    #[serde(flatten)]
    pub kind: ActionKind,
}

/// The visibility parameter's own end: its entities' count, then each
/// state's counts of entities and nodes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VisibilityCounts {
    pub total: usize,
    pub states: Vec<(usize, usize)>,
}

/// A node decoded.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Decoded {
    Parameter(Parameter, Option<VisibilityCounts>),
    Action(Action),
}

/// Most of one thing a count may number.
const MOST: usize = 100_000;

/// The data and the strings of a node, read together; its texts inline
/// in the data before R2007.
struct Read<'a> {
    d: BitReader<'a>,
    s: Option<BitReader<'a>>,
    inline: bool,
}

impl Read<'_> {
    fn bl(&mut self) -> Option<i32> {
        self.d.bl().ok()
    }

    fn id(&mut self) -> Option<u32> {
        u32::try_from(self.bl()?).ok()
    }

    fn count(&mut self) -> Option<usize> {
        let n = usize::try_from(self.bl()?).ok()?;
        (n <= MOST && n <= self.d.remaining()).then_some(n)
    }

    /// A count of handles, which are not in the data: bounded only by
    /// [`MOST`] (a title block's 117 entities outnumber its data's bits).
    fn handle_count(&mut self) -> Option<usize> {
        let n = usize::try_from(self.bl()?).ok()?;
        (n <= MOST).then_some(n)
    }

    fn bs(&mut self) -> Option<i16> {
        self.d.bs().ok()
    }

    fn bd(&mut self) -> Option<f64> {
        self.d.bd().ok().filter(|v| v.is_finite())
    }

    fn rd(&mut self) -> Option<f64> {
        self.d.rd().ok().filter(|v| v.is_finite())
    }

    fn b(&mut self) -> Option<bool> {
        self.d.bit().ok()
    }

    fn rc(&mut self) -> Option<u8> {
        self.d.rc().ok()
    }

    /// A 3BD point, as a point of the block's plane.
    fn p(&mut self) -> Option<[f64; 2]> {
        let p = self.d.bd3().ok()?;
        (p[0].is_finite() && p[1].is_finite()).then_some([p[0], p[1]])
    }

    fn t(&mut self) -> Option<String> {
        if self.inline {
            self.d.text8().ok()
        } else {
            self.s.as_mut()?.text16().ok()
        }
    }

    fn connection(&mut self) -> Option<Connection> {
        let node = self.id()?;
        let name = self.t()?;
        Some(Connection { node, name })
    }

    /// A property's connections: BL n, then (BL node, T name) n times.
    fn property(&mut self) -> Option<()> {
        for _ in 0..self.count()? {
            self.connection()?;
        }
        Some(())
    }

    fn values(&mut self) -> Option<ValueSet> {
        let flags = self.bl()?;
        let min = self.bd()?;
        let max = self.bd()?;
        let increment = self.bd()?;
        let n = self.count()?;
        let list = (0..n).map(|_| self.bd()).collect::<Option<Vec<f64>>>()?;
        Some(ValueSet {
            flags,
            min,
            max,
            increment,
            list,
        })
    }

    /// Whether the data was read to its end (within a byte's padding).
    fn done(&self) -> bool {
        self.d.remaining() < 8
    }
}

/// The head every node starts with: its id and its name.
fn head(r: &mut Read<'_>) -> Option<(u32, String)> {
    if r.bl()? != -1 {
        return None;
    }
    r.bl()?;
    r.bl()?;
    if r.bs()? != -9999 {
        return None;
    }
    let id = r.id()?;
    let name = r.t()?;
    r.bl()?;
    r.bl()?;
    r.bl()?;
    Some((id, name))
}

/// A one-point parameter's part: its point, two properties, its grip.
fn one_point(r: &mut Read<'_>) -> Option<[f64; 2]> {
    let p = r.p()?;
    r.property()?;
    r.property()?;
    r.bl()?;
    Some(p)
}

/// A two-point parameter's part: base, end, four properties, four grips,
/// its base location.
fn two_points(r: &mut Read<'_>) -> Option<([f64; 2], [f64; 2], i16)> {
    let base = r.p()?;
    let end = r.p()?;
    for _ in 0..4 {
        r.property()?;
    }
    for _ in 0..4 {
        r.bl()?;
    }
    let location = r.bs()?;
    Some((base, end, location))
}

fn parameter(
    r: &mut Read<'_>,
    node: Handle,
    class: &str,
    kind: ParameterKind,
) -> Option<(Parameter, Option<VisibilityCounts>)> {
    let (id, name) = head(r)?;
    r.b()?;
    r.b()?;
    let mut p = Parameter {
        node,
        id,
        class: class.trim().to_string(),
        kind,
        name,
        label: String::new(),
        description: String::new(),
        y_label: None,
        y_description: None,
        points: Vec::new(),
        base_location: 0,
        values: None,
        y_values: None,
        states: Vec::new(),
        lookup_action: None,
        label_at: None,
    };
    let mut counts = None;
    match kind {
        ParameterKind::Linear
        | ParameterKind::HorizontalConstraint
        | ParameterKind::VerticalConstraint => {
            let (base, end, location) = two_points(r)?;
            p.points = vec![base, end];
            p.base_location = location;
            if kind == ParameterKind::Linear {
                p.label = r.t()?;
                p.description = r.t()?;
            }
            r.bd()?;
            p.values = Some(r.values()?);
        }
        ParameterKind::Xy => {
            let (base, end, location) = two_points(r)?;
            p.points = vec![base, end];
            p.base_location = location;
            p.y_label = Some(r.t()?);
            p.label = r.t()?;
            p.y_description = Some(r.t()?);
            p.description = r.t()?;
            r.bd()?;
            r.bd()?;
            p.values = Some(r.values()?);
            p.y_values = Some(r.values()?);
        }
        ParameterKind::Flip => {
            let (base, end, location) = two_points(r)?;
            p.points = vec![base, end];
            p.base_location = location;
            p.label = r.t()?;
            p.description = r.t()?;
            p.states = vec![r.t()?, r.t()?];
            p.label_at = Some(r.p()?);
            r.connection()?;
        }
        ParameterKind::Alignment => {
            let (base, end, location) = two_points(r)?;
            p.points = vec![base, end];
            p.base_location = location;
            r.b()?;
        }
        ParameterKind::BasePoint => {
            p.points = vec![one_point(r)?];
            r.p()?;
        }
        ParameterKind::Lookup => {
            p.points = vec![one_point(r)?];
            p.label = r.t()?;
            p.description = r.t()?;
            p.lookup_action = Some(r.id()?);
        }
        ParameterKind::Visibility => {
            p.points = vec![one_point(r)?];
            r.b()?;
            r.b()?;
            let total = r.handle_count()?;
            let n = r.count()?;
            let states = (0..n)
                .map(|_| Some((r.handle_count()?, r.handle_count()?)))
                .collect::<Option<Vec<_>>>()?;
            p.label = r.t()?;
            p.description = r.t()?;
            p.states = (0..n).map(|_| r.t()).collect::<Option<Vec<_>>>()?;
            counts = Some(VisibilityCounts { total, states });
        }
    }
    // A constraint parameter's strings go on (its connections and its
    // expression): only its data is read to its end. Before R2007 they are
    // in the data (mitcad#5230): read over, text after text.
    if r.inline
        && matches!(
            kind,
            ParameterKind::HorizontalConstraint | ParameterKind::VerticalConstraint
        )
    {
        while !r.done() {
            r.t()?;
        }
    }
    r.done().then_some((p, counts))
}

/// The selection's count and the dependencies of every action.
fn action_head(r: &mut Read<'_>) -> Option<(usize, Vec<u32>)> {
    r.p()?;
    let selected = r.count()?;
    let n = r.count()?;
    let depends = (0..n).map(|_| r.id()).collect::<Option<Vec<u32>>>()?;
    Some((selected, depends))
}

/// A list of indexes: BL n, then n BL.
fn indexes(r: &mut Read<'_>) -> Option<Vec<u32>> {
    let n = r.count()?;
    (0..n).map(|_| r.id()).collect()
}

fn action(r: &mut Read<'_>, node: Handle, class: &str, handles: &[Handle]) -> Option<Action> {
    let (id, name) = head(r)?;
    let (selected, depends) = action_head(r)?;
    if selected > handles.len() {
        return None;
    }
    let (selection, rest) = handles.split_at(selected);
    let kind = match class.trim().to_ascii_uppercase().as_str() {
        "BLOCKMOVEACTION" => {
            let x = r.connection()?;
            let y = r.connection()?;
            ActionKind::Move {
                x,
                y,
                multiplier: r.bd()?,
                angle: r.bd()?,
                xy: r.rc()?,
            }
        }
        "BLOCKSTRETCHACTION" => {
            let x = r.connection()?;
            let y = r.connection()?;
            let n = r.count()?;
            let frame = (0..n)
                .map(|_| Some([r.rd()?, r.rd()?]))
                .collect::<Option<Vec<_>>>()?;
            let n = r.count()?;
            if n > rest.len() {
                return None;
            }
            let stretched = rest[..n]
                .iter()
                .map(|h| Some((*h, indexes(r)?)))
                .collect::<Option<Vec<_>>>()?;
            let n = r.count()?;
            let nodes = (0..n)
                .map(|_| Some((r.id()?, indexes(r)?)))
                .collect::<Option<Vec<_>>>()?;
            ActionKind::Stretch {
                x,
                y,
                frame,
                stretched,
                nodes,
                multiplier: r.bd()?,
                angle: r.bd()?,
                xy: r.rc()?,
            }
        }
        "BLOCKFLIPACTION" => {
            let first = r.connection()?;
            for _ in 0..3 {
                r.connection()?;
            }
            ActionKind::Flip {
                parameter: first.node,
            }
        }
        "BLOCKSCALEACTION" => {
            let base = r.p()?;
            let x = r.connection()?;
            let y = r.connection()?;
            let dependent = r.b()?;
            let offset = r.p()?;
            let parameter = r.connection()?.node;
            r.connection()?;
            r.connection()?;
            ActionKind::Scale {
                base,
                x,
                y,
                dependent,
                offset,
                parameter,
                scale_type: r.rc()?,
            }
        }
        "BLOCKLOOKUPACTION" => {
            let rows = r.count()?;
            let n = r.count()?;
            let cells = rows.checked_mul(n).filter(|c| *c <= MOST)?;
            let all = (0..cells).map(|_| r.t()).collect::<Option<Vec<String>>>()?;
            let mut columns = Vec::with_capacity(n);
            for _ in 0..n {
                let node = r.id()?;
                let code = r.bl()?;
                let unit = r.bl()?;
                let property = r.b()?;
                let reverse = r.b()?;
                columns.push(LookupColumn {
                    node,
                    code,
                    unit,
                    property,
                    reverse,
                    unmatched: r.t()?,
                    connection: r.t()?,
                });
            }
            r.b()?;
            let rows = if n == 0 {
                Vec::new()
            } else {
                all.chunks(n).map(<[String]>::to_vec).collect()
            };
            ActionKind::Lookup { columns, rows }
        }
        _ => return None,
    };
    r.done().then(|| Action {
        node,
        id,
        class: class.trim().to_string(),
        name,
        selection: selection.to_vec(),
        depends,
        kind,
    })
}

/// A node decoded from its stored bytes (kept in `version`) by its class;
/// None for a class whose layout is not known or data that does not read
/// in it.
pub(crate) fn decode(o: &RawObject, class: &str, version: Version) -> Option<Decoded> {
    let k = kept(o)?;
    let f = node_frame(&k, version)?;
    let handles: Vec<Handle> = f.handles.iter().map(|(_, h)| Handle(*h)).collect();
    let mut r = Read {
        inline: f.inline(),
        d: f.data.clone(),
        s: f.strings.clone(),
    };
    if let Some(kind) = ParameterKind::of(class) {
        let (p, counts) = parameter(&mut r, o.handle, class, kind)?;
        return Some(Decoded::Parameter(p, counts));
    }
    action(&mut r, o.handle, class, &handles).map(Decoded::Action)
}
