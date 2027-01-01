// SPDX-License-Identifier: MIT
#pragma once

// The feature commands of the SOLID tab (U4), made by the family files and
// registered in menu order by registerCreateCommands and
// registerModifyCommands (Commands.hpp).

#include <utility>

#include <QJsonObject>
#include <QVector>

#include "../framework/Command.hpp"

namespace mitcad {
class DocumentHost;
}

namespace mitcad::cmd {

// ExtrudeCommands.cpp
CommandDef extrudeCommand(const CommandContext& context);
CommandDef revolveCommand(const CommandContext& context);

// SweepCommands.cpp
CommandDef sweepCommand(const CommandContext& context);
CommandDef loftCommand(const CommandContext& context);
CommandDef ribCommand(const CommandContext& context);
CommandDef webCommand(const CommandContext& context);
CommandDef coilCommand(const CommandContext& context);
CommandDef pipeCommand(const CommandContext& context);
CommandDef helixCommand(const CommandContext& context);
// Intersection Curve: a 3D curve from two sketches, a path (mitcad#1405).
CommandDef intersectionCurveCommand(const CommandContext& context);
// Projected Curve: a sketch's curves projected onto faces, a path
// (mitcad#4962).
CommandDef projectedCurveCommand(const CommandContext& context);
// Helix Curve: a helical 3D curve about an axis, a path (mitcad#1777).
CommandDef helixCurveCommand(const CommandContext& context);
// Helix's sizes, shared by Surface Helix (mitcad#1797): the Type (a size
// pair), Revolutions, Height and Pitch inputs and Growth, with the texts
// the values start with and the tooltips that name what rises.
struct HelixSizeTexts {
  QString revolutions;
  QString height;
  QString pitch;
  QString heightTooltip;
  QString growthTooltip;
};
QVector<InputDef> helixSizeInputs(const HelixSizeTexts& texts);
// The definition's pitch and revolutions from the size pair: a height goes
// in as their ratio ("30 mm / 10 mm" turns, "30 mm / 3" a pitch).
void addHelixSizes(QJsonObject& definition, const CommandState& state);
// The size pair, its values and the growth back from a definition.
void loadHelixSizes(const QJsonObject& feature, CommandState& state, const CommandContext& context);
// The turns and the pitch the inputs give (for the log).
std::pair<double, double> helixTurnsAndPitch(const CommandState& state);
// Whether the Growth is anything but a plain zero.
bool helixHasGrowth(const CommandState& state);
// Helix's flat ends, shared by Surface Helix (mitcad#1798): Flat Start,
// Start Transition, End Transition and Flat End, angles of zero by default.
QVector<InputDef> helixEndInputs();
// The definition's `start` and `end` (`flat_angle`, `transition_angle`)
// for each end whose flat part or transition is not a plain zero.
void addHelixEnds(QJsonObject& definition, const CommandState& state);
// The flat ends' angles back from a definition, as their expressions.
void loadHelixEnds(const QJsonObject& feature, CommandState& state, const CommandContext& context);
// Whether either end has a flat part or a transition.
bool helixHasEnds(const CommandState& state);

// HoleCommands.cpp
CommandDef holeCommand(const CommandContext& context);
CommandDef threadCommand(const CommandContext& context);

// PrimitiveCommands.cpp
CommandDef newComponentCommand(const CommandContext& context);
CommandDef boxCommand(const CommandContext& context);
CommandDef cylinderCommand(const CommandContext& context);
CommandDef sphereCommand(const CommandContext& context);
CommandDef torusCommand(const CommandContext& context);
CommandDef coneCommand(const CommandContext& context);

// PatternCommands.cpp
CommandDef rectangularPatternCommand(const CommandContext& context);
CommandDef circularPatternCommand(const CommandContext& context);
CommandDef pathPatternCommand(const CommandContext& context);
// PointPatternCommands.cpp
CommandDef pointPatternCommand(const CommandContext& context);
CommandDef mirrorCommand(const CommandContext& context);
// TablePatternCommands.cpp (mitcad#2691)
CommandDef tablePatternCommand(const CommandContext& context);

// FilletCommands.cpp
CommandDef pressPullCommand(const CommandContext& context);
CommandDef filletCommand(const CommandContext& context);
CommandDef chamferCommand(const CommandContext& context);

// FaceCommands.cpp
CommandDef shellCommand(const CommandContext& context);
CommandDef draftCommand(const CommandContext& context);
CommandDef offsetFaceCommand(const CommandContext& context);
CommandDef replaceFaceCommand(const CommandContext& context);
CommandDef splitFaceCommand(const CommandContext& context);
CommandDef splitBodyCommand(const CommandContext& context);
CommandDef deleteFaceCommand(const CommandContext& context);

// MoveCommands.cpp
CommandDef scaleCommand(const CommandContext& context);
CommandDef combineCommand(const CommandContext& context);
CommandDef moveCommand(const CommandContext& context);
CommandDef alignCommand(const CommandContext& context);

// MaterialCommands.cpp (mitcad#1059): the Material and Appearance tools.
CommandDef appearanceCommand(const CommandContext& context);
CommandDef materialCommand(const CommandContext& context);

// JointCommands.cpp (mitcad#55)
CommandDef jointCommand(const CommandContext& context);
CommandDef asBuiltJointCommand(const CommandContext& context);
CommandDef jointOriginCommand(const CommandContext& context);
CommandDef rigidGroupCommand(const CommandContext& context);
CommandDef driveJointCommand(const CommandContext& context);
// Assembly constraints (mitcad#148): Constraint Set.
CommandDef constraintCommand(const CommandContext& context);
// One assembly constraint at a time (mitcad#2293): Constraint.
CommandDef singleConstraintCommand(const CommandContext& context);
// Contact sets (mitcad#454).
CommandDef contactSetCommand(const CommandContext& context);
// Motion links (mitcad#466).
CommandDef motionLinkCommand(const CommandContext& context);
// EmbossCommands.cpp (mitcad#458)
CommandDef embossCommand(const CommandContext& context);

// PlasticCommands.cpp (mitcad#459)
CommandDef plasticCommand(const CommandContext& context);

// GearCommands.cpp (mitcad#472): `host` links the joints of meshed gears.
CommandDef gearCommand(const CommandContext& context, DocumentHost& host);

// MoveCommands.cpp (mitcad#531): Move Face, faces of a body moved rigidly.
CommandDef moveFaceCommand(const CommandContext& context);

// PulleyCommands.cpp (mitcad#562): timing belt pulleys and idlers.
CommandDef pulleyCommand(const CommandContext& context);

// BearingCommands.cpp (mitcad#577): printable bearings.
CommandDef bearingCommand(const CommandContext& context);

// DriveCommands.cpp (mitcad#656): Gear Pair and Belt Drive, both parts of
// a ratio between two picked axes. GearCommands.cpp links a meshed gear's
// joint to its mate's once the model is idle (`editing` the gear, the
// newest one when empty).
CommandDef gearPairCommand(const CommandContext& context, DocumentHost& host);
CommandDef beltDriveCommand(const CommandContext& context);
void linkLater(DocumentHost& host, const QString& editing);

// DogboneCommands.cpp (mitcad#1011): relief cuts at inside corners.
CommandDef dogboneCommand(const CommandContext& context);
// MortiseTenonCommands.cpp (mitcad#1012): a tenon on one body's end face
// and its mortise in another body.
CommandDef mortiseTenonCommand(const CommandContext& context);
// ConvertMeshCommands.cpp (mitcad#1082): a mesh body made a solid, faceted
// or analytic.
CommandDef convertMeshCommand(const CommandContext& context);
// EnvelopeCommands.cpp (mitcad#1276): a light outer skin of a component,
// an occurrence or bodies.
CommandDef envelopeCommand(const CommandContext& context);
// FormCommands.cpp (mitcad#1757): a Form, a body whose surface is the
// smooth limit surface of a control cage started from a box, a cylinder, a
// sphere, a plane or a planar face; Edit Form changes its cage
// (registerFormEditCommand).
CommandDef formCommand(const CommandContext& context);
// FillCavityCommands.cpp (mitcad#1818): a closed pocket of a body filled
// up to a plane.
CommandDef fillCavityCommand(const CommandContext& context);

// FlexCommands.cpp (mitcad#1713): a flexible item laid through the model.
CommandDef flexCommand(const CommandContext& context, DocumentHost& host);

// PanelizeCommands.cpp (mitcad#2005): a body's planar faces split off as
// panels of one thickness, step by step.
CommandDef panelizeCommand(const CommandContext& context);
// MeshToolsCommands.cpp (mitcad#1871): mesh tools for reverse engineering,
// the sections of a mesh body into sketches and the mesh edits.
CommandDef meshSectionCommand(const CommandContext& context);
CommandDef meshRepairCommand(const CommandContext& context);
CommandDef meshDecimateCommand(const CommandContext& context);
CommandDef meshRemoveCommand(const CommandContext& context);
CommandDef meshSegmentCommand(const CommandContext& context);
CommandDef meshFitSurfaceCommand(const CommandContext& context);

// BoundaryFillCommands.cpp (mitcad#2149): the space solids, surfaces and
// planes close off filled, its cells clicked in the view.
CommandDef boundaryFillCommand(const CommandContext& context);

// CellGridCommands.cpp (mitcad#2238): sketch profiles filled with cells of
// one shape and cut from bodies in one operation.
CommandDef cellGridCommand(const CommandContext& context);

// ExplodeCommands.cpp (mitcad#2113): a step of an explode view, made or
// edited from the Explode panel.
CommandDef explodeStepCommand(const CommandContext& context);

// SweepCommands.cpp (mitcad#2522): Isoparametric Curve, a face's u or v
// curve as a 3D curve that follows the face.
CommandDef isoparametricCurveCommand(const CommandContext& context);
// MeshShapeCommands.cpp (mitcad#2515): mesh tools that change a mesh's
// shape, each a feature making new mesh bodies.
CommandDef meshSmoothCommand(const CommandContext& context);
CommandDef meshCombineCommand(const CommandContext& context);
CommandDef meshOffsetCommand(const CommandContext& context);
CommandDef meshAlignCommand(const CommandContext& context);
CommandDef meshPlaneCutCommand(const CommandContext& context);

// WoodJointCommands.cpp (mitcad#2604): Wood Joint in the Build tab's Connect
// group, a woodworking joint between two parts chosen by its Type.
CommandDef woodJointCommand(const CommandContext& context);

// SplitForBedCommands.cpp (mitcad#2691): Split for Print Bed on 3D Print's
// Prepare group, a body cut into pieces that fit the printer's bed.
CommandDef splitForBedCommand(const CommandContext& context);
// ShaftSplineCommands.cpp (mitcad#2646): Shaft Spline in Solid › Create ›
// Machine Elements, a spline cut into a shaft or a bore by its standard,
// or a bore's spline mating a shaft's.
CommandDef shaftSplineCommand(const CommandContext& context);
// ShaftGrooveCommands.cpp (mitcad#6397): Shaft Groove after it, a retaining
// ring's groove or a keyway cut to the size of the shaft or the bore.
CommandDef shaftGrooveCommand(const CommandContext& context);
// MidsurfaceCommands.cpp (mitcad#2643): Midsurface in the Surface tab's
// Create group, the mid-surface of a thin-walled solid as a surface body.
CommandDef midsurfaceCommand(const CommandContext& context);
// WeldCommands.cpp (mitcad#2644): Weld in the Build tab's Connect group, a
// fillet, groove, spot or stake weld between two parts in the 3D model.
CommandDef weldCommand(const CommandContext& context);
// KerfCutsCommands.cpp (mitcad/Mitcad#964): Kerf Cuts in the Solid tab's
// Modify group, kerfs cut into a board so that it bends to a radius.
CommandDef kerfCutsCommand(const CommandContext& context);
// BendBoardCommands.cpp: Bend Board in the Solid tab's Modify group, right
// after Kerf Cuts, bends a board the Kerf Cuts cut around each kerf.
CommandDef bendBoardCommand(const CommandContext& context);
// BoardSwitchCommands.cpp: Flatten Board and Bend Again in the Solid tab's
// Modify group, right after Bend Board, actions that switch the bent board
// `selection` is on (or the only one there is) to its other shape.
CommandDef flattenBoardCommand(const CommandContext& context, DocumentHost& host,
                               std::function<Selection()> selection);
CommandDef bendAgainCommand(const CommandContext& context, DocumentHost& host,
                            std::function<Selection()> selection);
// LivingHingeCommand.cpp (mitcad#7214): Living Hinge in the Solid tab's
// Modify group, right after Bend Again, staggered slits cut through a flat
// plate inside sketch profiles.
CommandDef livingHingeCommand(const CommandContext& context);

// CaseworkCommand.cpp (mitcad#2604): Casework in the Build tab's Profile
// group, a cabinet, a box or a drawer of wooden panels joined by Wood
// Joints, made by the model's add_casework.
CommandDef caseworkCommand(const CommandContext& context);

// SweepCommands.cpp (mitcad#3116): Blend Curve in the Solid tab's Create
// group, Curves submenu, a 3D curve between the ends of two sketch curves.
CommandDef blendCurveCommand(const CommandContext& context);

// SweepCommands.cpp (mitcad#3222): 3D Equation Curve in the Solid tab's
// Create group, Curves submenu, a 3D curve of formulas x(t), y(t), z(t).
CommandDef equationCurve3dCommand(const CommandContext& context);

// RouterEdgeCommand.cpp (mitcad#2604, step 6): Router Edge in the Solid
// tab's Modify group beside Fillet and Chamfer, a router bit's profile
// along edges of a face or a groove along a path on it.
CommandDef routerEdgeCommand(const CommandContext& context);
// MoveCommands.cpp (mitcad#3494): Pose Component in the Assembly tab's
// Assemble group, Move/Copy's panel and handles on components, posing them
// for the session without a timeline feature (the model's pose_by_move).
CommandDef poseCommand(const CommandContext& context);
// JointCommands.cpp (mitcad#3395): Capture Position and Show Position in
// the Assembly tab's Assemble group, the saved Positions of an assembly
// that Project and Intersect see other components' geometry in.
CommandDef capturePositionCommand(const CommandContext& context);
CommandDef showPositionCommand(const CommandContext& context);

// SweepCommands.cpp (mitcad#3532): Curve on Face and Offset Curve in the
// Surface tab's Curves group, a free curve through points picked on a face
// and a curve at a distance from a source curve measured along a face.
CommandDef curveOnFaceCommand(const CommandContext& context);
CommandDef offsetCurveCommand(const CommandContext& context);

// SweepCommands.cpp (mitcad#3866): Composite Curve in the Solid tab's
// Create group, Curves submenu, sketch curves, edges and curve features
// joined end to end into one curve feature.
CommandDef compositeCurveCommand(const CommandContext& context);

// PrintRegionsCommands.cpp (mitcad#3837): Print Regions on 3D Print's
// Prepare group, areas of a body picked by angle, height, lasso and brush
// for multicolour printing or split into closed pieces.
CommandDef printRegionsCommand(const CommandContext& context);

// SupportRegionsCommands.cpp (mitcad#4406): Support Regions on 3D Print's
// Prepare group after Print Regions, faces and projected sketch profiles
// of a body marked as support enforcers or blockers for the slicer.
CommandDef supportRegionsCommand(const CommandContext& context);

// MoveCommands.cpp (mitcad#3834): Clone Body in the Solid tab's Modify
// group beside Move/Copy, a copy of a body where it is made into a new
// component of its own (the model's clone_body).
CommandDef cloneBodyCommand(const CommandContext& context);

// CurveThroughPointsCommand.cpp (mitcad#4130): Curve Through Points in the
// Solid tab's Create group, Curves submenu, a spline or a straight path
// with corner radii through points picked in order, without a sketch.
CommandDef curveThroughPointsCommand(const CommandContext& context);

// KnurlCommands.cpp (mitcad#4614): Knurl in the Solid tab's Modify group
// after Shell, a knurled band of DIN 82 / ISO 13444 on cylindrical faces.
CommandDef knurlCommand(const CommandContext& context);

// WrapBodyCommands.cpp (mitcad#5024): Wrap Body in the Solid tab's Modify
// menu after Scale, bodies bent round an axis parallel to a neutral face.
CommandDef wrapBodyCommand(const CommandContext& context);

// PrimitiveCommands.cpp (mitcad#5761): Tube in the Solid tab's Create group
// after Cylinder, a cylinder with a round bore.
CommandDef tubeCommand(const CommandContext& context);

// FlattenCommands.cpp (mitcad#6260): Flatten in the Surface tab's Modify
// group after Unstitch, faces of a body laid flat as one surface body.
CommandDef flattenCommand(const CommandContext& context);

// InfillZonesCommands.cpp (mitcad#6068): the panel of an Infill Zones
// feature, opened from its Browser row and the timeline; made by Use in
// Print Settings of a print strength study.
CommandDef infillZonesCommand();

// WingCommand.cpp (mitcad#6185): Wing in the Solid tab's Create group after
// Pipe, a solid wing panel from a root and a tip airfoil.
CommandDef wingCommand(const CommandContext& context);

// RebuildSurfaceCommand.cpp (mitcad#6976): Rebuild Surface in the Surface
// tab's Modify group after Fair Surface, B-spline faces fitted again with
// fewer control points.
CommandDef rebuildSurfaceCommand(const CommandContext& context);

// SilhouetteCurveCommand.cpp (mitcad#7003): Silhouette Curve in the Surface
// tab's Curves group after Intersection Curve, the curves where faces turn
// away from a direction or have a draft angle along it.
CommandDef silhouetteCurveCommand(const CommandContext& context);
// Wing Structure (mitcad#7196; WingStructureCommand.cpp): the Solid tab's
// Create group after Wing, the ribs and spars that fit inside a wing.
CommandDef wingStructureCommand(const CommandContext& context);

// ManufacturingCheckCommand.cpp (mitcad#7292): Manufacturing Check in the
// Inspect group after Interference, whether each component can be made by
// its Manufacturing Method.
CommandDef manufacturingCheckCommand(const CommandContext& context);

// PropellerCommand.cpp (mitcad#7254): Propeller in the Solid tab's Create
// group after Wing Structure, a hub and equal blades from sections along the
// radius.
CommandDef propellerCommand(const CommandContext& context);

// FanCommand.cpp (mitcad#8138): Fan in the Solid tab's Create group after
// Propeller, an axial fan in its frame, a ducted fan or a blower.
CommandDef fanCommand(const CommandContext& context);

// FaceDimensionCommands.cpp (mitcad#7919): Linear Dimension and Radial
// Dimension in the Solid tab's Modify group, Synchronous Modeling: the
// distance between two flat faces of a body and a bore's or a boss's radius
// set to a value.
CommandDef linearDimensionCommand(const CommandContext& context);
CommandDef radialDimensionCommand(const CommandContext& context);
// Fillet Radius beside them (mitcad#8202): the radius of a body's roundings,
// whose axis moves with it.
CommandDef filletRadiusCommand(const CommandContext& context);

} // namespace mitcad::cmd
