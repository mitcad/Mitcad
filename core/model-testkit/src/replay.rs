// SPDX-License-Identifier: MIT
//! The mock kernel as the design import's tests use it
//! ([`MockKernel::replays`], mitcad#6630).
//!
//! The import tells the definitions it tries apart by what they measure, so
//! this kernel measures: a solid's "volume" and "area" come from its
//! history and face names with feature numbers left out, so the same
//! operations give the same values in another document, and a body read
//! back from B-rep data keeps the values of the one written. Its other
//! settings (the fields of [`MockKernel`] after `replays`) make
//! extrusions and roundings deviate, take long or fail. Settings of the
//! mock kernel and not a kernel of the tests' own: the import, the model
//! and its api are generic over the kernel, so a second kernel type
//! compiles them once more.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mitcad_model_base::datum::SurfacePoint;
use mitcad_model_base::ids::FeatureUid;
use mitcad_model_base::kernel::{
    BooleanOutput, EdgeMiddle, ExtrudeFeatureSpec, FaceInfo, FacePoints, FilletSet, HoleEnd,
    HoleSpec, KernelError, MassProperties, NewFace, RevolveSpec, SideEnd,
};
use mitcad_model_base::topo::{EdgeName, FaceName};

use crate::{MockKernel, MockShape};

/// The operations a mock kernel that [replays](MockKernel::replays) has,
/// besides those every kernel has.
pub(crate) const OPERATIONS: &[&str] = &[
    "body_kind",
    "boundary_distances",
    "bounding_box",
    "brep_data",
    "chamfer",
    "clean_sliver_faces",
    "coil",
    "compound",
    "count_faces",
    "draft",
    "edge_geometry",
    "edge_middles",
    "extrude_feature",
    "extrude_sheet",
    "face_cylinder",
    "face_geometry",
    "face_plane",
    "face_point_normal",
    "face_points",
    "faces",
    "font_glyphs",
    "fork",
    "hole_tool",
    "import_brep",
    "loft",
    "mass_properties",
    "modeled_thread",
    "move_faces",
    "offset_faces",
    "offset_faces_carrying_tangent",
    "open_faces",
    "points_inside",
    "primitive",
    "replace_faces",
    "revolve",
    "shell",
    "split_faces",
    "surface_sweep",
    "sweep",
    "transform_shape",
    "unite",
];

/// The volume (mm³) and area (mm²) of every solid with
/// [`MockKernel::bores`] before its holes: a 40 x 20 x 10 mm block's.
pub const BORES_BLOCK: (f64, f64) = (8000.0, 2800.0);

/// Extrusions of `regions` (along the sketch's normal only, with `along`)
/// take `seconds`, checking for a request to stop as [`slow_call`]
/// ([`MockKernel::slow`]).
#[derive(Clone, Copy)]
pub struct SlowExtrusions {
    pub regions: &'static [&'static str],
    pub along: bool,
    /// Against the sketch's normal only (mitcad#95).
    pub against: bool,
    pub seconds: f64,
    /// Not checking for a request to stop: a kernel call that runs on past
    /// the end of its time (mitcad#434).
    pub deaf: bool,
}

/// The fillets a kernel and its forks were asked for, in the order they
/// began ([`MockKernel::fillets`], mitcad#6804).
#[derive(Default)]
pub struct FilletLog {
    /// Each one's edges, as [`FilletLog::key`] writes them.
    pub began: Mutex<Vec<String>>,
    /// A fillet of the first edges goes on until one of the second has
    /// begun, for ten seconds at most.
    pub waits: Option<(String, String)>,
    /// Whether the second had begun when the wait ended.
    pub met: AtomicBool,
}

impl FilletLog {
    /// A fillet's edges by their names, in the order of their names.
    pub fn key(edges: &[EdgeName]) -> String {
        let mut names: Vec<String> = edges.iter().map(EdgeName::to_string).collect();
        names.sort();
        names.join(", ")
    }

    pub fn began(&self) -> Vec<String> {
        self.began.lock().unwrap().clone()
    }

    pub(crate) fn begin(&self, sets: &[FilletSet<'_>]) {
        let edges: Vec<EdgeName> = sets.iter().flat_map(|s| s.edges.iter().cloned()).collect();
        let key = Self::key(&edges);
        self.began.lock().unwrap().push(key.clone());
        let Some((_, other)) = self.waits.as_ref().filter(|(first, _)| *first == key) else {
            return;
        };
        let since = Instant::now();
        while since.elapsed().as_secs_f64() < 10.0 {
            if self.began().contains(other) {
                self.met.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// What [`MockKernel::on_call`] runs in a call.
pub type CallHook = Box<dyn FnMut(&MockKernel) + Send>;

/// A kernel call that takes up to 30 s, checking for a request to stop as
/// the geometry kernel's long operations do (`interruptible`).
pub fn slow_call(mock: &MockKernel) {
    slow_call_for(mock, 30.0);
}

/// Whether the evaluation a call runs in was asked to stop.
fn cancelled(mock: &MockKernel) -> bool {
    mock.interrupt
        .borrow()
        .as_ref()
        .is_some_and(|m| m.is_cancelled())
}

/// A kernel call that takes up to `seconds`, as [`slow_call`]: whether it
/// was cancelled.
pub fn slow_call_for(mock: &MockKernel, seconds: f64) -> bool {
    mock.stop_on_cancel.set(true);
    let begun = Instant::now();
    while begun.elapsed().as_secs_f64() < seconds {
        if cancelled(mock) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// A kernel call that works on the processor for up to `seconds` (its
/// thread's own time, as a long offset does; [`slow_call_for`] waits
/// instead), stopping early on a cancel as the kernel's long operations
/// do: whether it was cancelled.
pub fn busy_call_for(mock: &MockKernel, seconds: f64) -> bool {
    mock.stop_on_cancel.set(true);
    let begun = Instant::now();
    let mut spin = 0u64;
    while begun.elapsed().as_secs_f64() < seconds {
        if cancelled(mock) {
            return true;
        }
        for i in 0..100_000u64 {
            spin = std::hint::black_box(spin.wrapping_mul(31).wrapping_add(i));
        }
    }
    false
}

/// Feature numbers left out: `F12` becomes `F`.
pub fn without_uids(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == 'F' {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
        }
    }
    out
}

/// A number from 100 to 10100 for a text, another for each `salt`.
pub fn hash(text: &str, salt: u64) -> f64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (text, salt).hash(&mut h);
    100.0 + (h.finish() % 100_000) as f64 / 10.0
}

/// The replaying kernel's point inside a face (the same in every document).
pub fn face_point(face: &FaceName) -> [f64; 3] {
    let name = without_uids(&face.to_string());
    [hash(&name, 3), hash(&name, 4), hash(&name, 5)]
}

/// The replaying kernel's middle of the edge between two faces (mm).
pub fn edge_point(a: &FaceName, b: &FaceName) -> [f64; 3] {
    let (p, q) = (face_point(a), face_point(b));
    [
        0.5 * (p[0] + q[0]),
        0.5 * (p[1] + q[1]),
        0.5 * (p[2] + q[2]),
    ]
}

/// The distance between two points.
fn distance(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// A fingerprint without the marks that only scale or shift its volume.
fn unmarked(fingerprint: &str) -> String {
    fingerprint.replace(['~', '≈', '∆'], "")
}

/// A shape's operations and faces with feature numbers left out, or those
/// of the shape its B-rep data was written from
/// ([`MockKernel::fingerprints`]).
fn fingerprint(kernel: &MockKernel, shape: &MockShape) -> String {
    if let Some(inner) = shape.history.strip_prefix("import(")
        && let Some((_, rest)) = inner.split_once(',')
    {
        let original = &rest[..rest.len() - 1];
        if let Some(f) = kernel.fingerprints.borrow().get(original) {
            return f.clone();
        }
    }
    let mut faces: Vec<String> = shape
        .faces
        .iter()
        .map(|f| without_uids(&f.to_string()))
        .collect();
    faces.sort();
    format!("{}|{}", without_uids(&shape.history), faces.join(","))
}

/// The volume of a solid of the fingerprint `f`: the last `[=v]` in it
/// ([`MockKernel::fillet_takes`]), else its hash; `~` scales it by 1.0003,
/// `≈` adds [`MockKernel::fillet_noise`].
fn volume_of(kernel: &MockKernel, f: &str) -> f64 {
    if kernel.prism_volumes {
        return f
            .split("[prism ")
            .skip(1)
            .filter_map(|m| m.split(']').next()?.parse::<f64>().ok())
            .sum();
    }
    let scale = if f.contains('~') { 1.0003 } else { 1.0 };
    let noise = if f.contains('≈') {
        kernel.fillet_noise
    } else {
        0.0
    };
    let given = f.rfind("[=").and_then(|at| {
        let rest = &f[at + 2..];
        rest[..rest.find(']')?].parse::<f64>().ok()
    });
    let off = if f.contains('∆') {
        kernel.fillet_off
    } else {
        0.0
    };
    given.unwrap_or_else(|| hash(&unmarked(f), 1)) * scale + noise + off
}

impl MockKernel {
    /// Runs [`MockKernel::on_call`]'s hook when it is for `call`.
    pub(crate) fn hook(&self, call: &str) {
        if let Some((name, hook)) = self.on_call.borrow_mut().as_mut()
            && *name == call
        {
            hook(self);
        }
    }

    /// Before an extrusion: fails it out of memory
    /// ([`MockKernel::extrusions_out_of_memory`]) or takes its time
    /// ([`MockKernel::slow`]).
    pub(crate) fn delay_extrusion(
        &self,
        spec: &ExtrudeFeatureSpec<'_, MockShape>,
    ) -> Result<(), KernelError> {
        let failing = self.extrusions_out_of_memory.get();
        if failing > 0 {
            self.extrusions_out_of_memory.set(failing - 1);
            return Err(KernelError::failed(format!(
                "extrude: {}",
                KernelError::OUT_OF_MEMORY
            )));
        }
        let Some(slow) = self.slow else {
            return Ok(());
        };
        let keys: BTreeSet<String> = spec.regions.iter().map(|r| r.key.to_string()).collect();
        if keys != slow.regions.iter().map(|r| r.to_string()).collect()
            || (slow.along && spec.direction[2] <= 0.0)
            || (slow.against && spec.direction[2] >= 0.0)
        {
            return Ok(());
        }
        self.slow_calls.set(self.slow_calls.get() + 1);
        self.began.fetch_add(1, Ordering::SeqCst);
        if slow.deaf {
            std::thread::sleep(Duration::from_secs_f64(slow.seconds));
        } else if slow_call_for(self, slow.seconds) {
            self.stopped.fetch_add(1, Ordering::SeqCst);
        } else if self.slow_fails {
            return Err(KernelError::failed(
                "extrude: the profile's faces could not be built",
            ));
        }
        Ok(())
    }

    /// An extrusion's result with the marks of [`MockKernel::skew`],
    /// [`MockKernel::directed`] and [`MockKernel::prism_volumes`] in its
    /// history.
    pub(crate) fn marked_extrusion(
        &self,
        spec: &ExtrudeFeatureSpec<'_, MockShape>,
        mut shape: MockShape,
    ) -> MockShape {
        if self.skew {
            shape.history.push('~');
        }
        if self.directed && spec.direction[2] < 0.0 {
            shape.history.push_str("(flipped)");
        }
        if self.prism_volumes
            && let SideEnd::Distance(length) = spec.side1.end
        {
            let area: f64 = spec
                .regions
                .iter()
                .map(|r| {
                    let (low, high) = r.bounds();
                    (high[0] - low[0]) * (high[1] - low[1])
                })
                .sum();
            let mark = format!("[prism {}]", (area * length).round());
            shape.history.push_str(&mark);
        }
        shape
    }

    /// The mark of [`MockKernel::directed`] for a revolve of part of a turn.
    pub(crate) fn turn_mark(&self, spec: &RevolveSpec<'_, MockShape>, full: bool) -> String {
        if !self.directed || full {
            return String::new();
        }
        // (`+ 0.0`: a reversed zero prints as 0.)
        let d = spec.axis.direction.map(|v| v + 0.0);
        format!("(about {} {} {})", d[0], d[1], d[2])
    }

    /// The marks of [`MockKernel::bores`]: each hole's bore (mitcad#4835).
    pub(crate) fn bore_marks(&self, spec: &HoleSpec<'_, MockShape>) -> String {
        if !self.bores {
            return String::new();
        }
        let depth = match &spec.end {
            HoleEnd::Distance(d) => *d,
            _ => 0.0,
        };
        format!("[bore {:.6} {depth:.6}]", spec.diameter).repeat(spec.positions.len())
    }

    /// A join's pieces with the marks of [`MockKernel::join_adds`] and
    /// [`MockKernel::skew_joins`] in their history (mitcad#6465).
    pub(crate) fn mark_join(&self, output: &mut BooleanOutput<MockShape>, targets: &[&MockShape]) {
        for piece in &mut output.pieces {
            if piece.sources.is_empty() {
                continue;
            }
            if let Some(adds) = self.join_adds {
                let joined: f64 = piece
                    .sources
                    .iter()
                    .map(|&i| volume_of(self, &fingerprint(self, targets[i])))
                    .sum();
                let given = format!("[={}]", joined + adds);
                piece.shape.history.push_str(&given);
            }
            if self.skew_joins {
                piece.shape.history.push('~');
            }
        }
    }

    /// A rounding of `body` with the marks of [`MockKernel::skew_fillets`],
    /// [`MockKernel::fillet_takes`] and [`MockKernel::noisy_fillets`] in
    /// its history.
    pub(crate) fn marked_fillet(&self, body: &MockShape, mut shape: MockShape) -> MockShape {
        if self.skew_fillets {
            shape.history.push('~');
        }
        if let Some(takes) = self.fillet_takes {
            // (A body that deviates already: its `∆` counts once, below.)
            let body_print = fingerprint(self, body);
            let off = if body_print.contains('∆') {
                self.fillet_off
            } else {
                0.0
            };
            let base = volume_of(self, &body_print) - off;
            shape.history.push_str(&format!("[={}]", base - takes));
            if self.fillet_off != 0.0 && !shape.history.contains('∆') {
                shape.history.push('∆');
            }
        }
        if self.noisy_fillets {
            shape.history.push('≈');
        }
        shape
    }

    /// Remembers a shape whose B-rep data is written, so that a body read
    /// back measures as it did.
    pub(crate) fn remember_written(&self, shape: &MockShape) {
        self.fingerprints
            .borrow_mut()
            .insert(shape.history.clone(), fingerprint(self, shape));
    }

    /// The measures of a replaying kernel (the module's description).
    pub(crate) fn replay_measures(&self, shape: &MockShape) -> MassProperties {
        self.hook("mass_properties");
        // A moved shape (`moved(<history>,x,y,z)`): its original's measures.
        if self.rigid
            && let Some(inner) = shape
                .history
                .strip_prefix("moved(")
                .and_then(|h| h.strip_suffix(')'))
        {
            let mut parts = inner.rsplitn(4, ',');
            let offset: Vec<f64> = parts
                .by_ref()
                .take(3)
                .filter_map(|p| p.parse().ok())
                .collect();
            if let (Some(history), [z, y, x]) = (parts.next(), offset.as_slice()) {
                let original = MockShape {
                    history: history.to_owned(),
                    ..shape.clone()
                };
                let mut m = self.replay_measures(&original);
                m.center = [m.center[0] + x, m.center[1] + y, m.center[2] + z];
                return m;
            }
        }
        if self.bores {
            // The block less each `[bore <diameter> <depth>]` (mitcad#4835).
            let (mut volume, mut area) = self.bores_block.unwrap_or(BORES_BLOCK);
            for mark in shape.history.split("[bore ").skip(1) {
                let mut numbers = mark.split([' ', ']']).filter_map(|n| n.parse::<f64>().ok());
                if let (Some(d), Some(depth)) = (numbers.next(), numbers.next()) {
                    volume -= std::f64::consts::PI / 4.0 * d * d * depth;
                    area += std::f64::consts::PI * d * depth;
                }
            }
            return MassProperties {
                volume,
                area,
                center: [0.0; 3],
            };
        }
        let f = fingerprint(self, shape);
        if self.alike && !f.contains("moved(") {
            // (Less than a prism of either rectangle adds.)
            return MassProperties {
                volume: 1000.0,
                area: 1000.0,
                center: [0.0; 3],
            };
        }
        MassProperties {
            volume: volume_of(self, &f),
            area: hash(&unmarked(&f), 2),
            center: [0.0; 3],
        }
    }

    /// The change from `before` to `after` as the bodies' volumes.
    pub(crate) fn replay_change(&self, before: &[&MockShape], after: &[&MockShape]) -> f64 {
        let total = |shapes: &[&MockShape]| -> f64 {
            shapes
                .iter()
                .map(|s| volume_of(self, &fingerprint(self, s)))
                .sum()
        };
        total(after) - total(before)
    }

    /// A point per edge between its faces' points ([`edge_point`]), 1 mm
    /// long.
    pub(crate) fn replay_edge_middles(shape: &MockShape) -> Vec<EdgeMiddle> {
        shape
            .edges
            .iter()
            .map(|(a, b)| EdgeMiddle {
                name: EdgeName::new(a.clone(), b.clone()).to_string(),
                point: edge_point(a, b),
                tangent: [1.0, 0.0, 0.0],
                length: 1.0,
            })
            .collect()
    }

    /// The faces, the mock's cylinders as such, 1 mm² each.
    pub(crate) fn replay_faces(&self, shape: &MockShape) -> Vec<FaceInfo> {
        shape
            .faces
            .iter()
            .map(|f| FaceInfo {
                names: vec![f.to_string()],
                surface: if self.cylinder_of(shape, f).is_ok() {
                    "cylinder"
                } else {
                    "plane"
                }
                .to_owned(),
                area: 1.0,
            })
            .collect()
    }

    /// A face's own point ([`face_point`]), whatever point it is asked
    /// near to, and its normal along x ([`MockKernel::facing_back`]).
    pub(crate) fn replay_face_normal(&self, face: &FaceName) -> SurfacePoint {
        let name = face.to_string();
        let back = self
            .facing_back
            .iter()
            .any(|p| name.starts_with(p.as_str()));
        SurfacePoint {
            point: face_point(face),
            normal: [if back { -1.0 } else { 1.0 }, 0.0, 0.0],
        }
    }

    /// Each face's own point ([`face_point`]).
    pub(crate) fn replay_face_points(shape: &MockShape) -> Vec<FacePoints> {
        shape
            .faces
            .iter()
            .map(|f| FacePoints {
                name: f.to_string(),
                points: vec![face_point(f)],
            })
            .collect()
    }

    /// 0 for a face's own point ([`face_point`]) and, with
    /// [`MockKernel::edges_bound`], for an edge's middle ([`edge_point`]),
    /// else 1 mm.
    pub(crate) fn replay_distances(&self, shape: &MockShape, points: &[[f64; 3]]) -> Vec<f64> {
        points
            .iter()
            .map(|p| {
                let on_edge = self.edges_bound
                    && shape
                        .edges
                        .iter()
                        .any(|(a, b)| distance(&edge_point(a, b), p) < 1e-6);
                if on_edge || shape.faces.iter().any(|f| face_point(f) == *p) {
                    0.0
                } else {
                    1.0
                }
            })
            .collect()
    }

    /// The faces of `after` that no shape of `before` has, by their names
    /// without feature numbers.
    pub(crate) fn replay_new_faces(before: &[&MockShape], after: &MockShape) -> Vec<NewFace> {
        let had: BTreeSet<String> = before
            .iter()
            .flat_map(|s| s.faces.iter().map(|f| without_uids(&f.to_string())))
            .collect();
        after
            .faces
            .iter()
            .filter(|f| !had.contains(&without_uids(&f.to_string())))
            .map(|f| NewFace {
                area: 1.0,
                points: vec![face_point(f)],
            })
            .collect()
    }

    /// Replace face (P5): the faces go, a `replace(<first>)` face comes;
    /// `how` is what the history calls it.
    pub(crate) fn replay_replaced(
        how: &str,
        feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        tangent_chain: bool,
    ) -> MockShape {
        let names: Vec<String> = faces.iter().map(|f| without_uids(&f.to_string())).collect();
        let mut shape = body.clone();
        shape.history = format!(
            "{how}({},{}{})",
            body.history,
            names.join(";"),
            if tangent_chain { ",chain" } else { "" }
        );
        shape.faces.retain(|f| !faces.contains(f));
        shape
            .edges
            .retain(|(a, b)| !faces.contains(a) && !faces.contains(b));
        shape
            .faces
            .push(format!("{feature}:replace({})", faces[0]).parse().unwrap());
        shape
    }
}
