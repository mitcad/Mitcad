// SPDX-License-Identifier: MIT
//! Expressions taken apart when a placed profile is made from another part
//! (`part_swap.rs`).

use mitcad_model_build::internal::numeric_tail;

#[test]
fn a_number_at_the_end_of_an_expression_is_taken_apart() {
    let tail = |text: &str| numeric_tail(text);
    assert_eq!(tail("d12 / 2 - 15"), Some(("d12 / 2".to_owned(), -15.0)));
    assert_eq!(tail("(width) + 7.5"), Some(("(width)".to_owned(), 7.5)));
    // No sum of its own at the top.
    assert_eq!(tail("d12 * (a - 15)"), None);
    assert_eq!(tail("d12 * 15"), None);
    assert_eq!(tail("(a - 15"), None);
    assert_eq!(tail("width"), None);
    // A choice's last branch is not the whole.
    assert_eq!(tail("if(a > 1; b; c) ? 1 : d - 15"), None);
}
