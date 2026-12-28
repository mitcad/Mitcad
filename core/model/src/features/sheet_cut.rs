// SPDX-License-Identifier: MIT
//! Thickness-normal sheet Cut across bends (mitcad#208, mitcad#209): profiles
//! of one or several sketches on the fixed panel or parallel to it (mitcad#4772)
//! cut every chart developed into its plane, and with a second fixed panel
//! into that one's too; material the cut disconnects becomes several bodies. Mode
//! `straight` (mitcad#242) cuts the folded sheet straight along the sketch's
//! normal instead. Mode `plane` (mitcad#2675) trims the free ends of flat
//! faces to a plane, each cut at right angles to its own material. Mode
//! `projected` (mitcad#6262) projects the profiles along the sketch's normal
//! onto the folded sheet and cuts them there square to the material.

use super::extrude::ProfileRef;
use super::geom_ref::{GeomRef, Want};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::{BendId, PanelId};
use serde::{Deserialize, Serialize};

/// How the cut meets the material (mitcad#242).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetCutMode {
    /// The sketch cuts the developed material: through a bend the cut
    /// follows the bend, its walls normal to the material.
    #[default]
    Developed,
    /// The profiles swept along the sketch's normal cut the folded sheet,
    /// as an extrusion would: through a bend or an inclined panel the walls
    /// follow the sweep.
    Straight,
    /// The free ends of the selected flat faces trimmed to a plane
    /// (mitcad#2675): each face cut at right angles to its material, its
    /// front and back both kept on the plane's kept side.
    Plane,
    /// The profiles projected along the sketch's normal onto a surface of
    /// the folded sheet (mitcad#6262), across every flat face and bend they
    /// meet, and cut there square to the material: the sheet stays
    /// developable.
    Projected,
}

/// The surface of the sheet a projected cut's profiles meet (mitcad#6262):
/// the sheet's own sides, as the rules' reference side names them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetCutSurface {
    #[default]
    Front,
    /// The surface at half the thickness (not the neutral one).
    Middle,
    Back,
}

/// How far a straight or projected cut goes along its direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SheetCutExtent<P> {
    /// From the sketch's plane along the direction, so far.
    Distance { distance: P },
    /// From the sketch's plane along the direction, past the sheet's
    /// farthest point ahead of it.
    ThroughAll,
    /// Through all both ways (mitcad#4697): from past the sheet's farthest
    /// point behind the sketch's plane to past its farthest point ahead,
    /// so that a sketch between two walls (a channel's flanges, centred or
    /// not) cuts both. `flip` makes no difference.
    Symmetric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetCutDef<P = ParamId> {
    pub body: BodyUid,
    /// The panel whose developed plane the profiles are cut in; it stays
    /// fixed. Each sketch lies on it or in a plane parallel to it, at any
    /// offset (mitcad#4772): its profiles are projected along the panel's
    /// normal. A straight or projected cut has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stationary: Option<PanelId>,
    /// A developed cut's second fixed panel (mitcad#4772), parallel to the
    /// first, such as the other flange of a channel: the same profiles are
    /// projected onto it and cut there too, each panel developed with the
    /// bends of `open_bends` nearer to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_stationary: Option<PanelId>,
    /// Bends developed to interpret the sketch; the input configuration is
    /// restored afterwards. Bends already open stay open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_bends: Vec<BendId>,
    /// The cut's profiles; a cut to a plane has none.
    #[serde(
        default,
        deserialize_with = "super::extrude::profile_set",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub profiles: Vec<ProfileRef>,
    #[serde(default, skip_serializing_if = "is_developed")]
    pub mode: SheetCutMode,
    /// A straight or projected cut's reach along the sketch's normal
    /// (`flip`: against it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<SheetCutExtent<P>>,
    /// A straight or projected cut: against the sketch's normal. A cut to a
    /// plane: the side the plane's normal points to is kept, the other taken
    /// away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// A cut to a plane (mitcad#2675): the plane (an origin or
    /// construction plane, or a planar face); by default the material on
    /// the side its normal points to is taken away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// A cut to a plane: the flat faces whose free ends it trims.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<PanelId>,
    /// A projected cut (mitcad#6262): the surface its profiles are projected
    /// onto; the front when not named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<SheetCutSurface>,
}

const ONLY_PROJECTED: &str =
    "only a projected sheet cut names the surface its profiles are projected onto";

fn is_developed(mode: &SheetCutMode) -> bool {
    *mode == SheetCutMode::Developed
}

impl<P> SheetCutDef<P> {
    pub const TYPE: &'static str = "sheet_cut";
    pub const BASE_NAME: &'static str = "SheetCut";
    // Written by hand: the extent maps by its kind (`extent.distance`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SheetCutDef<Q>, E> {
        Ok(SheetCutDef {
            body: self.body,
            stationary: self.stationary,
            second_stationary: self.second_stationary,
            open_bends: self.open_bends.clone(),
            profiles: self.profiles.clone(),
            mode: self.mode,
            extent: match &self.extent {
                Some(SheetCutExtent::Distance { distance }) => Some(SheetCutExtent::Distance {
                    distance: f("extent.distance", distance)?,
                }),
                Some(SheetCutExtent::ThroughAll) => Some(SheetCutExtent::ThroughAll),
                Some(SheetCutExtent::Symmetric) => Some(SheetCutExtent::Symmetric),
                None => None,
            },
            flip: self.flip,
            plane: self.plane.clone(),
            panels: self.panels.clone(),
            surface: self.surface,
        })
    }
}

impl FeatureInfo for SheetCutDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        r.features.extend(self.stationary.map(|s| s.feature));
        r.features.extend(self.second_stationary.map(|s| s.feature));
        r.features.extend(self.open_bends.iter().map(|b| b.feature));
        super::extrude::profile_references(&self.profiles, &mut r);
        if let Some(plane) = &self.plane {
            plane.add_to(&mut r);
        }
        r.features.extend(self.panels.iter().map(|p| p.feature));
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        if self.mode == SheetCutMode::Plane {
            return self.check_plane(c);
        }
        if self.profiles.is_empty() {
            return Err("no profiles selected".into());
        }
        if self.plane.is_some() || !self.panels.is_empty() {
            return Err("only a sheet cut to a plane names a plane and faces to trim".into());
        }
        if self.surface.is_some() && self.mode != SheetCutMode::Projected {
            return Err(ONLY_PROJECTED.into());
        }
        match self.mode {
            SheetCutMode::Developed => {
                if self.stationary.is_none() {
                    return Err("a developed sheet cut names its stationary panel".into());
                }
                if self.extent.is_some() || self.flip {
                    return Err(
                        "a developed sheet cut goes through the material; it has no \
                                extent or flip"
                            .into(),
                    );
                }
                if self.second_stationary.is_some() && self.second_stationary == self.stationary {
                    return Err("the sheet cut's two faces are the same face".into());
                }
            }
            SheetCutMode::Straight => {
                if self.extent.is_none() {
                    return Err("a straight sheet cut needs an extent".into());
                }
                if self.stationary.is_some()
                    || self.second_stationary.is_some()
                    || !self.open_bends.is_empty()
                {
                    return Err("a straight sheet cut opens no bends and holds no panel".into());
                }
                if self
                    .profiles
                    .iter()
                    .any(|p| p.sketch != self.profiles[0].sketch)
                {
                    return Err("a straight sheet cut's profiles lie in one sketch".into());
                }
            }
            SheetCutMode::Projected => {
                if self.extent.is_none() {
                    return Err("a projected sheet cut needs an extent".into());
                }
                if self.stationary.is_some()
                    || self.second_stationary.is_some()
                    || !self.open_bends.is_empty()
                {
                    return Err(
                        "a projected sheet cut finds the faces and bends it meets itself; it \
                                names none"
                            .into(),
                    );
                }
                if self
                    .profiles
                    .iter()
                    .any(|p| p.sketch != self.profiles[0].sketch)
                {
                    return Err("a projected sheet cut's profiles lie in one sketch".into());
                }
            }
            // Checked by `check_plane` above.
            SheetCutMode::Plane => {}
        }
        // Several sketches may contribute; each must be parallel to the fixed
        // panel (checked when the cut is made).
        for profile in &self.profiles {
            c.profile_sketch(profile.sketch)?;
        }
        // Each seen at one place, another component's through the
        // occurrence it was picked at (mitcad#3553).
        super::extrude::one_place_per_sketch(&self.profiles)?;
        for (i, bend) in self.open_bends.iter().enumerate() {
            if self.open_bends[..i].contains(bend) {
                return Err(format!(
                    "bend {} slot {} is selected more than once",
                    bend.feature, bend.slot
                ));
            }
        }
        c.body(self.body)?;
        for f in self.references().features {
            c.feature(f)?;
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }
    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetCutDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        let cut = match d.mode {
            SheetCutMode::Developed => crate::sheet::folded::cut(&d, ctx),
            SheetCutMode::Straight => crate::sheet::folded::cut::straight_cut(&d, ctx),
            SheetCutMode::Plane => crate::sheet::folded::plane_trim::plane_trim(&d, ctx),
            SheetCutMode::Projected => crate::sheet::projected_cut(&d, ctx),
        };
        cut.map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

impl SheetCutDef {
    /// A cut to a plane (mitcad#2675): a plane and at least one flat face,
    /// none of the other modes' inputs.
    fn check_plane(&self, c: &CheckContext<'_>) -> Result<(), String> {
        if !self.profiles.is_empty()
            || self.stationary.is_some()
            || self.second_stationary.is_some()
            || !self.open_bends.is_empty()
            || self.extent.is_some()
        {
            return Err(
                "a sheet cut to a plane takes no profiles, fixed face, bends or extent".into(),
            );
        }
        if self.surface.is_some() {
            return Err(ONLY_PROJECTED.into());
        }
        let Some(plane) = &self.plane else {
            return Err("a sheet cut to a plane needs its plane".into());
        };
        plane.check(c, Want::Plane)?;
        if self.panels.is_empty() {
            return Err("a sheet cut to a plane needs the flat faces to trim".into());
        }
        for (i, panel) in self.panels.iter().enumerate() {
            if self.panels[..i].contains(panel) {
                return Err("a face to trim is selected more than once".into());
            }
        }
        c.body(self.body)?;
        for f in self.references().features {
            c.feature(f)?;
        }
        Ok(())
    }
}
