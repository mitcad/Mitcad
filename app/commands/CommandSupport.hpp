// SPDX-License-Identifier: MIT
#pragma once

// What the feature command families share (U4): references between the
// model's JSON and picked items, operations, values, and the geometry that
// places manipulators and primitives.

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "CutContext.hpp"
#include "FeatureComponent.hpp"
#include "OperationFields.hpp"
#include "PathSources.hpp"
#include "ProfilePicks.hpp"
#include "SketchCurvePicks.hpp"

namespace mitcad::cmd {

using Choices = QVector<QPair<QString, QString>>;

// The label of a choice's value as the definition gives it (in English for
// a fixed choice, as logs say it); the value itself when the choices have
// none.
QString label(const Choices& choices, const QString& value);
// The same as the panel shows it, for a text the user reads (translated in
// the context Choice, mitcad#2737: framework/Language.hpp, choiceText).
QString shownLabel(const Choices& choices, const QString& value);
// The choices with their labels as the panel shows a fixed list's
// (choiceText), for a list of the command's own words that follows other
// inputs (InputDef::withChoices): the panel shows such a list's labels as
// they are given (mitcad#3938). Not for names the user gave.
Choices shownChoices(Choices choices);
QString number(double value);
QString degrees(double radians);

// --- References and selections

QJsonArray refsOf(const Selection& items);
// Items for a definition's profile references; a region of another
// component's sketch at the occurrence its `link` saw it at (mitcad#3553).
Selection profilesOf(const QJsonArray& refs);
// Profile references for a definition (mitcad#3553): refsOf(), and for a
// region of a sketch of another component than the feature's, the `link`
// of the occurrence it was picked at (`source`, linkSource()) to where the
// feature's component is seen (`target`: an edited feature's kept by
// loadProfiles(); for an edited feature with its own component's profiles,
// where that sketch's component is seen; else, a new feature, where the
// active component is: seenOccurrence()).
QJsonArray profileRefsOf(const Selection& items, const CommandState& state, const CommandContext& context);
// Fills a profiles input from a definition's references (profilesOf()) and
// keeps their links' target, or the sketch of unlinked ones, for
// profileRefsOf().
void loadProfiles(CommandState& state, const QString& key, const QJsonArray& refs);
// The part of loadProfiles() that keeps the links' target, for an input
// that holds other items beside the profiles.
void keepProfileLinks(CommandState& state, const QJsonArray& refs);
Selection bodiesOf(const QJsonArray& uids);
// Names of the items of one kind (faces, edges, sketch curves).
QJsonArray names(const Selection& items, SelectKind kind);
// The one sketch of the items; empty (with an error) when there are several,
// the error naming them (ProfilePicks.hpp's severalSketchesText,
// mitcad#5378).
QString oneSketch(const Selection& items, Built& error, const QString& input, const CommandContext& context);
// The body of faces, edges or vertices, which must all be of one body.
QString oneBody(const Selection& items, Built& error, const QString& input);

// --- Distances that start at zero (mitcad#8109)

// Whether the length `key` is zero: a new distance starts so, and the
// command waits for one instead of asking the model for a result of no
// length, which the model refuses. Not for a value that is none yet.
bool distanceIsZero(const CommandState& state, const QString& key = QStringLiteral("distance"));
// What such a command waits for, as a hint about `key`: a typed distance,
// or with `arrow` the drag of its arrow too.
Built askDistance(bool arrow, const QString& key = QStringLiteral("distance"));
// An item for a reference of the model's JSON (reference/core.md, "References to
// geometry"): a datum, a face, edge or vertex, a body, a profile, a sketch
// curve or point; invalid for fixed geometry, which no input shows.
SelectionItem itemOf(const QJsonValue& ref, const CommandContext& context);
// Items for a list of references; empty when one cannot be shown.
std::optional<Selection> itemsOf(const QJsonArray& refs, const CommandContext& context);
// A path (sweeps, pipes, rails): sketch curves of one sketch or edges of
// one body, or one curve feature; `chain` adds the curves joined to them.
// Picks of several sources fail with mixedPathProblem for an input that
// takes `picks` (PathSources.hpp, mitcad#4568): an input that takes curve
// features (PathPicks::CurveFeatures) names Composite Curve.
QJsonValue pathOf(const Selection& items, bool chain, Built& error, const QString& input,
                  PathPicks picks = PathPicks::OneSource);
// The same for the paths of Pipe, Sweep and Loft (mitcad#1527): curves of
// a 3D sketch as the typed path, {"spatial_sketch", "curves"} with `chain`
// and `reversed` (running against the first curve) when set, which only
// those features take; anything else as above, for an input that takes
// curve features (every caller of this form does).
QJsonValue pathOf(const Selection& items, bool chain, Built& error, const QString& input,
                  const CommandContext& context, bool reversed = false);
// The items of a path, and whether it chains; none for a fixed line. A 3D
// sketch's typed path gives its curves, and in `reversed` whether it runs
// against the first one.
std::optional<Selection> pathItems(const QJsonValue& path, const CommandContext& context,
                                   bool* chain = nullptr, bool* reversed = nullptr);
// Whether the items are sketch curves alone, of more than one sketch: a
// profile assembled across sketches (mitcad#3212).
bool curvesOfSeveralSketches(const Selection& items);
// A profile of curves of one sketch or several (mitcad#3212, the features'
// `profile_curves`): one entry for each sketch's curves, in the order the
// sketches' first curves were picked, each chained with `chain`.
QJsonArray profileCurvesOf(const Selection& curves, bool chain);
// The curves of a profile of curves, and whether its entries chain; none
// when the panel cannot show it (entries chained differently, or portions
// to keep, which only the model's commands set).
std::optional<Selection> profileCurvesItems(const QJsonValue& entries, const CommandContext& context,
                                            bool* chain = nullptr);
// The picked profiles that are loops of a 3D sketch out of its sketch plane
// (mitcad#7383, SketchCurvePicks.hpp) as one profile of curves in
// `entries`, left empty when none of them is; the picks are of one sketch.
// Why the model takes them in no one profile, in words: areas of different
// planes, two that share a curve, a sketch of another component; empty
// when it does.
QString spatialLoopEntries(const Selection& profiles, const CommandState& state, const CommandContext& context,
                           QJsonArray& entries);
// Whether the items are sketch curves alone, of one sketch or several: a
// profile of curves in Revolve's, Sweep's and Loft's Profiles
// (mitcad#3447), their `profile_curves`.
bool sketchCurvesAlone(const Selection& items);
// Whether two sketches lie on one plane: the same sketch, or two planar
// sketches whose planes coincide (their `sketch` query frames; a 3D sketch
// has none). Loft's sketch curves picked one after another are one section
// while they do (mitcad#3447).
bool sketchesOnOnePlane(const QString& a, const QString& b, const CommandContext& context);
// Whether a value is a reference itemOf can show.
bool isShowable(const QJsonValue& ref, const CommandContext& context);

// --- Kinds of geometry

bool isLine(const SelectionItem& item);
// A datum plane or a planar face.
bool isPlanar(const SelectionItem& item);
// An axis: a datum axis, a straight edge or sketch line, a cylinder, cone
// or torus face, or a circular edge (through its centre).
bool isAxial(const SelectionItem& item);
// A point: the origin or a construction point, a vertex, a sketch point.
bool isPointLike(const SelectionItem& item);
// An axis, or a straight edge or sketch line (mitcad#1329: line objects).
bool isStraightLine(const SelectionItem& item);
bool isCircular(const SelectionItem& item); // circles and arcs (edges, sketch curves)
constexpr SelectFilter kPlaneKinds = SelectKind::Plane | SelectKind::Face;
constexpr SelectFilter kAxisKinds =
    SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Face;
constexpr SelectFilter kPointKinds =
    SelectKind::Point | SelectKind::Vertex | SelectKind::SketchPoint;
// Paths: sketch curves, edges, or the curve of an Intersection Curve picked
// in the view or on the timeline (a feature, mitcad#1405).
constexpr SelectFilter kPathKinds = SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Feature;
// What a path input takes of kPathKinds (withAccepts): a feature only when
// it is an Intersection Curve's curve (isFeatureCurve), never another
// feature clicked on the timeline (mitcad#1610).
bool isPathItem(const SelectionItem& item);
// Straight lines as extent objects (mitcad#1329); isStraightLine tells.
constexpr SelectFilter kStraightLineKinds = SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve;

// --- Operations of features that make or change bodies

extern const Choices kOperations;
// The operation choice and the participants ("objects") it works on.
QVector<InputDef> operationInputs(bool newComponent = true);
// The same for Extrude and Revolve, which also make a body or a component
// of each selected area, New Bodies and New Components (mitcad#7513):
// kAreaOperations, without the two while `oneArea` says that the profile is
// one (a body face).
extern const Choices kAreaOperations;
QVector<InputDef> areaOperationInputs(std::function<bool(const CommandState&)> oneArea);
// New Bodies and New Components set back to New Body and New Component as
// the profile becomes one area.
void keepOfferedOperation(CommandState& state, bool oneArea);
// addOperation: OperationFields.hpp.
void loadOperation(const QJsonObject& def, CommandState& state);
// Keep Appearances of a join (mitcad#5765, as Extrude's, mitcad#5763): a
// check box below the operation's rows, shown while `joins` (by default
// while the operation is Join), and the model's `keep_appearances`,
// written only when checked while it joins.
bool joinsByOperation(const CommandState& state);
InputDef keepAppearancesInput(std::function<bool(const CommandState&)> joins = joinsByOperation);
void addKeepAppearances(QJsonObject& def, const CommandState& state, bool joins);
void addKeepAppearances(QJsonObject& def, const CommandState& state);
void loadKeepAppearances(const QJsonObject& def, CommandState& state);

// --- Objects that extents end at (extrudes, revolves, holes)

// The inputs "object<suffix>" (a plane, face or body; with `points` also a
// sketch point, a vertex or a construction point, and a straight line: a
// sketch line, a straight edge or an axis, mitcad#1329), how a face
// is reached ("object<suffix>_extend": the selected face or the adjacent
// faces) and a body ("object<suffix>_body": to it or through it).
QVector<InputDef> objectInputs(const QString& suffix, std::function<bool(const CommandState&)> shown,
                               bool points = false);
// The model's <object>: a plane, a face, a body or a point (reference/solid-features.md,
// "extrude").
QJsonObject objectOf(const CommandState& state, const QString& suffix);
bool loadObject(const QJsonObject& object, CommandState& state, const QString& suffix,
                const CommandContext& context);
bool objectShowable(const QJsonObject& object, const CommandContext& context);

// --- Objects of other components (mitcad#762)

// An object picked in another occurrence than `here`, the one the
// feature's profiles are seen at: its body's link into `links` (the
// model's `object_links`, reference/solid-features.md "extrude"), `{"source": <its
// occurrence>, "target": <here>}` with an empty path (the root) left out,
// as Combine's tools in occurrences. Planes, and faces and bodies picked
// where the profiles are, need none. False when the body is linked from
// another occurrence already (one link per body).
bool addObjectLink(QJsonObject& links, const SelectionItem& item, const QString& here);
// Where the profiles (or a feature's other picks of its own sketch) are
// seen: the first pick's occurrence, else the one the view draws its
// sketch at (linkSource()), as the model's links take it; empty in the
// root.
QString profilesOccurrence(const Selection& profiles, const CommandContext& context);
// A loaded face or body object back in the occurrence its link names.
void linkObject(SelectionItem& item, const QJsonObject& links);
// An edited feature's links: their target (where the links saw its
// profiles) kept in the state for linksOccurrence(); nothing without links.
void keepLinksTarget(CommandState& state, const QJsonObject& links);
// Where the feature is seen for its objects' links: for profiles of another
// component's sketch, where their links see the feature's component (the
// active one's seenOccurrence() for a new feature, an edited feature's kept
// target; mitcad#3553, mitcad#3585); else an edited feature's kept target
// while that occurrence places the profiles' sketch's component (the
// session resets a profile's occurrence to the first one), else
// profilesOccurrence().
QString linksOccurrence(const Selection& profiles, const CommandState& state, const CommandContext& context);
// The component an occurrence path ("O1/O4") places, "C0" for the root's
// empty path; empty when the path leads nowhere.
QString occurrenceComponent(const QString& path, const CommandContext& context);
// Where the view shows a component (seenOccurrencePath(), mitcad#6471): its
// first occurrence that is shown, else its first; empty for the root and
// when the model cannot say. A new feature's links lead there.
QString seenOccurrence(const QString& component, const CommandContext& context);
// contextPathToWrite() (mitcad#6481) from the model: seenOccurrence() when
// it is not the component's first occurrence; empty otherwise and when the
// model cannot say.
QString contextToWrite(const QString& component, const CommandContext& context);
// Where a pick of a feature's geometry (a sketch's, a datum's, a curve
// feature's) of `component` is linked from: the pick's occurrence while it
// places the component, else where the view draws the feature (a sketch
// where it was made: CommandContext::profileOccurrence()), else where the
// component is seen.
QString linkSource(const SelectionItem& item, const QString& component, const CommandContext& context);

// --- Construction planes of other components (mitcad#772)

// The component of a picked construction plane (its feature's, "C0" for the
// root's); empty for an origin plane, anything but a plane, or a plane the
// model does not know.
QString planeComponent(const SelectionItem& item, const CommandContext& context);
// Why an extent's object or a start plane cannot be used by the feature: a
// construction plane of another component than the feature's (its
// profiles' sketch's, or, for profiles of another component's sketch, the
// one their links lead to: mitcad#3553, mitcad#3585), which the model reads
// only in its own component and no link carries (the links carry bodies,
// `addObjectLink`); empty when it can be used.
QString foreignPlane(const SelectionItem& item, const Selection& profiles, const CommandState& state,
                     const CommandContext& context);
// Why a point or a straight line picked as an extrusion's object or start
// (mitcad#1329) cannot be used: it was picked in another occurrence than
// `here`, where the profiles are seen, and no link carries one; empty when
// it can be used (and for anything but a point or a line).
QString foreignPoint(const SelectionItem& item, const QString& here);
// Why a straight line picked as an extrusion's object or start
// (mitcad#1329) cannot be used: it leans out of the planes parallel to the
// profiles by more than the model's 1e-6 rad ("The line is 30.000 degrees
// off the profiles' plane: …"); empty when it lies in one of them, when
// the directions are not known here (the model checks it), and for
// anything but a line.
QString slantedLine(const SelectionItem& item, const Selection& profiles, const CommandContext& context);

// --- Values

// Fills a value input from a definition's parameter slot (null: left as is).
void loadValue(CommandState& state, const QString& key, const QJsonValue& slot,
               const QJsonObject& def, const CommandContext& context);
// The expression negated (a Flip): "5 mm" gives "-5 mm", "-5 mm" gives
// "5 mm", an expression "-(d1 / 2)".
QString negated(const QString& expression);
// Whether the value is not zero (a taper of 0 makes no parameter).
bool nonZero(const CommandState& state, const QString& key);
// A definition's slot that is missing, null or a literal 0: a field the model
// works out, shown empty as Auto (mitcad#656).
bool zeroOrNone(const QJsonValue& slot);
// Fills a count, factor or fraction input (a unitless slot, mitcad#662;
// built with `state.expression`): a number as it is, the feature's own
// parameter as its expression, a borrowed one by name.
void loadCount(CommandState& state, const QString& key, const QJsonValue& slot,
               const QJsonObject& def, const CommandContext& context);

// --- The model

// newestProfile (the profile commands' init): ProfilePicks.hpp.
bool hasProfiles(const CommandContext& context);
bool hasBodies(const CommandContext& context);
// Planar sketches; with `spatial` 3D sketches too (a Pipe's route,
// mitcad#1527).
bool hasSketches(const CommandContext& context, bool spatial = false);
// Whether the design has a curve feature (a Helix Curve, a 3D Equation
// Curve, ...: DocumentSnapshot::Feature::makesCurve): a path of its own for
// Pipe (mitcad#3222), an end of a Blend Curve, a pick of Composite Curve and
// Boundary Surface, and an object Move/Copy moves (mitcad#4332), in a design
// without sketches or bodies.
bool hasFeatureCurves(const CommandContext& context);

// --- Components and occurrence paths (uids from the root, "O1/O4")

// The `components` query's answer; throws like the query.
QJsonObject componentsOf(const CommandContext& context);
// A component's name; its uid when it is not known.
QString componentName(const QString& uid, const CommandContext& context);
// Calls `visit` with each occurrence of the `components` query's tree and
// its path of uids from the root; no occurrences when the query fails.
void eachOccurrence(const CommandContext& context,
                    const std::function<void(const QJsonObject&, const QString&)>& visit);

// --- Geometry (model coordinates, placed by occurrences)

// The middle of the items' bounding box.
std::optional<gp_Pnt> centerOf(const Selection& items, const CommandContext& context);
// A plane through an item: a datum plane, a planar face (outward normal)
// or a profile (its sketch's normal).
struct PlaneFrame {
  gp_Pnt origin;
  gp_Dir x = gp_Dir(1, 0, 0);
  gp_Dir y = gp_Dir(0, 1, 0);
  gp_Dir normal = gp_Dir(0, 0, 1);
};
std::optional<PlaneFrame> frameOf(const SelectionItem& item, const CommandContext& context);
// An axis through an item (isAxial).
std::optional<std::pair<gp_Pnt, gp_Dir>> axisOf(const SelectionItem& item,
                                                 const CommandContext& context);
// The normal of the profiles' sketch at the profiles' middle, both in the
// design: moved by the occurrences the profiles are seen at (mitcad#958).
std::optional<std::pair<gp_Pnt, gp_Dir>> profileNormal(const Selection& profiles,
                                                       const CommandContext& context);
// Where a face's offset handle starts and its way out of the material
// there: a planar face's middle and normal (frameOf), on a curved face a
// point inside it and its normal there (geometry::face_inner_point,
// mitcad#2478: a taper's or a loft's side). None for other items.
std::optional<std::pair<gp_Pnt, gp_Dir>> faceNormal(const SelectionItem& item, const CommandContext& context);
// An arrow manipulator along a direction from a point.
Manipulator arrow(const gp_Pnt& origin, const gp_Dir& direction, double base = 0.0);
// The size of the items an arrow works on, its Manipulator::scale
// (mitcad#1431): the smallest shapeScale (framework/HandleStep.hpp) of the
// first 16 of them, a face's or a profile's 4 area / perimeter, a curve's
// length; 0 when none has a size.
double itemsScale(const Selection& items, const CommandContext& context);
// A ring manipulator about an axis.
Manipulator ring(const gp_Pnt& origin, const gp_Dir& axis);
// A length in the document's unit, as a value input's text ("12.5 mm").
QString lengthText(double millimetres, const CommandContext& context);
// A belt's tension travel (mitcad#656): how far and which way the axes
// move to fit the belt ("1 mm apart", "6 mm closer", "0 mm").
QString travelText(double millimetres, const CommandContext& context);
// A length rounded to 0.1 mm for the belt's values (mitcad#656).
QString shortLength(double millimetres, const CommandContext& context);
// A belt as it is bought (mitcad#656): its profile, length and width,
// "GT2 200 mm, 6 mm wide", or with its teeth when the width is not known
// ("T5 400 mm, 80 teeth"); `profile` the model's (`gt2_2mm`).
QString beltText(const QJsonObject& belt, const QString& profile, const CommandContext& context);
// The model's belt verdict (`fit`) as a word: "fits", "needs a tensioner",
// "belt too short"; empty without one.
QString beltFitText(const QString& fit);
// A belt's pitch line round two pulleys (mitcad#656): round the first
// (centre `first`, axis `normal`, pitch diameter `d1`) and the second
// (`second`, brought into the first's plane, `d2`), both wraps and the
// two spans; empty when the circles overlap or a diameter is not known.
std::vector<gp_Pnt> beltPitchLine(const gp_Pnt& first, const gp_Dir& normal, double d1, const gp_Pnt& second,
                                  double d2);

// --- Splitting and trimming tools (Split Face, Split Body, Trim): the input
// `tool` (one plane, face or body, or sketch curves of one sketch), its
// plane's `offset`, `extend`, and the direction curves are swept along
// (`split_type`, `dx`, `dy`, `dz`).

// The tool's reference; an error (into `error`) for a mixed selection.
QJsonValue toolOf(const Selection& items, Built& error, const QString& input, const CommandContext& context);
// The items of a tool reference; none when one is gone.
std::optional<Selection> toolItems(const QJsonValue& tool, const CommandContext& context);
// The tool input (labelled "Splitting Tool" without a label); with
// `curveFeatures` (Trim and Split Face, mitcad#5358) a curve feature's curve
// too, `{"feature"}`, which cuts where it lies on the surface.
InputDef toolInput(const QString& label = QString(), bool curveFeatures = false);
InputDef toolOffsetInput();
QVector<InputDef> directionInputs();
// The tool, its plane's offset, extension and direction into a definition.
bool addTool(QJsonObject& def, const CommandState& state, Built& error, const CommandContext& context);
void loadTool(const QJsonObject& feature, CommandState& state, const CommandContext& context);
bool toolEditable(const QJsonObject& feature, const CommandContext& context);

// --- Paths along 3D sketches in every path input (mitcad#1527, mitcad#1550:
// Pipe, Sweep, Loft, Pattern on Path, the construction features along a
// path). A 3D sketch's curves are picked as a planar sketch's are; a whole
// 3D sketch from its Browser row or timeline entry stands for its route.

// The 3D sketch whose curves the items are; empty for anything else.
QString spatialOwner(const Selection& items, const CommandContext& context);
// A whole sketch as a pick (its Browser row, its timeline entry), not an
// Intersection Curve's curve.
bool wholeSketchPick(const SelectionItem& item);
// Why a click on a 3D sketch's curve or a whole sketch is not taken by a
// path input (spatialPathTakes, SketchCurvePicks.hpp); empty when it is.
QString spatialPathRefusal(const SelectionItem& item, const CommandContext& context);
// The listing of a 3D sketch's picked curves as the route the model finds
// (the `sketch3d` query's `route`, routeText) with `chain` and `reversed`;
// empty for other picks. `id` names the input in the log.
// With `words`, also the same route in words for the panel (routeWords,
// mitcad#1741), and nothing logged.
QString spatialRouteListing(const Selection& items, bool chain, bool reversed, const CommandContext& context,
                            const QString& id, QString* words = nullptr);
// The route in words alone, for the panel (InputDef::itemsWords).
inline QString spatialRouteWords(const Selection& items, bool chain, bool reversed, const CommandContext& context,
                                 const QString& id) {
  QString words;
  spatialRouteListing(items, chain, reversed, context, id, &words);
  return words;
}
// The curves Chain Selection adds to a 3D sketch's picked curves (mitcad#5639):
// those of the route the model finds (the `sketch3d` query's `route` with
// `chain`) that are not picked, as picks of the same sketch, which the view
// draws beside the picks (InputDef::addedPicks). Empty without `chain`, for
// other picks and for picks that make no route.
Selection spatialRouteAdded(const Selection& items, bool chain, const CommandContext& context);
// The names of the items (a 3D sketch's curves, in their order).
QStringList itemNames(const Selection& items);
// A whole 3D sketch picked into input `id` (an input's onPick): its one
// route's curves in order, along its own direction.
void takeWholeRoute(const SelectionItem& item, CommandState& state, const CommandContext& context,
                    const QString& id);
// The direction an edited typed path keeps (`<id>_direction`, keptDirection),
// and whether the picks of input `id` run against their first curve by it.
void keepPathDirection(const QJsonValue& path, CommandState& state, const QString& id);
bool keptPathReversed(const CommandState& state, const QString& id);

// --- Assembly cut scopes (mitcad#200; Revolve and Hole since mitcad#2160):
// the Affected components list of Extrude, Revolve (Operation Cut) and
// Hole, and the state behind it: `cut_scope` (the scope the list edits),
// `cut_scope_chosen` (a deliberate choice: Cut picked, a row checked, a
// stored scope), `cut_scope_legacy` (a cut of its own component's bodies,
// as saved before scopes, or with bodies picked), `cut_context_from_profile`,
// `cut_view` (what the view hid when the panel opened, mitcad#475) and
// `cut_owner` (an edited feature's component).

// A new automatic scope in the cut's component (`cut_owner`, else the
// active one), and what the view hides now. With `ownerOnly` (a new
// sketch-based Extrude or Revolve Cut, mitcad#4588) a part's cut in an
// assembly starts explicit with its own component alone; an assembly's,
// and one in a design of one part, stay automatic.
void initializeCutScope(CommandState& state, const CommandContext& model, bool ownerOnly = false);
// An explicit scope's own component (its context's) named at the context
// (mitcad#4588: a new cut's own target, at the profile's occurrence).
void ownTargetAtContext(QJsonObject& scope);
// The Affected components list (`cut_scope`), shown while `shown` holds; a
// change in it is a deliberate choice.
InputDef cutTargetsInput(std::function<bool(const CommandState&)> shown);
// A preview's targets against what the view hid when the panel opened
// (excludeHiddenCutTargets), for a feature that cuts now (`cutting`): true
// when the scope changed, logged as "<command>: hidden targets start
// unchecked: ...".
bool cutTargetsReported(QJsonObject& report, CommandState& state, bool cutting, const QString& command);
// An edited feature's stored scope into the state (no snapshot of the view:
// its choices stay), and its component as `cut_owner`. `cutting`: the
// feature cuts, so that one without a scope is a legacy cut of its own
// component's bodies, as one with `participants` (`objects`) is.
void loadCutScope(const QJsonObject& feature, CommandState& state, const CommandContext& context, bool cutting);
// firstOccurrencePath, seenOccurrencePath, cutContextPath and
// repairCutContext (mitcad#5413, mitcad#6471): CutContext.hpp, included
// above.
// The components that have components placed in them (assemblies; "C0"
// for the root), from the `components` query.
QJsonArray assemblyComponents(const QJsonObject& components);

// --- A loft's end conditions (mitcad#2345; SweepCommands.cpp), shared by
// Loft and Surface Loft: Start and End Condition with the choices the
// first and the last of the input "sections" take (Free, Direction,
// Tangent, Smooth, Perpendicular to Face, Point Sharp, Point Tangent), the
// Face a Perpendicular to Face end leaves at right angles, and the takeoff's
// angle and weight.

// The inputs of one end (`last`: the end's, else the start's).
QVector<InputDef> loftEndInputs(bool last);
// The chosen conditions into a loft's definition (`start_condition`,
// `end_condition`); free ends and sharp points are left out. An edited
// loft's end keeps the keys the panel does not show while it keeps its
// condition (mitcad#2885, LoftEnds.hpp).
void addLoftEnds(QJsonObject& def, const CommandState& state);
// An edited loft's conditions into the panel, each end also kept whole.
void loadLoftEnds(const QJsonObject& feature, CommandState& state, const CommandContext& context);
// A chosen condition the loft's other options exclude, in words for the
// panel's error before OK (mitcad#4625): a closed or a ruled loft takes no
// start or end condition. `input` gets that end's condition input; empty
// when they agree.
QString loftEndsConflict(const CommandState& state, QString* input = nullptr);

// --- Two parts in components of their own (mitcad#2825): Wood Joint's and
// Mortise and Tenon's parts, timber members Build placed side by side.

// Where a feature between two picked parts goes and how it names them: the
// component (uid, "C0" for the root) and each pick's occurrence path from
// it, empty for a body of that component. A new feature goes into the
// deepest component that holds both picks (the one their occurrences
// share); an edit stays in its own, the hidden input "component"
// (partsComponentInput). `error` says what is wrong, with no component.
struct PartsPlacement {
  QString component;
  QString first;
  QString second;
  QString error;
};
PartsPlacement partsPlacement(const SelectionItem& first, const SelectionItem& second, const CommandState& state,
                              const CommandContext& context);
// The hidden input "component" an edit keeps its feature's component in.
InputDef partsComponentInput();
// add_feature's `component` of a new feature between the parts picked in
// `firstInput` and `secondInput`: partsPlacement's; none while a pick is
// missing or `applies` (when given) says the state does not use them.
std::function<void(QJsonObject&, const CommandState&)> intoPartsComponent(
    const CommandContext& context, const QString& firstInput, const QString& secondInput,
    std::function<bool(const CommandState&)> applies = {});
// An edited feature's component into the hidden input, and its parts'
// picks (already loaded into `firstInput` and `secondInput`) back in the
// occurrences its paths (`firstPath`, `secondPath`) name.
void loadPartsPlacement(const QJsonObject& feature, CommandState& state, const CommandContext& context,
                        const QString& firstInput, const char* firstPath, const QString& secondInput,
                        const char* secondPath);

// --- Free edges of surface bodies as paths and axes (mitcad#2820,
// mitcad#2889; defined in SurfaceCommands.cpp)

// A path whose picks may be free edges (InputDef::withFreeEdges): named
// and free edges of one body as `edges` and `openings`; without free edges
// as pathOf writes it.
QJsonValue edgePathOf(const Selection& items, bool chain, Built& error, const QString& input,
                      const CommandContext& context, bool reversed = false);
// Its picks back, as pathItems gives them, free edges as single free edges;
// none when the panel cannot show it.
std::optional<Selection> edgePathItems(const QJsonValue& path, const CommandContext& context,
                                       bool* chain = nullptr);
// An axis pick as a definition refers to it: a free edge as
// {"body", "openings": [one free edge]}, anything else as reference().
QJsonValue axisReference(const SelectionItem& item);
// The pick of a definition's axis (itemOf's, or the single free edge);
// invalid when it cannot be shown.
SelectionItem axisItem(const QJsonValue& axis, const CommandContext& context);
// Whether the panel can show a definition's axis (isShowable's, or one
// single free edge).
bool isShowableAxis(const QJsonValue& axis, const CommandContext& context);

// --- Two-sided extents (mitcad#765, mitcad#3614)

// Whether a stored extent side's distance is negative: a number, or a
// parameter by its value (mm) in the `parameters` query. Extrude and
// Surface Extrude keep a two-sided extent saved without `signed` that has
// one unsigned on edit.
bool negativeDistance(const QJsonObject& side, const CommandContext& context);

// --- Saved Positions of an assembly (mitcad#3395)

// The design's saved Positions as choices, in their order (the
// `assembly_positions` query): each one's id as text and its name. None
// when the design has none or cannot be read now.
Choices savedPositionChoices(const CommandContext& context);

// --- Measured picks read from the feature's component (mitcad#4787)

// (The active component: activeComponentUid(), FeatureComponent.hpp.)
// A pick's occurrence path from the root ("O1/O4", as the view picks it)
// seen from `component`: `at`, the occurrences that lead to the component
// (where it is seen), and `inside`, the path from the component to the
// pick (empty: the component's own). For the root `at` is empty and
// `inside` the path itself. None when no occurrence of `component` holds
// the pick (a parent's, a sibling's).
struct OccurrenceFrom {
  QString at;
  QString inside;
};
std::optional<OccurrenceFrom> occurrenceFrom(const QString& path, const QString& component,
                                             const CommandContext& context);
// The picks of a measured_parameter definition (`picks` and `second`, each
// {"geometry", "occurrence"}) made as the feature in `component` reads
// them: their occurrence paths from the root made paths from that
// component (none for its own). Empty when done; else the reason in words,
// and the definition as it was: a pick that no occurrence of the component
// holds, or a value between two picks (a distance, an angle) whose picks
// lie in different placements of the component.
QString measuredPicksFrom(QJsonObject& definition, const QString& component, const CommandContext& context);

// Body edges in Profiles (mitcad#3535: Thin Extrude's walls; mitcad#5020:
// the profile of Extrude, Revolve, Surface Extrude and Surface Revolve).
// Whether a pick is a body edge.
bool isEdgeItem(const SelectionItem& item);
// The edges of `{"body", "edges"}` (`thin.edges`, `profile_edges`) as
// items; none when there are none or one of them is not shown.
std::optional<Selection> wallEdgeItems(const QJsonValue& value, const CommandContext& context);
// Whether `item`, an edge, joins what Profiles hold: nothing, or edges of
// its body picked at the same place.
bool edgeJoins(const SelectionItem& item, const Selection& held);
// The middle of the body edges among `items` and the way an extrusion of
// them goes, as the model finds their plane; none when they are not shown
// or span no plane.
std::optional<std::pair<gp_Pnt, gp_Dir>> edgesBase(const Selection& items, const CommandContext& context);
// The picks of a surface's Profiles (mitcad#5020): edges of one body,
// alone, as `profile_edges`; an empty text when taken, else why not in
// words. `profileEdges` is left as it is when Profiles hold no edge.
QString surfaceProfileEdges(const Selection& picked, QJsonObject& profileEdges);

// What a solid Extrude's, Revolve's or Loft's profiles say of a curve
// feature's curve clicked there (mitcad#5021): a solid takes sketch
// profiles; `surfaceCommand` (translated, "Surface Extrude") makes a
// surface of the curve.
QString solidCurveFeatureHint(const QString& surfaceCommand);

// --- Paths along curves of another component (mitcad#5438, mitcad#5456,
// mitcad#5487; SweepCommands.cpp, PathLinks.hpp)

// The links of a path's curves of another component than the active one: a
// curve feature, or a sketch's or a 3D sketch's curves, picked in an
// occurrence of that component, linked from that occurrence to where the
// active component is seen (seenOccurrence(); none in the root), into
// `datumLinks` (the model's `datum_links` of a Pipe, a Sweep, a Loft, a
// Surface Sweep or a Surface Loft). An edited feature's saved links
// (`keptLinks`, empty for a new one) keep their target (pathLinkHome()).
// Edges, faces and the feature's own component's curves add none.
void addPathLinks(const Selection& items, const CommandContext& context, const QJsonObject& keptLinks,
                  QJsonObject& datumLinks);
// The picks of input `id` back in the occurrences their links (an edited
// feature's `datum_links`) were made from, so that the feature shows them
// there and links them again as they were.
void unlinkPath(CommandState& state, const QString& id, const QJsonObject& datumLinks);

// --- Conditions of a panel's inputs that ask the model (mitcad#7558)

// A condition for InputDef::visible or enabled that reads the design. The
// panel looks at its inputs' conditions while a preview computes too (a
// handle's drag let go), when the document is the job's
// (docs/architecture.md, "Background computation"): then the condition
// answers as it last did with the model idle (no before it was ever
// asked). What only looks at the inputs stays outside it, so that it
// follows them at once. For the panel's own inputs, not a list's rows: one
// answer is kept.
std::function<bool(const CommandState&)> askedWhenIdle(const CommandContext& context,
                                                       std::function<bool(const CommandState&)> condition);

} // namespace mitcad::cmd
