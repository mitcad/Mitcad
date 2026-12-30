// SPDX-License-Identifier: MIT
//! The solids of a wing that is no single panel (mitcad#7196): the faces
//! of the evaluated wing (`mitcad_wing::Shell`), placed on the root's plane
//! and sewn. No Boolean operation: the panels of one body share their
//! sections' curves and have no faces between them, and so do both halves
//! at the root.
//!
//! Which bodies there are, their numbers and the faces' names are
//! docs/wings.md's "Identities".

use mitcad_wing::{Cap, Piece, Role, Shell, TipSpec, Wing};

use super::stations::{Half, panel_name};
use super::{SectionId, TipGeometry, WingBodies, WingDef, WingSymmetry, check_solid, region};
use crate::features::face_refs::kernel_error;
use crate::features::{BodyChange, EvalContext, FeatureOutput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, PatchBodySpec, SurfacePatch};
use crate::profile::SketchFrame;
use crate::topo::{FaceName, PanelKey, RoleKey};

/// The body of a mirrored panel or half has this added to its number.
const MIRRORED: u32 = 500_000;
/// The body of a separate wingtip; above every panel's.
const TIP: u32 = 499_000;

/// How far apart the faces' shared edges may lie, mm. They are the same
/// curves, but for the rounding of their planes and of what the kernel fits
/// on them.
const SEWING_TOLERANCE: f64 = 1e-5;

const NOT_CLOSED: &str = "the wing's surfaces do not close into a solid: change the twist, the \
                          chords, the profiles or the wingtip";

/// Faces of the evaluated wing on one side of the root's plane.
struct PlacedShell {
    half: Half,
    shell: Shell,
    /// The plane ends that lie inside the body: another part of it goes on
    /// from there.
    inside: Vec<Role>,
}

/// One body of the wing.
pub(super) struct Part {
    /// Of its [`BodyUid`].
    index: u32,
    shells: Vec<PlacedShell>,
}

/// The bodies the definition asks for, one or more, the first half's first.
/// `geometry`: the wingtip's curves and profile.
pub(super) fn parts(
    values: &WingDef<f64>,
    geometry: Option<&TipGeometry>,
) -> Result<Vec<Part>, String> {
    parts_of(values, &Wing::new(&values.spec_with(geometry)?)?)
}

/// The same with the definition's evaluated wing at hand. One without a
/// wingtip because its curves are not known here has its other parts.
fn parts_of(values: &WingDef<f64>, wing: &Wing) -> Result<Vec<Part>, String> {
    let halves = values.halves();
    let ends_flat = matches!(wing.spec().tip, TipSpec::Flat);
    let separate = values.separate_tip();
    let main = if separate {
        Piece::Panels
    } else {
        Piece::Whole
    };
    let first = |half: Half| if half.mirrored { MIRRORED } else { 0 };
    let mut parts = Vec::new();
    match values.bodies {
        WingBodies::Joined => {
            let shell = wing.shell(main)?;
            let inside = if halves.len() > 1 {
                vec![Role::Root]
            } else {
                Vec::new()
            };
            parts.push(Part {
                index: 0,
                shells: halves
                    .iter()
                    .map(|half| PlacedShell {
                        half: *half,
                        shell: shell.clone(),
                        inside: inside.clone(),
                    })
                    .collect(),
            });
        }
        WingBodies::Halves => {
            let shell = wing.shell(main)?;
            parts.extend(halves.iter().map(|half| Part {
                index: first(*half),
                shells: vec![PlacedShell {
                    half: *half,
                    shell: shell.clone(),
                    inside: Vec::new(),
                }],
            }));
        }
        WingBodies::Panels => {
            let numbers: Vec<u32> = values
                .all_sections()
                .unwrap_or_default()
                .iter()
                .map(|section| section.id.number())
                .collect();
            // The wingtip is a part of the last panel's body.
            let tip = if separate || ends_flat {
                None
            } else {
                Some(wing.shell(Piece::Tip)?)
            };
            for half in &halves {
                for (i, number) in numbers.iter().enumerate() {
                    let mut shells = vec![PlacedShell {
                        half: *half,
                        shell: wing.shell(Piece::Panel(*number))?,
                        inside: Vec::new(),
                    }];
                    if let Some(tip) = tip.as_ref().filter(|_| i + 1 == numbers.len()) {
                        shells[0].inside.push(Role::End(*number));
                        shells.push(PlacedShell {
                            half: *half,
                            shell: tip.clone(),
                            inside: vec![Role::TipBase],
                        });
                    }
                    parts.push(Part {
                        index: first(*half) + number,
                        shells,
                    });
                }
            }
        }
    }
    if separate && !ends_flat {
        let shell = wing.shell(Piece::Tip)?;
        parts.extend(halves.iter().map(|half| Part {
            index: first(*half) + TIP,
            shells: vec![PlacedShell {
                half: *half,
                shell: shell.clone(),
                inside: Vec::new(),
            }],
        }));
    }
    Ok(parts)
}

/// The evaluated wing of values that make a wing's solids, without them.
pub(super) fn checked(
    values: &WingDef<f64>,
    geometry: Option<&TipGeometry>,
) -> Result<Wing, String> {
    let wing = Wing::new(&values.spec_with(geometry)?)?;
    parts_of(values, &wing)?;
    Ok(wing)
}

/// The name of the face `role` of a half.
fn face_name(feature: FeatureUid, role: Role, mirrored: bool) -> FaceName {
    let numbered = |number: u32| {
        Some(if mirrored {
            PanelKey::MirroredPanel(number)
        } else {
            PanelKey::Panel(number)
        })
    };
    let once = mirrored.then_some(PanelKey::Mirrored);
    // The first panel's faces have the names of a wing that has only it.
    let side = |number: u32| {
        if number == SectionId::FIRST.number() {
            once
        } else {
            numbered(number)
        }
    };
    let (name, key) = match role {
        Role::Upper(number) => ("upper", side(number)),
        Role::Lower(number) => ("lower", side(number)),
        Role::TrailingEdge(number) => ("trailing_edge", side(number)),
        Role::Root => ("root", once),
        Role::Tip => ("tip", once),
        Role::Start(number) => ("start", numbered(number)),
        Role::End(number) => ("end", numbered(number)),
        Role::TipUpper => ("wingtip_upper", once),
        Role::TipLower => ("wingtip_lower", once),
        Role::TipTrailingEdge => ("wingtip_trailing_edge", once),
        Role::TipSide => ("wingtip_side", once),
        Role::TipBase => ("wingtip_base", once),
    };
    FaceName::new(feature, name, key.map(RoleKey::Panel))
}

/// A plane end of the wing as a sheet with the face `face`.
fn plane_end<K: Kernel>(
    kernel: &K,
    frame: &SketchFrame,
    half: Half,
    cap: &Cap,
    face: &FaceName,
) -> Result<K::Shape, String> {
    let region = region(cap.outline.clone())?;
    let plane = SketchFrame {
        origin: half.point(frame, cap.origin),
        x_axis: half.direction(frame, cap.x_axis),
        y_axis: half.direction(frame, cap.y_axis),
    };
    let made = FaceName::new(
        face.feature,
        "patch",
        Some(RoleKey::Region(region.key.clone())),
    );
    let sheet = kernel
        .patch_regions(face.feature, &plane, &[region])
        .map_err(kernel_error)?
        .into_iter()
        .next()
        .ok_or(NOT_CLOSED)?;
    // At once: two ends can have outlines of the same key.
    kernel
        .rename_faces(&sheet, "", &[(made, face.clone())])
        .map_err(kernel_error)
}

/// The solid of a part, its root's quarter chord in `frame`'s origin, its
/// faces named after `feature`.
pub(super) fn solid<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    part: &Part,
) -> Result<K::Shape, String> {
    let mut names = Vec::new();
    let mut patches = Vec::new();
    let mut ends = Vec::new();
    let (mut volume, mut tolerance) = (0.0, 0.0);
    for PlacedShell {
        half,
        shell,
        inside,
    } in &part.shells
    {
        volume += shell.volume;
        tolerance += shell.volume_tolerance;
        for patch in &shell.patches {
            let face = face_name(feature, patch.role, half.mirrored);
            names.push(face.clone());
            patches.push(SurfacePatch {
                face,
                u_degree: patch.u_degree,
                v_degree: patch.v_degree,
                nu: patch.nu,
                nv: patch.nv,
                poles: patch
                    .poles
                    .iter()
                    .map(|pole| half.point(frame, *pole))
                    .collect(),
                u_knots: patch.u_knots.clone(),
                u_mults: patch.u_mults.clone(),
                v_knots: patch.v_knots.clone(),
                v_mults: patch.v_mults.clone(),
            });
        }
        for cap in shell.caps.iter().filter(|cap| !inside.contains(&cap.role)) {
            let face = face_name(feature, cap.role, half.mirrored);
            ends.push(plane_end(kernel, frame, *half, cap, &face)?);
            names.push(face);
        }
    }
    let sides = kernel
        .patch_body(&PatchBodySpec {
            patches: &patches,
            closed: ends.is_empty(),
            tolerance: SEWING_TOLERANCE,
            flat_as_planes: false,
        })
        .map_err(kernel_error)?;
    let sewn = if ends.is_empty() {
        sides
    } else {
        let sheets: Vec<&K::Shape> = std::iter::once(&sides).chain(&ends).collect();
        kernel
            .stitch(&sheets, SEWING_TOLERANCE)
            .map_err(kernel_error)?
    };
    let mut solids = kernel.solids(&sewn).map_err(kernel_error)?;
    let shape = solids
        .pop()
        .filter(|_| solids.is_empty())
        .ok_or(NOT_CLOSED)?;
    check_solid(kernel, &shape, names, volume, tolerance, NOT_CLOSED)?;
    Ok(shape)
}

/// The parts as bodies of their own.
pub(super) fn bodies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: &SketchFrame,
    parts: &[Part],
) -> Result<FeatureOutput<K::Shape>, String> {
    let mut shapes = Vec::with_capacity(parts.len());
    let mut output = FeatureOutput::default();
    for part in parts {
        let shape = solid(ctx.kernel, ctx.uid, frame, part)?;
        shapes.push(shape.clone());
        output
            .changes
            .push(BodyChange::Set(BodyUid::new(ctx.uid, part.index), shape));
    }
    // For the preview only.
    output.tool = ctx.kernel.compound(&shapes).ok();
    Ok(output)
}

/// The numbers of the bodies that the definition asks for, as [`parts`]
/// makes them, whether its values make a wing or not.
pub(crate) fn body_numbers<P>(def: &WingDef<P>) -> Vec<u32> {
    let halves: &[u32] = if def.symmetry == WingSymmetry::Both {
        &[0, MIRRORED]
    } else {
        &[0]
    };
    let main = match def.bodies {
        WingBodies::Joined => vec![0],
        WingBodies::Halves => halves.to_vec(),
        WingBodies::Panels => {
            let panels: Vec<u32> = if def.sections.is_empty() {
                vec![SectionId::FIRST.number()]
            } else {
                def.sections.iter().map(|s| s.id.number()).collect()
            };
            halves
                .iter()
                .flat_map(|half| panels.iter().map(move |number| half + number))
                .collect()
        }
    };
    let tips = halves
        .iter()
        .filter(|_| def.separate_tip())
        .map(|half| half + TIP);
    main.into_iter().chain(tips).collect()
}

/// What the body `index` of a wing of several is called, after its feature
/// (`Wing1 Panel 2`, `Wing1 Wingtip (mirrored)`); None for one joined solid,
/// a body as any other.
pub(crate) fn body_name<P>(def: &WingDef<P>, feature: &str, index: u32) -> Option<String> {
    if !def.several_bodies() {
        return None;
    }
    let (number, mirrored) = match index.checked_sub(MIRRORED) {
        Some(number) => (number, " (mirrored)"),
        None => (index, ""),
    };
    let part = match number {
        0 => String::new(),
        TIP => " Wingtip".to_owned(),
        number => {
            let id = SectionId::new(number)?;
            let name = def
                .sections
                .iter()
                .find(|section| section.id == id)
                .and_then(|section| section.name.clone());
            format!(" {}", name.unwrap_or_else(|| panel_name(id)))
        }
    };
    Some(format!("{feature}{part}{mirrored}"))
}
