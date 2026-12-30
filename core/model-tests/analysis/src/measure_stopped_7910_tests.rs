// SPDX-License-Identifier: MIT
//! The `measure` query in a model job (mitcad#7910, the selection card's
//! reads): the job's cancel reaches the kernel's measuring, whose stop is
//! no answer; a measurement the kernel finished although the cancel came is
//! answered.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::RecomputeMonitor;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

#[test]
fn a_jobs_cancel_stops_the_kernels_measuring() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    doc.command(
        &json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
            "length": 20, "width": 20, "height": 20, "operation": "new_body"}})
        .to_string(),
    )
    .unwrap();
    let request = json!({"query": "measure", "a": {"body": "F1.b0"}}).to_string();
    let whole = doc.query(&request).unwrap();
    let measured: Value = serde_json::from_str(&whole).unwrap();
    assert_eq!(measured["a"]["kind"], "body");

    // The cancel comes as the kernel measures: with `stop_on_cancel` it
    // stops inside, as the geometry does; without, it finishes.
    for stops in [true, false] {
        let monitor = Arc::new(RecomputeMonitor::new());
        doc.set_monitor(Some(monitor.clone()));
        doc.kernel().stop_on_cancel.set(stops);
        *doc.kernel().cancel_on.borrow_mut() = Some(("measure", monitor.clone()));
        let calls = doc.kernel().count("measure");
        let answer = doc.query(&request);
        assert_eq!(doc.kernel().count("measure"), calls + 1);
        assert!(monitor.is_cancelled());
        if stops {
            let error = answer.unwrap_err().to_string();
            assert!(error.contains("cancel"), "{error}");
        } else {
            assert_eq!(answer.unwrap(), whole);
        }
        doc.kernel().cancel_on.borrow_mut().take();
        doc.kernel().stop_on_cancel.set(false);
        doc.set_monitor(None);
    }
    assert_eq!(doc.query(&request).unwrap(), whole);
}
