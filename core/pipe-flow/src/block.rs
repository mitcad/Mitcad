// SPDX-License-Identifier: MIT
//! An evaluated flow block (the format: `docs/libraries.md`, *Flow data*):
//! every value a number, every curve's points inline.
//!
//! What this version does not know (an unknown key or `kind` inside a path,
//! a junction or a store) makes that part "not calculated" ([`Err`] with
//! why), so that it never gives a wrong number quietly; elsewhere it is
//! ignored. A `not_calculated` text that the model's evaluation left in a
//! part is taken as why.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// A component's flow block, evaluated.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block {
    pub ends: BTreeMap<String, End>,
    /// Ends that nothing flows through.
    pub closed: Vec<String>,
    /// Places inside the component where paths meet.
    pub nodes: Vec<String>,
    pub positions: Vec<Position>,
    pub paths: Vec<Path>,
    pub junctions: Vec<Junction>,
    pub stores: Vec<Store>,
    /// Why nothing of the component is calculated, when nothing is.
    pub not_calculated: Option<String>,
}

/// An end of a component: a mount frame's name is its key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct End {
    /// Its inside diameter, mm.
    pub bore: Option<f64>,
    /// How the maker marks it (`A`, `AB`).
    pub mark: String,
}

/// Something that is set on the component: a range or named values.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub id: String,
    pub range: Option<[f64; 2]>,
    pub values: Vec<String>,
    pub default: Option<KvPlace>,
}

/// A way from one end or node to another.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub id: String,
    pub from: String,
    pub to: String,
    /// The pressure that opens it, kPa, when nothing flows back through it.
    pub one_way: Option<f64>,
    /// Its laws, whose drops add; or why it is not calculated.
    pub laws: Result<Vec<Law>, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Law {
    /// A straight pipe: mm.
    Pipe {
        diameter: f64,
        length: f64,
        roughness: f64,
    },
    Local(Local),
    Kv(Kv),
    Curve {
        points: Points,
        /// How many times the points' pressure (a hose's metres).
        times: f64,
        fluid: Option<Reference>,
    },
    Mover(Box<Mover>),
}

/// A loss at one place: a bend, an expansion, a contraction, or any other
/// shape with its coefficient.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Local {
    pub of: String,
    /// The diameter whose velocity the coefficient goes with, mm.
    pub diameter: f64,
    pub zeta: Option<f64>,
    /// Degrees.
    pub angle: Option<f64>,
    pub radius: Option<f64>,
    pub diameter_to: Option<f64>,
    pub length: Option<f64>,
}

/// A flow coefficient: m³/h of water at 1 bar.
#[derive(Debug, Clone, PartialEq)]
pub enum Kv {
    Fixed(f64),
    /// Over the position `by`.
    By {
        by: String,
        position: Vec<KvPlace>,
        kv: Vec<f64>,
    },
}

/// A place of a position: a number of its range or a named value.
#[derive(Debug, Clone, PartialEq)]
pub enum KvPlace {
    Number(f64),
    Name(String),
}

/// Points of a flow: m³/h with the pressure or the rise there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Points {
    pub flow: Vec<f64>,
    pub value: Vec<f64>,
}

/// The fluid a maker measured with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reference {
    pub name: String,
    pub temperature: Option<f64>,
    pub density: Option<f64>,
    pub viscosity: Option<f64>,
}

/// What a mover's rise is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rise {
    /// Metres of the fluid.
    Head,
    /// kPa with the reference fluid.
    Pressure,
}

/// A pump or a fan.
#[derive(Debug, Clone, PartialEq)]
pub struct Mover {
    pub rise: Rise,
    /// Whether the rise is of the static pressure, without the outlet's
    /// velocity pressure.
    pub is_static: bool,
    pub fluid: Reference,
    pub default: String,
    /// The slowest and the fastest speed, rpm.
    pub speeds: Option<[f64; 2]>,
    pub settings: Vec<Setting>,
    /// What it is when it stands; None when not known.
    pub off: Option<Kv>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub id: String,
    pub kind: SettingKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingKind {
    Fixed {
        points: Points,
        power: Option<Vec<Option<f64>>>,
        npsh: Option<Vec<Option<f64>>>,
        /// The speed of the curve, rpm.
        speed: Option<f64>,
        /// Whether the last point is where nothing is raised any more, not
        /// where the maker stopped drawing.
        zero_rise: bool,
    },
    ConstantPressure {
        range: [f64; 2],
        limit: String,
    },
    ProportionalPressure {
        range: [f64; 2],
        limit: String,
        at_no_flow: f64,
    },
    /// At a speed that is set, by the affinity laws from the limit's curve.
    Speed {
        limit: String,
    },
}

/// Paths that meet in a node, with their losses.
#[derive(Debug, Clone, PartialEq)]
pub struct Junction {
    pub node: String,
    /// Degrees between the branch and the run.
    pub angle: Option<f64>,
    /// Which end is the branch.
    pub branch: Option<String>,
    pub losses: Result<Vec<Loss>, String>,
}

/// Which way the flow goes between the common end and a leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// From the common end into the leg.
    Dividing,
    /// From the leg into the common end.
    Combining,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loss {
    pub common: String,
    pub leg: String,
    pub way: Way,
    pub zeta: Coefficient,
}

/// A coefficient over the leg's share of the common end's flow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coefficient {
    pub share: Vec<f64>,
    pub zeta: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    pub id: String,
    pub at: String,
    pub kind: Result<StoreKind, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StoreKind {
    /// An open surface: its level above the end `datum`, mm.
    Open {
        datum: String,
        level: [f64; 2],
        default: Option<f64>,
    },
    /// A gas cushion: litres and the pressure it was filled to, kPa.
    Gas {
        volume: f64,
        precharge: [f64; 2],
        default: Option<f64>,
    },
}

/// An object whose every key must be known.
struct Fields<'a>(&'a Map<String, Value>);

impl<'a> Fields<'a> {
    fn new(value: &'a Value, known: &[&str]) -> Result<Self, String> {
        let map = value.as_object().ok_or("it is not an object")?;
        if let Some(why) = map.get("not_calculated").and_then(Value::as_str) {
            return Err(why.to_owned());
        }
        match map.keys().find(|key| !known.contains(&key.as_str())) {
            Some(key) => Err(format!(
                "it has the key “{key}”, which this version does not know"
            )),
            None => Ok(Self(map)),
        }
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }

    fn need(&self, key: &str) -> Result<&'a Value, String> {
        self.get(key).ok_or_else(|| format!("it has no {key}"))
    }

    fn text(&self, key: &str) -> Result<String, String> {
        self.need(key)?
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("its {key} is not a text"))
    }

    fn opt_text(&self, key: &str) -> Result<Option<String>, String> {
        self.get(key).map(|_| self.text(key)).transpose()
    }

    fn number(&self, key: &str) -> Result<f64, String> {
        number(self.need(key)?).ok_or_else(|| format!("its {key} is not a number"))
    }

    fn opt_number(&self, key: &str) -> Result<Option<f64>, String> {
        self.get(key).map(|_| self.number(key)).transpose()
    }

    /// A number above 0.
    fn size(&self, key: &str) -> Result<f64, String> {
        let value = self.number(key)?;
        if value > 0.0 {
            Ok(value)
        } else {
            Err(format!("its {key} is not above 0"))
        }
    }

    fn opt_size(&self, key: &str) -> Result<Option<f64>, String> {
        self.get(key).map(|_| self.size(key)).transpose()
    }

    /// A number not below 0.
    fn amount(&self, key: &str) -> Result<f64, String> {
        let value = self.number(key)?;
        if value >= 0.0 {
            Ok(value)
        } else {
            Err(format!("its {key} is below 0"))
        }
    }

    fn pair(&self, key: &str) -> Result<[f64; 2], String> {
        pair(self.need(key)?).ok_or_else(|| format!("its {key} is not two numbers that rise"))
    }

    fn numbers(&self, key: &str) -> Result<Vec<f64>, String> {
        list(self.need(key)?)
            .and_then(|items| items.iter().map(number).collect())
            .ok_or_else(|| format!("its {key} is not a list of numbers"))
    }

    /// A column that may have places without a number.
    fn holes(&self, key: &str) -> Result<Option<Vec<Option<f64>>>, String> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        list(value)
            .and_then(|items| {
                items
                    .iter()
                    .map(|v| {
                        if v.is_null() {
                            Some(None)
                        } else {
                            number(v).map(Some)
                        }
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .map(Some)
            .ok_or_else(|| format!("its {key} is not a list of numbers"))
    }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

fn list(value: &Value) -> Option<&Vec<Value>> {
    value.as_array()
}

/// Two numbers, the second not below the first.
fn pair(value: &Value) -> Option<[f64; 2]> {
    match list(value)?.as_slice() {
        [a, b] => {
            let (a, b) = (number(a)?, number(b)?);
            (a <= b).then_some([a, b])
        }
        _ => None,
    }
}

fn place(value: &Value) -> Option<KvPlace> {
    match value {
        Value::String(name) => Some(KvPlace::Name(name.clone())),
        _ => number(value).map(KvPlace::Number),
    }
}

fn names(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(list)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn items<'a>(block: &'a Map<String, Value>, key: &str) -> impl Iterator<Item = &'a Value> {
    block.get(key).and_then(list).into_iter().flatten()
}

/// A part's own text, empty when it has none.
fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

impl Block {
    /// The block of a component as the model evaluated it. Never fails:
    /// what cannot be read is not calculated.
    pub fn read(value: &Value) -> Self {
        let Some(map) = value.as_object() else {
            return Self {
                not_calculated: Some("it has no flow data that can be read".to_owned()),
                ..Self::default()
            };
        };
        let ends = map
            .get("ends")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(name, end)| {
                let end = End {
                    bore: end.get("bore").and_then(number).filter(|bore| *bore > 0.0),
                    mark: text_of(end, "mark"),
                };
                (name.clone(), end)
            })
            .collect();
        Self {
            ends,
            closed: names(map.get("closed")),
            nodes: names(map.get("nodes")),
            positions: items(map, "positions").map(position).collect(),
            paths: items(map, "paths").map(path).collect(),
            junctions: items(map, "junctions").map(junction).collect(),
            stores: items(map, "stores").map(store).collect(),
            not_calculated: map
                .get("not_calculated")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }
    }

    /// The path `id`.
    pub fn path(&self, id: &str) -> Option<&Path> {
        self.paths.iter().find(|p| p.id == id)
    }

    /// The parts that are not calculated, with why: `path`, `junction` or
    /// `store`, its id (a junction's node) and the words. A path without
    /// laws (`null`) is one of them.
    pub fn unknown_parts(&self) -> Vec<(&'static str, String, String)> {
        let paths = self
            .paths
            .iter()
            .filter_map(|p| Some(("path", p.id.clone(), p.laws.as_ref().err()?.clone())));
        let junctions = self
            .junctions
            .iter()
            .filter_map(|j| Some(("junction", j.node.clone(), j.losses.as_ref().err()?.clone())));
        let stores = self
            .stores
            .iter()
            .filter_map(|s| Some(("store", s.id.clone(), s.kind.as_ref().err()?.clone())));
        paths.chain(junctions).chain(stores).collect()
    }
}

fn position(value: &Value) -> Position {
    Position {
        id: text_of(value, "id"),
        range: value.get("range").and_then(pair),
        values: names(value.get("values")),
        default: value.get("default").and_then(place),
    }
}

fn path(value: &Value) -> Path {
    let read = || -> Result<(Option<f64>, Vec<Law>), String> {
        let fields = Fields::new(
            value,
            &[
                "id", "from", "to", "when", "one_way", "laws", "source", "note",
            ],
        )?;
        let one_way = match fields.get("one_way") {
            Some(way) => {
                let way = Fields::new(way, &["opening"])?;
                Some(match way.get("opening") {
                    Some(_) => way.amount("opening")?,
                    None => 0.0,
                })
            }
            None => None,
        };
        let laws = fields
            .get("laws")
            .ok_or("nothing is known of its loss")?
            .as_array()
            .ok_or("its laws are not a list")?;
        let laws = laws.iter().map(law).collect::<Result<Vec<_>, _>>()?;
        Ok((one_way, laws))
    };
    let (one_way, laws) = match read() {
        Ok((one_way, laws)) => (one_way, Ok(laws)),
        Err(why) => (None, Err(why)),
    };
    Path {
        id: text_of(value, "id"),
        from: text_of(value, "from"),
        to: text_of(value, "to"),
        one_way,
        laws,
    }
}

fn law(value: &Value) -> Result<Law, String> {
    let kind = value
        .get("kind")
        .and_then(Value::as_str)
        .ok_or("a law has no kind")?;
    match kind {
        "pipe" => {
            let f = Fields::new(
                value,
                &["kind", "diameter", "length", "roughness", "source", "note"],
            )?;
            Ok(Law::Pipe {
                diameter: f.size("diameter")?,
                length: f.amount("length")?,
                roughness: f.amount("roughness")?,
            })
        }
        "local" => {
            let f = Fields::new(
                value,
                &[
                    "kind",
                    "of",
                    "diameter",
                    "zeta",
                    "angle",
                    "radius",
                    "diameter_to",
                    "length",
                    "source",
                    "note",
                ],
            )?;
            Ok(Law::Local(Local {
                of: f.text("of")?,
                diameter: f.size("diameter")?,
                zeta: f.opt_number("zeta")?,
                angle: f.opt_number("angle")?,
                radius: f.opt_size("radius")?,
                diameter_to: f.opt_size("diameter_to")?,
                length: f.opt_size("length")?,
            }))
        }
        "kv" => kv(value).map(Law::Kv),
        "curve" => {
            let f = Fields::new(
                value,
                &["kind", "points", "times", "fluid", "source", "note"],
            )?;
            let columns = Fields::new(f.need("points")?, &["flow", "pressure"])?;
            Ok(Law::Curve {
                points: Points {
                    flow: columns.numbers("flow")?,
                    value: columns.numbers("pressure")?,
                },
                times: match f.get("times") {
                    Some(_) => f.amount("times")?,
                    None => 1.0,
                },
                fluid: f.get("fluid").map(reference).transpose()?,
            })
        }
        "mover" => mover(value).map(|m| Law::Mover(Box::new(m))),
        other => Err(format!(
            "it has the law “{other}”, which this version does not know"
        )),
    }
}

fn kv(value: &Value) -> Result<Kv, String> {
    let f = Fields::new(value, &["kind", "kv", "by", "points", "source", "note"])?;
    match (f.get("kv"), f.get("points")) {
        (Some(_), Some(_)) => Err("it has both a Kv and points of one".to_owned()),
        (Some(_), None) => f.size("kv").map(Kv::Fixed),
        (None, _) => {
            let columns = Fields::new(f.need("points")?, &["position", "kv"])?;
            let position = columns
                .need("position")?
                .as_array()
                .and_then(|items| items.iter().map(place).collect::<Option<Vec<_>>>())
                .ok_or("its positions are not a list")?;
            let kv = columns.numbers("kv")?;
            if kv.len() != position.len() || kv.is_empty() {
                return Err("its columns are not of the same length".to_owned());
            }
            if kv.iter().any(|k| *k < 0.0) {
                return Err("a Kv is below 0".to_owned());
            }
            Ok(Kv::By {
                by: f.text("by")?,
                position,
                kv,
            })
        }
    }
}

fn reference(value: &Value) -> Result<Reference, String> {
    let f = Fields::new(value, &["name", "temperature", "density", "viscosity"])?;
    Ok(Reference {
        name: f.text("name")?,
        temperature: f.opt_number("temperature")?,
        density: f.opt_size("density")?,
        viscosity: f.opt_size("viscosity")?,
    })
}

fn mover(value: &Value) -> Result<Mover, String> {
    let f = Fields::new(
        value,
        &[
            "kind", "rise", "basis", "fluid", "default", "speeds", "settings", "off", "source",
            "note",
        ],
    )?;
    let rise = match f.text("rise")?.as_str() {
        "head" => Rise::Head,
        "pressure" => Rise::Pressure,
        other => {
            return Err(format!(
                "it has the rise “{other}”, which this version does not know"
            ));
        }
    };
    let is_static = match f.text("basis")?.as_str() {
        "total" => false,
        "static" => true,
        other => {
            return Err(format!(
                "it has the basis “{other}”, which this version does not know"
            ));
        }
    };
    let settings = f
        .need("settings")?
        .as_array()
        .ok_or("its settings are not a list")?
        .iter()
        .map(|s| setting(s, rise))
        .collect::<Result<Vec<_>, _>>()?;
    let off = match f.get("off") {
        Some(off) => {
            if off.get("kind").and_then(Value::as_str) != Some("kv") {
                return Err("what it is when it stands is not a Kv".to_owned());
            }
            Some(kv(off)?)
        }
        None => None,
    };
    Ok(Mover {
        rise,
        is_static,
        fluid: reference(f.need("fluid")?)?,
        default: f.text("default")?,
        speeds: f.get("speeds").map(|_| f.pair("speeds")).transpose()?,
        settings,
        off,
    })
}

fn setting(value: &Value, rise: Rise) -> Result<Setting, String> {
    let f = Fields::new(
        value,
        &[
            "id",
            "name",
            "type",
            "speed",
            "last_point",
            "points",
            "set",
            "at_no_flow",
            "limit",
            "rising",
            "source",
            "note",
        ],
    )?;
    let kind = match f.text("type")?.as_str() {
        "fixed" => {
            let column = match rise {
                Rise::Head => "head",
                Rise::Pressure => "pressure",
            };
            let columns = Fields::new(f.need("points")?, &["flow", column, "power", "npsh"])?;
            let points = Points {
                flow: columns.numbers("flow")?,
                value: columns.numbers(column)?,
            };
            let full = |c: &Option<Vec<Option<f64>>>| {
                c.as_ref().is_none_or(|c| c.len() == points.flow.len())
            };
            let (power, npsh) = (columns.holes("power")?, columns.holes("npsh")?);
            if !full(&power) || !full(&npsh) {
                return Err("its columns are not of the same length".to_owned());
            }
            SettingKind::Fixed {
                points,
                power,
                npsh,
                speed: f.opt_size("speed")?,
                zero_rise: match f.text("last_point")?.as_str() {
                    "zero_rise" => true,
                    "printed" => false,
                    other => {
                        return Err(format!(
                            "it has the last point “{other}”, which this version does not know"
                        ));
                    }
                },
            }
        }
        "constant_pressure" => SettingKind::ConstantPressure {
            range: f.pair("set")?,
            limit: f.text("limit")?,
        },
        "proportional_pressure" => SettingKind::ProportionalPressure {
            range: f.pair("set")?,
            limit: f.text("limit")?,
            at_no_flow: f.amount("at_no_flow")?,
        },
        "speed" => SettingKind::Speed {
            limit: f.text("limit")?,
        },
        other => {
            return Err(format!(
                "it has the setting “{other}”, which this version does not know"
            ));
        }
    };
    Ok(Setting {
        id: f.text("id")?,
        kind,
    })
}

fn junction(value: &Value) -> Junction {
    let read = || -> Result<Vec<Loss>, String> {
        let f = Fields::new(
            value,
            &[
                "node", "angle", "branch", "when", "losses", "source", "note",
            ],
        )?;
        f.need("losses")?
            .as_array()
            .ok_or("its losses are not a list")?
            .iter()
            .map(loss)
            .collect()
    };
    Junction {
        node: text_of(value, "node"),
        angle: value.get("angle").and_then(number),
        branch: value
            .get("branch")
            .and_then(Value::as_str)
            .map(str::to_owned),
        losses: read(),
    }
}

fn loss(value: &Value) -> Result<Loss, String> {
    let f = Fields::new(
        value,
        &["common", "to", "from", "share", "zeta", "source", "note"],
    )?;
    let (leg, way) = match (f.opt_text("to")?, f.opt_text("from")?) {
        (Some(leg), None) => (leg, Way::Dividing),
        (None, Some(leg)) => (leg, Way::Combining),
        _ => return Err("a loss names no leg, or two".to_owned()),
    };
    Ok(Loss {
        common: f.text("common")?,
        leg,
        way,
        zeta: Coefficient {
            share: f.numbers("share")?,
            zeta: f.numbers("zeta")?,
        },
    })
}

fn store(value: &Value) -> Store {
    let read = || -> Result<StoreKind, String> {
        match value.get("kind").and_then(Value::as_str) {
            Some("open") => {
                let f = Fields::new(
                    value,
                    &[
                        "id", "at", "kind", "datum", "level", "default", "when", "source", "note",
                    ],
                )?;
                Ok(StoreKind::Open {
                    datum: f.text("datum")?,
                    level: f.pair("level")?,
                    default: f.opt_number("default")?,
                })
            }
            Some("gas") => {
                let f = Fields::new(
                    value,
                    &[
                        "id",
                        "at",
                        "kind",
                        "volume",
                        "precharge",
                        "default",
                        "when",
                        "source",
                        "note",
                    ],
                )?;
                Ok(StoreKind::Gas {
                    volume: f.size("volume")?,
                    precharge: f.pair("precharge")?,
                    default: f.opt_number("default")?,
                })
            }
            Some(other) => Err(format!(
                "it has the store “{other}”, which this version does not know"
            )),
            None => Err("it has no kind".to_owned()),
        }
    };
    Store {
        id: text_of(value, "id"),
        at: text_of(value, "at"),
        kind: read(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one_law(law: Value) -> Block {
        Block::read(&json!({
            "ends": {"a": {"bore": 20}, "b": {"bore": 20}},
            "paths": [{"id": "main", "from": "a", "to": "b", "laws": [law]}],
        }))
    }

    #[test]
    fn an_unknown_key_or_law_makes_its_path_not_calculated() {
        for (law, word) in [
            (json!({"kind": "regulator", "opens": 50}), "regulator"),
            (json!({"kind": "kv", "kv": 4, "fouling": 0.1}), "fouling"),
        ] {
            let block = one_law(law);
            let unknown = block.unknown_parts();
            assert_eq!(unknown.len(), 1);
            assert_eq!((unknown[0].0, unknown[0].1.as_str()), ("path", "main"));
            assert!(unknown[0].2.contains(word), "{unknown:?}");
        }
        // Elsewhere it is ignored.
        let block = Block::read(&json!({
            "ends": {"a": {"bore": 20, "seal": "flat"}, "b": {"bore": 20}},
            "heat": {"emitter": 1},
            "paths": [{"id": "main", "from": "a", "to": "b", "laws": []}],
        }));
        assert!(block.unknown_parts().is_empty());
    }

    #[test]
    fn a_path_of_no_known_loss_differs_from_one_without_a_loss() {
        let read = |laws: Value| {
            Block::read(&json!({"paths": [{"id": "p", "from": "a", "to": "b", "laws": laws}]}))
        };
        assert_eq!(read(Value::Null).unknown_parts().len(), 1);
        assert_eq!(read(json!([])).paths[0].laws, Ok(Vec::new()));
    }

    #[test]
    fn a_store_of_an_unknown_kind_is_not_calculated() {
        let block = Block::read(&json!({
            "ends": {"a": {"bore": 20}},
            "stores": [{"id": "s", "at": "a", "kind": "steam"}],
        }));
        assert_eq!(block.unknown_parts()[0].0, "store");
    }
}
