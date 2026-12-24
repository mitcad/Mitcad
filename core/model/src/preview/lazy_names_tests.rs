// SPDX-License-Identifier: MIT
//! The bodies' names of a picture (mitcad#5994, `LazyBodyNames`): made
//! only when the first is asked for, once, and each the name
//! `Document::body_name` gives.

use super::LazyBodyNames;
use crate::ids::{BodyUid, FeatureUid};
use crate::test_support::block;

#[test]
fn the_names_are_made_once_when_first_asked_for_and_are_the_body_names() {
    let b = block();
    let names = LazyBodyNames::new(&b.doc);
    // A picture whose bodies all draw asks for none: none are made.
    assert!(!names.made());
    assert_eq!(names.name(b.body), b.doc.body_name(b.body));
    assert_eq!(names.name(b.body), "Body1");
    assert!(names.made());
    // A body the design does not have goes by its id, as body_name says.
    let missing = BodyUid {
        feature: FeatureUid(99),
        index: 0,
    };
    assert_eq!(names.name(missing), b.doc.body_name(missing));
    assert_eq!(names.name(missing), missing.to_string());
}
