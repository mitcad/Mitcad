// SPDX-License-Identifier: MIT
//! Copies of operations and setups (docs/cam.md "Copy and Paste"): what a
//! copy names by an id gets the id of the copy made with it ([`NewIds`]),
//! and what an operation or a setup of another design names of that design
//! stays behind. One mapping for Duplicate, Paste, the templates and a
//! nest's sheets.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{
    CamInput, CamMachine, CamOperation, CamSetup, ManualCode, OperationKind, SetupRef, Stock,
    StockMaterial,
};
use crate::material::built_in_material;

/// The operations a paste makes copies of.
#[derive(Debug, Clone, PartialEq)]
pub enum CopiedOperations {
    /// Operations of this design, by their ids.
    Here(Vec<u32>),
    /// Operations as they are in another design, with their ids there.
    Elsewhere(Vec<CamOperation>),
}

/// The setup a paste makes a copy of.
#[derive(Debug, Clone, PartialEq)]
pub enum CopiedSetup {
    /// A setup of this design.
    Here(SetupRef),
    /// A setup as it is in another design, with its operations.
    Elsewhere(Box<CamSetup>),
}

/// Operations as `cam_operations` gives them, read whole; what the query
/// adds to them (their state, their tool's name) is not used.
pub fn read_operations(copied: Vec<Value>) -> Result<Vec<CamOperation>, String> {
    copied
        .into_iter()
        .map(|value| {
            serde_json::from_value(value)
                .map_err(|e| format!("The copied operation cannot be read: {e}"))
        })
        .collect()
}

/// A setup as `cam_setups` gives it, read whole; what the query adds to it
/// (its work, its patterns' copies as they are cut) is not used, but for
/// the directions and axes its patterns picked in its own design: they are
/// kept in numbers, as they were worked out there.
pub fn read_setup(mut copied: Value) -> Result<CamSetup, String> {
    let patterns = copied.get_mut("patterns").and_then(Value::as_array_mut);
    for pattern in patterns.into_iter().flatten() {
        if let Some(fields) = pattern.as_object_mut() {
            let found = |of: Option<&Value>| of.filter(|v| v.is_array()).cloned();
            let directions = fields.get("directions");
            let worked_out = [
                ("direction", found(directions.and_then(|d| d.get(0)))),
                ("direction2", found(directions.and_then(|d| d.get(1)))),
                ("axis", found(fields.get("center"))),
            ];
            for (name, numbers) in worked_out {
                if let Some(numbers) = numbers
                    && let Some(kept) = fields.get_mut("kind").and_then(|k| k.get_mut(name))
                    && kept.is_object()
                {
                    *kept = numbers;
                }
            }
            for worked_out in [
                "copies",
                "count",
                "counts",
                "spacings",
                "directions",
                "center",
                "angle",
                "warning",
                "error",
            ] {
                fields.remove(worked_out);
            }
        }
    }
    serde_json::from_value(copied).map_err(|e| format!("The copied setup cannot be read: {e}"))
}

/// The ids of operations copied together: each one's own and its copy's.
#[derive(Debug, Clone, Default)]
pub struct NewIds(BTreeMap<u32, u32>);

impl NewIds {
    pub fn add(&mut self, own: u32, copy: u32) {
        self.0.insert(own, copy);
    }

    /// The copy of an operation; none when it was not copied.
    pub fn copy_of(&self, own: u32) -> Option<u32> {
        self.0.get(&own).copied()
    }

    /// The operation a copy follows (a rest machining's chosen one, a
    /// V-Carve Clearance's V-Carve): the copy of the one its original
    /// follows, else that one itself where it `stays` (the copy is in its
    /// setup), else none. True when the copy follows one and has none now:
    /// the user chooses it.
    pub fn follow(&self, copy: &mut CamOperation, stays: impl Fn(u32) -> bool) -> bool {
        let Some(followed) = copy.kind.followed_operation_mut() else {
            return false;
        };
        *followed =
            followed.and_then(|own| self.copy_of(own).or_else(|| stays(own).then_some(own)));
        followed.is_none()
    }

    /// Gives a setup's copy its patterns and manual G-code, naming the
    /// operations' copies; what names an operation that was not copied is
    /// left out.
    pub fn bring_patterns_and_code(&self, own: &CamSetup, copy: &mut CamSetup) {
        copy.patterns = own
            .patterns
            .iter()
            .filter_map(|p| {
                let mut p = p.clone();
                p.operations = p
                    .operations
                    .iter()
                    .filter_map(|o| self.copy_of(*o))
                    .collect();
                (!p.operations.is_empty()).then_some(p)
            })
            .collect();
        copy.manual_code = self.manual_code(&own.manual_code);
        if let Some(lathe) = &mut copy.lathe {
            lathe.manual_code = own
                .lathe
                .as_ref()
                .map(|l| self.manual_code(&l.manual_code))
                .unwrap_or_default();
        }
    }

    fn manual_code(&self, blocks: &[ManualCode]) -> Vec<ManualCode> {
        blocks
            .iter()
            .filter_map(|block| {
                let after = match block.after {
                    Some(own) => Some(self.copy_of(own)?),
                    None => None,
                };
                Some(ManualCode {
                    after,
                    ..block.clone()
                })
            })
            .collect()
    }
}

/// What an operation left in the design it came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftBehind {
    /// Something picked: its geometry, its entry or predrill positions, its
    /// center.
    pub picks: bool,
    /// Its holding tabs, which were placed at picked points.
    pub tabs: bool,
}

/// The toolpath patterns, by name, whose picks could not be put in numbers
/// and stayed in the design they came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftPatterns {
    /// Their picked directions are along the work X or Y now.
    pub directions: Vec<String>,
    /// Left out, as they have no place without the axis they went round.
    pub gone: Vec<String>,
}

/// What a setup left in the design it came from, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftOfSetup {
    /// The operations left out, as they cut a Router Edge.
    pub operations: Vec<String>,
    pub patterns: LeftPatterns,
}

impl CamOperation {
    /// Leaves behind what was picked in the operation's own design. The
    /// stock stays: it is every setup's. Holding tabs at picked positions
    /// go whole, as they have no place without them.
    pub fn leave_picks(&mut self) -> LeftBehind {
        let picked = self.inputs.len();
        self.inputs.retain(|input| *input == CamInput::Stock);
        let mut left = LeftBehind {
            picks: self.inputs.len() < picked
                || !self.entry_positions.is_empty()
                || !self.predrill_positions.is_empty(),
            tabs: false,
        };
        self.entry_positions.clear();
        self.predrill_positions.clear();
        // The numbers of the picked outlines.
        self.flipped_outlines.clear();
        if let OperationKind::RoundFinish { center, .. } = &mut self.kind {
            left.picks |= center.take().is_some();
        }
        if self.tabs.as_ref().is_some_and(|t| t.positions.is_some()) {
            self.tabs = None;
            left.tabs = true;
        }
        left
    }

    /// Leaves behind the points profile it follows, on its way into another
    /// setup: a profile's id is its own setup's, and another profile may
    /// have it there. True when it followed one: the user chooses its
    /// geometry again.
    pub fn leave_profile(&mut self) -> bool {
        self.turning
            .as_mut()
            .is_some_and(|turning| turning.profile.take().is_some())
    }

    /// Whether it cuts a Router Edge, a feature of its own design: it cannot
    /// go into another one.
    pub fn cuts_router_edge(&self) -> bool {
        matches!(self.kind, OperationKind::RouterEdge { .. })
    }
}

impl CamMachine {
    /// Leaves behind its tools' rows for the materials of its own design.
    pub fn leave_design(&mut self) {
        for tool in &mut self.tools.tools {
            tool.design_cutting_data.clear();
        }
    }
}

impl CamSetup {
    /// Leaves behind the material of its own design its stock was picked to
    /// be (mitcad#7215): the bodies' takes its place. A built-in material
    /// stays, as every design has it.
    pub fn leave_material(&mut self) {
        self.cut_as = None;
        if let Some(StockMaterial::Material(id)) = &self.stock_material
            && built_in_material(id).is_none()
        {
            self.stock_material = Some(StockMaterial::FromBody);
        }
    }

    /// Leaves behind what the setup names of its own design: its bodies and
    /// fixtures, a stock body, a material of the design, its work zero and
    /// axes, the picks of its toolpath patterns
    /// ([`Self::leave_pattern_picks`]), its place on the machine, its
    /// operations that cut a Router Edge (manual G-code after one follows
    /// the operation before it).
    pub fn leave_design(&mut self) -> LeftOfSetup {
        self.leave_material();
        self.bodies.clear();
        self.fixtures.clear();
        if matches!(self.stock, Stock::Body { .. }) {
            self.stock = Stock::default();
        }
        self.wcs = Default::default();
        let patterns = self.leave_pattern_picks();
        self.placement = None;
        let mut left_out = Vec::new();
        while let Some(index) = self.operations.iter().position(|o| o.cuts_router_edge()) {
            self.operation_leaves(index);
            left_out.push(self.operations.remove(index).name);
        }
        LeftOfSetup {
            operations: left_out,
            patterns,
        }
    }

    /// Leaves behind what its toolpath patterns still pick in the design,
    /// the picks not put in numbers ([`read_setup`],
    /// [`CamPatternKind::put_in_numbers`](super::pattern::CamPatternKind::put_in_numbers)): a
    /// picked direction is a new pattern's again, along the work X or Y; a
    /// pattern round a picked axis has no place without it and goes.
    pub fn leave_pattern_picks(&mut self) -> LeftPatterns {
        let mut left = LeftPatterns::default();
        self.patterns.retain_mut(|p| {
            if !p.kind.is_picked() {
                return true;
            }
            let stays = p.kind.leave_picks();
            let names = if stays {
                &mut left.directions
            } else {
                &mut left.gone
            };
            names.push(p.name.clone());
            stays
        });
        left
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn operation(id: u32, kind: Value) -> CamOperation {
        serde_json::from_value(json!({"id": id, "name": format!("Op {id}"), "kind": kind,
                                      "tool": 1}))
        .unwrap()
    }

    fn followed(op: &mut CamOperation) -> Option<u32> {
        op.kind.followed_operation_mut().and_then(|f| *f)
    }

    #[test]
    fn a_copy_follows_the_copy_else_the_operation_beside_it_else_none() {
        let mut ids = NewIds::default();
        ids.add(4, 40);
        for kind in [
            json!({"type": "rest", "source": {"kind": "operation", "operation": 4}}),
            json!({"type": "adaptive", "rest": {"kind": "operation", "operation": 4}}),
            json!({"type": "roughing_3d", "adaptive": true,
                   "rest": {"kind": "operation", "operation": 4}}),
            json!({"type": "v_carve_clearance", "v_carve": 4}),
        ] {
            let mut copy = operation(9, kind.clone());
            assert!(!ids.follow(&mut copy, |_| true), "{kind}");
            assert_eq!(followed(&mut copy), Some(40), "{kind}");
            let alone = NewIds::default();
            let mut copy = operation(9, kind.clone());
            assert!(!alone.follow(&mut copy, |own| own == 4), "{kind}");
            assert_eq!(followed(&mut copy), Some(4), "{kind}");
            assert!(alone.follow(&mut copy, |_| false), "{kind}");
            assert_eq!(followed(&mut copy), None, "{kind}");
        }
        // What follows no chosen operation needs none.
        for kind in [
            json!({"type": "pocket"}),
            json!({"type": "rest", "from_tool": 2}),
            json!({"type": "rest", "source": {"kind": "previous_operations"}}),
        ] {
            assert!(
                !ids.follow(&mut operation(9, kind.clone()), |_| false),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_setup_leaves_what_its_patterns_pick_in_the_design() {
        let line = json!({"at": {"sketch": "F4", "curve": "c3"}});
        let mut own: CamSetup = serde_json::from_value(json!({
            "id": 1, "name": "Setup 1",
            "patterns": [
                {"name": "Slanted", "operations": [2], "kind":
                    {"type": "grid", "direction": line, "count": 3, "spacing": 50,
                     "direction2": line}},
                {"name": "Row", "operations": [3], "kind":
                    {"type": "linear", "direction": [1, 1]}},
                {"name": "Round a boss", "operations": [4], "kind":
                    {"type": "circular", "axis": {"at": {"point": [60, 15, 0]}}, "count": 4}},
                {"name": "Round a place", "operations": [5], "kind":
                    {"type": "circular", "axis": [60, 15], "count": 4}}]
        }))
        .unwrap();
        let left = own.leave_design();
        assert_eq!(left.operations, Vec::<String>::new());
        assert_eq!(left.patterns.directions, ["Slanted"]);
        assert_eq!(left.patterns.gone, ["Round a boss"]);
        let kinds: Vec<Value> = own
            .patterns
            .iter()
            .map(|p| serde_json::to_value(&p.kind).unwrap())
            .collect();
        assert_eq!(kinds.len(), 3);
        assert_eq!(kinds[0]["direction"], json!([1.0, 0.0]));
        assert_eq!(kinds[0]["direction2"], json!([0.0, 1.0]));
        assert_eq!(kinds[0]["count"], json!(3));
        assert_eq!(kinds[1]["direction"], json!([1.0, 1.0]));
        assert_eq!(kinds[2]["axis"], json!([60.0, 15.0]));
    }

    #[test]
    fn patterns_and_manual_code_name_the_copies_on_a_mill_and_a_lathe() {
        let own: CamSetup = serde_json::from_value(json!({
            "id": 1, "name": "Setup 1",
            "patterns": [{"operations": [2, 3]}, {"operations": [5]}],
            "manual_code": [{"text": "M0"}, {"text": "M1", "after": 3}, {"text": "M2", "after": 5}],
            "lathe": {"manual_code": [{"text": "M3", "after": 2}, {"text": "M4", "after": 5}]}
        }))
        .unwrap();
        let mut ids = NewIds::default();
        ids.add(2, 20);
        ids.add(3, 30);
        let mut copy = own.clone();
        ids.bring_patterns_and_code(&own, &mut copy);
        assert_eq!(copy.patterns.len(), 1);
        assert_eq!(copy.patterns[0].operations, [20, 30]);
        let after = |blocks: &[ManualCode]| -> Vec<(String, Option<u32>)> {
            blocks.iter().map(|b| (b.text.clone(), b.after)).collect()
        };
        assert_eq!(
            after(&copy.manual_code),
            [("M0".to_owned(), None), ("M1".to_owned(), Some(30))]
        );
        assert_eq!(
            after(&copy.lathe.unwrap().manual_code),
            [("M3".to_owned(), Some(20))]
        );
    }
}
