// SPDX-License-Identifier: MIT
//! Where a read spends its time, by the reader's own steps (mitcad#4693):
//! an opt-in profile of the current thread's scopes, for the tests that
//! check a part's reading time, so that their logs say which step of the
//! read takes it without a profiler (stack samples need one that the
//! machines running the checks do not allow).
//!
//! [`start`] begins a profile on the calling thread and [`finish`] ends it
//! and gives its [`Report`]. Between the two, each [`scope`] the reader
//! enters on that thread counts its calls and its wall time, inclusive and
//! its own (less the scopes inside it), per call path: the same scope
//! under two others are two rows. Until a profile is begun in the process
//! a scope costs one relaxed atomic load (then, on a thread without one,
//! also a look at the thread's state), so the reader keeps its scopes in.
//!
//! Scope names are short identifiers (`foot.b_surface`, `meet`), not texts
//! a person reads in the application.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Whether a profile was ever started in the process: until then a scope
/// does not look at its thread's state.
static ANY: AtomicBool = AtomicBool::new(false);

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// A call path's node: its scope's name, its parent and children, its
/// calls and times (ns).
struct Node {
    name: &'static str,
    children: Vec<usize>,
    calls: u64,
    total: u64,
    own: u64,
}

/// A scope entered and not yet left: its node, when it began and the time
/// of the scopes inside it so far (ns).
struct Frame {
    node: usize,
    began: Instant,
    inner: u64,
}

struct State {
    nodes: Vec<Node>,
    frames: Vec<Frame>,
    entries: u64,
}

/// A scope of the profile, left when dropped.
#[must_use]
pub struct Scope(bool);

/// Enters the scope `name` on this thread (a no-op without a profile on
/// it); it is left when the value returned is dropped.
#[inline]
pub fn scope(name: &'static str) -> Scope {
    if !ANY.load(Ordering::Relaxed) {
        return Scope(false);
    }
    Scope(enter(name))
}

fn enter(name: &'static str) -> bool {
    STATE.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else {
            return false;
        };
        let Some(st) = s.as_mut() else {
            return false;
        };
        let parent = st.frames.last().map_or(0, |f| f.node);
        let found = st.nodes[parent]
            .children
            .iter()
            .copied()
            .find(|&c| st.nodes[c].name == name);
        let node = match found {
            Some(c) => c,
            None => {
                st.nodes.push(Node {
                    name,
                    children: Vec::new(),
                    calls: 0,
                    total: 0,
                    own: 0,
                });
                let c = st.nodes.len() - 1;
                st.nodes[parent].children.push(c);
                c
            }
        };
        st.entries += 1;
        st.frames.push(Frame {
            node,
            began: Instant::now(),
            inner: 0,
        });
        true
    })
}

impl Drop for Scope {
    #[inline]
    fn drop(&mut self) {
        if self.0 {
            leave();
        }
    }
}

fn leave() {
    let now = Instant::now();
    STATE.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else {
            return;
        };
        let Some(st) = s.as_mut() else {
            return;
        };
        let Some(frame) = st.frames.pop() else {
            return;
        };
        let took = nanos(now.saturating_duration_since(frame.began));
        let node = &mut st.nodes[frame.node];
        node.calls += 1;
        node.total += took;
        node.own += took.saturating_sub(frame.inner);
        if let Some(outer) = st.frames.last_mut() {
            outer.inner += took;
        }
    });
}

fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// Begins a profile on this thread (a new one, when one runs).
pub fn start() {
    ANY.store(true, Ordering::Relaxed);
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            nodes: vec![Node {
                name: "",
                children: Vec::new(),
                calls: 0,
                total: 0,
                own: 0,
            }],
            frames: Vec::new(),
            entries: 0,
        });
    });
}

/// A call path's row of a [`Report`].
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// How many scopes it lies in (0: entered outside any other).
    pub depth: usize,
    pub name: &'static str,
    pub calls: u64,
    /// Its time, the scopes inside it with it.
    pub total: Duration,
    /// Its time less the scopes inside it.
    pub own: Duration,
}

/// A profile's call paths, depth first, each one's children by their time
/// (longest first), and how many scopes were entered in all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub rows: Vec<Row>,
    pub entries: u64,
}

impl Report {
    /// Each scope's calls, time and own time summed over its call paths
    /// (its time only where it is not inside itself), longest own time
    /// first.
    pub fn by_scope(&self) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let mut path: Vec<&'static str> = Vec::new();
        for r in &self.rows {
            path.truncate(r.depth);
            let nested = path.contains(&r.name);
            path.push(r.name);
            let at = match out.iter().position(|o| o.name == r.name) {
                Some(i) => i,
                None => {
                    out.push(Row {
                        depth: 0,
                        name: r.name,
                        calls: 0,
                        total: Duration::ZERO,
                        own: Duration::ZERO,
                    });
                    out.len() - 1
                }
            };
            let o = &mut out[at];
            o.calls += r.calls;
            o.own += r.own;
            if !nested {
                o.total += r.total;
            }
        }
        out.sort_by(|a, b| b.own.cmp(&a.own).then(a.name.cmp(b.name)));
        out
    }
}

/// Ends this thread's profile and gives its report (an empty one without
/// a profile). Scopes still entered are left out.
pub fn finish() -> Report {
    let Some(st) = STATE.with(|s| s.borrow_mut().take()) else {
        return Report::default();
    };
    let mut rows = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let sorted = |children: &[usize]| {
        let mut c = children.to_vec();
        c.sort_by(|&a, &b| {
            st.nodes[b]
                .total
                .cmp(&st.nodes[a].total)
                .then(st.nodes[a].name.cmp(st.nodes[b].name))
        });
        c
    };
    for &c in sorted(&st.nodes[0].children).iter().rev() {
        stack.push((c, 0));
    }
    while let Some((i, depth)) = stack.pop() {
        let n = &st.nodes[i];
        rows.push(Row {
            depth,
            name: n.name,
            calls: n.calls,
            total: Duration::from_nanos(n.total),
            own: Duration::from_nanos(n.own),
        });
        for &c in sorted(&n.children).iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    Report {
        rows,
        entries: st.entries,
    }
}

/// The scope name of a foot's search on a surface node type.
pub(crate) fn foot_on(kind: u16) -> &'static str {
    use crate::schema::node;
    match kind {
        node::PLANE => "foot.plane",
        node::CYLINDER => "foot.cylinder",
        node::CONE => "foot.cone",
        node::SPHERE => "foot.sphere",
        node::TORUS => "foot.torus",
        node::B_SURFACE => "foot.b_surface",
        node::OFFSET_SURF => "foot.offset",
        node::SWEPT_SURF => "foot.swept",
        node::SPUN_SURF => "foot.spun",
        node::BLENDED_EDGE => "foot.blend",
        _ => "foot.other",
    }
}

/// The scope name of a surface node type's conversion.
pub(crate) fn surface_of(kind: u16) -> &'static str {
    use crate::schema::node;
    match kind {
        node::PLANE | node::CYLINDER | node::CONE | node::SPHERE | node::TORUS => {
            "surface.analytic"
        }
        node::B_SURFACE => "surface.b_surface",
        node::OFFSET_SURF => "surface.offset",
        node::SWEPT_SURF => "surface.swept",
        node::SPUN_SURF => "surface.spun",
        node::BLENDED_EDGE => "surface.blend",
        _ => "surface.other",
    }
}

/// The scope name of a curve node type's conversion.
pub(crate) fn curve_of(kind: u16) -> &'static str {
    use crate::schema::node;
    match kind {
        node::LINE | node::CIRCLE | node::ELLIPSE => "curve.analytic",
        node::B_CURVE => "curve.b_curve",
        node::INTERSECTION => "curve.intersection",
        node::SP_CURVE => "curve.sp_curve",
        node::TRIMMED_CURVE => "curve.trimmed",
        _ => "curve.other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(n: u32) -> u32 {
        let _s = scope("work");
        (0..n).fold(0u32, |a, i| a.wrapping_mul(31).wrapping_add(i))
    }

    /// Calls are counted per call path, children inside their parents,
    /// and an own time is the time less the scopes inside it.
    #[test]
    fn scopes_are_counted_per_call_path() {
        start();
        {
            let _outer = scope("outer");
            for _ in 0..3 {
                std::hint::black_box(work(1000));
            }
            let _inner = scope("inner");
            std::hint::black_box(work(10));
        }
        std::hint::black_box(work(5));
        let r = finish();
        let names: Vec<(usize, &str, u64)> =
            r.rows.iter().map(|x| (x.depth, x.name, x.calls)).collect();
        assert_eq!(names.len(), 5, "{names:?}");
        assert!(names.contains(&(0, "outer", 1)), "{names:?}");
        assert!(names.contains(&(1, "work", 3)), "{names:?}");
        assert!(names.contains(&(1, "inner", 1)), "{names:?}");
        assert!(names.contains(&(2, "work", 1)), "{names:?}");
        assert!(names.contains(&(0, "work", 1)), "{names:?}");
        assert_eq!(r.entries, 7);
        for x in &r.rows {
            assert!(x.own <= x.total, "{x:?}");
        }
        // The outer scope's rows: it and the rows after it down to the next
        // row outside it.
        let at = r.rows.iter().position(|x| x.name == "outer").unwrap();
        let outer = &r.rows[at];
        let inside: Duration = r.rows[at + 1..]
            .iter()
            .take_while(|x| x.depth > 0)
            .filter(|x| x.depth == 1)
            .map(|x| x.total)
            .sum();
        assert_eq!(outer.own + inside, outer.total);
        let work = r.by_scope().into_iter().find(|x| x.name == "work").unwrap();
        assert_eq!(work.calls, 5);
        // Without a profile nothing is kept.
        std::hint::black_box(work_again());
        assert_eq!(finish(), Report::default());
    }

    fn work_again() -> u32 {
        work(3)
    }

    /// A scope inside itself counts its time once in the scopes' sums.
    #[test]
    fn a_scope_inside_itself_is_timed_once_by_scope() {
        start();
        {
            let _a = scope("again");
            let _b = scope("again");
            std::hint::black_box(work(100));
        }
        let r = finish();
        let again = r
            .by_scope()
            .into_iter()
            .find(|x| x.name == "again")
            .unwrap();
        assert_eq!(again.calls, 2);
        assert_eq!(again.total, r.rows[0].total);
    }
}
