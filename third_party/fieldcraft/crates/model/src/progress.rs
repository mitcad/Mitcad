//! Progress of a long-running command (a solve, a mesher), reported from deep inside it.
//!
//! A host that runs a command in the background (the desktop's jobs, the control channel)
//! makes a [`Progress`], installs it on the worker thread with [`scoped`] and reads
//! [`Progress::snapshot`] from another thread while the command runs. The command's layers
//! report where they are without taking a parameter for it: the engine names the step
//! ([`step`]), solvers and meshers their stage and counts ([`stage`], [`count`]). With no
//! [`Progress`] installed (scripts, tests, the CLI) every report is a no-op.
//!
//! The reporter is per thread: work handed to a thread pool installs the caller's
//! ([`current`]) inside it if it reports from there. Reporting never changes a result.
//!
//! The same [`Progress`] carries the host's request to stop ([`Progress::cancel`]): the long
//! loops of the solvers and meshers ask [`check`] at their natural points (an increment, a time
//! step, a refinement round, a supernode) and return [`crate::Error::Cancelled`] once it is
//! set. Cancellation is cooperative: the work stops at the next such point, and the caller
//! discards what it was building, so a cancelled command changes nothing.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// Where a command is.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    /// The step being solved: its name, index from 1 and the number of steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<StepAt>,
    /// What it is doing now ("Delaunay", "Increment", "Improvement pass").
    pub stage: String,
    /// How far into the stage (increments, passes, time steps, tetrahedra made).
    pub done: f64,
    /// Where the stage ends, when that is known (`done / total` is then a fraction).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    /// What `done` counts ("increments", "tets", "s").
    #[serde(skip_serializing_if = "str::is_empty")]
    pub unit: &'static str,
}

/// A step of a multi-step solve.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepAt {
    pub name: String,
    pub index: usize,
    pub count: usize,
}

/// Platform-neutral metadata observed while preparing a solver backend. None means that
/// setup has not observed the value; the report never opens a device to fill missing data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BackendDiagnostic {
    pub phase: String,
    pub backend: Option<String>,
    pub adapter: Option<String>,
    pub driver: Option<String>,
    pub driver_info: Option<String>,
    pub adapter_limits: Option<BackendLimits>,
    pub device_limits: Option<BackendLimits>,
    pub devices_opened: Option<u64>,
    pub instances_opened: Option<u64>,
    pub counter_scope: String,
}

/// The limits relevant to compute-buffer and device-allocation failures.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BackendLimits {
    pub max_storage_buffers_per_shader_stage: u32,
    pub max_buffer_size: u64,
    pub max_storage_buffer_binding_size: u64,
}

impl State {
    /// The bounded part done, 0 to 1, when the stage has a known end.
    pub fn fraction(&self) -> Option<f64> {
        let total = self.total.filter(|t| *t > 0.0 && t.is_finite())?;
        Some((self.done / total).clamp(0.0, 1.0))
    }

    /// One line: `Step 1/2 Load · Increment 3 of 10`.
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        if let Some(s) = &self.step {
            parts.push(format!("Step {}/{} {}", s.index, s.count, s.name));
        }
        if !self.stage.is_empty() {
            let count = match self.total {
                Some(t) => format!(" {} of {}", number(self.done), number(t)),
                None if self.done > 0.0 => format!(" {}", number(self.done)),
                None => String::new(),
            };
            let unit = if self.unit.is_empty() || count.is_empty() { String::new() } else { format!(" {}", self.unit) };
            parts.push(format!("{}{count}{unit}", self.stage));
        }
        parts.join(" · ")
    }
}

/// A count as text: whole numbers without a fraction, others to 3 significant digits.
fn number(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x:.3}") }
}

/// Most points one live series keeps: when full, every second point is dropped and the stride doubles.
pub const MAX_LIVE_POINTS: usize = 2048;
/// Most live warnings kept (the first ones: the earliest says most).
pub const MAX_LIVE_WARNINGS: usize = 100;
/// Most live series and facts a run keeps; a run past it drops the later ones.
pub const MAX_LIVE_ITEMS: usize = 64;

/// The wire format of [`Live`]: a host reading another one's live record (a remote solve) refuses another format.
pub const LIVE_FORMAT: u32 = 3;

/// What a run shows while it goes: bounded series, single numbers, warnings, the stop reason and a field preview.
/// Reporting it never changes a result, and what it keeps depends only on what was reported, never on timing. It is
/// also the record a host sends and reads ([`Live::from_wire`]): numbers are finite, so it survives JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Live {
    /// [`LIVE_FORMAT`].
    pub format: u32,
    pub time: f64,
    pub end_time: f64,
    pub steps: u64,
    pub total_steps: u64,
    /// Cells advanced per step (the host turns steps per second into cell-steps per second and ns per cell-step).
    pub cells: u64,
    /// `cpu` or `gpu: <adapter>`.
    pub device: String,
    pub series: Vec<Series>,
    /// Single numbers that hold for the run (line bound, sweeps per solve, viscous number), in the order reported.
    pub facts: Vec<Fact>,
    pub warnings: Vec<Warning>,
    pub stop: Option<Stop>,
    /// The last field preview; serialized without its values (see [`Preview`]).
    pub preview: Option<Preview>,
    /// The unit normal of a two-dimensional run's slab (SI, dimensionless), for a host that frames the view on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f64; 3]>,
    /// The sorted labels of the preview's cells next to a wall: the host leaves them out of the automatic colour range.
    /// Set once by [`live_preview_walls`].
    #[serde(with = "shared_labels")]
    pub wall_cells: Arc<Vec<u32>>,
}

impl Default for Live {
    fn default() -> Live {
        Live {
            format: LIVE_FORMAT,
            time: 0.0,
            end_time: 0.0,
            steps: 0,
            total_steps: 0,
            cells: 0,
            device: String::new(),
            series: Vec::new(),
            facts: Vec::new(),
            warnings: Vec::new(),
            stop: None,
            preview: None,
            normal: None,
            wall_cells: Arc::default(),
        }
    }
}

impl Live {
    /// A live record read from its JSON wire form; another format is refused (the preview's arrays and the series'
    /// thinning position are not part of the wire form).
    pub fn from_wire(json: &str) -> crate::Result<Live> {
        let live: Live = serde_json::from_str(json).map_err(|e| crate::Error::Invalid(format!("a live record: {e}")))?;
        if live.format != LIVE_FORMAT {
            return Err(crate::Error::Invalid(format!("a live record of format {}, this version reads {LIVE_FORMAT}", live.format)));
        }
        Ok(live)
    }
}

/// A shared label list on the wire: a plain array.
mod shared_labels {
    use std::sync::Arc;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(labels: &Arc<Vec<u32>>, s: S) -> Result<S::Ok, S::Error> {
        labels.as_slice().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u32>>, D::Error> {
        Vec::deserialize(d).map(Arc::new)
    }
}

/// A value over time, thinned deterministically: it keeps the points whose index is a multiple of `stride`, and
/// when it holds [`MAX_LIVE_POINTS`] it drops every second point and doubles the stride.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub id: String,
    pub label: String,
    /// The name of a `units::Quantity` (SI values), for the host's unit conversion; none: dimensionless.
    pub quantity: Option<String>,
    /// The value the run's bound on this series is (SI, as the values): the host shows it beside the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    pub stride: u32,
    /// `[time, value]`.
    pub points: Vec<[f64; 2]>,
    /// Points offered so far.
    #[serde(skip)]
    seen: u64,
}

impl Series {
    pub fn new(id: &str, label: &str, quantity: Option<&str>) -> Series {
        Series { id: id.into(), label: label.into(), quantity: quantity.map(String::from), limit: None, stride: 1, points: Vec::new(), seen: 0 }
    }

    /// Offers the next point `(t, v)`.
    pub fn push(&mut self, t: f64, v: f64) {
        let index = self.seen;
        self.seen = self.seen.saturating_add(1);
        if !index.is_multiple_of(u64::from(self.stride)) {
            return;
        }
        if self.points.len() >= MAX_LIVE_POINTS {
            let mut k = 0usize;
            self.points.retain(|_| {
                k += 1;
                !k.is_multiple_of(2)
            });
            self.stride = self.stride.saturating_mul(2);
            if !index.is_multiple_of(u64::from(self.stride)) {
                return;
            }
        }
        self.points.push([t, v]);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub id: String,
    pub label: String,
    pub value: f64,
    pub quantity: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub time: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub reason: String,
    pub time: f64,
    pub detail: Option<String>,
}

/// A field the run shows as it goes: one value per model element (`labels`), written at `revision` (1, 2, …).
/// Serialized without the arrays (the host reads them with [`Progress::live`] when the revision changed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub field: String,
    pub time: f64,
    pub revision: u64,
    #[serde(skip)]
    pub labels: Arc<Vec<u32>>,
    #[serde(skip)]
    pub values: Arc<Vec<f32>>,
}

/// A command's progress, shared between the thread that runs it and those that show it.
#[derive(Debug, Default)]
pub struct Progress {
    state: Mutex<State>,
    live: Mutex<Live>,
    cancelled: AtomicBool,
    backend: Mutex<Option<BackendDiagnostic>>,
    observations: AtomicU64,
}

impl Progress {
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress::default())
    }

    /// The state now (the default if a reporter panicked while holding it).
    pub fn snapshot(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// What the run shows now (a copy; the default if a reporter panicked while holding it).
    pub fn live(&self) -> Live {
        self.with_live(Live::clone)
    }

    /// `f` on what the run shows now, without a copy (the default if a reporter panicked while holding it). `f` runs
    /// under the reporters' lock: keep it short and never report from it.
    pub fn with_live<R>(&self, f: impl FnOnce(&Live) -> R) -> R {
        match self.live.lock() {
            Ok(live) => f(&live),
            Err(_) => f(&Live::default()),
        }
    }

    /// Reports observed, even when two reports have identical final values.
    pub fn observations(&self) -> u64 {
        self.observations.load(Ordering::Relaxed)
    }

    /// A new command keeps the host's cancellation token but no previous progress/device.
    pub fn begin_command(&self) {
        self.update(|s| *s = State::default());
        if let Ok(mut l) = self.live.lock() {
            *l = Live::default();
        }
        self.set_backend_diagnostic(None);
    }

    /// This reporter's backend context, independent of every other command's reporter.
    pub fn backend_diagnostic(&self) -> Option<BackendDiagnostic> {
        self.backend.lock().ok().and_then(|v| v.clone())
    }

    /// Replace setup metadata, or clear it at the beginning of another solve. This does not
    /// reset cancellation or progress and never runs in an iteration/cell loop.
    pub fn set_backend_diagnostic(&self, value: Option<BackendDiagnostic>) {
        if let Ok(mut context) = self.backend.lock() {
            *context = value;
        }
    }

    /// Ask the command to stop at its next check ([`check`]); from any thread.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// Whether [`Progress::cancel`] was called.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// `Err(Cancelled)` once cancelled: for work on a thread that does not report (a thread
    /// pool's), which holds the caller's [`Progress`] from [`current`].
    pub fn check(&self) -> crate::Result<()> {
        if self.is_cancelled() { Err(crate::Error::Cancelled) } else { Ok(()) }
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        if let Ok(mut s) = self.state.lock() {
            f(&mut s);
            self.observations.fetch_add(1, Ordering::Relaxed);
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Progress>>> = const { RefCell::new(None) };
}

/// Run `f` with `progress` as this thread's reporter (none: reports are dropped); the previous
/// one comes back after, even if `f` panics.
pub fn scoped<R>(progress: Option<Arc<Progress>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<Progress>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            CURRENT.with(|c| *c.borrow_mut() = previous);
        }
    }
    let previous = CURRENT.with(|c| c.replace(progress));
    let _restore = Restore(previous);
    f()
}

/// This thread's reporter, to install on another thread that reports for it.
pub fn current() -> Option<Arc<Progress>> {
    CURRENT.with(|c| c.borrow().clone())
}

fn with(f: impl FnOnce(&Progress)) {
    if let Some(p) = current() {
        f(&p);
    }
}

/// Record backend setup on this command's reporter, including on a cached-device reuse.
pub fn backend_diagnostic(context: BackendDiagnostic) {
    with(|p| p.set_backend_diagnostic(Some(context)));
}

/// Step `index` (from 1) of `count`, named `name`, starts.
pub fn step(name: &str, index: usize, count: usize) {
    with(|p| {
        p.set_backend_diagnostic(None);
        p.update(|s| {
            *s = State { step: Some(StepAt { name: name.to_string(), index, count }), ..State::default() };
        })
    });
}

/// A stage starts: its count is reset, its end and unit are `total` and `unit`.
pub fn stage(name: &str, total: Option<f64>, unit: &'static str) {
    with(|p| {
        p.update(|s| {
            s.stage.clear();
            s.stage.push_str(name);
            (s.done, s.total, s.unit) = (0.0, total, unit);
        })
    });
}

/// The current stage has `done` of its work done.
pub fn count(done: f64) {
    with(|p| p.update(|s| s.done = done));
}

/// Changes this thread's live report with `f`; a no-op with no reporter.
pub fn live_set(f: impl FnOnce(&mut Live)) {
    with(|p| {
        if let Ok(mut l) = p.live.lock() {
            f(&mut l);
        }
    });
}

/// Offers point `(t, v)` to series `id` (made with `label` and `quantity` on first use).
pub fn live_point(id: &str, label: &str, quantity: Option<&str>, t: f64, v: f64) {
    live_set(|l| {
        let at = match l.series.iter().position(|s| s.id == id) {
            Some(at) => at,
            None if l.series.len() < MAX_LIVE_ITEMS => {
                l.series.push(Series::new(id, label, quantity));
                l.series.len() - 1
            }
            None => return,
        };
        // Only finite points: the record must survive its JSON wire form.
        if let Some(s) = l.series.get_mut(at).filter(|_| t.is_finite() && v.is_finite()) {
            s.push(t, v);
        }
    });
}

/// The bound of series `id` is `limit` (SI, its values' quantity), when that series is reported (a finite limit only).
pub fn live_limit(id: &str, limit: f64) {
    live_set(|l| {
        if let Some(s) = l.series.iter_mut().find(|s| s.id == id).filter(|_| limit.is_finite()) {
            s.limit = Some(limit);
        }
    });
}

/// The slab's unit normal, for a two-dimensional run (finite components only).
pub fn live_normal(normal: [f64; 3]) {
    live_set(|l| {
        if normal.iter().all(|v| v.is_finite()) {
            l.normal = Some(normal);
        }
    });
}

/// A single number that holds for the run (dropped past [`MAX_LIVE_ITEMS`]).
pub fn live_fact(id: &str, label: &str, value: f64, quantity: Option<&str>) {
    live_set(|l| {
        if l.facts.len() < MAX_LIVE_ITEMS && value.is_finite() {
            l.facts.push(Fact { id: id.into(), label: label.into(), value, quantity: quantity.map(String::from) });
        }
    });
}

/// A warning at time `t` (the first [`MAX_LIVE_WARNINGS`] are kept).
pub fn live_warn(t: f64, text: &str) {
    live_set(|l| {
        if l.warnings.len() < MAX_LIVE_WARNINGS {
            l.warnings.push(Warning { time: t, text: text.into() });
        }
    });
}

/// The run ended at time `t` for `reason` (`completed`, `cancelled`, `unstable`, …).
pub fn live_stop(reason: &str, t: f64, detail: Option<&str>) {
    live_set(|l| l.stop = Some(Stop { reason: reason.into(), time: t, detail: detail.map(String::from) }));
}

/// Replaces the field preview; its revision is the previous one plus 1.
pub fn live_preview(field: &str, t: f64, labels: &Arc<Vec<u32>>, values: Vec<f32>) {
    live_set(|l| {
        let revision = l.preview.as_ref().map_or(1, |p| p.revision.saturating_add(1));
        l.preview = Some(Preview { field: field.into(), time: t, revision, labels: labels.clone(), values: Arc::new(values) });
    });
}

/// Sets the labels of the preview's cells next to a wall (sorted, without repeats), once at the first preview.
pub fn live_preview_walls(labels: &Arc<Vec<u32>>) {
    live_set(|l| l.wall_cells = labels.clone());
}

/// `Err(Cancelled)` when this thread's command was cancelled; `Ok` with no [`Progress`]
/// installed.
pub fn check() -> crate::Result<()> {
    CURRENT.with(|c| c.borrow().as_ref().map_or(Ok(()), |p| p.check()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wall layer's cell list travels with the live record, so a remote host draws the same colour range.
    #[test]
    fn the_wall_cells_travel_on_the_wire() {
        assert!(Live::default().wall_cells.is_empty());
        let live = Live { wall_cells: Arc::new(vec![3, 4]), ..Live::default() };
        let back = Live::from_wire(&serde_json::to_string(&live).unwrap()).unwrap();
        assert_eq!(*back.wall_cells, vec![3, 4]);
    }

    #[test]
    fn backend_context_stays_with_its_reporter_when_commands_overlap() {
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let reporters = [Progress::new(), Progress::new()];
        std::thread::scope(|scope| {
            for (index, reporter) in reporters.iter().enumerate() {
                let barrier = barrier.clone();
                scope.spawn(move || {
                    scoped(Some(reporter.clone()), || {
                        backend_diagnostic(BackendDiagnostic { adapter: Some(format!("adapter {index}")), ..Default::default() });
                        barrier.wait();
                        assert_eq!(reporter.backend_diagnostic().unwrap().adapter, Some(format!("adapter {index}")));
                    })
                });
            }
        });
        reporters[0].cancel();
        scoped(Some(reporters[0].clone()), || step("CPU after GPU", 2, 2));
        assert!(reporters[0].is_cancelled());
        assert!(reporters[0].backend_diagnostic().is_none());
        assert_eq!(reporters[1].backend_diagnostic().unwrap().adapter.as_deref(), Some("adapter 1"));
    }

    #[test]
    fn identical_final_progress_still_counts_as_new_observations() {
        let p = Progress::new();
        scoped(Some(p.clone()), || {
            stage("Iteration", Some(10.0), "increments");
            count(3.0);
            let before = p.observations();
            let state = p.snapshot();
            stage("Iteration", Some(10.0), "increments");
            count(3.0);
            assert_eq!(p.snapshot(), state);
            assert!(p.observations() > before);
        });
        p.cancel();
        p.begin_command();
        assert!(p.is_cancelled());
        assert_eq!(p.snapshot(), State::default());
    }

    #[test]
    fn reports_reach_the_installed_progress_only() {
        stage("ignored", None, "");
        let p = Progress::new();
        scoped(Some(p.clone()), || {
            step("Load", 1, 2);
            stage("Increment", Some(10.0), "increments");
            count(3.0);
        });
        let s = p.snapshot();
        assert_eq!(s.line(), "Step 1/2 Load · Increment 3 of 10 increments");
        assert_eq!(s.fraction(), Some(0.3));
        assert!(current().is_none());
        // Nothing installed: nothing reported, nothing panics.
        count(5.0);
        assert_eq!(p.snapshot().done, 3.0);
    }

    #[test]
    fn check_fails_once_cancelled() {
        assert_eq!(check(), Ok(()));
        let p = Progress::new();
        scoped(Some(p.clone()), || {
            assert_eq!(check(), Ok(()));
            p.cancel();
            assert_eq!(check(), Err(crate::Error::Cancelled));
        });
        // Not this thread's command any more.
        assert_eq!(check(), Ok(()));
    }
    #[test]
    fn a_series_thins_deterministically_and_keeps_its_first_point() {
        let mut s = Series::new("x", "X", None);
        let n = MAX_LIVE_POINTS * 5 + 3;
        for i in 0..n {
            s.push(i as f64, 2.0 * i as f64);
        }
        assert!(s.points.len() <= MAX_LIVE_POINTS);
        assert_eq!(s.points.first(), Some(&[0.0, 0.0]));
        assert_eq!(s.stride, 8);
        assert!(s.points.iter().all(|p| (p[0] as u64).is_multiple_of(8) && p[1] == 2.0 * p[0]));
        assert!(s.points.windows(2).all(|w| w[0][0] < w[1][0]));
        let mut again = Series::new("x", "X", None);
        for i in 0..n {
            again.push(i as f64, 2.0 * i as f64);
        }
        assert_eq!(s, again);
    }

    #[test]
    fn live_reports_are_bounded_and_per_reporter() {
        live_point("a", "A", None, 0.0, 1.0);
        live_warn(0.0, "ignored");
        let (p, q) = (Progress::new(), Progress::new());
        std::thread::scope(|scope| {
            for (r, name) in [(&p, "p"), (&q, "q")] {
                scope.spawn(move || {
                    scoped(Some(r.clone()), || {
                        for i in 0..MAX_LIVE_WARNINGS + 5 {
                            live_warn(i as f64, name);
                        }
                        for i in 0..MAX_LIVE_ITEMS + 5 {
                            live_point(&format!("{name}{i}"), "s", Some("force"), 0.0, 1.0);
                        }
                        live_stop("completed", 3.0, None);
                        let labels = Arc::new(vec![1, 2]);
                        live_preview("f", 1.0, &labels, vec![0.0, 1.0]);
                        live_preview("f", 2.0, &labels, vec![2.0, 3.0]);
                    })
                });
            }
        });
        for (r, name) in [(&p, "p"), (&q, "q")] {
            let l = r.live();
            assert_eq!(l.warnings.len(), MAX_LIVE_WARNINGS);
            assert!(l.warnings.iter().all(|w| w.text == name));
            assert_eq!(l.series.len(), MAX_LIVE_ITEMS);
            assert!(l.series.iter().all(|s| s.id.starts_with(name)));
            assert_eq!(l.stop.as_ref().map(|s| s.reason.as_str()), Some("completed"));
            let pv = l.preview.as_ref().map(|v| (v.revision, v.time, v.values.to_vec()));
            assert_eq!(pv, Some((2, 2.0, vec![2.0, 3.0])));
            let json = serde_json::to_value(&l).unwrap();
            assert!(json["preview"].get("values").is_none() && json["preview"]["revision"] == 2);
        }
        p.begin_command();
        assert_eq!(p.live(), Live::default());
    }

    /// A series' limit and the slab normal reach the host through the wire form; a non-finite normal is not recorded.
    #[test]
    fn a_limit_and_a_normal_survive_the_wire() {
        let p = Progress::new();
        scoped(Some(p.clone()), || {
            live_point("mass_drift", "Mass drift", None, 0.0, 1e-5);
            live_limit("mass_drift", 1e-4);
            live_limit("no_such_series", 2.0);
            live_normal([0.0, 0.0, 1.0]);
            live_normal([f64::NAN, 0.0, 1.0]);
        });
        let live = p.live();
        assert_eq!(live.series[0].limit, Some(1e-4));
        assert_eq!(live.normal, Some([0.0, 0.0, 1.0]));
        let wire = serde_json::to_string(&live).unwrap();
        let back = Live::from_wire(&wire).unwrap();
        assert_eq!(back.series[0].limit, Some(1e-4));
        assert_eq!(back.normal, Some([0.0, 0.0, 1.0]));
        assert_eq!(serde_json::to_string(&back).unwrap(), wire);
    }

    /// A live record goes through its JSON wire form and back unchanged (the preview's arrays stay behind), non-finite
    /// points and facts are never recorded, and another format is refused.
    #[test]
    fn a_live_record_survives_its_wire_form() {
        let p = Progress::new();
        scoped(Some(p.clone()), || {
            live_set(|l| {
                (l.time, l.end_time, l.steps, l.total_steps, l.cells) = (0.5, 2.0, 10, 40, 300);
                l.device = "cpu".into();
            });
            for k in 0..5 {
                live_point("c_d", "C_d", None, f64::from(k), 1.0 + f64::from(k));
            }
            live_point("c_d", "C_d", None, 6.0, f64::NAN);
            live_fact("line_bound", "Line bound", 0.9, None);
            live_fact("mach", "Mach number", f64::NAN, None);
            live_warn(0.25, "the convective number passed 1/2");
            live_preview("vorticity", 0.5, &Arc::new(vec![1, 2]), vec![0.5, -0.5]);
            live_stop("completed", 2.0, None);
        });
        let live = p.live();
        assert_eq!(live.series[0].points.len(), 5, "the NaN point is not recorded");
        assert_eq!(live.facts.len(), 1, "the NaN fact is not recorded");
        let wire = serde_json::to_string(&live).unwrap();
        let back = Live::from_wire(&wire).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), wire);
        assert_eq!(back.preview.as_ref().map(|p| p.revision), Some(1));
        let newer = wire.replacen(&format!("\"format\":{LIVE_FORMAT}"), &format!("\"format\":{}", LIVE_FORMAT + 1), 1);
        assert!(Live::from_wire(&newer).is_err());
        assert!(Live::from_wire("{").is_err());
    }
}
