// SPDX-License-Identifier: MIT
//! Edge stock, skins, joints and control surfaces worked out on the
//! evaluated wing, without a kernel (mitcad#7785), and what they take of
//! the ribs and the spars. [`super::fit`] asks here; the solids are
//! [`super::solids`]'.

use mitcad_wing::checks::{Finding, FindingKind};
use mitcad_wing::controls::{Control, ControlSpec, control, control_findings, rib_beside, rib_end};
use mitcad_wing::edges::{self, EdgePiece, EdgeSection, edge_findings, rods, seated};
use mitcad_wing::envelope::RibOutline;
use mitcad_wing::joints::{Joint, JointPart, joint, joint_findings, joint_of, parted, station};
use mitcad_wing::keys::{BodyOf, PartClass};
use mitcad_wing::layout::{Half, Seat};
use mitcad_wing::openings::{Opening, openings};
use mitcad_wing::skins::{self, SkinPiece};
use mitcad_wing::spars::{Allowances, Member, members};
use mitcad_wing::{
    Boundary, Cutout, CutoutKind, Refusal, RibGroup, RibKey, RibShape, Side, SparSection, SparSpec,
    Wing, WingSpec,
};

use super::built::Grain;
use super::record::{StockForm, StockRecord};
use super::settings::Settings;
use super::{WingStructureDef, ids};

/// Places nearer to each other than this are one, mm.
const SAME: f64 = 1e-6;

/// Less than this of a body in another one is contact, mm.
const TOUCHES: f64 = 0.01;

/// What a body beside the ribs and the spars is called and made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    /// Its number.
    pub body: u32,
    /// `e1:p1`, `k1:p2:upper`, `j1:joiner`, `c1:hinge2:pin`; `:m` on the
    /// mirrored half.
    pub key: String,
    pub name: String,
    pub material: Option<String>,
    pub stock: StockRecord,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeBody {
    pub piece: EdgePiece,
    pub named: Named,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkinBody {
    pub piece: SkinPiece,
    pub named: Named,
}

/// A joiner, a sleeve or a pin.
#[derive(Debug, Clone, PartialEq)]
pub struct JointBody {
    pub joint: u32,
    pub part: JointPart,
    pub member: Member,
    pub named: Named,
}

/// A control surface with its hinges: each one's leaf on the wing, its leaf
/// on the control, and its pin.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlBody {
    pub spec: ControlSpec,
    pub control: Control,
    pub named: Named,
    pub hinges: Vec<[Named; 3]>,
}

/// All of one half that is neither a rib nor a spar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parts {
    pub edges: Vec<EdgeBody>,
    pub skins: Vec<SkinBody>,
    pub joints: Vec<Joint>,
    pub joint_bodies: Vec<JointBody>,
    pub controls: Vec<ControlBody>,
    /// The spars' members as the skins that end at a spar are made with.
    pub guides: Vec<Member>,
    /// Where the wing comes apart, along z from the root.
    pub stations: Vec<f64>,
}

/// What a rib has beside its openings for spars and joints.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RibSeats {
    /// Round stock that the rib goes round: cut from it, not told of.
    pub rods: Vec<Opening>,
    /// The control surfaces whose opening cuts a part of its thickness, by
    /// their place in [`Parts::controls`].
    pub beside: Vec<usize>,
}

fn larger(a: Allowances, b: Allowances) -> Allowances {
    Allowances {
        upper: a.upper.max(b.upper),
        lower: a.lower.max(b.lower),
    }
}

/// The places along z where joints part the wing, and whether one is at the
/// root.
pub fn stations(wing: &Wing, settings: &Settings) -> Result<(Vec<f64>, bool), Refusal> {
    let mut places: Vec<f64> = Vec::new();
    let mut root = false;
    for spec in &settings.built.joints {
        root |= spec.at == Boundary::Root;
        let z = station(wing, spec.at).map_err(|why| Refusal::part(why, 'j', spec.number))?;
        if places.iter().all(|other| (other - z).abs() > SAME) {
            places.push(z);
        }
    }
    places.sort_by(f64::total_cmp);
    Ok((places, root))
}

/// The rib groups with two ribs where the wing comes apart, one for each
/// side.
pub fn groups(wing: &Wing, settings: &Settings) -> Vec<RibGroup> {
    let mut groups = settings.groups.clone();
    for spec in &settings.built.joints {
        let Boundary::Panel(number) = spec.at else {
            continue;
        };
        let panels = wing.panels();
        let next = panels
            .iter()
            .position(|p| p.number == number)
            .and_then(|i| panels.get(i + 1))
            .map(|p| p.number);
        for group in &mut groups {
            let both = group.panels.contains(&number)
                && next.is_some_and(|next| group.panels.contains(&next));
            if both && group.boundary_ribs && !group.doubled.contains(&spec.at) {
                group.doubled.push(spec.at);
            }
        }
    }
    groups
}

/// The spars' members under the skins, and as they are where the wing comes
/// apart.
pub struct Spars {
    /// Of each of the settings' spars.
    pub members: Vec<Vec<Member>>,
    pub guides: Vec<Member>,
}

pub fn spars(wing: &Wing, settings: &Settings, stations: &[f64]) -> Result<Spars, Refusal> {
    let first = settings
        .spars
        .iter()
        .map(|spar| members(wing, &settings.panels, spar, settings.skin))
        .collect::<Result<Vec<_>, _>>()?;
    let guides: Vec<Member> = first.concat();
    let mut out = Vec::with_capacity(first.len());
    for (spar, bodies) in settings.spars.iter().zip(first) {
        let mut skin = settings.skin;
        for member in &bodies {
            skin = larger(skin, allowances_over(wing, settings, &guides, member)?);
        }
        // What lies against the skin moves in under it; what does not is
        // the same again.
        let against = matches!(
            spar.section,
            SparSection::Cap { .. } | SparSection::Web { .. }
        ) || matches!(
            spar.reference,
            mitcad_wing::VerticalReference::Upper | mitcad_wing::VerticalReference::Lower
        );
        let bodies = if against && skin != settings.skin {
            members(wing, &settings.panels, spar, skin)?
        } else {
            bodies
        };
        out.push(parted(wing, bodies, stations)?);
    }
    Ok(Spars {
        members: out,
        guides,
    })
}

/// What the skins and the structure's own allowance take over a member.
pub fn allowances_over(
    wing: &Wing,
    settings: &Settings,
    guides: &[Member],
    member: &Member,
) -> Result<Allowances, Refusal> {
    let skins = &settings.built.skins;
    let own = skins::allowances_over(wing, &settings.panels, skins, guides, member)?;
    Ok(larger(settings.skin, own))
}

/// The stock a spar's member is cut from.
pub fn spar_stock(spar: &SparSpec, member: &Member) -> StockRecord {
    let mut stock = section_stock(spar.section);
    if matches!(spar.section, SparSection::Web { .. }) {
        // As tall as the wing where it goes through.
        let heights = member.runs.iter().flat_map(|run| match run.section {
            mitcad_wing::spars::RunSection::Corners { outer, .. } => outer
                .iter()
                .map(|c| mitcad_vec3::distance(c[0], c[3]))
                .collect::<Vec<_>>(),
            mitcad_wing::spars::RunSection::Round { .. } => Vec::new(),
        });
        stock.width = heights.fold(None, |most: Option<f64>, h| {
            Some(most.map_or(h, |m| m.max(h)))
        });
        stock.flat = member.runs.len() == 1 && !member.swept;
    }
    stock.length = Some(member.length());
    stock.end_angles = Some(member.end_angles());
    stock.grain = Some(Grain::Span);
    stock
}

fn section_stock(section: SparSection) -> StockRecord {
    match section {
        SparSection::Rod { diameter } => StockRecord {
            diameter: Some(diameter),
            ..StockRecord::new(StockForm::Rod)
        },
        SparSection::Tube { diameter, wall } => StockRecord {
            diameter: Some(diameter),
            wall: Some(wall),
            ..StockRecord::new(StockForm::Tube)
        },
        SparSection::Rectangle { width, height } => StockRecord {
            width: Some(width),
            height: Some(height),
            ..StockRecord::new(StockForm::Bar)
        },
        SparSection::RectangularTube {
            width,
            height,
            wall,
        } => StockRecord {
            width: Some(width),
            height: Some(height),
            wall: Some(wall),
            ..StockRecord::new(StockForm::RectangularTube)
        },
        SparSection::Cap {
            width, thickness, ..
        } => StockRecord {
            width: Some(width),
            height: Some(thickness),
            ..StockRecord::new(StockForm::Bar)
        },
        SparSection::Web { thickness, .. } => StockRecord {
            thickness: Some(thickness),
            ..StockRecord::new(StockForm::Sheet)
        },
    }
}

/// The stock of a rib: a sheet as large as its outline.
pub fn rib_stock(shape: &RibShape, outline: &RibOutline, grain: Option<Grain>) -> StockRecord {
    let [low, high] = mitcad_wing::lightening::bounds(&outline.segments);
    StockRecord {
        thickness: Some(shape.thickness),
        length: Some(high[0] - low[0]),
        width: Some(high[1] - low[1]),
        grain: Some(grain.unwrap_or(Grain::Chord)),
        flat: shape.mode == mitcad_wing::RibMode::Flat,
        ..StockRecord::new(StockForm::Sheet)
    }
}

struct Naming<'a> {
    spec: &'a WingSpec,
    half: Half,
}

impl Naming<'_> {
    fn body(&self, class: PartClass, [number, panel, piece]: [u32; 3]) -> Result<u32, Refusal> {
        BodyOf::Part {
            class,
            number,
            panel,
            piece,
            mirrored: self.half.mirrored,
        }
        .number()
        .map_err(|why| Refusal::part(why, class.letter(), number))
    }

    fn name(&self, name: &str) -> String {
        if self.half.mirrored {
            format!("{name} (mirrored)")
        } else {
            name.to_owned()
        }
    }

    fn key(&self, key: String) -> String {
        if self.half.mirrored {
            format!("{key}:m")
        } else {
            key
        }
    }

    fn panel(&self, number: u32) -> &str {
        self.spec
            .panels
            .iter()
            .find(|p| p.number == number)
            .map_or("", |p| p.name.as_str())
    }
}

/// Works the parts out on one half; the ribs and the spars' openings are
/// [`super::fit`]'s. `members`: the spars' as they are made.
pub fn parts<P>(
    wing: &Wing,
    spec: &WingSpec,
    def: &WingStructureDef<P>,
    settings: &Settings,
    half: Half,
    (stations, guides): (&[f64], &[Member]),
    members: &[Member],
) -> Result<(Parts, Vec<Finding>), Refusal> {
    let naming = Naming { spec, half };
    let mut out = Parts {
        guides: guides.to_vec(),
        stations: stations.to_vec(),
        ..Parts::default()
    };
    let mut findings = Vec::new();
    edge_bodies(wing, def, settings, &naming, &mut out)?;
    let pieces: Vec<EdgePiece> = out.edges.iter().map(|one| one.piece.clone()).collect();
    let whole = skins::allowances(
        wing,
        &settings.panels,
        &settings.built.skins,
        [0.0, wing.half_span()],
    )?;
    findings.extend(edge_findings(
        wing,
        &settings.built.edges,
        &pieces,
        members,
        whole,
    )?);
    skin_bodies(wing, def, settings, &naming, &mut out)?;
    findings.extend(skins::skin_findings(
        wing,
        &settings.panels,
        &settings.built.skins,
        guides,
    )?);
    joint_bodies(wing, def, settings, &naming, &mut out)?;
    for (own, made) in settings.built.joints.iter().zip(&out.joints) {
        findings.extend(joint_findings(
            wing,
            settings.skin,
            own,
            made,
            members,
            &out.joints,
        ));
    }
    control_bodies(wing, def, settings, &naming, &mut out)?;
    let mut in_the_way: Vec<Member> = members.to_vec();
    in_the_way.extend(
        out.joints
            .iter()
            .flat_map(|joint| &joint.parts)
            .map(|(_, member)| member.clone()),
    );
    for one in &out.controls {
        findings.extend(control_findings(
            wing,
            &one.spec,
            &one.control,
            &in_the_way,
        )?);
    }
    for (i, a) in out.controls.iter().enumerate() {
        for b in &out.controls[..i] {
            let shared =
                a.control.span[1].min(b.control.span[1]) - a.control.span[0].max(b.control.span[0]);
            if shared > TOUCHES {
                findings.push(Finding {
                    kind: FindingKind::ControlTravel,
                    rib: None,
                    spars: Vec::new(),
                    parts: vec![('c', a.spec.number), ('c', b.spec.number)],
                    message: "Two control surfaces lie in the same place: let one end where the \
                              other starts."
                        .to_owned(),
                    points: vec![a.control.axis[0]],
                    amount: Some(shared),
                });
            }
        }
    }
    Ok((out, findings))
}

fn edge_bodies<P>(
    wing: &Wing,
    def: &WingStructureDef<P>,
    settings: &Settings,
    naming: &Naming<'_>,
    out: &mut Parts,
) -> Result<(), Refusal> {
    for (spec, own) in settings.built.edges.iter().zip(&def.edges) {
        let about = |why: String| Refusal::edge(why, spec.number);
        let span = spec.span(wing).map_err(about)?;
        let mut found: Vec<EdgePiece> = Vec::new();
        for panel in wing.panels() {
            let ends = [span[0].max(panel.start), span[1].min(panel.end)];
            if !settings.panels.contains(&panel.number) || ends[1] - ends[0] < 0.02 {
                continue;
            }
            // Under the sheeting of its own panel.
            let skin = skins::allowances(wing, &settings.panels, &settings.built.skins, ends)?;
            found.extend(edges::pieces(wing, &[panel.number], spec, skin)?);
        }
        if found.is_empty() {
            return Err(about(
                "edge stock lies outside the panels of the wing structure".to_owned(),
            ));
        }
        let several = found.len() > 1;
        for piece in found {
            let name = ids::edge_name(own);
            let name = if several {
                format!("{name} {}", naming.panel(piece.panel))
            } else {
                name.to_owned()
            };
            let form = match spec.section {
                EdgeSection::Rectangle { .. } => StockForm::Bar,
                EdgeSection::Round { .. } => StockForm::Rod,
                EdgeSection::Fitted { .. } | EdgeSection::Sketch { .. } => StockForm::Block,
            };
            let [width, height] = piece.blank;
            out.edges.push(EdgeBody {
                named: Named {
                    body: naming.body(PartClass::Edge, [spec.number, piece.panel, 0])?,
                    key: naming.key(format!("e{}:p{}", spec.number, piece.panel)),
                    name: naming.name(&name),
                    material: own.material.clone(),
                    stock: StockRecord {
                        diameter: (form == StockForm::Rod).then_some(width),
                        width: (form != StockForm::Rod).then_some(width),
                        height: (form != StockForm::Rod).then_some(height),
                        length: Some(piece.length),
                        end_angles: Some(piece.end_angles),
                        grain: Some(own.grain.unwrap_or(Grain::Span)),
                        ..StockRecord::new(form)
                    },
                },
                piece,
            });
        }
    }
    Ok(())
}

fn skin_bodies<P>(
    wing: &Wing,
    def: &WingStructureDef<P>,
    settings: &Settings,
    naming: &Naming<'_>,
    out: &mut Parts,
) -> Result<(), Refusal> {
    for (spec, own) in settings.built.skins.iter().zip(&def.skins) {
        let all = (&settings.panels[..], &settings.built.skins[..]);
        let pieces = skins::pieces(wing, all, spec, &out.guides, &out.stations)?;
        let panels: std::collections::BTreeSet<u32> = pieces.iter().map(|p| p.panel).collect();
        for piece in pieces {
            let (side, letter, place) = match piece.side {
                None => ("", "", 0),
                Some(Side::Upper) => (" Upper", ":upper", 1),
                Some(Side::Lower) => (" Lower", ":lower", 2),
            };
            let mut name = format!("{}{side}", ids::skin_name(own));
            if panels.len() > 1 {
                name = format!("{name} {}", naming.panel(piece.panel));
            }
            let thickness = match piece.side {
                Some(Side::Lower) => spec.lower,
                Some(Side::Upper) => spec.upper,
                None => spec.upper.max(spec.lower),
            };
            let form = if spec.shell.is_some() {
                StockForm::Shell
            } else {
                StockForm::Sheet
            };
            out.skins.push(SkinBody {
                named: Named {
                    body: naming.body(PartClass::Skin, [spec.number, piece.panel, place])?,
                    key: naming.key(format!("k{}:p{}{letter}", spec.number, piece.panel)),
                    name: naming.name(&name),
                    material: own.material.clone(),
                    stock: StockRecord {
                        thickness: Some(thickness),
                        length: Some(piece.to - piece.from),
                        grain: (form == StockForm::Sheet).then(|| own.grain.unwrap_or(Grain::Span)),
                        ..StockRecord::new(form)
                    },
                },
                piece,
            });
        }
    }
    Ok(())
}

fn joint_bodies<P>(
    wing: &Wing,
    def: &WingStructureDef<P>,
    settings: &Settings,
    naming: &Naming<'_>,
    out: &mut Parts,
) -> Result<(), Refusal> {
    for (spec, own) in settings.built.joints.iter().zip(&def.joints) {
        let made = joint(wing, spec, naming.half)?;
        let name = ids::joint_name(own);
        for (part, member) in &made.parts {
            // The one joiner of both halves is the first half's; a sleeve is
            // each half's own.
            let one = matches!(part, JointPart::Joiner | JointPart::Pin(_));
            if one && made.shared && naming.half.mirrored {
                continue;
            }
            let (name, key, material) = match part {
                JointPart::Joiner => (name.to_owned(), "joiner".to_owned(), &own.material),
                JointPart::InnerSleeve => (
                    format!("{name} Inner Sleeve"),
                    "inner_sleeve".to_owned(),
                    &own.sleeve_material,
                ),
                JointPart::OuterSleeve => (
                    format!("{name} Outer Sleeve"),
                    "outer_sleeve".to_owned(),
                    &own.sleeve_material,
                ),
                JointPart::Pin(n) => (
                    format!("{name} Pin {n}"),
                    format!("pin{n}"),
                    &own.pin_material,
                ),
            };
            let mut stock = match part {
                JointPart::Joiner => section_stock(spec.section),
                JointPart::Pin(n) => StockRecord {
                    diameter: spec.pins.get(*n as usize - 1).map(|pin| pin.diameter),
                    ..StockRecord::new(StockForm::Rod)
                },
                JointPart::InnerSleeve | JointPart::OuterSleeve => sleeve_stock(spec),
            };
            stock.length = Some(member.length());
            stock.end_angles = Some(member.end_angles());
            out.joint_bodies.push(JointBody {
                joint: spec.number,
                part: *part,
                member: member.clone(),
                named: Named {
                    body: naming.body(PartClass::Joint, [spec.number, 0, part.piece()])?,
                    key: naming.key(format!("j{}:{key}", spec.number)),
                    name: naming.name(&name),
                    material: material.clone(),
                    stock,
                },
            });
        }
        out.joints.push(made);
    }
    Ok(())
}

/// The tube round a joiner.
fn sleeve_stock(spec: &mitcad_wing::joints::JointSpec) -> StockRecord {
    let wall = spec.sleeve.unwrap_or(0.0);
    let more = 2.0 * (spec.clearance + wall);
    match spec.section {
        SparSection::Rod { diameter } | SparSection::Tube { diameter, .. } => StockRecord {
            diameter: Some(diameter + more),
            wall: Some(wall),
            ..StockRecord::new(StockForm::Tube)
        },
        SparSection::Rectangle { width, height }
        | SparSection::RectangularTube { width, height, .. } => StockRecord {
            width: Some(width + more),
            height: Some(height + more),
            wall: Some(wall),
            ..StockRecord::new(StockForm::RectangularTube)
        },
        // Neither is a joiner's.
        SparSection::Cap { .. } | SparSection::Web { .. } => StockRecord::new(StockForm::Tube),
    }
}

fn control_bodies<P>(
    wing: &Wing,
    def: &WingStructureDef<P>,
    settings: &Settings,
    naming: &Naming<'_>,
    out: &mut Parts,
) -> Result<(), Refusal> {
    for (spec, own) in settings.built.controls.iter().zip(&def.controls) {
        let made = control(wing, spec)?;
        let name = ids::control_name(own);
        let number = spec.number;
        let mut hinges = Vec::with_capacity(made.hinges.len());
        for i in 0..made.hinges.len() as u32 {
            let one = |k: u32, what: &str, key: &str| -> Result<Named, Refusal> {
                Ok(Named {
                    body: naming.body(PartClass::Control, [number, made.panel, 1 + 3 * i + k])?,
                    key: naming.key(format!("c{number}:hinge{}:{key}", i + 1)),
                    name: naming.name(&format!("{name} Hinge {} {what}", i + 1)),
                    material: own.hinge_material.clone(),
                    stock: StockRecord::new(StockForm::Hardware),
                })
            };
            hinges.push([
                one(0, "Wing Leaf", "wing")?,
                one(1, "Surface Leaf", "surface")?,
                one(2, "Pin", "pin")?,
            ]);
        }
        let length = mitcad_vec3::distance(made.axis[0], made.axis[1]) - 2.0 * spec.end_clearance;
        out.controls.push(ControlBody {
            spec: spec.clone(),
            named: Named {
                body: naming.body(PartClass::Control, [number, made.panel, 0])?,
                key: naming.key(format!("c{number}")),
                name: naming.name(name),
                material: own.material.clone(),
                stock: StockRecord {
                    length: Some(length),
                    grain: Some(Grain::Span),
                    ..StockRecord::new(StockForm::Block)
                },
            },
            control: made,
            hinges,
        });
    }
    Ok(())
}

/// The shape a rib has under the skins, behind and in front of the edge
/// stock and in front of a control surface: each takes the larger of what is
/// given by hand and what it needs.
pub fn rib_shape(
    wing: &Wing,
    settings: &Settings,
    parts: &Parts,
    key: RibKey,
    seat: &Seat,
    given: &RibShape,
    findings: &mut Vec<Finding>,
) -> Result<(RibShape, RibSeats), Refusal> {
    let built = &settings.built;
    let mut shape = *given;
    let half = 0.5 * seat.thickness;
    let span = [seat.at[2] - half, seat.at[2] + half];
    let skin = skins::allowances(wing, &settings.panels, &built.skins, span)?;
    let own = Allowances {
        upper: shape.upper_allowance,
        lower: shape.lower_allowance,
    };
    findings.extend(skins::gap(key, seat, own, skin));
    let most = larger(own, skin);
    (shape.upper_allowance, shape.lower_allowance) = (most.upper, most.lower);
    shape = seated(wing, seat, &shape, &built.edges)?;
    let mut seats = RibSeats::default();
    let chord = wing.placement(seat.at[2]).chord;
    for (i, one) in parts.controls.iter().enumerate() {
        if let Some(needed) = rib_end(wing, seat, &one.control, one.spec.gap) {
            let given = (1.0 - shape.chord_end_ratio) * chord + shape.clearance;
            shape.trailing_edge_setback = shape.trailing_edge_setback.max(needed - given);
        } else if rib_beside(seat, &one.control) {
            seats.beside.push(i);
        }
    }
    for z in &parts.stations {
        if *z > span[0] + TOUCHES && *z < span[1] - TOUCHES {
            findings.push(Finding {
                kind: FindingKind::JoinerFit,
                rib: Some(key),
                spars: Vec::new(),
                parts: Vec::new(),
                message: "A rib lies across a detachable joint: move it, or let the panels meet \
                          with a rib on each side."
                    .to_owned(),
                points: vec![seat.at],
                amount: None,
            });
        }
    }
    for one in parts.skins.iter() {
        let Some(hollow) = &one.piece.hollow else {
            continue;
        };
        let inside = [
            hollow.faces[0].plane.origin[2],
            hollow.faces[1].plane.origin[2],
        ];
        for wall in [[one.piece.from, inside[0]], [inside[1], one.piece.to]] {
            if span[0] < wall[1] - TOUCHES && span[1] > wall[0] + TOUCHES {
                findings.push(Finding {
                    kind: FindingKind::SkinFit,
                    rib: Some(key),
                    spars: Vec::new(),
                    parts: vec![('k', one.piece.skin)],
                    message: "A rib lies in the end wall of a hollow shell: leave the rib out or \
                              move it."
                        .to_owned(),
                    points: vec![seat.at],
                    amount: Some(wall[1].min(span[1]) - wall[0].max(span[0])),
                });
            }
        }
    }
    Ok((shape, seats))
}

/// The openings of a rib for the spars' members and the joints' parts, and
/// its notches round rods.
pub fn rib_openings(
    settings: &Settings,
    parts: &Parts,
    (seat, outline, shape): (&Seat, &RibOutline, &RibShape),
    members: &[Member],
    cutout: &dyn Fn(u32) -> Cutout,
    seats: &mut RibSeats,
) -> Result<Vec<Opening>, Refusal> {
    let sockets: Vec<&(Member, f64)> = parts.joints.iter().flat_map(|j| &j.sockets).collect();
    let mut through = members.to_vec();
    through.extend(sockets.iter().map(|(member, _)| member.clone()));
    let own = |number: u32| -> Cutout {
        match sockets.iter().find(|(member, _)| member.spar == number) {
            Some((_, clearance)) => Cutout {
                kind: CutoutKind::Hole,
                clearance: *clearance,
            },
            None => cutout(number),
        }
    };
    let found = openings(seat, outline, shape.mode, &through, &own).map_err(of_joint)?;
    let pieces: Vec<EdgePiece> = parts.edges.iter().map(|one| one.piece.clone()).collect();
    let bars = rods(&settings.built.edges, &pieces);
    if !bars.is_empty() {
        let round = |number: u32| Cutout {
            kind: CutoutKind::Hole,
            clearance: settings
                .built
                .edges
                .iter()
                .find(|spec| spec.number == number)
                .map_or(0.0, |spec| spec.clearance),
        };
        seats.rods = openings(seat, outline, shape.mode, &bars, &round).map_err(of_edge)?;
    }
    Ok(found)
}

/// A refusal about a joint's member is about the joint.
fn of_joint(mut why: Refusal) -> Refusal {
    let joints: Vec<u32> = why.spars.iter().filter_map(|n| joint_of(*n)).collect();
    why.spars.retain(|n| joint_of(*n).is_none());
    joints
        .into_iter()
        .fold(why, |why, number| Refusal::part(why, 'j', number))
}

/// A refusal about a rod's member is about the edge stock.
fn of_edge(mut why: Refusal) -> Refusal {
    let edges = std::mem::take(&mut why.spars);
    edges.into_iter().fold(why, Refusal::edge)
}

/// The parts of a rib's chord that the hinges of a control surface behind it
/// take: they stay whole.
pub fn hinge_ranges(parts: &Parts, seat: &Seat, outline: &RibOutline) -> Vec<[f64; 2]> {
    let [low, high] = mitcad_wing::lightening::bounds(&outline.segments);
    let long = high[0] - low[0];
    let half = 0.5 * seat.thickness;
    let mut out = Vec::new();
    for one in &parts.controls {
        let Some(size) = &one.spec.hinges else {
            continue;
        };
        for hinge in &one.control.hinges {
            let near = (hinge.at[2] - seat.at[2]).abs() < 0.5 * size.width + size.clearance + half;
            if !near {
                continue;
            }
            let at = seat.plane.coordinates(hinge.at)[0] - size.leaf - size.clearance;
            let share = ((at - low[0]) / long).clamp(0.0, 1.0);
            if share < 1.0 {
                out.push([share, 1.0]);
            }
        }
    }
    out
}
