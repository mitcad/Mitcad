// SPDX-License-Identifier: MIT
//! Tests of `kernel.rs` that need no document.

use crate::kernel::KernelError;

/// The inputs a union lost (mitcad#4219), read from the text the geometry
/// kernel's union fails with (geometry/src/union_groups.cpp,
/// `lost_inputs_error`): the message with its `[placed: …]` line, the
/// detail alone, and a text that names none.
#[test]
fn the_lost_inputs_are_read_from_the_kernels_text() {
    const LOST: &str = "the union lost material of the shapes it joins";
    let whole = |lost: &str| {
        format!(
            "{LOST}\n[placed: {{\"message\":\"{LOST}\",\"detail\":\"{LOST}; inputs it lost: {lost}\",\"places\":[{{\"kind\":\"point\",\"at\":[3,4,1]}}]}}]"
        )
    };
    assert_eq!(KernelError::union_lost_inputs(&whole("1")), [1]);
    assert_eq!(KernelError::union_lost_inputs(&whole("0, 2")), [0, 2]);
    assert_eq!(
        KernelError::union_lost_inputs("x; inputs it lost: 3, 12"),
        [3, 12]
    );
    assert!(KernelError::union_lost_inputs(LOST).is_empty());
}
