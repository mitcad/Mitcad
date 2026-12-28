// SPDX-License-Identifier: MIT
//! The tools a design command's cutter can be taken from (mitcad#7226,
//! the `cam_cutters` query): those that suit the command, by the design's
//! machines, then the project's and the user's tool libraries and tool
//! cribs. The commands copy the sizes and keep which tool they are from
//! ([`CutterOrigin`]).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::super::Document;
use super::library_items::CamLibraryItemsCommands;
use crate::cam::library::{self, CamLibrary};
use crate::cam::places;
use crate::cam::tool_library as tl;
use crate::cam::{CamTool, ToolKind, engine::RouterProfile};
use crate::kernel::Kernel;
use mitcad_model::features::CutterOrigin;

/// The design commands that ask for a cutter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutterFor {
    RouterEdge,
    KerfCuts,
    Dogbone,
    MortiseTenon,
}

impl CutterFor {
    pub const ALL: [CutterFor; 4] = [
        CutterFor::RouterEdge,
        CutterFor::KerfCuts,
        CutterFor::Dogbone,
        CutterFor::MortiseTenon,
    ];

    /// Whether a tool suits the command: Router Edge takes router bits,
    /// Kerf Cuts mills and V-bits, Dogbone and Mortise and Tenon flat end
    /// mills and straight router bits.
    pub fn takes(self, tool: &CamTool) -> bool {
        match self {
            CutterFor::RouterEdge => matches!(tool.shape, ToolKind::Router { .. }),
            CutterFor::KerfCuts => matches!(
                tool.shape,
                ToolKind::Flat
                    | ToolKind::Bull { .. }
                    | ToolKind::Ball
                    | ToolKind::Engraver { .. }
                    | ToolKind::Chamfer { .. }
            ),
            CutterFor::Dogbone | CutterFor::MortiseTenon => match &tool.shape {
                ToolKind::Flat => true,
                ToolKind::Router { bit } => bit.profile == RouterProfile::Straight,
                _ => false,
            },
        }
    }
}

/// The numbers of a value, each under its place in it (`bit.radius`).
fn numbers(value: &Value, at: &str, out: &mut BTreeMap<String, f64>) {
    let under = |name: &str| {
        if at.is_empty() {
            name.to_owned()
        } else {
            format!("{at}.{name}")
        }
    };
    match value {
        Value::Number(n) => {
            if let Some(n) = n.as_f64() {
                out.insert(at.to_owned(), n);
            }
        }
        Value::Object(map) => {
            for (name, v) in map {
                numbers(v, &under(name), out);
            }
        }
        Value::Array(list) => {
            for (i, v) in list.iter().enumerate() {
                numbers(v, &under(&i.to_string()), out);
            }
        }
        _ => {}
    }
}

/// What a feature keeps of the tool its sizes come from.
pub fn origin_of(tool: &CamTool, key: String) -> CutterOrigin {
    let shape = serde_json::to_value(&tool.shape).unwrap_or_default();
    let mut kind = shape["kind"].as_str().unwrap_or_default().to_owned();
    if let Some(profile) = shape["bit"]["profile"].as_str() {
        kind = format!("{kind} {profile}");
    }
    let mut sizes = BTreeMap::new();
    numbers(&shape, "", &mut sizes);
    sizes.insert("diameter".to_owned(), tool.diameter);
    sizes.insert("flute_length".to_owned(), tool.flute_length);
    CutterOrigin {
        name: if tool.name.trim().is_empty() {
            tool.shape.words().to_owned()
        } else {
            tool.name.clone()
        },
        key,
        kind,
        sizes,
    }
}

fn row(tool: &CamTool, key: String, numbered: bool) -> Value {
    json!({
        "cutter": origin_of(tool, key),
        "number": numbered.then_some(tool.number),
        "diameter": tool.diameter,
        "flute_length": tool.flute_length,
        "shape": tool.shape,
    })
}

/// The `cam_cutters` query on a document.
pub trait CamCuttersCommands<K: Kernel> {
    /// The tools that suit `command`, `{groups: [{place, kind, name,
    /// tools: [{cutter, number, diameter, flute_length, shape}]}]}`:
    /// `place` `design`, `project` or `user`; `kind` `machine` (a tool
    /// crib or a design's machine) or `library`. Groups without a suitable
    /// tool are left out. `design` false: the libraries alone (what a
    /// panel reads apart from the design); `libraries` false: the design's
    /// machines alone, no file read.
    fn cam_cutters_json(
        &self,
        command: CutterFor,
        project: Option<&Path>,
        design: bool,
        libraries: bool,
    ) -> Value;
}

impl<K: Kernel> CamCuttersCommands<K> for Document<K> {
    fn cam_cutters_json(
        &self,
        command: CutterFor,
        project: Option<&Path>,
        design: bool,
        libraries: bool,
    ) -> Value {
        let mut groups: Vec<Value> = Vec::new();
        let mut add = |place: &str, kind: &str, name: &str, tools: Vec<Value>| {
            if !tools.is_empty() {
                groups.push(json!({"place": place, "kind": kind, "name": name, "tools": tools}));
            }
        };
        let of_machine = |place: &str, id: &str, tools: &[CamTool]| -> Vec<Value> {
            tools
                .iter()
                .filter(|t| command.takes(t))
                .map(|t| row(t, format!("{place}/{id}/{}", t.number), true))
                .collect()
        };
        if design {
            for m in &self.state().cam.machines {
                let name = if m.machine.name.trim().is_empty() {
                    &m.id
                } else {
                    &m.machine.name
                };
                add(
                    "design",
                    "machine",
                    name,
                    of_machine("design", &m.id, &m.tools.tools),
                );
            }
        }
        if !libraries {
            return json!({"groups": groups});
        }
        let project = self.cam_project(project);
        for (place, folder) in places::reading_places(project.as_deref()) {
            let place_id = CamLibrary::id(place);
            for l in tl::read_tool_libraries(place, &folder).0 {
                let tools = l
                    .tools
                    .iter()
                    .filter(|t| command.takes(&t.tool))
                    .map(|t| {
                        let key = format!("{place_id}/library/{}/{}", l.id, t.id);
                        row(&t.tool, key, false)
                    })
                    .collect();
                add(place_id, "library", &l.name, tools);
            }
            for m in library::read_library(place, &folder).0 {
                let name = if m.machine.name.trim().is_empty() {
                    &m.id
                } else {
                    &m.machine.name
                };
                add(
                    place_id,
                    "machine",
                    name,
                    of_machine(&format!("{place_id}/machine"), &m.id, &m.tools.tools),
                );
            }
        }
        json!({"groups": groups})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(shape: &Value) -> CamTool {
        serde_json::from_value(json!({
            "number": 3, "name": "", "shape": shape, "diameter": 6.0,
            "flute_length": 22.0, "length": 35.0
        }))
        .unwrap()
    }

    #[test]
    fn each_command_takes_the_tools_that_suit_it() {
        let taken = |shape: Value| -> Vec<bool> {
            let tool = tool(&shape);
            CutterFor::ALL.iter().map(|c| c.takes(&tool)).collect()
        };
        assert_eq!(taken(json!({"kind": "flat"})), [false, true, true, true]);
        assert_eq!(
            taken(json!({"kind": "engraver", "angle": 60.0})),
            [false, true, false, false]
        );
        assert_eq!(
            taken(json!({"kind": "router", "bit": {"profile": "straight", "diameter": 6.0}})),
            [true, false, true, true]
        );
        assert_eq!(
            taken(json!({"kind": "router", "bit": {"profile": "cove", "radius": 6.0}})),
            [true, false, false, false]
        );
        assert_eq!(
            taken(json!({"kind": "drill"})),
            [false, false, false, false]
        );
    }

    #[test]
    fn an_origin_holds_every_size_and_the_profile() {
        let cove = tool(&json!({"kind": "router", "bit": {"profile": "cove", "radius": 6.0}}));
        let origin = origin_of(&cove, "design/m/3".to_owned());
        assert_eq!(origin.kind, "router cove");
        assert_eq!(origin.sizes["bit.radius"], 6.0);
        assert_eq!(origin.sizes["diameter"], 6.0);
        assert_eq!(origin.sizes["flute_length"], 22.0);
        assert!(!origin.name.is_empty());
        let mut other = cove.clone();
        other.flute_length = 30.0;
        assert_ne!(origin.sizes, origin_of(&other, String::new()).sizes);
    }
}
