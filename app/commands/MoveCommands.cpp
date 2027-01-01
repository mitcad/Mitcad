// SPDX-License-Identifier: MIT
// Scale, Combine, Move/Copy and Align (reference/solid-features.md, "move", "align", "scale",
// "combine"; Appearance is MaterialCommands.cpp's, mitcad#1059). Move/Copy's
// free move has handles: arrows along X, Y and Z and rings about them, at
// the middle of what moves.
#include <algorithm>
#include <cmath>
#include <functional>
#include <utility>
#include <vector>

#include <QDebug>
#include <QHash>
#include <QJsonArray>
#include <QKeySequence>
#include <QStringList>

#include <gp_Ax1.hxx>
#include <gp_Trsf.hxx>

#include "../framework/Appearances.hpp"
#include "../framework/Diagnostics.hpp"
#include "CommandFactories.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"
#include "FramePicks.hpp"
#include "MeshToolsSupport.hpp"
#include "MoveDragMotion.hpp"
#include "MoveFaceText.hpp"
#include "MoveTarget.hpp"
#include "OriginPoint.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737). Combine's Targets
// (mitcad#3176); its Sheet Walls are an Extrude cut's (ExtrudeCommands.cpp).
[[maybe_unused]] static const char* const kMoveCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "One Body"),
    QT_TRANSLATE_NOOP("Choice", "Components"),
    QT_TRANSLATE_NOOP("Choice", "Bodies"), // mitcad#3230
    // Move/Copy's frame to frame motion (mitcad#3223).
    QT_TRANSLATE_NOOP("Choice", "Coordinate System to Coordinate System"),
    // Free Move's Pivot (mitcad#4926).
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Component Origin"),
    QT_TRANSLATE_NOOP("Choice", "Point"),
};

namespace mitcad::cmd {
namespace {

std::function<bool(const CommandState&)> choiceIs(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return state.choice(id) == value; };
}

const Choices kMoveTypes = {{QStringLiteral("free"), QStringLiteral("Free Move")},
                            {QStringLiteral("translate"), QStringLiteral("Translate")},
                            {QStringLiteral("rotate"), QStringLiteral("Rotate")},
                            {QStringLiteral("point_to_point"), QStringLiteral("Point to Point")},
                            {QStringLiteral("point_to_position"), QStringLiteral("Point to Position")},
                            {QStringLiteral("frame_to_frame"), QStringLiteral("Coordinate System to Coordinate System")}};

// Coordinate System to Coordinate System (mitcad#3223): the model's
// `frame_to_frame`, from a start frame onto a target frame.
const QString kFrameToFrame = QStringLiteral("frame_to_frame");

// A frame picked whole: a coordinate system, a joint origin, a
// construction or origin plane (a plane datum, which has its axes); any
// other pick of a frame input is the point its origin is at.
bool isWholeFrame(const SelectionItem& item) { return item.kind == SelectKind::Plane; }

// What gives a frame axis's direction, as Coordinate System's axes take:
// an axis, a straight or circular edge, a sketch line, circle or arc, a
// cylinder, cone or torus face, a plane or a planar face, a curve
// feature's straight curve or a point (mitcad#5478, isFrameDirection).
bool givesFrameDirection(const SelectionItem& item) { return isFrameDirection(item); }

// Point to Point's Along (mitcad#2339): the whole motion, or only its
// distance along one axis of the move's component; icon buttons, their
// labels the tooltips.
const Choices kMoveAlong = {{QStringLiteral("all"), QStringLiteral("All: the whole way to the Target Point")},
                            {QStringLiteral("x"), QStringLiteral("X: along X only")},
                            {QStringLiteral("y"), QStringLiteral("Y: along Y only")},
                            {QStringLiteral("z"), QStringLiteral("Z: along Z only")}};
// The labels above explain the icons; the names they go by in a drop-down list
// (InputDef::choiceListNames, mitcad#7660).
const QHash<QString, QString> kMoveAlongNames = {
    {QStringLiteral("all"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "All"))},
    {QStringLiteral("x"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "X"))},
    {QStringLiteral("y"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Y"))},
    {QStringLiteral("z"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Z"))}};
const QHash<QString, QString> kMoveAlongIcons = {{QStringLiteral("all"), QStringLiteral("move-along-all")},
                                                 {QStringLiteral("x"), QStringLiteral("move-along-x")},
                                                 {QStringLiteral("y"), QStringLiteral("move-along-y")},
                                                 {QStringLiteral("z"), QStringLiteral("move-along-z")}};

// The points of a move: vertices, construction and sketch points, and the
// centres of circles and arcs, given by their edges (the model takes a
// circular edge as its centre).
constexpr SelectFilter kMovePointKinds = kPointKinds | SelectKind::Edge;
bool isMovePoint(const SelectionItem& item) { return item.kind != SelectKind::Edge || isCircular(item); }

// Move/Copy's points (mitcad#5474, GitHub mitcad/Mitcad#1752): Origin
// Point, Target Point, Point to Position's Point and Pivot Point also take
// a straight edge, its middle, and a planar face, its middle on its plane
// (the model's resolve_move_point; a joint origin's Edge midpoint and Face
// center). Move Face's motion keeps kMovePointKinds.
constexpr SelectFilter kMoveCopyPointKinds = kMovePointKinds | SelectKind::Face;
bool isMoveCopyPoint(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Edge:
    return isCircular(item) || isLine(item);
  case SelectKind::Face:
    return isPlanar(item);
  default:
    return true;
  }
}

// Point to Point's Origin (mitcad#5474): from the Origin Point, or from
// the middle of what moves (the model's `origin`: `middle`, the box
// around the moved bodies, or around the moved components and every
// component a rigid group moves with them); Origin Point is hidden then.
// Move/Copy's and Pose Component's; Move Face's points stay points.
const QString kMoveOrigin = QStringLiteral("origin");
const QString kOriginPoint = QStringLiteral("point");
const QString kOriginMiddle = QStringLiteral("middle");
const Choices kMoveOrigins = {{kOriginPoint, QStringLiteral("Point")}, {kOriginMiddle, QStringLiteral("Middle")}};
bool fromMiddle(const CommandState& state) { return state.choice(kMoveOrigin) == kOriginMiddle; }

// What moves: bodies, or occurrences of components (picked in the browser,
// or through a body they place); Move Face's faces (it has no Move Object).
QString movedKey(const CommandState& state) {
  const QString key = state.choice(QStringLiteral("move_type"));
  return key.isEmpty() ? QStringLiteral("faces") : key;
}

// Free Move's Pivot (mitcad#4926, GitHub mitcad/Mitcad#1673): what its
// angles turn about and its distances move from. Middle: the middle of
// what moves, as before; Component Origin: the origin of the first picked
// component where its occurrence places it, or of the component the
// picked bodies are in; Point: a picked point (Pivot Point), which the
// feature keeps and the model resolves, so that the move follows it.
// Move Face has no Pivot: its free move turns about the middle.
const QString kPivotKind = QStringLiteral("pivot_kind");
const QString kPivotMiddle = QStringLiteral("middle");
const QString kPivotOrigin = QStringLiteral("component_origin");
const QString kPivotPoint = QStringLiteral("point");
const QString kPivotPick = QStringLiteral("pivot_point");
const Choices kPivotKinds = {{kPivotMiddle, QStringLiteral("Middle")},
                             {kPivotOrigin, QStringLiteral("Component Origin")},
                             {kPivotPoint, QStringLiteral("Point")}};

// Pivot Point as the model resolved it for the shown preview (its report's
// `motion`, `free_pivot`), with the pick it is of: the handles sit there.
const QString kPivotResolved = QStringLiteral("pivot_resolved");

// The Pivot chosen; Middle where the panel has none (Move Face).
QString pivotKindOf(const CommandState& state) {
  const QString kind = state.choice(kPivotKind);
  return kind.isEmpty() ? kPivotMiddle : kind;
}

std::optional<gp_Pnt> componentOriginOf(const CommandState& state, const CommandContext& context);
std::optional<gp_Pnt> pivotPointOf(const CommandState& state, const CommandContext& context);
std::optional<gp_Pnt> movedMiddleOf(const CommandState& state, const CommandContext& context);

// What the free move turns about, in the design: by its Pivot
// (mitcad#4926); for Middle the pivot kept from an edit, else the middle
// of what moves (movedMiddleOf).
std::optional<gp_Pnt> pivotOf(const CommandState& state, const CommandContext& context) {
  const QString kind = pivotKindOf(state);
  if (kind == kPivotOrigin) {
    return componentOriginOf(state, context);
  }
  if (kind == kPivotPoint) {
    return pivotPointOf(state, context);
  }
  const QStringList parts = state.text(QStringLiteral("pivot")).split(QLatin1Char(','));
  if (parts.size() == 3) {
    return gp_Pnt(parts[0].toDouble(), parts[1].toDouble(), parts[2].toDouble());
  }
  return movedMiddleOf(state, context);
}

gp_Trsf moveFrame(const CommandState& state, const CommandContext& context);
QString moveFrameOccurrence(const CommandState& state, const CommandContext& context);
SelectionItem pickedItemOf(const QJsonObject& transform, const QString& key, const CommandState& state,
                           const CommandContext& context);

// A point of the design (a free move's pivot) in the coordinates of the
// component the move works in, which its matrix is in (mitcad#2302: a
// component picked inside a sub-assembly moves in its parent, whose
// occurrence is seldom at the origin); the same point in the root.
gp_Pnt inMoveFrame(const gp_Pnt& point, const CommandState& state, const CommandContext& context) {
  return point.Transformed(moveFrame(state, context).Inverted());
}

// An edited free move as it was loaded (mitcad#1583): the feature's
// matrix (`rows`) and the texts of the inputs that hold it (`texts`). While
// the texts are those, OK gives the model that matrix back as it was,
// not the one their rounded values make. A free move by values
// (`free_values`, mitcad#4583) keeps its `pivot` (in the coordinates of
// the move's component, as the definition has it) and its `axes` instead
// of `rows`: while the Pivot text is the loaded one, OK gives that pivot
// back as it was, and the axes always.
const QString kFreeLoaded = QStringLiteral("free_loaded");

// The model's free move by values (mitcad#4583): Free Move's distances
// and angles as typed, expressions and parameters kept.
const QString kFreeValues = QStringLiteral("free_values");

// Free Move's inputs and the fields of `free_values` that hold them.
struct FreeValueField {
  const char* input;
  const char* slot;
};
const FreeValueField kFreeValueFields[] = {{"tx", "x"},       {"ty", "y"},       {"tz", "z"},
                                           {"rx", "x_angle"}, {"ry", "y_angle"}, {"rz", "z_angle"}};

// A coordinate in full, for the hidden Pivot.
QString fullText(double value) { return QString::number(value, 'g', 17); }

// The texts of a free move's inputs, its hidden pivot's too.
QJsonObject freeTexts(const CommandState& state) {
  QJsonObject texts;
  for (const char* id : {"tx", "ty", "tz", "rx", "ry", "rz", "pivot"}) {
    texts.insert(QLatin1String(id), state.text(QLatin1String(id)));
  }
  return texts;
}

// The panel's free move from the model's matrix, split about `pivot`
// (freeMoveOf, the pivot in the move's component's coordinates as the
// matrix is), and kept as loaded.
void setFreeMove(const QJsonArray& rows, const gp_Pnt& pivot, CommandState& state, const CommandContext& context) {
  const FreeMove move = freeMoveOf(rows, inMoveFrame(pivot, state, context));
  // The pivot in full: the handles sit at it moved by the distances.
  state.setText(QStringLiteral("pivot"),
                QStringLiteral("%1,%2,%3").arg(fullText(pivot.X()), fullText(pivot.Y()), fullText(pivot.Z())));
  const auto deg = [](double radians) { return degrees(radians) + QStringLiteral(" deg"); };
  state.setText(QStringLiteral("tx"), lengthText(move.moved.X(), context));
  state.setText(QStringLiteral("ty"), lengthText(move.moved.Y(), context));
  state.setText(QStringLiteral("tz"), lengthText(move.moved.Z(), context));
  state.setText(QStringLiteral("rx"), deg(move.rx));
  state.setText(QStringLiteral("ry"), deg(move.ry));
  state.setText(QStringLiteral("rz"), deg(move.rz));
  state.setObject(kFreeLoaded, {{QStringLiteral("rows"), rows}, {QStringLiteral("texts"), freeTexts(state)}});
}

// A free move by values' pivot (mitcad#4583), in the coordinates of the
// move's component as the definition keeps it, as the panel's hidden
// Pivot: where it is in the design (returned too).
gp_Pnt setFreeValuesPivot(const QJsonArray& pivot, CommandState& state, const CommandContext& context) {
  const gp_Pnt local(pivot.at(0).toDouble(), pivot.at(1).toDouble(), pivot.at(2).toDouble());
  const gp_Pnt design = local.Transformed(moveFrame(state, context));
  state.setText(QStringLiteral("pivot"),
                QStringLiteral("%1,%2,%3").arg(fullText(design.X()), fullText(design.Y()), fullText(design.Z())));
  return design;
}

// The panel's free move from the model's free move by values
// (mitcad#4583): each distance and angle as the feature has it (a
// parameter's name, an expression; loadValue), about the feature's own
// pivot, and kept as loaded.
void setFreeValues(const QJsonObject& transform, CommandState& state, const QJsonObject& feature,
                   const CommandContext& context) {
  QJsonArray pivot = transform.value(QStringLiteral("pivot")).toArray();
  if (pivot.size() != 3) {
    pivot = QJsonArray{0.0, 0.0, 0.0};
  }
  // The Pivot it was made with (mitcad#4926): Middle keeps its pivot in
  // the hidden Pivot as before; Component Origin and Point find theirs
  // again (pivotOf), Point from its picked point.
  const QString kind = str(transform, "pivot_kind");
  if (!kind.isEmpty()) {
    state.setChoice(kPivotKind, kind);
  }
  if (kind == kPivotPoint && transform.contains(kPivotPick)) {
    state.setItems(kPivotPick, {pickedItemOf(transform, kPivotPick, state, context)});
  }
  if (kind.isEmpty() || kind == kPivotMiddle) {
    setFreeValuesPivot(pivot, state, context);
  } else {
    state.setText(QStringLiteral("pivot"), QString());
  }
  for (const FreeValueField& field : kFreeValueFields) {
    loadValue(state, QLatin1String(field.input), transform.value(QLatin1String(field.slot)), feature, context);
  }
  QJsonObject loaded{{QStringLiteral("pivot"), pivot},
                     {QStringLiteral("texts"), freeTexts(state)},
                     {kPivotKind, kind.isEmpty() ? kPivotMiddle : kind}};
  if (transform.contains(QStringLiteral("axes"))) {
    loaded.insert(QStringLiteral("axes"), transform.value(QStringLiteral("axes")));
  }
  state.setObject(kFreeLoaded, loaded);
}

// An edited free move split again once the timeline is rolled back to the
// feature (CommandDef::rolledBack, mitcad#1583): `load` ran on the model
// after the feature, where what moves is already moved, so the pivot it
// took was the moved middle and the handles, at the pivot moved by the
// distances, counted the move twice. Now the pivot is the middle of what
// moves as the feature finds it, where the handles start; the matrix, and
// so the preview and the result, stay the same. A free move by values
// (mitcad#4583) keeps its own pivot and its distances and angles as
// written: only where its pivot is in the design is found again, with
// the placement of the move's component at the feature.
void splitFreeMoveRolledBack(CommandState& state, const CommandContext& context) {
  if (state.choice(QStringLiteral("type")) != QStringLiteral("free")) {
    return;
  }
  QJsonObject loaded = state.object(kFreeLoaded);
  if (loaded.contains(QStringLiteral("pivot"))) {
    // Component Origin and Point are found again where the feature is
    // (pivotOf, mitcad#4926): nothing to split.
    if (loaded.value(kPivotKind).toString(kPivotMiddle) != kPivotMiddle) {
      return;
    }
    QJsonObject texts = loaded.value(QStringLiteral("texts")).toObject();
    const bool pivotAsLoaded = texts.value(QStringLiteral("pivot")).toString() == state.text(QStringLiteral("pivot"));
    if (pivotAsLoaded) {
      const gp_Pnt placed = setFreeValuesPivot(loaded.value(QStringLiteral("pivot")).toArray(), state, context);
      texts.insert(QStringLiteral("pivot"), state.text(QStringLiteral("pivot")));
      loaded.insert(QStringLiteral("texts"), texts);
      state.setObject(kFreeLoaded, loaded);
      qDebug().noquote() << QStringLiteral("Free move pivot as the feature keeps it, where the feature finds it: %1,%2,%3")
                                .arg(placed.X(), 0, 'f', 6)
                                .arg(placed.Y(), 0, 'f', 6)
                                .arg(placed.Z(), 0, 'f', 6);
    }
    return;
  }
  const QJsonArray rows = loaded.value(QStringLiteral("rows")).toArray();
  if (rows.size() != 3) {
    return;
  }
  const auto pivot = movedMiddleOf(state, context);
  if (!pivot) {
    return;
  }
  setFreeMove(rows, *pivot, state, context);
  qDebug().noquote() << QStringLiteral("Free move pivot where the feature finds what moves: %1,%2,%3")
                            .arg(pivot->X(), 0, 'f', 6)
                            .arg(pivot->Y(), 0, 'f', 6)
                            .arg(pivot->Z(), 0, 'f', 6);
}

// The occurrence path ("O1/O4") of an occurrence given by its uid or path.
QString occurrencePath(const QString& occurrence, const CommandContext& context) {
  if (occurrence.contains(QLatin1Char('/'))) {
    return occurrence;
  }
  std::function<QString(const QJsonArray&, const QString&)> find = [&](const QJsonArray& tree, const QString& prefix) {
    for (const QJsonValue& value : tree) {
      const QJsonObject node = value.toObject();
      const QString uid = node.value(QStringLiteral("uid")).toString();
      const QString path = prefix.isEmpty() ? uid : prefix + QLatin1Char('/') + uid;
      if (uid == occurrence) {
        return path;
      }
      const QString found = find(node.value(QStringLiteral("children")).toArray(), path);
      if (!found.isEmpty()) {
        return found;
      }
    }
    return QString();
  };
  try {
    const QString path = find(context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                  .value(QStringLiteral("occurrences"))
                                  .toArray(),
                              QString());
    return path.isEmpty() ? occurrence : path;
  } catch (const std::exception&) {
    return occurrence;
  }
}

// The component the occurrence path ("O1/O4") places; empty when the path
// leads nowhere.
QString placedComponent(const QString& path, const CommandContext& context) {
  std::function<QString(const QJsonArray&, const QString&)> find = [&](const QJsonArray& tree, const QString& prefix) {
    for (const QJsonValue& value : tree) {
      const QJsonObject node = value.toObject();
      const QString uid = node.value(QStringLiteral("uid")).toString();
      const QString here = prefix.isEmpty() ? uid : prefix + QLatin1Char('/') + uid;
      if (here == path) {
        return node.value(QStringLiteral("component")).toString();
      }
      if (path.startsWith(here + QLatin1Char('/'))) {
        return find(node.value(QStringLiteral("children")).toArray(), here);
      }
    }
    return QString();
  };
  try {
    return find(context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                    .value(QStringLiteral("occurrences"))
                    .toArray(),
                QString());
  } catch (const std::exception&) {
    return QString();
  }
}

// Whether the occurrence at the path ("O1/O4") is grounded.
bool groundedAt(const QString& path, const CommandContext& context) {
  std::function<bool(const QJsonArray&, const QString&)> find = [&](const QJsonArray& tree, const QString& prefix) {
    for (const QJsonValue& value : tree) {
      const QJsonObject node = value.toObject();
      const QString uid = node.value(QStringLiteral("uid")).toString();
      const QString here = prefix.isEmpty() ? uid : prefix + QLatin1Char('/') + uid;
      if (here == path) {
        return node.value(QStringLiteral("grounded")).toBool();
      }
      if (path.startsWith(here + QLatin1Char('/'))) {
        return find(node.value(QStringLiteral("children")).toArray(), here);
      }
    }
    return false;
  };
  try {
    return find(context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                    .value(QStringLiteral("occurrences"))
                    .toArray(),
                QString());
  } catch (const std::exception&) {
    return false;
  }
}

// The component a move works in, kept in its hidden input "component"
// (mitcad#699): the active one for a new move, the feature's own in an
// edit (loadTransform).
const QString kMoveComponent = QStringLiteral("component");

// The active component's uid (C0, the root's, when the model cannot say).
QString activeComponent(const CommandContext& context) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
        .value(QStringLiteral("active"))
        .toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return QStringLiteral("C0");
  }
}

// Which occurrence of its component a move of bodies or faces is seen at,
// the definition's `context` (mitcad#6481), kept in a hidden input: for a
// new move the one its first body or face is picked at (mitcad#6494), before
// a pick the shown one when the component's first is hidden, so that the
// handles are drawn there and the model takes the move's points through it;
// an edit keeps what its feature says, none for one that says nothing (the
// first occurrence). A move of components has its picked parent instead
// (`parent_occurrence`).
const QString kMoveContext = QStringLiteral("context");

// The component a new move of bodies or faces started in, in the state; an
// edit has none (CommandDef::init does not run).
const QString kNewMove = QStringLiteral("new_move");

QJsonArray occurrenceTree(const CommandContext& context);
bool movesComponents(const CommandState& state);

// A new move is seen at the occurrence its first body or face is picked at
// (mitcad#6494, pickedContextOf); an edit stays where its feature says.
void seeNewMoveAtPicks(CommandState& state, const CommandContext& context) {
  const QString component = str(state.object(kNewMove), "component");
  if (component.isEmpty()) {
    return;
  }
  QStringList paths;
  const QString key = movesComponents(state) ? QStringLiteral("bodies") : movedKey(state);
  for (const SelectionItem& item : std::as_const(state).items(key)) {
    paths << item.occurrence;
  }
  state.setText(kMoveContext, pickedContextOf(paths, component, occurrenceTree(context)));
}

void initMoveComponent(CommandState& state, const CommandContext& context) {
  const QString component = activeComponent(context);
  state.setText(kMoveComponent, component);
  state.setObject(kNewMove, {{QStringLiteral("component"), component}});
  seeNewMoveAtPicks(state, context);
}

// The definition's `context`, as the move started with it or was loaded.
void addMoveContext(QJsonObject& def, const CommandState& state) {
  const QString context = state.text(kMoveContext);
  if (!context.isEmpty()) {
    def.insert(QStringLiteral("context"), context);
  }
}

// The active component when a new Move/Copy starts, kept in its hidden
// input "home_component". The picked occurrence may move in its own parent
// (retargetMove). Empty in an edit, which stays in its feature's component.
const QString kMoveHome = QStringLiteral("home_component");

// The component picks are resolved against: the one the move started in,
// else (an edit, Move Face) the one it works in.
QString moveHome(const CommandState& state) {
  const QString home = state.text(kMoveHome);
  return home.isEmpty() ? state.text(kMoveComponent) : home;
}

// The occurrence tree of the `components` query; empty when the model
// cannot say.
QJsonArray occurrenceTree(const CommandContext& context) {
  if (const CommandContext::HandleFacts* facts = context.handleFacts(); facts != nullptr && facts->occurrences) {
    return *facts->occurrences; // read for another handle (mitcad#8055)
  }
  try {
    const QJsonArray tree = context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                .value(QStringLiteral("occurrences"))
                                .toArray();
    if (CommandContext::HandleFacts* facts = context.handleFacts()) {
      facts->occurrences = tree;
    }
    return tree;
  } catch (const std::exception&) {
    return QJsonArray();
  }
}

// Whether the design places a component, with geometry in it or not: what
// Components can move (mitcad#7371).
bool hasOccurrences(const CommandContext& context) { return !occurrenceTree(context).isEmpty(); }

// The occurrence paths of Components' picks.
QStringList componentPaths(const CommandState& state) {
  QStringList paths;
  for (const SelectionItem& item : state.items(QStringLiteral("components"))) {
    paths << item.occurrence;
  }
  return paths;
}

bool movesComponents(const CommandState& state) {
  return state.choice(QStringLiteral("move_type")) == QStringLiteral("components");
}

// Resolve the parent of the picked occurrences after Objects or Move Object
// changes (mitcad#2302, mitcad#2724). Bodies work in the active component.
// An edit (no "home_component") stays in its feature's component.
void retargetMove(CommandState& state, const CommandContext& context) {
  const QString home = state.text(kMoveHome);
  if (home.isEmpty()) {
    return;
  }
  MoveTarget target;
  target.component = home;
  const QStringList paths = componentPaths(state);
  if (movesComponents(state) && !paths.isEmpty()) {
    target = moveTargetOf(paths, home, occurrenceTree(context));
  }
  if (target.component == state.text(kMoveComponent)) {
    return;
  }
  state.setText(kMoveComponent, target.component);
  if (target.component == home) {
    qInfo().noquote() << QStringLiteral("Move/Copy: moving in %1, the active component").arg(home);
    return;
  }
  const QString frame = target.parentPath.isEmpty() ? QString() : QStringLiteral(" (at %1)").arg(target.parentPath);
  qInfo().noquote() << QStringLiteral("Move/Copy: moving in %1%2, the parent of %3 (active component %4)")
                           .arg(target.component, frame, paths.first(), home);
}

// add_feature's `component` when a Move/Copy moves occurrences in another
// component, with the current component staying active.
void moveAddOptions(QJsonObject& command, const CommandState& state) {
  const QString home = state.text(kMoveHome);
  const QString component = state.text(kMoveComponent);
  if (!home.isEmpty() && !component.isEmpty() && component != home) {
    command.insert(QStringLiteral("component"), component);
  }
}

// --- A body of another component moves as its occurrence (mitcad#1196)

// The occurrence that moves for a body or face of another component than
// the active one (a BUILD part, any occurrence's body): on the item's
// occurrence path ("O1/O4"), the occurrence placed in the active component
// (a BUILD part's own in its host); the item's own occurrence when the
// path does not pass through the active component (a part in another
// branch of the assembly, which then moves in its own parent,
// mitcad#3196); empty for the active component's own geometry, which moves
// as bodies.
QString movedOccurrence(const QString& path, const QString& active, const CommandContext& context) {
  if (path.isEmpty()) {
    return QString();
  }
  const QString own = active.isEmpty() ? QStringLiteral("C0") : active;
  const QStringList steps = path.split(QLatin1Char('/'));
  for (qsizetype i = steps.size(); i >= 0; --i) {
    const QString component =
        i == 0 ? QStringLiteral("C0") : placedComponent(steps.mid(0, i).join(QLatin1Char('/')), context);
    if (component == own) {
      return i == steps.size() ? QString() : steps.mid(0, i + 1).join(QLatin1Char('/'));
    }
  }
  return path;
}

SelectionItem occurrenceItem(const QString& path) {
  SelectionItem item{SelectKind::Component, QString(), QString(), QString()};
  item.occurrence = path;
  return item;
}

void addOccurrence(Selection& components, const QString& path) {
  if (std::none_of(components.begin(), components.end(),
                   [&path](const SelectionItem& item) { return item.occurrence == path; })) {
    components.append(occurrenceItem(path));
  }
}

// --- Create Copy copies bodies of the move's own component (mitcad#3424)

// The component a body picked at the occurrence path ("O1/O4") belongs to:
// the one its last occurrence places, the root for an empty path; empty
// when the path leads nowhere.
QString bodyComponent(const SelectionItem& item, const CommandContext& context) {
  return item.occurrence.isEmpty() ? QStringLiteral("C0") : placedComponent(item.occurrence, context);
}

// The component the picks are resolved against: the move's home, the
// active component while the command starts (a selection made before it).
QString pickHome(const CommandState& state, const CommandContext& context) {
  const QString home = moveHome(state);
  return home.isEmpty() ? activeComponent(context) : home;
}

// Whether the component can be made active (Activate Component): not one
// linked from another file, nor one inside a design linked with its
// components, which change only in their own file.
bool activatable(const QString& component, const CommandContext& context) {
  try {
    const QJsonArray components =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
            .value(QStringLiteral("components"))
            .toArray();
    for (const QJsonValue& value : components) {
      const QJsonObject entry = value.toObject();
      if (entry.value(QStringLiteral("uid")).toString() == component) {
        return entry.value(QStringLiteral("link")).toString().isEmpty() &&
               entry.value(QStringLiteral("linked_in")).toString().isEmpty();
      }
    }
  } catch (const std::exception&) {
  }
  return true;
}

// Whether Bodies refuses a body while Create Copy is checked: a copy is
// made in the move's own component, so a body of another component is
// refused, in words (bodyCopyRefusal), instead of turning the copy into a
// move of that component (before, Move Object went back to Components and
// Create Copy disappeared with the pick). Not when the body is the move's
// own, Create Copy is off, or the model cannot say whose it is. The
// hover asks it, so it asks the model only what it needs.
bool copyRefuses(const SelectionItem& item, const CommandState& state, const CommandContext& context) {
  if (item.kind != SelectKind::Body || !state.checked(QStringLiteral("copy")) ||
      state.choice(QStringLiteral("move_type")) == QStringLiteral("components")) {
    return false;
  }
  const QString owner = bodyComponent(item, context);
  return !owner.isEmpty() && owner != pickHome(state, context);
}

// Why: the status bar's text for such a click, the preview's for such a
// body taken before Create Copy was checked; empty when it is taken.
QString bodyCopyRefusal(const SelectionItem& item, const CommandState& state, const CommandContext& context) {
  if (!copyRefuses(item, state, context)) {
    return QString();
  }
  const QString owner = bodyComponent(item, context);
  QString why = QObject::tr("Create Copy copies only bodies of the active component, and this body belongs to "
                            "another component.");
  if (activatable(owner, context)) {
    why += QLatin1Char(' ') + QObject::tr("To copy it, activate its component first (Activate Component).");
  } else {
    why += QLatin1Char(' ') + QObject::tr("Its component is linked from another file and changes only in that "
                                          "file.");
  }
  if (!movedOccurrence(item.occurrence, pickHome(state, context), context).isEmpty()) {
    why += QLatin1Char(' ') + QObject::tr("To move the whole component instead, turn Create Copy off.");
  }
  return why;
}

// A body of another component clicked while Move Object is Bodies: its
// occurrence goes to Components instead, and Move Object turns to
// Components (the panel then shows that input), so that the part moves
// instead of the model refusing a body of another component. Not beside
// bodies of the active component picked already: those move as bodies.
// Not while Create Copy is checked (mitcad#3424): a copy stays a copy of
// bodies, and Bodies refuses such a pick (bodyCopyRefusal).
void takeComponentOf(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  if (state.checked(QStringLiteral("copy"))) {
    return;
  }
  const QString occurrence = movedOccurrence(item.occurrence, moveHome(state), context);
  if (occurrence.isEmpty()) {
    return;
  }
  const Selection& bodies = state.items(QStringLiteral("bodies"));
  if (std::any_of(bodies.begin(), bodies.end(), [&item](const SelectionItem& body) {
        return body.owner != item.owner || body.occurrence != item.occurrence;
      })) {
    return;
  }
  Selection components = state.items(QStringLiteral("components"));
  addOccurrence(components, occurrence);
  state.setItems(QStringLiteral("bodies"), {});
  state.setItems(QStringLiteral("components"), components);
  state.setChoice(QStringLiteral("move_type"), QStringLiteral("components"));
  qInfo().noquote() << QStringLiteral("Move/Copy: %1 is of another component than the active one: moving %2 "
                                      "(Move Object: Components)")
                           .arg(item.logDescription(), occurrence);
  retargetMove(state, context);
}

// A mesh body's face (its triangles, as the view picks and the view's
// right click selects them) as the whole mesh body, with its occurrence
// (meshtools::meshBodyOf), so that Move/Copy takes it as the body's
// browser row gives it (mitcad#3543); every other item as it is, so that
// a face of a solid or surface body stays no object of Move/Copy.
SelectionItem meshFaceAsBody(const SelectionItem& item) {
  return item.kind == SelectKind::Face && item.geometry == QStringLiteral("mesh") ? meshtools::meshBodyOf(item)
                                                                                     : item;
}

// A pick of Components as the occurrence it stands for: a component (a
// browser row) as it is; a body as its own occurrence.
SelectionItem pickedOccurrenceOf(const SelectionItem& item) {
  SelectionItem occurrence{SelectKind::Component, QString(), QString(), QString()};
  occurrence.occurrence = item.occurrence;
  if (item.kind == SelectKind::Component) {
    occurrence.owner = item.owner;
  }
  return occurrence;
}

// A body clicked while Move Object is Components (mitcad#1891): the
// occurrence placed in the move's component on the body's path
// (movedOccurrence, as Bodies mode and a selection made before take it),
// so that a body of an imported assembly's part moves the import's
// occurrence. Use the body's own occurrence when none on the path is
// placed there, and a component row as it is picked. retargetMove decides
// the feature's component using the active component from command start.
SelectionItem movedOccurrenceOf(const SelectionItem& item, const CommandState& state, const CommandContext& context) {
  SelectionItem occurrence = pickedOccurrenceOf(item);
  if (item.kind == SelectKind::Component) {
    return occurrence;
  }
  const QString component = moveHome(state).isEmpty() ? activeComponent(context) : moveHome(state);
  const QString moved = movedOccurrence(item.occurrence, component, context);
  if (!moved.isEmpty() && moved != item.occurrence) {
    occurrence.occurrence = moved;
    qInfo().noquote() << QStringLiteral("Move/Copy: %1 is placed through %2: moving %2 (Move Object: Components)")
                             .arg(item.logDescription(), moved);
  }
  return occurrence;
}

// The selection made before the command (the view's click on a placed
// part, its context menu, a browser row): when every body or face in it
// is of another component than the active one, their occurrences go to
// Components with the components selected, and Move Object is
// Components. Any other item keeps the selection as it is.
void takeComponentsOf(const Selection& selection, CommandState& state, const CommandContext& context) {
  const QString active = activeComponent(context);
  QStringList occurrences;
  for (const SelectionItem& item : selection) {
    if (item.kind == SelectKind::Component) {
      continue; // in Components already
    }
    if (item.kind != SelectKind::Body && item.kind != SelectKind::Face) {
      return;
    }
    const QString occurrence = movedOccurrence(item.occurrence, active, context);
    if (occurrence.isEmpty()) {
      return; // the active component's own geometry: as bodies
    }
    if (!occurrences.contains(occurrence)) {
      occurrences << occurrence;
    }
  }
  if (occurrences.isEmpty()) {
    return;
  }
  Selection components = state.items(QStringLiteral("components"));
  for (const QString& occurrence : occurrences) {
    addOccurrence(components, occurrence);
  }
  state.setItems(QStringLiteral("bodies"), {});
  state.setItems(QStringLiteral("components"), components);
  state.setChoice(QStringLiteral("move_type"), QStringLiteral("components"));
  qInfo().noquote() << QStringLiteral("Move/Copy: the selection is of another component than the active one: "
                                      "moving %1 (Move Object: Components)")
                           .arg(occurrences.join(QStringLiteral(", ")));
}

// A move's point or axis picked in an occurrence of another component than
// the move's (a vertex of another part): `<key>_occurrence` beside it, the
// occurrence's path, so that the model takes it where that occurrence
// places it (reference/solid-features.md, "Points and axes picked in other components",
// mitcad#699). Geometry of
// the move's own component goes as before. A root-level pick (an empty
// path) of a move that works in a deeper component (one picked inside a
// sub-assembly moves in its parent, mitcad#2302) goes with the root path
// "" (mitcad#2307): without it the model would read the root's point in
// the move's own component's coordinates. Geometry of the move's own
// component picked through another copy than the one the move is drawn
// at (Bodies or Move Face in a component placed more than once) keeps
// that copy's path (mitcad#3409), so that a vertex picked on the second
// copy meets a target of another component there; a move of components
// keeps its own geometry without a path, its frame being the moved
// occurrences' parent.
void addPickedOccurrence(QJsonObject& transform, const QString& key, const SelectionItem& item,
                         const CommandState& state, const CommandContext& context) {
  const QJsonArray tree = occurrenceTree(context);
  const QString frame = movesComponents(state) ? QString() : moveFrameOccurrence(state, context);
  const std::optional<QString> path = pickedOccurrenceToWrite(item.occurrence, state.text(kMoveComponent), frame, tree);
  if (path) {
    transform.insert(key + QStringLiteral("_occurrence"), *path);
  }
}

// A definition's point or axis, in the occurrence it was picked in. One
// without a path is geometry of the move's own component: it takes that
// component's occurrence the move is drawn at (moveFrame; none in the
// root), so that an empty path always means the root (mitcad#2307) and OK
// writes it back without a path.
SelectionItem pickedItemOf(const QJsonObject& transform, const QString& key, const CommandState& state,
                           const CommandContext& context) {
  SelectionItem item = itemOf(transform.value(key), context);
  const QJsonValue occurrence = transform.value(key + QStringLiteral("_occurrence"));
  if (occurrence.isString()) {
    item.occurrence = occurrence.toString();
  } else {
    item.occurrence = moveFrameOccurrence(state, context);
  }
  return item;
}

// The origin of the component an occurrence places, in the design; none
// for a path that leads nowhere.
std::optional<gp_Pnt> placedOriginOf(const QJsonArray& tree, const QString& path) {
  const QJsonArray world = occurrenceNodeAt(tree, path).value(QStringLiteral("world")).toArray();
  if (world.isEmpty()) {
    return std::nullopt;
  }
  return gp_Pnt(0, 0, 0).Transformed(trsfOf(world));
}

// The middle of what moves, in the design: of its bounds, or, for
// components none of which has any geometry (a new component placed before
// its first sketch, mitcad#7371, GitHub mitcad/Mitcad#2039), the origin of
// the first picked one where its occurrence places it, as Component Origin.
// None while nothing is picked, or when a picked occurrence is gone.
std::optional<gp_Pnt> movedMiddleOf(const CommandState& state, const CommandContext& context) {
  const Selection moved = state.items(movedKey(state));
  // The same for every handle and at each step of a handle's drag
  // (CommandContext::handleFacts, mitcad#8055): a component's box is of all
  // its bodies, found among all those shown.
  QString items;
  for (const SelectionItem& item : moved) {
    items += QStringLiteral("%1|%2|%3|%4\n").arg(static_cast<int>(item.kind)).arg(item.owner, item.name, item.occurrence);
  }
  if (const CommandContext::HandleFacts* facts = context.handleFacts()) {
    if (const auto known = facts->middles.constFind(items); known != facts->middles.constEnd()) {
      return *known;
    }
  }
  const auto found = [&]() -> std::optional<gp_Pnt> {
    ScopedTiming timing("moved middle"); // counted by ui-move-drag-test.sh
    if (const auto middle = centerOf(moved, context)) {
      return middle;
    }
    if (!movesComponents(state)) {
      return std::nullopt;
    }
    const QJsonArray tree = occurrenceTree(context);
    std::optional<gp_Pnt> first;
    for (const QString& path : componentPaths(state)) {
      const std::optional<gp_Pnt> origin = placedOriginOf(tree, path);
      if (!origin) {
        return std::nullopt;
      }
      if (!first) {
        first = origin;
      }
    }
    return first;
  };
  const std::optional<gp_Pnt> middle = found();
  if (CommandContext::HandleFacts* facts = context.handleFacts()) {
    facts->middles.insert(items, middle);
  }
  return middle;
}

// Component Origin's pivot in the design (mitcad#4926): the origin of the
// first picked component where its occurrence places it; for bodies the
// origin of the component they are in, the one the move works in (a body
// has no origin of its own). None while nothing is picked.
std::optional<gp_Pnt> componentOriginOf(const CommandState& state, const CommandContext& context) {
  const Selection& moved = state.items(movedKey(state));
  if (moved.isEmpty()) {
    return std::nullopt;
  }
  if (movesComponents(state)) {
    return placedOriginOf(occurrenceTree(context), moved.first().occurrence);
  }
  return gp_Pnt(0, 0, 0).Transformed(moveFrame(state, context));
}

// Pivot Point's pivot in the design (mitcad#4926): where the model
// resolved the picked point for the shown preview (kPivotResolved, of the
// same pick), else the pick's own place (a vertex, a construction or
// sketch point, a whole circle's center). None while nothing is picked.
std::optional<gp_Pnt> pivotPointOf(const CommandState& state, const CommandContext& context) {
  const Selection& picked = state.items(kPivotPick);
  if (picked.isEmpty()) {
    return std::nullopt;
  }
  const SelectionItem& item = picked.first();
  const QJsonObject kept = state.object(kPivotResolved);
  const QJsonArray at = kept.value(QStringLiteral("pivot")).toArray();
  if (at.size() == 3 && kept.value(QStringLiteral("point")) == item.reference() &&
      kept.value(QStringLiteral("occurrence")).toString() == item.occurrence) {
    return gp_Pnt(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble())
        .Transformed(moveFrame(state, context));
  }
  return centerOf(picked, context);
}

// A preview's report came (Move/Copy's previewReported): Pivot Point as
// the model resolved it kept with its pick (mitcad#4926), and true when
// it is new, so that the handles move there; the preview's motion stays
// the same (Point's definition has no pivot of numbers).
bool keepFreePivot(const QJsonObject& report, CommandState& state) {
  const Selection& picked = state.items(kPivotPick);
  const QJsonObject basis = report.value(QStringLiteral("motion")).toObject();
  if (state.choice(QStringLiteral("type")) != QStringLiteral("free") || pivotKindOf(state) != kPivotPoint ||
      picked.isEmpty() || basis.value(QStringLiteral("type")).toString() != QStringLiteral("free_pivot")) {
    return false;
  }
  const QJsonObject kept{{QStringLiteral("point"), picked.first().reference()},
                         {QStringLiteral("occurrence"), picked.first().occurrence},
                         {QStringLiteral("pivot"), basis.value(QStringLiteral("pivot"))}};
  if (kept == state.object(kPivotResolved)) {
    return false;
  }
  state.setObject(kPivotResolved, kept);
  return true;
}

// The names of the occurrences by their paths ("O1/O4" → "Screw:1").
QHash<QString, QString> occurrenceNames(const CommandContext& context) {
  QHash<QString, QString> names;
  std::function<void(const QJsonArray&, const QString&)> walk = [&](const QJsonArray& tree, const QString& prefix) {
    for (const QJsonValue& value : tree) {
      const QJsonObject node = value.toObject();
      const QString uid = node.value(QStringLiteral("uid")).toString();
      const QString path = prefix.isEmpty() ? uid : prefix + QLatin1Char('/') + uid;
      names.insert(path, node.value(QStringLiteral("name")).toString(path));
      walk(node.value(QStringLiteral("children")).toArray(), path);
    }
  };
  try {
    walk(context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
             .value(QStringLiteral("occurrences"))
             .toArray(),
         QString());
  } catch (const std::exception&) {
  }
  return names;
}

// A Combine cut across the components of an assembly (mitcad#3176): its
// Targets are One Body (the Target Body, as before) or Components (the
// Affected components list of an Extrude cut, the model's `cut_scope`),
// offered where the active component has components placed in it; and the
// walls a cut leaves in sheet metal (the model's `sheet_walls`, as an
// Extrude cut's, mitcad#3088), offered where the design has sheet metal.
// Bodies (mitcad#3230): the Target Bodies, picked one by one in any
// occurrence, cut by the one cutter (an explicit scope that names its
// bodies), offered also where the component has more bodies than a target
// and a tool.
const Choices kCombineTargets = {{QStringLiteral("body"), QStringLiteral("One Body")},
                                 {QStringLiteral("bodies"), QStringLiteral("Bodies")},
                                 {QStringLiteral("components"), QStringLiteral("Components")}};
const QString kCombineWallsBends = QStringLiteral("bends");
const Choices kCombineSheetWalls = {{QStringLiteral("square"), QStringLiteral("Square to Sheet")},
                                    {QStringLiteral("cutter"), QStringLiteral("Cutter's Walls")},
                                    {kCombineWallsBends, QStringLiteral("Square in Bends Only")}};

bool combineCuts(const CommandState& state) {
  return state.choice(QStringLiteral("operation")) == QStringLiteral("cut");
}

// Whether the cut takes its targets across the components of the assembly.
bool combineScoped(const CommandState& state) {
  return combineCuts(state) && state.checked(QStringLiteral("combine_assembly")) &&
         state.choice(QStringLiteral("targets")) == QStringLiteral("components") &&
         !state.object(QStringLiteral("cut_scope")).isEmpty();
}

// Whether a cut offers the Targets row: in an assembly, or where the
// component has more bodies than one target and one tool (mitcad#3230).
bool combineTargetsOffered(const CommandState& state) {
  return combineCuts(state) &&
         (state.checked(QStringLiteral("combine_assembly")) || state.checked(QStringLiteral("combine_many_bodies")));
}

// Whether the cut takes the Target Bodies picked one by one (mitcad#3230).
bool combinePicksBodies(const CommandState& state) {
  return combineTargetsOffered(state) && state.choice(QStringLiteral("targets")) == QStringLiteral("bodies");
}

// Where the combine sees its tools: the target's occurrence, or a cut's
// across components the occurrence of its own component; the first Target
// Body's where it picks them.
QString combineHere(const CommandState& state) {
  if (combineScoped(state)) {
    return state.object(QStringLiteral("cut_scope"))
        .value(QStringLiteral("context"))
        .toObject()
        .value(QStringLiteral("occurrence"))
        .toString();
  }
  const Selection& targets =
      state.items(combinePicksBodies(state) ? QStringLiteral("target_bodies") : QStringLiteral("target"));
  return targets.isEmpty() ? QString() : targets.first().occurrence;
}

// Whether the active component has components placed in it, and whether
// the design has sheet metal bodies, for the rows these choices are on.
void combineContext(CommandState& state, const CommandContext& model) {
  try {
    const QJsonObject components = model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    const QJsonValue active = components.value(QStringLiteral("active"));
    state.setChecked(QStringLiteral("combine_assembly"),
                     assemblyComponents(components).contains(active.isString() ? active : QJsonValue(QStringLiteral("C0"))));
  } catch (const std::exception&) {
    state.setChecked(QStringLiteral("combine_assembly"), false);
  }
  try {
    state.setChecked(QStringLiteral("design_has_sheets"), !model.queryArray(QStringLiteral("sheet_bodies")).isEmpty());
  } catch (const std::exception&) {
    state.setChecked(QStringLiteral("design_has_sheets"), false);
  }
  // More bodies than one target and one tool: Target Bodies (mitcad#3230).
  try {
    state.setChecked(QStringLiteral("combine_many_bodies"), model.queryArray(QStringLiteral("bodies")).size() > 2);
  } catch (const std::exception&) {
    state.setChecked(QStringLiteral("combine_many_bodies"), false);
  }
}

// Combine's Target Bodies by name (mitcad#3230), each picked in another
// occurrence than the root with its occurrence: "Body1 (Bracket:1), Body1
// (Bracket:2), Body3", so that two occurrences of one component tell
// apart.
QString combineTargetsText(const Selection& targets, const CommandState&, const CommandContext& context) {
  if (targets.isEmpty()) {
    return QString();
  }
  const QHash<QString, QString> occurrences = occurrenceNames(context);
  QStringList names;
  for (const SelectionItem& target : targets) {
    // A body an earlier change removed (the model no longer lists it, and
    // bodyName gives back its id) is said in words, its occurrence still
    // telling which target it was (mitcad#3486).
    QString name = QObject::tr("Missing body");
    try {
      const QString found = context.bodyName(target.owner);
      if (found != target.owner) {
        name = found;
      }
    } catch (const std::exception&) {
    }
    names << (target.occurrence.isEmpty()
                  ? name
                  : QStringLiteral("%1 (%2)").arg(name, occurrences.value(target.occurrence, target.occurrence)));
  }
  return names.join(QStringLiteral(", "));
}

// Combine's tools by name once one is picked in another occurrence than the
// target: each such tool by its occurrence (two screws of one part,
// "Screw:1, Screw:2"; with its body when the occurrence gives two tools),
// the others by their bodies (mitcad#544). Empty otherwise: the panel
// counts them.
QString combineToolsText(const Selection& tools, const CommandState& state, const CommandContext& context) {
  const QString here = combineHere(state);
  const auto elsewhere = [&here](const SelectionItem& tool) {
    return !tool.occurrence.isEmpty() && tool.occurrence != here;
  };
  if (std::none_of(tools.begin(), tools.end(), elsewhere)) {
    return QString();
  }
  const QHash<QString, QString> occurrences = occurrenceNames(context);
  const auto bodyName = [&context](const QString& uid) {
    try {
      return context.bodyName(uid);
    } catch (const std::exception&) {
      return uid;
    }
  };
  QStringList names;
  for (const SelectionItem& tool : tools) {
    if (!elsewhere(tool)) {
      names << bodyName(tool.owner);
      continue;
    }
    const QString occurrence = occurrences.value(tool.occurrence, tool.occurrence);
    const bool shared = std::count_if(tools.begin(), tools.end(), [&tool](const SelectionItem& other) {
                          return other.occurrence == tool.occurrence;
                        }) > 1;
    names << (shared ? QStringLiteral("%1 (%2)").arg(bodyName(tool.owner), occurrence) : occurrence);
  }
  return names.join(QStringLiteral(", "));
}

// What a consumed tool of another component takes away besides itself
// (mitcad#561): it leaves its own component (mitcad#104), so it is gone
// from every occurrence of that component, also where it is not a tool:
// "Body1 leaves Part: it is also gone from Part:2." Empty with Keep Tools,
// or when every occurrence of it is a tool.
QString combineNote(const CommandState& state, const CommandContext& context) {
  if (state.checked(QStringLiteral("keep_tools"))) {
    return QString();
  }
  const QString here = combineHere(state);
  const Selection& tools = state.items(QStringLiteral("tools"));
  const auto elsewhere = [&here](const SelectionItem& tool) {
    return !tool.occurrence.isEmpty() && tool.occurrence != here;
  };
  if (std::none_of(tools.begin(), tools.end(), elsewhere)) {
    return QString();
  }
  // Every occurrence by its path of uids, with its name and component.
  struct Occurrence {
    QString path;
    QString name;
    QString component;
  };
  std::vector<Occurrence> occurrences;
  QHash<QString, QString> componentNames;
  std::function<void(const QJsonArray&, const QString&)> walk = [&](const QJsonArray& tree, const QString& prefix) {
    for (const QJsonValue& value : tree) {
      const QJsonObject node = value.toObject();
      const QString uid = node.value(QStringLiteral("uid")).toString();
      const QString path = prefix.isEmpty() ? uid : prefix + QLatin1Char('/') + uid;
      occurrences.push_back({path, node.value(QStringLiteral("name")).toString(path), str(node, "component")});
      walk(node.value(QStringLiteral("children")).toArray(), path);
    }
  };
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    for (const QJsonValue& value : answer.value(QStringLiteral("components")).toArray()) {
      const QJsonObject component = value.toObject();
      componentNames.insert(str(component, "uid"), str(component, "name"));
    }
    walk(answer.value(QStringLiteral("occurrences")).toArray(), QString());
  } catch (const std::exception&) {
    return QString();
  }
  const auto bodyName = [&context](const QString& uid) {
    try {
      return context.bodyName(uid);
    } catch (const std::exception&) {
      return uid;
    }
  };
  QStringList lines;
  QStringList told; // body@component
  for (const SelectionItem& tool : tools) {
    if (!elsewhere(tool)) {
      continue;
    }
    const auto at = std::find_if(occurrences.begin(), occurrences.end(),
                                 [&tool](const Occurrence& o) { return o.path == tool.occurrence; });
    if (at == occurrences.end() || at->component.isEmpty()) {
      continue;
    }
    const QString component = at->component;
    const QString key = tool.owner + QLatin1Char('@') + component;
    if (told.contains(key)) {
      continue;
    }
    told << key;
    QStringList others;
    for (const Occurrence& occurrence : occurrences) {
      const bool picked = std::any_of(tools.begin(), tools.end(), [&](const SelectionItem& other) {
        return other.owner == tool.owner && other.occurrence == occurrence.path;
      });
      if (occurrence.component == component && !picked) {
        others << occurrence.name;
      }
    }
    if (!others.isEmpty()) {
      lines << QObject::tr("%1 leaves %2: it is also gone from %3.")
                   .arg(bodyName(tool.owner), componentNames.value(component, component),
                        others.join(QStringLiteral(", ")));
    }
  }
  return lines.join(QLatin1Char('\n'));
}

// A free move's handles: an arrow along a model axis or a ring about it,
// in the axis' color (mitcad#1581), the arrows reaching beyond the rings
// (mitcad#1707, Manipulator::large). All of them meet at the moved middle
// (mitcad#1580): the rings turn about it, and each arrow starts from it
// without its own distance, so that its knob is there too and the arrows
// of the other axes go along with what moves; none while a distance is no
// number yet (a minus sign typed alone). The axes are those of the
// component the move works in (moveFrame, mitcad#2305), which the
// distances and angles are along and about: in a turned parent the arrows
// point where the part moves.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)>
freeHandle(int axis, bool turn) {
  return [axis, turn](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
    const auto pivot = pivotOf(state, context);
    if (!pivot) {
      return std::nullopt;
    }
    const gp_Trsf frame = moveFrame(state, context);
    const gp_Dir direction = moveAxisOf(frame, axis);
    const std::optional<gp_Pnt> at =
        turn ? freeMovedMiddle(state, *pivot, frame) : freeArrowOrigin(state, *pivot, axis, frame);
    if (!at) {
      return std::nullopt;
    }
    Manipulator handle = turn ? ring(*at, direction) : arrow(*at, direction);
    handle.color = axis == 0 ? ColorRole::AxisX : axis == 1 ? ColorRole::AxisY : ColorRole::AxisZ;
    handle.large = true;
    return handle;
  };
}

// Translate's arrows: along the axes of the component the move works in
// (moveFrame, mitcad#2305), which its distances are along.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> translateHandle(int axis) {
  return [axis](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
    const auto center = movedMiddleOf(state, context);
    if (!center) {
      return std::nullopt;
    }
    return arrow(*center, moveAxisOf(moveFrame(state, context), axis));
  };
}

// Rotate's axis as the model turned the shown preview about it (mitcad#838,
// keptRotateAxis): its ring runs about that axis, so that the ring's sense,
// a drag's proxy and the result agree (a circle's own axis may point the
// other way than the model's). Move/Copy's and Move Face's (mitcad#854).
const QString kRotateBasis = QStringLiteral("rotate_basis");

// A preview's report came (CommandDef::previewReported, Move/Copy's and
// Move Face's): Rotate's reported axis kept with the axis input it is of
// (rotateBasisToKeep). Nothing to compute again.
bool keepRotateBasis(QJsonObject& report, CommandState& state) {
  const Selection& axis = state.items(QStringLiteral("axis"));
  if (axis.isEmpty()) {
    return false;
  }
  const QJsonObject kept = rotateBasisToKeep(report, state.choice(QStringLiteral("type")), axis.first().reference(),
                                             axis.first().occurrence);
  if (!kept.isEmpty()) {
    state.setObject(kRotateBasis, kept);
  }
  return false;
}

// Point to Position's handles (mitcad#838): an arrow along each axis of the
// move's component, from the plane of the other two to the position, where
// the picked point goes; none until the point is picked.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> positionHandle(int axis) {
  return [axis](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
    if (state.items(QStringLiteral("point")).isEmpty()) {
      return std::nullopt;
    }
    gp_XYZ from(state.value(QStringLiteral("px")), state.value(QStringLiteral("py")), state.value(QStringLiteral("pz")));
    if (!std::isfinite(from.X()) || !std::isfinite(from.Y()) || !std::isfinite(from.Z())) {
      return std::nullopt;
    }
    from.SetCoord(axis + 1, 0.0);
    const gp_Trsf frame = moveFrame(state, context);
    const gp_Dir direction(axis == 0 ? 1 : 0, axis == 1 ? 1 : 0, axis == 2 ? 1 : 0);
    return arrow(gp_Pnt(from).Transformed(frame), direction.Transformed(frame));
  };
}

// The inputs of a frame of Coordinate System to Coordinate System
// (mitcad#3223): `side` is "from" (the start frame) or "to" (the target).
QString frameKey(const QString& side, const char* input) {
  return side + QLatin1Char('_') + QLatin1String(input);
}

// The model's frame of one side: a coordinate system picked whole, or a
// point with the Z and X axes picked for it; the flips, the offset and the
// angle either way (mitcad#3432). Each pick goes with the occurrence it
// was picked in when that is another component's (`origin_occurrence`,
// ..., as Point to Point's points, mitcad#3432), so that a frame on a body
// of another component follows that body.
QJsonObject movedFrameOf(const CommandState& state, const CommandContext& context, const QString& side) {
  QJsonObject frame;
  const auto picked = [&frame, &state, &context](const QString& key, const SelectionItem& item) {
    frame.insert(key, item.reference());
    addPickedOccurrence(frame, key, item, state, context);
  };
  const SelectionItem& whole = state.items(frameKey(side, "frame")).first();
  if (isWholeFrame(whole)) {
    picked(QStringLiteral("coordinate_system"), whole);
  } else {
    picked(QStringLiteral("origin"), whole);
    for (const char* axis : {"z", "x"}) {
      const Selection& items = state.items(frameKey(side, axis));
      if (!items.isEmpty()) {
        picked(QLatin1String(axis) + QStringLiteral("_axis"), items.first());
      }
    }
  }
  for (const char* flip : {"flip_z", "flip_x"}) {
    if (state.checked(frameKey(side, flip))) {
      frame.insert(QString::fromLatin1(flip), true);
    }
  }
  for (const char* value : {"offset", "angle"}) {
    if (nonZero(state, frameKey(side, value))) {
      frame.insert(QString::fromLatin1(value), state.expression(frameKey(side, value)));
    }
  }
  return frame;
}

// Coordinate System to Coordinate System's transform (mitcad#3223). A
// frame's geometry may be the move's own component's or picked through
// another component's occurrence (mitcad#3432).
QJsonObject frameMotionOf(const CommandState& state, const CommandContext& context, Built& error) {
  QJsonObject motion{{QStringLiteral("type"), kFrameToFrame}};
  for (const QString& side : {QStringLiteral("from"), QStringLiteral("to")}) {
    const bool start = side == QStringLiteral("from");
    if (state.items(frameKey(side, "frame")).isEmpty()) {
      error = Built::failure(start ? QObject::tr("Select the start frame: a coordinate system or a point.")
                                   : QObject::tr("Select the target frame: a coordinate system or a point."),
                             frameKey(side, "frame"));
      return {};
    }
    motion.insert(side, movedFrameOf(state, context, side));
  }
  return motion;
}

// The model's transform of a move.
QJsonObject transformOf(const CommandState& state, const CommandContext& context, Built& error) {
  const QString type = state.choice(QStringLiteral("type"));
  if (type == QStringLiteral("free")) {
    const QString kind = pivotKindOf(state);
    if (kind == kPivotPoint && state.items(kPivotPick).isEmpty()) {
      error = Built::failure(QObject::tr("Select the pivot point: a point, a vertex, a circle center, an edge midpoint "
                                         "or a planar face center."),
                             kPivotPick);
      return {};
    }
    const auto pivot = pivotOf(state, context);
    if (!pivot) {
      error = Built::failure(QObject::tr("Select what moves."), movedKey(state));
      return {};
    }
    // An edit's inputs as loaded: the feature's own matrix, unchanged by
    // the rounding of the values the panel shows (mitcad#1583; a matrix
    // of an earlier version or of an import), while the Pivot is the
    // middle it was split about (mitcad#4926).
    const QJsonObject loaded = state.object(kFreeLoaded);
    const QJsonObject loadedTexts = loaded.value(QStringLiteral("texts")).toObject();
    const QString loadedKind = loaded.value(kPivotKind).toString(kPivotMiddle);
    if (loaded.contains(QStringLiteral("rows")) && loadedTexts == freeTexts(state) && kind == kPivotMiddle) {
      return {{QStringLiteral("type"), type}, {QStringLiteral("matrix"), loaded.value(QStringLiteral("rows"))}};
    }
    // The distances and angles as typed (mitcad#4583): a parameter or an
    // expression stays in the feature, which a change of the parameter
    // moves again. Turned about the pivot, then moved, along the axes of
    // the move's component: p -> R (p - c) + c + t, R = Rz Ry Rx.
    QJsonObject values{{QStringLiteral("type"), kFreeValues}};
    for (const FreeValueField& field : kFreeValueFields) {
      values.insert(QLatin1String(field.slot), state.expression(QLatin1String(field.input)));
    }
    if (kind == kPivotPoint) {
      // Pivot Point (mitcad#4926): the picked point, in the occurrence it
      // was picked in, which the model resolves where the feature finds
      // it; no pivot of numbers.
      const SelectionItem& point = state.items(kPivotPick).first();
      values.insert(kPivotKind, kPivotPoint);
      values.insert(kPivotPick, point.reference());
      addPickedOccurrence(values, kPivotPick, point, state, context);
    } else if (kind == kPivotOrigin) {
      // Component Origin (mitcad#4926): the origin's numbers, in the
      // coordinates of the move's component; an edit's own while the
      // origin is where it was.
      const gp_Pnt c = inMoveFrame(*pivot, state, context);
      QJsonValue at = QJsonArray{c.X(), c.Y(), c.Z()};
      const QJsonArray was = loaded.value(QStringLiteral("pivot")).toArray();
      if (loadedKind == kPivotOrigin && was.size() == 3 &&
          c.Distance(gp_Pnt(was.at(0).toDouble(), was.at(1).toDouble(), was.at(2).toDouble())) < 1e-7) {
        at = was;
      }
      values.insert(kPivotKind, kPivotOrigin);
      values.insert(QStringLiteral("pivot"), at);
    } else if (loaded.contains(QStringLiteral("pivot")) && loadedKind == kPivotMiddle &&
               loadedTexts.value(QStringLiteral("pivot")).toString() == state.text(QStringLiteral("pivot"))) {
      // An edit's own pivot as it was while the Pivot is the loaded one;
      // else the panel's, in the coordinates of the move's component.
      values.insert(QStringLiteral("pivot"), loaded.value(QStringLiteral("pivot")));
    } else {
      const gp_Pnt c = inMoveFrame(*pivot, state, context);
      values.insert(QStringLiteral("pivot"), QJsonArray{c.X(), c.Y(), c.Z()});
    }
    // Axes the design's coordinates were turned by under the feature
    // (Reorient Design, a move into another component) stay, so that the
    // values keep the motion they gave.
    if (loaded.contains(QStringLiteral("axes"))) {
      values.insert(QStringLiteral("axes"), loaded.value(QStringLiteral("axes")));
    }
    return values;
  }
  if (type == QStringLiteral("translate")) {
    return {{QStringLiteral("type"), QStringLiteral("translate_xyz")},
            {QStringLiteral("x"), state.expression(QStringLiteral("x"))},
            {QStringLiteral("y"), state.expression(QStringLiteral("y"))},
            {QStringLiteral("z"), state.expression(QStringLiteral("z"))}};
  }
  if (type == kFrameToFrame) {
    return frameMotionOf(state, context, error);
  }
  // Points and axes go with the occurrences they were picked in.
  const auto picked = [&state, &context](QJsonObject transform, const QString& key, const SelectionItem& item) {
    transform.insert(key, item.reference());
    addPickedOccurrence(transform, key, item, state, context);
    return transform;
  };
  if (type == QStringLiteral("along")) {
    // Move Face's Translate Along (mitcad#531).
    const QJsonObject along{{QStringLiteral("type"), QStringLiteral("translate_along")},
                            {QStringLiteral("distance"), state.expression(QStringLiteral("distance"))}};
    return picked(along, QStringLiteral("axis"), state.items(QStringLiteral("along_axis")).first());
  }
  if (type == QStringLiteral("rotate")) {
    const QJsonObject rotate{{QStringLiteral("type"), type},
                             {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))}};
    return picked(rotate, QStringLiteral("axis"), state.items(QStringLiteral("axis")).first());
  }
  if (type == QStringLiteral("point_to_point")) {
    QJsonObject points{{QStringLiteral("type"), type}};
    // Along an axis only (mitcad#2339); All is left out, as before.
    const QString along = state.choice(QStringLiteral("along"));
    if (!along.isEmpty() && along != QStringLiteral("all")) {
      points.insert(QStringLiteral("along"), along);
    }
    // From the middle of what moves (mitcad#5474): no Origin Point.
    if (fromMiddle(state)) {
      points.insert(kMoveOrigin, kOriginMiddle);
      return picked(points, QStringLiteral("to"), state.items(QStringLiteral("to")).first());
    }
    return picked(picked(points, QStringLiteral("from"), state.items(QStringLiteral("from")).first()),
                  QStringLiteral("to"), state.items(QStringLiteral("to")).first());
  }
  const QJsonObject position{{QStringLiteral("type"), type},
                             {QStringLiteral("x"), state.expression(QStringLiteral("px"))},
                             {QStringLiteral("y"), state.expression(QStringLiteral("py"))},
                             {QStringLiteral("z"), state.expression(QStringLiteral("pz"))}};
  return picked(position, QStringLiteral("point"), state.items(QStringLiteral("point")).first());
}

// The component an edited move works in (mitcad#699), and for bodies or faces
// the occurrence of it the move is seen at (mitcad#6481), before its picks
// and motion are loaded. The occurrence its loaded bodies or faces are at:
// empty when the feature says none, so that they are where the view shows
// them.
QString loadMoveComponent(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  if (feature.contains(QStringLiteral("uid"))) {
    try {
      state.setText(kMoveComponent, context
                                        .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                                      {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
                                        .value(QStringLiteral("component"))
                                        .toString(QStringLiteral("C0")));
    } catch (const std::exception&) {
    }
  }
  const QString at = str(feature, "context");
  state.setText(kMoveContext, at);
  return !at.isEmpty() && moveFrameOccurrence(state, context) == at ? at : QString();
}

bool loadTransform(const QJsonObject& transform, CommandState& state, const QJsonObject& feature,
                   const CommandContext& context) {
  const QString type = str(transform, "type");
  if (type == QStringLiteral("free")) {
    state.setChoice(QStringLiteral("type"), type);
    // About the middle of what moves in the model at the marker. When the
    // feature is before the marker, what moves is already moved there: the
    // edit rolls the timeline back to the feature next and splits the
    // matrix again about the middle the feature finds (mitcad#1583,
    // splitFreeMoveRolledBack).
    const auto pivot = movedMiddleOf(state, context);
    setFreeMove(transform.value(QStringLiteral("matrix")).toArray(), pivot ? *pivot : gp_Pnt(0, 0, 0), state,
                context);
    return true;
  }
  if (type == kFreeValues) {
    // A free move by values (mitcad#4583): its distances and angles as
    // written, about its own pivot.
    state.setChoice(QStringLiteral("type"), QStringLiteral("free"));
    setFreeValues(transform, state, feature, context);
    return true;
  }
  if (type == QStringLiteral("translate_xyz")) {
    state.setChoice(QStringLiteral("type"), QStringLiteral("translate"));
    for (const char* axis : {"x", "y", "z"}) {
      loadValue(state, QString::fromLatin1(axis), transform.value(QLatin1String(axis)), feature, context);
    }
    return true;
  }
  if (type == QStringLiteral("rotate")) {
    state.setChoice(QStringLiteral("type"), type);
    state.setItems(QStringLiteral("axis"), {pickedItemOf(transform, QStringLiteral("axis"), state, context)});
    loadValue(state, QStringLiteral("angle"), transform.value(QStringLiteral("angle")), feature, context);
    return true;
  }
  if (type == QStringLiteral("point_to_point")) {
    state.setChoice(QStringLiteral("type"), type);
    // Its Origin (mitcad#5474): Middle has no Origin Point.
    const bool middle = str(transform, "origin") == kOriginMiddle;
    state.setChoice(kMoveOrigin, middle ? kOriginMiddle : kOriginPoint);
    state.setItems(QStringLiteral("from"),
                   middle ? Selection() : Selection{pickedItemOf(transform, QStringLiteral("from"), state, context)});
    state.setItems(QStringLiteral("to"), {pickedItemOf(transform, QStringLiteral("to"), state, context)});
    const QString along = str(transform, "along");
    state.setChoice(QStringLiteral("along"), along.isEmpty() ? QStringLiteral("all") : along);
    return true;
  }
  if (type == QStringLiteral("point_to_position")) {
    state.setChoice(QStringLiteral("type"), type);
    state.setItems(QStringLiteral("point"), {pickedItemOf(transform, QStringLiteral("point"), state, context)});
    loadValue(state, QStringLiteral("px"), transform.value(QStringLiteral("x")), feature, context);
    loadValue(state, QStringLiteral("py"), transform.value(QStringLiteral("y")), feature, context);
    loadValue(state, QStringLiteral("pz"), transform.value(QStringLiteral("z")), feature, context);
    return true;
  }
  if (type == QStringLiteral("translate_along")) {
    // Move Face's Translate Along (Move/Copy has no inputs for it).
    state.setChoice(QStringLiteral("type"), QStringLiteral("along"));
    state.setItems(QStringLiteral("along_axis"), {pickedItemOf(transform, QStringLiteral("axis"), state, context)});
    loadValue(state, QStringLiteral("distance"), transform.value(QStringLiteral("distance")), feature, context);
    return true;
  }
  if (type == kFrameToFrame) {
    // Coordinate System to Coordinate System (mitcad#3223), each pick in
    // the occurrence it was picked in and the offsets and angles
    // (mitcad#3432).
    state.setChoice(QStringLiteral("type"), type);
    for (const QString& side : {QStringLiteral("from"), QStringLiteral("to")}) {
      const QJsonObject frame = transform.value(side).toObject();
      const QString whole = frame.contains(QStringLiteral("coordinate_system")) ? QStringLiteral("coordinate_system")
                                                                                 : QStringLiteral("origin");
      state.setItems(frameKey(side, "frame"), {pickedItemOf(frame, whole, state, context)});
      for (const char* axis : {"z", "x"}) {
        const QString key = QLatin1String(axis) + QStringLiteral("_axis");
        state.setItems(frameKey(side, axis),
                       frame.contains(key) ? Selection{pickedItemOf(frame, key, state, context)} : Selection());
      }
      for (const char* flip : {"flip_z", "flip_x"}) {
        state.setChecked(frameKey(side, flip), frame.value(QLatin1String(flip)).toBool());
      }
      for (const char* value : {"offset", "angle"}) {
        loadValue(state, frameKey(side, value), frame.value(QLatin1String(value)), feature, context);
      }
    }
    return true;
  }
  return false;
}

// Whether the panel can hold the motion; `along`: it has Translate Along
// (Move Face, not Move/Copy).
bool transformEditable(const QJsonObject& transform, const CommandContext& context, bool along = false) {
  const QString type = str(transform, "type");
  if (type == kFreeValues) {
    // Another Pivot than the middle (mitcad#4926): Move/Copy's alone, its
    // picked point one the panel can show; Move Face has no Pivot.
    const QString kind = str(transform, "pivot_kind");
    if (kind.isEmpty() || kind == kPivotMiddle) {
      return true;
    }
    if (along) {
      return false;
    }
    return kind != kPivotPoint || isShowable(transform.value(kPivotPick), context);
  }
  if (type == QStringLiteral("free") || type == QStringLiteral("translate_xyz")) {
    return true;
  }
  if (type == QStringLiteral("translate_along")) {
    return along && isShowable(transform.value(QStringLiteral("axis")), context);
  }
  if (type == QStringLiteral("rotate")) {
    return isShowable(transform.value(QStringLiteral("axis")), context);
  }
  if (type == QStringLiteral("point_to_point")) {
    // From the middle of what moves (mitcad#5474): Move/Copy's alone, its
    // Target Point one the panel can show; Move Face has no Origin.
    if (str(transform, "origin") == kOriginMiddle) {
      return !along && isShowable(transform.value(QStringLiteral("to")), context);
    }
    return isShowable(transform.value(QStringLiteral("from")), context) &&
           isShowable(transform.value(QStringLiteral("to")), context);
  }
  if (type == QStringLiteral("point_to_position")) {
    return isShowable(transform.value(QStringLiteral("point")), context);
  }
  if (type == kFrameToFrame) {
    // Every reference of both frames (mitcad#3223); Move Face's panel has
    // no frames.
    if (along) {
      return false;
    }
    for (const char* side : {"from", "to"}) {
      const QJsonObject frame = transform.value(QLatin1String(side)).toObject();
      for (const char* key : {"coordinate_system", "origin", "z_axis", "x_axis"}) {
        const QJsonValue ref = frame.value(QLatin1String(key));
        if (!ref.isUndefined() && !isShowable(ref, context)) {
          return false;
        }
      }
    }
    return true;
  }
  return false;
}

// Align's from and to: a point, an axis or a plane.
QJsonObject alignRef(const SelectionItem& item) {
  if (isPointLike(item)) {
    return {{QStringLiteral("type"), QStringLiteral("point")}, {QStringLiteral("point"), item.reference()}};
  }
  if (isPlanar(item)) {
    return {{QStringLiteral("type"), QStringLiteral("plane")}, {QStringLiteral("plane"), item.reference()}};
  }
  return {{QStringLiteral("type"), QStringLiteral("axis")}, {QStringLiteral("axis"), item.reference()}};
}

SelectionItem alignItem(const QJsonObject& ref, const CommandContext& context) {
  return itemOf(ref.value(str(ref, "type")), context);
}

// The motion's inputs, Move/Copy's and Move Face's (mitcad#531): Move Type
// of `types` and each type's inputs; `along` adds Translate Along's
// Direction and Distance (Move Face).
QVector<InputDef> motionInputs(const Choices& types, bool along) {
  const auto type = [](const char* kind) { return choiceIs(QStringLiteral("type"), QString::fromLatin1(kind)); };
  // A ring's drag turns about the ring as drawn (mitcad#4553).
  const auto ringDrag = [](int axis) {
    return [axis](int, const CommandState& atStart, CommandState& state, const CommandContext&) {
      freeRingDragged(axis, atStart, state);
    };
  };
  QVector<InputDef> inputs;
  inputs << choiceInput(QStringLiteral("type"), QObject::tr("Move Type"), types, QStringLiteral("free"))
                .withTooltip(QObject::tr("Free Move: distances and angles; Translate: distances; Rotate: about an "
                                         "axis; others: by picks"))
         // Free Move
         << valueInput(QStringLiteral("tx"), QObject::tr("X Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                .withTooltip(QObject::tr("How far it moves along the X axis"))
                .withVisible(type("free"))
                .withManipulator(freeHandle(0, false))
         << valueInput(QStringLiteral("ty"), QObject::tr("Y Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                .withTooltip(QObject::tr("How far it moves along the Y axis"))
                .withVisible(type("free"))
                .withManipulator(freeHandle(1, false))
         << valueInput(QStringLiteral("tz"), QObject::tr("Z Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                .withTooltip(QObject::tr("How far it moves along the Z axis"))
                .withVisible(type("free"))
                .withManipulator(freeHandle(2, false))
         << valueInput(QStringLiteral("rx"), QObject::tr("X Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                .withTooltip(QObject::tr("How far it turns about the X axis, before the Y and Z turns"))
                .withVisible(type("free"))
                .withManipulator(freeHandle(0, true))
                .withHandleDrag(ringDrag(0))
         << valueInput(QStringLiteral("ry"), QObject::tr("Y Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                .withTooltip(QObject::tr("How far it turns about the Y axis, after the X turn"))
                .withVisible(type("free"))
                .withManipulator(freeHandle(1, true))
                .withHandleDrag(ringDrag(1))
         << valueInput(QStringLiteral("rz"), QObject::tr("Z Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                .withTooltip(QObject::tr("How far it turns about the Z axis, after the X and Y turns"))
                .withVisible(type("free"))
                .withManipulator(freeHandle(2, true))
                .withHandleDrag(ringDrag(2))
         // Translate
         << valueInput(QStringLiteral("x"), QObject::tr("X Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                .withTooltip(QObject::tr("How far it moves along the X axis"))
                .withVisible(type("translate"))
                .withManipulator(translateHandle(0))
         << valueInput(QStringLiteral("y"), QObject::tr("Y Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                .withTooltip(QObject::tr("How far it moves along the Y axis"))
                .withVisible(type("translate"))
                .withManipulator(translateHandle(1))
         << valueInput(QStringLiteral("z"), QObject::tr("Z Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                .withTooltip(QObject::tr("How far it moves along the Z axis"))
                .withVisible(type("translate"))
                .withManipulator(translateHandle(2));
  if (along) {
    // Translate Along: a distance along an axis, an edge or a face's axis;
    // 0 at the start, as every distance of the motion (mitcad#1163):
    // nothing moves until a distance is typed or the arrow dragged.
    inputs << selectionInput(QStringLiteral("along_axis"), QObject::tr("Direction"), kAxisKinds, 1, 1)
                  .withAccepts(isAxial)
                  .withTooltip(QObject::tr("The axis to move along: an axis, an edge, a sketch line or a round "
                                           "face's axis"))
                  .withVisible(type("along"))
           << valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                  .withTooltip(QObject::tr("How far the faces move along the Direction"))
                  .withVisible(type("along"))
                  .withManipulator([](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
                    const Selection& axis = state.items(QStringLiteral("along_axis"));
                    const auto center = centerOf(state.items(movedKey(state)), model);
                    if (axis.isEmpty() || !center) {
                      return std::nullopt;
                    }
                    const auto line = axisOf(axis.first(), model);
                    if (!line) {
                      return std::nullopt;
                    }
                    return arrow(*center, line->second);
                  });
  }
  // Rotate, Point to Point, Point to Position
  inputs
      << selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), kAxisKinds, 1, 1)
             .withAccepts(isAxial)
             .withTooltip(QObject::tr("The axis to turn about: an axis, an edge, a sketch line or a round face's axis"))
             .withVisible(type("rotate"))
      << valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
             .withTooltip(QObject::tr("Right-handed about the axis"))
             .withVisible(type("rotate"))
             .withManipulator([](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
               const Selection& axis = state.items(QStringLiteral("axis"));
               const auto center = movedMiddleOf(state, model);
               if (axis.isEmpty() || !center) {
                 return std::nullopt;
               }
               // The axis the model turns about once a preview reported it
               // (mitcad#838; Move Face's too, mitcad#854), the picked
               // geometry's own until then.
               const SelectionItem& picked = axis.first();
               const QJsonObject kept = state.object(kRotateBasis);
               const gp_Trsf frame = kept.isEmpty() ? gp_Trsf() : moveFrame(state, model);
               const auto line = rotateRingAxis(
                   kept, picked.reference(), picked.occurrence, frame,
                   [&picked, &model]() -> std::optional<gp_Ax1> {
                     const auto own = axisOf(picked, model);
                     if (!own) {
                       return std::nullopt;
                     }
                     return gp_Ax1(own->first, own->second);
                   },
                   *center);
               if (!line) {
                 return std::nullopt;
               }
               const gp_Pnt foot = line->Location();
               Manipulator m = ring(foot, line->Direction());
               if (foot.Distance(*center) > 1e-9) {
                 m.reference = gp_Dir(gp_Vec(foot, *center));
               }
               return m;
             })
      // Point to Point
      << selectionInput(QStringLiteral("from"), QObject::tr("Origin Point"), kMovePointKinds, 1, 1)
             .withAccepts(isMovePoint)
             .withTooltip(QObject::tr("The point that moves: a point, a vertex or a circular edge's center"))
             .withVisible(type("point_to_point"))
      << selectionInput(QStringLiteral("to"), QObject::tr("Target Point"), kMovePointKinds, 1, 1)
             .withAccepts(isMovePoint)
             .withTooltip(QObject::tr("Where the Origin Point moves to: a point, a vertex or a circular edge's center"))
             .withVisible(type("point_to_point"))
      // Only along one axis of the move's component (mitcad#2339): a body
      // brought level with a face, an edge or a point without moving
      // sideways.
      << choiceInput(QStringLiteral("along"), QObject::tr("Along"), kMoveAlong, QStringLiteral("all"))
             .withChoiceIcons(kMoveAlongIcons)
             .withChoiceListNames(kMoveAlongNames)
             .withTooltip(QObject::tr("The whole way to the Target Point, or only along X, Y or Z"))
             .withVisible(type("point_to_point"))
      // Point to Position
      << selectionInput(QStringLiteral("point"), QObject::tr("Point"), kMovePointKinds, 1, 1)
             .withAccepts(isMovePoint)
             .withTooltip(QObject::tr("The point that moves to the position: a point, a vertex or a circular edge's "
                                      "center"))
             .withVisible(type("point_to_position"))
      << valueInput(QStringLiteral("px"), QObject::tr("X"), ValueKind::Length, QStringLiteral("0 mm"))
             .withTooltip(QObject::tr("The position's X: where the Point ends up along the X axis"))
             .withVisible(type("point_to_position"))
             .withManipulator(positionHandle(0))
      << valueInput(QStringLiteral("py"), QObject::tr("Y"), ValueKind::Length, QStringLiteral("0 mm"))
             .withTooltip(QObject::tr("The position's Y: where the Point ends up along the Y axis"))
             .withVisible(type("point_to_position"))
             .withManipulator(positionHandle(1))
      << valueInput(QStringLiteral("pz"), QObject::tr("Z"), ValueKind::Length, QStringLiteral("0 mm"))
             .withTooltip(QObject::tr("The position's Z: where the Point ends up along the Z axis"))
             .withVisible(type("point_to_position"))
             .withManipulator(positionHandle(2));
  // Coordinate System to Coordinate System (mitcad#3223): each frame a
  // coordinate system picked whole, or a point with the Z and X axes
  // Coordinate System takes (left empty: the component's), and flips; then
  // an offset along its Z and an angle about it, as Coordinate System's
  // (mitcad#3432).
  const auto frameInputs = [&inputs](const QString& side, const QString& frameLabel, const QString& zLabel,
                                     const QString& xLabel, const QString& flipZ, const QString& flipX,
                                     const QString& offsetLabel, const QString& angleLabel) {
    const auto frameType = [](const CommandState& state) { return state.choice(QStringLiteral("type")) == kFrameToFrame; };
    // The axes only for a frame made at a point.
    const auto axesVisible = [side](const CommandState& state) {
      if (state.choice(QStringLiteral("type")) != kFrameToFrame) {
        return false;
      }
      const Selection& frame = state.items(frameKey(side, "frame"));
      return frame.isEmpty() || !isWholeFrame(frame.first());
    };
    inputs << selectionInput(frameKey(side, "frame"), frameLabel, kMovePointKinds | SelectKind::Plane, 1, 1)
                  .withTooltip(QObject::tr("A coordinate system, or the point where the frame is: a vertex, a "
                                           "point or a circle's center"))
                  .withAccepts([](const SelectionItem& item) { return isWholeFrame(item) || isMovePoint(item); })
                  .withVisible(frameType)
           << selectionInput(frameKey(side, "z"), zLabel, kFrameDirectionKinds, 0, 1)
                  .withTooltip(QObject::tr("An edge, axis, straight curve, circle, plane, cylinder or point; the "
                                           "component's Z when empty"))
                  .withAccepts(givesFrameDirection)
                  .withRefusedHint([](const SelectionItem& item, const CommandState&) { return notACurveFeature(item); })
                  .withVisible(axesVisible)
           << selectionInput(frameKey(side, "x"), xLabel, kFrameDirectionKinds, 0, 1)
                  .withTooltip(QObject::tr("As the Z axis takes, turned square to Z; the component's X when empty"))
                  .withAccepts(givesFrameDirection)
                  .withRefusedHint([](const SelectionItem& item, const CommandState&) { return notACurveFeature(item); })
                  .withVisible(axesVisible)
           << flipInput(frameKey(side, "flip_z"), flipZ)
                  .withTooltip(QObject::tr("Turn the frame's Z axis round"))
                  .withVisible(frameType)
           << flipInput(frameKey(side, "flip_x"), flipX)
                  .withTooltip(QObject::tr("Turn the frame's X axis round"))
                  .withVisible(frameType)
           << valueInput(frameKey(side, "offset"), offsetLabel, ValueKind::Length, QStringLiteral("0 mm"))
                  .withTooltip(QObject::tr("Moves the frame along its Z axis"))
                  .withVisible(frameType)
           << valueInput(frameKey(side, "angle"), angleLabel, ValueKind::Angle, QStringLiteral("0 deg"))
                  .withTooltip(QObject::tr("Turns the frame's X and Y axes about its Z axis"))
                  .withVisible(frameType);
  };
  frameInputs(QStringLiteral("from"), QObject::tr("Start Frame"), QObject::tr("Start Z Axis"),
              QObject::tr("Start X Axis"), QObject::tr("Flip Start Z"), QObject::tr("Flip Start X"),
              QObject::tr("Start Offset"), QObject::tr("Start Angle"));
  frameInputs(QStringLiteral("to"), QObject::tr("Target Frame"), QObject::tr("Target Z Axis"),
              QObject::tr("Target X Axis"), QObject::tr("Flip Target Z"), QObject::tr("Flip Target X"),
              QObject::tr("Target Offset"), QObject::tr("Target Angle"));
  return inputs;
}

// The hidden pivot of a free move (kept from an edit).
InputDef pivotInput() {
  return textInput(QStringLiteral("pivot"), QObject::tr("Pivot")).withVisible([](const CommandState&) { return false; });
}

// The hidden component the move works in (mitcad#699) and the occurrence of
// it the move is seen at (mitcad#6481).
QVector<InputDef> moveComponentInputs() {
  return {textInput(kMoveComponent, QObject::tr("Component")).withVisible([](const CommandState&) { return false; }),
          textInput(kMoveContext, QString()).withVisible([](const CommandState&) { return false; })};
}

// Where the coordinates of the component a move works in are in the
// design (the identity in the root): the placement of the occurrence of it
// that Components' picks are placed in, on their picked paths (mitcad#2302:
// a component picked inside a sub-assembly moves in its parent, drawn at
// the parent's occurrence it was picked under), else, for bodies and faces,
// of the occurrence the move is seen at (kMoveContext, mitcad#6481), else
// of its first occurrence.
gp_Trsf moveFrame(const CommandState& state, const CommandContext& context) {
  const QString at = moveFrameOccurrence(state, context);
  if (at.isEmpty()) {
    return gp_Trsf();
  }
  return trsfOf(occurrenceNodeAt(occurrenceTree(context), at).value(QStringLiteral("world")).toArray());
}

// The path of the occurrence whose placement is moveFrame: empty in the
// root (mitcad#2307: a loaded point of the move's own component is placed
// there too).
QString moveFrameOccurrence(const CommandState& state, const CommandContext& context) {
  const QString component = state.text(kMoveComponent);
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return QString();
  }
  if (movesComponents(state)) {
    return frameOccurrenceOf(componentPaths(state), component, occurrenceTree(context));
  }
  return frameOccurrenceOf({}, component, occurrenceTree(context), state.text(kMoveContext));
}

// Move/Copy's provisional drag motion (CommandDef::dragMotion, mitcad#838):
// Free Move's handles turn about the pivot the exact preview had, and
// Free Move's and Translate's arrows move; Rotate's ring turns about the
// axis and Point to Position's arrows move from the point the model
// resolved for the exact preview; the bodies or components follow a drag
// at once, the exact preview after it. Point to Point has no value to drag.
std::optional<DragMotion> moveDragMotion(const CommandState& state, const CommandContext& context) {
  const QString type = state.choice(QStringLiteral("type"));
  DragMotion motion;
  if (type == QStringLiteral("free") || type == QStringLiteral("translate")) {
    gp_Pnt pivot;
    if (type == QStringLiteral("free")) {
      const auto middle = pivotOf(state, context);
      if (!middle) {
        return std::nullopt;
      }
      // In `frame`'s coordinates, as the motion is (mitcad#2302).
      pivot = inMoveFrame(*middle, state, context);
    }
    motion.of = [pivot](const CommandState& inputs) { return moveMotion(inputs, pivot); };
  } else if (type == QStringLiteral("rotate") || type == QStringLiteral("point_to_point") ||
             type == QStringLiteral("point_to_position")) {
    // About the axis, from the points the model worked the exact preview
    // out of (its report's `motion`), so that the bodies turn during a drag
    // of the Angle as they do in the result.
    motion.resolve = [](const QJsonObject& basis) -> DragMotion::Motion {
      if (basis.isEmpty()) {
        return {};
      }
      return [basis](const CommandState& inputs) { return basisMotion(inputs, basis); };
    };
  } else {
    return std::nullopt;
  }
  motion.frame = moveFrame(state, context);
  // What moves: the occurrences, the bodies, or their copies.
  if (state.choice(QStringLiteral("move_type")) == QStringLiteral("components")) {
    for (const SelectionItem& item : state.items(QStringLiteral("components"))) {
      motion.occurrences << item.occurrence;
    }
  } else if (state.checked(QStringLiteral("copy"))) {
    motion.made = true;
  } else {
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      // A curve (mitcad#3223) waits for the exact preview.
      if (item.kind == SelectKind::Body) {
        motion.bodies << item.owner;
      }
    }
  }
  return motion;
}

} // namespace

// ---------------------------------------------------------------------------
// Move/Copy

CommandDef moveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.move");
  def.name = QObject::tr("Move/Copy");
  def.icon = QStringLiteral("move");
  def.tooltip = QObject::tr("Moves or copies bodies, or moves components");
  def.shortcut = QKeySequence(Qt::Key_M);
  def.keywords = {QStringLiteral("translate"), QStringLiteral("rotate"), QStringLiteral("copy"),
                  QStringLiteral("transform")};
  def.featureType = QStringLiteral("move");
  def.editsAlso = {QStringLiteral("move_occurrence")};
  const auto bodies = choiceIs(QStringLiteral("move_type"), QStringLiteral("bodies"));
  // A body of another component moves as its occurrence (mitcad#1196).
  // At the top of the context menu for bodies (below). A mesh body's face,
  // which a right click on its triangles selects, as its mesh body
  // (mitcad#3543, meshFaceAsBody); the view still picks bodies only.
  // No tooltip: not a row of the panel, only what the context menu offers.
  const InputDef bodyPicks = selectionInput(QStringLiteral("bodies"), QObject::tr("Objects"), SelectKind::Body, 1, 0)
                                 .withAlsoTakes(SelectKind::Face)
                                 .withConvert(meshFaceAsBody);
  // And for curve features' curves (mitcad#4332: a Helix Curve in the view,
  // the Browser's Construction folder or the timeline), not for another
  // timeline feature.
  // No tooltip: not a row of the panel, only what the context menu offers.
  const InputDef curvePicks =
      selectionInput(QStringLiteral("bodies"), QObject::tr("Objects"), SelectKind::Feature, 1, 0)
          .withAccepts([](const SelectionItem& item) { return isFeatureCurve(item); });
  // The curves of curve features too (a Helix Curve, mitcad#3223): they
  // move as the move's own curve.
  const InputDef bodyObjects =
      selectionInput(QStringLiteral("bodies"), QObject::tr("Objects"), SelectKind::Body | SelectKind::Feature, 1, 0)
          .withTooltip(QObject::tr("Bodies, or the curves of features such as a helix curve"))
          .withAccepts([](const SelectionItem& item) { return item.kind == SelectKind::Body || isFeatureCurve(item); })
          // A mesh body's face selected before the command (the view's
          // context menu on its triangles) as its mesh body (mitcad#3543),
          // under the rules below as the body's browser row is.
          .withAlsoTakes(SelectKind::Face)
          .withConvert(meshFaceAsBody)
          // With Create Copy, bodies of the move's own component only;
          // another component's is refused in words (mitcad#3424).
          .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Body | SelectKind::Feature); },
                        [&context](const SelectionItem& item, const CommandState& state) {
                          return !copyRefuses(item, state, context);
                        })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState& state) {
            return bodyCopyRefusal(item, state, context);
          })
          .withVisible(bodies)
          .withOnPick(
              [](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                if (item.kind == SelectKind::Body) {
                  takeComponentOf(item, state, context);
                }
              },
              false)
          .withOnChange(seeNewMoveAtPicks);
  const InputDef componentObjects =
      selectionInput(QStringLiteral("components"), QObject::tr("Objects"), SelectKind::Component | SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("Components in the browser, or a body a component's occurrence places"))
          .withAccepts([](const SelectionItem& item) { return !item.occurrence.isEmpty(); })
          .withConvert(pickedOccurrenceOf)
          // A body clicked moves the occurrence placed in the move's
          // component (mitcad#1891).
          .withConvertNow(movedOccurrenceOf)
          // Resolve the occurrence's parent, including a script's picks.
          .withOnChange(retargetMove)
          .withVisible(choiceIs(QStringLiteral("move_type"), QStringLiteral("components")));
  def.inputs = {
      choiceInput(QStringLiteral("move_type"), QObject::tr("Move Object"),
                  {{QStringLiteral("bodies"), QStringLiteral("Bodies")},
                   {QStringLiteral("components"), QStringLiteral("Components")}},
                  QStringLiteral("bodies"))
          .withTooltip(QObject::tr("Bodies: moves or copies bodies and curves; Components: moves placed components"))
          .withOnChange(retargetMove),
      bodyObjects,
      componentObjects,
  };
  // At the top of the view's context menu and on the browser's rows
  // (mitcad#735): for bodies, for curve features' curves (mitcad#4332), or
  // for placed components (occurrences), which it starts with; not for a
  // mix, which it would move as bodies only.
  def.offeredAtTop = takenWholeByOneOf({bodyPicks, curvePicks, componentObjects});
  // The motion, as Move Face's (mitcad#531).
  def.inputs << motionInputs(kMoveTypes, false);
  // Free Move's Pivot below Move Type (mitcad#4926, GitHub
  // mitcad/Mitcad#1673): Middle, Component Origin, or Point with its pick
  // list for one point, as Point to Point's. Move/Copy's and Pose
  // Component's; Move Face's free move keeps the middle.
  {
    const auto freeType = choiceIs(QStringLiteral("type"), QStringLiteral("free"));
    const QVector<InputDef> pivotInputs = {
        choiceInput(kPivotKind, QObject::tr("Pivot"), kPivotKinds, kPivotMiddle)
            .withTooltip(QObject::tr("What the angles turn about and the distances move from"))
            .withVisible(freeType),
        selectionInput(kPivotPick, QObject::tr("Pivot Point"), kMoveCopyPointKinds, 1, 1)
            .withAccepts(isMoveCopyPoint)
            .withTooltip(QObject::tr("A point, vertex, circle center, edge midpoint or planar face center"))
            .withVisible([](const CommandState& state) {
              return state.choice(QStringLiteral("type")) == QStringLiteral("free") &&
                     pivotKindOf(state) == kPivotPoint;
            })};
    int at = 0;
    while (at < def.inputs.size() && def.inputs.at(at).id != QLatin1String("type")) {
      ++at;
    }
    at = at < def.inputs.size() ? at + 1 : def.inputs.size();
    for (const InputDef& input : pivotInputs) {
      def.inputs.insert(at++, input);
    }
  }
  // Point to Point's Origin above Origin Point (mitcad#5474, GitHub
  // mitcad/Mitcad#1752): Point, as before, or Middle, the middle of what
  // moves, which hides Origin Point.
  {
    int at = 0;
    while (at < def.inputs.size() && def.inputs.at(at).id != QLatin1String("from")) {
      ++at;
    }
    def.inputs.insert(at, choiceInput(kMoveOrigin, QObject::tr("Origin"), kMoveOrigins, kOriginPoint)
                              .withTooltip(QObject::tr("Point: from the Origin Point; Middle: from the middle of "
                                                       "what moves"))
                              .withVisible(choiceIs(QStringLiteral("type"), QStringLiteral("point_to_point"))));
  }
  // Point to Point's points made visible on dense geometry (mitcad#3544,
  // GitHub mitcad/Mitcad#1191): the point a click takes marked, and the
  // close-up beside the pick list. Move/Copy's alone, not Move Face's.
  // Its points, Point to Position's Point and Pivot Point also take a
  // straight edge and a planar face, their middles (mitcad#5474), with the
  // close-up too.
  for (InputDef& input : def.inputs) {
    if (input.id == QLatin1String("from")) {
      input.filter = kMoveCopyPointKinds;
      input.withAccepts(isMoveCopyPoint)
          .withTooltip(QObject::tr("The point that moves: a point, vertex, circle center, edge midpoint or planar "
                                   "face center"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("type")) == QStringLiteral("point_to_point") && !fromMiddle(state);
          });
    } else if (input.id == QLatin1String("to")) {
      input.filter = kMoveCopyPointKinds;
      input.withAccepts(isMoveCopyPoint)
          .withTooltip(QObject::tr("Where the Origin Point goes: a point, vertex, circle center, edge midpoint or "
                                   "planar face center"));
    } else if (input.id == QLatin1String("point")) {
      input.filter = kMoveCopyPointKinds;
      input.withAccepts(isMoveCopyPoint)
          .withTooltip(QObject::tr("Moves to the position: a point, vertex, circle center, edge midpoint or planar "
                                   "face center"));
    } else if (input.id != kPivotPick) {
      continue;
    }
    input.withPickCloseUp();
  }
  // Where a click on a point would put it, captioned as a joint origin's
  // (mitcad#5474, mitcad#4350): Point, Circle center, Edge midpoint, Face
  // center, at the point the model resolves for the pick.
  def.hoverMarker = [](const QString& input, const SelectionItem& item, const CommandState&,
                       const CommandContext& context) -> std::optional<PreviewMarker> {
    if (input != QLatin1String("from") && input != QLatin1String("to") && input != QLatin1String("point") &&
        input != kPivotPick) {
      return std::nullopt;
    }
    if (!isMoveCopyPoint(item)) {
      return std::nullopt;
    }
    const auto point = originPointOf(item, context);
    if (!point) {
      return std::nullopt;
    }
    return PreviewMarker{originPointCaption(item), *point};
  };
  def.hoverMarkerByItem = true;
  def.inputs << checkInput(QStringLiteral("copy"), QObject::tr("Create Copy"), false)
                    .withTooltip(QObject::tr("Move copies of the bodies; the originals stay. For a copy that follows "
                                             "the original, use Clone Body"))
                    .withVisible(bodies)
             << pivotInput() << moveComponentInputs()
             << textInput(kMoveHome, QObject::tr("Active Component")).withVisible([](const CommandState&) {
                  return false;
                });
  // A curve feature alone too (mitcad#4332): a Helix Curve moved in a
  // design that has no body; and a placed component alone, which may be
  // empty yet (mitcad#7371).
  def.enabled = [&context] { return hasBodies(context) || hasFeatureCurves(context) || hasOccurrences(context); };
  // Bodies and faces of other components selected before (a placed BUILD
  // part clicked, mitcad#1196) move as their occurrences.
  def.preselected = [](const Selection& selection, CommandState& state, const CommandContext& context) {
    takeComponentsOf(selection, state, context);
  };
  // Components selected before (a pasted copy, P9) move as components.
  def.init = [](CommandState& state, const CommandContext& context) {
    if (!state.items(QStringLiteral("components")).isEmpty() && state.items(QStringLiteral("bodies")).isEmpty()) {
      state.setChoice(QStringLiteral("move_type"), QStringLiteral("components"));
    }
    initMoveComponent(state, context);
    state.setText(kMoveHome, state.text(kMoveComponent));
    retargetMove(state, context);
  };
  // The preview and OK use the same component for the move.
  def.addOptions = moveAddOptions;

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    // One move_occurrence moves occurrences of one component: components
    // picked in different components are refused (mitcad#2302; one OK
    // gives one feature).
    if (movesComponents(state) && !state.text(kMoveHome).isEmpty() &&
        moveTargetOf(componentPaths(state), state.text(kMoveHome), occurrenceTree(context)).mixed) {
      return Built::failure(QObject::tr("These components are placed in different components, and one move "
                                        "moves the components of one. Move them one component at a time."),
                            QStringLiteral("components"));
    }
    // A copy of bodies of the move's own component only (mitcad#3424): a
    // body of another component taken before Create Copy was checked keeps
    // OK off and says why.
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      const QString why = bodyCopyRefusal(item, state, context);
      if (!why.isEmpty()) {
        return Built::failure(why, QStringLiteral("bodies"));
      }
    }
    const QJsonObject transform = transformOf(state, context, result);
    if (!result.error.isEmpty()) {
      return result;
    }
    if (movesComponents(state)) {
      QJsonArray occurrences;
      for (const SelectionItem& item : state.items(QStringLiteral("components"))) {
        // The definition names an occurrence by its uid, the last step of
        // its path ("O1/O3": a BUILD part in a new design's Component1,
        // mitcad#1196); `load` gives the path back (occurrencePath).
        occurrences.append(item.occurrence.section(QLatin1Char('/'), -1));
      }
      result.def = {{QStringLiteral("type"), QStringLiteral("move_occurrence")},
                    {QStringLiteral("occurrences"), occurrences},
                    {QStringLiteral("transform"), transform}};
      // The occurrence of a parent used more than once the components
      // were picked through (mitcad#2307): the model takes root-level
      // points through it, so that the part lands on the target there.
      const QString parent =
          parentOccurrenceToWrite(componentPaths(state), state.text(kMoveComponent), occurrenceTree(context));
      if (!parent.isEmpty()) {
        result.def.insert(QStringLiteral("parent_occurrence"), parent);
      }
      return result;
    }
    // Bodies, and the curve features whose curves move (mitcad#3223).
    Selection bodyItems;
    QJsonArray curves;
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      if (isFeatureCurve(item)) {
        curves.append(item.owner);
      } else {
        bodyItems.append(item);
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("move")},
                  {QStringLiteral("bodies"), bodyUids(bodyItems)},
                  {QStringLiteral("transform"), transform}};
    if (!curves.isEmpty()) {
      result.def.insert(QStringLiteral("curves"), curves);
    }
    if (state.checked(QStringLiteral("copy"))) {
      result.def.insert(QStringLiteral("copy"), true);
    }
    addMoveContext(result.def, state);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    if (str(feature, "type") == QStringLiteral("move_occurrence")) {
      state.setChoice(QStringLiteral("move_type"), QStringLiteral("components"));
      Selection items;
      // Under the parent's occurrence they were picked through, when the
      // definition records it (mitcad#2307), so that the edit's frame and
      // its OK keep it.
      const QString parent = str(feature, "parent_occurrence");
      const QJsonArray tree = parent.isEmpty() ? QJsonArray() : occurrenceTree(context);
      for (const QJsonValue& occurrence : feature.value(QStringLiteral("occurrences")).toArray()) {
        SelectionItem item{SelectKind::Component, QString(), QString(), QString()};
        item.occurrence =
            loadedOccurrencePath(occurrence.toString(), parent, occurrencePath(occurrence.toString(), context), tree);
        items.append(item);
      }
      state.setItems(QStringLiteral("components"), items);
      loadMoveComponent(feature, state, context);
    } else {
      const QString at = loadMoveComponent(feature, state, context);
      Selection objects = bodiesOf(feature.value(QStringLiteral("bodies")).toArray());
      for (SelectionItem& item : objects) {
        item.occurrence = at;
      }
      // The curves it moves (mitcad#3223).
      for (const QJsonValue& curve : feature.value(QStringLiteral("curves")).toArray()) {
        objects.append(featureCurveItem(curve.toString()));
      }
      state.setItems(QStringLiteral("bodies"), objects);
      state.setChecked(QStringLiteral("copy"), feature.value(QStringLiteral("copy")).toBool());
    }
    loadTransform(feature.value(QStringLiteral("transform")).toObject(), state, feature, context);
  };
  // A free move's handles where the feature finds what moves (mitcad#1583).
  def.rolledBack = splitFreeMoveRolledBack;

  def.canEdit = [&context](const QJsonObject& feature) {
    return transformEditable(feature.value(QStringLiteral("transform")).toObject(), context);
  };
  // A grounded occurrence moves and stays grounded there (mitcad#1196; the
  // model's move_occurrence): said under the inputs, not refused. A
  // component picked deeper than the active one moves in its parent, whose
  // own placement of it changes: in every occurrence of the parent
  // (mitcad#2302).
  def.note = [](const CommandState& state, const CommandContext& context) -> QString {
    if (!movesComponents(state)) {
      return QString();
    }
    QStringList notes;
    const Selection& components = state.items(QStringLiteral("components"));
    const bool grounded = std::any_of(components.begin(), components.end(), [&context](const SelectionItem& item) {
      return groundedAt(item.occurrence, context);
    });
    if (grounded) {
      notes << QObject::tr("Grounded: it stays grounded at the new place.");
    }
    const QString home = state.text(kMoveHome);
    const QString component = state.text(kMoveComponent);
    if (!home.isEmpty() && !component.isEmpty() && component != home &&
        occurrenceCountOf(occurrenceTree(context), component) > 1) {
      notes << QObject::tr("The component it is placed in is used more than once: it moves in every place "
                           "that component is used.");
    }
    return notes.join(QLatin1Char(' '));
  };
  // The bodies or components follow a handle's drag at once (mitcad#838).
  def.dragMotion = moveDragMotion;
  // Rotate's ring about the axis the model turns about (mitcad#838); Free
  // Move's handles at the Pivot Point the model resolved (mitcad#4926).
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    keepRotateBasis(report, state);
    return keepFreePivot(report, state);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("%1 %2 %3 (%4)")
        .arg(state.checked(QStringLiteral("copy")) ? QStringLiteral("Copied") : QStringLiteral("Moved"))
        .arg(state.items(movedKey(state)).size())
        .arg(state.choice(QStringLiteral("move_type")), label(kMoveTypes, state.choice(QStringLiteral("type"))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Pose Component (mitcad#3494, GitHub mitcad/Mitcad#1184; reference/assemblies.md,
// "Assembly Pose"): Move/Copy's panel, handles and preview on components,
// and OK poses them for the session where the Move would put them
// (`pose_by_move`, whose preview is the Move's): no timeline feature, no
// undo step. Their Assembly Pose turns on.

CommandDef poseCommand(const CommandContext& context) {
  CommandDef def = moveCommand(context);
  def.id = QStringLiteral("assemble.pose");
  def.name = QObject::tr("Pose Component");
  def.icon = QStringLiteral("pose-component");
  def.tooltip = QObject::tr("Moves components for this session only, without a timeline feature");
  def.shortcut = QKeySequence();
  def.keywords = {QStringLiteral("assembly pose"), QStringLiteral("stage"), QStringLiteral("position")};
  // It edits no feature: a Move is Move/Copy's.
  def.featureType.clear();
  def.editsAlso.clear();
  // It poses components, empty ones too (mitcad#7371): not enabled by curve
  // features alone, and not offered at the top of a curve feature's menu, as
  // Move/Copy is (mitcad#4332).
  def.enabled = [&context] { return hasBodies(context) || hasOccurrences(context); };
  def.offeredAtTop = [offered = def.offeredAtTop](const Selection& selection) {
    return std::none_of(selection.begin(), selection.end(),
                        [](const SelectionItem& item) { return isFeatureCurve(item); }) &&
           offered && offered(selection);
  };
  // The Move's command, sent as a pose: its preview, and OK.
  def.addOptions = [](QJsonObject& command, const CommandState& state) {
    moveAddOptions(command, state);
    command.insert(QStringLiteral("cmd"), QStringLiteral("pose_by_move"));
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Posed %1 (%2)")
        .arg(state.items(movedKey(state)).size())
        .arg(label(kMoveTypes, state.choice(QStringLiteral("type"))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Move Face (mitcad#531; reference/face-features.md, "move_face")

namespace {

const Choices kMoveFaceTypes = {{QStringLiteral("free"), QStringLiteral("Free Move")},
                                {QStringLiteral("translate"), QStringLiteral("Translate")},
                                {QStringLiteral("along"), QStringLiteral("Translate Along")},
                                {QStringLiteral("rotate"), QStringLiteral("Rotate")},
                                {QStringLiteral("point_to_point"), QStringLiteral("Point to Point")},
                                {QStringLiteral("point_to_position"), QStringLiteral("Point to Position")},
                                {QStringLiteral("to_object"), QStringLiteral("To Object")}};

// Move Face's To Object (mitcad#2548): the faces along their normal up to
// a picked object, the model's `to_object` (objectOf's object).
const QString kToObject = QStringLiteral("to_object");

bool movesToObject(const CommandState& state) { return state.choice(QStringLiteral("type")) == kToObject; }

// The object input: a plane, a flat face, a body, a point (a vertex, a
// sketch or construction point) or a straight line, as an extent's object,
// without the extent's Extend and Body Extent choices (a face stands for
// its plane; a body for its first flat face in front of the faces).
InputDef moveFaceObjectInput() {
  return objectInputs(QString(), movesToObject, true)
      .first()
      .withTooltip(QObject::tr("A flat face, plane, vertex, point, line or body: the faces move along their "
                               "normal to its level"));
}

// A definition's faces as items of its body.
Selection movedFacesOf(const QJsonObject& feature, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
    items.append(itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                    {QStringLiteral("face"), face}},
                        context));
  }
  return items;
}

// The motion as the panel has it, its values as numbers (mm, radians),
// for the summary; empty while it is not complete.
QJsonObject shownMotion(const CommandState& state, const CommandContext& context) {
  if (movesToObject(state)) {
    if (state.items(QStringLiteral("object")).isEmpty()) {
      return QJsonObject();
    }
    return {{QStringLiteral("type"), kToObject}, {QStringLiteral("object"), objectOf(state, QString())}};
  }
  Built error;
  QJsonObject transform = transformOf(state, context, error);
  if (!error.error.isEmpty()) {
    return QJsonObject();
  }
  const QString type = str(transform, "type");
  const auto set = [&transform, &state](const char* slot, const char* input) {
    transform.insert(QLatin1String(slot), state.value(QLatin1String(input)));
  };
  if (type == QStringLiteral("translate_xyz")) {
    set("x", "x");
    set("y", "y");
    set("z", "z");
  } else if (type == kFreeValues) {
    // Free Move's distances and angles (mitcad#4583).
    for (const FreeValueField& field : kFreeValueFields) {
      set(field.slot, field.input);
    }
  } else if (type == QStringLiteral("translate_along")) {
    set("distance", "distance");
  } else if (type == QStringLiteral("rotate")) {
    set("angle", "angle");
  } else if (type == QStringLiteral("point_to_position")) {
    set("x", "px");
    set("y", "py");
    set("z", "pz");
  }
  return transform;
}

QString shownSummary(const CommandState& state, const CommandContext& context) {
  const Selection& faces = state.items(QStringLiteral("faces"));
  const QJsonObject motion = shownMotion(state, context);
  if (faces.isEmpty() || motion.isEmpty()) {
    return QString();
  }
  const QString body = context.bodyName(faces.first().owner);
  return moveFaceSummary(QObject::tr("Move Face"), static_cast<int>(faces.size()),
                         body.isEmpty() ? faces.first().owner : body, motion);
}

} // namespace

CommandDef moveFaceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.move_face");
  def.name = QObject::tr("Move Face");
  def.icon = QStringLiteral("move-face");
  def.tooltip = QObject::tr("Moves faces of a body rigidly; the faces around extend or shorten to follow");
  def.keywords = {QStringLiteral("move face"), QStringLiteral("tilt face"), QStringLiteral("rotate face"),
                  QStringLiteral("push"), QStringLiteral("translate"), QStringLiteral("modify")};
  def.featureType = QStringLiteral("move_face");
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("Faces of one body; they move together"))
          .withOnChange(seeNewMoveAtPicks),
  };
  // The motion, as Move/Copy's, with Translate Along, and To Object
  // (mitcad#2548).
  def.inputs << motionInputs(kMoveFaceTypes, true) << moveFaceObjectInput() << pivotInput()
             << moveComponentInputs();
  def.enabled = [&context] { return hasBodies(context); };
  def.init = [](CommandState& state, const CommandContext& context) { initMoveComponent(state, context); };
  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    const Selection& faces = state.items(QStringLiteral("faces"));
    const QString body = oneBody(faces, result, QStringLiteral("faces"));
    if (body.isEmpty()) {
      return result;
    }
    if (movesToObject(state)) {
      // Up to the object: no motion of its own (the model's `to_object`).
      if (state.items(QStringLiteral("object")).isEmpty()) {
        return Built::failure(QObject::tr("Select the object the faces move up to."), QStringLiteral("object"));
      }
      result.def = {{QStringLiteral("type"), QStringLiteral("move_face")},
                    {QStringLiteral("body"), body},
                    {QStringLiteral("faces"), names(faces, SelectKind::Face)},
                    {kToObject, objectOf(state, QString())}};
      addMoveContext(result.def, state);
      return result;
    }
    const QJsonObject transform = transformOf(state, context, result);
    if (!result.error.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("move_face")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("faces"), names(faces, SelectKind::Face)},
                  {QStringLiteral("transform"), transform}};
    addMoveContext(result.def, state);
    return result;
  };
  // An edit (made here or by the .f3d import) opens with its faces first:
  // a free move turns about their middle.
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString at = loadMoveComponent(feature, state, context);
    Selection faces = movedFacesOf(feature, context);
    if (!at.isEmpty()) {
      for (SelectionItem& face : faces) {
        face.occurrence = at;
      }
    }
    state.setItems(QStringLiteral("faces"), faces);
    if (feature.contains(kToObject)) {
      state.setChoice(QStringLiteral("type"), kToObject);
      loadObject(feature.value(kToObject).toObject(), state, QString(), context);
      return;
    }
    loadTransform(feature.value(QStringLiteral("transform")).toObject(), state, feature, context);
  };
  // A free move's handles where the feature finds the faces (mitcad#1583).
  def.rolledBack = splitFreeMoveRolledBack;
  def.canEdit = [&context](const QJsonObject& feature) {
    if (feature.contains(kToObject)) {
      return objectShowable(feature.value(kToObject).toObject(), context);
    }
    return transformEditable(feature.value(QStringLiteral("transform")).toObject(), context, true);
  };
  // Rotate's ring, and so the angle a drag of it gives, about the axis the
  // model turns the faces about (the preview's `motion`), as Move/Copy's
  // (mitcad#854). No provisional drag motion: the faces' body is not moved
  // rigidly (the faces around extend or shorten), so a drag shows the
  // exact previews.
  def.previewReported = keepRotateBasis;
  // Under the inputs after a preview: what moves and how.
  def.note = [](const CommandState& state, const CommandContext& context) { return shownSummary(state, context); };
  def.describe = [](const CommandState& state, const CommandContext& context) {
    return QStringLiteral("Moved faces: %1").arg(shownSummary(state, context));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Align

CommandDef alignCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.align");
  def.name = QObject::tr("Align");
  def.icon = QStringLiteral("align");
  def.tooltip = QObject::tr("Moves bodies so that a point, axis or plane of them meets another");
  def.featureType = QStringLiteral("align");
  const SelectFilter kinds = kPointKinds | kAxisKinds | kPlaneKinds;
  const auto fits = [](const SelectionItem& item) { return isPointLike(item) || isAxial(item) || isPlanar(item); };
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Objects"), SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("The bodies that move")),
      selectionInput(QStringLiteral("from"), QObject::tr("From"), kinds, 1, 1)
          .withTooltip(QObject::tr("A point, an axis or a plane of what moves"))
          .withAccepts(fits),
      selectionInput(QStringLiteral("to"), QObject::tr("To"), kinds, 1, 1)
          .withTooltip(QObject::tr("Where it goes"))
          .withAccepts(fits),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Turns about the target's axis or normal")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    result.def = {{QStringLiteral("type"), QStringLiteral("align")},
                  {QStringLiteral("bodies"), bodyUids(state.items(QStringLiteral("bodies")))},
                  {QStringLiteral("from"), alignRef(state.items(QStringLiteral("from")).first())},
                  {QStringLiteral("to"), alignRef(state.items(QStringLiteral("to")).first())}};
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    if (nonZero(state, QStringLiteral("angle"))) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(feature.value(QStringLiteral("bodies")).toArray()));
    state.setItems(QStringLiteral("from"), {alignItem(feature.value(QStringLiteral("from")).toObject(), context)});
    state.setItems(QStringLiteral("to"), {alignItem(feature.value(QStringLiteral("to")).toObject(), context)});
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    loadValue(state, QStringLiteral("angle"), feature.value(QStringLiteral("angle")), feature, context);
  };
  def.canEdit = [&context](const QJsonObject& feature) {
    return alignItem(feature.value(QStringLiteral("from")).toObject(), context).isValid() &&
           alignItem(feature.value(QStringLiteral("to")).toObject(), context).isValid();
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Aligned %1 body(ies)").arg(state.items(QStringLiteral("bodies")).size());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Scale

CommandDef scaleCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.scale");
  def.name = QObject::tr("Scale");
  def.icon = QStringLiteral("scale");
  def.tooltip = QObject::tr("Scales bodies about a point, evenly or along X, Y and Z");
  def.keywords = {QStringLiteral("resize"), QStringLiteral("enlarge")};
  def.featureType = QStringLiteral("scale");
  const auto uniform = choiceIs(QStringLiteral("scale_type"), QStringLiteral("uniform"));
  const auto other = [uniform](const CommandState& s) { return !uniform(s); };
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Entities"), SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("The bodies to scale")),
      selectionInput(QStringLiteral("point"), QObject::tr("Point"), kPointKinds, 1, 1)
          .withTooltip(QObject::tr("The point that stays; the origin at first")),
      choiceInput(QStringLiteral("scale_type"), QObject::tr("Scale Type"),
                  {{QStringLiteral("uniform"), QStringLiteral("Uniform")},
                   {QStringLiteral("non_uniform"), QStringLiteral("Non Uniform")}},
                  QStringLiteral("uniform"))
          .withTooltip(QObject::tr("Uniform: one factor in every direction; Non Uniform: a factor each along X, Y "
                                   "and Z")),
      valueInput(QStringLiteral("factor"), QObject::tr("Scale Factor"), ValueKind::Unitless, QStringLiteral("2"))
          .withTooltip(QObject::tr("Greater than 1 enlarges, less than 1 shrinks"))
          .withVisible(uniform),
      valueInput(QStringLiteral("x"), QObject::tr("X Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The factor along the X axis; 1: unchanged"))
          .withVisible(other),
      valueInput(QStringLiteral("y"), QObject::tr("Y Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The factor along the Y axis; 1: unchanged"))
          .withVisible(other),
      valueInput(QStringLiteral("z"), QObject::tr("Z Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The factor along the Z axis; 1: unchanged"))
          .withVisible(other),
  };
  def.init = [](CommandState& state, const CommandContext&) {
    if (state.items(QStringLiteral("point")).isEmpty()) {
      state.setItems(QStringLiteral("point"), {{SelectKind::Point, QStringLiteral("origin"), QString(), QStringLiteral("point")}});
    }
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    QJsonObject scale{{QStringLiteral("type"), state.choice(QStringLiteral("scale_type"))}};
    if (state.choice(QStringLiteral("scale_type")) == QStringLiteral("uniform")) {
      scale.insert(QStringLiteral("factor"), state.expression(QStringLiteral("factor")));
    } else {
      for (const char* axis : {"x", "y", "z"}) {
        scale.insert(QLatin1String(axis), state.expression(QString::fromLatin1(axis)));
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("scale")},
                  {QStringLiteral("bodies"), bodyUids(state.items(QStringLiteral("bodies")))},
                  {QStringLiteral("point"), state.items(QStringLiteral("point")).first().reference()},
                  {QStringLiteral("scale"), scale}};
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(feature.value(QStringLiteral("bodies")).toArray()));
    state.setItems(QStringLiteral("point"), {itemOf(feature.value(QStringLiteral("point")), context)});
    const QJsonObject scale = feature.value(QStringLiteral("scale")).toObject();
    state.setChoice(QStringLiteral("scale_type"), str(scale, "type"));
    loadCount(state, QStringLiteral("factor"), scale.value(QStringLiteral("factor")), feature, context);
    for (const char* axis : {"x", "y", "z"}) {
      if (scale.contains(QLatin1String(axis))) {
        loadCount(state, QString::fromLatin1(axis), scale.value(QLatin1String(axis)), feature, context);
      }
    }
  };
  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(QStringLiteral("point")), context);
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Scaled %1 body(ies)").arg(state.items(QStringLiteral("bodies")).size());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Combine

namespace {

// The walls a cut leaves in sheet metal (mitcad#3176) into the definition: a
// cut in a design with sheet metal writes its choice, one saved before the
// choice keeps leaving it out until another is chosen.
void combineSheetWalls(const CommandState& state, QJsonObject& def) {
  const QString walls = state.choice(QStringLiteral("sheet_walls"));
  if (combineCuts(state) && state.checked(QStringLiteral("design_has_sheets")) && !walls.isEmpty() &&
      walls != kCombineWallsBends) {
    def.insert(QStringLiteral("sheet_walls"), walls);
  }
}

Built combineScopeCut(const CommandState& state, const QJsonObject& scope);

// A cut across the components of an assembly (mitcad#3176): no target body,
// the scope of the Affected components in the combine's component, seen at
// its first shown occurrence (combineScopeCut).
Built combineScopedBuild(const CommandState& state, const CommandContext& model) {
  QJsonObject scope = state.object(QStringLiteral("cut_scope"));
  QJsonObject context = scope.value(QStringLiteral("context")).toObject();
  const QString component = context.value(QStringLiteral("component")).toString(QStringLiteral("C0"));
  if (state.checked(QStringLiteral("cut_context_from_profile")) && component != QStringLiteral("C0") &&
      context.value(QStringLiteral("occurrence")).toString().isEmpty()) {
    try {
      context.insert(QStringLiteral("occurrence"),
                     seenOccurrencePath(model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}}),
                                        component));
    } catch (const std::exception&) {
    }
    scope.insert(QStringLiteral("context"), context);
  }
  scope.remove(QStringLiteral("initialize_on_cut"));
  return combineScopeCut(state, scope);
}

// A cut of the Target Bodies picked one by one (mitcad#3230): an explicit
// scope in the combine's component (an edited one's, else the active one)
// that includes the occurrences of the picked bodies and names them. Its
// context is where a picked body of its own component was picked, else an
// edited cut's stored one, else where the component is seen; its own bodies
// are cut in its definition, so they are named there. The frames of the
// occurrences an edited cut machines stay as they were (mitcad#2131).
Built combineBodiesBuild(const CommandState& state, const CommandContext& model) {
  QJsonObject components;
  try {
    components = model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  } catch (const std::exception&) {
  }
  QString component = state.object(QStringLiteral("cut_owner")).value(QStringLiteral("component")).toString();
  if (component.isEmpty()) {
    component = components.value(QStringLiteral("active")).toString(QStringLiteral("C0"));
  }
  if (component.isEmpty()) {
    component = QStringLiteral("C0");
  }
  const Selection& picked = state.items(QStringLiteral("target_bodies"));
  const Selection& tools = state.items(QStringLiteral("tools"));
  QStringList pickedComponents;
  QString here;
  bool own = false;
  for (const SelectionItem& item : picked) {
    for (const SelectionItem& tool : tools) {
      if (tool.owner == item.owner) {
        return Built::failure(QObject::tr("A target body cannot be a tool too."), QStringLiteral("tools"));
      }
    }
    const QString owner = occurrenceComponent(item.occurrence, model);
    if (owner.isEmpty()) {
      return Built::failure(QObject::tr("A target body is no longer placed in the design. Pick it again."),
                            QStringLiteral("target_bodies"));
    }
    pickedComponents << owner;
    if (!own && owner == component) {
      here = item.occurrence;
      own = true;
    }
  }
  if (!own) {
    here = cutContextPath(components, component,
                          str(state.object(QStringLiteral("cut_scope")).value(QStringLiteral("context")).toObject(),
                              "occurrence"));
  }
  QJsonArray included;
  QJsonArray bodies;
  for (qsizetype i = 0; i < picked.size(); ++i) {
    const QString& owner = pickedComponents.at(i);
    const QString occurrence = owner == component ? here : picked.at(i).occurrence;
    const QJsonObject target{{QStringLiteral("component"), owner}, {QStringLiteral("occurrence"), occurrence}};
    if (!included.contains(target)) {
      included.append(target);
    }
    QJsonObject body = target;
    body.insert(QStringLiteral("body"), picked.at(i).owner);
    if (!bodies.contains(body)) {
      bodies.append(body);
    }
  }
  QJsonObject scope{{QStringLiteral("context"),
                     QJsonObject{{QStringLiteral("component"), component}, {QStringLiteral("occurrence"), here}}},
                    {QStringLiteral("targets"), QJsonObject{{QStringLiteral("type"), QStringLiteral("explicit")},
                                                            {QStringLiteral("included"), included},
                                                            {QStringLiteral("bodies"), bodies}}}};
  QJsonArray frames;
  for (const QJsonValue& value :
       state.object(QStringLiteral("combine_frames")).value(QStringLiteral("frames")).toArray()) {
    const QJsonObject frame = value.toObject();
    const QJsonObject target{{QStringLiteral("component"), frame.value(QStringLiteral("component"))},
                             {QStringLiteral("occurrence"), frame.value(QStringLiteral("occurrence"))}};
    if (included.contains(target)) {
      frames.append(frame);
    }
  }
  if (!frames.isEmpty()) {
    scope.insert(QStringLiteral("frames"), frames);
  }
  return combineScopeCut(state, scope);
}

// A cut with its targets in `scope` (mitcad#3176, mitcad#3230): no target
// body; a tool picked in another occurrence than the scope's context read
// there, as a tool of a one-body combine is.
Built combineScopeCut(const CommandState& state, const QJsonObject& scope) {
  Built result;
  const QString here =
      scope.value(QStringLiteral("context")).toObject().value(QStringLiteral("occurrence")).toString();
  QJsonArray tools;
  for (const SelectionItem& tool : state.items(QStringLiteral("tools"))) {
    if (tool.occurrence != here) {
      QJsonObject entry{{QStringLiteral("body"), tool.owner}, {QStringLiteral("occurrence"), tool.occurrence}};
      if (!here.isEmpty()) {
        entry.insert(QStringLiteral("context"), here);
      }
      tools.append(entry);
    } else {
      tools.append(tool.owner);
    }
  }
  result.def = {{QStringLiteral("type"), QStringLiteral("combine")},
                {QStringLiteral("tools"), tools},
                {QStringLiteral("operation"), QStringLiteral("cut")},
                {QStringLiteral("cut_scope"), scope}};
  if (state.checked(QStringLiteral("keep_tools"))) {
    result.def.insert(QStringLiteral("keep_tools"), true);
  }
  if (state.checked(QStringLiteral("keep_appearances"))) {
    result.def.insert(QStringLiteral("keep_appearances"), true);
  }
  if (nonZero(state, QStringLiteral("clearance"))) {
    result.def.insert(QStringLiteral("clearance"), state.expression(QStringLiteral("clearance")));
  }
  combineSheetWalls(state, result.def);
  return result;
}

} // namespace

CommandDef combineCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.combine");
  def.name = QObject::tr("Combine");
  def.icon = QStringLiteral("combine");
  def.tooltip = QObject::tr("Joins, cuts or intersects bodies with a target body");
  def.keywords = {QStringLiteral("boolean"), QStringLiteral("union"), QStringLiteral("subtract")};
  def.featureType = QStringLiteral("combine");
  // A pick per occurrence: two screws of one part are two tools, listed by
  // their occurrences (mitcad#544).
  InputDef toolsInput = selectionInput(QStringLiteral("tools"), QObject::tr("Tool Bodies"), SelectKind::Body, 1, 0);
  toolsInput.tooltip = QObject::tr("The bodies joined to, cut from or intersected with the target");
  toolsInput.withoutMeshes();
  toolsInput.itemsText = combineToolsText;
  // A consumed tool leaves every occurrence of its component in the
  // preview: while Tool Bodies is active its other occurrences stay drawn
  // as tools to pick there too, and the panel says where it goes
  // (mitcad#561).
  toolsInput.withToolOverlays();
  // A cut's Target Bodies (mitcad#3230): picked one by one in any
  // occurrence, two occurrences of one component two targets, named with
  // their occurrences.
  InputDef targetBodies =
      selectionInput(QStringLiteral("target_bodies"), QObject::tr("Target Bodies"), SelectKind::Body, 1, 0);
  targetBodies.tooltip = QObject::tr("The bodies the tools cut, picked one by one in any component");
  targetBodies.withoutMeshes().withVisible(combinePicksBodies);
  targetBodies.itemsText = combineTargetsText;
  def.inputs = {
      selectionInput(QStringLiteral("target"), QObject::tr("Target Body"), SelectKind::Body, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The body that keeps the result"))
          .withVisible([](const CommandState& state) { return !combineScoped(state) && !combinePicksBodies(state); }),
      targetBodies,
      toolsInput,
      choiceInput(QStringLiteral("operation"), QObject::tr("Operation"),
                  {{QStringLiteral("join"), QStringLiteral("Join")},
                   {QStringLiteral("cut"), QStringLiteral("Cut")},
                   {QStringLiteral("intersect"), QStringLiteral("Intersect")}},
                  QStringLiteral("join"))
          .withTooltip(QObject::tr("Join: adds the tools; Cut: removes them; Intersect: keeps the volume solid bodies share")),
      // A cut across the components of an assembly (mitcad#3176).
      // Bodies (mitcad#3230) wherever the row is; Components in an
      // assembly. Bodies starts from the one Target Body picked.
      choiceInput(QStringLiteral("targets"), QObject::tr("Targets"), kCombineTargets, QStringLiteral("body"))
          .withTooltip(QObject::tr("One body, bodies picked one by one, or the components the tools reach, each "
                                   "cut where it is"))
          .withChoiceOffered([](const CommandState& state, const QString& targets) {
            return targets != QStringLiteral("components") || state.checked(QStringLiteral("combine_assembly"));
          })
          .withVisible(combineTargetsOffered)
          .withOnChange([](CommandState& state, const CommandContext&) {
            if (state.choice(QStringLiteral("targets")) == QStringLiteral("bodies") &&
                state.items(QStringLiteral("target_bodies")).isEmpty()) {
              state.setItems(QStringLiteral("target_bodies"), state.items(QStringLiteral("target")));
            }
          }),
      checkInput(QStringLiteral("new_component"), QObject::tr("New Component"), false)
          .withTooltip(QObject::tr("The result goes into a new component"))
          .withVisible([](const CommandState& state) { return !combineScoped(state) && !combinePicksBodies(state); }),
      checkInput(QStringLiteral("keep_tools"), QObject::tr("Keep Tools"), false)
          .withTooltip(QObject::tr("The tool bodies stay after the combine; off: they go")),
      // The faces the tools leave in the result show the tools' looks
      // (mitcad#5759), whether the tools stay or go; off: the target's.
      checkInput(QStringLiteral("keep_appearances"), QObject::tr("Keep Appearances"), false)
          .withTooltip(QObject::tr("Faces the tools leave in the result keep the tools' appearances; off: the "
                                   "target's")),
      // A cut's gap around the tools (mitcad#2928): grown copies of them
      // cut, the tools stay as they are; 0 cuts with the tools as they are.
      valueInput(QStringLiteral("clearance"), QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The gap the cut leaves around the tool bodies on every side"))
          .withStepMinimum(0.0)
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("operation")) == QStringLiteral("cut");
          }),
      // The walls a cut leaves in sheet metal (mitcad#3176, as an Extrude
      // cut's): square to each sheet's faces (a new cut's default), or the
      // tools' own; a cut saved before the choice keeps leaving it out.
      choiceInput(QStringLiteral("sheet_walls"), QObject::tr("Sheet Walls"), kCombineSheetWalls,
                  QStringLiteral("square"))
          .withTooltip(QObject::tr("Walls square to the sheet's faces, keeping its Flat Pattern, or the tools' own "
                                   "walls"))
          .withChoiceOffered([](const CommandState& state, const QString& walls) {
            return walls != kCombineWallsBends || state.checked(QStringLiteral("sheet_walls_saved_before"));
          })
          .withVisible([](const CommandState& state) {
            return combineCuts(state) && state.checked(QStringLiteral("design_has_sheets"));
          }),
  };
  // Across components: the Affected components list of an Extrude cut.
  def.inputs.append(cutTargetsInput(combineScoped));
  def.enabled = [&context] { return context.queryArray(QStringLiteral("bodies")).size() > 1; };
  def.init = [](CommandState& state, const CommandContext& model) {
    combineContext(state, model);
    // A new cut's automatic scope in the active component, and what the
    // view hides now (mitcad#475): hidden targets start unchecked.
    if (state.checked(QStringLiteral("combine_assembly"))) {
      initializeCutScope(state, model);
    }
  };
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    return cutTargetsReported(report, state, combineScoped(state), QStringLiteral("Combine"));
  };
  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    if (combineScoped(state)) {
      return combineScopedBuild(state, model);
    }
    if (combinePicksBodies(state)) {
      return combineBodiesBuild(state, model);
    }
    const SelectionItem& targetItem = state.items(QStringLiteral("target")).first();
    const QString target = targetItem.owner;
    // A tool picked in another occurrence than the target (a body of
    // another component) is read where it was picked: a body in that
    // occurrence, once per occurrence (reference/solid-features.md, "combine", mitcad#104,
    // mitcad#544).
    QJsonArray tools;
    for (const SelectionItem& tool : state.items(QStringLiteral("tools"))) {
      if (tool.owner == target) {
        return Built::failure(QObject::tr("The target cannot be a tool too."), QStringLiteral("tools"));
      }
      if (tool.occurrence != targetItem.occurrence) {
        QJsonObject entry{{QStringLiteral("body"), tool.owner}, {QStringLiteral("occurrence"), tool.occurrence}};
        if (!targetItem.occurrence.isEmpty()) {
          entry.insert(QStringLiteral("context"), targetItem.occurrence);
        }
        tools.append(entry);
      } else {
        tools.append(tool.owner);
      }
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("combine")},
                  {QStringLiteral("target"), target},
                  {QStringLiteral("tools"), tools},
                  {QStringLiteral("operation"), state.choice(QStringLiteral("operation"))}};
    if (state.checked(QStringLiteral("keep_tools"))) {
      result.def.insert(QStringLiteral("keep_tools"), true);
    }
    if (state.checked(QStringLiteral("keep_appearances"))) {
      result.def.insert(QStringLiteral("keep_appearances"), true);
    }
    if (state.checked(QStringLiteral("new_component"))) {
      result.def.insert(QStringLiteral("new_component"), true);
    }
    // Only a cut takes a clearance; 0 makes no parameter (mitcad#2928).
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
        nonZero(state, QStringLiteral("clearance"))) {
      result.def.insert(QStringLiteral("clearance"), state.expression(QStringLiteral("clearance")));
    }
    combineSheetWalls(state, result.def);
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // Tools in occurrences where they were picked, the target where they
    // see it; a plain id linked by tool_links as earlier versions wrote it
    // (mitcad#544).
    const QJsonObject links = feature.value(QStringLiteral("tool_links")).toObject();
    // A cut across components (mitcad#3176) has no target body.
    Selection target;
    if (feature.contains(QStringLiteral("target"))) {
      target = bodiesOf({feature.value(QStringLiteral("target"))});
    }
    // A cut with a scope sees its own tools at the scope's context.
    const QJsonObject storedScope = feature.value(QStringLiteral("cut_scope")).toObject();
    const QString storedHere =
        storedScope.value(QStringLiteral("context")).toObject().value(QStringLiteral("occurrence")).toString();
    Selection tools;
    QVector<qsizetype> beside; // the tools stored as plain ids, by place
    for (const QJsonValue& value : feature.value(QStringLiteral("tools")).toArray()) {
      SelectionItem tool{SelectKind::Body, value.toString(), QString(), QString()};
      QJsonObject link;
      bool linked = false;
      if (value.isObject()) {
        const QJsonObject entry = value.toObject();
        tool.owner = str(entry, "body");
        link = {{QStringLiteral("source"), str(entry, "occurrence")},
                {QStringLiteral("target"), str(entry, "context")}};
        linked = true;
      } else if (links.contains(tool.owner)) {
        link = links.value(tool.owner).toObject();
        linked = true;
      }
      if (linked) {
        tool.occurrence = str(link, "source");
        if (!target.isEmpty()) {
          target.first().occurrence = str(link, "target");
        }
      } else if (!storedScope.isEmpty()) {
        tool.occurrence = storedHere;
      } else {
        beside.append(tools.size());
      }
      tools.append(tool);
    }
    // A plain id is a body of the target's component: a tool where the
    // linked tools see the target, not at the component's first occurrence,
    // from which OK would link it to another place (mitcad#8058).
    if (!target.isEmpty()) {
      for (const qsizetype index : beside) {
        tools[index].occurrence = target.first().occurrence;
      }
    }
    state.setItems(QStringLiteral("target"), target);
    state.setItems(QStringLiteral("tools"), tools);
    state.setChoice(QStringLiteral("operation"), str(feature, "operation"));
    state.setChecked(QStringLiteral("keep_tools"), feature.value(QStringLiteral("keep_tools")).toBool());
    state.setChecked(QStringLiteral("keep_appearances"), feature.value(QStringLiteral("keep_appearances")).toBool());
    state.setChecked(QStringLiteral("new_component"), feature.value(QStringLiteral("new_component")).toBool());
    if (feature.contains(QStringLiteral("clearance"))) {
      loadValue(state, QStringLiteral("clearance"), feature.value(QStringLiteral("clearance")), feature, context);
    }
    // Its targets across components (mitcad#3176), kept as stored; and the
    // walls it chose in sheet metal, a cut saved before the choice as it
    // was (square in the bends only, the field left out).
    // A scope that names its bodies is the Target Bodies (mitcad#3230):
    // picked where they were, the frames of the occurrences it machines
    // kept for OK, and a new automatic scope behind Components in an
    // assembly.
    combineContext(state, context);
    const bool scoped = feature.contains(QStringLiteral("cut_scope"));
    const QJsonArray pickedBodies =
        storedScope.value(QStringLiteral("targets")).toObject().value(QStringLiteral("bodies")).toArray();
    const bool picksBodies = scoped && !pickedBodies.isEmpty();
    state.setObject(QStringLiteral("combine_frames"), {});
    if (scoped) {
      loadCutScope(feature, state, context, true);
      if (picksBodies) {
        Selection picked;
        for (const QJsonValue& value : pickedBodies) {
          const QJsonObject body = value.toObject();
          picked.append(SelectionItem{SelectKind::Body, str(body, "body"), QString(), QString(), str(body, "occurrence")});
        }
        state.setItems(QStringLiteral("target_bodies"), picked);
        state.setObject(QStringLiteral("combine_frames"),
                        {{QStringLiteral("frames"), storedScope.value(QStringLiteral("frames"))}});
        state.setChecked(QStringLiteral("combine_many_bodies"), true);
        if (state.checked(QStringLiteral("combine_assembly"))) {
          initializeCutScope(state, context);
        }
      } else {
        state.setChecked(QStringLiteral("combine_assembly"), true);
      }
    } else if (state.checked(QStringLiteral("combine_assembly"))) {
      initializeCutScope(state, context);
    }
    state.setChoice(QStringLiteral("targets"), picksBodies ? QStringLiteral("bodies")
                                               : scoped    ? QStringLiteral("components")
                                                           : QStringLiteral("body"));
    const bool stored = feature.contains(QStringLiteral("sheet_walls"));
    const bool savedBefore = !stored && str(feature, "operation") == QStringLiteral("cut");
    state.setChecked(QStringLiteral("design_has_sheets"), state.checked(QStringLiteral("design_has_sheets")) || stored);
    state.setChecked(QStringLiteral("sheet_walls_saved_before"), savedBefore);
    state.setChoice(QStringLiteral("sheet_walls"), stored        ? str(feature, "sheet_walls")
                                                   : savedBefore ? kCombineWallsBends
                                                                 : QStringLiteral("square"));
  };
  def.note = combineNote;
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added combine (%1) of %2 tool(s)")
        .arg(state.choice(QStringLiteral("operation")))
        .arg(state.items(QStringLiteral("tools")).size());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Clone Body (mitcad#3834, GitHub mitcad/Mitcad#1330; reference/solid-features.md,
// "clone_body"): Move/Copy's copy that does not move, at the timeline marker,
// made into a component of its own inside the body's component (the
// model's `clone_body`, one undo step). The clone follows the source's
// steps before the copy; later steps change the body they work on only.
// Bodies of the active component, as Create Copy takes them; another
// component's body is refused in words.

namespace {

// Why Clone Body does not take the body: empty when it does.
QString cloneRefusal(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Body) {
    return QString();
  }
  const QString owner = bodyComponent(item, context);
  if (owner.isEmpty() || owner == activeComponent(context)) {
    return QString();
  }
  QString why = QObject::tr("Clone Body clones only bodies of the active component, and this body belongs to "
                            "another component.");
  why += QLatin1Char(' ') + (activatable(owner, context)
                                 ? QObject::tr("To clone it, activate its component first (Activate Component).")
                                 : QObject::tr("Its component is linked from another file and changes only in "
                                               "that file."));
  return why;
}

} // namespace

CommandDef cloneBodyCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.clone_body");
  def.name = QObject::tr("Clone Body");
  def.icon = QStringLiteral("clone-body");
  def.tooltip = QObject::tr("Copies a body into a new component; earlier steps change both");
  def.keywords = {QStringLiteral("copy"), QStringLiteral("duplicate"), QStringLiteral("component"),
                  QStringLiteral("branch"), QStringLiteral("derive")};
  def.modelCommand = true;
  def.inputs = {
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The body to clone, as the timeline leaves it at the marker"))
          .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Body); },
                        [&context](const SelectionItem& item, const CommandState&) {
                          return cloneRefusal(item, context).isEmpty();
                        })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState&) {
            return cloneRefusal(item, context);
          }),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& bodies = state.items(QStringLiteral("body"));
    if (bodies.isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("commands"),
                   QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("clone_body")},
                                          {QStringLiteral("body"), bodies.first().owner}}}},
                  {QStringLiteral("label"), QStringLiteral("Clone Body")}};
    return result;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const Selection& bodies = state.items(QStringLiteral("body"));
    return QStringLiteral("Cloned %1").arg(bodies.isEmpty() ? QString() : bodies.first().owner);
  };
  return def;
}

} // namespace mitcad::cmd
