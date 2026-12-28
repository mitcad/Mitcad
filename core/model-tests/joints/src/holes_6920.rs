// SPDX-License-Identifier: MIT
//! Blocks with holes, round stubs and a library of threaded parts for the
//! tests of what a hole asks of the part placed in it (mitcad#6920) and of
//! which of the part's ends goes there (mitcad#7310), with
//! the mock kernel, whose holes' walls are told where they are.
//!
//! The document's first features are planes: the library's designs have
//! their round sides on `F1` and `F2`, which the kernel knows by name.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
pub(crate) const EPS: f64 = 1e-6;

/// A round wall from `from` down to `to` on the z axis: a hole's when
/// `internal`.
pub(crate) fn round(diameter: f64, from: f64, to: f64, internal: bool) -> Cylinder {
    Cylinder {
        axis: Axis {
            origin: [0.0, 0.0, from],
            direction: [0.0, 0.0, -1.0],
        },
        radius: diameter / 2.0,
        length: from - to,
        internal,
    }
}

/// A kernel that knows the round sides of the library's designs.
pub(crate) fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    for (face, diameter) in [("F1:side0", 5.0), ("F2:side0", 33.249)] {
        kernel
            .face_cylinders
            .borrow_mut()
            .insert(face.to_owned(), round(diameter, 30.0, 0.0, false));
    }
    kernel
}

pub(crate) fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

pub(crate) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

pub(crate) fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    run(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(crate) fn parameters(doc: &mut Document<MockKernel>, all: &[(&str, &str)]) {
    for (name, expression) in all {
        run(
            doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
}

pub(crate) fn table(
    doc: &mut Document<MockKernel>,
    options: &[&str],
    others: &[&str],
    rows: &[Value],
) {
    run(
        doc,
        json!({"cmd": "set_configurations", "configurations": {"options": options,
            "closed": true, "parameters": others, "default": rows[0]["name"], "rows": rows}}),
    );
}

/// A screw: its seat under its head, its cosmetic thread M5 in every row, as
/// in the published library. `joined`: its shank was threaded as a body of
/// its own and joined to its head afterwards (mitcad#7252).
fn screw(joined: bool) -> String {
    let mut doc = Document::new(kernel());
    parameters(
        &mut doc,
        &[("Size", "'M5'"), ("Length", "20 mm"), ("D", "5 mm")],
    );
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "D",
               "height": "Length", "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "joint_origin", "geometry": "xy",
               "mount": {"name": "seat", "kind": "shaft"}}),
    );
    add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
               "thread": {"designation": "M5x0.8", "class": "6g"}}),
    );
    if joined {
        let head = add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [-4, -4], "length": 8, "width": 8,
                   "height": -5, "operation": "new_body"}),
        );
        add(
            &mut doc,
            json!({"type": "combine", "target": format!("{head}.b0"), "tools": ["F1.b0"],
                   "operation": "join"}),
        );
    }
    let mut rows = Vec::new();
    for (size, d) in [("M5", 5), ("M6", 6), ("M8", 8), ("M8x1", 8), ("M10", 10)] {
        // (No M10 is 20 long.)
        for length in [20, 30].into_iter().filter(|l| d < 10 || *l > 20) {
            rows.push(json!({"name": format!("{size}x{length}"),
                "values": {"Size": format!("'{size}'"), "Length": format!("{length} mm"),
                           "D": format!("{d} mm")}}));
        }
    }
    table(&mut doc, &["Size", "Length"], &["D"], &rows);
    doc.to_json()
}

/// A pipe's end whose frame says no more than its diameter, as the
/// published fittings' do: the thread is the design's.
fn nipple() -> String {
    let mut doc = Document::new(kernel());
    parameters(&mut doc, &[("Size", "'1'"), ("Thread_D", "33.249 mm")]);
    add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 1}}),
    );
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "Thread_D",
               "height": 30, "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side0"}],
               "thread": {"standard": "whitworth", "designation": "G 1"}}),
    );
    add(
        &mut doc,
        json!({"type": "joint_origin", "geometry": "xy",
               "mount": {"name": "end_a", "kind": "shaft", "diameter": "Thread_D"}}),
    );
    let rows: Vec<Value> = [("3/4", 26.441), ("1", 33.249), ("1 1/4", 41.91)]
        .iter()
        .map(|(size, d)| {
            json!({"name": size, "values": {"Size": format!("'{size}'"),
                                            "Thread_D": format!("{d} mm")}})
        })
        .collect();
    table(&mut doc, &["Size"], &["Thread_D"], &rows);
    doc.to_json()
}

/// A pin of 8 or 10 mm.
fn pin() -> String {
    let mut doc = Document::new(kernel());
    parameters(&mut doc, &[("Size", "'8'"), ("D", "8 mm")]);
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-3, -3], "length": "D", "width": "D",
               "height": 30, "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "joint_origin", "geometry": "xy",
               "mount": {"name": "outside", "kind": "shaft", "diameter": "D"}}),
    );
    let rows: Vec<Value> = [6, 8, 10]
        .iter()
        .map(|d| {
            json!({"name": d.to_string(),
                   "values": {"Size": format!("'{d}'"), "D": format!("{d} mm")}})
        })
        .collect();
    table(&mut doc, &["Size"], &["D"], &rows);
    doc.to_json()
}

/// A part with a threaded end that says all of itself: a plug (`outside`,
/// its frame at its free end, its shoulder at its z = 0) or a socket (its
/// frame at its floor, its rim at its z = 0), in the sizes 1 and 1 1/4 with
/// the gaps 2 and 3 mm and the lengths 10 and 12 mm.
fn threaded(outside: bool) -> String {
    let mut doc = Document::new(kernel());
    parameters(
        &mut doc,
        &[
            ("Size", "'1'"),
            ("Thread", "'G 1'"),
            ("L", "10 mm"),
            ("Gap", "2 mm"),
        ],
    );
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40, "width": 40,
               "height": 8, "operation": "new_body"}),
    );
    let (kind, thread) = if outside {
        (
            "shaft",
            json!({"side": "outside", "designation": "Thread", "length": "L",
                   "shoulder": "-L", "gap": "Gap"}),
        )
    } else {
        (
            "hole",
            json!({"side": "inside", "designation": "Thread", "length": "L", "rim": "L",
                   "gap": "Gap"}),
        )
    };
    add(
        &mut doc,
        json!({"type": "joint_origin", "geometry": "xy", "offset": "-L", "flip": outside,
               "mount": {"name": "end_a", "kind": kind, "thread": thread}}),
    );
    let rows: Vec<Value> = [("1", 10, 2), ("1 1/4", 12, 3)]
        .iter()
        .map(|(size, l, gap)| {
            json!({"name": size, "values": {"Size": format!("'{size}'"),
                "Thread": format!("'G {size}'"), "L": format!("{l} mm"),
                "Gap": format!("{gap} mm")}})
        })
        .collect();
    table(&mut doc, &["Size"], &["Thread", "L", "Gap"], &rows);
    doc.to_json()
}

/// The library in memory.
struct Parts(BTreeMap<String, String>);

impl LinkResolver for Parts {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let text = self
            .0
            .get(&request.component)
            .cloned()
            .ok_or_else(|| format!("the library has no {}", request.component))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-parts".to_owned(),
            url: "https://example.org/parts.git".to_owned(),
            library_name: "Test parts".to_owned(),
            component: request.component.clone(),
            authors: vec!["Part makers".to_owned()],
            path: format!("parts/{}.mitcad", request.component),
            name: request.component.clone(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A hole of a block, on its middle: its diameter, how deep under the
/// block's top it starts and ends, and its thread.
pub(crate) struct Hole(pub f64, pub f64, pub f64, pub Option<&'static str>);

/// A component's round walls, each as a placement picks it.
pub(crate) struct Walls {
    pub occurrence: OccurrenceUid,
    pub features: Vec<String>,
    pub picks: Vec<Value>,
}

pub(crate) struct Shop {
    pub doc: Document<MockKernel>,
}

pub(crate) fn shop() -> Shop {
    shop_with(Vec::new())
}

/// A shop whose library has the designs `more` too, each by its name.
pub(crate) fn shop_with(more: Vec<(&str, String)>) -> Shop {
    let mut designs = BTreeMap::from([
        ("screw".to_owned(), screw(false)),
        ("joined_screw".to_owned(), screw(true)),
        ("nipple".to_owned(), nipple()),
        ("pin".to_owned(), pin()),
        ("plug".to_owned(), threaded(true)),
        ("socket".to_owned(), threaded(false)),
    ]);
    designs.extend(
        more.into_iter()
            .map(|(name, design)| (name.to_owned(), design)),
    );
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(Arc::new(Parts(designs))));
    let mut shop = Shop { doc };
    shop.planes();
    shop
}

impl Shop {
    /// An empty document whose next feature is `F3`.
    pub fn bare() -> Self {
        let mut shop = Self {
            doc: Document::new(kernel()),
        };
        shop.planes();
        shop
    }

    fn planes(&mut self) {
        for distance in [500, 600] {
            add(
                &mut self.doc,
                json!({"type": "construction_plane",
                       "definition": {"type": "offset", "plane": "xy", "distance": distance}}),
            );
        }
    }

    /// Tells the kernel a round wall, by its face's name.
    pub fn tell(&self, face: &str, wall: Cylinder) {
        let kernel = self.doc.kernel();
        kernel.surfaces.borrow_mut().insert(
            face.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: wall.axis.origin,
                axis: wall.axis.direction,
                radius: wall.radius,
            },
        );
        kernel
            .face_cylinders
            .borrow_mut()
            .insert(face.to_owned(), wall);
    }

    /// The wall of a hole of a block `height` high, in its coordinates.
    pub fn wall(height: f64, hole: &Hole) -> Cylinder {
        round(hole.0, height - hole.1, height - hole.2, true)
    }

    /// A component of its own, 40 x 40 and `height` high with its top at the
    /// height `top`, and its holes.
    pub fn block(&mut self, name: &str, top: f64, height: f64, holes: &[Hole]) -> Walls {
        let (_, occurrence) = self
            .doc
            .create_component(
                Some(name),
                Transform::translation([0.0, 0.0, top - height]),
                true,
            )
            .unwrap();
        let block = add(
            &mut self.doc,
            json!({"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40,
                   "width": 40, "height": height, "operation": "new_body"}),
        );
        let body = format!("{block}.b0");
        let mut walls = Walls {
            occurrence,
            features: Vec::new(),
            picks: Vec::new(),
        };
        for hole in holes {
            let mut def = json!({"type": "hole", "diameter": hole.0,
                "extent": {"type": "through_all"},
                "placement": {"type": "face", "body": body, "face": format!("{block}:top"),
                              "points": [[0, 0, height]]}});
            if let Some(thread) = hole.3 {
                def["thread"] = if thread.starts_with('G') {
                    json!({"standard": "whitworth", "designation": thread})
                } else {
                    json!({"designation": thread})
                };
            }
            let feature = add(&mut self.doc, def);
            let face = format!("{feature}:hole0.wall");
            self.tell(&face, Self::wall(height, hole));
            walls.features.push(feature);
            walls
                .picks
                .push(json!({"occurrence": occurrence.to_string(),
                             "geometry": {"body": body, "face": face}, "toward": [0, 0, 1]}));
        }
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        walls
    }

    /// A round bar of its own component standing up to the height `length`,
    /// with a thread over it when given.
    pub fn stub(&mut self, diameter: f64, length: f64, thread: Option<&str>) -> Walls {
        let (_, occurrence) = self
            .doc
            .create_component(Some("Stub"), Transform::IDENTITY, true)
            .unwrap();
        let bar = add(
            &mut self.doc,
            json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": diameter,
                   "height": length, "operation": "new_body"}),
        );
        let (body, face) = (format!("{bar}.b0"), format!("{bar}:side0"));
        self.tell(&face, round(diameter, length, 0.0, false));
        if let Some(thread) = thread {
            add(
                &mut self.doc,
                json!({"type": "thread", "faces": [{"body": body, "face": face}],
                       "thread": {"standard": "whitworth", "designation": thread}}),
            );
        }
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        Walls {
            occurrence,
            features: vec![bar],
            picks: vec![json!({"occurrence": occurrence.to_string(),
                               "geometry": {"body": body, "face": face}, "toward": [0, 0, 1]})],
        }
    }

    fn fields(component: &str, config: &str, at: &Value, size: Option<&str>) -> Value {
        let mut mount = json!({"at": at});
        if let Some(size) = size {
            mount["size"] = json!(size);
        }
        json!({"library": {"id": "test-parts", "url": "https://example.org/parts.git", "rev": V1,
                           "component": component, "config": config}, "mount": mount})
    }

    /// A preview or an insert (`cmd` or `query` in `what`) of a component of
    /// the library, with a placement as it is given; without a table its
    /// `config` is empty.
    pub fn asked(component: &str, config: &str, mount: &Value, what: (&str, &str)) -> Value {
        let mut fields = Self::fields(component, config, &Value::Null, None);
        fields["mount"] = mount.clone();
        if config.is_empty() {
            fields["library"].as_object_mut().unwrap().remove("config");
        }
        fields[what.0] = json!(what.1);
        fields
    }

    /// A placement's preview.
    pub fn preview(&self, component: &str, config: &str, at: &Value, size: Option<&str>) -> Value {
        let mut fields = Self::fields(component, config, at, size);
        fields["query"] = json!("mount_preview");
        query(&self.doc, fields)
    }

    /// The component placed, or why not.
    pub fn place(
        &mut self,
        component: &str,
        config: &str,
        at: &Value,
        size: Option<&str>,
    ) -> Result<Value, String> {
        let mut fields = Self::fields(component, config, at, size);
        fields["cmd"] = json!("insert_component");
        self.doc
            .command(&fields.to_string())
            .map(|answer| serde_json::from_str(&answer).unwrap())
            .map_err(|e| e.to_string())
    }
}
