// SPDX-License-Identifier: MIT
//! Profile hashes kept per sketch evaluation (mitcad#5714): the `profiles`
//! query's `hash` and the application's profile stamps (the hashes its
//! cache of profile faces keeps a face by, mitcad#2719) are worked out
//! from a sketch's evaluated output, and a dense design's took 0.2 s for 6
//! to 11 profiles at every roll of the timeline and every refresh. A
//! sketch's output is the same while its version is: the version is a
//! fingerprint of what made it (the definition and the versions of what
//! it read, see `recompute`), so a hash worked out once for a region of a
//! sketch's output is given again for every model state that holds the
//! same output: the marker rolled back before a feature and forward again,
//! an undo, a refresh. The hashes themselves are the API's
//! (`mitcad_model_api::profile_hash`); the model keeps what it is given.

use std::collections::HashMap;

use super::Document;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::recompute::Version;
use crate::topo::RegionKey;

/// What a kept hash is of: the region a reference means (`profiles`'
/// `hash`, `Document::profile_region`), or each piece of it joined
/// (`Document::profile_pieces`, the application's profile stamps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileHashKind {
    Region,
    Pieces,
}

/// How many sketch evaluations' hashes a document keeps (each a sketch at
/// one version, the newest used first): a design's sketches at the model
/// states a session goes back and forth between.
const KEPT_EVALUATIONS: usize = 64;

/// The hashes kept, per sketch evaluation, newest used first. Each
/// evaluation holds at most a hash per region key a caller asked about
/// (its regions, or the keys features still name).
#[derive(Debug, Default)]
pub(crate) struct ProfileHashes {
    evaluations: Vec<KeptEvaluation>,
}

type Hashes = HashMap<(RegionKey, ProfileHashKind), Option<String>>;

#[derive(Debug)]
struct KeptEvaluation {
    sketch: FeatureUid,
    version: Version,
    hashes: Hashes,
}

impl ProfileHashes {
    fn get(
        &self,
        sketch: FeatureUid,
        version: Version,
        key: &(RegionKey, ProfileHashKind),
    ) -> Option<Option<String>> {
        self.evaluations
            .iter()
            .find(|e| e.sketch == sketch && e.version == version)
            .and_then(|e| e.hashes.get(key).cloned())
    }

    fn keep(
        &mut self,
        sketch: FeatureUid,
        version: Version,
        key: (RegionKey, ProfileHashKind),
        hash: Option<String>,
    ) {
        let found = self
            .evaluations
            .iter()
            .position(|e| e.sketch == sketch && e.version == version);
        let mut evaluation = match found {
            Some(index) => self.evaluations.remove(index),
            None => KeptEvaluation {
                sketch,
                version,
                hashes: Hashes::new(),
            },
        };
        evaluation.hashes.insert(key, hash);
        self.evaluations.insert(0, evaluation);
        self.evaluations.truncate(KEPT_EVALUATIONS);
    }
}

impl<K: Kernel> Document<K> {
    /// The hash of `kind` of region `region` of sketch `sketch` as its
    /// evaluated output gives it: kept from an earlier call for the same
    /// evaluation (the sketch at the same version), else made by `make`
    /// and kept. `make` must work it out from the sketch's output alone
    /// (its frame and regions): the same output always gives the same
    /// hash. A sketch that is not evaluated keeps nothing.
    pub fn kept_profile_hash(
        &self,
        sketch: FeatureUid,
        region: &RegionKey,
        kind: ProfileHashKind,
        make: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let Some(version) = self.result.sketches.get(&sketch).map(|o| o.version) else {
            return make();
        };
        let key = (region.clone(), kind);
        if let Ok(kept) = self.profile_hashes.lock()
            && let Some(hash) = kept.get(sketch, version, &key)
        {
            return hash;
        }
        // Made without the lock: another thread's reads go on meanwhile.
        let hash = make();
        if let Ok(mut kept) = self.profile_hashes.lock() {
            kept.keep(sketch, version, key, hash.clone());
        }
        hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> RegionKey {
        text.parse().expect("a region key")
    }

    #[test]
    fn kept_per_evaluation_and_kind() {
        let mut kept = ProfileHashes::default();
        let sketch = FeatureUid(3);
        let a = (key("r{c1}"), ProfileHashKind::Region);
        kept.keep(sketch, 7, a.clone(), Some("aa".into()));
        assert_eq!(kept.get(sketch, 7, &a), Some(Some("aa".into())));
        // Another evaluation of the sketch, another sketch, another kind:
        // nothing kept.
        assert_eq!(kept.get(sketch, 8, &a), None);
        assert_eq!(kept.get(FeatureUid(4), 7, &a), None);
        assert_eq!(
            kept.get(sketch, 7, &(key("r{c1}"), ProfileHashKind::Pieces)),
            None
        );
        // A region with no hash is kept as none.
        let b = (key("r{c2}"), ProfileHashKind::Region);
        kept.keep(sketch, 7, b.clone(), None);
        assert_eq!(kept.get(sketch, 7, &b), Some(None));
    }

    #[test]
    fn the_newest_evaluations_kept() {
        let mut kept = ProfileHashes::default();
        let a = (key("r{c1}"), ProfileHashKind::Region);
        for version in 0..(KEPT_EVALUATIONS as Version + 1) {
            kept.keep(FeatureUid(1), version, a.clone(), Some(version.to_string()));
        }
        assert_eq!(kept.evaluations.len(), KEPT_EVALUATIONS);
        assert_eq!(kept.get(FeatureUid(1), 0, &a), None);
        assert_eq!(
            kept.get(FeatureUid(1), KEPT_EVALUATIONS as Version, &a),
            Some(Some(KEPT_EVALUATIONS.to_string()))
        );
        // One used again comes first and stays.
        kept.keep(
            FeatureUid(1),
            1,
            (key("r{c2}"), ProfileHashKind::Region),
            None,
        );
        assert_eq!(kept.evaluations[0].version, 1);
        assert_eq!(kept.get(FeatureUid(1), 1, &a), Some(Some("1".into())));
    }
}
