// SPDX-License-Identifier: MIT
//! One at a time (mitcad#6498): work that keeps something on this computer
//! under one name (a Community part's folder, a library's clone, a course's
//! folder, the app's identity at a service) runs in one thread of the
//! process at a time. A window that closed leaves such work to end by
//! itself, and another window may ask for the same meanwhile: it waits here
//! and then finds what the first one kept. The wait ends when its own
//! caller is cancelled; it never holds anything over a request but its
//! name.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use mitcad_vcs::remote::Control;

use crate::error::{CloudError, ErrorClass, Result};

/// How often a waiting thread asks for its turn again.
const ASK_AGAIN: Duration = Duration::from_millis(50);

/// The names taken, each with how many threads wait for it.
static TAKEN: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

fn taken() -> MutexGuard<'static, BTreeMap<String, usize>> {
    TAKEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The turn for a name, given back when it drops.
#[derive(Debug)]
pub(crate) struct Turn {
    name: String,
    waited: bool,
}

impl Turn {
    /// Whether another thread had the name first: what it kept may be what
    /// this one came for.
    pub(crate) fn waited(&self) -> bool {
        self.waited
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        taken().remove(&self.name);
    }
}

/// Takes the turn for `name`, waiting while another thread has it; the
/// class `cancelled` when `control` is cancelled meanwhile.
pub(crate) fn take(name: &str, control: Option<&Control>) -> Result<Turn> {
    let mut waited = false;
    loop {
        {
            let mut names = taken();
            match names.get_mut(name) {
                None => {
                    names.insert(name.to_owned(), 0);
                    return Ok(Turn {
                        name: name.to_owned(),
                        waited,
                    });
                }
                Some(waiting) if !waited => *waiting += 1,
                Some(_) => {}
            }
        }
        waited = true;
        stop_when_cancelled(control)?;
        std::thread::sleep(ASK_AGAIN);
    }
}

/// The class `cancelled` once `control` is cancelled.
pub(crate) fn stop_when_cancelled(control: Option<&Control>) -> Result<()> {
    if control.is_some_and(Control::is_cancelled) {
        return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
    }
    Ok(())
}

/// Whether a thread has waited for the name while it is taken now.
#[cfg(test)]
pub(crate) fn is_waited_for(name_part: &str) -> bool {
    taken()
        .iter()
        .any(|(name, waiting)| name.contains(name_part) && *waiting > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_waits_for_the_first_and_knows_it() {
        let first = take("turns test one", None).expect("free");
        assert!(!first.waited());
        // Another name is free.
        assert!(!take("turns test two", None).expect("free").waited());
        let second = std::thread::spawn(|| take("turns test one", None).map(|t| t.waited()));
        while !is_waited_for("turns test one") {
            std::thread::sleep(Duration::from_millis(2));
        }
        drop(first);
        assert!(second.join().expect("the thread").expect("its turn"));
        // Given back by both.
        assert!(!take("turns test one", None).expect("free").waited());
    }

    #[test]
    fn a_cancelled_wait_ends_and_takes_nothing() {
        let first = take("turns test three", None).expect("free");
        let control = Control::new();
        control.cancel();
        let refused = take("turns test three", Some(&control)).expect_err("cancelled");
        assert_eq!(refused.class, ErrorClass::Cancelled);
        drop(first);
        assert!(!take("turns test three", None).expect("free").waited());
    }
}
