//! Bond: two bodies held to each other where faces of theirs touch.
//!
//! A bond names a `first` and a `second` set, each of faces of one body of the design, and how
//! the two bodies hold each other where those faces lie on each other: `bonded` (every
//! component of the displacement is shared, as if the two were glued), or `sliding` (only the
//! component across the faces is shared: the bodies slide on each other without friction and
//! neither part nor press into each other). Faces that are apart within the `tolerance` (a
//! length; by default twice the larger chordal tolerance the solve triangulates the two bodies
//! at) count as lying on each other. It is solved by the finite cell solve of several bodies
//! (`solve.static.grid`); the model check refuses it for the mesh solvers and the decks, where
//! a tie joins two meshes.

use serde::{Deserialize, Serialize};

use crate::{Error, Model, Result, context, insert_new, remove_existing, replace_existing, require};

/// Most bonds in a model.
pub const MAX_BONDS: usize = 1000;

/// How two bonded bodies hold each other where their faces touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grip {
    /// Every component of the displacement is shared.
    #[default]
    Bonded,
    /// Only the component across the faces is shared: they slide without friction and do not
    /// part.
    Sliding,
}

/// A bond definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bond {
    /// A set of faces of one body.
    pub first: String,
    /// A set of faces of another body.
    pub second: String,
    #[serde(default)]
    pub grip: Grip,
    /// How far apart the faces may be and still count as touching (`None`: the solver's own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
}

impl Bond {
    pub fn new(first: &str, second: &str, grip: Grip) -> Bond {
        Bond { first: first.to_string(), second: second.to_string(), grip, tolerance: None }
    }

    pub fn validate(&self) -> Result<()> {
        if self.first == self.second {
            return Err(Error::Invalid(format!("a bond needs two different sets, got `{}` twice", self.first)));
        }
        if let Some(t) = self.tolerance
            && !(t > 0.0 && t.is_finite())
        {
            return Err(Error::Invalid(format!("a bond's tolerance is a positive length, got {t}")));
        }
        Ok(())
    }
}

impl Model {
    pub fn bonds(&self) -> &std::collections::BTreeMap<String, Bond> {
        &self.bonds
    }

    pub fn bond(&self, name: &str) -> Option<&Bond> {
        self.bonds.get(name)
    }

    fn check_bond(&self, name: &str, b: &Bond) -> Result<()> {
        b.validate().map_err(|e| context("bond", name, e))?;
        for set in [&b.first, &b.second] {
            require(&self.sets, "set", set).map_err(|e| context("bond", name, e))?;
        }
        Ok(())
    }

    pub fn add_bond(&mut self, name: &str, bond: Bond) -> Result<()> {
        self.check_bond(name, &bond)?;
        if self.bonds.len() >= MAX_BONDS {
            return Err(Error::Limit(format!("a model holds at most {MAX_BONDS} bonds")));
        }
        insert_new(&mut self.bonds, "bond", name, bond)
    }

    pub fn replace_bond(&mut self, name: &str, bond: Bond) -> Result<()> {
        self.check_bond(name, &bond)?;
        replace_existing(&mut self.bonds, "bond", name, bond)
    }

    pub fn remove_bond(&mut self, name: &str) -> Result<()> {
        remove_existing(&mut self.bonds, "bond", name).map(|_| ())
    }

    /// The bonds that name a set, as ``bond `name` `` strings.
    pub(crate) fn bond_users<'a>(&'a self, set: &'a str) -> impl Iterator<Item = String> + 'a {
        self.bonds.iter().filter(move |(_, b)| b.first == set || b.second == set).map(|(n, _)| format!("bond `{n}`"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Set;

    #[test]
    fn bonds_validate_refer_to_sets_and_round_trip() {
        let mut m = Model::default();
        for s in ["a", "b"] {
            m.add_set(s, Set { nodes: vec![1], ..Set::default() }).unwrap();
        }
        m.add_bond("glue", Bond::new("a", "b", Grip::Bonded)).unwrap();
        assert!(matches!(m.remove_set("a"), Err(Error::InUse(_))), "the bond refers to the set");
        assert!(m.add_bond("glue", Bond::new("a", "b", Grip::Sliding)).is_err(), "names stay unique");
        assert!(m.add_bond("self", Bond::new("a", "a", Grip::Bonded)).is_err());
        for t in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(m.add_bond("far", Bond { tolerance: Some(t), ..Bond::new("a", "b", Grip::Bonded) }).is_err(), "{t}");
        }
        assert!(matches!(m.add_bond("missing", Bond::new("a", "c", Grip::Bonded)), Err(Error::NotFound(_))));
        let text = serde_json::to_string(&m).unwrap();
        assert!(text.contains(r#""grip":"bonded""#), "{text}");
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back.bonds(), m.bonds());
        // A model without bonds writes none, and a bond without a grip reads as bonded.
        assert!(!serde_json::to_string(&Model::default()).unwrap().contains("bonds"));
        let read: Bond = serde_json::from_str(r#"{"first": "a", "second": "b"}"#).unwrap();
        assert_eq!(read.grip, Grip::Bonded);
        m.replace_bond("glue", Bond { tolerance: Some(1e-4), ..Bond::new("b", "a", Grip::Sliding) }).unwrap();
        assert_eq!(m.bond("glue").map(|b| b.grip), Some(Grip::Sliding));
        // The mesh solvers and the decks refuse a model with a bond.
        let check = m.check();
        assert!(check.iter().any(|d| d.subject == "bond `glue`" && d.severity == crate::Severity::Error), "{check:?}");
        assert!(m.resolve().is_err());
        // Renaming a set or the bond follows it.
        m.rename(crate::rename::Kind::Set, "a", "c").unwrap();
        m.rename(crate::rename::Kind::Bond, "glue", "weld").unwrap();
        assert_eq!(m.bond("weld").map(|b| (b.first.as_str(), b.second.as_str())), Some(("b", "c")));
        assert_eq!(m.definition_counts().iter().find(|(k, _)| *k == "bonds"), Some(&("bonds", 1)));
        m.remove_bond("weld").unwrap();
        assert!(m.remove_bond("weld").is_err());
    }
}
