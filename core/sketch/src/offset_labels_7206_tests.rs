// SPDX-License-Identifier: MIT
//! Where the distance label of a derived offset with sharp corners stands
//! (mitcad#7206, GitHub mitcad/Mitcad#2005): an imported offset of a chain
//! of a line and a spline has no dimension, and its label runs straight
//! across the gap at the middle of the chain's first curve, on the offset's
//! side whichever way that curve runs.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::offset_labels::{derived_labels, offset_labels, offset_of_label};
use crate::parameters::Parameters;
use crate::values::ValueInput;

/// The spline of `offset_sharp_3977_tests`: it leaves the line's end at 45
/// degrees up and to the right, so the offset to the left has a sharp outer
/// corner there.
const SPLINE: [P2; 4] = [[7.5, 20.0], [12.5, 25.0], [17.5, 35.0], [17.5, 45.0]];

#[test]
fn a_sharp_derived_offsets_label_is_at_the_middle_of_the_first_curve() {
    // The line drawn along the chain, and against it.
    for along in [true, false] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let low = edit.add_point([7.5, 5.0]);
        let control: Vec<EntityUid> = SPLINE.iter().map(|p| edit.add_point(*p)).collect();
        let (start, end) = if along {
            (low, control[0])
        } else {
            (control[0], low)
        };
        let line = edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        });
        let spline = edit.add_curve(EntityKind::Spline {
            degree: 3,
            control,
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        });
        let (id, results) = edit
            .derived_offset(
                &[(line, along), (spline, true)],
                false,
                &ValueInput::Number(3.0),
                -3.0,
                true,
            )
            .unwrap();
        let solved = edit.solved().unwrap();
        let (def, _) = edit.finish().unwrap();
        // No dimension holds it: the label is the record's.
        assert!(def.dimensions.is_empty() && offset_labels(&def).is_empty());
        assert_eq!(offset_of_label(&def, id), Some(id));
        let labels = derived_labels(&def, &solved, &|p| params.value(p));
        assert_eq!(labels.len(), 1, "along {along}");
        let label = labels[0];
        assert_eq!(
            (label.offset, label.source, label.copy),
            (id, line, results[0])
        );
        assert_eq!(params.value(label.distance), Some(3.0));
        assert!(dist(label.from, [7.5, 12.5]) < 1e-9, "{:?}", label.from);
        assert!(dist(label.to, [4.5, 12.5]) < 1e-9, "{:?}", label.to);
    }
}
