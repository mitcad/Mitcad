// SPDX-License-Identifier: MIT
// The ASSEMBLE group of the SOLID tab (mitcad#55; reference/assemblies.md, "Joints"):
// Joint, As-Built Joint, Joint Origin, Rigid Group and Drive Joint, in menu
// order. A joint goes into the active component (an edit keeps the
// joint's own): its origins are geometry of occurrences inside that
// component, named by occurrence paths from it, while picks carry paths
// from the root. The handles of the offset and the angle stand on the
// frame the model resolves an origin to (the `joint_frame` query), so a
// pick shows where its origin snaps; the preview shows the occurrences
// where the joint puts them (the preview's `placements`).
#include "Commands.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <initializer_list>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeySequence>
#include <QRegularExpression>
#include <QSet>
#include <QStringList>
#include <QtLogging>

#include <BRepAdaptor_Curve.hxx>
#include <BRep_Tool.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/shape.hpp"

#include "../browser/DocumentHost.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/Theme.hpp"
#include "../framework/ViewGhosts.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "ConstraintTypeChoice.hpp"
#include "JointMotions.hpp"
#include "JointNaming.hpp"
#include "OriginPoint.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kJointCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Fixed"),
    QT_TRANSLATE_NOOP("Choice", "Turns"),
    QT_TRANSLATE_NOOP("Choice", "Turns and slides"),
    QT_TRANSLATE_NOOP("Choice", "Slides"),
    QT_TRANSLATE_NOOP("Choice", "Free on the face"),
    QT_TRANSLATE_NOOP("Choice", "Axis"),
    QT_TRANSLATE_NOOP("Choice", "Back"),
};

namespace mitcad {
namespace cmd {
namespace {

const QString kRoot = QStringLiteral("C0");

const Choices kJointKinds = {{QStringLiteral("rigid"), QStringLiteral("Rigid")},
                             {QStringLiteral("revolute"), QStringLiteral("Revolute")},
                             {QStringLiteral("slider"), QStringLiteral("Slider")},
                             {QStringLiteral("cylindrical"), QStringLiteral("Cylindrical")},
                             {QStringLiteral("pin_slot"), QStringLiteral("Pin-Slot")},
                             {QStringLiteral("planar"), QStringLiteral("Planar")},
                             {QStringLiteral("ball"), QStringLiteral("Ball")}};
const Choices kSlideAxes = {{QStringLiteral("x"), QStringLiteral("X")},
                            {QStringLiteral("y"), QStringLiteral("Y")},
                            {QStringLiteral("z"), QStringLiteral("Z")}};
// Type and Slide Along as rows of icon buttons (mitcad#5789,
// docs/ui-conventions.md "A choice as a row of icon buttons"): one drawing
// per joint type, and Slide Along's axes drawn as the slides Animate shows.
const QHash<QString, QString> kJointKindIcons = {{QStringLiteral("rigid"), QStringLiteral("joint-rigid")},
                                                 {QStringLiteral("revolute"), QStringLiteral("joint-revolute")},
                                                 {QStringLiteral("slider"), QStringLiteral("joint-slider")},
                                                 {QStringLiteral("cylindrical"), QStringLiteral("joint-cylindrical")},
                                                 {QStringLiteral("pin_slot"), QStringLiteral("joint-pin-slot")},
                                                 {QStringLiteral("planar"), QStringLiteral("joint-planar")},
                                                 {QStringLiteral("ball"), QStringLiteral("joint-ball")}};
const QHash<QString, QString> kSlideAxisIcons = {{QStringLiteral("x"), QStringLiteral("joint-slide-x")},
                                                 {QStringLiteral("y"), QStringLiteral("joint-slide-y")},
                                                 {QStringLiteral("z"), QStringLiteral("joint-slide-z")}};
// Each free motion's icon (Joint's Animate): a slide a straight arrow, a
// turn an arc; the axis only as a second cue.
const QHash<QString, QString> kMotionIcons = {
    {QStringLiteral("tx"), QStringLiteral("joint-slide-x")}, {QStringLiteral("ty"), QStringLiteral("joint-slide-y")},
    {QStringLiteral("tz"), QStringLiteral("joint-slide-z")}, {QStringLiteral("rx"), QStringLiteral("joint-turn-x")},
    {QStringLiteral("ry"), QStringLiteral("joint-turn-y")},  {QStringLiteral("rz"), QStringLiteral("joint-turn-z")}};
// Every free motion, in the order the panels list their limits.
const QStringList kMotions = {QStringLiteral("tx"), QStringLiteral("ty"), QStringLiteral("tz"),
                              QStringLiteral("rx"), QStringLiteral("ry"), QStringLiteral("rz")};

std::function<bool(const CommandState&)> never() {
  return [](const CommandState&) { return false; };
}

// A text input the panel does not show: what an edit keeps of the
// definition beyond the inputs.
InputDef hidden(const QString& id) { return textInput(id, id).withVisible(never()); }

// A kind's free motions (reference/assemblies.md, "Kinds and frames").
QStringList motionsOf(const QString& kind, const QString& slideAxis) {
  if (kind == QStringLiteral("revolute")) {
    return {QStringLiteral("rz")};
  }
  if (kind == QStringLiteral("slider")) {
    return {QStringLiteral("t") + (slideAxis.isEmpty() ? QStringLiteral("z") : slideAxis)};
  }
  if (kind == QStringLiteral("cylindrical")) {
    return {QStringLiteral("tz"), QStringLiteral("rz")};
  }
  if (kind == QStringLiteral("pin_slot")) {
    return {QStringLiteral("tx"), QStringLiteral("rz")};
  }
  if (kind == QStringLiteral("planar")) {
    return {QStringLiteral("tx"), QStringLiteral("ty"), QStringLiteral("rz")};
  }
  if (kind == QStringLiteral("ball")) {
    return {QStringLiteral("rz"), QStringLiteral("ry"), QStringLiteral("rx")};
  }
  return {};
}

QStringList motionsIn(const CommandState& state) {
  return motionsOf(state.choice(QStringLiteral("kind")), state.choice(QStringLiteral("slide_axis")));
}

// A motion's value as a value input shows it.
QString valueText(const QString& motion, double value, const CommandContext& context) {
  return isTurn(motion) ? degrees(value) + QStringLiteral(" deg") : lengthText(value, context);
}

// A value for the log: degrees or millimetres, rounded.
QString loggedValue(const QString& motion, double value) {
  return isTurn(motion) ? degrees(value) + QStringLiteral(" deg")
                        : number(std::round(value * 1e6) / 1e6) + QStringLiteral(" mm");
}

int uidNumber(const QString& uid) { return uid.mid(1).toInt(); }

// --- Components and occurrence paths

QString activeComponent(const CommandContext& context) {
  try {
    return componentsOf(context).value(QStringLiteral("active")).toString(kRoot);
  } catch (const std::exception&) {
    return kRoot;
  }
}

int occurrenceCount(const CommandContext& context) {
  int count = 0;
  eachOccurrence(context, [&count](const QJsonObject&, const QString&) { ++count; });
  return count;
}

// The paths (occurrence uids from the root) that place a component; the
// root's is the empty path.
QStringList placingPaths(const QString& component, const CommandContext& context) {
  if (component.isEmpty() || component == kRoot) {
    return {QString()};
  }
  QStringList paths;
  eachOccurrence(context, [&](const QJsonObject& node, const QString& path) {
    if (str(node, "component") == component) {
      paths << path;
    }
  });
  return paths;
}

// Where an occurrence path from the root places its component in the design.
std::optional<gp_Trsf> worldOf(const QString& path, const CommandContext& context) {
  if (path.isEmpty()) {
    return gp_Trsf();
  }
  std::optional<gp_Trsf> found;
  eachOccurrence(context, [&](const QJsonObject& node, const QString& at) {
    if (at == path) {
      found = trsfOf(node.value(QStringLiteral("world")).toArray());
    }
  });
  return found;
}

QString joinPath(const QString& prefix, const QString& path) {
  if (prefix.isEmpty()) {
    return path;
  }
  return path.isEmpty() ? prefix : prefix + QLatin1Char('/') + path;
}

// The component of a feature (an edit's), from the `feature` query.
QString featureComponent(const QString& uid, const CommandContext& context) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
        .value(QStringLiteral("component"))
        .toString(kRoot);
  } catch (const std::exception&) {
    return kRoot;
  }
}

// An item's occurrence path from a component that `paths` place; none when
// the item is not inside it. The component's own geometry has the empty
// path.
std::optional<QString> pathFrom(const SelectionItem& item, const QStringList& paths) {
  for (const QString& prefix : paths) {
    if (prefix.isEmpty()) {
      return item.occurrence;
    }
    if (item.occurrence == prefix) {
      return QString();
    }
    if (item.occurrence.startsWith(prefix + QLatin1Char('/'))) {
      return item.occurrence.mid(prefix.size() + 1);
    }
  }
  return std::nullopt;
}

// The picks that decide the component a new joint goes into (mitcad#1856):
// Joint's origins, As-Built Joint's and Rigid Group's components,
// Constraint's references and every row's of Constraint Set; not a motion
// origin.
Selection holderPicks(const CommandState& state) {
  Selection picks;
  for (const char* id : {"a", "b", "b2", "a2", "occurrences"}) {
    picks += state.items(QString::fromLatin1(id));
  }
  const QString rows = QStringLiteral("rows");
  for (int i = 0; i < state.rows(rows); ++i) {
    const CommandState row = state.row(rows, i);
    for (const char* id : {"a", "b", "b2", "a2"}) {
      picks += row.items(QString::fromLatin1(id));
    }
  }
  return picks;
}

// The component a new joint goes into instead of the active one, the lowest
// that holds its picks (mitcad#1856, MainWindowJointHolder.cpp): the hidden
// input "holder", which the question after a pick or the preference sets,
// while it still holds every pick; empty otherwise, and for an edit.
QString chosenHolder(const CommandState& state, const CommandContext& context) {
  const QString holder = state.text(QStringLiteral("holder"));
  if (holder.isEmpty() || !state.text(QStringLiteral("component")).isEmpty()) {
    return QString();
  }
  const QStringList paths = placingPaths(holder, context);
  const Selection picks = holderPicks(state);
  const bool holds = std::all_of(picks.begin(), picks.end(),
                                 [&paths](const SelectionItem& item) { return pathFrom(item, paths).has_value(); });
  return holds ? holder : QString();
}

// The component a joint goes into: an edit keeps its own (the hidden input
// "component"); a new one goes into the component chosen to hold its picks
// (chosenHolder), else into the active one.
QString jointComponent(const CommandState& state, const CommandContext& context) {
  const QString loaded = state.text(QStringLiteral("component"));
  if (!loaded.isEmpty()) {
    return loaded;
  }
  const QString holder = chosenHolder(state, context);
  return holder.isEmpty() ? activeComponent(context) : holder;
}

// The occurrence of the joint's component that Joint's origins are picked
// at (mitcad#6494), for the faces its offsets are measured between, which
// the model gives by paths from the component: they count as origin A's and
// B's only at the same copy (offsetReferenceOf). Where the component is
// seen while neither is picked inside it.
QString pickedCopy(const CommandState& state, const CommandContext& context) {
  const QString component = jointComponent(state, context);
  const QStringList paths = placingPaths(component, context);
  for (const char* id : {"a", "b"}) {
    const Selection& items = state.items(QString::fromLatin1(id));
    const auto inside = items.isEmpty() ? std::nullopt : pathFrom(items.first(), paths);
    if (!inside) {
      continue;
    }
    const QString& whole = items.first().occurrence;
    // The path to the component, without the "/" before what is inside it.
    return inside->isEmpty() ? whole : whole.left(std::max<qsizetype>(whole.size() - inside->size() - 1, 0));
  }
  return seenOccurrence(component, context);
}

// add_feature's `component` of a new joint made in the component chosen to
// hold its picks, the active one staying active (mitcad#1856).
std::function<void(QJsonObject&, const CommandState&)> intoHolder(const CommandContext& context) {
  return [&context](QJsonObject& command, const CommandState& state) {
    const QString holder = chosenHolder(state, context);
    if (!holder.isEmpty()) {
      command.insert(QStringLiteral("component"), holder);
    }
  };
}

// The name of the occurrence a path from the root names; the root's
// component name for the root's own geometry.
QString occurrenceNameAt(const QString& path, const CommandContext& context) {
  if (path.isEmpty()) {
    return componentName(kRoot, context);
  }
  QString name;
  eachOccurrence(context, [&path, &name](const QJsonObject& node, const QString& at) {
    if (at == path) {
      name = str(node, "name");
    }
  });
  return name.isEmpty() ? componentName(occurrenceComponent(path, context), context) : name;
}

// An occurrence, as the inputs of components keep it: a component picked in
// the browser, or the occurrence that places a body clicked in the view.
SelectionItem occurrenceItem(const SelectionItem& item) {
  SelectionItem occurrence{SelectKind::Component, QString(), QString(), QString()};
  occurrence.occurrence = item.occurrence;
  if (item.kind == SelectKind::Component) {
    occurrence.owner = item.owner;
  }
  return occurrence;
}

bool isPlaced(const SelectionItem& item) { return !item.occurrence.isEmpty(); }

// Whether an occurrence (a path from the root) holds occurrences of its own.
bool placesOccurrences(const QString& path, const CommandContext& context) {
  if (path.isEmpty()) {
    return false;
  }
  const QString inside = path + QLatin1Char('/');
  bool found = false;
  eachOccurrence(context, [&inside, &found](const QJsonObject&, const QString& at) {
    found = found || at.startsWith(inside);
  });
  return found;
}

// The ghost of side A (mitcad#147): while `other` waits for its pick, A is
// see-through and not pickable, so that geometry behind it can be picked.
// With a component chosen (a holder, an edit) that is the occurrence placed
// directly in it that A lies in; before a holder is known, a pick deeper
// than that, or on a sub-assembly's own bodies, ghosts only its own
// occurrence's bodies, so that B can lie in the same sub-assembly and the
// holder question then come (mitcad#2027, jointSideGhost). Once both are
// picked the preview shows A where the joint puts it, normally.
std::function<QStringList(const SelectionItem&, const CommandState&, const CommandContext&)>
ghostUntilPicked(const QString& other) {
  return [other](const SelectionItem& item, const CommandState& state, const CommandContext& context) {
    if (!state.items(other).isEmpty()) {
      return QStringList();
    }
    // A constraint row's state: the holder and an edit's component are the
    // command's.
    const CommandState whole = state.whole();
    const auto path = pathFrom(item, placingPaths(jointComponent(whole, context), context));
    const bool chosen =
        !whole.text(QStringLiteral("component")).isEmpty() || !chosenHolder(whole, context).isEmpty();
    const bool holds = !chosen && path && !path->isEmpty() && placesOccurrences(item.occurrence, context);
    const QString ghost = jointSideGhost(item.occurrence, path, chosen, holds);
    return ghost.isEmpty() ? QStringList() : QStringList{ghost};
  };
}

// --- Origins

constexpr SelectFilter kOriginKinds = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex |
                                      SelectKind::SketchCurve | SelectKind::SketchPoint |
                                      kConstructionGeometry;

// Geometry that gives a joint a frame (reference/assemblies.md, "Kinds and frames"):
// planar, cylindrical, conical, spherical and toroidal faces; straight and
// circular edges and sketch curves; points, axes and planes.
bool givesFrame(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Face:
    return item.geometry != QStringLiteral("other");
  case SelectKind::Edge:
    return item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("circle");
  case SelectKind::SketchCurve:
    return item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("circle") ||
           item.geometry == QStringLiteral("arc");
  default:
    return true;
  }
}

// An input of an origin: construction geometry counts, the origin's as its
// light bulb shows it or from the browser (mitcad#1030).
InputDef originInput(const QString& id, const QString& label, const QString& tip, int min = 1) {
  return selectionInput(id, label, kOriginKinds, min, 1).withTooltip(tip).withAccepts(givesFrame);
}

// An origin of a joint's or a constraint's side (mitcad#6000): Joint's
// Origin A and B, As-Built Joint's Motion Origin, Constraint's and each
// Constraint Set row's Geometry 1 and 2. A side carries its occurrence's
// path, so it also takes another component's origin plane, axis or point
// from that component's Origin folder in the Browser, and the root's own
// while another component is active (InputDef::takesOtherOrigins). Joint
// Origin, a feature of the active component, keeps originInput. A side
// whose pick is gone takes the clicks when the joint is edited (mitcad#7366).
InputDef sideOriginInput(const QString& id, const QString& label, const QString& tip, int min = 1) {
  return originInput(id, label, tip, min).withOtherOrigins().withRepickWhenGone();
}

// The occurrence the pick of `side` lies in, by its path from the root;
// none while that side has no pick.
std::optional<QString> sideOccurrence(const CommandState& state, const QString& side) {
  const Selection& items = state.items(side);
  return items.isEmpty() ? std::nullopt : std::optional<QString>(items.first().occurrence);
}

// A second pick that takes nothing on the occurrence the pick of `side`
// lies in, matched by its whole path (jointSideBTakes): Joint's origin B
// (mitcad#3033, GitHub mitcad/Mitcad#1039), As-Built Joint's component B
// and Constraint's and Constraint Set's geometry 2 and second face
// (mitcad#3067). Also once it is picked and is picked again, when the first
// is no ghost: the view's pick filter then skips the first pick's
// geometry, so that where two equal occurrences coincide the hover and a
// click take the other's under it. `state` is the input's scope (a
// Constraint Set row's state for a row's input), so a row's pick is kept
// apart from its own row's first pick. A click on the first pick's
// occurrence with nothing else there shows `hint`. The builds' own checks
// of two picks on one occurrence stay. `takes` is the rule: jointSideBTakes
// for a second pick, jointSideATakes for a first one (apartFromSecond).
using ApartRule = bool (*)(const QString&, const std::optional<QString>&);
InputDef apartFrom(InputDef input, const QString& side, const QString& hint, ApartRule takes = jointSideBTakes) {
  const SelectFilter kinds = input.filter;
  input.withPickRule([kinds](const CommandState&) { return kinds; },
                     [side, takes](const SelectionItem& item, const CommandState& state) {
                       return takes(item.occurrence, sideOccurrence(state, side));
                     })
      .withRefusedHint([side, hint, takes](const SelectionItem& item, const CommandState& state) {
        return takes(item.occurrence, sideOccurrence(state, side)) ? QString() : hint;
      });
  return input;
}

// The reverse (mitcad#3082): a first pick (Joint's origin A, As-Built
// Joint's component A, Constraint's and each Constraint Set row's geometry
// 1) picked again once the second (`b`) is set takes nothing on the second
// pick's occurrence (jointSideATakes), so that where two occurrences
// coincide a click takes the other's. Before the second is picked it takes
// anything, so its ghost (ghostUntilPicked) and the first click are as
// before. A refused click shows `hint`; the builds' checks stay.
InputDef apartFromSecond(InputDef input, const QString& hint) {
  return apartFrom(std::move(input), QStringLiteral("b"), hint, jointSideATakes);
}

// Constraint's and Constraint Set's geometry 1 apart from geometry 2's
// occurrence when picked again (mitcad#3082). A center's second face lies
// on geometry 2's occurrence (ConstraintSetDef's check), so geometry 2's
// is the one to keep apart from.
InputDef apartFromGeometry2(InputDef input) {
  return apartFromSecond(std::move(input),
                         QObject::tr("That is on the component of geometry 2: pick geometry on another component."));
}

// Constraint's and Constraint Set's geometry 2 and second face apart from
// geometry 1's occurrence (mitcad#3067): every constraint type relates two
// occurrences (ConstraintSetDef's check: a and b never on one occurrence,
// a center's second face on b's), so no type leaves one occurrence to both.
InputDef apartFromGeometry1(InputDef input) {
  return apartFrom(std::move(input), QStringLiteral("a"),
                   QObject::tr("That is on the component of geometry 1: pick geometry on another component."));
}

QJsonObject originOf(const SelectionItem& item, const QString& path) {
  QJsonObject origin{{QStringLiteral("geometry"), item.reference()}};
  if (!path.isEmpty()) {
    origin.insert(QStringLiteral("occurrence"), path);
  }
  return origin;
}

// The item of a definition's origin, with its path from the root; invalid
// when no input can show it (fixed geometry). A part's mount frame, which
// BUILD joins parts by, shows as its frame (mitcad#1885). An origin with a
// frame given in part (`frame_override`, a BUILD corner's turn and shift)
// is shown by its geometry only where the panel keeps the override
// (`keepsOverride`: Joint, As-Built Joint, Constraint; keptOverride).
SelectionItem originItem(const QJsonValue& value, const QString& prefix, const CommandContext& context,
                         bool keepsOverride = false) {
  const QJsonObject origin = value.toObject();
  if (!keepsOverride && origin.contains(QStringLiteral("frame_override"))) {
    return SelectionItem();
  }
  const QJsonValue geometry = origin.value(QStringLiteral("geometry"));
  const QJsonObject ref = geometry.toObject();
  SelectionItem item = ref.size() == 1 && ref.value(QStringLiteral("mount")).isString()
                           ? mountFrameItem(ref.value(QStringLiteral("mount")).toString())
                           : itemOf(geometry, context);
  if (item.isValid()) {
    item.occurrence = joinPath(prefix, str(origin, "occurrence"));
  }
  return item;
}

// --- An origin's frame override kept through an edit (mitcad#1885, GitHub
// mitcad/Mitcad#354): the hidden input `<input>_override` holds it with the
// item it was loaded on; OK writes it again while that item stays picked,
// and another pick drops it.

QString overrideInput(const QString& input) { return input + QStringLiteral("_override"); }

// The joint's `place` as loaded with origin B's geometry (mitcad#6892: a
// component mounted on a flat face, its distances from the face's edges);
// no input of the panel.
const QString kPlaceKept = QStringLiteral("place_kept");

// An item as the kept override names it: its reference and its path.
QString overrideItemKey(const SelectionItem& item) {
  const QJsonObject key{{QStringLiteral("geometry"), item.reference()}, {QStringLiteral("occurrence"), item.occurrence}};
  return QString::fromUtf8(QJsonDocument(key).toJson(QJsonDocument::Compact));
}

// Keeps a loaded origin's override in `textId` (an input's, or a row's
// whole key); nothing for an origin without one.
void loadOverride(CommandState& state, const QString& textId, const QJsonValue& origin, const SelectionItem& item) {
  const QJsonObject frameOverride = origin.toObject().value(QStringLiteral("frame_override")).toObject();
  if (frameOverride.isEmpty() || !item.isValid()) {
    state.setText(textId, QString());
    return;
  }
  const QJsonObject kept{{QStringLiteral("item"), overrideItemKey(item)},
                         {QStringLiteral("frame_override"), frameOverride}};
  state.setText(textId, QString::fromUtf8(QJsonDocument(kept).toJson(QJsonDocument::Compact)));
  qInfo().noquote() << QStringLiteral("Joint origin %1 keeps its frame override (%2)")
                           .arg(QString(textId).remove(QStringLiteral("_override")), item.logDescription());
}

// The override kept for `input` while its loaded item is still picked;
// empty otherwise.
QJsonObject keptOverride(const CommandState& state, const QString& input) {
  const Selection& items = state.items(input);
  if (items.isEmpty()) {
    return QJsonObject();
  }
  const QJsonObject kept = QJsonDocument::fromJson(state.text(overrideInput(input)).toUtf8()).object();
  if (kept.value(QStringLiteral("item")).toString() != overrideItemKey(items.first())) {
    return QJsonObject();
  }
  return kept.value(QStringLiteral("frame_override")).toObject();
}

// An origin of the panel's pick with its kept override.
QJsonObject withKeptOverride(QJsonObject origin, const CommandState& state, const QString& input) {
  const QJsonObject frameOverride = keptOverride(state, input);
  if (!frameOverride.isEmpty()) {
    origin.insert(QStringLiteral("frame_override"), frameOverride);
  }
  return origin;
}

// --- A direction for an origin on a point (mitcad#3185, GitHub
// mitcad/Mitcad#1044): Joint's optional input `<input>_direction` picks a
// straight edge, an axis or a face with an axis of the origin's component,
// which the origin's Z axis points along (`<input>_reverse`: the other
// way); the model keeps it as the origin's `direction`, a reference that
// turns the frame when the geometry turns. The origin stays at the point.

QString directionInput(const QString& input) { return input + QStringLiteral("_direction"); }

QString reverseInput(const QString& input) { return input + QStringLiteral("_reverse"); }

// A vertex, a sketch point, the origin or a construction point.
bool isPointPick(const SelectionItem& item) {
  return item.kind == SelectKind::Vertex || item.kind == SelectKind::SketchPoint || item.kind == SelectKind::Point;
}

// A straight or circular edge: its middle or its centre, which a
// direction aims too (mitcad#5789).
bool isEdgePick(const SelectionItem& item) {
  return item.kind == SelectKind::Edge &&
         (item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("circle"));
}

// An origin that takes a direction: on a point, or on an edge (mitcad#5789:
// a corner or an edge of a face, the face giving Z).
bool pointPicked(const CommandState& state, const QString& input) {
  const Selection& items = state.items(input);
  return !items.isEmpty() && (isPointPick(items.first()) || isEdgePick(items.first()));
}

// Geometry with an axis the model takes as a direction: a straight or
// circular edge, a sketch line, an origin or construction axis, a
// cylindrical, conical or toroidal face; or a plane, whose normal it takes
// (mitcad#5789): a planar face, an origin or construction plane, a joint
// origin.
bool givesDirection(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Edge:
    return item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("circle");
  case SelectKind::SketchCurve:
    return item.geometry == QStringLiteral("line");
  case SelectKind::Face:
    return item.geometry == QStringLiteral("cylinder") || item.geometry == QStringLiteral("cone") ||
           item.geometry == QStringLiteral("torus") || item.geometry == QStringLiteral("plane");
  case SelectKind::Axis:
  case SelectKind::Plane:
    return true;
  default:
    return false;
  }
}

// The direction of `input`'s origin as the model takes it: while the
// origin is on a point and the direction on the same occurrence; empty
// otherwise.
QJsonObject directionOf(const CommandState& state, const QString& input) {
  const Selection& directions = state.items(directionInput(input));
  if (!pointPicked(state, input) || directions.isEmpty() ||
      directions.first().occurrence != state.items(input).first().occurrence) {
    return QJsonObject();
  }
  QJsonObject direction{{QStringLiteral("geometry"), directions.first().reference()}};
  if (state.checked(reverseInput(input))) {
    direction.insert(QStringLiteral("reverse"), true);
  }
  return direction;
}

// The direction pick of `input` and its Reverse. Shown while the origin is
// on a point once both origins are picked: before that origin A is a
// ghost while B waits for its pick, and no click reaches it. An origin on
// an edge has a whole frame of its own: its row shows only while it holds
// a direction (a face's, from a click on a face's corner or edge point,
// mitcad#5789), so that a joint of two edges still needs no more picks
// and the panel does not move on to an optional Direction. Picks only on
// the origin's occurrence.
QVector<InputDef> directionInputs(const QString& input, const QString& label, const QString& tip) {
  const QString direction = directionInput(input);
  const auto shown = [input, direction](const CommandState& state) {
    const Selection& items = state.items(input);
    if (items.isEmpty() || state.items(QStringLiteral("a")).isEmpty() || state.items(QStringLiteral("b")).isEmpty()) {
      return false;
    }
    return isPointPick(items.first()) || (isEdgePick(items.first()) && !state.items(direction).isEmpty());
  };
  const SelectFilter kinds =
      SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Face | SelectKind::Axis | SelectKind::Plane;
  const auto onOrigin = [input](const SelectionItem& item, const CommandState& state) {
    const auto at = sideOccurrence(state, input);
    return at && item.occurrence == *at;
  };
  InputDef pick =
      selectionInput(direction, label, kinds, 0, 1).withTooltip(tip).withAccepts(givesDirection).withVisible(shown);
  // The origin's component's own origin axis or plane from its Origin
  // folder too, whichever component that is (mitcad#6000).
  pick.withOtherOrigins();
  pick.withPickRule([kinds](const CommandState&) { return kinds; }, onOrigin)
      .withRefusedHint([onOrigin](const SelectionItem& item, const CommandState& state) {
        return onOrigin(item, state)
                   ? QString()
                   : QObject::tr("Pick an edge, an axis or a flat face of the component the origin is on.");
      });
  const auto reversible = [shown, direction](const CommandState& state) {
    return shown(state) && !state.items(direction).isEmpty();
  };
  return {pick, flipInput(reverseInput(input), QObject::tr("Reverse"))
                    .withTooltip(QObject::tr("Points the Z axis the other way along the direction"))
                    .withVisible(reversible)};
}

// Keeps a loaded origin's direction in its inputs; none for an origin
// without one.
void loadDirection(CommandState& state, const QString& input, const QJsonValue& origin, const SelectionItem& item,
                   const CommandContext& context) {
  const QJsonObject direction = origin.toObject().value(QStringLiteral("direction")).toObject();
  SelectionItem picked;
  if (!direction.isEmpty() && item.isValid()) {
    picked = itemOf(direction.value(QStringLiteral("geometry")), context);
    picked.occurrence = item.occurrence;
  }
  state.setItems(directionInput(input), picked.isValid() ? Selection{picked} : Selection());
  state.setChecked(reverseInput(input), direction.value(QStringLiteral("reverse")).toBool());
}

// Why a joint's panel cannot hold a definition, in words (mitcad#1885):
// empty when it can. `origins` are the origins' keys of the definition (or
// of a row).
QString originsRefusal(const QJsonObject& def, const QStringList& origins, const CommandContext& context) {
  for (const QString& key : origins) {
    if (def.contains(key) && !originItem(def.value(key), QString(), context, true).isValid()) {
      return QObject::tr("An origin is geometry the panel cannot show, such as a fixed point, axis or plane.");
    }
  }
  return QString();
}

struct Frame {
  gp_Pnt origin;
  gp_Dir x = gp_Dir(1, 0, 0);
  gp_Dir y = gp_Dir(0, 1, 0);
  gp_Dir z = gp_Dir(0, 0, 1);
};

Frame frameOf(const QJsonObject& frame) {
  Frame result;
  result.origin = pointOf(frame.value(QStringLiteral("origin")));
  result.x = gp_Dir(vectorOf(frame.value(QStringLiteral("x_axis"))));
  result.y = gp_Dir(vectorOf(frame.value(QStringLiteral("y_axis"))));
  result.z = gp_Dir(vectorOf(frame.value(QStringLiteral("z_axis"))));
  return result;
}

// The frame an origin gives at the marker, in the design; with the
// override an edit keeps (mitcad#1885) and the direction of an origin on a
// point (mitcad#3185).
std::optional<Frame> originFrame(const SelectionItem& item, const CommandContext& context,
                                 const QJsonObject& frameOverride = QJsonObject(),
                                 const QJsonObject& direction = QJsonObject()) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_frame")},
                      {QStringLiteral("geometry"), item.reference()}};
  if (!item.occurrence.isEmpty()) {
    request.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  if (!frameOverride.isEmpty()) {
    request.insert(QStringLiteral("frame_override"), frameOverride);
  }
  if (!direction.isEmpty()) {
    request.insert(QStringLiteral("direction"), direction);
  }
  try {
    return frameOf(context.queryObject(request));
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// The frame of the first of `inputs` that has a pick: the joint's handles
// stand on origin B once it is picked, else on A.
std::optional<Frame> pickedFrame(const CommandState& state, const CommandContext& context,
                                 const QStringList& inputs) {
  for (const QString& input : inputs) {
    const Selection& items = state.items(input);
    if (!items.isEmpty()) {
      if (auto frame = originFrame(items.first(), context, keptOverride(state, input), directionOf(state, input))) {
        return frame;
      }
    }
  }
  return std::nullopt;
}

using HandleMaker = std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)>;

// The offset: an arrow along the frame's Z axis.
HandleMaker offsetHandle(const QStringList& inputs) {
  return [inputs](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
    const auto frame = pickedFrame(state, context, inputs);
    if (!frame) {
      return std::nullopt;
    }
    return arrow(frame->origin, frame->z);
  };
}

// The angle: a ring about the frame's Z axis, 0 along its X axis.
HandleMaker angleHandle(const QStringList& inputs) {
  return [inputs](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
    const auto frame = pickedFrame(state, context, inputs);
    if (!frame) {
      return std::nullopt;
    }
    Manipulator handle = ring(frame->origin, frame->z);
    handle.reference = frame->x;
    return handle;
  };
}

// --- Where the preview puts the joint's sides (mitcad#1745)

const QString kPreviewPlacements = QStringLiteral("preview_placements");

// A preview's report came (CommandDef::previewReported): the occurrences it
// places elsewhere, by their paths from the root, kept for the handles.
// Nothing to compute again.
bool keepPlacements(QJsonObject& report, CommandState& state) {
  QJsonObject placed;
  if (report.value(QStringLiteral("status")).toString() == QStringLiteral("ok")) {
    for (const QJsonValue& value : report.value(QStringLiteral("placements")).toArray()) {
      const QJsonObject placement = value.toObject();
      placed.insert(str(placement, "path"), placement.value(QStringLiteral("transform")));
    }
  }
  state.setObject(kPreviewPlacements, placed);
  return false;
}

// Whether the shown preview places the occurrence of `item` elsewhere: it,
// or an occurrence that holds it.
bool movedInPreview(const SelectionItem& item, const CommandState& state) {
  const QJsonObject placed = state.object(kPreviewPlacements);
  for (auto it = placed.begin(); it != placed.end(); ++it) {
    if (item.occurrence == it.key() || item.occurrence.startsWith(it.key() + QLatin1Char('/'))) {
      return true;
    }
  }
  return false;
}

// Where the shown preview moves a pick (CommandDef::pickMoved): an origin
// on a component the preview places elsewhere is drawn there, as the move
// from where the design has the component.
std::optional<gp_Trsf> pickMovedInPreview(const SelectionItem& item, const CommandState& state,
                                          const CommandContext& context) {
  const QJsonObject placed = state.object(kPreviewPlacements);
  for (auto it = placed.begin(); it != placed.end(); ++it) {
    if (item.occurrence != it.key() && !item.occurrence.startsWith(it.key() + QLatin1Char('/'))) {
      continue;
    }
    const auto before = worldOf(it.key(), context);
    if (!before) {
      return std::nullopt;
    }
    return trsfOf(it.value().toArray()) * before->Inverted();
  }
  return std::nullopt;
}

// The frame Joint's handles stand on, at the joint's origin: origin B's,
// where A moves onto it (the offset along its Z axis, the angle about it
// from its X axis). When the preview moves B's side instead (A's is held
// by ground or by other joints), origin A's as Flip turns it, its Z axis
// reversed: the offset's arrow then reaches where B's origin goes, and the
// angle's ring turns as B turns.
// `onA` (when given) tells whether it is origin A's frame.
std::optional<Frame> jointHandleFrame(const CommandState& state, const CommandContext& context,
                                      bool* onA = nullptr) {
  if (onA != nullptr) {
    *onA = false;
  }
  const Selection& a = state.items(QStringLiteral("a"));
  const Selection& b = state.items(QStringLiteral("b"));
  if (!a.isEmpty() && !b.isEmpty() && movedInPreview(b.first(), state) && !movedInPreview(a.first(), state)) {
    if (auto frame = originFrame(a.first(), context, keptOverride(state, QStringLiteral("a")),
                                 directionOf(state, QStringLiteral("a")))) {
      if (!state.checked(QStringLiteral("flip"))) {
        // Half a turn about X: Z and Y reversed.
        frame->z.Reverse();
        frame->y.Reverse();
      }
      if (onA != nullptr) {
        *onA = true;
      }
      return frame;
    }
  }
  return pickedFrame(state, context, {QStringLiteral("b"), QStringLiteral("a")});
}

// --- Where a click would put an origin, shown before it (mitcad#4350,
// GitHub mitcad/Mitcad#1496)

// Where an origin on `item` lands, in words, by the rows of reference/assemblies.md
// "Kinds and frames": the caption of the hover's marker.
QString originCaption(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Face:
    if (item.geometry == QStringLiteral("cylinder") || item.geometry == QStringLiteral("cone")) {
      return QObject::tr("Axis point");
    }
    if (item.geometry == QStringLiteral("sphere")) {
      return QObject::tr("Sphere center");
    }
    if (item.geometry == QStringLiteral("torus")) {
      return QObject::tr("Torus center");
    }
    return QObject::tr("Face center");
  case SelectKind::Edge:
    return item.geometry == QStringLiteral("circle") ? QObject::tr("Circle center") : QObject::tr("Edge midpoint");
  case SelectKind::SketchCurve:
    if (item.geometry == QStringLiteral("circle")) {
      return QObject::tr("Circle center");
    }
    return item.geometry == QStringLiteral("arc") ? QObject::tr("Arc center") : QObject::tr("Line start");
  case SelectKind::Axis:
    return QObject::tr("Line start");
  case SelectKind::Plane:
    return QObject::tr("Plane origin");
  default:
    return QObject::tr("Point");
  }
}

// --- A point of a face as an origin (mitcad#5789, GitHub
// mitcad/Mitcad#1154: "select a face to choose the side that comes in
// contact and then choose the point")
//
// While Origin A, Origin B or the Motion Origin takes picks, the pointer on
// a planar face shows the point a click there gives: within kFacePointPixels
// of one of the face's corners, its straight edges' middles or its circular
// edges' centres (Place On's snap points), that point, its arrow along the
// face's outward normal; elsewhere the face's middle, as before. The middle
// is a snap point too, so that it stays pickable on a small face. A click on
// a corner or an edge's point picks the vertex or the edge with the face as
// its direction (one pick; Direction A/B shows the face).
//
// The reach is 16 px, not the 10 px the ticket named: within 8 px of a
// corner the pointer picks the vertex itself and within 6 px of an edge the
// edge (PickContext.hpp: kVertexSensitivity, kEdgeSensitivity), before the
// face, so a 10 px reach left a corner a ring of about one pixel on the face.
constexpr double kFacePointPixels = 16.0;

struct FaceSnap {
  gp_Pnt local;        // in the component's coordinates
  SelectionItem item;  // the vertex or the edge; the face itself for its middle
  QString caption;
};

// A planar face's snap points, found once per face (the hover asks at each
// move of the pointer): the face's frame from the model (its middle and
// outward normal in its component's coordinates) and its points from its
// body.
struct FaceSnaps {
  QString key;
  std::shared_ptr<geometry::Shape> body;
  gp_Dir normal;
  std::vector<FaceSnap> snaps;
};

std::vector<FaceSnaps>& faceSnapCache() {
  static std::vector<FaceSnaps> cache;
  return cache;
}

// A command's caches of the model's answers (the face snaps above, the
// offsets' snaps below) are of one session: emptied when a panel starts.
void clearJointCaches();

QString itemKey(const SelectionItem& item) {
  return QStringLiteral("%1|%2|%3|%4").arg(static_cast<int>(item.kind)).arg(item.owner, item.name, item.occurrence);
}

bool isPlanarFace(const SelectionItem& item) {
  return item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane");
}

// The face's frame in its own component's coordinates (the joint_frame
// query's `local`): its middle and outward normal.
std::optional<Frame> localFrame(const SelectionItem& item, const CommandContext& context) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_frame")},
                      {QStringLiteral("geometry"), item.reference()}};
  if (!item.occurrence.isEmpty()) {
    request.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  try {
    return frameOf(context.queryObject(request).value(QStringLiteral("local")).toObject());
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

const FaceSnaps* faceSnapsOf(const SelectionItem& face, const CommandContext& context) {
  if (!isPlanarFace(face)) {
    return nullptr;
  }
  const auto body = context.bodyShape(face.owner);
  if (!body) {
    return nullptr;
  }
  const QString key = itemKey(face);
  std::vector<FaceSnaps>& cache = faceSnapCache();
  for (const FaceSnaps& known : cache) {
    if (known.key == key && known.body == body) {
      return &known;
    }
  }
  const auto frame = localFrame(face, context);
  const auto found = body->find_faces(face.name.toStdString());
  if (!frame || found.empty()) {
    return nullptr;
  }
  FaceSnaps snaps;
  snaps.key = key;
  snaps.body = body;
  snaps.normal = frame->z;
  // The middle first: the point a click elsewhere on the face gives.
  snaps.snaps.push_back({frame->origin, face, QObject::tr("Face center")});
  const TopoDS_Face shape = body->face(found.front());
  QSet<int> seen;
  for (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More(); edges.Next()) {
    const int index = body->edge_index(edges.Current());
    if (index < 0 || seen.contains(index) || body->edge_name(index).empty()) {
      continue;
    }
    seen.insert(index);
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    SelectionItem edge{SelectKind::Edge, face.owner, QString::fromStdString(body->edge_name(index)), QString()};
    edge.occurrence = face.occurrence;
    if (curve.GetType() == GeomAbs_Line) {
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      if (a.Distance(b) > 1e-9) {
        edge.geometry = QStringLiteral("line");
        snaps.snaps.push_back({gp_Pnt((a.XYZ() + b.XYZ()) / 2.0), edge, QObject::tr("Edge midpoint")});
      }
    } else if (curve.GetType() == GeomAbs_Circle) {
      edge.geometry = QStringLiteral("circle");
      snaps.snaps.push_back({curve.Circle().Location(), edge, QObject::tr("Circle center")});
    }
  }
  QSet<int> corners;
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX); vertices.More(); vertices.Next()) {
    const int index = body->vertex_index(vertices.Current());
    if (index < 0 || corners.contains(index) || body->vertex_name(index).empty()) {
      continue;
    }
    corners.insert(index);
    SelectionItem vertex{SelectKind::Vertex, face.owner, QString::fromStdString(body->vertex_name(index)), QString()};
    vertex.occurrence = face.occurrence;
    snaps.snaps.push_back({BRep_Tool::Pnt(TopoDS::Vertex(vertices.Current())), vertex, QObject::tr("Corner")});
  }
  // A handful of faces at most: the hover goes from face to face.
  if (cache.size() >= 16) {
    cache.erase(cache.begin());
  }
  cache.push_back(std::move(snaps));
  return &cache.back();
}

// The snap point of a planar face nearest to where the pointer is on it
// (`face.at`, in its component's coordinates), within kFacePointPixels;
// the face's middle elsewhere. None without the pointer's place.
std::optional<FaceSnap> faceSnapAt(const SelectionItem& face, const FaceSnaps& snaps, const CommandContext& context) {
  if (!face.at || snaps.snaps.empty()) {
    return std::nullopt;
  }
  const gp_Pnt at((*face.at)[0], (*face.at)[1], (*face.at)[2]);
  gp_Pnt world = at;
  if (const auto placed = worldOf(face.occurrence, context)) {
    world.Transform(*placed);
  }
  const double pixel = context.pixelSize(world);
  const double reach = std::isfinite(pixel) && pixel > 0.0 ? kFacePointPixels * pixel : 0.5;
  const FaceSnap* best = nullptr;
  double nearest = reach;
  for (const FaceSnap& snap : snaps.snaps) {
    const double distance = snap.local.Distance(at);
    if (distance <= nearest) {
      nearest = distance;
      best = &snap;
    }
  }
  return best != nullptr ? *best : snaps.snaps.front();
}

// The frame an origin's hover marker shows, cached per item and its
// state's override and direction (a joint_frame query): asked at each move
// of the pointer while a face's points are offered.
struct HoverFrame {
  QString key;
  std::optional<Frame> frame;
};

std::vector<HoverFrame>& hoverFrameCache() {
  static std::vector<HoverFrame> cache;
  return cache;
}

std::optional<Frame> hoverFrameOf(const SelectionItem& item, const QJsonObject& frameOverride,
                                  const QJsonObject& direction, const CommandContext& context) {
  std::vector<HoverFrame>& cache = hoverFrameCache();
  const QString key = itemKey(item) + QString::fromUtf8(QJsonDocument(frameOverride).toJson(QJsonDocument::Compact)) +
                      QString::fromUtf8(QJsonDocument(direction).toJson(QJsonDocument::Compact));
  for (const HoverFrame& known : cache) {
    if (known.key == key) {
      return known.frame;
    }
  }
  if (cache.size() >= 16) {
    cache.erase(cache.begin());
  }
  cache.push_back({key, originFrame(item, context, frameOverride, direction)});
  return cache.back().frame;
}

// The provisional marker of what a click on `item` would give one of the
// origin inputs `origins` (CommandDef::hoverMarker): the frame the model's
// joint_frame resolves for it as the click's pick would (originFrame, with
// the override an edit keeps while the item is the one it was loaded on
// and the direction of an origin on a point), at its origin with an arrow
// along its Z axis, captioned with what it lands on (originCaption); drawn
// where the preview moves the item's component, as the pick's handles are.
// None when the model cannot give a frame. With `facePoints` (Joint's
// origins and As-Built Joint's Motion Origin, mitcad#5789) a planar face
// offers its points (faceSnapAt): asked at each move of the pointer, each
// item's frame and points found once (no query per move); without, asked
// once per hovered item (hoverMarkerByItem, Joint Origin's Geometry).
std::function<std::optional<PreviewMarker>(const QString&, const SelectionItem&, const CommandState&,
                                           const CommandContext&)>
originHoverMarker(const QStringList& origins, bool facePoints = false) {
  return [origins, facePoints](const QString& input, const SelectionItem& item, const CommandState& state,
                               const CommandContext& context) -> std::optional<PreviewMarker> {
    if (!origins.contains(input) || !givesFrame(item)) {
      return std::nullopt;
    }
    if (facePoints) {
      if (const FaceSnaps* snaps = faceSnapsOf(item, context)) {
        const auto snap = faceSnapAt(item, *snaps, context);
        if (snap && snap->item.kind != SelectKind::Face) {
          gp_Pnt point = snap->local;
          gp_Dir z = snaps->normal;
          if (const auto placed = worldOf(item.occurrence, context)) {
            point.Transform(*placed);
            z.Transform(*placed);
          }
          if (const auto moved = pickMovedInPreview(item, state, context)) {
            point.Transform(*moved);
            z.Transform(*moved);
          }
          PreviewMarker marker{snap->caption, point};
          marker.direction = z;
          marker.captioned = true;
          return marker;
        }
      }
    }
    // The inputs as the click would leave them: the item picked.
    CommandState clicked = state;
    clicked.setItems(input, Selection{item});
    const QJsonObject frameOverride = keptOverride(clicked, input);
    const QJsonObject direction = directionOf(clicked, input);
    const auto frame = facePoints ? hoverFrameOf(item, frameOverride, direction, context)
                                  : originFrame(item, context, frameOverride, direction);
    if (!frame) {
      return std::nullopt;
    }
    gp_Pnt point = frame->origin;
    gp_Dir z = frame->z;
    if (const auto moved = pickMovedInPreview(item, state, context)) {
      point.Transform(*moved);
      z.Transform(*moved);
    }
    PreviewMarker marker{originCaption(item), point};
    marker.direction = z;
    marker.captioned = true;
    return marker;
  };
}

// A click on a planar face for an origin input (InputDef::onPick,
// mitcad#5789): within kFacePointPixels of its corners or edges' points it picks
// that vertex or edge with the face as the origin's direction, as the
// hover showed it; elsewhere the face, as before, and a face direction left
// from such a pick is dropped. Logged for the UI tests.
void pickFacePoint(const QString& input, const SelectionItem& raw, CommandState& state,
                   const CommandContext& context) {
  if (!isPlanarFace(raw)) {
    return;
  }
  const FaceSnaps* snaps = faceSnapsOf(raw, context);
  const auto snap = snaps != nullptr ? faceSnapAt(raw, *snaps, context) : std::nullopt;
  SelectionItem face = raw;
  face.at.reset();
  if (!snap || snap->item.kind == SelectKind::Face) {
    const Selection& directions = state.items(directionInput(input));
    if (!directions.isEmpty() && directions.first().kind == SelectKind::Face &&
        directions.first().geometry == QStringLiteral("plane")) {
      state.setItems(directionInput(input), Selection());
    }
    return;
  }
  state.setItems(input, Selection{snap->item});
  state.setItems(directionInput(input), Selection{face});
  state.setChecked(reverseInput(input), false);
  qInfo().noquote() << QStringLiteral("Joint origin %1: %2 on %3, aimed along it")
                           .arg(input, snap->caption, face.logDescription());
}

// The answers of the `joint_offset_snaps` query by their requests
// (offsetSnapsOf, mitcad#5789): one per state the handles are made in.
QHash<QString, QJsonObject>& offsetSnapCache() {
  static QHash<QString, QJsonObject> cache;
  return cache;
}

// The answers of the `joint_gap` query by their requests (threadsOf,
// mitcad#6756).
QHash<QString, QJsonObject>& threadsCache() {
  static QHash<QString, QJsonObject> cache;
  return cache;
}

void clearJointCaches() {
  faceSnapCache().clear();
  hoverFrameCache().clear();
  offsetSnapCache().clear();
  threadsCache().clear();
}

// X Offset's and Y Offset's arrows (mitcad#4298): the offsets go along the
// joint's X and Y axes as Angle turns them, so on origin B's frame the
// arrows are its X and Y axes turned by Angle about Z. On origin A's frame
// (the preview moves B's side) Angle has turned it already, and its Y axis
// is reversed with Z (jointHandleFrame): the arrows reach where B's origin
// goes, Y along the frame's Y and X against the frame's X.
// --- Offsets measured from faces (mitcad#5789)
//
// Each of X Offset, Y Offset and Z Offset may be measured from a reference
// of each side (the model's `offset_from`): the picks beside its value
// (`<field>_from`: one on origin A's component and one on origin B's, the
// newest per side kept), its value then the distance from B's reference to
// A's along the joint's axis. Picking or clearing them keeps where the
// joint places the part: a number turns into the distance, or back into
// the plain offset (an expression stays as typed). A drag of the offset's
// arrow stops where a planar face of one side lies flush with a parallel
// face of the other (the model's `joint_offset_snaps`, one query per
// state, cached): both faces highlighted while it stands there; released
// there, the row takes the two faces as its reference at 0 mm. A row
// measured from two planar faces at a distance other than 0 mm keeps that
// distance (mitcad#5927): its drag also stops where another pair of those
// faces lies that far apart, measured the same way (each flush value plus
// the distance, from the same cached answer); released there, the row
// takes that pair at the distance it had.

const QStringList kOffsetFields = {QStringLiteral("x_offset"), QStringLiteral("y_offset"), QStringLiteral("offset")};

QString fromInput(const QString& field) { return field + QStringLiteral("_from"); }

// The reference the value was last measured from, as offsetReferenceOf gave
// it (compact JSON): what a change of the picks converts the value from.
QString keptFromInput(const QString& field) { return field + QStringLiteral("_from_kept"); }

// The snap a drag of the field's arrow stands at (compact JSON: its faces
// and value); empty elsewhere.
QString snapInput(const QString& field) { return field + QStringLiteral("_snap"); }

// While a drag of the field's arrow lasts, the distance its row kept from
// its faces when the drag began (compact JSON: `distance` in mm, the row's
// `text` and `expression` then; mitcad#5927); empty otherwise.
QString spacingInput(const QString& field) { return field + QStringLiteral("_spacing"); }

// The field's name in the log (X Offset).
QString offsetLabel(const QString& field) {
  if (field == QStringLiteral("x_offset")) {
    return QStringLiteral("X Offset");
  }
  return field == QStringLiteral("y_offset") ? QStringLiteral("Y Offset") : QStringLiteral("Z Offset");
}

// The reference's name, its field's tooltip and accessible name.
QString referenceLabel(const QString& field) {
  if (field == QStringLiteral("x_offset")) {
    return QObject::tr("X Offset Reference");
  }
  return field == QStringLiteral("y_offset") ? QObject::tr("Y Offset Reference") : QObject::tr("Z Offset Reference");
}

// A number from a value's text (defined with Animate below).
double plainValue(const QString& text, bool turn);

QString compactText(const QJsonObject& object) {
  return object.isEmpty() ? QString() : QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

QJsonObject objectOf(const QString& text) { return QJsonDocument::fromJson(text.toUtf8()).object(); }

// What a reference of an offset may be: a planar face, a straight or
// circular edge, a vertex, a sketch point or curve, a plane, an axis or a
// point (the model checks that it is square to the offset's axis).
bool givesOffsetReference(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Face:
    return item.geometry == QStringLiteral("plane");
  case SelectKind::Edge:
    return isEdgePick(item);
  case SelectKind::SketchCurve:
    return item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("circle") ||
           item.geometry == QStringLiteral("arc");
  default:
    return true;
  }
}

// The joint's origins as the queries take them: paths from the joint's
// component, with the overrides and directions the joint would get; none
// before both are picked.
std::optional<std::pair<QJsonObject, QJsonObject>> sidesOf(const CommandState& state, const CommandContext& context) {
  const QStringList paths = placingPaths(jointComponent(state, context), context);
  QJsonObject sides[2];
  const QString inputs[2] = {QStringLiteral("a"), QStringLiteral("b")};
  for (int i = 0; i < 2; ++i) {
    const Selection& items = state.items(inputs[i]);
    if (items.isEmpty()) {
      return std::nullopt;
    }
    const auto path = pathFrom(items.first(), paths);
    if (!path) {
      return std::nullopt;
    }
    sides[i] = withKeptOverride(originOf(items.first(), *path), state, inputs[i]);
    const QJsonObject direction = directionOf(state, inputs[i]);
    if (!direction.isEmpty()) {
      sides[i].insert(QStringLiteral("direction"), direction);
    }
  }
  return std::pair{sides[0], sides[1]};
}

// An offset row's reference as the model takes it (`{a, b}`, paths from
// the joint's component): its pick on origin A's component and the one on
// origin B's; empty until it has both.
QJsonObject offsetReferenceOf(const CommandState& state, const CommandContext& context, const QString& field) {
  const auto a = sideOccurrence(state, QStringLiteral("a"));
  const auto b = sideOccurrence(state, QStringLiteral("b"));
  if (!a || !b) {
    return QJsonObject();
  }
  const QStringList paths = placingPaths(jointComponent(state, context), context);
  QJsonObject reference;
  for (const SelectionItem& item : state.items(fromInput(field))) {
    const QString side = item.occurrence == *a ? QStringLiteral("a")
                         : item.occurrence == *b ? QStringLiteral("b")
                                                 : QString();
    const auto path = side.isEmpty() ? std::nullopt : pathFrom(item, paths);
    if (path) {
      reference.insert(side, originOf(item, *path));
    }
  }
  return reference.size() == 2 ? reference : QJsonObject();
}

// --- Gap (mitcad#6756)
//
// Between two threaded ends the model puts the outside end's shoulder at
// the inside end's rim plus the Gap, and Z Offset goes on from there. The
// field is shown for such a pair alone; empty (Auto) it is the ends' own
// default. A Z Offset measured between faces gives the depth itself: no
// Gap then.

const QString kGap = QStringLiteral("gap");
// The Gap as the edited joint has it, kept while the field is not shown.
const QString kGapKept = QStringLiteral("gap_kept");
// What the joint of a pipe laid aslant is aimed at (Piping): no field shows
// it, and an edit keeps it.
const QString kAimKept = QStringLiteral("aim_kept");

// What the two origins are as threaded ends (the `joint_gap` query's
// `threads`), cached by its request; empty for others, before both are
// picked and when the model cannot tell.
QJsonObject threadsOf(const CommandState& state, const CommandContext& context) {
  const auto sides = sidesOf(state, context);
  if (!sides) {
    return QJsonObject();
  }
  const QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_gap")},
                            {QStringLiteral("a"), sides->first},
                            {QStringLiteral("b"), sides->second},
                            {QStringLiteral("flip"), state.checked(QStringLiteral("flip"))},
                            {QStringLiteral("component"), jointComponent(state, context)}};
  const QString key = compactText(request);
  QHash<QString, QJsonObject>& cache = threadsCache();
  if (const auto known = cache.constFind(key); known != cache.constEnd()) {
    return *known;
  }
  if (cache.size() >= 64) {
    cache.clear();
  }
  QJsonObject threads;
  try {
    threads = context.queryObject(request).value(QStringLiteral("threads")).toObject();
  } catch (const std::exception&) {
    threads = QJsonObject();
  }
  cache.insert(key, threads);
  if (!threads.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Joint Gap: threaded ends, origin %1 outside, default %2")
                             .arg(threads.value(QStringLiteral("outside")).toString().toUpper(),
                                  lengthText(threads.value(QStringLiteral("default_gap")).toDouble(), context));
  }
  return threads;
}

// Whether the joint has a Gap: both ends threaded, and Z Offset not
// measured between faces.
bool gapOffered(const CommandState& state, const CommandContext& context) {
  return offsetReferenceOf(state, context, QStringLiteral("offset")).isEmpty() && !threadsOf(state, context).isEmpty();
}

// The Gap the joint gets: the field's while it is shown (none when empty:
// the ends' default), else the one the edited joint has.
QString gapOf(const CommandState& state, const CommandContext& context) {
  return gapOffered(state, context) ? state.expression(kGap).trimmed() : state.text(kGapKept).trimmed();
}

// The `joint_offset_snaps` answer for the field in this state, with the
// offset's reference `from` (empty: none), cached by its request; none
// before both origins are picked or when the model cannot answer.
std::optional<QJsonObject> offsetSnapsOf(const CommandState& state, const CommandContext& context,
                                         const QString& field, const QJsonObject& from) {
  const auto sides = sidesOf(state, context);
  if (!sides) {
    return std::nullopt;
  }
  double angle = state.value(QStringLiteral("angle"));
  if (!std::isfinite(angle)) {
    angle = 0.0;
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_offset_snaps")},
                      {QStringLiteral("a"), sides->first},
                      {QStringLiteral("b"), sides->second},
                      {QStringLiteral("field"), field},
                      {QStringLiteral("angle"), angle},
                      {QStringLiteral("flip"), state.checked(QStringLiteral("flip"))},
                      {QStringLiteral("component"), jointComponent(state, context)}};
  if (!from.isEmpty()) {
    request.insert(QStringLiteral("from"), from);
  }
  // Two threaded ends stand at their Gap (mitcad#6756), also as the plain
  // offset a reference just picked is reckoned from.
  if (const double gap = state.value(kGap);
      from.isEmpty() && std::isfinite(gap) && !threadsOf(state, context).isEmpty()) {
    request.insert(kGap, gap);
  }
  const QString key = compactText(request);
  QHash<QString, QJsonObject>& cache = offsetSnapCache();
  if (const auto known = cache.constFind(key); known != cache.constEnd()) {
    return known->isEmpty() ? std::nullopt : std::optional<QJsonObject>(*known);
  }
  if (cache.size() >= 64) {
    cache.clear();
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception&) {
    answer = QJsonObject();
  }
  cache.insert(key, answer);
  return answer.isEmpty() ? std::nullopt : std::optional<QJsonObject>(answer);
}

// How far the field's reference `from` shifts its value from the plain
// offset (the answer's `shift`); 0 without one or an answer. Z Offset
// without one goes on from where two threaded ends stand (mitcad#6756),
// which the answer's `shift` tells too.
double offsetShift(const CommandState& state, const CommandContext& context, const QString& field,
                   const QJsonObject& from) {
  if (from.isEmpty() && field != QStringLiteral("offset")) {
    return 0.0;
  }
  const auto snaps = offsetSnapsOf(state, context, field, from);
  return snaps ? snaps->value(QStringLiteral("shift")).toDouble() : 0.0;
}

// A length set as typed in the design's unit (lengthText).
void setLength(CommandState& state, const QString& field, double millimetres, const CommandContext& context) {
  const QString text = lengthText(millimetres, context);
  state.setText(field, text);
  state.setExpression(field, text);
  state.setValue(field, millimetres);
}

// The row's picks changed (InputDef::onChange): the value turns from what
// the reference it was measured from gave into what the new one gives, so
// that the joint places the part where it was; a cleared row is the plain
// offset again. An expression stays as typed.
void offsetReferenceChanged(const QString& field, CommandState& state, const CommandContext& context) {
  const QJsonObject was = objectOf(state.text(keptFromInput(field)));
  const QJsonObject now = offsetReferenceOf(state, context, field);
  if (was == now) {
    return;
  }
  state.setText(keptFromInput(field), compactText(now));
  const QString text = state.text(field).trimmed();
  const double value = text.isEmpty() ? 0.0 : plainValue(text, false);
  if (!std::isfinite(value) || !std::isfinite(state.value(field))) {
    return;
  }
  const double plain = state.value(field) + offsetShift(state, context, field, was);
  const double shown = plain - offsetShift(state, context, field, now);
  setLength(state, field, shown, context);
  qInfo().noquote() << QStringLiteral("Joint %1 %2: %3")
                           .arg(offsetLabel(field),
                                now.isEmpty() ? QStringLiteral("plain") : QStringLiteral("measured from faces"),
                                lengthText(shown, context));
}

// The picks of an offset's reference, beside its value: one on each side,
// the newest per side kept; shown once both origins are picked.
InputDef offsetReferenceInput(const QString& field) {
  const SelectFilter kinds = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::SketchCurve |
                             SelectKind::SketchPoint | kConstructionGeometry;
  const auto onSides = [](const SelectionItem& item, const CommandState& state) {
    const auto a = sideOccurrence(state, QStringLiteral("a"));
    const auto b = sideOccurrence(state, QStringLiteral("b"));
    return (a && item.occurrence == *a) || (b && item.occurrence == *b);
  };
  InputDef input =
      selectionInput(fromInput(field), referenceLabel(field), kinds, 0, 0)
          .withTooltip(QObject::tr("A face of each component the offset is measured between; 0 keeps them flush"))
          .withAccepts(givesOffsetReference)
          .withBesidePrevious()
          .withVisible([](const CommandState& state) {
            return !state.items(QStringLiteral("a")).isEmpty() && !state.items(QStringLiteral("b")).isEmpty();
          })
          .withOnPick(
              [field](const SelectionItem& raw, CommandState& state, const CommandContext&) {
                // The newest pick on each side stays.
                Selection& items = state.items(fromInput(field));
                Selection kept;
                for (auto it = items.crbegin(); it != items.crend(); ++it) {
                  const bool sideTaken = std::any_of(kept.cbegin(), kept.cend(), [&it](const SelectionItem& other) {
                    return other.occurrence == it->occurrence;
                  });
                  if (!sideTaken) {
                    kept.prepend(*it);
                  }
                }
                if (kept.size() != items.size()) {
                  items = kept;
                  qInfo().noquote() << QStringLiteral("Joint %1 From: %2 replaces the pick on its side")
                                           .arg(offsetLabel(field), raw.logDescription());
                }
              },
              false)
          .withOnChange([field](CommandState& state, const CommandContext& context) {
            offsetReferenceChanged(field, state, context);
          });
  input.withPickRule([kinds](const CommandState&) { return kinds; }, onSides)
      .withRefusedHint([onSides](const SelectionItem& item, const CommandState& state) {
        return onSides(item, state)
                   ? QString()
                   : QObject::tr("Pick a flat face, an edge, a point or a plane of one of the two components.");
      });
  return input;
}

// Loads an offset's reference from a definition: its picks and the
// reference they make, so that the value stays as loaded.
void loadOffsetReference(const QString& field, const QJsonObject& feature, CommandState& state,
                         const CommandContext& context) {
  const QJsonObject reference = feature.value(QStringLiteral("offset_from")).toObject().value(field).toObject();
  const QString prefix = pickedCopy(state, context);
  Selection picks;
  for (const QString& side : {QStringLiteral("a"), QStringLiteral("b")}) {
    const SelectionItem item = originItem(reference.value(side), prefix, context);
    if (item.isValid()) {
      picks.append(item);
    }
  }
  state.setItems(fromInput(field), picks);
  state.setText(keptFromInput(field), compactText(offsetReferenceOf(state, context, field)));
  state.setText(snapInput(field), QString());
  state.setText(spacingInput(field), QString());
}

// The distance (mm) a row measured from two planar faces keeps from them
// (mitcad#5927): its value when both its picks are faces (planar ones: the
// model takes no other face as a reference) and it is not 0; none for a
// plain row, another reference or 0 mm (those snap flush only).
std::optional<double> faceDistanceOf(const CommandState& state, const CommandContext& context,
                                     const QString& field) {
  const Selection& picks = state.items(fromInput(field));
  const bool faces = picks.size() == 2 && std::all_of(picks.cbegin(), picks.cend(), [](const SelectionItem& item) {
                       return item.kind == SelectKind::Face;
                     });
  if (!faces || offsetReferenceOf(state, context, field).isEmpty()) {
    return std::nullopt;
  }
  const double value = state.value(field);
  if (!std::isfinite(value) || std::abs(value) <= 1e-9) {
    return std::nullopt;
  }
  return value;
}

// The distance a drag of the field's arrow keeps: the one its row had when
// the drag began (spacingInput), before a drag the row's own.
std::optional<double> keptDistanceOf(const CommandState& state, const CommandContext& context,
                                     const QString& field) {
  const QString spacing = state.text(spacingInput(field));
  if (!spacing.isEmpty()) {
    const QJsonValue distance = objectOf(spacing).value(QStringLiteral("distance"));
    return distance.isDouble() ? std::optional<double>(distance.toDouble()) : std::nullopt;
  }
  return faceDistanceOf(state, context, field);
}

// The offset's arrow (in the axis colors, mitcad#5789, as Free Move's): at
// the plain offset its reference gives (the base), with the values where a
// face lies flush with one of the other side as its snaps, and for a row
// kept at a distance from faces those where a pair lies that far apart
// (mitcad#5927).
Manipulator offsetArrow(const gp_Pnt& at, const gp_Dir& way, ColorRole color, const QString& field,
                        const CommandState& state, const CommandContext& context) {
  Manipulator handle = arrow(at, way);
  handle.color = color;
  const QJsonObject from = offsetReferenceOf(state, context, field);
  if (const auto snaps = offsetSnapsOf(state, context, field, from)) {
    const double shift = snaps->value(QStringLiteral("shift")).toDouble();
    const auto distance = keptDistanceOf(state, context, field);
    handle.base = -shift;
    for (const QJsonValue& snap : snaps->value(QStringLiteral("snaps")).toArray()) {
      const double value = snap.toObject().value(QStringLiteral("value")).toDouble() - shift;
      handle.snapValues.push_back(value);
      if (distance) {
        handle.snapValues.push_back(value + *distance);
      }
    }
  }
  return handle;
}

// While a drag of the field's arrow stands at a snap (InputDef::onHandleDrag):
// that snap kept for its highlight and the release (with its `distance`
// when it keeps the row's, mitcad#5927); elsewhere none. Where a flush
// value and a kept distance meet, the row keeps its distance.
void offsetDragged(const QString& field, const CommandState& atStart, CommandState& state,
                   const CommandContext& context) {
  // The distance the row kept when the drag began, for the arrow made
  // while it lasts and the release.
  QString spacing;
  if (const auto distance = faceDistanceOf(atStart, context, field)) {
    spacing = compactText(QJsonObject{{QStringLiteral("distance"), *distance},
                                      {QStringLiteral("text"), atStart.text(field)},
                                      {QStringLiteral("expression"), atStart.expression(field)}});
  }
  state.setText(spacingInput(field), spacing);
  const auto distance = keptDistanceOf(state, context, field);
  QJsonObject standing;
  const QJsonObject from = offsetReferenceOf(state, context, field);
  if (const auto snaps = offsetSnapsOf(state, context, field, from)) {
    const double shift = snaps->value(QStringLiteral("shift")).toDouble();
    const double value = state.value(field);
    // The drag's value as its text gives it: to the text's 4 decimals in
    // the design's unit.
    double best = 0.5e-4 * context.unitMillimetres() + 1e-9;
    const auto consider = [&standing, &best, value](const QJsonObject& snap, double at) {
      const double off = std::abs(at - value);
      if (off < best) {
        best = off;
        standing = snap;
      }
    };
    const QJsonArray all = snaps->value(QStringLiteral("snaps")).toArray();
    if (distance) {
      for (const QJsonValue& each : all) {
        QJsonObject snap = each.toObject();
        const double at = snap.value(QStringLiteral("value")).toDouble() - shift + *distance;
        snap.insert(QStringLiteral("distance"), *distance);
        consider(snap, at);
      }
    }
    for (const QJsonValue& each : all) {
      const QJsonObject snap = each.toObject();
      consider(snap, snap.value(QStringLiteral("value")).toDouble() - shift);
    }
  }
  const QString text = compactText(standing);
  if (text != state.text(snapInput(field))) {
    state.setText(snapInput(field), text);
    const QString how = standing.isEmpty() ? QStringLiteral("free")
                        : standing.contains(QStringLiteral("distance"))
                            ? QStringLiteral("snapped at %1").arg(lengthText(*distance, context))
                            : QStringLiteral("snapped flush");
    qInfo().noquote() << QStringLiteral("Joint %1 drag %2").arg(offsetLabel(field), how);
  }
}

// The drag released at a snap (InputDef::onHandleReleased): the row takes
// the two faces as its reference, at 0 mm at a flush snap, at the distance
// it kept as it had it (its text or expression) at one of that distance
// (mitcad#5927). Elsewhere the row stays as the drag left it.
void offsetReleased(const QString& field, CommandState& state, const CommandContext& context) {
  const QJsonObject snap = objectOf(state.text(snapInput(field)));
  const QJsonObject spacing = objectOf(state.text(spacingInput(field)));
  state.setText(snapInput(field), QString());
  state.setText(spacingInput(field), QString());
  if (snap.isEmpty()) {
    return;
  }
  const QString prefix = pickedCopy(state, context);
  const SelectionItem a = originItem(snap.value(QStringLiteral("a")), prefix, context);
  const SelectionItem b = originItem(snap.value(QStringLiteral("b")), prefix, context);
  if (!a.isValid() || !b.isValid()) {
    return;
  }
  state.setItems(fromInput(field), Selection{a, b});
  state.setText(keptFromInput(field), compactText(offsetReferenceOf(state, context, field)));
  const QJsonValue distance = snap.value(QStringLiteral("distance"));
  if (!distance.isDouble()) {
    setLength(state, field, 0.0, context);
    qInfo().noquote() << QStringLiteral("Joint %1 snapped flush: face of %2 to face of %3")
                             .arg(offsetLabel(field), occurrenceNameAt(a.occurrence, context),
                                  occurrenceNameAt(b.occurrence, context));
    return;
  }
  const QString text = spacing.value(QStringLiteral("text")).toString();
  if (text.trimmed().isEmpty()) {
    setLength(state, field, distance.toDouble(), context);
  } else {
    state.setText(field, text);
    state.setExpression(field, spacing.value(QStringLiteral("expression")).toString(text));
    state.setValue(field, distance.toDouble());
  }
  qInfo().noquote() << QStringLiteral("Joint %1 snapped at %2: face of %3 to face of %4")
                           .arg(offsetLabel(field), lengthText(distance.toDouble(), context),
                                occurrenceNameAt(a.occurrence, context), occurrenceNameAt(b.occurrence, context));
}

// The faces a drag stands flush at, highlighted (CommandDef::marks).
std::vector<std::pair<SelectionItem, QColor>> offsetSnapMarks(const CommandState& state,
                                                              const CommandContext& context) {
  std::vector<std::pair<SelectionItem, QColor>> marks;
  for (const QString& field : kOffsetFields) {
    const QJsonObject snap = objectOf(state.text(snapInput(field)));
    if (snap.isEmpty()) {
      continue;
    }
    const QString prefix = pickedCopy(state, context);
    for (const QString& side : {QStringLiteral("a"), QStringLiteral("b")}) {
      const SelectionItem item = originItem(snap.value(side), prefix, context);
      if (item.isValid()) {
        marks.emplace_back(item, themeColor(ColorRole::HandleActive));
      }
    }
  }
  return marks;
}

HandleMaker jointSideOffsetHandle(bool alongY) {
  return [alongY](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
    bool onA = false;
    const auto frame = jointHandleFrame(state, context, &onA);
    if (!frame) {
      return std::nullopt;
    }
    const QString field = alongY ? QStringLiteral("y_offset") : QStringLiteral("x_offset");
    const ColorRole color = alongY ? ColorRole::AxisY : ColorRole::AxisX;
    if (onA) {
      return offsetArrow(frame->origin, alongY ? frame->y : frame->x.Reversed(), color, field, state, context);
    }
    double angle = state.value(QStringLiteral("angle"));
    if (!std::isfinite(angle)) {
      angle = 0.0;
    }
    const gp_Vec x(frame->x);
    const gp_Vec y(frame->y);
    const gp_Vec way = alongY ? x * -std::sin(angle) + y * std::cos(angle) : x * std::cos(angle) + y * std::sin(angle);
    return offsetArrow(frame->origin, gp_Dir(way), color, field, state, context);
  };
}

std::optional<Manipulator> jointOffsetHandle(const CommandState& state, const CommandContext& context) {
  const auto frame = jointHandleFrame(state, context);
  if (!frame) {
    return std::nullopt;
  }
  return offsetArrow(frame->origin, frame->z, ColorRole::AxisZ, QStringLiteral("offset"), state, context);
}

// Angle's ring in Z's color (mitcad#5789), about the joint's Z axis.
std::optional<Manipulator> jointAngleHandle(const CommandState& state, const CommandContext& context) {
  const auto frame = jointHandleFrame(state, context);
  if (!frame) {
    return std::nullopt;
  }
  Manipulator handle = ring(frame->origin, frame->z);
  handle.reference = frame->x;
  handle.color = ColorRole::AxisZ;
  return handle;
}

// --- A slider's axis in the preview (mitcad#4418)
//
// Slide Along names an axis of the joint's frame, not of the design: the
// preview shows the way the slider moves as a captioned arrow at the
// joint's origin, named as the panel names the motion (Slide X, Slide Y or
// Slide Z, as in Slide Y Limits).

QString slideAxisOf(const CommandState& state) {
  const QString axis = state.choice(QStringLiteral("slide_axis"));
  return axis.isEmpty() ? QStringLiteral("z") : axis;
}

gp_Dir frameAxis(const Frame& frame, const QString& axis) {
  if (axis == QStringLiteral("x")) {
    return frame.x;
  }
  return axis == QStringLiteral("y") ? frame.y : frame.z;
}

PreviewMarker slideAxisMarker(const gp_Pnt& at, const gp_Dir& way, const QString& axis) {
  PreviewMarker marker;
  marker.label = motionLabel(QStringLiteral("t") + axis);
  marker.point = at;
  marker.direction = way;
  marker.captioned = true;
  return marker;
}

// Joint's slider: the slide goes along origin B's axes, before Angle and
// Flip (reference/assemblies.md, "Kinds and frames"), so on origin B's frame the
// arrow is its axis: where A's side goes as the slide's value grows. When
// the preview moves B's side instead (jointHandleFrame gives origin A's
// frame, Angle turned in and Y and Z reversed), B's axes are that frame
// turned back by Angle, and the arrow points where B's side goes as the
// value grows: against B's axis, as the offsets' arrows point there.
std::vector<PreviewMarker> jointSlideMarkers(const CommandState& state, const CommandContext& context) {
  if (state.choice(QStringLiteral("kind")) != QStringLiteral("slider")) {
    return {};
  }
  bool onA = false;
  const auto frame = jointHandleFrame(state, context, &onA);
  if (!frame) {
    return {};
  }
  const QString axis = slideAxisOf(state);
  if (!onA) {
    return {slideAxisMarker(frame->origin, frameAxis(*frame, axis), axis)};
  }
  double angle = state.value(QStringLiteral("angle"));
  if (!std::isfinite(angle)) {
    angle = 0.0;
  }
  const gp_Vec x(frame->x);
  const gp_Vec y(frame->y);
  gp_Vec way(frame->z);
  if (axis == QStringLiteral("x")) {
    way = (x * std::cos(angle) + y * std::sin(angle)).Reversed();
  } else if (axis == QStringLiteral("y")) {
    way = x * -std::sin(angle) + y * std::cos(angle);
  }
  return {slideAxisMarker(frame->origin, gp_Dir(way), axis)};
}

// --- Limits and positions

QVector<InputDef> limitInputs() {
  QVector<InputDef> inputs;
  for (const QString& motion : kMotions) {
    const ValueKind kind = isTurn(motion) ? ValueKind::Angle : ValueKind::Length;
    const auto has = [motion](const CommandState& state) { return motionsIn(state).contains(motion); };
    const QString limit = QStringLiteral("limit_") + motion;
    const QString rest = QStringLiteral("rest_on_") + motion;
    const auto limited = [has, limit](const CommandState& state) { return has(state) && state.checked(limit); };
    const auto resting = [has, rest](const CommandState& state) { return has(state) && state.checked(rest); };
    inputs << checkInput(limit, QObject::tr("%1 Limits").arg(motionLabel(motion)), false)
                  .withTooltip(QObject::tr("The motion stays between a minimum and a maximum"))
                  .withVisible(has)
           << valueInput(QStringLiteral("min_") + motion, QObject::tr("Minimum"), kind,
                         isTurn(motion) ? QStringLiteral("-180 deg") : QStringLiteral("0 mm"))
                  .withTooltip(QObject::tr("The smallest value this motion of the joint may reach"))
                  .withVisible(limited)
           << valueInput(QStringLiteral("max_") + motion, QObject::tr("Maximum"), kind,
                         isTurn(motion) ? QStringLiteral("180 deg") : QStringLiteral("100 mm"))
                  .withTooltip(QObject::tr("The largest value this motion of the joint may reach"))
                  .withVisible(limited)
           << checkInput(rest, QObject::tr("%1 Rest").arg(motionLabel(motion)), false)
                  .withTooltip(QObject::tr("The value the motion is held at unless driven elsewhere"))
                  .withVisible(has)
           << valueInput(QStringLiteral("rest_") + motion, QObject::tr("Rest Value"), kind,
                         isTurn(motion) ? QStringLiteral("0 deg") : QStringLiteral("0 mm"))
                  .withTooltip(QObject::tr("The value this motion is held at unless driven or dragged"))
                  .withVisible(resting)
           // A drag's release sends the motion back to its rest value
           // (mitcad#2812, the limit's `return_on_release`).
           << checkInput(QStringLiteral("return_on_") + motion, QObject::tr("Return on Release"), false)
                  .withTooltip(QObject::tr("After a drag, the motion springs back to its rest value"))
                  .withVisible(resting);
  }
  return inputs;
}

QJsonObject limitsOf(const CommandState& state) {
  QJsonObject limits;
  for (const QString& motion : motionsIn(state)) {
    QJsonObject limit;
    if (state.checked(QStringLiteral("limit_") + motion)) {
      limit.insert(QStringLiteral("min"), state.expression(QStringLiteral("min_") + motion));
      limit.insert(QStringLiteral("max"), state.expression(QStringLiteral("max_") + motion));
    }
    if (state.checked(QStringLiteral("rest_on_") + motion)) {
      limit.insert(QStringLiteral("rest"), state.expression(QStringLiteral("rest_") + motion));
      if (state.checked(QStringLiteral("return_on_") + motion)) {
        limit.insert(QStringLiteral("return_on_release"), true);
      }
    }
    if (!limit.isEmpty()) {
      limits.insert(motion, limit);
    }
  }
  return limits;
}

void loadLimits(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QJsonObject limits = feature.value(QStringLiteral("limits")).toObject();
  for (auto it = limits.begin(); it != limits.end(); ++it) {
    const QString motion = it.key();
    const QJsonObject limit = it.value().toObject();
    if (limit.contains(QStringLiteral("min")) || limit.contains(QStringLiteral("max"))) {
      state.setChecked(QStringLiteral("limit_") + motion, true);
      loadValue(state, QStringLiteral("min_") + motion, limit.value(QStringLiteral("min")), feature, context);
      loadValue(state, QStringLiteral("max_") + motion, limit.value(QStringLiteral("max")), feature, context);
    }
    if (limit.contains(QStringLiteral("rest"))) {
      state.setChecked(QStringLiteral("rest_on_") + motion, true);
      loadValue(state, QStringLiteral("rest_") + motion, limit.value(QStringLiteral("rest")), feature, context);
      state.setChecked(QStringLiteral("return_on_") + motion,
                       limit.value(QStringLiteral("return_on_release")).toBool());
    }
  }
}

// Limits the panel can hold: a minimum with a maximum.
bool limitsEditable(const QJsonObject& feature) {
  const QJsonObject limits = feature.value(QStringLiteral("limits")).toObject();
  return std::all_of(limits.begin(), limits.end(), [](const QJsonValue& value) {
    const QJsonObject limit = value.toObject();
    return limit.contains(QStringLiteral("min")) == limit.contains(QStringLiteral("max"));
  });
}

// Why the panel cannot hold the limits, in words (mitcad#1885); empty when
// it can.
QString limitsRefusal(const QJsonObject& feature) {
  return limitsEditable(feature)
             ? QString()
             : QObject::tr("A limit has a minimum without a maximum, or a maximum without a minimum, which the "
                           "panel cannot hold.");
}

// The position a joint is driven to (Drive Joint, a drag) is kept through an
// edit, for the motions the kind still has.
void loadPosition(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  QJsonObject position;
  const QJsonObject stored = feature.value(QStringLiteral("position")).toObject();
  for (auto it = stored.begin(); it != stored.end(); ++it) {
    position.insert(it.key(), context.valueText(it.value(), str(feature, "uid")));
  }
  state.setText(QStringLiteral("position"), QString::fromUtf8(QJsonDocument(position).toJson(QJsonDocument::Compact)));
}

QJsonObject positionOf(const CommandState& state) {
  const QJsonObject stored = QJsonDocument::fromJson(state.text(QStringLiteral("position")).toUtf8()).object();
  QJsonObject position;
  for (const QString& motion : motionsIn(state)) {
    if (stored.contains(motion)) {
      position.insert(motion, stored.value(motion));
    }
  }
  return position;
}

// Where the free motions start when the joint places its moving side
// (mitcad#1745, the model's `start`): a new joint's at 0, so that its
// origins meet at the offset and angle; an edit keeps the joint's own, else
// takes them where the joint is (so that a new offset or angle moves the
// side by its change), and leaves out those it cannot tell. `joints` is
// jointList's: only their values are read, so the query need not write out
// the whole assembly's degrees of freedom too for each joint's tooltip
// (mitcad#6088).
const QString kStart = QStringLiteral("start");
const QString kStartLoaded = QStringLiteral("start_loaded");

void loadStart(const QJsonObject& feature, CommandState& state, const QJsonArray& joints) {
  QJsonObject start = feature.value(kStart).toObject();
  const QString uid = str(feature, "uid");
  const QJsonObject position = feature.value(QStringLiteral("position")).toObject();
  const QJsonObject limits = feature.value(QStringLiteral("limits")).toObject();
  for (const QJsonValue& value : joints) {
    const QJsonObject joint = value.toObject();
    if (str(joint, "uid") != uid) {
      continue;
    }
    const QJsonObject values = joint.value(QStringLiteral("values")).toObject();
    for (auto it = values.begin(); it != values.end(); ++it) {
      const bool driven = position.contains(it.key()) ||
                          limits.value(it.key()).toObject().contains(QStringLiteral("rest"));
      if (!driven && !start.contains(it.key()) && it.value().isDouble()) {
        start.insert(it.key(), it.value());
      }
    }
  }
  state.setObject(kStart, start);
  state.setObject(kStartLoaded, {{QStringLiteral("loaded"), true}});
}

QJsonObject startOf(const CommandState& state) {
  const QJsonObject kept = state.object(kStart);
  const bool loaded = state.object(kStartLoaded).value(QStringLiteral("loaded")).toBool();
  const QJsonObject position = positionOf(state);
  QJsonObject start;
  for (const QString& motion : motionsIn(state)) {
    if (position.contains(motion) || state.checked(QStringLiteral("rest_on_") + motion)) {
      continue; // driven: held at its value
    }
    if (kept.contains(motion)) {
      start.insert(motion, kept.value(motion));
    } else if (!loaded) {
      start.insert(motion, 0.0);
    }
  }
  return start;
}

void addMotions(QJsonObject& def, const CommandState& state) {
  const QString kind = state.choice(QStringLiteral("kind"));
  def.insert(QStringLiteral("kind"), kind);
  if (kind == QStringLiteral("slider") && state.choice(QStringLiteral("slide_axis")) != QStringLiteral("z")) {
    def.insert(QStringLiteral("slide_axis"), state.choice(QStringLiteral("slide_axis")));
  }
  const QJsonObject limits = limitsOf(state);
  if (!limits.isEmpty()) {
    def.insert(QStringLiteral("limits"), limits);
  }
  const QJsonObject position = positionOf(state);
  if (!position.isEmpty()) {
    def.insert(QStringLiteral("position"), position);
  }
}

void loadMotions(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  state.setChoice(QStringLiteral("kind"), str(feature, "kind"));
  state.setChoice(QStringLiteral("slide_axis"), feature.value(QStringLiteral("slide_axis")).toString(QStringLiteral("z")));
  loadLimits(feature, state, context);
  loadPosition(feature, state, context);
}

QVector<InputDef> kindInputs() {
  return {
      // Rows of icon buttons (mitcad#5789): each button's tooltip its
      // option's label, then the row's.
      choiceInput(QStringLiteral("kind"), QObject::tr("Type"), kJointKinds, QStringLiteral("rigid"))
          .withTooltip(QObject::tr("How the components may move against each other"))
          .withChoiceIcons(kJointKindIcons),
      choiceInput(QStringLiteral("slide_axis"), QObject::tr("Slide Along"), kSlideAxes, QStringLiteral("z"))
          .withTooltip(QObject::tr("The axis of the joint's frame the slider moves along"))
          .withChoiceIcons(kSlideAxisIcons)
          .withVisible([](const CommandState& state) { return state.choice(QStringLiteral("kind")) == QStringLiteral("slider"); }),
  };
}

// --- What the log says after OK

QJsonObject jointsOf(const CommandContext& context) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("joints")}});
  } catch (const std::exception&) {
    return QJsonObject();
  }
}

// The entry of a list with the newest uid that `fits`.
QJsonObject newest(const QJsonArray& entries, const std::function<bool(const QJsonObject&)>& fits) {
  QJsonObject found;
  for (const QJsonValue& value : entries) {
    const QJsonObject entry = value.toObject();
    if (fits(entry) && (found.isEmpty() || uidNumber(str(entry, "uid")) > uidNumber(str(found, "uid")))) {
      found = entry;
    }
  }
  return found;
}

QString valuesText(const QJsonObject& values) {
  QStringList parts;
  for (const QString& motion : kMotions) {
    if (values.contains(motion)) {
      parts << QStringLiteral("%1 %2").arg(motion, loggedValue(motion, values.value(motion).toDouble()));
    }
  }
  return parts.join(QStringLiteral(", "));
}

// "Joint1 (revolute): placed, rz 30 deg, moved O2; DOF 1" (a failure: its
// error), as the `joints` query has a joint; with the degrees of freedom of
// its component.
QString jointLine(const QJsonObject& joint, const QJsonObject& joints) {
  QString line = QStringLiteral("%1 (%2): %3").arg(str(joint, "name"), str(joint, "kind"), str(joint, "state"));
  const QString error = str(joint, "error");
  if (!error.isEmpty()) {
    line += QStringLiteral(": ") + error;
  }
  const QString values = valuesText(joint.value(QStringLiteral("values")).toObject());
  if (!values.isEmpty()) {
    line += QStringLiteral(", ") + values;
  }
  QStringList moved;
  for (const QJsonValue& uid : joint.value(QStringLiteral("moved")).toArray()) {
    moved << uid.toString();
  }
  if (!moved.isEmpty()) {
    line += QStringLiteral(", moved ") + moved.join(QStringLiteral(" "));
  }
  for (const QJsonValue& value : joints.value(QStringLiteral("dof")).toArray()) {
    const QJsonObject dof = value.toObject();
    if (str(dof, "component") == str(joint, "component")) {
      line += QStringLiteral("; DOF %1").arg(dof.value(QStringLiteral("total")).toInt());
    }
  }
  return line;
}

// A feature made in the component that holds its picks rather than in the
// active one (mitcad#1856): the status line says so, "Joint1 made in
// Assembly, which holds both picks"; the log line's addition, empty for one
// made in the active component.
QString madeInHolder(const QString& name, const QString& component, int picks, const CommandContext& context) {
  const QString made = component.isEmpty() ? kRoot : component;
  if (made == activeComponent(context)) {
    return QString();
  }
  const QString holder = componentName(made, context);
  const QString text = picks == 2 ? QObject::tr("%1 made in %2, which holds both picks").arg(name, holder)
                                  : QObject::tr("%1 made in %2, which holds all its picks").arg(name, holder);
  if (auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&context))) {
    host->showStatus(text, NoticeLevel::Information);
  }
  return QStringLiteral("; made in %1, which holds the picks").arg(holder);
}

QString addedJoint(const CommandContext& context, const QString& type, const QString& what) {
  const QJsonObject joints = jointsOf(context);
  const QJsonObject joint = newest(joints.value(QStringLiteral("joints")).toArray(),
                                   [&type](const QJsonObject& entry) { return str(entry, "type") == type; });
  if (joint.isEmpty()) {
    return QStringLiteral("Added %1").arg(what);
  }
  return QStringLiteral("Added %1 %2").arg(what, jointLine(joint, joints)) +
         madeInHolder(str(joint, "name"), str(joint, "component"), 2, context);
}

// --- Joint

Built originsOf(const CommandState& state, const CommandContext& context, const QStringList& inputs,
                QJsonObject& def) {
  // Both picks on one component: no component's joint joins them
  // (mitcad#1856), said in words.
  if (inputs.size() == 2 && !state.items(inputs[0]).isEmpty() && !state.items(inputs[1]).isEmpty() &&
      state.items(inputs[0]).first().occurrence == state.items(inputs[1]).first().occurrence) {
    return Built::failure(QObject::tr("Both picks are on %1: a joint joins two different components.")
                              .arg(occurrenceNameAt(state.items(inputs[0]).first().occurrence, context)),
                          inputs[1]);
  }
  const QString component = jointComponent(state, context);
  const QStringList paths = placingPaths(component, context);
  for (const QString& input : inputs) {
    const Selection& items = state.items(input);
    if (items.isEmpty()) {
      continue;
    }
    const auto path = pathFrom(items.first(), paths);
    if (!path) {
      return Built::failure(QObject::tr("Select geometry inside %1, the component the joint goes into.")
                                .arg(componentName(component, context)),
                            input);
    }
    QJsonObject origin = withKeptOverride(originOf(items.first(), *path), state, input);
    // Joint's direction of an origin on a point (mitcad#3185).
    const QJsonObject direction = directionOf(state, input);
    if (!direction.isEmpty()) {
      origin.insert(QStringLiteral("direction"), direction);
    }
    def.insert(input, origin);
  }
  return Built::of(def);
}

// --- Animate (mitcad#1790): the motion a panel makes played back and forth
// from its preview, nothing changed (DocumentHost::animatePanelMotion).

const QString kAnimate = QStringLiteral("animate");
// A motion without limits: a slide this far either way (mm), a turn once
// round, as Animate Joint plays it.
constexpr double kFreeSlide = 25.0;
constexpr double kFullTurn = 6.283185307179586;

using PanelMotionOf =
    std::function<std::optional<DocumentHost::PanelMotion>(const CommandState&, const CommandContext&)>;

// The choice of the motion to play and its Play button; the button's call
// is set by withAnimate once the command has its build.
InputDef animateInput(std::function<Choices(const CommandState&)> motions) {
  return choiceInput(kAnimate, QObject::tr("Animate"), {}, QString())
      .withTooltip(QObject::tr("The motion Play shows"))
      .withChoices(motions)
      .withVisible([motions](const CommandState& state) { return !motions(state).isEmpty(); })
      .withButton(QObject::tr("Play"), QObject::tr("Plays the motion back and forth in the preview; nothing changes"),
                  nullptr);
}

// The chosen option of `choices`, else the first.
QString chosen(const CommandState& state, const Choices& choices) {
  const QString choice = state.choice(kAnimate);
  for (const auto& option : choices) {
    if (option.first == choice) {
      return choice;
    }
  }
  return choices.isEmpty() ? QString() : choices.first().first;
}

// Play: the panel's motion (`motionOf`) to the main window, which stops it
// when it plays already; a change of the definition or of the chosen
// motion stops it too.
void withAnimate(CommandDef& def, PanelMotionOf motionOf) {
  for (InputDef& input : def.inputs) {
    if (input.id != kAnimate) {
      continue;
    }
    input.onButton = [build = def.build, motionOf](const CommandState& state, const CommandContext& model) {
      auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&model));
      if (host == nullptr) {
        return;
      }
      std::optional<DocumentHost::PanelMotion> motion = motionOf(state, model);
      if (!motion) {
        host->showStatus(QObject::tr("There is no motion to animate."), NoticeLevel::Hint);
        return;
      }
      motion->inputs = [build](const CommandState& now, const CommandContext& context) -> QByteArray {
        return compactJson(build(now, context).def) + QByteArrayLiteral("|") + now.choice(kAnimate).toUtf8();
      };
      host->animatePanelMotion(*motion);
    };
  }
}

// A range to play: through the limits, else a full turn from `start` or a
// slide of kFreeSlide either way.
void playRange(DocumentHost::PanelMotion& motion, double min, double max) {
  if (std::isfinite(min) && std::isfinite(max) && max > min) {
    motion.low = min;
    motion.high = max;
  } else if (motion.turn) {
    motion.low = motion.start;
    motion.high = motion.start + kFullTurn;
  } else {
    motion.low = motion.start - kFreeSlide;
    motion.high = motion.start + kFreeSlide;
  }
}

// A number from a value's text as a joint's `position` keeps it ("45 deg",
// "12 mm", a bare number in mm or radians); NaN for an expression.
double plainValue(const QString& text, bool turn) {
  static const QRegularExpression plain(
      QStringLiteral(R"(^\s*(-?[0-9]*\.?[0-9]+(?:[eE][-+]?[0-9]+)?)\s*(deg|mm)?\s*$)"));
  const QRegularExpressionMatch match = plain.match(text);
  if (!match.hasMatch()) {
    return std::numeric_limits<double>::quiet_NaN();
  }
  const double number = match.captured(1).toDouble();
  return turn && match.captured(2) == QStringLiteral("deg") ? number * kFullTurn / 360.0 : number;
}

// A joint's definition with `motion` driven to `value`: its position, not
// where it starts (Play's frames, mitcad#1790; a limit field's preview,
// mitcad#5096).
QJsonObject drivenAt(QJsonObject def, const QString& motion, double value) {
  QJsonObject driven = def.value(QStringLiteral("position")).toObject();
  driven.insert(motion, value);
  def.insert(QStringLiteral("position"), driven);
  QJsonObject start = def.value(kStart).toObject();
  start.remove(motion);
  if (start.isEmpty()) {
    def.remove(kStart);
  } else {
    def.insert(kStart, start);
  }
  return def;
}

// The Joint panel's motions: the kind's free motions.
Choices jointMotionChoices(const CommandState& state) {
  Choices motions;
  for (const QString& motion : motionsIn(state)) {
    motions.append({motion, motionLabel(motion)});
  }
  return motions;
}

// The order Animate's icon buttons stand in (mitcad#5789): every kind's
// motions come in its own order (motionsOf: Slide Z, Turn Z; Slide X,
// Slide Y, Turn Z; Turn Z, Turn Y, Turn X), so that its first, which Play
// plays while none is chosen, is the first button, shown pressed.
const QStringList kAnimateOrder = {QStringLiteral("tx"), QStringLiteral("ty"), QStringLiteral("tz"),
                                   QStringLiteral("rz"), QStringLiteral("ry"), QStringLiteral("rx")};

// Joint's Animate (mitcad#5789): what is chosen there is mostly the kind of
// motion, so each motion is an icon button (kMotionIcons: a slide a straight
// arrow, a turn an arc), its tooltip its label (Slide X …), with Play after
// the row. A kind of one motion (Revolute, Slider) shows no button, only
// Play, whose tooltip names the motion it plays. Constraint Set's Animate
// stays a drop-down (animateInput).
InputDef jointAnimateInput() {
  Choices every;
  for (const QString& motion : kAnimateOrder) {
    every.append({motion, motionLabel(motion)});
  }
  return choiceInput(kAnimate, QObject::tr("Animate"), every, QString())
      .withTooltip(QObject::tr("The motion Play shows"))
      .withChoiceIcons(kMotionIcons)
      .withChoices([](const CommandState& state) {
        const Choices motions = jointMotionChoices(state);
        return motions.size() > 1 ? motions : Choices();
      })
      .withVisible([](const CommandState& state) { return !motionsIn(state).isEmpty(); })
      .withButton(QObject::tr("Play"), QObject::tr("Plays the motion back and forth in the preview; nothing changes"),
                  nullptr)
      .withButtonTooltip([](const CommandState& state) {
        const QString motion = chosen(state, jointMotionChoices(state));
        return motion.isEmpty()
                   ? QString()
                   : QObject::tr("Plays %1 back and forth in the preview; nothing changes").arg(motionLabel(motion));
      });
}

// The Joint panel's motion: the chosen one of the kind's free motions,
// played from where the panel's preview has it (its rest value, the
// position an edit keeps, its start), as its `position` in each frame.
std::optional<DocumentHost::PanelMotion> jointPanelMotion(const CommandState& state, const CommandContext&) {
  const QString motion = chosen(state, jointMotionChoices(state));
  if (motion.isEmpty()) {
    return std::nullopt;
  }
  DocumentHost::PanelMotion panel;
  panel.label = QStringLiteral("Joint");
  panel.motion = motion;
  panel.turn = isTurn(motion);
  const QJsonValue kept = state.object(kStart).value(motion);
  const QJsonObject position = QJsonDocument::fromJson(state.text(QStringLiteral("position")).toUtf8()).object();
  double start = state.checked(QStringLiteral("rest_on_") + motion) ? state.value(QStringLiteral("rest_") + motion)
                                                                    : std::numeric_limits<double>::quiet_NaN();
  if (!std::isfinite(start) && position.contains(motion)) {
    start = plainValue(position.value(motion).toString(), panel.turn);
  }
  if (!std::isfinite(start)) {
    start = kept.isDouble() ? kept.toDouble() : 0.0;
  }
  panel.start = start;
  const bool limited = state.checked(QStringLiteral("limit_") + motion);
  playRange(panel, limited ? state.value(QStringLiteral("min_") + motion) : std::numeric_limits<double>::quiet_NaN(),
            limited ? state.value(QStringLiteral("max_") + motion) : std::numeric_limits<double>::quiet_NaN());
  panel.at = [motion](const QJsonObject& def, double value) { return drivenAt(def, motion, value); };
  return panel;
}

// The preview of a Joint's or As-Built Joint's limit field that has the
// keyboard (mitcad#5096): its Minimum, Maximum or Rest Value shown as the
// motion's `position`, as Play's frames are, while the panel shows that
// field. Nothing moves for a value that is not a number yet, nor while the
// position the joint keeps is outside the limits: the model's own error
// then says so, as OK would meet it.
QJsonObject jointFocusedPreview(const QJsonObject& def, const QString& input, const CommandState& state) {
  QString motion;
  QString needs;
  for (const auto& [prefix, check] : {std::pair{QStringLiteral("min_"), QStringLiteral("limit_")},
                                      std::pair{QStringLiteral("max_"), QStringLiteral("limit_")},
                                      std::pair{QStringLiteral("rest_"), QStringLiteral("rest_on_")}}) {
    if (input.startsWith(prefix)) {
      motion = input.mid(prefix.size());
      needs = check + motion;
      break;
    }
  }
  if (!kMotions.contains(motion) || !motionsIn(state).contains(motion) || !state.checked(needs)) {
    return def;
  }
  const double value = state.value(input);
  if (!std::isfinite(value)) {
    return def;
  }
  const QJsonValue kept = def.value(QStringLiteral("position")).toObject().value(motion);
  const double at = kept.isDouble() ? kept.toDouble() : plainValue(kept.toString(), isTurn(motion));
  if (std::isfinite(at) && state.checked(QStringLiteral("limit_") + motion)) {
    const double min = state.value(QStringLiteral("min_") + motion);
    const double max = state.value(QStringLiteral("max_") + motion);
    if ((std::isfinite(min) && at < min) || (std::isfinite(max) && at > max)) {
      return def;
    }
  }
  return drivenAt(def, motion, value);
}

} // namespace

// Where a pick puts a point, as a joint origin on it (mitcad#5474,
// OriginPoint.hpp: Move/Copy's points).
std::optional<gp_Pnt> originPointOf(const SelectionItem& item, const CommandContext& context) {
  const auto frame = originFrame(item, context);
  if (!frame) {
    return std::nullopt;
  }
  return frame->origin;
}

QString originPointCaption(const SelectionItem& item) { return originCaption(item); }

CommandDef jointCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.joint");
  def.name = QObject::tr("Joint");
  def.icon = QStringLiteral("joint");
  def.tooltip = QObject::tr("Joins two components at origins on their geometry, and says how they may move");
  def.shortcut = QKeySequence(Qt::Key_J);
  def.keywords = {QStringLiteral("assembly"), QStringLiteral("hinge"), QStringLiteral("pivot"),
                  QStringLiteral("connect"), QStringLiteral("revolute"), QStringLiteral("slider")};
  def.featureType = QStringLiteral("joint");
  // A click on a planar face near a corner or an edge's point picks that
  // point aimed along the face (mitcad#5789).
  const auto facePoint = [](const QString& input) {
    return [input](const SelectionItem& raw, CommandState& state, const CommandContext& context) {
      pickFacePoint(input, raw, state, context);
    };
  };
  def.inputs = {
      // Never B's occurrence when picked again (mitcad#3082).
      apartFromSecond(sideOriginInput(QStringLiteral("a"), QObject::tr("Origin A"),
                                  QObject::tr("A face, edge, point, axis or plane of the component that moves onto B"))
                          .withGhosts(ghostUntilPicked(QStringLiteral("b")))
                          .withOnPick(facePoint(QStringLiteral("a")), false),
                      QObject::tr("That is on the component of origin B: pick origin A on another component.")),
      apartFrom(sideOriginInput(QStringLiteral("b"), QObject::tr("Origin B"),
                            QObject::tr("A face, edge, point, axis or plane of another component"))
                    .withOnPick(facePoint(QStringLiteral("b")), false),
                QStringLiteral("a"),
                QObject::tr("That is on the component of origin A: pick origin B on another component.")),
  };
  // An origin on a point aimed along an edge or an axis (mitcad#3185), or
  // along a face's normal (mitcad#5789).
  def.inputs += directionInputs(
      QStringLiteral("a"), QObject::tr("Direction A"),
      QObject::tr("An edge, axis or flat face of origin A's component that its Z axis points along"));
  def.inputs += directionInputs(
      QStringLiteral("b"), QObject::tr("Direction B"),
      QObject::tr("An edge, axis or flat face of origin B's component that its Z axis points along"));
  def.inputs += kindInputs();
  // An offset's value, then beside it the faces it is measured between
  // (mitcad#5789); its arrow snaps flush, and at the distance a row kept
  // from faces has (mitcad#5927).
  const auto offsetRow = [](InputDef value) -> QVector<InputDef> {
    const QString field = value.id;
    value
        .withHandleDrag(
            [field](int, const CommandState& atStart, CommandState& state, const CommandContext& context) {
              offsetDragged(field, atStart, state, context);
            })
        .withHandleReleased(
            [field](CommandState& state, const CommandContext& context) { offsetReleased(field, state, context); });
    return {value, offsetReferenceInput(field)};
  };
  // Across the joint's Z axis (mitcad#4298), above Z Offset along it. The
  // `offset` field is named Z Offset beside X Offset and Y Offset
  // (mitcad#5683): the stored key stays `offset`.
  def.inputs += offsetRow(
      valueInput(QStringLiteral("x_offset"), QObject::tr("X Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the joint's X axis as Angle turns it"))
          .withManipulator(jointSideOffsetHandle(false)));
  def.inputs += offsetRow(
      valueInput(QStringLiteral("y_offset"), QObject::tr("Y Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the joint's Y axis as Angle turns it"))
          .withManipulator(jointSideOffsetHandle(true)));
  def.inputs += offsetRow(
      valueInput(QStringLiteral("offset"), QObject::tr("Z Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the joint's Z axis"))
          .withManipulator(jointOffsetHandle));
  // How far a joint of two threaded ends is left open (mitcad#6756).
  def.inputs += {
      valueInput(kGap, QObject::tr("Gap"), ValueKind::Length, QString())
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the shoulder of one thread to the rim of the other; empty: the parts' default"))
          .withAuto([](const CommandState& state, const CommandContext& context) {
            const QJsonValue gap = threadsOf(state, context).value(QStringLiteral("default_gap"));
            return gap.isDouble() ? lengthText(gap.toDouble(), context) : QString();
          })
          .withVisible(
              askedWhenIdle(context, [&context](const CommandState& state) { return gapOffered(state, context); })),
      hidden(kGapKept),
      hidden(kAimKept),
  };
  def.inputs += {
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("About the joint's Z axis"))
          .withManipulator(jointAngleHandle),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Turns origin A over: a face onto a face")),
  };
  def.inputs += limitInputs();
  // The motion it makes played back and forth from the preview (mitcad#1790).
  def.inputs += {jointAnimateInput()};
  def.inputs += {hidden(QStringLiteral("component")), hidden(QStringLiteral("position"))};
  // Origin A's and B's frame overrides as loaded (mitcad#1885).
  def.inputs += {hidden(overrideInput(QStringLiteral("a"))), hidden(overrideInput(QStringLiteral("b")))};
  // The component that holds the picks, when the question made it the
  // joint's (or declined it; mitcad#1856).
  def.inputs += {hidden(QStringLiteral("holder")), hidden(QStringLiteral("kept"))};
  // Each offset's reference as its value was last measured from, and the
  // snap its arrow's drag stands at (mitcad#5789), and the distance the row
  // kept from its faces while that drag lasts (mitcad#5927).
  for (const QString& field : kOffsetFields) {
    def.inputs += {hidden(keptFromInput(field)), hidden(snapInput(field)), hidden(spacingInput(field))};
  }
  // The faces a drag of an offset's arrow stands flush at.
  def.marks = [&context](const CommandState& state) { return offsetSnapMarks(state, context); };
  // The caches of the model's answers are of one session (mitcad#5789).
  def.init = [](CommandState&, const CommandContext&) { clearJointCaches(); };
  // Named after its type, and renamed when an edit changes it, as
  // Preferences > Assembly asks (mitcad#5485).
  def.addOptions = [holder = intoHolder(context)](QJsonObject& command, const CommandState& state) {
    holder(command, state);
    addKindNaming(command, KindNaming::Joints);
  };
  def.editOptions = [](QJsonObject& command, const CommandState&) {
    addKindFollowing(command, KindNaming::Joints);
  };
  // The default name the panel shows (mitcad#6699), by the Type before the
  // origins are picked.
  def.nameQuery = [](const CommandState& state, bool editing) {
    QJsonObject query{{QStringLiteral("def"), QJsonObject{{QStringLiteral("type"), QStringLiteral("joint")},
                                                          {QStringLiteral("kind"), state.choice(QStringLiteral("kind"))}}}};
    if (editing) {
      addKindFollowing(query, KindNaming::Joints);
    } else {
      addKindNaming(query, KindNaming::Joints);
    }
    return query;
  };
  def.enabled = [&context] { return occurrenceCount(context) > 0; };
  // The handles stand on the joint's origin where the preview puts it.
  def.previewReported = keepPlacements;
  // An origin on the component the preview moves is drawn where it goes.
  def.pickMoved = pickMovedInPreview;
  // Where a click would put origin A or B, under the pointer before the
  // click (mitcad#4350, GitHub mitcad/Mitcad#1496); on a planar face the
  // corner or edge's point near the pointer (mitcad#5789), so asked at each
  // move.
  def.hoverMarker = originHoverMarker({QStringLiteral("a"), QStringLiteral("b")}, true);
  // A slider's arrow along the axis Slide Along names (mitcad#4418).
  def.previewMarkersIn = [&context](const QJsonObject&, const CommandState& state) {
    return jointSlideMarkers(state, context);
  };

  def.build = [](const CommandState& state, const CommandContext& context) {
    QJsonObject joint{{QStringLiteral("type"), QStringLiteral("joint")}};
    Built result = originsOf(state, context, {QStringLiteral("a"), QStringLiteral("b")}, joint);
    if (!result.error.isEmpty()) {
      return result;
    }
    addMotions(joint, state);
    const QJsonObject start = startOf(state);
    if (!start.isEmpty()) {
      joint.insert(kStart, start);
    }
    // Each offset, with the faces it is measured between (mitcad#5789).
    QJsonObject offsetFrom;
    for (const QString& field : kOffsetFields) {
      if (nonZero(state, field)) {
        joint.insert(field, state.expression(field));
      }
      const QJsonObject reference = offsetReferenceOf(state, context, field);
      if (!reference.isEmpty()) {
        offsetFrom.insert(field, reference);
      }
    }
    if (!offsetFrom.isEmpty()) {
      joint.insert(QStringLiteral("offset_from"), offsetFrom);
    }
    if (const QString gap = gapOf(state, context); !gap.isEmpty()) {
      joint.insert(kGap, gap);
    }
    if (const QJsonObject aim = QJsonDocument::fromJson(state.text(kAimKept).toUtf8()).object(); !aim.isEmpty()) {
      joint.insert(QStringLiteral("aim"), aim);
    }
    if (nonZero(state, QStringLiteral("angle"))) {
      joint.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      joint.insert(QStringLiteral("flip"), true);
    }
    // Where a mount on a face put origin B (mitcad#6892) stays while the
    // face is the one it was loaded with.
    const QJsonObject onFace = state.object(kPlaceKept);
    if (!onFace.isEmpty() && joint.value(QStringLiteral("b")).toObject().value(QStringLiteral("geometry")) ==
                                 onFace.value(QStringLiteral("geometry"))) {
      joint.insert(QStringLiteral("place"), onFace.value(QStringLiteral("place")));
    }
    return Built::of(joint);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    clearJointCaches();
    const QJsonValue onFace = feature.value(QStringLiteral("place"));
    state.setObject(kPlaceKept,
                    onFace.isObject()
                        ? QJsonObject{{QStringLiteral("geometry"), feature.value(QStringLiteral("b"))
                                                                       .toObject()
                                                                       .value(QStringLiteral("geometry"))},
                                      {QStringLiteral("place"), onFace}}
                        : QJsonObject());
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    const QString prefix = seenOccurrence(component, context); // the picks where it is shown (mitcad#6494)
    for (const QString& input : {QStringLiteral("a"), QStringLiteral("b")}) {
      const QJsonValue origin = feature.value(input);
      const SelectionItem item = originItem(origin, prefix, context, true);
      state.setItems(input, {item});
      loadOverride(state, overrideInput(input), origin, item);
      loadDirection(state, input, origin, item, context);
    }
    loadMotions(feature, state, context);
    loadStart(feature, state, jointList(context));
    for (const QString& field : kOffsetFields) {
      loadValue(state, field, feature.value(field), feature, context);
      // The faces it is measured between (mitcad#5789).
      loadOffsetReference(field, feature, state, context);
    }
    loadValue(state, kGap, feature.value(kGap), feature, context);
    state.setText(kGapKept, state.text(kGap));
    const QJsonObject aim = feature.value(QStringLiteral("aim")).toObject();
    state.setText(kAimKept, aim.isEmpty() ? QString() : QString::fromUtf8(compactJson(aim)));
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    return originsRefusal(feature, {QStringLiteral("a"), QStringLiteral("b")}, context).isEmpty() &&
           limitsEditable(feature);
  };
  def.editRefusal = [&context](const QJsonObject& feature) {
    const QString origins = originsRefusal(feature, {QStringLiteral("a"), QStringLiteral("b")}, context);
    return !origins.isEmpty() ? origins : limitsRefusal(feature);
  };

  withAnimate(def, jointPanelMotion);
  // The moving side at the Minimum, Maximum or Rest Value being edited
  // (mitcad#5096).
  def.previewFocused = jointFocusedPreview;

  def.describe = [](const CommandState&, const CommandContext& context) {
    return addedJoint(context, QStringLiteral("joint"), QStringLiteral("joint"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Pocket Insert: use the placed part as the pattern for a pocket and its exit.

const QString kPocketTarget = QStringLiteral("target_axis");
const QString kPocketFace = QStringLiteral("target_face");
const QString kPocketExplicitAxis = QStringLiteral("pocket_loaded_explicit_axis");
const QString kPocketExit = QStringLiteral("exit_face");
const QString kPocketPart = QStringLiteral("part_face");
const QString kPocketAxis = QStringLiteral("part_axis");
const QString kPocketFrame = QStringLiteral("pocket_insert_frame");
const QString kPocketContext = QStringLiteral("context");

bool isPocketRim(const SelectionItem& item) {
  return item.kind == SelectKind::Edge && item.geometry == QStringLiteral("circle");
}

bool pocketNeedsFace(const CommandState& state) {
  const Selection& target = state.items(kPocketTarget);
  return !target.isEmpty() &&
         (!isPocketRim(target.first()) || state.items(kPocketExplicitAxis) == target);
}

SelectionItem pocketTargetBody(const CommandState& state) {
  return state.items(pocketNeedsFace(state) ? kPocketFace : kPocketTarget).value(0);
}

bool isPocketFace(const SelectionItem& item) {
  return item.kind == SelectKind::Face && isPlanar(item);
}

bool isPocketExit(const SelectionItem& item, const CommandState& state) {
  const SelectionItem body = pocketTargetBody(state);
  return body.isValid() && item.owner == body.owner && item.occurrence == body.occurrence;
}

bool isPocketPart(const SelectionItem& item, const CommandState& state) {
  return !item.occurrence.isEmpty() && item.occurrence != pocketTargetBody(state).occurrence;
}

bool isPocketPartAxis(const SelectionItem& item, const CommandState& state) {
  const auto part = sideOccurrence(state, kPocketPart);
  return part && item.occurrence == *part;
}

bool belowOccurrence(const QString& path, const QString& parent) {
  return parent.isEmpty() || path == parent || path.startsWith(parent + QLatin1Char('/'));
}

// The two picks must be on independently moving branches of their nearest
// common assembly. A root body belongs directly to the root's assembly.
QString pocketAssembly(const QString& target, const QString& part) {
  QString path = target;
  while (!belowOccurrence(part, path)) {
    const auto slash = path.lastIndexOf(QLatin1Char('/'));
    path = slash < 0 ? QString() : path.left(slash);
  }
  return path;
}

Built buildPocketInsert(const CommandState& state, const CommandContext& context) {
  const SelectionItem axis = state.items(kPocketTarget).value(0);
  const SelectionItem body = pocketTargetBody(state);
  const SelectionItem exit = state.items(kPocketExit).value(0);
  const SelectionItem part = state.items(kPocketPart).value(0);
  const SelectionItem partAxis = state.items(kPocketAxis).value(0);
  if (!axis.isValid()) {
    return Built::asking(QObject::tr("Pick the rim of a hole or an axis for the target."), kPocketTarget);
  }
  if (!body.isValid() || body.occurrence != axis.occurrence) {
    return Built::asking(QObject::tr("Pick a planar face on the target to measure the offset from."), kPocketFace);
  }
  if (!exit.isValid() || !isPocketExit(exit, state)) {
    return Built::asking(QObject::tr("Pick a planar exit face on the target body."), kPocketExit);
  }
  if (!part.isValid() || !isPocketPart(part, state)) {
    return Built::asking(QObject::tr("Pick the seating face of the part in another component occurrence."), kPocketPart);
  }
  if (!partAxis.isValid() || !isPocketPartAxis(partAxis, state)) {
    return Built::asking(QObject::tr("Pick an axis in the part's occurrence."), kPocketAxis);
  }

  QJsonObject owner = state.object(kPocketContext);
  const QString assembly = owner.isEmpty() ? pocketAssembly(body.occurrence, part.occurrence)
                                          : str(owner, "occurrence");
  QString component = body.occurrence.isEmpty() ? kRoot : QString();
  QString assemblyComponent = assembly.isEmpty() ? kRoot : QString();
  if (component.isEmpty() || (owner.isEmpty() && assemblyComponent.isEmpty())) {
    eachOccurrence(context, [&](const QJsonObject& occurrence, const QString& path) {
      if (path == body.occurrence) {
        component = str(occurrence, "component");
      }
      if (path == assembly) {
        assemblyComponent = str(occurrence, "component");
      }
    });
  }
  if (component.isEmpty()) {
    return Built::failure(QObject::tr("The target's occurrence is missing. Pick the target again."), kPocketTarget);
  }
  if (owner.isEmpty()) {
    owner = {{QStringLiteral("component"), assemblyComponent}, {QStringLiteral("occurrence"), assembly}};
  }
  const QJsonObject target{{QStringLiteral("component"), component},
                           {QStringLiteral("occurrence"), body.occurrence},
                           {QStringLiteral("body"), body.owner}};
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("pocket_insert")},
                  {kPocketContext, owner},
                  {QStringLiteral("target"), target},
                  {kPocketTarget, axis.reference()},
                  {kPocketExit, exit.reference()},
                  {QStringLiteral("part_occurrence"), part.occurrence},
                  {kPocketPart, part.reference()},
                  {kPocketAxis, partAxis.reference()},
                  {QStringLiteral("sweep_from"), state.choice(QStringLiteral("sweep_from"))}};
  if (pocketNeedsFace(state)) {
    def.insert(kPocketFace, body.reference());
  }
  for (const QString& field : {QStringLiteral("offset"), QStringLiteral("angle"), QStringLiteral("clearance")}) {
    def.insert(field, state.expression(field));
  }
  // Off, it is left out (mitcad#5763).
  if (state.checked(QStringLiteral("keep_appearances"))) {
    def.insert(QStringLiteral("keep_appearances"), true);
  }
  return Built::of(def);
}

void loadPocketInsert(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  state.setObject(kPocketContext, feature.value(kPocketContext).toObject());
  const QString target = str(feature.value(QStringLiteral("target")).toObject(), "occurrence");
  const QString part = str(feature, "part_occurrence");
  for (const QString& input : {kPocketTarget, kPocketFace, kPocketExit, kPocketPart, kPocketAxis}) {
    SelectionItem item = itemOf(feature.value(input), context);
    if (!item.isValid()) {
      continue;
    }
    item.occurrence = input == kPocketPart || input == kPocketAxis ? part : target;
    if (input == kPocketTarget && !feature.contains(kPocketFace) && item.kind == SelectKind::Edge) {
      // The panel loads before the marker rolls back to expose the hole's rim.
      item.geometry = QStringLiteral("circle");
    }
    state.setItems(input, {item});
    if (input == kPocketTarget && feature.contains(kPocketFace)) {
      state.setItems(kPocketExplicitAxis, {item});
    }
  }
  for (const QString& field : {QStringLiteral("offset"), QStringLiteral("angle"), QStringLiteral("clearance")}) {
    loadValue(state, field, feature.value(field), feature, context);
  }
  state.setChoice(QStringLiteral("sweep_from"),
                  feature.value(QStringLiteral("sweep_from")).toString(QStringLiteral("axis")));
  state.setChecked(QStringLiteral("keep_appearances"), feature.value(QStringLiteral("keep_appearances")).toBool());
}

std::optional<Manipulator> pocketAngleHandle(const CommandState& state, const CommandContext& context) {
  const QJsonObject preview = state.object(kPocketFrame);
  const std::optional<Frame> frame = preview.isEmpty() ? pickedFrame(state, context, {kPocketTarget})
                                                      : std::optional<Frame>{frameOf(preview)};
  if (!frame) {
    return std::nullopt;
  }
  Manipulator handle = ring(frame->origin, frame->z);
  handle.reference = frame->x;
  handle.valueBox = true;
  return handle;
}

CommandDef pocketInsertCommand(const CommandContext& context) {
  const auto faceKinds = [](const CommandState&) { return SelectFilter(SelectKind::Face); };
  const auto axisKinds = [](const CommandState&) { return kAxisKinds; };
  CommandDef def;
  def.id = QStringLiteral("assemble.pocket_insert");
  def.name = QObject::tr("Pocket Insert");
  def.icon = QStringLiteral("slot");
  def.tooltip = QObject::tr("Cut a pocket and side opening for a part using its solid shape");
  def.keywords = {QStringLiteral("assembly"), QStringLiteral("pocket"), QStringLiteral("insert"), QStringLiteral("slot")};
  def.featureType = QStringLiteral("pocket_insert");
  def.cutPreview = true;
  def.enabled = [&context] { return occurrenceCount(context) > 0; };
  def.inputs = {
      selectionInput(kPocketTarget, QObject::tr("Target"), kAxisKinds, 1, 1)
          .withAccepts(isAxial)
          .withTooltip(QObject::tr("Pick the circular rim of the hole or a separate axis for the pocket")),
      selectionInput(kPocketFace, QObject::tr("Offset Face"), SelectKind::Face, 1, 1)
          .withAccepts(isPocketFace)
          .withPickRule(faceKinds, [](const SelectionItem& item, const CommandState& state) {
            return sideOccurrence(state, kPocketTarget) == item.occurrence;
          })
          .withVisible(pocketNeedsFace)
          .withTooltip(QObject::tr("The planar face of the target body that the offset starts from")),
      selectionInput(kPocketExit, QObject::tr("Exit Face"), SelectKind::Face, 1, 1)
          .withAccepts(isPocketFace)
          .withPickRule(faceKinds, isPocketExit)
          .withTooltip(QObject::tr("The planar side face of the target that the insertion opening reaches")),
      selectionInput(kPocketPart, QObject::tr("Part"), SelectKind::Face, 1, 1)
          .withAccepts(isPocketFace)
          .withPickRule(faceKinds, isPocketPart)
          .withTooltip(QObject::tr("Pick the seating face of the part in its component occurrence")),
      selectionInput(kPocketAxis, QObject::tr("Part Axis"), kAxisKinds, 1, 1)
          .withAccepts(isAxial)
          .withPickRule(axisKinds, isPocketPartAxis)
          .withTooltip(QObject::tr("The part's axis that aligns with the target axis")),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The depth of the seating face measured from the selected hole rim or offset face")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The part's rotation about the target axis"))
          .withManipulator(pocketAngleHandle),
      valueInput(QStringLiteral("clearance"), QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Total clearance across the pocket, shared equally on both sides")),
      choiceInput(QStringLiteral("sweep_from"), QObject::tr("Sweep From"),
                  {{QStringLiteral("axis"), QStringLiteral("Axis")}, {QStringLiteral("back"), QStringLiteral("Back")}},
                  QStringLiteral("axis"))
          .withTooltip(QObject::tr("Start the insertion sweep at the axis or at the back of the seated part")),
      // The pocket's faces show the seated part's look (mitcad#5763), as
      // Combine's Keep Appearances (mitcad#5759).
      checkInput(QStringLiteral("keep_appearances"), QObject::tr("Keep Appearances"), false)
          .withTooltip(QObject::tr("The pocket's faces keep the part's appearance; off: they take the target's")),
  };
  def.build = buildPocketInsert;
  def.load = loadPocketInsert;
  def.addOptions = [](QJsonObject& command, const CommandState&) {
    const QJsonObject location = command.value(QStringLiteral("def")).toObject().value(kPocketContext).toObject();
    command.insert(QStringLiteral("component"), location.value(QStringLiteral("component")));
  };
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    state.setObject(kPocketFrame, report.value(kPocketFrame).toObject());
    return false;
  };
  return def;
}

// ---------------------------------------------------------------------------
// As-Built Joint: two components joined where they are.

namespace {

// --- A slider's line (mitcad#3856, GitHub mitcad/Mitcad#1286): Slide
// Direction picks a straight edge, a sketch line or an axis of any
// component in the joint's, which the model keeps as the definition's
// `slide_direction` (a reference with its occurrence path, as the Motion
// Origin is); the slide then runs along it, the other way with Reverse
// (`slide_reverse`). The axis Slide Along names stays the motion's name
// (its limits, rest and drive); the Motion Origin stays where the motion
// is measured from.

const QString kSlideDirection = QStringLiteral("slide_direction");
const QString kSlideReverse = QStringLiteral("slide_reverse");

bool isSlider(const CommandState& state) { return state.choice(QStringLiteral("kind")) == QStringLiteral("slider"); }

// A straight edge, a sketch line, an origin or construction axis.
bool givesLine(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Edge:
  case SelectKind::SketchCurve:
    return item.geometry == QStringLiteral("line");
  case SelectKind::Axis:
    return true;
  default:
    return false;
  }
}

// The slider's line, while the joint is a slider and one is picked.
const SelectionItem* slideLine(const CommandState& state) {
  const Selection& items = state.items(kSlideDirection);
  return isSlider(state) && !items.isEmpty() ? &items.first() : nullptr;
}

QVector<InputDef> slideDirectionInputs() {
  const SelectFilter kinds = SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Axis;
  return {
      selectionInput(kSlideDirection, QObject::tr("Slide Direction"), kinds, 0, 1)
          .withTooltip(QObject::tr("A straight edge, sketch line or axis the slider moves along, instead of the "
                                   "axis Slide Along names"))
          .withAccepts(givesLine)
          // A circular or curved edge or sketch curve is no line to slide
          // along: said in words (mitcad#3914), as the model refuses it.
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Not a straight line: a slider slides along a straight edge, a sketch line or an axis.");
          })
          .withVisible(isSlider),
      flipInput(kSlideReverse, QObject::tr("Reverse"))
          .withTooltip(QObject::tr("Slides the other way along the line"))
          .withVisible([](const CommandState& state) { return slideLine(state) != nullptr; }),
  };
}

// The arrow the preview shows on the picked line: the way the slide's
// values grow.
std::vector<PreviewMarker> slideDirectionMarkers(const CommandState& state, const CommandContext& context) {
  const SelectionItem* line = slideLine(state);
  if (!line) {
    return {};
  }
  const auto frame = originFrame(*line, context);
  if (!frame) {
    return {};
  }
  PreviewMarker marker;
  marker.label = QObject::tr("Slide direction");
  marker.point = frame->origin;
  marker.direction = state.checked(kSlideReverse) ? frame->z.Reversed() : frame->z;
  marker.captioned = true;
  return {marker};
}

// A slider's arrow (mitcad#4418): on the picked line, the Slide direction
// arrow; without one, the arrow along the axis Slide Along names of the
// motion frame, the Motion Origin's frame, else component B's coordinates
// at its origin: where A's side goes as the slide's value grows.
std::vector<PreviewMarker> asBuiltSlideMarkers(const CommandState& state, const CommandContext& context) {
  if (!isSlider(state)) {
    return {};
  }
  if (slideLine(state) != nullptr) {
    return slideDirectionMarkers(state, context);
  }
  std::optional<Frame> frame;
  const Selection& origin = state.items(QStringLiteral("origin"));
  const Selection& b = state.items(QStringLiteral("b"));
  if (!origin.isEmpty()) {
    frame = originFrame(origin.first(), context, keptOverride(state, QStringLiteral("origin")));
  } else if (!b.isEmpty()) {
    if (const auto world = worldOf(b.first().occurrence, context)) {
      Frame placed;
      placed.origin = gp_Pnt(0, 0, 0).Transformed(*world);
      placed.x = gp_Dir(1, 0, 0).Transformed(*world);
      placed.y = gp_Dir(0, 1, 0).Transformed(*world);
      placed.z = gp_Dir(0, 0, 1).Transformed(*world);
      frame = placed;
    }
  }
  if (!frame) {
    return {};
  }
  const QString axis = slideAxisOf(state);
  return {slideAxisMarker(frame->origin, frameAxis(*frame, axis), axis)};
}

} // namespace

CommandDef asBuiltJointCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.as_built_joint");
  def.name = QObject::tr("As-Built Joint");
  def.icon = QStringLiteral("as-built-joint");
  def.tooltip = QObject::tr("Joins two components where they are now, and says how they may move");
  def.keywords = {QStringLiteral("assembly"), QStringLiteral("in place"), QStringLiteral("connect")};
  def.featureType = QStringLiteral("as_built_joint");
  const auto componentInput = [](const QString& id, const QString& label, const QString& tip) {
    return selectionInput(id, label, SelectKind::Component | SelectKind::Body, 1, 1)
        .withTooltip(tip)
        .withAccepts(isPlaced)
        .withConvert(occurrenceItem);
  };
  def.inputs = {
      // Never B's occurrence when picked again (mitcad#3082).
      apartFromSecond(componentInput(QStringLiteral("a"), QObject::tr("Component A"),
                                     QObject::tr("A component in the browser, or a body it places"))
                          .withGhosts(ghostUntilPicked(QStringLiteral("b"))),
                      QObject::tr("That is component B: pick another component as component A.")),
      // Never A's occurrence, also when picked again (mitcad#3067).
      apartFrom(componentInput(QStringLiteral("b"), QObject::tr("Component B"),
                               QObject::tr("The component A moves against")),
                QStringLiteral("a"), QObject::tr("That is component A: pick another component as component B.")),
  };
  def.inputs += kindInputs();
  // A slider along a picked line (mitcad#3856).
  def.inputs += slideDirectionInputs();
  def.inputs += {
      // A click on a planar face near a corner or an edge's point picks
      // that point aimed along the face (mitcad#5789).
      sideOriginInput(QStringLiteral("origin"), QObject::tr("Motion Origin"),
                  QObject::tr("Where the free motions turn and slide; none: B's coordinates"), 0)
          .withOnPick(
              [](const SelectionItem& raw, CommandState& state, const CommandContext& context) {
                pickFacePoint(QStringLiteral("origin"), raw, state, context);
              },
              false),
  };
  // The Motion Origin on a point or an edge aimed along an edge, an axis
  // or a flat face, as Joint's origins (mitcad#5789).
  def.inputs += directionInputs(
      QStringLiteral("origin"), QObject::tr("Direction"),
      QObject::tr("An edge, axis or flat face of the Motion Origin's component that its Z axis points along"));
  def.inputs += limitInputs();
  // The relation recorded (rows), and the pair it was recorded for: an edit
  // keeps it while A and B stay.
  def.inputs += {hidden(QStringLiteral("component")), hidden(QStringLiteral("position")),
                 hidden(QStringLiteral("relative")), hidden(QStringLiteral("pair"))};
  // The component that holds the picks (mitcad#1856).
  def.inputs += {hidden(QStringLiteral("holder")), hidden(QStringLiteral("kept"))};
  // The Motion Origin's frame override as loaded (mitcad#1885).
  def.inputs += {hidden(overrideInput(QStringLiteral("origin")))};
  def.addOptions = intoHolder(context);
  def.enabled = [&context] { return occurrenceCount(context) > 1; };
  // Component A at the Minimum, Maximum or Rest Value being edited, as in
  // Joint (mitcad#5096).
  def.previewFocused = jointFocusedPreview;
  // The slider's picked line shows the way it slides (mitcad#3856); without
  // one, the axis Slide Along names (mitcad#4418).
  def.previewMarkersIn = [&context](const QJsonObject&, const CommandState& state) {
    return asBuiltSlideMarkers(state, context);
  };
  // Where a click would put the Motion Origin, before the click (mitcad#4350);
  // on a planar face the corner or edge's point near the pointer
  // (mitcad#5789), so asked at each move.
  def.hoverMarker = originHoverMarker({QStringLiteral("origin")}, true);
  // The caches of the model's answers are of one session (mitcad#5789).
  def.init = [](CommandState&, const CommandContext&) { clearJointCaches(); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QString component = jointComponent(state, context);
    const QStringList paths = placingPaths(component, context);
    QJsonObject joint{{QStringLiteral("type"), QStringLiteral("as_built_joint")}};
    QString sides[2];
    const QString inputs[2] = {QStringLiteral("a"), QStringLiteral("b")};
    for (int i = 0; i < 2; ++i) {
      const auto path = pathFrom(state.items(inputs[i]).first(), paths);
      if (!path || path->isEmpty()) {
        return Built::failure(QObject::tr("Select a component inside %1.").arg(componentName(component, context)),
                              inputs[i]);
      }
      sides[i] = state.items(inputs[i]).first().occurrence;
      joint.insert(inputs[i], *path);
    }
    if (sides[0] == sides[1]) {
      return Built::failure(QObject::tr("Select two different components."), QStringLiteral("b"));
    }
    if (!state.items(QStringLiteral("origin")).isEmpty()) {
      const SelectionItem& origin = state.items(QStringLiteral("origin")).first();
      const auto path = pathFrom(origin, paths);
      if (!path) {
        return Built::failure(QObject::tr("Select geometry inside %1.").arg(componentName(component, context)),
                              QStringLiteral("origin"));
      }
      QJsonObject motionOrigin = withKeptOverride(originOf(origin, *path), state, QStringLiteral("origin"));
      // Aimed along its direction (mitcad#5789).
      const QJsonObject direction = directionOf(state, QStringLiteral("origin"));
      if (!direction.isEmpty()) {
        motionOrigin.insert(QStringLiteral("direction"), direction);
      }
      joint.insert(QStringLiteral("origin"), motionOrigin);
    }
    // A slider's line (mitcad#3856), with its occurrence path as the
    // Motion Origin's.
    if (const SelectionItem* line = slideLine(state)) {
      const auto path = pathFrom(*line, paths);
      if (!path) {
        return Built::failure(
            QObject::tr("Select a line inside %1, the component the joint goes into.").arg(componentName(component, context)),
            kSlideDirection);
      }
      joint.insert(kSlideDirection, originOf(*line, *path));
      if (state.checked(kSlideReverse)) {
        joint.insert(kSlideReverse, true);
      }
    }
    // A's placement in B's coordinates where they are now; an edit keeps
    // the recorded one while A and B stay.
    const QString pair = sides[0] + QLatin1Char('|') + sides[1];
    QJsonArray relative;
    if (state.text(QStringLiteral("pair")) == pair) {
      relative = QJsonDocument::fromJson(state.text(QStringLiteral("relative")).toUtf8()).array();
    }
    if (relative.isEmpty()) {
      const auto a = worldOf(sides[0], context);
      const auto b = worldOf(sides[1], context);
      if (!a || !b) {
        return Built::failure(QObject::tr("The components are not placed."), QStringLiteral("a"));
      }
      const gp_Trsf t = b->Inverted() * *a;
      for (int r = 1; r <= 3; ++r) {
        relative.append(QJsonArray{t.Value(r, 1), t.Value(r, 2), t.Value(r, 3), t.Value(r, 4)});
      }
    }
    joint.insert(QStringLiteral("relative"), relative);
    addMotions(joint, state);
    return Built::of(joint);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    clearJointCaches();
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    const QString prefix = seenOccurrence(component, context); // the picks where it is shown (mitcad#6494)
    QString sides[2];
    const char* const keys[2] = {"a", "b"};
    for (int i = 0; i < 2; ++i) {
      SelectionItem item{SelectKind::Component, QString(), QString(), QString()};
      item.occurrence = joinPath(prefix, str(feature, keys[i]));
      sides[i] = item.occurrence;
      state.setItems(QLatin1String(keys[i]), {item});
    }
    if (feature.contains(QStringLiteral("origin"))) {
      const QJsonValue origin = feature.value(QStringLiteral("origin"));
      const SelectionItem item = originItem(origin, prefix, context, true);
      state.setItems(QStringLiteral("origin"), {item});
      loadOverride(state, overrideInput(QStringLiteral("origin")), origin, item);
      // Its direction (mitcad#5789).
      loadDirection(state, QStringLiteral("origin"), origin, item, context);
    }
    // A slider's line (mitcad#3856): none when the definition has none.
    SelectionItem line;
    if (feature.contains(kSlideDirection)) {
      line = originItem(feature.value(kSlideDirection), prefix, context, true);
    }
    state.setItems(kSlideDirection, line.isValid() ? Selection{line} : Selection());
    state.setChecked(kSlideReverse, feature.value(kSlideReverse).toBool());
    const QJsonArray relative = feature.value(QStringLiteral("relative")).toArray();
    if (!relative.isEmpty()) {
      state.setText(QStringLiteral("relative"), QString::fromUtf8(QJsonDocument(relative).toJson(QJsonDocument::Compact)));
      state.setText(QStringLiteral("pair"), sides[0] + QLatin1Char('|') + sides[1]);
    }
    loadMotions(feature, state, context);
  };

  // A slider's line the panel cannot show (a fixed axis) refuses as an
  // origin does, rather than being dropped by OK (mitcad#3856).
  def.canEdit = [&context](const QJsonObject& feature) {
    return originsRefusal(feature, {QStringLiteral("origin"), kSlideDirection}, context).isEmpty() &&
           limitsEditable(feature);
  };
  def.editRefusal = [&context](const QJsonObject& feature) {
    const QString origin = originsRefusal(feature, {QStringLiteral("origin"), kSlideDirection}, context);
    return !origin.isEmpty() ? origin : limitsRefusal(feature);
  };

  def.describe = [](const CommandState&, const CommandContext& context) {
    return addedJoint(context, QStringLiteral("as_built_joint"), QStringLiteral("as-built joint"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Joint Origin: a frame on geometry of the active component, optionally a
// mount frame of the part (mitcad#525; reference/linked-designs.md, "Mount frames").

namespace {

const Choices kMountKinds ={{QStringLiteral("face"), QStringLiteral("On a face")},
                             {QStringLiteral("shaft"), QStringLiteral("Into a hole (its shaft)")},
                             {QStringLiteral("hole"), QStringLiteral("Onto a shaft (its hole)")},
                             {QStringLiteral("grid"), QStringLiteral("Grid of cells")},
                             {QStringLiteral("foot"), QStringLiteral("Foot on a grid")}};

// How a part placed by a frame of a kind may move (the joint it gets).
Choices mountJoints(const QString& kind) {
  if (kind == QStringLiteral("grid") || kind == QStringLiteral("foot")) {
    return {{QStringLiteral("rigid"), QStringLiteral("Fixed")}};
  }
  if (kind == QStringLiteral("hole") || kind == QStringLiteral("shaft")) {
    return {{QStringLiteral("rigid"), QStringLiteral("Fixed")},
            {QStringLiteral("revolute"), QStringLiteral("Turns")},
            {QStringLiteral("cylindrical"), QStringLiteral("Turns and slides")},
            {QStringLiteral("slider"), QStringLiteral("Slides")}};
  }
  return {{QStringLiteral("rigid"), QStringLiteral("Fixed")},
          {QStringLiteral("planar"), QStringLiteral("Free on the face")},
          {QStringLiteral("revolute"), QStringLiteral("Turns")}};
}

bool mountOn(const CommandState& state) { return state.checked(QStringLiteral("mount")); }

bool mountKindIs(const CommandState& state, std::initializer_list<const char*> kinds) {
  const QString kind = state.choice(QStringLiteral("mount_kind"));
  return mountOn(state) && std::any_of(kinds.begin(), kinds.end(), [&kind](const char* k) {
           return kind == QLatin1String(k);
         });
}

// Whether an expression is a number with an optional unit ("25 mm", "3"),
// which the mount writes as a number; any other ("Pitch", "Cols * 2") is
// kept as typed and follows the parameters (mitcad#2691).
bool isPlainNumber(const QString& expression) {
  static const QRegularExpression number(
      QStringLiteral("^\\s*[+-]?(\\d+(\\.\\d*)?|\\.\\d+)([eE][+-]?\\d+)?\\s*([A-Za-z]+)?\\s*$"));
  return number.match(expression).hasMatch();
}

// One of the mount's values: a number (mm for a pitch, a whole count) or
// the expression as typed; nullopt when its value is not one the frame
// takes (a length above 0, a whole count of 1 or more). An expression not
// worked out yet is left to the model, which says what is wrong with it.
std::optional<QJsonValue> mountValue(const CommandState& state, const QString& id, bool count) {
  const QString expression = state.expression(id);
  const double value = state.value(id);
  const bool plain = isPlainNumber(expression);
  if (expression.isEmpty() || (plain && !std::isfinite(value))) {
    return std::nullopt;
  }
  if (std::isfinite(value)) {
    const bool fits = count ? value >= 1.0 && std::abs(value - std::round(value)) <= 1e-9 : value > 0.0;
    if (!fits) {
      return std::nullopt;
    }
  }
  if (!plain) {
    return QJsonValue(expression);
  }
  return count ? QJsonValue(static_cast<qint64>(std::llround(value))) : QJsonValue(value);
}

// The mount's two values of a pitch, cells or a footprint.
std::optional<QJsonArray> mountPair(const CommandState& state, const QString& x, const QString& y, bool count) {
  QJsonArray pair;
  for (const QString& id : {x, y}) {
    const std::optional<QJsonValue> value = mountValue(state, id, count);
    if (!value) {
      return std::nullopt;
    }
    pair.append(*value);
  }
  return pair;
}

// The `mount` of a joint origin from the panel's inputs; an error when a
// value is not one.
std::optional<QJsonObject> mountOf(const CommandState& state, QString& error) {
  const QString name = state.text(QStringLiteral("mount_name")).trimmed();
  static const QRegularExpression valid(QStringLiteral("^[A-Za-z0-9_+.-]{1,64}$"));
  if (!valid.match(name).hasMatch()) {
    error = QObject::tr("A mount frame's name is letters, digits, _ - + and . (1 to 64).");
    return std::nullopt;
  }
  const QString kind = state.choice(QStringLiteral("mount_kind"));
  QJsonObject mount{{QStringLiteral("name"), name}, {QStringLiteral("kind"), kind}};
  const Choices joints = mountJoints(kind);
  QString joint = state.choice(QStringLiteral("mount_joint"));
  if (std::none_of(joints.begin(), joints.end(), [&joint](const auto& j) { return j.first == joint; })) {
    joint = joints.first().first;
  }
  mount.insert(QStringLiteral("joint"), joint);
  if (kind == QStringLiteral("grid") || kind == QStringLiteral("foot")) {
    const auto pitch = mountPair(state, QStringLiteral("pitch_x"), QStringLiteral("pitch_y"), false);
    if (!pitch) {
      error = QObject::tr("The pitch is two lengths above 0.");
      return std::nullopt;
    }
    mount.insert(QStringLiteral("pitch"), *pitch);
    const bool grid = kind == QStringLiteral("grid");
    const auto counts = grid ? mountPair(state, QStringLiteral("cells_x"), QStringLiteral("cells_y"), true)
                             : mountPair(state, QStringLiteral("footprint_x"), QStringLiteral("footprint_y"), true);
    if (!counts) {
      error = grid ? QObject::tr("A grid has 1 or more cells each way.")
                   : QObject::tr("A foot covers 1 or more cells each way.");
      return std::nullopt;
    }
    mount.insert(grid ? QStringLiteral("cells") : QStringLiteral("footprint"), *counts);
    // A grid's free height, a foot's own height (mitcad#2912); 0: none.
    // A value of the parameters goes as typed and follows them
    // (mitcad#2949); the model says what is wrong with it.
    const QString heightId = grid ? QStringLiteral("grid_height") : QStringLiteral("foot_height");
    const QString heightExpression = state.expression(heightId).trimmed();
    const double height = state.value(heightId);
    const bool plainHeight = heightExpression.isEmpty() || isPlainNumber(heightExpression);
    if ((plainHeight && !std::isfinite(height)) || (std::isfinite(height) && height < 0.0)) {
      error = QObject::tr("The height is a length of 0 or more.");
      return std::nullopt;
    }
    if (!plainHeight) {
      mount.insert(QStringLiteral("height"), heightExpression);
    } else if (height > 0.0) {
      mount.insert(QStringLiteral("height"), height);
    }
    // A grid's system and the systems a foot fits (mitcad#3997): names, or
    // a text parameter of the design (System), which the model follows.
    if (grid) {
      const QString system = state.text(QStringLiteral("mount_system")).trimmed();
      if (!system.isEmpty()) {
        mount.insert(QStringLiteral("system"), system);
      }
    } else {
      QJsonArray systems;
      for (const QString& one : state.text(QStringLiteral("mount_systems")).split(QLatin1Char(','))) {
        if (!one.trimmed().isEmpty()) {
          systems.append(one.trimmed());
        }
      }
      if (!systems.isEmpty()) {
        mount.insert(QStringLiteral("systems"), systems);
      }
    }
  }
  return mount;
}

// A mount frame's system as the panel shows it (mitcad#3997): a name as
// it is; a text of the parameters (`{"param": ...}`) as loadValue shows a
// value: the frame's own parameter (an expression, `System & ' Heavy'`)
// as its expression, a parameter it borrows (`System`) by name, so that
// OK sends the expression again and no parameter is made for it.
QString systemText(const QJsonValue& value, const QJsonObject& feature, const CommandContext& context) {
  if (value.isObject()) {
    return context.valueText(value.toObject().value(QStringLiteral("param")), str(feature, "uid"));
  }
  return value.toString();
}

// What an edited mount frame has beyond the panel's fields: the diameter of
// its hole or shaft (mitcad#6398) and its threaded end (mitcad#6756), kept
// as it is while the frame's kind stays. Each value of the parameters goes
// back as loadValue and systemText show it.
QJsonObject mountKeptOf(const QJsonObject& mount, const QJsonObject& feature, const CommandContext& context) {
  const auto kept = [&feature, &context](const QJsonValue& value) -> QJsonValue {
    return value.isString() ? QJsonValue(context.valueText(value, str(feature, "uid"))) : value;
  };
  QJsonObject out;
  if (mount.contains(QStringLiteral("diameter"))) {
    out.insert(QStringLiteral("diameter"), kept(mount.value(QStringLiteral("diameter"))));
  }
  QJsonObject thread = mount.value(QStringLiteral("thread")).toObject();
  if (!thread.isEmpty()) {
    for (const char* value : {"length", "shoulder", "rim", "gap", "major", "pitch"}) {
      if (thread.contains(QLatin1String(value))) {
        thread.insert(QLatin1String(value), kept(thread.value(QLatin1String(value))));
      }
    }
    if (thread.contains(QStringLiteral("designation"))) {
      thread.insert(QStringLiteral("designation"),
                    systemText(thread.value(QStringLiteral("designation")), feature, context));
    }
    out.insert(QStringLiteral("thread"), thread);
  }
  if (!out.isEmpty()) {
    out.insert(QStringLiteral("kind"), str(mount, "kind"));
  }
  return out;
}

} // namespace

CommandDef jointOriginCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.joint_origin");
  def.name = QObject::tr("Joint Origin");
  def.icon = QStringLiteral("joint-origin");
  def.tooltip = QObject::tr("A frame on geometry of the active component for joints to use");
  def.keywords = {QStringLiteral("frame"), QStringLiteral("assembly")};
  def.featureType = QStringLiteral("joint_origin");
  def.inputs = {
      originInput(QStringLiteral("geometry"), QObject::tr("Geometry"),
                  QObject::tr("A face, edge, point, axis or plane of the active component itself")),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the frame's Z axis"))
          .withManipulator(offsetHandle({QStringLiteral("geometry")})),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("About the frame's Z axis"))
          .withManipulator(angleHandle({QStringLiteral("geometry")})),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Turns the frame over")),
      // A mount frame of the part (mitcad#525): where it mounts when placed
      // from a library, and how it may move there.
      checkInput(QStringLiteral("mount"), QObject::tr("Mount Frame"))
          .withTooltip(QObject::tr("Where the component mounts when it is placed from a library: a face, a hole, a grid")),
      textInput(QStringLiteral("mount_name"), QObject::tr("Name"), QStringLiteral("base"))
          .withTooltip(QObject::tr("The frame's name in the library: letters, digits, _ - + ."))
          .withVisible(mountOn),
      choiceInput(QStringLiteral("mount_kind"), QObject::tr("Mounts"), kMountKinds, QStringLiteral("face"))
          .withTooltip(QObject::tr("What the frame mounts on: z points out of the component towards it"))
          .withVisible(mountOn),
      choiceInput(QStringLiteral("mount_joint"), QObject::tr("Moves"), mountJoints(QStringLiteral("face")),
                  QStringLiteral("rigid"))
          // In the interface language (mitcad#3938).
          .withChoices([](const CommandState& state) {
            return shownChoices(mountJoints(state.choice(QStringLiteral("mount_kind"))));
          })
          .withTooltip(QObject::tr("How the placed component may move: the joint its placement makes"))
          .withVisible([](const CommandState& state) { return mountOn(state) && !mountKindIs(state, {"grid", "foot"}); }),
      valueInput(QStringLiteral("pitch_x"), QObject::tr("Pitch X"), ValueKind::Length, QStringLiteral("25 mm"))
          .withExactDefault()
          .withTooltip(QObject::tr("A cell's size along the frame's X"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"grid", "foot"}); }),
      valueInput(QStringLiteral("pitch_y"), QObject::tr("Pitch Y"), ValueKind::Length, QStringLiteral("25 mm"))
          .withExactDefault()
          .withTooltip(QObject::tr("A cell's size along the frame's Y"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"grid", "foot"}); }),
      valueInput(QStringLiteral("cells_x"), QObject::tr("Cells X"), ValueKind::Unitless, QStringLiteral("3"))
          .withTooltip(QObject::tr("The grid's cells along X, from the frame's origin"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"grid"}); }),
      valueInput(QStringLiteral("cells_y"), QObject::tr("Cells Y"), ValueKind::Unitless, QStringLiteral("2"))
          .withTooltip(QObject::tr("The grid's cells along Y, from the frame's origin"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"grid"}); }),
      valueInput(QStringLiteral("footprint_x"), QObject::tr("Footprint X"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The cells the foot covers along X; the frame in their middle"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"foot"}); }),
      valueInput(QStringLiteral("footprint_y"), QObject::tr("Footprint Y"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The cells the foot covers along Y"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"foot"}); }),
      // A grid's ceiling and a foot's own height (mitcad#2912).
      valueInput(QStringLiteral("grid_height"), QObject::tr("Free Height"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The room above the grid for the components on it; 0: no limit"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"grid"}); }),
      valueInput(QStringLiteral("foot_height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The component's height above its foot when its size gives a wrong one; 0: from its size"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"foot"}); }),
      // A grid's system and the systems a foot fits (mitcad#3997).
      textInput(QStringLiteral("mount_system"), QObject::tr("System"), QString())
          .withTooltip(QObject::tr("The grid's system: a name, like openGrid Lite, or a design's text parameter; "
                                   "empty: any foot fits"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"grid"}); }),
      textInput(QStringLiteral("mount_systems"), QObject::tr("Systems"), QString())
          .withTooltip(QObject::tr("The grid systems the foot fits, with commas, like openGrid, openGrid Heavy; empty: "
                                   "any grid"))
          .withVisible([](const CommandState& state) { return mountKindIs(state, {"foot"}); }),
      hidden(QStringLiteral("component")),
      hidden(QStringLiteral("override")),
      hidden(QStringLiteral("mount_kept")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  // Where a click would put the frame, before the click (mitcad#4350).
  def.hoverMarker = originHoverMarker({QStringLiteral("geometry")});
  def.hoverMarkerByItem = true;

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QString component = jointComponent(state, context);
    const SelectionItem& item = state.items(QStringLiteral("geometry")).first();
    const auto path = pathFrom(item, placingPaths(component, context));
    if (!path || !path->isEmpty()) {
      return Built::failure(QObject::tr("Select geometry of %1 itself.").arg(componentName(component, context)),
                            QStringLiteral("geometry"));
    }
    QJsonObject origin{{QStringLiteral("type"), QStringLiteral("joint_origin")},
                       {QStringLiteral("geometry"), item.reference()}};
    if (nonZero(state, QStringLiteral("offset"))) {
      origin.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
    }
    if (nonZero(state, QStringLiteral("angle"))) {
      origin.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (state.checked(QStringLiteral("flip"))) {
      origin.insert(QStringLiteral("flip"), true);
    }
    const QJsonObject frameOverride = QJsonDocument::fromJson(state.text(QStringLiteral("override")).toUtf8()).object();
    if (!frameOverride.isEmpty()) {
      origin.insert(QStringLiteral("frame_override"), frameOverride);
    }
    if (mountOn(state)) {
      QString error;
      std::optional<QJsonObject> mount = mountOf(state, error);
      if (!mount) {
        return Built::failure(error, QStringLiteral("mount_name"));
      }
      const QJsonObject kept = objectOf(state.text(QStringLiteral("mount_kept")));
      if (!kept.isEmpty() && kept.value(QStringLiteral("kind")) == mount->value(QStringLiteral("kind"))) {
        for (const QString& key : {QStringLiteral("diameter"), QStringLiteral("thread")}) {
          if (kept.contains(key)) {
            mount->insert(key, kept.value(key));
          }
        }
      }
      origin.insert(QStringLiteral("mount"), *mount);
    }
    return Built::of(origin);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    SelectionItem item = itemOf(feature.value(QStringLiteral("geometry")), context);
    item.occurrence = seenOccurrence(component, context); // where it is shown (mitcad#6494)
    state.setItems(QStringLiteral("geometry"), {item});
    loadValue(state, QStringLiteral("offset"), feature.value(QStringLiteral("offset")), feature, context);
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    const QJsonObject frameOverride = feature.value(QStringLiteral("frame_override")).toObject();
    if (!frameOverride.isEmpty()) {
      state.setText(QStringLiteral("override"),
                    QString::fromUtf8(QJsonDocument(frameOverride).toJson(QJsonDocument::Compact)));
    }
    // A mount frame (mitcad#525).
    const QJsonObject mount = feature.value(QStringLiteral("mount")).toObject();
    state.setChecked(QStringLiteral("mount"), !mount.isEmpty());
    if (!mount.isEmpty()) {
      state.setText(QStringLiteral("mount_kept"), compactText(mountKeptOf(mount, feature, context)));
      state.setText(QStringLiteral("mount_name"), str(mount, "name"));
      state.setChoice(QStringLiteral("mount_kind"), str(mount, "kind").isEmpty() ? QStringLiteral("face") : str(mount, "kind"));
      state.setChoice(QStringLiteral("mount_joint"), str(mount, "joint").isEmpty() ? QStringLiteral("rigid") : str(mount, "joint"));
      // Numbers, or values of the parameters shown as typed (mitcad#2691).
      const auto pair = [&state, &context, &feature](const QJsonValue& value, const QString& x, const QString& y,
                                                     bool length) {
        const QJsonArray values = value.toArray();
        if (values.size() != 2) {
          return;
        }
        const QString ids[2] = {x, y};
        for (int i = 0; i < 2; ++i) {
          const QJsonValue v = values[i];
          if (v.isDouble()) {
            state.setText(ids[i], length ? lengthText(v.toDouble(), context) : number(v.toDouble()));
          } else if (length) {
            loadValue(state, ids[i], v, feature, context);
          } else {
            loadCount(state, ids[i], v, feature, context);
          }
        }
      };
      pair(mount.value(QStringLiteral("pitch")), QStringLiteral("pitch_x"), QStringLiteral("pitch_y"), true);
      pair(mount.value(QStringLiteral("cells")), QStringLiteral("cells_x"), QStringLiteral("cells_y"), false);
      pair(mount.value(QStringLiteral("footprint")), QStringLiteral("footprint_x"), QStringLiteral("footprint_y"), false);
      // A grid's free height, a foot's own height (mitcad#2912), a value
      // of the parameters as typed (mitcad#2949).
      const QJsonValue height = mount.value(QStringLiteral("height"));
      const QString heightId =
          str(mount, "kind") == QStringLiteral("foot") ? QStringLiteral("foot_height") : QStringLiteral("grid_height");
      if (height.isDouble()) {
        state.setText(heightId, lengthText(height.toDouble(), context));
      } else if (height.isString()) {
        loadValue(state, heightId, height, feature, context);
      }
      // A grid's system, a foot's systems (mitcad#3997).
      state.setText(QStringLiteral("mount_system"), systemText(mount.value(QStringLiteral("system")), feature, context));
      QStringList systems;
      for (const QJsonValue& one : mount.value(QStringLiteral("systems")).toArray()) {
        systems << systemText(one, feature, context);
      }
      state.setText(QStringLiteral("mount_systems"), systems.join(QStringLiteral(", ")));
    }
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("geometry")), context);
  };

  def.describe = [](const CommandState&, const CommandContext& context) {
    // The newest joint origin's datum: a plane with its frame.
    const QJsonArray features = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                    .value(QStringLiteral("features"))
                                    .toArray();
    const QJsonObject made = newest(features, [](const QJsonObject& feature) {
      return str(feature, "type") == QStringLiteral("joint_origin");
    });
    if (made.isEmpty()) {
      return QStringLiteral("Added joint origin");
    }
    QJsonObject datum;
    try {
      datum = context.queryObject({{QStringLiteral("query"), QStringLiteral("datum")}, {QStringLiteral("uid"), str(made, "uid")}});
    } catch (const std::exception& e) {
      return QStringLiteral("Added joint origin %1: %2").arg(str(made, "name"), mitcad::modelMessage(e.what()));
    }
    const auto xyz = [&datum](const char* key) {
      QStringList parts;
      for (const QJsonValue& c : datum.value(QLatin1String(key)).toArray()) {
        parts << number(std::abs(c.toDouble()) < 1e-9 ? 0.0 : std::round(c.toDouble() * 1e6) / 1e6);
      }
      return QStringLiteral("(%1)").arg(parts.join(QStringLiteral(", ")));
    };
    QString text =
        QStringLiteral("Added joint origin %1: origin %2, normal %3").arg(str(made, "name"), xyz("origin"), xyz("normal"));
    // A mount frame (mitcad#525): "mount foot (foot, rigid)".
    QJsonObject mount;
    try {
      mount = context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), str(made, "uid")}})
                  .value(QStringLiteral("def"))
                  .toObject()
                  .value(QStringLiteral("mount"))
                  .toObject();
    } catch (const std::exception&) {
      // No mount then.
    }
    if (!mount.isEmpty()) {
      text += QStringLiteral(", mount %1 (%2, %3)")
                  .arg(str(mount, "name"), str(mount, "kind"),
                       str(mount, "joint").isEmpty() ? QStringLiteral("rigid") : str(mount, "joint"));
    }
    return text;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Rigid Group: components that move as one.

CommandDef rigidGroupCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.rigid_group");
  def.name = QObject::tr("Rigid Group");
  def.icon = QStringLiteral("rigid-group");
  def.tooltip = QObject::tr("Components that move as one");
  def.keywords = {QStringLiteral("assembly"), QStringLiteral("lock"), QStringLiteral("fix together")};
  def.featureType = QStringLiteral("rigid_group");
  def.inputs = {
      selectionInput(QStringLiteral("occurrences"), QObject::tr("Components"), SelectKind::Component | SelectKind::Body, 2, 0)
          .withTooltip(QObject::tr("Components in the browser, or bodies they place"))
          .withAccepts(isPlaced)
          .withConvert(occurrenceItem),
      hidden(QStringLiteral("component")),
      // The component that holds the picks (mitcad#1856).
      hidden(QStringLiteral("holder")),
      hidden(QStringLiteral("kept")),
  };
  def.addOptions = intoHolder(context);
  def.enabled = [&context] { return occurrenceCount(context) > 1; };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QString component = jointComponent(state, context);
    const QStringList paths = placingPaths(component, context);
    // The Flexible placements, by their paths from the root (mitcad#4009).
    QSet<QString> flexible;
    eachOccurrence(context, [&flexible](const QJsonObject& node, const QString& at) {
      if (node.value(QStringLiteral("flexible")).toBool(false)) {
        flexible.insert(at);
      }
    });
    // Each pick's member: its path from the component down through the
    // Flexible placements it lies in (as the model's rigid_group_members).
    // Each pick keeps its own path (mitcad#4012): picks at different levels
    // give members the group holds together; a rigid sub-assembly moves
    // whole.
    QJsonArray occurrences;
    for (const SelectionItem& item : state.items(QStringLiteral("occurrences"))) {
      const auto path = pathFrom(item, paths);
      if (!path || path->isEmpty()) {
        return Built::failure(QObject::tr("Select components inside %1.").arg(componentName(component, context)),
                              QStringLiteral("occurrences"));
      }
      const QStringList levels = path->split(QLatin1Char('/'));
      const QString prefix = item.occurrence.left(item.occurrence.size() - path->size());
      qsizetype depth = 0;
      while (depth + 1 < levels.size() &&
             flexible.contains(prefix + QStringList(levels.mid(0, depth + 1)).join(QLatin1Char('/')))) {
        ++depth;
      }
      const QString member = QStringList(levels.mid(0, depth + 1)).join(QLatin1Char('/'));
      if (!occurrences.contains(member)) {
        occurrences.append(member);
      }
    }
    if (occurrences.size() < 2) {
      return Built::failure(QObject::tr("Select two or more components."), QStringLiteral("occurrences"));
    }
    return Built::of({{QStringLiteral("type"), QStringLiteral("rigid_group")}, {QStringLiteral("occurrences"), occurrences}});
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    const QString prefix = seenOccurrence(component, context); // the picks where it is shown (mitcad#6494)
    Selection items;
    for (const QJsonValue& uid : feature.value(QStringLiteral("occurrences")).toArray()) {
      SelectionItem item{SelectKind::Component, QString(), QString(), QString()};
      item.occurrence = joinPath(prefix, uid.toString());
      items.append(item);
    }
    state.setItems(QStringLiteral("occurrences"), items);
  };

  def.describe = [](const CommandState&, const CommandContext& context) {
    const QJsonObject group = newest(jointsOf(context).value(QStringLiteral("rigid_groups")).toArray(),
                                     [](const QJsonObject&) { return true; });
    QStringList names;
    for (const QJsonValue& name : group.value(QStringLiteral("names")).toArray()) {
      names << name.toString();
    }
    return QStringLiteral("Added rigid group %1: %2").arg(str(group, "name"), names.join(QStringLiteral(", "))) +
           madeInHolder(str(group, "name"), str(group, "component"), static_cast<int>(names.size()), context);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Drive Joint: a free motion of a joint driven to a value. While the inputs
// change the model previews the drive (mitcad#7018: the components where it
// puts them, the design as it is), and OK runs it: one undo step, `Drive
// Joint1`.

namespace {

QJsonObject jointEntry(const QString& uid, const CommandContext& context) {
  for (const QJsonValue& value : jointList(context)) {
    if (str(value.toObject(), "uid") == uid) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

QString drivenJoint(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("joint"));
  return items.isEmpty() ? QString() : items.first().owner;
}

QString valueInputOf(const QString& motion) {
  return isTurn(motion) ? QStringLiteral("angle") : QStringLiteral("distance");
}

// The motion's value where the joint is now (its driven position when it
// does not hold at the marker).
void takeCurrentValue(CommandState& state, const CommandContext& context) {
  const QJsonObject joint = jointEntry(drivenJoint(state), context);
  const QStringList motions = jointMotions(joint);
  QString motion = state.choice(QStringLiteral("motion"));
  if (!motions.contains(motion)) {
    motion = motions.value(0);
    state.setChoice(QStringLiteral("motion"), motion);
  }
  if (motion.isEmpty()) {
    return;
  }
  const QJsonValue at = joint.value(QStringLiteral("values")).toObject().value(motion);
  const double value = at.isDouble() ? at.toDouble()
                                     : joint.value(QStringLiteral("position")).toObject().value(motion).toDouble();
  const QString input = valueInputOf(motion);
  state.setText(input, valueText(motion, value, context));
  state.setValue(input, std::numeric_limits<double>::quiet_NaN());
}

// The driven motion's handle on the joint's frame B (where frame A is at
// the value 0), in the design, at the occurrence of the joint's component
// the view shows (mitcad#6481): where the preview shown has the frame, as
// the drive may move the component it is on.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
driveHandle() {
  return [](const CommandState& state, const CommandContext& context,
            const QJsonObject& preview) -> std::optional<Manipulator> {
    const QJsonObject joint = jointEntry(drivenJoint(state), context);
    const QJsonObject shown = preview.value(QStringLiteral("frames")).toObject();
    const QJsonObject frames = shown.isEmpty() ? joint.value(QStringLiteral("frames")).toObject() : shown;
    const QString motion = state.choice(QStringLiteral("motion"));
    if (frames.isEmpty() || motion.isEmpty()) {
      return std::nullopt;
    }
    Frame frame = frameOf(frames.value(QStringLiteral("b")).toObject());
    // Frames are in the joint's component: placed where that is seen.
    if (const auto world = worldOf(seenOccurrence(str(joint, "component"), context), context)) {
      frame.origin.Transform(*world);
      frame.x.Transform(*world);
      frame.y.Transform(*world);
      frame.z.Transform(*world);
    }
    const QChar axis = motion.at(1);
    const gp_Dir along = axis == QLatin1Char('x') ? frame.x : axis == QLatin1Char('y') ? frame.y : frame.z;
    Manipulator handle = isTurn(motion) ? ring(frame.origin, along) : arrow(frame.origin, along);
    if (isTurn(motion)) {
      handle.reference = axis == QLatin1Char('x') ? frame.y : frame.x;
    }
    // It stops at the motion's limits (mitcad#3098), as the joints query
    // gives them evaluated (mm, radians); a motion without one is free.
    const QJsonObject limits = joint.value(QStringLiteral("limits")).toObject().value(motion).toObject();
    if (const QJsonValue least = limits.value(QStringLiteral("min")); least.isDouble()) {
      handle.minimum = least.toDouble();
    }
    if (const QJsonValue most = limits.value(QStringLiteral("max")); most.isDouble()) {
      handle.maximum = most.toDouble();
    }
    return handle;
  };
}

bool drivable(const SelectionItem& item, const CommandContext& context) {
  return item.kind == SelectKind::Feature && !jointMotions(jointEntry(item.owner, context)).isEmpty();
}

} // namespace

CommandDef driveJointCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.drive_joint");
  def.name = QObject::tr("Drive Joint");
  def.icon = QStringLiteral("drive-joint");
  def.tooltip = QObject::tr("Moves a joint's free motion to a value: the components follow");
  def.keywords = {QStringLiteral("motion"), QStringLiteral("animate"), QStringLiteral("position"),
                  QStringLiteral("turn joint")};
  def.previewedCommand = true;
  const auto turning = [](const CommandState& state) { return isTurn(state.choice(QStringLiteral("motion"))); };
  const auto sliding = [](const CommandState& state) {
    const QString motion = state.choice(QStringLiteral("motion"));
    return !motion.isEmpty() && !isTurn(motion);
  };
  def.inputs = {
      selectionInput(QStringLiteral("joint"), QObject::tr("Joint"), SelectKind::Feature, 1, 1)
          .withTooltip(QObject::tr("A joint with free motions, in the timeline or the browser"))
          .withAccepts([&context](const SelectionItem& item) { return drivable(item, context); })
          .withOnPick([](const SelectionItem&, CommandState& state, const CommandContext& model) {
            takeCurrentValue(state, model);
          }, false),
      choiceInput(QStringLiteral("motion"), QObject::tr("Motion"), {}, QString())
          .withChoices([&context](const CommandState& state) {
            Choices choices;
            for (const QString& motion : jointMotions(jointEntry(drivenJoint(state), context))) {
              choices.append({motion, motionLabel(motion)});
            }
            return choices;
          })
          .withTooltip(QObject::tr("Which of the joint's free motions is driven: a turn or a slide"))
          .withOnChange([](CommandState& state, const CommandContext& model) { takeCurrentValue(state, model); }),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The angle the joint's turn goes to: the components follow"))
          .withVisible(turning)
          .withPreviewManipulator(driveHandle()),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The distance the joint's slide goes to: the components follow"))
          .withVisible(sliding)
          .withPreviewManipulator(driveHandle()),
  };
  def.enabled = [&context] { return anyFreeMotion(context); };
  // The joint selected before, else the newest one that has free motions.
  def.init = [](CommandState& state, const CommandContext& context) {
    if (state.items(QStringLiteral("joint")).isEmpty()) {
      const QJsonObject joint =
          newest(jointList(context), [](const QJsonObject& entry) { return !jointMotions(entry).isEmpty(); });
      if (!joint.isEmpty()) {
        state.setItems(QStringLiteral("joint"), {{SelectKind::Feature, str(joint, "uid"), QString(), QString()}});
      }
    }
    takeCurrentValue(state, context);
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    const QString motion = state.choice(QStringLiteral("motion"));
    if (motion.isEmpty()) {
      return Built::failure(QObject::tr("The joint has no free motion."), QStringLiteral("joint"));
    }
    return Built::of({{QStringLiteral("cmd"), QStringLiteral("drive_joint")},
                      {QStringLiteral("joint"), drivenJoint(state)},
                      {QStringLiteral("values"), QJsonObject{{motion, state.expression(valueInputOf(motion))}}}});
  };
  def.describe = [](const CommandState& state, const CommandContext& context) {
    const QJsonObject joints = jointsOf(context);
    const QString uid = drivenJoint(state);
    for (const QJsonValue& value : joints.value(QStringLiteral("joints")).toArray()) {
      if (str(value.toObject(), "uid") == uid) {
        return QStringLiteral("Drove joint %1").arg(jointLine(value.toObject(), joints));
      }
    }
    return QStringLiteral("Drove joint %1").arg(uid);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Constraint Set (mitcad#148; renamed in mitcad#2293): rows of assembly
// constraints in one panel, each geometry of one component held against
// geometry of another; one
// `constraint_set` feature. A row's type is inferred from its picks (the
// model's `constraint_row` query) unless chosen.

namespace {

const QString kRows = QStringLiteral("rows");
const QString kAuto = QStringLiteral("auto");

// A row's reference as the model takes it: a path from the component.
std::optional<QJsonObject> rowOrigin(const CommandState& row, const QString& input, const QStringList& paths) {
  const Selection& items = row.items(input);
  if (items.isEmpty()) {
    return std::nullopt;
  }
  const auto path = pathFrom(items.first(), paths);
  if (!path) {
    return std::nullopt;
  }
  return withKeptOverride(originOf(items.first(), *path), row, input);
}

// Why the Constraint Set panel cannot hold a constraint set, in words
// (mitcad#1885); empty when it can.
QString constraintRefusal(const QJsonObject& feature, const CommandContext& context) {
  for (const QJsonValue& value : feature.value(kRows).toArray()) {
    const QJsonObject row = value.toObject();
    // Second Moving Face holds a face (mitcad#3495); a center made
    // elsewhere may center between other geometry on its first side.
    if (row.contains(QStringLiteral("a2")) &&
        originItem(row.value(QStringLiteral("a2")), QString(), context, true).kind != SelectKind::Face) {
      return QObject::tr("A constraint centers between two origins on its first side, which the panel cannot hold.");
    }
    const QJsonObject limits = row.value(QStringLiteral("limits")).toObject();
    if (limits.contains(QStringLiteral("min")) != limits.contains(QStringLiteral("max")) ||
        (limits.contains(QStringLiteral("rest")) && !limits.contains(QStringLiteral("min")))) {
      return QObject::tr("A constraint's limits are incomplete (a minimum, a maximum or a rest value alone), which "
                         "the panel cannot hold.");
    }
    const QString origins =
        originsRefusal(row, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("b2"), QStringLiteral("a2")},
                       context);
    if (!origins.isEmpty()) {
      return origins;
    }
  }
  return QString();
}

// The `constraint_row` query of a row's picks; empty without both.
QJsonObject rowQuery(const CommandState& row, const CommandContext& context) {
  QString component = activeComponent(context);
  QStringList paths = placingPaths(component, context);
  auto a = rowOrigin(row, QStringLiteral("a"), paths);
  auto b = rowOrigin(row, QStringLiteral("b"), paths);
  if ((!a || !b) && !row.items(QStringLiteral("a")).isEmpty() && !row.items(QStringLiteral("b")).isEmpty()) {
    // Picks outside the active component (the constraint goes into the one
    // that holds them, mitcad#1856): what they measure is the same in the
    // root, which holds every pick.
    component = kRoot;
    paths = placingPaths(component, context);
    a = rowOrigin(row, QStringLiteral("a"), paths);
    b = rowOrigin(row, QStringLiteral("b"), paths);
  }
  if (!a || !b) {
    return QJsonObject();
  }
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("constraint_row")},
                                {QStringLiteral("a"), *a},
                                {QStringLiteral("b"), *b},
                                {QStringLiteral("component"), component}});
  } catch (const std::exception&) {
    return QJsonObject();
  }
}

// The type the row's picks fit best, remembered per pair of picks (the
// kinds of geometry do not change while the panel is open).
QString inferredType(const CommandState& row, const CommandContext& context) {
  static QHash<QString, QString> known;
  const Selection& a = row.items(QStringLiteral("a"));
  const Selection& b = row.items(QStringLiteral("b"));
  if (a.isEmpty() || b.isEmpty()) {
    return QString();
  }
  const QString key = a.first().occurrence + QLatin1Char('|') +
                      QString::fromUtf8(QJsonDocument(QJsonObject{{QStringLiteral("a"), a.first().reference()},
                                                                  {QStringLiteral("b"), b.first().reference()}})
                                            .toJson(QJsonDocument::Compact)) +
                      QLatin1Char('|') + b.first().occurrence;
  const auto found = known.constFind(key);
  if (found != known.constEnd()) {
    return *found;
  }
  // The rows are looked at while a preview computes too, when the model
  // cannot be asked (mitcad#7558): not known then, and not remembered so.
  if (context.modelBusy()) {
    return QString();
  }
  const QString type = str(rowQuery(row, context), "type");
  if (known.size() > 256) {
    known.clear();
  }
  known.insert(key, type);
  return type;
}

// The row's type: the chosen one, else the inferred one.
QString rowType(const CommandState& row, const CommandContext& context) {
  const QString chosen = row.choice(QStringLiteral("type"));
  return chosen.isEmpty() || chosen == kAuto ? inferredType(row, context) : chosen;
}

std::function<bool(const CommandState&)> typeIn(const CommandContext& context, const QStringList& types) {
  return [&context, types](const CommandState& row) { return types.contains(rowType(row, context)); };
}

bool limited(const CommandState& row) { return row.checked(QStringLiteral("limits")); }

// The Constraint Set panel's motions (mitcad#1790): each row's value
// that can move, an align's or an insert's offset or an angle row's
// angle, by the row's index.
Choices constraintMotionChoices(const CommandState& state, const CommandContext& context) {
  Choices motions;
  for (int i = 0; i < state.rows(kRows); ++i) {
    const QString type = rowType(state.row(kRows, i), context);
    if (type == QStringLiteral("angle")) {
      motions.append({QString::number(i), QObject::tr("Constraint %1: Angle").arg(i + 1)});
    } else if (type == QStringLiteral("align") || type == QStringLiteral("insert")) {
      motions.append({QString::number(i), QObject::tr("Constraint %1: Offset").arg(i + 1)});
    }
  }
  return motions;
}

// The chosen row's value played: between its limits (as its rest value in
// each frame), else an angle from 0 to 180 degrees or an offset 25 mm
// either way from the panel's.
std::optional<DocumentHost::PanelMotion> constraintPanelMotion(const CommandState& state,
                                                               const CommandContext& context) {
  const QString choice = chosen(state, constraintMotionChoices(state, context));
  if (choice.isEmpty()) {
    return std::nullopt;
  }
  const int index = choice.toInt();
  const CommandState row = state.row(kRows, index);
  const bool angle = rowType(row, context) == QStringLiteral("angle");
  const bool withLimits = limited(row) && (angle || rowType(row, context) == QStringLiteral("align"));
  constexpr double kNone = std::numeric_limits<double>::quiet_NaN();
  DocumentHost::PanelMotion panel;
  panel.label = QStringLiteral("Constraint %1").arg(index + 1);
  panel.motion = angle ? QStringLiteral("angle") : QStringLiteral("offset");
  panel.turn = angle;
  if (withLimits) {
    const double min = row.value(angle ? QStringLiteral("min_angle") : QStringLiteral("min"));
    const double rest = row.checked(QStringLiteral("rest_on"))
                            ? row.value(angle ? QStringLiteral("rest_angle") : QStringLiteral("rest"))
                            : kNone;
    panel.start = std::isfinite(rest) ? rest : min;
    playRange(panel, min, row.value(angle ? QStringLiteral("max_angle") : QStringLiteral("max")));
  } else if (angle) {
    const double now = row.value(QStringLiteral("angle"));
    panel.start = std::isfinite(now) ? now : kFullTurn / 4.0;
    playRange(panel, 0.0, kFullTurn / 2.0);
  } else {
    const double now = row.value(QStringLiteral("offset"));
    panel.start = std::isfinite(now) ? now : 0.0;
    playRange(panel, kNone, kNone);
  }
  panel.at = [index, withLimits](QJsonObject def, double value) {
    QJsonArray rows = def.value(kRows).toArray();
    if (index >= rows.size()) {
      return def;
    }
    QJsonObject out = rows.at(index).toObject();
    if (withLimits) {
      QJsonObject limits = out.value(QStringLiteral("limits")).toObject();
      limits.insert(QStringLiteral("rest"), value);
      out.insert(QStringLiteral("limits"), limits);
    } else if (str(out, "type") == QStringLiteral("angle")) {
      out.insert(QStringLiteral("angle"), value);
    } else {
      out.insert(QStringLiteral("offset"), value);
    }
    rows.replace(index, out);
    def.insert(kRows, rows);
    return def;
  };
  return panel;
}

// The preview of a Constraint Set row's limit field that has the keyboard
// (mitcad#5096): its Minimum, Maximum or Rest Value as the row's rest
// value, as Play's frames hold it, while the row has limits. Nothing moves
// for a value that is not a number yet, nor while the row's own rest value
// is outside its limits: the model's error then says so, as OK would meet
// it.
QJsonObject constraintFocusedPreview(const QJsonObject& def, const QString& input, const CommandState& row) {
  static const QStringList kFields = {QStringLiteral("min"),       QStringLiteral("max"),
                                      QStringLiteral("rest"),      QStringLiteral("min_angle"),
                                      QStringLiteral("max_angle"), QStringLiteral("rest_angle")};
  const int index = row.rowIndex();
  QJsonArray rows = def.value(kRows).toArray();
  if (!kFields.contains(input) || index < 0 || index >= rows.size() || !limited(row)) {
    return def;
  }
  QJsonObject out = rows.at(index).toObject();
  const bool angle = str(out, "type") == QStringLiteral("angle");
  if (!out.contains(QStringLiteral("limits")) || angle != input.endsWith(QStringLiteral("_angle"))) {
    return def;
  }
  const double value = row.value(input);
  if (!std::isfinite(value)) {
    return def;
  }
  if (row.checked(QStringLiteral("rest_on"))) {
    const double rest = row.value(angle ? QStringLiteral("rest_angle") : QStringLiteral("rest"));
    const double min = row.value(angle ? QStringLiteral("min_angle") : QStringLiteral("min"));
    const double max = row.value(angle ? QStringLiteral("max_angle") : QStringLiteral("max"));
    if (std::isfinite(rest) && ((std::isfinite(min) && rest < min) || (std::isfinite(max) && rest > max))) {
      return def;
    }
  }
  QJsonObject limits = out.value(QStringLiteral("limits")).toObject();
  limits.insert(QStringLiteral("rest"), value);
  out.insert(QStringLiteral("limits"), limits);
  rows.replace(index, out);
  QJsonObject shown = def;
  shown.insert(kRows, rows);
  return shown;
}

// "Constraint1: insert placed, moved O2; DOF 1", as the `joints` query has
// the set (a failure: its error).
QString constraintLine(const QJsonObject& set, const QJsonObject& joints) {
  QStringList rows;
  for (const QJsonValue& value : set.value(QStringLiteral("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    QString text = str(row, "type");
    if (row.contains(QStringLiteral("holds")) && !row.value(QStringLiteral("holds")).toBool()) {
      text += QStringLiteral(" (does not hold)");
    }
    rows << text;
  }
  QString line = QStringLiteral("%1: %2 %3").arg(str(set, "name"), rows.join(QStringLiteral(", ")), str(set, "state"));
  const QString error = str(set, "error");
  if (!error.isEmpty()) {
    line += QStringLiteral(": ") + error;
  }
  QStringList moved;
  for (const QJsonValue& uid : set.value(QStringLiteral("moved")).toArray()) {
    moved << uid.toString();
  }
  if (!moved.isEmpty()) {
    line += QStringLiteral(", moved ") + moved.join(QStringLiteral(" "));
  }
  for (const QJsonValue& value : joints.value(QStringLiteral("dof")).toArray()) {
    const QJsonObject dof = value.toObject();
    if (str(dof, "component") == str(set, "component")) {
      line += QStringLiteral("; DOF %1").arg(dof.value(QStringLiteral("total")).toInt());
    }
  }
  return line;
}

// The whole state's key of an input of a constraint's inputs: a Constraint
// Set row's, or the Constraint panel's own (mitcad#2293).
using ConstraintKey = std::function<QString(const char*)>;

ConstraintKey rowKeyOf(int index) {
  return [index](const char* id) { return CommandState::rowKey(kRows, index, QString::fromLatin1(id)); };
}

QString ownKey(const char* id) { return QString::fromLatin1(id); }

// The types whose planes or circles face each other unless flipped (a
// tangent: outside unless flipped).
const QStringList kFlippable = {QStringLiteral("align"), QStringLiteral("angle"), QStringLiteral("tangent"),
                                QStringLiteral("insert")};

// A model message as a field's sentence: translated, capitalized, with a
// full stop.
QString fieldSentence(const QString& english) {
  QString text = mitcad::modelMessage(english);
  if (!text.isEmpty()) {
    text[0] = text[0].toUpper();
    if (!text.endsWith(QLatin1Char('.'))) {
      text += QLatin1Char('.');
    }
  }
  return text;
}

// A center's own fields into `out` (mitcad#3495): Second Face (b2),
// Second Moving Face (a2) and Parallel. With any of them the model checks
// the references first (the `constraint_row` query), so that a pair that is
// not parallel, or geometry that has no direction to hold parallel, is
// refused at the field it is about rather than when the constraint solves.
Built buildCenterFields(const CommandState& row, const QStringList& paths, const QString& component,
                        const CommandContext& context, const ConstraintKey& key, QJsonObject& out) {
  for (const char* id : {"b2", "a2"}) {
    const QString input = QString::fromLatin1(id);
    if (row.items(input).isEmpty()) {
      continue;
    }
    const auto origin = rowOrigin(row, input, paths);
    if (!origin) {
      return Built::failure(QObject::tr("Select geometry inside %1, the component the constraint goes into.")
                                .arg(componentName(component, context)),
                            key(id));
    }
    out.insert(input, *origin);
  }
  const bool parallel = row.checked(QStringLiteral("parallel"));
  if (parallel) {
    out.insert(QStringLiteral("parallel"), true);
  }
  if (!parallel && !out.contains(QStringLiteral("a2")) && !out.contains(QStringLiteral("b2"))) {
    return Built::of(QJsonObject());
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("constraint_row")},
                    {QStringLiteral("type"), QStringLiteral("center")},
                    {QStringLiteral("parallel"), parallel},
                    {QStringLiteral("component"), component}};
  for (const char* id : {"a", "b", "a2", "b2"}) {
    const QString name = QString::fromLatin1(id);
    if (out.contains(name)) {
      query.insert(name, out.value(name));
    }
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(query);
  } catch (const std::exception&) {
    return Built::of(QJsonObject()); // the constraint's own recompute says why
  }
  if (answer.value(QStringLiteral("fits")).toBool(true)) {
    return Built::of(QJsonObject());
  }
  const QString reference = str(answer, "reference");
  const QByteArray field = (reference.isEmpty() ? QStringLiteral("b") : reference).toLatin1();
  return Built::failure(fieldSentence(str(answer, "error")), key(field.constData()));
}

// One row of a `constraint_set` from a constraint's inputs (`row`: a
// Constraint Set row's state, or the Constraint panel's), `flip` its Flip
// or Orientation; the failure names the input by `key`.
Built buildConstraintRow(const CommandState& row, bool flip, const QStringList& paths, const QString& component,
                         const CommandContext& context, const ConstraintKey& key) {
  QJsonObject out;
  for (const char* id : {"a", "b"}) {
    const auto origin = rowOrigin(row, QString::fromLatin1(id), paths);
    if (!origin) {
      return Built::failure(QObject::tr("Select geometry inside %1, the component the constraint goes into.")
                                .arg(componentName(component, context)),
                            key(id));
    }
    out.insert(QString::fromLatin1(id), *origin);
  }
  const QString type = rowType(row, context);
  if (type.isEmpty()) {
    return Built::failure(QObject::tr("No constraint holds this geometry: choose another."), key("b"));
  }
  out.insert(QStringLiteral("type"), type);
  if (type == QStringLiteral("center")) {
    const Built refused = buildCenterFields(row, paths, component, context, key, out);
    if (!refused.error.isEmpty()) {
      return refused;
    }
  }
  const bool withLimits =
      row.checked(QStringLiteral("limits")) && (type == QStringLiteral("align") || type == QStringLiteral("angle"));
  const bool isAngle = type == QStringLiteral("angle");
  if (withLimits) {
    QJsonObject limits{
        {QStringLiteral("min"), row.expression(isAngle ? QStringLiteral("min_angle") : QStringLiteral("min"))},
        {QStringLiteral("max"), row.expression(isAngle ? QStringLiteral("max_angle") : QStringLiteral("max"))}};
    if (row.checked(QStringLiteral("rest_on"))) {
      limits.insert(QStringLiteral("rest"), row.expression(isAngle ? QStringLiteral("rest_angle") : QStringLiteral("rest")));
    }
    out.insert(QStringLiteral("limits"), limits);
  } else if ((type == QStringLiteral("align") || type == QStringLiteral("insert")) &&
             nonZero(row, QStringLiteral("offset"))) {
    out.insert(QStringLiteral("offset"), row.expression(QStringLiteral("offset")));
  } else if (isAngle) {
    out.insert(QStringLiteral("angle"), row.expression(QStringLiteral("angle")));
  }
  if (flip && kFlippable.contains(type)) {
    out.insert(QStringLiteral("flip"), true);
  }
  if (row.checked(QStringLiteral("lock_rotation")) && type.startsWith(QStringLiteral("insert"))) {
    out.insert(QStringLiteral("lock_rotation"), true);
    // The turn where it is now, unless an edit keeps the recorded one.
    QString angle = row.text(QStringLiteral("lock_angle"));
    if (angle.isEmpty()) {
      const QJsonValue twist =
          rowQuery(row, context).value(QStringLiteral("measures")).toObject().value(QStringLiteral("twist"));
      angle = degrees(twist.toDouble()) + QStringLiteral(" deg");
    }
    out.insert(QStringLiteral("angle"), angle);
  }
  return Built::of(out);
}

// A `constraint_set` row's fields into a constraint's inputs, by `key`
// (Flip as the check "flip"); `prefix` is the path that places the set's
// component.
void loadConstraintRow(const QJsonObject& row, CommandState& state, const ConstraintKey& key, const QString& prefix,
                       const QJsonObject& feature, const CommandContext& context) {
  for (const char* id : {"a", "b", "b2", "a2"}) {
    if (row.contains(QLatin1String(id))) {
      const QJsonValue origin = row.value(QLatin1String(id));
      const SelectionItem item = originItem(origin, prefix, context, true);
      state.setItems(key(id), {item});
      loadOverride(state, overrideInput(key(id)), origin, item);
    }
  }
  const QString type = str(row, "type");
  state.setChoice(key("type"), type);
  const bool isAngle = type == QStringLiteral("angle");
  const QJsonObject limits = row.value(QStringLiteral("limits")).toObject();
  if (limits.contains(QStringLiteral("min")) || limits.contains(QStringLiteral("max"))) {
    state.setChecked(key("limits"), true);
    loadValue(state, key(isAngle ? "min_angle" : "min"), limits.value(QStringLiteral("min")), feature, context);
    loadValue(state, key(isAngle ? "max_angle" : "max"), limits.value(QStringLiteral("max")), feature, context);
    if (limits.contains(QStringLiteral("rest"))) {
      state.setChecked(key("rest_on"), true);
      loadValue(state, key(isAngle ? "rest_angle" : "rest"), limits.value(QStringLiteral("rest")), feature, context);
    }
  }
  loadValue(state, key("offset"), row.value(QStringLiteral("offset")), feature, context);
  state.setChecked(key("flip"), row.value(QStringLiteral("flip")).toBool());
  const bool locked = row.value(QStringLiteral("lock_rotation")).toBool();
  state.setChecked(key("lock_rotation"), locked);
  state.setChecked(key("parallel"), row.value(QStringLiteral("parallel")).toBool());
  if (locked) {
    state.setText(key("lock_angle"), context.valueText(row.value(QStringLiteral("angle")), str(feature, "uid")));
  } else if (isAngle) {
    loadValue(state, key("angle"), row.value(QStringLiteral("angle")), feature, context);
  }
}

// The log line after OK of Constraint Set or Constraint: "Added constraint
// Constraint1: insert placed, moved O2; DOF 1".
QString addedConstraintLine(const CommandContext& context) {
  const QJsonObject joints = jointsOf(context);
  const QJsonObject set =
      newest(joints.value(QStringLiteral("constraints")).toArray(), [](const QJsonObject&) { return true; });
  if (set.isEmpty()) {
    return QStringLiteral("Added constraint");
  }
  return QStringLiteral("Added constraint %1").arg(constraintLine(set, joints)) +
         madeInHolder(str(set, "name"), str(set, "component"),
                      2 * static_cast<int>(set.value(QStringLiteral("rows")).toArray().size()), context);
}

} // namespace

CommandDef constraintCommand(const CommandContext& context) {
  CommandDef def;
  // Constraint Set (mitcad#2293, Constraint Set before it): several
  // constraints in one feature, with limits and rest values; the
  // Constraint panel adds one at a time.
  def.id = QStringLiteral("assemble.constraint");
  def.name = QObject::tr("Constraint Set");
  def.icon = QStringLiteral("constraint");
  def.tooltip = QObject::tr("Several constraints that hold components together, with limits and rest values");
  def.keywords = {QStringLiteral("assembly"), QStringLiteral("mate"),       QStringLiteral("align"),
                  QStringLiteral("insert"),   QStringLiteral("tangent"),    QStringLiteral("concentric"),
                  QStringLiteral("flush"),    QStringLiteral("angle"),      QStringLiteral("limits"),
                  QStringLiteral("rows"),     QStringLiteral("constraints")};
  def.featureType = QStringLiteral("constraint_set");
  const auto lengthLimits = [&context](const CommandState& row) {
    return limited(row) && rowType(row, context) == QStringLiteral("align");
  };
  const auto angleLimits = [&context](const CommandState& row) {
    return limited(row) && rowType(row, context) == QStringLiteral("angle");
  };
  const auto resting = [&context](const CommandState& row) {
    return limited(row) && row.checked(QStringLiteral("rest_on")) &&
           QStringList{QStringLiteral("align"), QStringLiteral("angle")}.contains(rowType(row, context));
  };
  def.inputs = {
      listInput(
          kRows, QObject::tr("Constraints"),
          {apartFromGeometry2(
               sideOriginInput(QStringLiteral("a"), QObject::tr("Geometry 1"),
                           QObject::tr("A face, edge, point, axis or plane of the component that moves"))
                   .withGhosts(ghostUntilPicked(QStringLiteral("b")))),
           apartFromGeometry1(
               sideOriginInput(QStringLiteral("b"), QObject::tr("Geometry 2"),
                           QObject::tr("Geometry of another component that geometry 1 is held against"))),
           choiceInput(QStringLiteral("type"), QObject::tr("Type"), {}, kAuto)
               .withTooltip(QObject::tr("What the row holds; Automatic follows the picks"))
               .withChoices([&context](const CommandState& row) {
                 Choices choices;
                 const QString inferred = inferredType(row, context);
                 choices.append({kAuto, automaticTypeLabel(constraintTypeLabel(inferred))});
                 // The types in the interface language (mitcad#3938).
                 choices += shownChoices(constraintTypes());
                 return choices;
               }),
           apartFromGeometry1(selectionInput(QStringLiteral("b2"), QObject::tr("Second Face"), SelectKind::Face, 0, 1)
                                  .withTooltip(QObject::tr("Geometry 1 is centered between geometry 2 and this face"))
                                  .withVisible(typeIn(context, {QStringLiteral("center")}))),
           // A width between two faces on each side (mitcad#3495).
           apartFromGeometry2(
               selectionInput(QStringLiteral("a2"), QObject::tr("Second Moving Face"), SelectKind::Face, 0, 1)
                   .withTooltip(QObject::tr("The middle of geometry 1 and this face is what is centered"))
                   .withVisible(typeIn(context, {QStringLiteral("center")}))),
           checkInput(QStringLiteral("parallel"), QObject::tr("Parallel"), false)
               .withTooltip(QObject::tr("Also holds geometry 1 parallel to geometry 2; the other motions stay free"))
               .withVisible(typeIn(context, {QStringLiteral("center")})),
           valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
               .withTooltip(QObject::tr("Along geometry 2's normal or axis"))
               .withVisible([&context](const CommandState& row) {
                 const QString type = rowType(row, context);
                 return type == QStringLiteral("insert") || (type == QStringLiteral("align") && !limited(row));
               }),
           valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
               .withTooltip(QObject::tr("Between the normals or axes, 0 to 180 degrees"))
               .withVisible([&context](const CommandState& row) {
                 return rowType(row, context) == QStringLiteral("angle") && !limited(row);
               }),
           flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
               .withTooltip(QObject::tr("Planes and circles the same way instead of facing; a tangent inside"))
               .withVisible(typeIn(context, {QStringLiteral("align"), QStringLiteral("angle"),
                                             QStringLiteral("tangent"), QStringLiteral("insert")})),
           checkInput(QStringLiteral("lock_rotation"), QObject::tr("Lock Rotation"), false)
               .withTooltip(QObject::tr("Holds the turn about the axis where it is now"))
               .withVisible(typeIn(context, {QStringLiteral("insert"), QStringLiteral("insert_axis")})),
           checkInput(QStringLiteral("limits"), QObject::tr("Limits"), false)
               .withTooltip(QObject::tr("The offset or angle stays between a minimum and a maximum"))
               .withVisible(typeIn(context, {QStringLiteral("align"), QStringLiteral("angle")})),
           valueInput(QStringLiteral("min"), QObject::tr("Minimum"), ValueKind::Length, QStringLiteral("0 mm"))
               .withTooltip(QObject::tr("The smallest offset the components may move to"))
               .withVisible(lengthLimits),
           valueInput(QStringLiteral("max"), QObject::tr("Maximum"), ValueKind::Length, QStringLiteral("10 mm"))
               .withTooltip(QObject::tr("The largest offset the components may move to"))
               .withVisible(lengthLimits),
           valueInput(QStringLiteral("min_angle"), QObject::tr("Minimum"), ValueKind::Angle, QStringLiteral("0 deg"))
               .withTooltip(QObject::tr("The smallest angle the components may turn to"))
               .withVisible(angleLimits),
           valueInput(QStringLiteral("max_angle"), QObject::tr("Maximum"), ValueKind::Angle, QStringLiteral("90 deg"))
               .withTooltip(QObject::tr("The largest angle the components may turn to"))
               .withVisible(angleLimits),
           checkInput(QStringLiteral("rest_on"), QObject::tr("Rest"), false)
               .withTooltip(QObject::tr("The value it is held at unless dragged"))
               .withVisible([&context](const CommandState& row) {
                 return limited(row) &&
                        QStringList{QStringLiteral("align"), QStringLiteral("angle")}.contains(rowType(row, context));
               }),
           valueInput(QStringLiteral("rest"), QObject::tr("Rest Value"), ValueKind::Length, QStringLiteral("0 mm"))
               .withTooltip(QObject::tr("The offset held unless dragged, between the minimum and the maximum"))
               .withVisible([resting, &context](const CommandState& row) {
                 return resting(row) && rowType(row, context) == QStringLiteral("align");
               }),
           valueInput(QStringLiteral("rest_angle"), QObject::tr("Rest Value"), ValueKind::Angle, QStringLiteral("0 deg"))
               .withTooltip(QObject::tr("The angle held unless dragged, between the minimum and the maximum"))
               .withVisible([resting, &context](const CommandState& row) {
                 return resting(row) && rowType(row, context) == QStringLiteral("angle");
               }),
           // A locked insert's turn as loaded: an edit keeps it.
           hidden(QStringLiteral("lock_angle")),
           // The origins' frame overrides as loaded (mitcad#1885).
           hidden(overrideInput(QStringLiteral("a"))), hidden(overrideInput(QStringLiteral("b"))),
           hidden(overrideInput(QStringLiteral("b2"))), hidden(overrideInput(QStringLiteral("a2")))},
          QObject::tr("Add Constraint"), QObject::tr("Constraint %1"))
          // A row that waits for its picks leaves the others' preview
          // (mitcad#1813).
          .withCompleteRowsPreviewed(),
      // A row's value played back and forth from the preview (mitcad#1790).
      animateInput([&context](const CommandState& state) { return constraintMotionChoices(state, context); }),
      hidden(QStringLiteral("component")),
      // The component that holds the picks (mitcad#1856).
      hidden(QStringLiteral("holder")),
      hidden(QStringLiteral("kept")),
  };
  def.addOptions = intoHolder(context);
  def.enabled = [&context] { return occurrenceCount(context) > 1; };
  // The picks on the component the preview moves are drawn where the
  // preview puts it, not also where the design has it (mitcad#1813), as
  // Joint's.
  def.previewReported = keepPlacements;
  def.pickMoved = pickMovedInPreview;

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QString component = jointComponent(state, context);
    const QStringList paths = placingPaths(component, context);
    QJsonArray rows;
    for (int i = 0; i < state.rows(kRows); ++i) {
      const CommandState row = state.row(kRows, i);
      const Built out =
          buildConstraintRow(row, row.checked(QStringLiteral("flip")), paths, component, context, rowKeyOf(i));
      if (!out.error.isEmpty()) {
        return out;
      }
      rows.append(out.def);
    }
    return Built::of({{QStringLiteral("type"), QStringLiteral("constraint_set")}, {kRows, rows}});
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    const QString prefix = seenOccurrence(component, context); // the picks where it is shown (mitcad#6494)
    const QJsonArray rows = feature.value(kRows).toArray();
    state.setRows(kRows, static_cast<int>(rows.size()));
    for (int i = 0; i < rows.size(); ++i) {
      loadConstraintRow(rows[i].toObject(), state, rowKeyOf(i), prefix, feature, context);
    }
  };

  def.canEdit = [&context](const QJsonObject& feature) { return constraintRefusal(feature, context).isEmpty(); };
  def.editRefusal = [&context](const QJsonObject& feature) { return constraintRefusal(feature, context); };

  def.describe = [](const CommandState&, const CommandContext& context) { return addedConstraintLine(context); };
  withAnimate(def, constraintPanelMotion);
  // A row's component at the Minimum, Maximum or Rest Value being edited,
  // as in Joint (mitcad#5096).
  def.previewFocused = constraintFocusedPreview;
  return def;
}

// ---------------------------------------------------------------------------
// Constraint (mitcad#2293): one assembly constraint at a time, beside
// Constraint Set. The type first (Automatic from the picks), Geometry 1 and
// Geometry 2, the type's own inputs (Second Face, Second Moving Face and
// Parallel of a center, mitcad#3495; Offset or Angle,
// Orientation: Flip as a choice of two, Lock Rotation) and Suppress. OK or
// Apply adds a `constraint_set` of that one row, the same feature and
// solver as Constraint Set's; Apply keeps the panel open for the next one
// with its type. A set of one row without limits is edited here, any other
// with Constraint Set (registered after it: CommandRegistry::editorOf takes
// the first that can edit).

namespace {

const QString kFacing = QStringLiteral("facing");
const QString kSameWay = QStringLiteral("same_way");

// Whether a set is one constraint the Constraint panel holds whole: one
// row, no limits, nothing Constraint Set would refuse.
bool singleConstraint(const QJsonObject& feature, const CommandContext& context) {
  const QJsonArray rows = feature.value(kRows).toArray();
  return rows.size() == 1 && !rows.first().toObject().contains(QStringLiteral("limits")) &&
         constraintRefusal(feature, context).isEmpty();
}

} // namespace

CommandDef singleConstraintCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.constraint_one");
  def.name = QObject::tr("Constraint");
  def.icon = QStringLiteral("constraint-one");
  // The types and Shift-click on OK are the user guide's ("Constraint").
  def.tooltip = QObject::tr("Holds one component against another, one constraint at a time");
  def.keywords = {QStringLiteral("assembly"), QStringLiteral("mate"),     QStringLiteral("align"),
                  QStringLiteral("flush"),    QStringLiteral("angle"),    QStringLiteral("tangent"),
                  QStringLiteral("insert"),   QStringLiteral("center"),   QStringLiteral("concentric"),
                  QStringLiteral("symmetric")};
  def.featureType = QStringLiteral("constraint_set");
  def.inputs = {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"), {}, kAuto)
          .withTooltip(QObject::tr("What the constraint holds; Automatic follows the picks"))
          .withChoices([&context](const CommandState& state) {
            Choices choices;
            const QString inferred = inferredType(state, context);
            choices.append({kAuto, automaticTypeLabel(constraintTypeLabel(inferred))});
            // The types in the interface language (mitcad#3938).
            choices += shownChoices(constraintTypes());
            return choices;
          }),
      apartFromGeometry2(sideOriginInput(QStringLiteral("a"), QObject::tr("Geometry 1"),
                                     QObject::tr("A face, edge, point, axis or plane of the component that moves"))
                             .withGhosts(ghostUntilPicked(QStringLiteral("b")))),
      apartFromGeometry1(sideOriginInput(QStringLiteral("b"), QObject::tr("Geometry 2"),
                                     QObject::tr("Geometry of another component that geometry 1 is held against"))),
      apartFromGeometry1(selectionInput(QStringLiteral("b2"), QObject::tr("Second Face"), SelectKind::Face, 0, 1)
                             .withTooltip(QObject::tr("Geometry 1 is centered between geometry 2 and this face"))
                             .withVisible(typeIn(context, {QStringLiteral("center")}))),
      // A width between two faces on each side (mitcad#3495).
      apartFromGeometry2(selectionInput(QStringLiteral("a2"), QObject::tr("Second Moving Face"), SelectKind::Face, 0, 1)
                             .withTooltip(QObject::tr("The middle of geometry 1 and this face is what is centered"))
                             .withVisible(typeIn(context, {QStringLiteral("center")}))),
      checkInput(QStringLiteral("parallel"), QObject::tr("Parallel"), false)
          .withTooltip(QObject::tr("Also holds geometry 1 parallel to geometry 2; the other motions stay free"))
          .withVisible(typeIn(context, {QStringLiteral("center")})),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along geometry 2's normal or axis"))
          .withVisible(typeIn(context, {QStringLiteral("align"), QStringLiteral("insert")})),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("Between the normals or axes, 0 to 180 degrees"))
          .withVisible(typeIn(context, {QStringLiteral("angle")})),
      // Flip as a choice of two: what each way does, in words.
      choiceInput(QStringLiteral("orientation"), QObject::tr("Orientation"), {}, kFacing)
          .withTooltip(QObject::tr("Faces facing each other or the same way; a tangent outside or inside"))
          .withChoices([&context](const CommandState& state) {
            // Disambiguated: "Inside" alone is a measurement's elsewhere.
            // Translated here in the context the panel looks labels up in
            // (mitcad#2737), with the disambiguation it cannot give.
            if (rowType(state, context) == QStringLiteral("tangent")) {
              return Choices{
                  {kFacing, QCoreApplication::translate("Choice", "Outside",
                                                        "Constraint orientation: a tangent touching outside")},
                  {kSameWay, QCoreApplication::translate("Choice", "Inside",
                                                         "Constraint orientation: a tangent touching inside")}};
            }
            return Choices{
                {kFacing, QCoreApplication::translate("Choice", "Facing",
                                                      "Constraint orientation: the faces face each other")},
                {kSameWay, QCoreApplication::translate("Choice", "Same Way",
                                                       "Constraint orientation: the faces point the same way")}};
          })
          .withVisible(typeIn(context, kFlippable)),
      checkInput(QStringLiteral("lock_rotation"), QObject::tr("Lock Rotation"), false)
          .withTooltip(QObject::tr("Holds the turn about the axis where it is now"))
          .withVisible(typeIn(context, {QStringLiteral("insert"), QStringLiteral("insert_axis")})),
      checkInput(QStringLiteral("suppressed"), QObject::tr("Suppress"), false)
          .withTooltip(QObject::tr("Added suppressed: it holds nothing until it is unsuppressed")),
      // A locked insert's turn as loaded: an edit keeps it.
      hidden(QStringLiteral("lock_angle")),
      // The origins' frame overrides as loaded (mitcad#1885).
      hidden(overrideInput(QStringLiteral("a"))),
      hidden(overrideInput(QStringLiteral("b"))),
      hidden(overrideInput(QStringLiteral("b2"))),
      hidden(overrideInput(QStringLiteral("a2"))),
      hidden(QStringLiteral("component")),
      // The component that holds the picks (mitcad#1856).
      hidden(QStringLiteral("holder")),
  };
  def.suppressInput = QStringLiteral("suppressed");
  def.addOptions = intoHolder(context);
  def.enabled = [&context] { return occurrenceCount(context) > 1; };
  // The picks on the component the preview moves are drawn where the
  // preview puts it, as Constraint Set's and Joint's (mitcad#1813).
  def.previewReported = keepPlacements;
  def.pickMoved = pickMovedInPreview;

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QString component = jointComponent(state, context);
    const Built row = buildConstraintRow(state, state.choice(QStringLiteral("orientation")) == kSameWay,
                                         placingPaths(component, context), component, context, ownKey);
    if (!row.error.isEmpty()) {
      return row;
    }
    return Built::of({{QStringLiteral("type"), QStringLiteral("constraint_set")}, {kRows, QJsonArray{row.def}}});
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    const QString prefix = seenOccurrence(component, context); // the picks where it is shown (mitcad#6494)
    loadConstraintRow(feature.value(kRows).toArray().at(0).toObject(), state, ownKey, prefix, feature, context);
    state.setChoice(QStringLiteral("orientation"), state.checked(QStringLiteral("flip")) ? kSameWay : kFacing);
  };
  // One row without limits; any other set opens in Constraint Set.
  def.canEdit = [&context](const QJsonObject& feature) { return singleConstraint(feature, context); };

  // Several in a row (mitcad#3027, no Apply): Shift + click on OK adds this
  // one and opens the next with the settings just used (its Type among
  // them) and the component chosen to hold the picks; the picks start empty.
  def.okAgain = true;
  def.repeatState = {QStringLiteral("holder")};
  def.describe = [](const CommandState&, const CommandContext& context) { return addedConstraintLine(context); };
  return def;
}

// ---------------------------------------------------------------------------
// Contact Set (mitcad#454): components whose bodies may touch but not pass
// through each other while joints move. Not a feature: OK runs
// `add_contact_set` (or `edit_contact_set` for the one edited, the hidden
// input "set"), one undo step that recomputes nothing.

CommandDef contactSetCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.contact_set");
  def.name = QObject::tr("Contact Set");
  def.icon = QStringLiteral("contact-set");
  def.tooltip = QObject::tr("Components that stop each other where they touch while joints move");
  def.keywords = {QStringLiteral("contact"), QStringLiteral("collision"), QStringLiteral("stop"),
                  QStringLiteral("interference")};
  def.modelCommand = true;
  def.inputs = {
      selectionInput(QStringLiteral("occurrences"), QObject::tr("Components"),
                     SelectKind::Component | SelectKind::Body, 2, 0)
          .withTooltip(QObject::tr("Components in the browser, or bodies they place"))
          .withAccepts(isPlaced)
          .withConvert(occurrenceItem),
      checkInput(QStringLiteral("suppressed"), QObject::tr("Suppressed"), false)
          .withTooltip(QObject::tr("A suppressed set stops nothing")),
      hidden(QStringLiteral("set")),
  };
  def.enabled = [&context] { return occurrenceCount(context) > 1; };
  def.build = [](const CommandState& state, const CommandContext&) {
    QJsonArray occurrences;
    for (const SelectionItem& item : state.items(QStringLiteral("occurrences"))) {
      if (!item.occurrence.isEmpty() && !occurrences.contains(item.occurrence)) {
        occurrences.append(item.occurrence);
      }
    }
    if (occurrences.size() < 2) {
      return Built::failure(QObject::tr("Select two or more components."), QStringLiteral("occurrences"));
    }
    const QString set = state.text(QStringLiteral("set"));
    const bool suppressed = state.checked(QStringLiteral("suppressed"));
    QJsonObject command = set.isEmpty()
                              ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_contact_set")}}
                              : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_contact_set")},
                                            {QStringLiteral("name"), set}};
    command.insert(QStringLiteral("occurrences"), occurrences);
    command.insert(QStringLiteral("suppressed"), suppressed);
    Built built;
    built.def = {{QStringLiteral("commands"), QJsonArray{command}},
                 {QStringLiteral("label"), set.isEmpty() ? QStringLiteral("Add Contact Set")
                                                         : QStringLiteral("Edit %1").arg(set)}};
    return built;
  };
  // An entry of the `contact_sets` query, to edit.
  def.load = [](const QJsonObject& set, CommandState& state, const CommandContext&) {
    state.setText(QStringLiteral("set"), str(set, "name"));
    state.setChecked(QStringLiteral("suppressed"), set.value(QStringLiteral("suppressed")).toBool());
    Selection items;
    for (const QJsonValue& value : set.value(QStringLiteral("occurrences")).toArray()) {
      SelectionItem item{SelectKind::Component, QString(), QString(), QString()};
      item.occurrence = str(value.toObject(), "path");
      items.append(item);
    }
    state.setItems(QStringLiteral("occurrences"), items);
  };
  def.describe = [](const CommandState& state, const CommandContext& context) {
    QJsonArray sets;
    try {
      sets = context.queryArray(QStringLiteral("contact_sets"));
    } catch (const std::exception&) {
    }
    const QString edited = state.text(QStringLiteral("set"));
    if (!edited.isEmpty()) {
      return QStringLiteral("Edited contact set %1").arg(edited);
    }
    const QJsonObject set = sets.isEmpty() ? QJsonObject() : sets.last().toObject();
    QStringList names;
    for (const QJsonValue& value : set.value(QStringLiteral("occurrences")).toArray()) {
      names << str(value.toObject(), "name");
    }
    return QStringLiteral("Added contact set %1: %2").arg(str(set, "name"), names.join(QStringLiteral(", ")));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Capture Position and Show Position (mitcad#3395): named, saved states of
// the assembly's joints and chosen parameters, which Project and Intersect
// can see other components' geometry in (their Position chooser). Not
// features: OK runs `capture_assembly_position` (or
// `recapture_assembly_position` and `rename_assembly_position` for a
// Position chosen) and `show_assembly_position`, one undo step each.

namespace {

// Capture Position's first choice: a new Position. Marked for the panel's
// translation of choices.
const char* const kNewPosition = QT_TRANSLATE_NOOP("Choice", "New Position");

// The parameter names typed in, separated by commas.
QJsonArray typedParameters(const CommandState& state) {
  QJsonArray names;
  for (const QString& part : state.text(QStringLiteral("parameters")).split(QLatin1Char(','))) {
    const QString name = part.trimmed();
    if (!name.isEmpty() && !names.contains(name)) {
      names.append(name);
    }
  }
  return names;
}

// The saved Position a choice's value (its id) names, by name for the log.
QString positionName(const CommandContext& context, const QString& id) {
  for (const auto& choice : savedPositionChoices(context)) {
    if (choice.first == id) {
      return choice.second;
    }
  }
  return id;
}

} // namespace

CommandDef capturePositionCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.capture_position");
  def.name = QObject::tr("Capture Position");
  def.icon = QStringLiteral("position");
  def.tooltip = QObject::tr("Saves where the joints are as a Position that sketches can project geometry in");
  def.keywords = {QStringLiteral("position"), QStringLiteral("design state"), QStringLiteral("snapshot"),
                  QStringLiteral("save pose"), QStringLiteral("assembly state")};
  def.modelCommand = true;
  def.inputs = {
      choiceInput(QStringLiteral("position"), QObject::tr("Position"), {}, QString())
          .withTooltip(QObject::tr("A new Position, or a saved one to capture again where the joints are now"))
          .withChoices([&context](const CommandState&) {
            // New Position in the interface language (mitcad#3938), the
            // saved positions under their names.
            Choices positions{{QString(), QCoreApplication::translate("Choice", kNewPosition)}};
            positions.append(savedPositionChoices(context));
            return positions;
          }),
      textInput(QStringLiteral("name"), QObject::tr("Name"))
          .withTooltip(QObject::tr("Its name; empty: Position1, Position2 and so on, or the name it has")),
      textInput(QStringLiteral("parameters"), QObject::tr("Parameters"))
          .withTooltip(QObject::tr("Parameters it keeps, separated by commas; empty: the configuration's options, "
                                   "or those it kept")),
  };
  def.enabled = [&context] { return occurrenceCount(context) > 1; };
  def.build = [](const CommandState& state, const CommandContext&) {
    const QString chosen = state.choice(QStringLiteral("position"));
    const QString name = state.text(QStringLiteral("name")).trimmed();
    const QJsonArray parameters = typedParameters(state);
    QJsonArray commands;
    if (chosen.isEmpty()) {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("capture_assembly_position")}};
      if (!name.isEmpty()) {
        command.insert(QStringLiteral("name"), name);
      }
      if (!parameters.isEmpty()) {
        command.insert(QStringLiteral("parameters"), parameters);
      }
      commands.append(command);
    } else {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("recapture_assembly_position")},
                          {QStringLiteral("position"), chosen}};
      if (!parameters.isEmpty()) {
        command.insert(QStringLiteral("parameters"), parameters);
      }
      commands.append(command);
      if (!name.isEmpty()) {
        commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("rename_assembly_position")},
                                    {QStringLiteral("position"), chosen},
                                    {QStringLiteral("new_name"), name}});
      }
    }
    Built built;
    built.def = {{QStringLiteral("commands"), commands},
                 {QStringLiteral("label"), chosen.isEmpty() ? QStringLiteral("Capture Position")
                                                            : QStringLiteral("Capture Position Again")}};
    return built;
  };
  def.describe = [&context](const CommandState& state, const CommandContext&) {
    const QString chosen = state.choice(QStringLiteral("position"));
    if (!chosen.isEmpty()) {
      return QStringLiteral("Captured position %1 again").arg(positionName(context, chosen));
    }
    const Choices saved = savedPositionChoices(context);
    return QStringLiteral("Captured position %1").arg(saved.isEmpty() ? QString() : saved.last().second);
  };
  return def;
}

CommandDef showPositionCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.show_position");
  def.name = QObject::tr("Show Position");
  def.icon = QStringLiteral("position");
  def.tooltip = QObject::tr("Drives the joints to a saved Position; geometry projected in Positions stays");
  def.keywords = {QStringLiteral("position"), QStringLiteral("design state"), QStringLiteral("restore pose")};
  def.modelCommand = true;
  def.inputs = {
      choiceInput(QStringLiteral("position"), QObject::tr("Position"), {}, QString())
          .withTooltip(QObject::tr("The saved Position to show"))
          .withChoices([&context](const CommandState&) { return savedPositionChoices(context); }),
  };
  def.enabled = [&context] { return !savedPositionChoices(context).isEmpty(); };
  // The first saved Position chosen when it opens (mitcad#3705), so that the
  // panel does not open on an error.
  def.init = [&context](CommandState& state, const CommandContext&) {
    if (state.choice(QStringLiteral("position")).isEmpty()) {
      const Choices saved = savedPositionChoices(context);
      if (!saved.isEmpty()) {
        state.setChoice(QStringLiteral("position"), saved.first().first);
      }
    }
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    const QString chosen = state.choice(QStringLiteral("position"));
    if (chosen.isEmpty()) {
      return Built::failure(QObject::tr("Choose a saved Position."), QStringLiteral("position"));
    }
    Built built;
    built.def = {{QStringLiteral("commands"),
                  QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("show_assembly_position")},
                                         {QStringLiteral("position"), chosen}}}},
                 {QStringLiteral("label"), QStringLiteral("Show Position")}};
    return built;
  };
  def.describe = [&context](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Showed position %1").arg(positionName(context, state.choice(QStringLiteral("position"))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Motion Link (mitcad#466): one joint's free motion follows another's (the
// driver, A): gears, a rack and pinion, a screw, a plain ratio, or a cam
// with its follower; one `motion_link` feature. A size is a value, or the
// radius of round geometry picked beside it. "Keep where they are" adds the
// offset that leaves the joints where they are (the `motion_link_offset`
// query); a cam's follower otherwise moves to touch the cam.

namespace {

const Choices kCouplings = {{QStringLiteral("gear"), QStringLiteral("Gears")},
                            {QStringLiteral("rack_pinion"), QStringLiteral("Rack and Pinion")},
                            {QStringLiteral("screw"), QStringLiteral("Screw")},
                            {QStringLiteral("ratio"), QStringLiteral("Ratio")},
                            {QStringLiteral("cam"), QStringLiteral("Cam")}};
const Choices kFollowers = {{QStringLiteral("knife"), QStringLiteral("Knife Edge")},
                            {QStringLiteral("roller"), QStringLiteral("Roller")},
                            {QStringLiteral("flat"), QStringLiteral("Flat Face")}};

std::function<bool(const CommandState&)> couplingIs(const QStringList& types) {
  return [types](const CommandState& state) { return types.contains(state.choice(QStringLiteral("coupling"))); };
}

QString linkedJoint(const CommandState& state, const QString& side) {
  const Selection& items = state.items(side);
  return items.isEmpty() ? QString() : items.first().owner;
}

// The chosen motion of a side's joint (its first when the choice is not one
// of its motions).
QString linkedMotion(const CommandState& state, const QString& side, const CommandContext& context) {
  const QStringList motions = jointMotions(jointEntry(linkedJoint(state, side), context));
  const QString chosen = state.choice(side + QStringLiteral("_motion"));
  return motions.contains(chosen) ? chosen : motions.value(0);
}

InputDef motionChoice(const QString& side, const QString& label, const CommandContext& context) {
  return choiceInput(side + QStringLiteral("_motion"), label, {}, QString())
      .withChoices([&context, side](const CommandState& state) {
        Choices choices;
        for (const QString& motion : jointMotions(jointEntry(linkedJoint(state, side), context))) {
          choices.append({motion, motionLabel(motion)});
        }
        return choices;
      });
}

// Round geometry for a size: a cylindrical, conical or spherical face, a
// circular edge, a sketch circle or arc.
bool isRound(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Face:
    return item.geometry == QStringLiteral("cylinder") || item.geometry == QStringLiteral("cone") ||
           item.geometry == QStringLiteral("sphere");
  case SelectKind::Edge:
  case SelectKind::SketchCurve:
    return item.geometry == QStringLiteral("circle") || item.geometry == QStringLiteral("arc");
  default:
    return false;
  }
}

// A size's inputs: its value, and round geometry that gives it instead.
QVector<InputDef> sizeInputs(const QString& id, const QString& label, const QString& defaultText,
                             const QString& tip, std::function<bool(const CommandState&)> shown) {
  InputDef round = selectionInput(id + QStringLiteral("_round"), QObject::tr("%1 From").arg(label),
                                  SelectKind::Face | SelectKind::Edge | SelectKind::SketchCurve, 0, 1)
                       .withTooltip(QObject::tr("A round face, circular edge or circle whose radius it is"))
                       .withAccepts(isRound)
                       .withVisible(shown);
  return {valueInput(id, label, ValueKind::Length, defaultText)
              .withTooltip(tip)
              .withVisible([shown, id](const CommandState& state) {
                return shown(state) && state.items(id + QStringLiteral("_round")).isEmpty();
              }),
          round};
}

// A size of the definition: its round geometry's origin, else its value.
std::optional<QJsonValue> sizeOf(const CommandState& state, const QString& id, const QStringList& paths) {
  const Selection& round = state.items(id + QStringLiteral("_round"));
  if (round.isEmpty()) {
    return QJsonValue(state.expression(id));
  }
  const auto path = pathFrom(round.first(), paths);
  if (!path) {
    return std::nullopt;
  }
  return QJsonValue(originOf(round.first(), *path));
}

void loadSize(CommandState& state, const QString& id, const QJsonValue& size, const QJsonObject& feature,
              const QString& prefix, const CommandContext& context) {
  if (size.isObject()) {
    state.setItems(id + QStringLiteral("_round"), {originItem(size, prefix, context)});
  } else {
    loadValue(state, id, size, feature, context);
  }
}

QJsonObject linkOf(const QJsonObject& joints, const std::function<bool(const QJsonObject&)>& fits) {
  return newest(joints.value(QStringLiteral("links")).toArray(), fits);
}

// "MotionLink1: gear, Joint1 rz to Joint2 rz, placed".
QString linkLine(const QJsonObject& link) {
  const auto side = [&link](const char* key) {
    const QJsonObject s = link.value(QLatin1String(key)).toObject();
    return QStringLiteral("%1 %2").arg(str(s, "name"), str(s, "motion"));
  };
  QString line = QStringLiteral("%1: %2, %3 to %4, %5")
                     .arg(str(link, "name"), str(link, "coupling"), side("a"), side("b"), str(link, "state"));
  const QString error = str(link, "error");
  if (!error.isEmpty()) {
    line += QStringLiteral(": ") + error;
  }
  return line;
}

} // namespace

CommandDef motionLinkCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("assemble.motion_link");
  def.name = QObject::tr("Motion Link");
  def.icon = QStringLiteral("motion-link");
  def.tooltip = QObject::tr("Makes one joint's motion follow another's: gears, rack and pinion, screw, cam");
  def.keywords = {QStringLiteral("gear"),  QStringLiteral("rack"),     QStringLiteral("pinion"),
                  QStringLiteral("screw"), QStringLiteral("cam"),      QStringLiteral("coupling"),
                  QStringLiteral("ratio"), QStringLiteral("follower"), QStringLiteral("motion")};
  def.featureType = QStringLiteral("motion_link");
  const auto jointPick = [&context](const QString& id, const QString& label, const QString& tip) {
    return selectionInput(id, label, SelectKind::Feature, 1, 1)
        .withTooltip(tip)
        .withAccepts([&context](const SelectionItem& item) { return drivable(item, context); });
  };
  const auto cam = couplingIs({QStringLiteral("cam")});
  const auto roller = [cam](const CommandState& state) {
    return cam(state) && state.choice(QStringLiteral("follower")) == QStringLiteral("roller");
  };
  const auto followerTurns = askedWhenIdle(context, [&context](const CommandState& state) {
    return isTurn(linkedMotion(state, QStringLiteral("b"), context));
  });
  // A cam's follower touches the cam: its offset is only what is given.
  const auto keep = [cam](const CommandState& state) { return !cam(state) && state.checked(QStringLiteral("keep")); };
  InputDef profile = selectionInput(QStringLiteral("profile"), QObject::tr("Cam Profile"),
                                    SelectKind::Face | SelectKind::SketchCurve, 0, 1)
                         .withTooltip(QObject::tr("A flat face of the cam, or a curve of the sketch profile it is cut from"))
                         .withVisible(cam);
  InputDef tip = selectionInput(QStringLiteral("tip"), QObject::tr("Follower Tip"), kOriginKinds, 0, 1)
                     .withTooltip(QObject::tr("The knife's point or the roller's center on the follower"))
                     .withVisible(cam);
  def.inputs = {
      choiceInput(QStringLiteral("coupling"), QObject::tr("Type"), kCouplings, QStringLiteral("gear"))
          .withTooltip(QObject::tr("How the follower follows the driver")),
      jointPick(QStringLiteral("a"), QObject::tr("Driver"), QObject::tr("The joint that drives; a cam turns on a "
                                                                        "revolute joint")),
      motionChoice(QStringLiteral("a"), QObject::tr("Driver Motion"), context),
      jointPick(QStringLiteral("b"), QObject::tr("Follower"), QObject::tr("The joint that follows")),
      motionChoice(QStringLiteral("b"), QObject::tr("Follower Motion"), context),
  };
  def.inputs += sizeInputs(QStringLiteral("ra"), QObject::tr("Driver Gear"), QStringLiteral("10 mm"),
                           QObject::tr("Its pitch radius, or any size in proportion, like its tooth count"),
                           couplingIs({QStringLiteral("gear")}));
  def.inputs += sizeInputs(QStringLiteral("rb"), QObject::tr("Follower Gear"), QStringLiteral("20 mm"),
                           QObject::tr("Its pitch radius, or any size in proportion, like its tooth count"),
                           couplingIs({QStringLiteral("gear")}));
  def.inputs += {checkInput(QStringLiteral("internal"), QObject::tr("Internal Gear"), false)
                     .withTooltip(QObject::tr("A ring gear: both turn the same way"))
                     .withVisible(couplingIs({QStringLiteral("gear")}))};
  def.inputs += sizeInputs(QStringLiteral("radius"), QObject::tr("Pinion Radius"), QStringLiteral("10 mm"),
                           QObject::tr("The rack travels this far per radian of the pinion"),
                           couplingIs({QStringLiteral("rack_pinion")}));
  def.inputs += {
      valueInput(QStringLiteral("lead"), QObject::tr("Lead"), ValueKind::Length, QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("The travel per turn"))
          .withVisible(couplingIs({QStringLiteral("screw")})),
      valueInput(QStringLiteral("ratio"), QObject::tr("Ratio"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The follower's value per the driver's, each in mm or radians"))
          .withVisible(couplingIs({QStringLiteral("ratio")})),
      profile,
      choiceInput(QStringLiteral("follower"), QObject::tr("Follower"), kFollowers, QStringLiteral("knife"))
          .withTooltip(QObject::tr("What touches the cam: a knife's point, a roller or a flat face"))
          .withVisible(cam),
  };
  def.inputs += sizeInputs(QStringLiteral("roller"), QObject::tr("Roller Radius"), QStringLiteral("2 mm"),
                           QObject::tr("The roller's radius"), roller);
  def.inputs += {
      tip,
      checkInput(QStringLiteral("reverse"), QObject::tr("Reverse"), false)
          .withTooltip(QObject::tr("The follower the other way; a cam's follower from the cam's other side")),
      checkInput(QStringLiteral("keep"), QObject::tr("Keep Where They Are"), true)
          .withTooltip(QObject::tr("The offset that leaves the joints where they are now"))
          .withVisible([cam](const CommandState& state) { return !cam(state); }),
      valueInput(QStringLiteral("offset_angle"), QObject::tr("Offset"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The follower's value when the driver is at zero"))
          .withVisible([keep, followerTurns](const CommandState& state) { return !keep(state) && followerTurns(state); }),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The follower's value when the driver is at zero"))
          .withVisible([keep, followerTurns](const CommandState& state) { return !keep(state) && !followerTurns(state); }),
      hidden(QStringLiteral("component")),
  };
  def.enabled = [&context] { return anyFreeMotion(context); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const QString component = jointComponent(state, context);
    const QStringList paths = placingPaths(component, context);
    QJsonObject link{{QStringLiteral("type"), QStringLiteral("motion_link")}};
    for (const QString& side : {QStringLiteral("a"), QStringLiteral("b")}) {
      const QString joint = linkedJoint(state, side);
      const QString motion = linkedMotion(state, side, context);
      if (joint.isEmpty() || motion.isEmpty()) {
        return Built::failure(side == QStringLiteral("a") ? QObject::tr("Select the driving joint.")
                                                          : QObject::tr("Select the following joint."),
                              side);
      }
      link.insert(side, QJsonObject{{QStringLiteral("joint"), joint}, {QStringLiteral("motion"), motion}});
    }
    const QString type = state.choice(QStringLiteral("coupling"));
    QJsonObject coupling{{QStringLiteral("type"), type}};
    const auto size = [&](const QString& id, const QString& key) -> bool {
      const auto value = sizeOf(state, id, paths);
      if (value) {
        coupling.insert(key, *value);
      }
      return value.has_value();
    };
    const Built outside = Built::failure(
        QObject::tr("Select geometry inside %1, the component the link goes into.").arg(componentName(component, context)),
        QString());
    if (type == QStringLiteral("gear")) {
      if (!size(QStringLiteral("ra"), QStringLiteral("ra")) || !size(QStringLiteral("rb"), QStringLiteral("rb"))) {
        return outside;
      }
      if (state.checked(QStringLiteral("internal"))) {
        coupling.insert(QStringLiteral("internal"), true);
      }
    } else if (type == QStringLiteral("rack_pinion")) {
      if (!size(QStringLiteral("radius"), QStringLiteral("radius"))) {
        return outside;
      }
    } else if (type == QStringLiteral("screw")) {
      coupling.insert(QStringLiteral("lead"), state.expression(QStringLiteral("lead")));
    } else if (type == QStringLiteral("ratio")) {
      coupling.insert(QStringLiteral("ratio"), state.expression(QStringLiteral("ratio")));
    } else {
      const Selection& profile = state.items(QStringLiteral("profile"));
      if (profile.isEmpty()) {
        return Built::failure(QObject::tr("Select the cam's profile."), QStringLiteral("profile"));
      }
      const auto profilePath = pathFrom(profile.first(), paths);
      if (!profilePath) {
        return outside;
      }
      coupling.insert(QStringLiteral("profile"), originOf(profile.first(), *profilePath));
      const QString follower = state.choice(QStringLiteral("follower"));
      QJsonObject followerDef{{QStringLiteral("type"), follower}};
      if (follower == QStringLiteral("roller")) {
        const auto radius = sizeOf(state, QStringLiteral("roller"), paths);
        if (!radius) {
          return outside;
        }
        followerDef.insert(QStringLiteral("radius"), *radius);
      }
      coupling.insert(QStringLiteral("follower"), followerDef);
      const Selection& tip = state.items(QStringLiteral("tip"));
      if (!tip.isEmpty()) {
        const auto tipPath = pathFrom(tip.first(), paths);
        if (!tipPath) {
          return outside;
        }
        coupling.insert(QStringLiteral("tip"), originOf(tip.first(), *tipPath));
      }
    }
    link.insert(QStringLiteral("coupling"), coupling);
    const bool reverse = state.checked(QStringLiteral("reverse"));
    if (reverse) {
      link.insert(QStringLiteral("reverse"), true);
    }
    const QString bMotion = link.value(QStringLiteral("b")).toObject().value(QStringLiteral("motion")).toString();
    if (type != QStringLiteral("cam") && state.checked(QStringLiteral("keep"))) {
      // The offset that keeps the joints where they are.
      try {
        const QJsonObject found = context.queryObject(
            {{QStringLiteral("query"), QStringLiteral("motion_link_offset")},
             {QStringLiteral("a"), link.value(QStringLiteral("a"))},
             {QStringLiteral("b"), link.value(QStringLiteral("b"))},
             {QStringLiteral("coupling"), coupling},
             {QStringLiteral("reverse"), reverse},
             {QStringLiteral("component"), component}});
        const double offset = found.value(QStringLiteral("offset")).toDouble();
        if (std::abs(offset) > 1e-12) {
          link.insert(QStringLiteral("offset"), valueText(bMotion, offset, context));
        }
      } catch (const std::exception& e) {
        return Built::failure(mitcad::modelMessage(e.what()), QStringLiteral("b"));
      }
    } else {
      const QString input = isTurn(bMotion) ? QStringLiteral("offset_angle") : QStringLiteral("offset");
      if (nonZero(state, input)) {
        link.insert(QStringLiteral("offset"), state.expression(input));
      }
    }
    return Built::of(link);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString component = featureComponent(str(feature, "uid"), context);
    state.setText(QStringLiteral("component"), component);
    const QString prefix = seenOccurrence(component, context); // the picks where it is shown (mitcad#6494)
    for (const QString& side : {QStringLiteral("a"), QStringLiteral("b")}) {
      const QJsonObject s = feature.value(side).toObject();
      state.setItems(side, {{SelectKind::Feature, str(s, "joint"), QString(), QString()}});
      state.setChoice(side + QStringLiteral("_motion"), str(s, "motion"));
    }
    const QJsonObject coupling = feature.value(QStringLiteral("coupling")).toObject();
    const QString type = str(coupling, "type");
    state.setChoice(QStringLiteral("coupling"), type);
    if (type == QStringLiteral("gear")) {
      loadSize(state, QStringLiteral("ra"), coupling.value(QStringLiteral("ra")), feature, prefix, context);
      loadSize(state, QStringLiteral("rb"), coupling.value(QStringLiteral("rb")), feature, prefix, context);
      state.setChecked(QStringLiteral("internal"), coupling.value(QStringLiteral("internal")).toBool());
    } else if (type == QStringLiteral("rack_pinion")) {
      loadSize(state, QStringLiteral("radius"), coupling.value(QStringLiteral("radius")), feature, prefix, context);
    } else if (type == QStringLiteral("screw")) {
      loadValue(state, QStringLiteral("lead"), coupling.value(QStringLiteral("lead")), feature, context);
    } else if (type == QStringLiteral("ratio")) {
      loadValue(state, QStringLiteral("ratio"), coupling.value(QStringLiteral("ratio")), feature, context);
    } else if (type == QStringLiteral("cam")) {
      state.setItems(QStringLiteral("profile"), {originItem(coupling.value(QStringLiteral("profile")), prefix, context)});
      const QJsonObject follower = coupling.value(QStringLiteral("follower")).toObject();
      state.setChoice(QStringLiteral("follower"), str(follower, "type").isEmpty() ? QStringLiteral("knife")
                                                                                  : str(follower, "type"));
      if (follower.contains(QStringLiteral("radius"))) {
        loadSize(state, QStringLiteral("roller"), follower.value(QStringLiteral("radius")), feature, prefix, context);
      }
      if (coupling.contains(QStringLiteral("tip"))) {
        state.setItems(QStringLiteral("tip"), {originItem(coupling.value(QStringLiteral("tip")), prefix, context)});
      }
    }
    state.setChecked(QStringLiteral("reverse"), feature.value(QStringLiteral("reverse")).toBool());
    // An edit keeps its offset as it is.
    state.setChecked(QStringLiteral("keep"), false);
    const bool turns = isTurn(str(feature.value(QStringLiteral("b")).toObject(), "motion"));
    loadValue(state, turns ? QStringLiteral("offset_angle") : QStringLiteral("offset"),
              feature.value(QStringLiteral("offset")), feature, context);
  };

  def.describe = [](const CommandState&, const CommandContext& context) {
    const QJsonObject link = linkOf(jointsOf(context), [](const QJsonObject&) { return true; });
    return link.isEmpty() ? QStringLiteral("Added motion link") : QStringLiteral("Added motion link %1").arg(linkLine(link));
  };
  // Named after its type, and renamed when an edit changes it, as
  // Preferences > Assembly asks (mitcad#5485).
  def.addOptions = [](QJsonObject& command, const CommandState&) {
    addKindNaming(command, KindNaming::MotionLinks);
  };
  def.editOptions = [](QJsonObject& command, const CommandState&) {
    addKindFollowing(command, KindNaming::MotionLinks);
  };
  // The default name the panel shows (mitcad#6699), by the Type before the
  // joints are picked.
  def.nameQuery = [](const CommandState& state, bool editing) {
    const QJsonObject coupling{{QStringLiteral("type"), state.choice(QStringLiteral("coupling"))}};
    QJsonObject query{{QStringLiteral("def"), QJsonObject{{QStringLiteral("type"), QStringLiteral("motion_link")},
                                                          {QStringLiteral("coupling"), coupling}}}};
    if (editing) {
      addKindFollowing(query, KindNaming::MotionLinks);
    } else {
      addKindNaming(query, KindNaming::MotionLinks);
    }
    return query;
  };
  return def;
}

} // namespace cmd

// The ASSEMBLE group (mitcad#55), in menu order and in the menu's sections
// (CommandDef::section, mitcad#1778): New Component's "components" before
// them (registerCreateCommands), the main window's Animate Joint and
// Motion Study at the end of "motion", then its "insert" section.
void registerAssembleCommands(CommandRegistry& registry, const CommandContext& context) {
  using namespace cmd;
  // What holds the components together.
  registry.add(jointCommand(context));
  registry.add(asBuiltJointCommand(context));
  registry.add(jointOriginCommand(context));
  registry.add(rigidGroupCommand(context));
  // One constraint (mitcad#2293) before Constraint Set (mitcad#148): a set
  // of one row is edited with Constraint, any other with Constraint Set
  // (CommandRegistry::editorOf takes the first that can edit it).
  registry.add(singleConstraintCommand(context));
  registry.add(constraintCommand(context));
  registry.add(pocketInsertCommand(context));
  // How they move.
  registry.add(driveJointCommand(context));
  registry.add(motionLinkCommand(context)); // mitcad#466
  registry.add(contactSetCommand(context)); // mitcad#454
  // Where they are shown for the session (mitcad#3494).
  registry.add(poseCommand(context));
  // Saved Positions of the assembly (mitcad#3395).
  registry.add(capturePositionCommand(context));
  registry.add(showPositionCommand(context));
}

} // namespace mitcad
