// SPDX-License-Identifier: MIT
//! A setup's post settings as the design keeps them (mitcad#5152): the
//! settings the post-processor gets, and whether the program's units were
//! chosen. A setup that never chose them stores no `post.units` (and the
//! `cam_setups` query reports none); its program is written in
//! millimetres, as before. New Setup copies the last setup's units only
//! when it chose them, else it starts from the design's length unit
//! (mitcad#3314). Files of earlier versions, which always wrote the units,
//! read as chosen: the units they store.

use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use mitcad_cam::PostSettings;

/// The post settings of a setup and whether its units were chosen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetupPost {
    /// What the post-processor gets (millimetres when no units were
    /// chosen).
    pub settings: PostSettings,
    /// `post.units` was given (`cam_setup_add`, `cam_setup_edit`, a file
    /// that stores it): written and reported only then.
    pub units_chosen: bool,
}

impl Deref for SetupPost {
    type Target = PostSettings;

    fn deref(&self) -> &PostSettings {
        &self.settings
    }
}

impl DerefMut for SetupPost {
    fn deref_mut(&mut self) -> &mut PostSettings {
        &mut self.settings
    }
}

impl Serialize for SetupPost {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::to_value(&self.settings).map_err(serde::ser::Error::custom)?;
        if !self.units_chosen
            && let Value::Object(map) = &mut value
        {
            map.remove("units");
        }
        value.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SetupPost {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let units_chosen = value.get("units").is_some();
        let settings = serde_json::from_value(value).map_err(serde::de::Error::custom)?;
        Ok(SetupPost {
            settings,
            units_chosen,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_cam::Units;
    use serde_json::json;

    #[test]
    fn units_are_written_and_read_only_when_chosen() {
        let none: SetupPost = serde_json::from_value(json!({"arcs": false})).unwrap();
        assert!(!none.units_chosen);
        assert_eq!(none.units, Units::Millimetres);
        assert!(!none.arcs);
        assert!(serde_json::to_value(&none).unwrap().get("units").is_none());

        let millimetres: SetupPost =
            serde_json::from_value(json!({"units": "millimetres"})).unwrap();
        assert!(millimetres.units_chosen);
        assert_eq!(
            serde_json::to_value(&millimetres).unwrap()["units"],
            json!("millimetres")
        );

        let inches: SetupPost = serde_json::from_value(json!({"units": "inches"})).unwrap();
        assert!(inches.units_chosen && inches.units == Units::Inches);

        // A new setup's default: nothing chosen, as a post without units.
        let empty: SetupPost = serde_json::from_value(json!({})).unwrap();
        assert_eq!(SetupPost::default(), empty);
    }
}
