// SPDX-License-Identifier: MIT
//! What `library check` says of a design's flow data (mitcad#7193): each
//! block evaluated in every row, what makes it unusable, values that look
//! like a wrong unit, and every path's drop at 1 m/s, so that such a unit is
//! seen.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_pipe_flow::{
    Block, Fluid, Kv, KvPlace, Law, Mover, Path, Points, Position, SettingKind, State, StoreKind,
    drop_at, flow_at_velocity,
};
use serde_json::{Map, Value};

use crate::document::DocState;
use crate::ids::ComponentUid;

/// What a check of one block in one row found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowFindings {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Each path's drop of total pressure at 1 m/s in its bore, in words.
    pub drops: Vec<String>,
    /// Whether every path's loss is known.
    pub all_known: bool,
}

/// What has plausible values, for catching a unit: below or above, a
/// warning.
#[derive(Debug, Clone, Copy)]
enum Quantity {
    /// mm.
    Bore,
    /// mm.
    Roughness,
    LossCoefficient,
    /// Meters of the fluid.
    Head,
}

impl Quantity {
    fn plausible(self, value: f64) -> bool {
        match self {
            Self::Bore => (1.0..=3000.0).contains(&value),
            Self::Roughness => (0.0..=5.0).contains(&value),
            Self::LossCoefficient => (-10.0..=1000.0).contains(&value),
            Self::Head => (0.0..=500.0).contains(&value),
        }
    }

    /// The warning of a value of the part `at` that is not plausible.
    fn warning(self, at: &str, value: f64) -> String {
        match self {
            Self::Bore => {
                format!("{at}: a bore of {value} is hardly right; it is in millimeters")
            }
            Self::Roughness => {
                format!("{at}: a roughness of {value} is hardly right; it is in millimeters")
            }
            Self::LossCoefficient => format!(
                "{at}: a loss coefficient of {value} is hardly right; it goes with the velocity \
                 in the diameter given"
            ),
            Self::Head => format!("{at}: a head of {value} is hardly right; it is in meters"),
        }
    }
}

/// The velocity (m/s) the largest flow of a curve may have in its bore:
/// litres a minute typed as cubic metres an hour are far above.
const FASTEST_LIQUID: f64 = 15.0;
const FASTEST_AIR: f64 = 80.0;

/// A valve's Kv at most, for its bore in mm: a full-bore ball valve, the
/// least loss there is, has a coefficient of some 0.05. Its Kv is the flow
/// at 1 bar: v = (2 × 100000 Pa / (1000 kg/m³ × 0.05))^0.5. A Cv is only
/// 1.156 times the Kv, so one typed for a valve that throttles more is not
/// seen here but in the drop that is printed.
fn largest_kv(bore: f64) -> f64 {
    flow_at_velocity((200.0_f64 / 0.05).sqrt(), bore)
}

/// Looks at one evaluated block.
struct Checker<'a> {
    block: &'a Block,
    written: &'a Map<String, Value>,
    out: FlowFindings,
}

impl Checker<'_> {
    fn error(&mut self, text: String) {
        if !self.out.errors.contains(&text) {
            self.out.errors.push(text);
        }
    }

    fn warn(&mut self, text: String) {
        if !self.out.warnings.contains(&text) {
            self.out.warnings.push(text);
        }
    }

    fn within(&mut self, at: &str, value: f64, quantity: Quantity) {
        if !quantity.plausible(value) {
            self.warn(quantity.warning(at, value));
        }
    }

    fn ends(&mut self) {
        let block = self.block;
        let mut used: BTreeSet<&str> = block.closed.iter().map(String::as_str).collect();
        used.extend(block.paths.iter().flat_map(|p| [p.from.as_str(), &p.to]));
        used.extend(block.stores.iter().map(|s| s.at.as_str()));
        for (name, end) in &block.ends {
            match end.bore {
                None => self.error(format!("the end {name} has no bore")),
                Some(bore) => self.within(&format!("the end {name}"), bore, Quantity::Bore),
            }
            if !used.contains(name.as_str()) {
                self.error(format!(
                    "the end {name} is in no path and no store, and is not listed as closed"
                ));
            }
        }
        let known = |name: &str| {
            block.ends.contains_key(name) || block.nodes.iter().any(|node| node == name)
        };
        let mut lost: Vec<String> = Vec::new();
        for path in &block.paths {
            for name in [&path.from, &path.to] {
                if !known(name) {
                    lost.push(format!(
                        "the path {} names {name}, which is neither an end nor a node",
                        path.id
                    ));
                }
            }
        }
        for name in block
            .closed
            .iter()
            .chain(block.stores.iter().map(|s| &s.at))
        {
            if !block.ends.contains_key(name) {
                lost.push(format!("{name} is named, but is no end"));
            }
        }
        for junction in &block.junctions {
            if !block.nodes.contains(&junction.node) {
                lost.push(format!("the junction at {} is at no node", junction.node));
            }
            for loss in junction.losses.iter().flatten() {
                for name in [&loss.common, &loss.leg] {
                    if !block.ends.contains_key(name) {
                        lost.push(format!(
                            "the junction at {} names {name}, which is no end",
                            junction.node
                        ));
                    }
                }
            }
        }
        for text in lost {
            self.error(text);
        }
    }

    /// Flows, shares and positions rise; `text` is the error when they do
    /// not.
    fn rises(&mut self, places: &[f64], text: String) {
        if places.windows(2).any(|w| w[1] <= w[0]) {
            self.error(text);
        }
    }

    fn positions(&mut self) {
        let block = self.block;
        for position in &block.positions {
            let at = format!("the position {}", position.id);
            match &position.default {
                None => self.error(format!("the position {} has no default", position.id)),
                Some(default) if !has(position, default) => {
                    self.error(format!("{at}: its default is not one of its values"));
                }
                Some(_) => {}
            }
            if position.range.is_none() && position.values.is_empty() {
                self.error(format!(
                    "the position {} has neither a range nor values",
                    position.id
                ));
            }
        }
    }

    fn kv(&mut self, at: &str, kv: &Kv, bore: Option<f64>) {
        let most = match kv {
            Kv::Fixed(kv) => *kv,
            Kv::By { by, position, kv } => {
                let Some(own) = self.block.positions.iter().find(|p| p.id == *by) else {
                    self.error(format!("{at}: its Kv follows {by}, which is no position"));
                    return;
                };
                if position.iter().any(|p| !has(own, p)) {
                    self.error(format!(
                        "{at}: its Kv is given at a place {by} does not have"
                    ));
                }
                let numbers: Vec<f64> = position
                    .iter()
                    .filter_map(|p| match p {
                        KvPlace::Number(n) => Some(*n),
                        KvPlace::Name(_) => None,
                    })
                    .collect();
                self.rises(
                    &numbers,
                    format!("{at}: its positions do not rise from point to point"),
                );
                kv.iter().copied().fold(0.0, f64::max)
            }
        };
        if let Some(bore) = bore
            && most > largest_kv(bore)
        {
            self.warn(format!(
                "{at}: a Kv of {most} is more than a bore of {bore} mm lets through; it is in \
                 m³/h at 1 bar, not a Cv in gallons a minute"
            ));
        }
    }

    fn flows(&mut self, at: &str, points: &Points, bore: Option<f64>, air: bool) {
        self.rises(
            &points.flow,
            format!("{at}: its flows do not rise from point to point"),
        );
        let most = points.flow.iter().copied().fold(0.0, f64::max);
        let fastest = if air { FASTEST_AIR } else { FASTEST_LIQUID };
        if let Some(bore) = bore
            && most > flow_at_velocity(fastest, bore)
        {
            self.warn(format!(
                "{at}: a flow of {most} is hardly right in a bore of {bore} mm; it is in m³/h, \
                 not in liters a minute"
            ));
        }
    }

    fn mover(&mut self, path: &str, mover: &Mover, written: &Value, bore: Option<f64>) {
        let at = &format!("the path {path}");
        let air = mover.fluid.name == "air";
        let has_curve = |id: &str| {
            mover
                .settings
                .iter()
                .any(|s| s.id == id && matches!(s.kind, SettingKind::Fixed { .. }))
        };
        if mover.default != "off" && !mover.settings.iter().any(|s| s.id == mover.default) {
            self.error(format!("{at}: its default is not one of its settings"));
        }
        let mut seen = BTreeSet::new();
        for setting in &mover.settings {
            let at = format!("the path {path}, setting {}", setting.id);
            if !seen.insert(setting.id.as_str()) {
                self.error(format!(
                    "the path {path}, setting {} is there twice",
                    setting.id
                ));
            }
            match &setting.kind {
                SettingKind::Fixed { points, .. } => {
                    self.flows(&at, points, bore, air);
                    let acknowledged = written
                        .get("settings")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(setting.id.as_str()))
                        .and_then(|s| s.get("rising"))
                        .and_then(Value::as_bool)
                        == Some(true);
                    if !acknowledged && points.value.windows(2).any(|w| w[1] > w[0]) {
                        self.error(format!(
                            "{at}: its rise goes up with the flow; write “rising”: true when \
                             the maker's curve does"
                        ));
                    }
                    if mover.rise == mitcad_pipe_flow::Rise::Head {
                        for head in &points.value {
                            self.within(&at, *head, Quantity::Head);
                        }
                    }
                }
                SettingKind::ConstantPressure { limit, .. }
                | SettingKind::ProportionalPressure { limit, .. }
                | SettingKind::Speed { limit } => {
                    if !has_curve(limit) {
                        self.error(format!("{at}: its limit is no setting with a curve"));
                    }
                    if matches!(setting.kind, SettingKind::Speed { .. }) && mover.speeds.is_none() {
                        self.error(format!("{at}: the pump's speeds are not given"));
                    }
                }
            }
        }
        if mover.is_static && bore.is_none() {
            self.error(format!(
                "{at}: a static rise needs the bore of the end it leads to"
            ));
        }
        match &mover.off {
            Some(off) => self.kv(at, off, bore),
            None => self.warn(format!(
                "{at}: what it lets through when it stands is not given, so a stopped one is \
                 not calculated"
            )),
        }
    }

    fn laws(&mut self, path: &Path, written: &Value) {
        let block = self.block;
        let Ok(laws) = &path.laws else {
            return;
        };
        let raw = |i: usize| written.get("laws").and_then(|laws| laws.get(i));
        let bore = |name: &str| block.ends.get(name).and_then(|end| end.bore);
        let narrow = [&path.from, &path.to]
            .into_iter()
            .filter_map(|name| bore(name))
            .reduce(f64::min);
        for (i, law) in laws.iter().enumerate() {
            let at = format!("the path {}", path.id);
            match law {
                Law::Pipe {
                    diameter,
                    roughness,
                    ..
                } => {
                    self.within(&at, *diameter, Quantity::Bore);
                    self.within(&at, *roughness, Quantity::Roughness);
                    if roughness * 20.0 > *diameter {
                        self.warn(format!(
                            "{at}: its roughness is more than a twentieth of its diameter"
                        ));
                    }
                }
                Law::Local(local) => {
                    self.within(&at, local.diameter, Quantity::Bore);
                    if let Some(zeta) = local.zeta {
                        self.within(&at, zeta, Quantity::LossCoefficient);
                    }
                }
                Law::Kv(kv) => self.kv(&at, kv, narrow),
                Law::Curve { points, fluid, .. } => {
                    let air = fluid.as_ref().is_some_and(|f| f.name == "air");
                    self.flows(&at, points, narrow, air);
                    if points.value.windows(2).any(|w| w[1] < w[0]) {
                        self.error(format!("{at}: its pressure falls with the flow"));
                    }
                }
                Law::Mover(mover) => {
                    let outlet = bore(&path.to);
                    self.mover(&path.id, mover, raw(i).unwrap_or(&Value::Null), outlet);
                }
            }
        }
    }

    /// Every law, curve and store says where it is from.
    fn sources(&mut self) {
        let written = self.written;
        let list = |key: &str| {
            written
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        };
        let sources = written.get("sources").and_then(Value::as_object);
        let mut wrong: Vec<String> = Vec::new();
        // `none` is the error of a part that names no source.
        let mut named = |at: String, none: String, value: &Value| {
            let Some(id) = value.get("source").and_then(Value::as_str) else {
                wrong.push(none);
                return;
            };
            let source = sources.and_then(|s| s.get(id));
            let text = source.and_then(|s| s.get("text")).and_then(Value::as_str);
            if text.is_none_or(|text| text.trim().is_empty()) {
                wrong.push(format!("{at}: its source {id} is not described"));
            }
        };
        let id = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        for path in list("paths") {
            let laws = path.get("laws").and_then(Value::as_array);
            let path = id(path, "id");
            for law in laws.into_iter().flatten() {
                named(
                    format!("a law of the path {path}"),
                    format!("a law of the path {path} has no source"),
                    law,
                );
            }
        }
        for junction in list("junctions").filter(|j| j.get("not_calculated").is_none()) {
            let node = id(junction, "node");
            named(
                format!("the junction at {node}"),
                format!("the junction at {node} has no source"),
                junction,
            );
        }
        for text in wrong {
            self.error(text);
        }
    }

    fn junctions(&mut self) {
        let block = self.block;
        for junction in &block.junctions {
            let at = format!("the junction at {}", junction.node);
            for loss in junction.losses.iter().flatten() {
                self.rises(
                    &loss.zeta.share,
                    format!("{at}: its shares do not rise from point to point"),
                );
                if loss.zeta.share.len() != loss.zeta.zeta.len() || loss.zeta.share.len() < 2 {
                    self.error(format!(
                        "{at}: a loss needs as many coefficients as shares, two or more"
                    ));
                }
                if loss.zeta.share.iter().any(|s| !(0.0..=1.0).contains(s)) {
                    self.error(format!("{at}: a share is a part of the flow, 0 to 1"));
                }
                for zeta in &loss.zeta.zeta {
                    self.within(&at, *zeta, Quantity::LossCoefficient);
                }
            }
        }
    }

    fn stores(&mut self) {
        let block = self.block;
        for store in &block.stores {
            let at = format!("the store {}", store.id);
            let (range, default) = match &store.kind {
                Ok(StoreKind::Open {
                    datum,
                    level,
                    default,
                }) => {
                    if !block.ends.contains_key(datum) {
                        self.error(format!("{at}: its datum is no end"));
                    }
                    (level, default)
                }
                Ok(StoreKind::Gas {
                    precharge, default, ..
                }) => (precharge, default),
                Err(_) => continue,
            };
            if default.is_some_and(|d| !(range[0]..=range[1]).contains(&d)) {
                self.error(format!("{at}: its default is outside its range"));
            }
        }
    }

    /// Each path's drop at 1 m/s in its narrower end, with the water or the
    /// air its data are for.
    fn drops(&mut self) {
        let block = self.block;
        for path in &block.paths {
            let Ok(laws) = &path.laws else {
                continue;
            };
            let air = laws.iter().any(|law| match law {
                Law::Mover(mover) => mover.fluid.name == "air",
                Law::Curve { fluid, .. } => fluid.as_ref().is_some_and(|f| f.name == "air"),
                _ => false,
            });
            let fluid = if air { Fluid::Air } else { Fluid::Water };
            let bore = [&path.from, &path.to]
                .into_iter()
                .filter_map(|name| block.ends.get(name)?.bore)
                .reduce(f64::min);
            let (Some(bore), Ok(medium)) = (bore, fluid.at(20.0)) else {
                continue;
            };
            let flow = flow_at_velocity(1.0, bore);
            let state = open_state(block);
            let mover = laws.iter().any(|law| matches!(law, Law::Mover(_)));
            let at = if air {
                format!("{} at 1 m/s ({flow:.2} m³/h of air)", path.id)
            } else {
                format!("{} at 1 m/s ({flow:.2} m³/h of water)", path.id)
            };
            match drop_at(block, path, &state, &medium, flow) {
                Ok(drop) if mover => self
                    .out
                    .drops
                    .push(format!("{at}: raises {:.3} kPa", -drop)),
                Ok(drop) => self.out.drops.push(format!("{at}: {drop:.3} kPa")),
                Err(unknown) => self.out.drops.push(format!("{at}: {}", unknown.why)),
            }
        }
    }
}

/// The defaults, and the middle of a pump's range where its default needs a
/// set value.
fn open_state(block: &Block) -> State {
    let mut state = State::default();
    for law in block.paths.iter().flat_map(|p| p.laws.iter().flatten()) {
        let Law::Mover(mover) = law else {
            continue;
        };
        let setting = mover.settings.iter().find(|s| s.id == mover.default);
        state.set = match setting.map(|s| &s.kind) {
            Some(
                SettingKind::ConstantPressure { range, .. }
                | SettingKind::ProportionalPressure { range, .. },
            ) => Some(f64::midpoint(range[0], range[1])),
            Some(SettingKind::Speed { .. }) => mover.speeds.map(|speeds| speeds[1]),
            _ => None,
        };
    }
    state
}

/// Whether a position can be at a place.
fn has(position: &Position, place: &KvPlace) -> bool {
    match place {
        KvPlace::Name(name) => position.values.contains(name),
        KvPlace::Number(n) => position
            .range
            .is_some_and(|range| (range[0]..=range[1]).contains(n)),
    }
}

/// What is wrong with a block in one row, evaluated, with the design's
/// sources in it; `why` are the values that could not be worked out.
pub fn check(evaluated: &super::EvaluatedFlow) -> FlowFindings {
    let block = Block::read(&evaluated.block);
    let empty = Map::new();
    let mut checker = Checker {
        block: &block,
        written: evaluated.block.as_object().unwrap_or(&empty),
        out: FlowFindings::default(),
    };
    for problem in &evaluated.problems {
        checker.error(problem.told());
    }
    checker.ends();
    checker.positions();
    let written: BTreeMap<&str, &Value> = evaluated
        .block
        .get("paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.get("id")?.as_str()?, p)))
        .collect();
    for path in &block.paths {
        let raw = written.get(path.id.as_str()).copied();
        checker.laws(path, raw.unwrap_or(&Value::Null));
    }
    checker.junctions();
    checker.stores();
    checker.sources();
    // What cannot be read is wrong in a library, unless its loss is said to
    // be unknown.
    for (part, id, text) in block.unknown_parts() {
        let said = part == "path"
            && written
                .get(id.as_str())
                .is_some_and(|p| p.get("laws").is_some_and(Value::is_null));
        if said {
            checker.warn(format!("the path {id}: its loss is not known"));
        } else {
            checker.error(super::FlowProblem { part, id, text }.told());
        }
    }
    checker.drops();
    checker.out.all_known = block.not_calculated.is_none() && block.unknown_parts().is_empty();
    checker.out
}

/// The findings of one component's block in one row of a design.
#[derive(Debug, Clone, PartialEq)]
pub struct RowFindings {
    /// The row; None for a design without a configuration table.
    pub row: Option<String>,
    /// The component whose block it is; None for the design's own.
    pub component: Option<String>,
    pub findings: FlowFindings,
}

/// Checks the flow data of a library's design in every row of its table;
/// nothing for a design without them.
pub fn check_design(design: &DocState) -> Vec<RowFindings> {
    if design.flow_data_count() == 0 {
        return Vec::new();
    }
    let rows: Vec<Option<String>> = if design.configurations.rows.is_empty() {
        vec![None]
    } else {
        let rows = design.configurations.rows.iter();
        rows.map(|row| Some(row.name.clone())).collect()
    };
    let mut out = Vec::new();
    for row in rows {
        let none = BTreeSet::new();
        let configured =
            crate::part_options::configure_state(design, "the design", row.as_deref(), &[], &none);
        let state = match configured {
            Ok(configured) => configured.state,
            Err(why) => {
                out.push(RowFindings {
                    row,
                    component: None,
                    findings: FlowFindings {
                        errors: vec![why],
                        ..FlowFindings::default()
                    },
                });
                continue;
            }
        };
        let components: Vec<ComponentUid> = state.flow_blocks().map(|(c, _)| c).collect();
        for component in components {
            if let Some(data) = state.flow_data_of(component) {
                out.push(RowFindings {
                    row: row.clone(),
                    component: (!component.is_root()).then(|| state.assembly.name(component)),
                    findings: check(&data.evaluated),
                });
            }
        }
    }
    out
}

/// What a library's index keeps of a design's flow data: the kinds of the
/// laws in them, and whether every path is known in every row. None for a
/// design without flow data.
pub fn summary(design: &DocState) -> Option<(Vec<String>, bool)> {
    let mut laws = BTreeSet::new();
    for (_, block) in design.flow_blocks() {
        laws.extend(block.law_kinds());
    }
    let findings = check_design(design);
    (!findings.is_empty()).then(|| {
        (
            laws.into_iter().collect(),
            findings.iter().all(|f| f.findings.all_known),
        )
    })
}
