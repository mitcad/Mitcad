// SPDX-License-Identifier: MIT
//! Shafts in the operation of one Mount Component panel (mitcad#7457), with
//! the mock kernel: `build_mount_shaft`'s `series`.
//!
//! - two shafts and a bracket on a profile's side, mounted one after the
//!   other in two orders, are one `series` led by the one mounted first, also
//!   saved and opened; a shaft mounted again stays one mount of it;
//! - one shaft taken out, dissolved and removed, and all of them removed:
//!   undone, redone, saved and opened, nothing else moved;
//! - a shaft of another operation leaves that one for the panel's; a
//!   component that is not mounted has no operation to join.
//!
//! Rod (Ø8 x 50) and Pin (Ø6 x 30) are held by their `shaft` mount frames,
//! Block has a hole frame for each, the bracket and the standing profile are
//! those of the tests of mitcad#7328. The components are made in the order
//! Rod, Pin, Bracket, which neither order of mounting is.

use serde_json::{Value, json};

use super::mount_sets_7328_tests::{
    bracket, cell, cells, features, mount, mount_fields, mounts, reopened, step, texts,
};
use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{all_ok, close, command, design, first, placed};

struct Setup {
    doc: Document<MockKernel>,
    profile: Value,
    /// The Block's occurrence.
    block: String,
    rod: String,
    pin: String,
    bracket: String,
}

/// A component with its features, placed by `transform`; the root active
/// again after.
fn component(
    doc: &mut Document<MockKernel>,
    name: &str,
    transform: Value,
    features: &[Value],
) -> ComponentUid {
    let root = doc.active_component().to_string();
    command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": transform}),
    )
    .unwrap();
    let made = doc.active_component();
    for def in features {
        command(doc, json!({"cmd": "add_feature", "def": def})).unwrap();
    }
    command(doc, json!({"cmd": "activate_component", "component": root})).unwrap();
    made
}

fn shaft(
    doc: &mut Document<MockKernel>,
    name: &str,
    x: f64,
    diameter: f64,
    length: f64,
) -> ComponentUid {
    component(
        doc,
        name,
        json!([[1, 0, 0, x], [0, 1, 0, 0], [0, 0, 1, 0]]),
        &[
            json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": diameter,
                   "height": length, "operation": "new_body"}),
            json!({"type": "joint_origin", "geometry": "xy",
                   "mount": {"name": "outside", "kind": "shaft", "diameter": diameter}}),
        ],
    )
}

fn setup() -> Setup {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let hole = |name: &str, y: f64, diameter: f64| {
        json!({"type": "joint_origin",
               "geometry": {"origin": [0, y, 20], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
               "mount": {"name": name, "kind": "hole", "diameter": diameter}})
    };
    let block = component(
        &mut doc,
        "Block",
        json!([[0, 0, 1, 0], [0, 1, 0, 200], [-1, 0, 0, 0]]),
        &[
            json!({"type": "box", "plane": "xy", "corner": [-15, -35], "length": 30,
                   "width": 70, "height": 20, "operation": "new_body"}),
            hole("bore_rod", -20.0, 8.1),
            hole("bore_pin", 20.0, 6.1),
        ],
    );
    let rod = shaft(&mut doc, "Rod", 100.0, 8.0, 50.0);
    let pin = shaft(&mut doc, "Pin", 150.0, 6.0, 30.0);
    let bracket = bracket(&mut doc);
    all_ok(&doc);
    let block = doc.assembly().occurrences_of(block).next().unwrap().uid;
    Setup {
        doc,
        profile,
        block: block.to_string(),
        rod: rod.to_string(),
        pin: pin.to_string(),
        bracket: bracket.to_string(),
    }
}

impl Setup {
    /// The command that mounts one of the three: a shaft into its hole, the
    /// bracket on the profile's side.
    fn fields(&self, component: &str) -> Value {
        if component == self.bracket {
            return mount_fields(
                &self.profile,
                self.bracket.parse().unwrap(),
                100.0,
                json!({}),
            );
        }
        let frame = if component == self.rod {
            "bore_rod"
        } else {
            "bore_pin"
        };
        json!({"cmd": "build_mount_shaft", "component": component,
               "hole": {"occurrence": self.block, "frame": frame}})
    }

    /// Mounts as the panel does, one undo step: with the first component it
    /// mounted as `series`.
    fn mount(&mut self, component: &str, series: Option<&str>) -> Value {
        let mut fields = self.fields(component);
        if let Some(with) = series {
            fields["series"] = json!(with);
        }
        let depth = self.doc.undo_depth();
        let answer = command(&mut self.doc, fields).unwrap_or_else(|e| panic!("{component}: {e}"));
        all_ok(&self.doc);
        assert_eq!(self.doc.undo_depth(), depth + 1, "one undo step");
        answer
    }

    /// The three mounted from one panel in this order.
    fn mount_all(&mut self, order: &[String]) {
        for (k, component) in order.iter().enumerate() {
            self.mount(component, (k > 0).then_some(order[0].as_str()));
        }
    }

    /// The two orders: a shaft first and last, and the bracket first.
    fn orders(&self) -> [[String; 3]; 2] {
        let [rod, pin, bracket] = self.all();
        [
            [rod.clone(), bracket.clone(), pin.clone()],
            [bracket, pin, rod],
        ]
    }

    /// The three in the order their components were made.
    fn all(&self) -> [String; 3] {
        [self.rod.clone(), self.pin.clone(), self.bracket.clone()]
    }

    /// Where a point off every axis of each of the three is in the design.
    fn places(&self) -> [[f64; 3]; 3] {
        self.all().map(|c| {
            let component: ComponentUid = c.parse().unwrap();
            let occurrence = self
                .doc
                .assembly()
                .occurrences_of(component)
                .next()
                .unwrap()
                .uid;
            placed(&self.doc, occurrence).apply_point([1.0, 2.0, 3.0])
        })
    }
}

/// The first mount of the operation `component` is in.
fn leader(doc: &Document<MockKernel>, component: &str) -> Value {
    mount(doc, component)["operation"].clone()
}

#[test]
fn shafts_and_a_bracket_of_one_panel_are_one_operation() {
    for k in 0..2 {
        let mut s = setup();
        let order = s.orders()[k].clone();
        s.mount_all(&order);
        let one = vec![cell("series", &s.all())];
        assert_eq!(cells(&s.doc), one);
        // Led by the one mounted first, not by the component made first.
        assert_eq!(leader(&s.doc, &order[2]), json!(order[0]));
        let opened = reopened(&s.doc);
        assert_eq!(cells(&opened), one, "saved and opened");
        assert_eq!(leader(&opened, &order[2]), json!(order[0]));

        // The last one undone and redone, whole.
        step(&mut s.doc, "undo");
        assert_eq!(mounts(&s.doc).len(), 2);
        assert_eq!(leader(&s.doc, &order[1]), json!(order[0]));
        step(&mut s.doc, "redo");
        assert_eq!(cells(&s.doc), one);

        // The same shaft again, from the panel that stays open and in an
        // edit of its own: the one mount it is, further in.
        let joint = mount(&s.doc, &s.pin)["joint"].clone();
        let was = s.places();
        for (depth, series) in [(4, Some(&order[0])), (6, None)] {
            let mut fields = json!({"cmd": "build_mount_shaft", "component": s.pin,
                                    "depth": depth});
            if let Some(with) = series {
                fields["series"] = json!(with);
            }
            let answer = command(&mut s.doc, fields).unwrap();
            all_ok(&s.doc);
            assert_eq!(answer["joint"], joint, "{answer}");
            assert_eq!(cells(&s.doc), one);
            assert_eq!(leader(&s.doc, &s.pin), json!(order[0]));
        }
        assert_eq!(s.doc.undo_label(), Some("Edit Pin"));
        let now = s.places();
        assert!(close(now[0], was[0]) && close(now[2], was[2]));
        // Into the block along the world's -x.
        assert!(
            close(now[1], [was[1][0] - 6.0, was[1][1], was[1][2]]),
            "{now:?}, before {was:?}"
        );
    }
}

#[test]
fn a_shaft_is_taken_out_dissolved_and_removed_as_the_other_mounts() {
    for k in 0..2 {
        let mut s = setup();
        let order = s.orders()[k].clone();
        s.mount_all(&order);
        let one = vec![cell("series", &s.all())];
        let rest = [s.pin.clone(), s.bracket.clone()];
        // The rod: the first mount of one order and the last of the other.
        // The next one mounted leads those that stay.
        let next = order.iter().find(|c| **c != s.rod).unwrap().clone();
        let was = s.places();
        let made = features(&s.doc).len();
        for (cmd, alone, gone) in [
            ("build_mount_take_out", true, 0),
            ("build_mount_dissolve", false, 0),
            ("build_mount_remove", false, 1),
        ] {
            let mut fields = json!({"cmd": cmd, "component": s.rod});
            if !alone {
                fields["set"] = json!(false);
            }
            let mut after = vec![cell("series", &rest)];
            if alone {
                after.insert(0, cell("", std::slice::from_ref(&s.rod)));
            }
            let depth = s.doc.undo_depth();
            command(&mut s.doc, fields).unwrap_or_else(|e| panic!("{cmd}: {e}"));
            all_ok(&s.doc);
            assert_eq!(s.doc.undo_depth(), depth + 1, "{cmd}: one undo step");
            for again in [false, true] {
                if again {
                    step(&mut s.doc, "undo");
                    assert_eq!(cells(&s.doc), one, "{cmd} undone");
                    assert_eq!(leader(&s.doc, &s.rod), json!(order[0]));
                    step(&mut s.doc, "redo");
                }
                assert_eq!(cells(&s.doc), after, "{cmd}");
                assert_eq!(leader(&s.doc, &s.pin), json!(next), "{cmd}");
                assert_eq!(features(&s.doc).len(), made - gone, "{cmd}");
                let now = s.places();
                assert!((0..3).all(|i| close(now[i], was[i])), "{cmd}: {now:?}");
            }
            assert_eq!(cells(&reopened(&s.doc)), after, "{cmd}, opened");
            step(&mut s.doc, "undo");
        }

        // The whole cell by one of its shafts.
        let answer = command(
            &mut s.doc,
            json!({"cmd": "build_mount_remove", "component": s.pin, "set": true}),
        )
        .unwrap();
        all_ok(&s.doc);
        assert_eq!(texts(&answer["unmounted"]), order, "{answer}");
        assert!(cells(&s.doc).is_empty());
        step(&mut s.doc, "undo");
        assert_eq!(cells(&s.doc), one);
    }
}

#[test]
fn a_shaft_joins_another_operation_alone() {
    let mut s = setup();
    let [rod, pin, bracket] = s.all();
    // The rod leads one panel's mounts, the pin another's with a copy of the
    // bracket.
    s.mount(&rod, None);
    s.mount(&bracket, Some(&rod));
    s.mount(&pin, None);
    let mut fields = s.fields(&bracket);
    fields["at"]["offset"] = json!(300.0);
    fields["copy"] = json!(true);
    fields["series"] = json!(pin);
    let copy = command(&mut s.doc, fields).unwrap()["component"]
        .as_str()
        .unwrap()
        .to_owned();
    all_ok(&s.doc);
    assert_eq!(
        cells(&s.doc),
        vec![
            cell("series", &[rod.clone(), bracket.clone()]),
            cell("series", &[pin.clone(), copy.clone()]),
        ]
    );
    // The rod mounted again from the second panel: with the pin and the copy.
    s.mount(&rod, Some(&pin));
    assert_eq!(
        cells(&s.doc),
        vec![
            cell("series", &[rod.clone(), pin.clone(), copy.clone()]),
            cell("", std::slice::from_ref(&bracket)),
        ]
    );
    // Taken out it is alone: not with the bracket again.
    command(
        &mut s.doc,
        json!({"cmd": "build_mount_take_out", "component": rod}),
    )
    .unwrap();
    assert_eq!(
        cells(&s.doc),
        vec![
            cell("", std::slice::from_ref(&rod)),
            cell("series", &[pin.clone(), copy]),
            cell("", std::slice::from_ref(&bracket)),
        ]
    );

    // Only a mounted component has an operation to join.
    let before = s.doc.to_json();
    let mut fields = s.fields(&rod);
    fields["series"] = json!("Block");
    let err = command(&mut s.doc, fields).unwrap_err();
    assert!(
        err.contains("Block is no mounted component: a mount joins the series of a mounted one"),
        "{err}"
    );
    assert_eq!(s.doc.to_json(), before, "nothing changed");
}
