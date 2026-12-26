// SPDX-License-Identifier: MIT
//! Mirror: bodies, features or faces reflected in a plane. It
//! is a pattern of one copy, element 1 (faces `<mirror>:inst1(<name>)`). A
//! mirrored body is a new body unless `combine` joins it to its original
//! when they touch. A mirrored feature's tool is combined with the bodies
//! again with the feature's operation: with `compute` `adjust` (the default
//! of a mirror made or edited since mitcad#2430) an extrusion whose end
//! depends on bodies (to the next face, up to an object, through all) is
//! rebuilt at the mirrored place, its profile and direction reflected and
//! its end found again there, as a pattern's copies are, and so is a rib or
//! a web To Next or with Extend Ends (mitcad#2431); any other tool,
//! and every tool with `identical` or `optimized`, is reflected as a
//! finished body. A mirror saved without `compute` (a design written
//! before mitcad#2430) reflects every finished tool, as it did, until it is
//! edited ([`MirrorDef::settle_compute`]). A pattern with Adjust whose
//! features include a mirror that rebuilds builds the mirrored tool again
//! at each of its copies too (mitcad#2432).

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::pattern::{
    Combine, ComputeOption, Element, PatternObjects, ScaleAbout, ScaleRule, ScaleSpec,
    add_scale_references, check_combine_any, check_options, check_scale_values, is_center_of_mass,
    map_scale, map_scale_copies, map_scale_groups, map_scales, none, repeat, scale_elements,
};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, OccurrencePath,
    References, is_false,
};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::transform::Transform;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirrorDef<P = ParamId> {
    pub objects: PatternObjects,
    pub plane: GeomRef,
    /// Joins each mirrored body to its original when they touch
    /// (`isCombine` in .f3d designs); bodies only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine: bool,
    /// With `combine`: each image joins every body of the mirror it
    /// touches (the mirrored bodies and the images before it), not only
    /// its original, as a pattern's `combine_any` (mitcad#1006).
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine_any: bool,
    /// How the copies of features are computed, as a pattern's `compute`.
    /// A version flag besides (mitcad#2430): a mirror saved without it (a
    /// design written before) works as `adjust` but reflects every
    /// finished tool, as mirrors did, until it is edited; a mirror of
    /// features added or edited without it gets `adjust`
    /// ([`MirrorDef::settle_compute`], `Document::resolve`), which rebuilds
    /// an extrusion up to an object or through all at the mirrored place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compute: Option<ComputeOption>,
    /// Copies of features act only on the bodies each feature changed
    /// where the feature has no participants of its own (the `.f3d`
    /// import's mirrors, mitcad#74); by default on the feature's
    /// participants, every body without them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub original_bodies: bool,
    /// Scales the image by this factor about its own centre, as a
    /// pattern's `scale` with two elements (FreeCAD's Scaled
    /// transformation after a mirror, mitcad#539).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale: Option<P>,
    /// As a pattern's `scale_groups` (2 at most: the original's and the
    /// image's run, or one run over the copies of patterns among the
    /// features).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_groups: Option<P>,
    /// As a pattern's `scale_copies` (mitcad#542).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_copies: Option<P>,
    /// As a pattern's `scales` (mitcad#542).
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<ScaleRule<P>>,
    /// As a pattern's `scale_center` (mitcad#542).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_center: Option<GeomRef>,
    /// As a pattern's `scale_about` (mitcad#5630).
    #[serde(default, skip_serializing_if = "is_center_of_mass")]
    pub scale_about: ScaleAbout,
    /// As a pattern's `skipped_copies` (mitcad#542).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_copies: Vec<u32>,
    /// A mirror of components' plane picked on another occurrence
    /// (mitcad#3111): the absolute path of the occurrence whose component
    /// the plane is geometry of. Omitted: the mirror's own component.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub plane_occurrence: Option<OccurrencePath>,
    /// As a pattern's `context` (mitcad#3111).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub context: Option<OccurrencePath>,
    /// As a pattern's `released` (mitcad#3657): its copy, released, step
    /// `[1, 0, 0]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<super::component_pattern::ReleasedCopy>,
    /// The images of the fillets and chamfers among the features round
    /// only the edges the images have by their names (mitcad#3108): an
    /// edge between a mirrored feature and a face of another feature that
    /// the image does not touch (at the mirrored place the image stands on
    /// another face) is left out, where by default the edge at its mirrored
    /// place is rounded instead (`dressup_copies.rs`). The `.ipt` import's
    /// mirrors: the file's image of a boss rounded where it meets one side
    /// wall has no rounding where it meets the opposite wall.
    #[serde(default, skip_serializing_if = "is_false")]
    pub edges_by_name: bool,
    /// A mirror of components turns each copy about the plane through the
    /// centre of its component's contents (mitcad#5135), so that the copy
    /// fills the box the mirror image fills. A version flag besides: a
    /// mirror of components saved without it (a design written before)
    /// turns its copies about the component's origin plane, as it did,
    /// until it is edited; one added or edited without it gets `true`
    /// ([`MirrorDef::settle_about_centre`], `Document::resolve`). An
    /// explicit `false` stays. Not used by mirrors of other objects.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub about_centre: Option<bool>,
    /// A mirror of components gives a component symmetric about none of
    /// its own planes a mirrored component of its own (mitcad#5521), so
    /// that its copy is its exact mirror image, not a turned copy. A
    /// version flag: a mirror of components saved without it (a design
    /// written before) keeps its turned copies until it is edited; one
    /// added or edited without it gets `true`
    /// ([`MirrorDef::settle_about_centre`], `Document::resolve`). An
    /// explicit `false` stays. Not used by mirrors of other objects.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub mirror_images: Option<bool>,
    /// The mirrored components it made (mitcad#5521), one per source that
    /// has one: the document keeps them (`document/mirrored_components.rs`;
    /// an edit that leaves them out keeps those of the sources it still
    /// has), and deleting the mirror deletes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrored: Vec<super::component_pattern::MirroredComponent>,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

impl<P> MirrorDef<P> {
    pub const TYPE: &'static str = "mirror";
    pub const BASE_NAME: &'static str = "Mirror";

    /// The compute option it works with: `adjust` when none is stored.
    pub fn compute_option(&self) -> ComputeOption {
        self.compute.unwrap_or_default()
    }

    /// Whether its copies of features are rebuilt where they are reflected
    /// (mitcad#2430): `adjust` stored, as a mirror made or edited since
    /// has it. A mirror saved without `compute` reflects the finished
    /// tools, as mirrors did before.
    pub fn rebuilds_reflected_tools(&self) -> bool {
        self.compute == Some(ComputeOption::Adjust)
    }

    /// Gives a mirror of features made or edited by a command without
    /// `compute` the default, `adjust` (mitcad#2430). Design files are read
    /// without it, so that their mirrors keep the results they had.
    pub(crate) fn settle_compute(&mut self) {
        if matches!(self.objects, PatternObjects::Features { .. }) {
            self.compute.get_or_insert(ComputeOption::Adjust);
        }
    }

    /// Gives a mirror of components added or edited by a command without
    /// `about_centre` the current rule, `true` (mitcad#5135): its copies
    /// turn about the centre of their contents. Design files are read
    /// without it, so that their copies stay where they were; a mirror of
    /// other objects keeps none.
    ///
    /// And `mirror_images` likewise (mitcad#5521): a component symmetric
    /// about none of its own planes gets a mirrored component of its own.
    pub(crate) fn settle_about_centre(&mut self) {
        if matches!(self.objects, PatternObjects::Components { .. }) {
            self.about_centre.get_or_insert(true);
            self.mirror_images.get_or_insert(true);
        } else {
            self.about_centre = None;
            self.mirror_images = None;
            self.mirrored.clear();
        }
    }

    /// Whether its copies of components turn about the centre of their
    /// contents (mitcad#5135): `about_centre` stored `true`.
    pub fn turns_about_centre(&self) -> bool {
        self.about_centre == Some(true)
    }

    /// Whether a component symmetric about none of its own planes gets a
    /// mirrored component of its own (mitcad#5521): `mirror_images` stored
    /// `true`.
    pub fn makes_mirror_images(&self) -> bool {
        self.mirror_images == Some(true)
    }

    map_params! {
        MirrorDef {
            objects: clone,
            plane: clone,
            combine: copy,
            combine_any: copy,
            compute: copy,
            original_bodies: copy,
            scale: with(map_scale),
            scale_groups: with(map_scale_groups),
            scale_copies: with(map_scale_copies),
            scales: with(map_scales),
            scale_center: clone,
            scale_about: copy,
            skipped_copies: clone,
            plane_occurrence: clone,
            context: clone,
            released: clone,
            edges_by_name: copy,
            about_centre: copy,
            mirror_images: copy,
            mirrored: clone,
            marker: phantom,
        }
    }
}

impl MirrorDef {
    /// Its scale options together.
    pub(super) fn scale_spec(&self) -> ScaleSpec<'_> {
        ScaleSpec {
            scale: self.scale,
            groups: self.scale_groups,
            copies: self.scale_copies,
            more: &self.scales,
            center: self.scale_center.as_ref(),
            about: self.scale_about,
        }
    }
}

impl FeatureInfo for MirrorDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.objects.add_references(&mut references);
        self.plane.add_to(&mut references);
        add_scale_references(&self.scale_spec(), &mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Components (mitcad#3111): each mirrored into an occurrence of the
        // same component ([`super::component_pattern::mirrored_placement`]).
        if let PatternObjects::Components { occurrences } = &self.objects {
            super::component_pattern::check_sources(occurrences)?;
            super::component_pattern::check_options(
                self.scale.is_some()
                    || !self.scales.is_empty()
                    || self.scale_center.is_some()
                    || self.scale_about == ScaleAbout::Contact,
                self.combine || self.combine_any,
                !self.skipped_copies.is_empty(),
            )?;
        } else {
            self.objects.check(ctx)?;
            super::component_pattern::check_only_components(
                &self.objects,
                self.context.is_some() || self.plane_occurrence.is_some(),
            )?;
            if !self.mirrored.is_empty() {
                return Err("only a mirror of components makes mirrored components".to_owned());
            }
        }
        if self
            .mirrored
            .iter()
            .any(|m| m.axis > 2 || m.inner.iter().any(|i| i.axis > 2 || i.across > 2))
        {
            return Err("a mirrored component reflects across the X, Y or Z axis".to_owned());
        }
        self.plane.check(ctx, Want::Plane)?;
        check_combine_any(self.combine, self.combine_any)?;
        check_options(
            ctx,
            &self.objects,
            self.combine,
            &self.scale_spec(),
            &self.skipped_copies,
        )
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_scale_values(value, &self.scale_spec())
    }

    fn creates_bodies(&self) -> bool {
        self.objects.creates_bodies()
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::repeating(&self.objects, self.combine)
    }

    fn stored(&self) -> bool {
        // Copies of components are placed again: they depend on the assembly.
        self.objects.creates_bodies()
    }
}

impl<K: Kernel> Evaluate<K> for MirrorDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // Components (mitcad#3111): the plane, also one picked on another
        // occurrence, in this component's coordinates; one copy each.
        if let PatternObjects::Components { occurrences } = &self.objects {
            let frame = super::component_pattern::plane_at(
                ctx,
                &self.plane,
                self.plane_occurrence.as_ref(),
                self.context.as_ref(),
            )?;
            let normal = frame.normal();
            let reflection =
                Transform::mirror(frame.origin, normal).ok_or("the mirror plane has no normal")?;
            ctx.elements = vec![Transform::IDENTITY, reflection];
            return super::component_pattern::place_copies(
                ctx,
                occurrences,
                self.context.as_ref(),
                &[([1, 0, 0], reflection)],
                Some(super::component_pattern::MirrorPlane {
                    normal,
                    about_centre: self.turns_about_centre(),
                    images: self.makes_mirror_images(),
                    mirrored: &self.mirrored,
                }),
                &self.released,
            );
        }
        let frame = ctx.plane(&self.plane)?;
        let reflection = Transform::mirror(frame.origin, frame.normal())
            .ok_or("the mirror plane has no normal")?;
        let (all, scaling) = scale_elements(
            ctx,
            &self.objects,
            &self.scale_spec(),
            vec![Transform::IDENTITY, reflection],
        )?;
        let element = Element {
            index: 1,
            transform: all[1],
            cell: None,
        };
        // Its elements, for patterns of it (patterns of patterns).
        ctx.elements = all;
        repeat(
            ctx,
            &self.objects,
            self.compute_option(),
            self.original_bodies,
            &[element],
            Combine::of(self.combine, self.combine_any),
            scaling.as_ref(),
            &self.skipped_copies,
        )
    }
}
