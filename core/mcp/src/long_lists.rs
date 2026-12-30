// SPDX-License-Identifier: MIT
//! Plain `faces` and `edges` queries of large bodies (mitcad#7465): a slot
//! profile has hundreds of faces, and their whole list fills an agent's
//! context. Over MCP a request without a filter or a page asks for at most
//! [`MOST`] items; a body with more answers the first ones with their
//! `total` and a `hint` (`core/model-api/src/face_lists.rs`). The
//! application's own queries and `mitcad-cli` still get every item.

use serde_json::{Value, json};

/// The most faces or edges a plain request answers over MCP.
pub const MOST: usize = 40;

/// Adds [`MOST`] to a `faces` or `edges` request that does not say how many
/// items it takes; every other request stays as it is.
pub fn bound(request: &mut Value) {
    if !matches!(request["query"].as_str(), Some("faces" | "edges")) {
        return;
    }
    if let Some(fields) = request.as_object_mut() {
        fields.entry("most").or_insert_with(|| json!(MOST));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_list_of_faces_or_edges_is_bounded() {
        for query in ["faces", "edges"] {
            let mut request = json!({"query": query, "body": "F2.b0"});
            bound(&mut request);
            assert_eq!(request["most"], MOST);
            let mut own = json!({"query": query, "body": "F2.b0", "most": 5});
            bound(&mut own);
            assert_eq!(own["most"], 5);
        }
        let bodies = json!({"query": "bodies"});
        let mut request = bodies.clone();
        bound(&mut request);
        assert_eq!(request, bodies);
        let mut text = json!("faces");
        bound(&mut text);
        assert_eq!(text, "faces");
    }
}
