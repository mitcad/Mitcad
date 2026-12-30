// SPDX-License-Identifier: MIT
// Piping (mitcad#7161; app/command-notes/piping.md). The panel keeps no rules
// of its own: every change of a choice, a pick or a value asks the model
// (`build_piping_choices`) what is possible and what the choices come to, and
// the answer, kept in the state, is what the inputs offer, the preview draws
// and Place gives back (`build_piping`). `inspect` reads only that answer, so
// it may run on the model's worker.
#include "BuildPipingCommand.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMessageBox>
#include <QObject>
#include <QPointer>
#include <QStringList>
#include <QWidget>
#include <QtLogging>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildModel.hpp"
#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CloudLibraryData.hpp"
#include "../cloud/PipingLibraries.hpp"
#include "../files/Libraries.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/TestSync.hpp"
#include "../library/MountFrames.hpp"
#include "../library/PlacedLooks.hpp"
#include "../mcp/LogNames.hpp"
#include "ActivePlace.hpp"
#include "CommandSupport.hpp"

namespace mitcad {
namespace {

constexpr double kPi = 3.14159265358979323846;

// --- The inputs

const QString kMaterial = QStringLiteral("material");
const QString kJoint = QStringLiteral("joint");
const QString kShape = QStringLiteral("shape");
const QString kOtherEnd = QStringLiteral("other_end");
const QString kConnectTo = QStringLiteral("connect_to");
const QString kSize = QStringLiteral("size");
const QString kComponent = QStringLiteral("component");
const QString kSupplier = QStringLiteral("supplier");
const QString kStandard = QStringLiteral("standard");
const QString kConnectedEnd = QStringLiteral("connected_end");
// The same with two ends: the button that turns the component round.
const QString kTurnEnds = QStringLiteral("turn_ends");
const QString kRotate = QStringLiteral("rotate");
const QString kDepth = QStringLiteral("depth");
const QString kAllowedAngle = QStringLiteral("allowed_angle");
const QString kLength = QStringLiteral("length");
const QString kTo = QStringLiteral("to");
const QString kFlangeSet = QStringLiteral("flange_set");
const QString kWeldSeam = QStringLiteral("weld_seam");
const QString kModeledThreads = QStringLiteral("modeled_threads");
// A hidden input: a library's download began or ended (getLibrary).
const QString kFetched = QStringLiteral("fetched");
// The component's other options, by their place in the answer; a library's
// component has a few at most (a wall, a pressure class, a second size).
constexpr int kOptions = 8;
QString optionKey(int index) { return QStringLiteral("option_%1").arg(index); }

// --- What the state keeps beside them

// The model's last answer (`build_piping_choices`).
const QString kAnswer = QStringLiteral("piping_answer");
// Why it could not be asked or refused to answer ({text}), in words.
const QString kRefused = QStringLiteral("piping_refused");
// The design's pipe ends (`build_piping_ends`: {ends}).
const QString kEnds = QStringLiteral("piping_ends");
// The active component ({path, name}: its path from the root).
const QString kActive = QStringLiteral("piping_active");
// The component edited ({occurrence: from the active component, path: from
// the root}); none while placing.
const QString kEditing = QStringLiteral("piping_editing");
// The choice placed last at no end ({choice}): the next copy is not drawn
// over it until a place is picked or a choice changes, as Place Component's.
const QString kPlacedWith = QStringLiteral("piping_placed_with");
// Whether a choice was changed in the panel since it opened ({yes}): the
// first component is drawn from then on.
const QString kTouched = QStringLiteral("piping_touched");
// The length typed before To took over ({text}).
const QString kLengthKept = QStringLiteral("piping_length_kept");
// What the depth's field was last ({kind}): a depth typed for one way of
// joining says nothing for another.
const QString kDepthKind = QStringLiteral("piping_depth_kind");

const cmd::Choices kJoints = {
    {QStringLiteral("threaded"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Threaded"))},
    {QStringLiteral("press"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Press"))},
    {QStringLiteral("welded"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Welded"))},
    {QStringLiteral("flanged"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Flanged"))},
    {QStringLiteral("soldered"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Soldered"))},
    {QStringLiteral("compression"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Compression"))},
    {QStringLiteral("push_fit"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Push-fit"))},
    {QStringLiteral("glued"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Glued"))},
    {QStringLiteral("grooved"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Grooved"))},
};
const cmd::Choices kShapes = {
    {QStringLiteral("pipe"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Pipe"))},
    {QStringLiteral("elbow_90"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Elbow 90"))},
    {QStringLiteral("elbow_45"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Elbow 45"))},
    {QStringLiteral("tee"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Tee"))},
    {QStringLiteral("cross"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Cross"))},
    {QStringLiteral("reducer"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Reducer"))},
    {QStringLiteral("coupling"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Coupling"))},
    {QStringLiteral("nipple"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Nipple"))},
    {QStringLiteral("union"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Union"))},
    {QStringLiteral("cap"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Cap"))},
    {QStringLiteral("flange"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Flange"))},
};
const cmd::Choices kSides = {
    {QStringLiteral("inside"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Inside"))},
    {QStringLiteral("outside"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Outside"))},
};

// The icon rows' icons: "piping-shape-elbow-90" for elbow_90.
QHash<QString, QString> iconsOf(const QString& family, const cmd::Choices& choices) {
  QHash<QString, QString> icons;
  for (const auto& [value, label] : choices) {
    QString file = value;
    icons.insert(value, QStringLiteral("piping-%1-%2").arg(family, file.replace(QLatin1Char('_'), QLatin1Char('-'))));
  }
  return icons;
}

// The panel's own memory while the program runs.
struct Panel {
  PipingHooks hooks;
  DocumentHost* host = nullptr;
  // The choice placed last, in any design: the next panel starts from it.
  QJsonObject last;
  // The library being got for Place, in words (the busy mark beside Place).
  QString getting;
  // The looks of the component shown last, asked once for each choice of
  // options; `inspect` may run on the model's worker.
  std::mutex guard;
  QByteArray looksOf;
  QJsonArray looks;
};
using PanelPtr = std::shared_ptr<Panel>;

QJsonObject answerOf(const CommandState& state) { return state.object(kAnswer); }

QJsonObject part(const CommandState& state, const char* key) {
  return answerOf(state).value(QLatin1String(key)).toObject();
}

QStringList listOf(const CommandState& state, const char* key) {
  QStringList list;
  for (const QJsonValue& value : answerOf(state).value(QLatin1String(key)).toArray()) {
    list << value.toString();
  }
  return list;
}

bool editing(const CommandState& state) { return !state.object(kEditing).isEmpty(); }

// Whether it goes on something: a picked end, a hole, a face.
bool hasTarget(const CommandState& state) { return !part(state, "target").isEmpty(); }

bool isPipe(const CommandState& state) { return !part(state, "length").isEmpty(); }

QString rootPath(const CommandState& state, const QString& fromActive) {
  const QString active = str(state.object(kActive), "path");
  return active.isEmpty() ? fromActive : fromActive.isEmpty() ? active : active + QLatin1Char('/') + fromActive;
}

// --- The design's pipe ends

QJsonArray endsOf(const CommandState& state) {
  return state.object(kEnds).value(QStringLiteral("ends")).toArray();
}

void readEnds(CommandState& state, const CommandContext& context) {
  QJsonObject ends;
  try {
    ends = context.queryObject({{QStringLiteral("query"), QStringLiteral("build_piping_ends")}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Piping: the design's pipe ends are not known: %1")
                                .arg(logname::text(modelText(error)));
  }
  state.setObject(kEnds, ends);
}

// An end as a pick: its mount frame, a joint origin of its component, where
// the component stands.
SelectionItem itemOf(const CommandState& state, const QJsonObject& end) {
  SelectionItem item{SelectKind::Plane, str(end, "feature"), QString(), QStringLiteral("plane")};
  item.occurrence = rootPath(state, str(end, "occurrence"));
  return item;
}

// The end a pick is; empty for any other item.
QJsonObject endOf(const CommandState& state, const SelectionItem& item) {
  if (item.kind != SelectKind::Plane) {
    return {};
  }
  for (const QJsonValue& value : endsOf(state)) {
    const QJsonObject end = value.toObject();
    if (itemOf(state, end) == item) {
      return end;
    }
  }
  return {};
}

// Whether the item is of a placed piping component, which any click on it
// takes by its free end nearest the click.
bool ofPiping(const CommandState& state, const SelectionItem& item) {
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge) {
    return false;
  }
  for (const QJsonValue& value : endsOf(state)) {
    if (rootPath(state, str(value.toObject(), "occurrence")) == item.occurrence) {
      return true;
    }
  }
  return false;
}

QString endText(const QJsonObject& end) {
  return QStringLiteral("%1, %2").arg(str(end, "path_name"), mountFrameWords(str(end, "frame")));
}

QString pickText(const Selection& items, const CommandState& state, const CommandContext& context) {
  if (items.isEmpty()) {
    return {};
  }
  const QJsonObject end = endOf(state, items.first());
  return end.isEmpty() ? context.itemText(items.first()) : endText(end);
}

// A frame of the answer, in the design.
struct Frame {
  gp_Pnt origin;
  gp_Dir x{1, 0, 0};
  gp_Dir z{0, 0, 1};
};

std::optional<Frame> frameFrom(const QJsonObject& at) {
  const std::optional<gp_Pnt> origin = pointFrom(at.value(QStringLiteral("origin")));
  const gp_Vec x = vectorOf(at.value(QStringLiteral("x_axis")));
  const gp_Vec z = vectorOf(at.value(QStringLiteral("z_axis")));
  if (!origin || x.Magnitude() < 1e-9 || z.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  return Frame{*origin, gp_Dir(x), gp_Dir(z)};
}

// How far off the pipe's axis an end shown for To may lie, mm.
constexpr double kOnAxis = 0.01;

// How much a pipe that runs to an end may stand aslant in its joints, by the
// answer; 0 where the end has to be on the pipe's axis.
double allowedAngle(const CommandState& state) {
  return part(state, "allowed_angle").value(QStringLiteral("value")).toDouble();
}

// Whether a straight pipe from `from` can end at `at`: on its axis and
// facing it, or as far aside as the angle allowed in its joints lets it.
bool reaches(const Frame& from, const Frame& at, double allowed) {
  const gp_Vec way(from.origin, at.origin);
  const double along = way.Dot(gp_Vec(from.z));
  if (along <= kOnAxis) {
    return false;
  }
  if (allowed > 0.0) {
    return way.Angle(gp_Vec(from.z)) <= allowed + 1e-9 && way.Reversed().Angle(gp_Vec(at.z)) <= allowed + 1e-9;
  }
  const gp_Vec beside = way - gp_Vec(from.z) * along;
  return beside.Magnitude() <= kOnAxis && at.z.Dot(from.z) <= -1.0 + 1e-6;
}

// The ends a pick of `key` can be, by their places in the design's list:
// the free ones; for To those the pipe reaches. (A click on another end
// picks it too, and the card says how far aside it is.)
std::vector<int> offeredEnds(const CommandState& state, const QString& key) {
  std::vector<int> offered;
  const QJsonArray ends = endsOf(state);
  const std::optional<Frame> from = frameFrom(part(state, "at"));
  const QString own = str(state.object(kEditing), "occurrence");
  for (int i = 0; i < ends.size(); ++i) {
    const QJsonObject end = ends.at(i).toObject();
    const bool picked = !state.items(key).isEmpty() && itemOf(state, end) == state.items(key).first();
    if ((!end.value(QStringLiteral("free")).toBool() && !picked) ||
        (!own.isEmpty() && str(end, "occurrence") == own)) {
      continue;
    }
    if (key == kTo) {
      const std::optional<Frame> at = frameFrom(end.value(QStringLiteral("at")).toObject());
      if (!from || !at || !isPipe(state) || !reaches(*from, *at, allowedAngle(state))) {
        continue;
      }
    }
    offered.push_back(i);
  }
  return offered;
}

std::vector<Manipulator> endDots(const CommandState& state, const QString& key) {
  std::vector<Manipulator> dots;
  const QJsonArray ends = endsOf(state);
  for (const int index : offeredEnds(state, key)) {
    const QJsonObject end = ends.at(index).toObject();
    const std::optional<Frame> at = frameFrom(end.value(QStringLiteral("at")).toObject());
    if (!at) {
      continue;
    }
    Manipulator dot;
    dot.kind = Manipulator::Kind::Toggle;
    dot.origin = at->origin;
    dot.element = index;
    dot.on = !state.items(key).isEmpty() && itemOf(state, end) == state.items(key).first();
    dots.push_back(dot);
  }
  return dots;
}

std::optional<SelectionItem> dotItem(const CommandState& state, int element) {
  const QJsonArray ends = endsOf(state);
  if (element < 0 || element >= ends.size()) {
    return std::nullopt;
  }
  return itemOf(state, ends.at(element).toObject());
}

// --- What a pick is to the model

QJsonArray xyzJson(const gp_XYZ& xyz) { return QJsonArray{xyz.X(), xyz.Y(), xyz.Z()}; }

// Keeps where a pick was clicked and the way towards the viewer there: which
// end of a component, and which end of a hole.
void keepClick(const QString& key, const SelectionItem& item, CommandState& state, const CommandContext& context) {
  build::recordPick(key, item, state, context);
  const std::optional<gp_Pnt> point = item.at ? build::pickPoint(key, state, context) : std::nullopt;
  const std::optional<gp_Dir> toward = point ? context.towardViewer(*point) : std::nullopt;
  state.setObject(key + QStringLiteral("_toward"),
                  toward ? QJsonObject{{QStringLiteral("item"), item.logDescription()},
                                       {QStringLiteral("toward"), xyzJson(toward->XYZ())}}
                         : QJsonObject());
}

// `at` (or `to`) of build_piping for the input's pick; none without one, and
// with `problem` set when it is not in the active component.
std::optional<QJsonObject> atOf(const QString& key, const CommandState& state, const CommandContext& context,
                                QString& problem) {
  const Selection& items = state.items(key);
  if (items.isEmpty()) {
    return std::nullopt;
  }
  const SelectionItem& item = items.first();
  const cmd::Active active = cmd::activeOf(context);
  const std::optional<QString> path = cmd::pathFromActive(item, active);
  if (!path) {
    problem = QObject::tr("%1 is not in %2, where the component goes.").arg(context.itemText(item), active.name);
    return std::nullopt;
  }
  QJsonObject at{{QStringLiteral("occurrence"), *path}, {QStringLiteral("geometry"), item.reference()}};
  if (!endOf(state, item).isEmpty()) {
    return at; // the end itself, wherever it was clicked
  }
  const gp_Trsf back = active.world.Inverted();
  if (const std::optional<gp_Pnt> point = build::pickPoint(key, state, context)) {
    at.insert(QStringLiteral("point"), xyzJson(point->Transformed(back).XYZ()));
  }
  const QJsonObject kept = state.object(key + QStringLiteral("_toward"));
  if (str(kept, "item") == item.logDescription()) {
    const gp_Vec way = vectorOf(kept.value(QStringLiteral("toward"))).Transformed(back);
    if (way.Magnitude() > 1e-9) {
      at.insert(QStringLiteral("toward"), xyzJson(way.XYZ()));
    }
  }
  return at;
}

// Whether a value field holds something to give the model, which reads it
// (one set by the panel is not evaluated yet when the model is asked).
bool given(const CommandState& state, const QString& key) { return !state.text(key).trimmed().isEmpty(); }

bool offersFlangeSet(const CommandState& state) {
  return !editing(state) && str(part(state, "choice"), "shape") == QStringLiteral("flange");
}
bool offersWeld(const CommandState& state) {
  return !editing(state) && str(part(state, "choice"), "joint") == QStringLiteral("welded");
}

// A component without threads to model has null there.
bool offersThreads(const CommandState& state) {
  return answerOf(state).value(kModeledThreads).isBool();
}

// The fields of `build_piping` (an edit's: of `build_piping_edit`) as the
// panel stands.
QJsonObject fieldsOf(const CommandState& state, const CommandContext& context, QString& problem) {
  QJsonObject fields{{QStringLiteral("choice"), part(state, "choice")}};
  if (editing(state)) {
    fields.insert(QStringLiteral("occurrence"), str(state.object(kEditing), "occurrence"));
  } else {
    if (const std::optional<QJsonObject> at = atOf(kConnectTo, state, context, problem)) {
      fields.insert(QStringLiteral("at"), *at);
    }
    if (offersFlangeSet(state) && state.checked(kFlangeSet)) {
      fields.insert(QStringLiteral("flange_set"), true);
    }
    if (offersWeld(state) && state.checked(kWeldSeam)) {
      fields.insert(QStringLiteral("weld_seam"), true);
    }
  }
  fields.insert(kModeledThreads, state.checked(kModeledThreads));
  for (const QString& key : {kRotate, kDepth, kAllowedAngle}) {
    if (given(state, key)) {
      fields.insert(key, state.expression(key));
    }
  }
  if (const std::optional<QJsonObject> to = atOf(kTo, state, context, problem)) {
    fields.insert(kTo, *to);
  } else if (given(state, kLength)) {
    fields.insert(kLength, state.expression(kLength));
  }
  return fields;
}

// --- The choices

QString componentKey(const QJsonObject& component) {
  return str(component, "library") + QLatin1Char('|') + str(component, "component");
}

// The answer in the panel's inputs.
void show(CommandState& state) {
  const QJsonObject answer = answerOf(state);
  const QJsonObject choice = answer.value(QStringLiteral("choice")).toObject();
  for (const QString& key : {kMaterial, kJoint, kShape, kOtherEnd, kSize, kSupplier, kStandard, kConnectedEnd}) {
    state.setChoice(key, choice.value(key).toString());
  }
  const QJsonObject component = choice.value(kComponent).toObject();
  state.setChoice(kComponent, component.isEmpty() ? QString() : componentKey(component));
  const QJsonArray options = answer.value(QStringLiteral("options")).toArray();
  for (int i = 0; i < kOptions; ++i) {
    state.setChoice(optionKey(i), str(options.at(i).toObject(), "value"));
  }
  // A depth typed for one way of joining says nothing for another.
  const QString kind = str(part(state, "depth"), "kind");
  const QString before = str(state.object(kDepthKind), "kind");
  if (!kind.isEmpty() && kind != before) {
    if (!before.isEmpty() && !state.text(kDepth).isEmpty()) {
      state.setText(kDepth, QString());
      state.setExpression(kDepth, QString());
      state.setValue(kDepth, std::numeric_limits<double>::quiet_NaN());
    }
    state.setObject(kDepthKind, {{QStringLiteral("kind"), kind}});
  }
  if (!isPipe(state) && !state.items(kTo).isEmpty()) {
    state.setItems(kTo, {}); // an elbow runs to nothing
  }
}

// Asks the model what the choices come to and shows it. A refusal (a pick
// that is no end, a value it cannot read) keeps the last answer's lists.
void ask(CommandState& state, const CommandContext& context) {
  QString problem;
  QJsonObject request = fieldsOf(state, context, problem);
  request.insert(QStringLiteral("query"), QStringLiteral("build_piping_choices"));
  if (problem.isEmpty()) {
    try {
      const QJsonObject before = part(state, "choice");
      const QString depth = str(state.object(kDepthKind), "kind");
      state.setObject(kAnswer, context.queryObject(request));
      show(state);
      const QStringList moved = listOf(state, "moved");
      if (!moved.isEmpty() && !before.isEmpty()) {
        qInfo().noquote() << QStringLiteral("Piping: moved to the nearest possible: %1")
                                 .arg(moved.join(QStringLiteral(", ")));
      }
      if (request.contains(kDepth) && !depth.isEmpty() && !given(state, kDepth)) {
        // Asked with a depth of the way of joining before.
        QJsonObject again = request;
        again.remove(kDepth);
        again.insert(QStringLiteral("choice"), part(state, "choice"));
        state.setObject(kAnswer, context.queryObject(again));
      }
    } catch (const std::exception& error) {
      problem = errorText(error);
    }
  }
  state.setObject(kRefused, problem.isEmpty() ? QJsonObject() : QJsonObject{{QStringLiteral("text"), problem}});
}

QJsonArray withoutText(const QJsonArray& list, const QString& text) {
  QJsonArray left;
  for (const QJsonValue& value : list) {
    if (value.toString() != text) {
      left.append(value);
    }
  }
  return left;
}

// A choice changed by hand: the model is asked with it, and it stays when an
// end is clicked (`by_hand`).
void chosen(const QString& key, const QJsonValue& value, bool byHand, CommandState& state,
            const CommandContext& context) {
  QJsonObject answer = answerOf(state);
  QJsonObject choice = answer.value(QStringLiteral("choice")).toObject();
  choice.insert(key, value);
  if (byHand) {
    QJsonArray hand = choice.value(QStringLiteral("by_hand")).toArray();
    if (!hand.contains(QJsonValue(key))) {
      hand.append(key);
    }
    // A reducer turned round by hand takes the sizes it has that way, and a
    // size chosen after that turns it again.
    if (key == kConnectedEnd && str(part(state, "picked"), "shape") == QStringLiteral("reducer")) {
      hand = withoutText(hand, QStringLiteral("options"));
    }
    choice.insert(QStringLiteral("by_hand"), hand);
  }
  answer.insert(QStringLiteral("choice"), choice);
  state.setObject(kAnswer, answer);
  state.setObject(kTouched, {{QStringLiteral("yes"), true}});
  ask(state, context);
}

std::function<void(CommandState&, const CommandContext&)> onChoice(const QString& key, bool byHand = true) {
  return [key, byHand](CommandState& state, const CommandContext& context) {
    const QString value = state.choice(key);
    chosen(key, value.isEmpty() ? QJsonValue() : QJsonValue(value), byHand, state, context);
  };
}

cmd::Choices namesOf(const QStringList& names) {
  cmd::Choices choices;
  for (const QString& name : names) {
    choices.append({name, name});
  }
  return choices;
}

// The options of an icon row that the answer lets choose now, in the row's own
// order; every one while there is no answer to go by.
cmd::Choices possibleOf(const CommandState& state, const char* list, const cmd::Choices& all) {
  QStringList possible;
  for (const QJsonValue& value : answerOf(state).value(QLatin1String(list)).toArray()) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("possible")).toBool()) {
      possible << str(entry, "name");
    }
  }
  if (possible.isEmpty()) {
    return all;
  }
  cmd::Choices choices;
  for (const auto& option : all) {
    if (possible.contains(option.first)) {
      choices.append(option);
    }
  }
  return choices;
}

// --- The component's picture

QVector<build::Part> partsOf(const CommandState& state) {
  QVector<build::Part> parts;
  const QJsonObject picked = part(state, "picked");
  for (const QJsonValue& value : answerOf(state).value(QStringLiteral("components")).toArray()) {
    const QJsonObject entry = value.toObject();
    build::Part one;
    one.key = componentKey(entry);
    one.library = str(entry, "library");
    one.component = str(entry, "component");
    one.name = str(entry, "name");
    if (componentKey(picked) == one.key) {
      one.url = str(picked, "url");
      one.rev = str(picked, "rev");
    }
    parts.append(one);
  }
  return parts;
}

ChoiceTile componentTile(const Panel& panel, const CommandState& state) {
  ChoiceTile tile;
  for (const build::Part& one : partsOf(state)) {
    if (one.key == state.choice(kComponent)) {
      tile.title = one.name;
      tile.detail = one.library;
      if (panel.hooks.thumbnail && str(part(state, "picked"), "offered").isEmpty()) {
        tile.image = panel.hooks.thumbnail(one);
      }
    }
  }
  return tile;
}

// --- The preview

// Whether a component is drawn: not before anything is picked or chosen (the
// panel's opening reads no library's design), nor over the one just placed.
bool drawn(const CommandState& state) {
  if (editing(state) || hasTarget(state)) {
    return true;
  }
  return !state.object(kTouched).isEmpty() &&
         state.object(kPlacedWith).value(QStringLiteral("choice")).toObject() != part(state, "choice");
}

// Where the insert `insert` places the component in the design.
gp_Trsf insertedAt(const QJsonObject& insert, const CommandContext& context) {
  if (!insert.contains(QStringLiteral("mount"))) {
    return cmd::activeOf(context).world;
  }
  QJsonObject query = insert;
  query.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
  return trsfOf(context.queryObject(query).value(QStringLiteral("world")).toArray());
}

// The bodies in the component's own looks; none when the model does not say.
// `stands`: where the component is when `shape` is not where the insert
// places it.
std::vector<PlacedBody> bodiesInOwnLook(Panel& panel, const QJsonObject& insert, const TopoDS_Shape& shape,
                                        const std::optional<gp_Trsf>& stands, const CommandContext& context) {
  if (shape.IsNull()) {
    return {};
  }
  const QByteArray key = compactJson({{QStringLiteral("library"), insert.value(QStringLiteral("library"))},
                                      {QStringLiteral("parameters"), insert.value(QStringLiteral("parameters"))}});
  QJsonArray looks;
  {
    const std::lock_guard<std::mutex> lock(panel.guard);
    if (panel.looksOf == key) {
      looks = panel.looks;
    }
  }
  if (looks.isEmpty()) {
    QJsonObject query = insert;
    query.insert(QStringLiteral("query"), QStringLiteral("mount_preview"));
    query.insert(QStringLiteral("looks"), true);
    try {
      looks = context.queryObject(query).value(QStringLiteral("looks")).toArray();
    } catch (const std::exception& error) {
      qWarning().noquote() << QStringLiteral("Piping: no appearances of the component: %1")
                                  .arg(logname::text(modelText(error)));
      return {};
    }
    const std::lock_guard<std::mutex> lock(panel.guard);
    panel.looksOf = key;
    panel.looks = looks;
  }
  // The placement turns grain directions only (mitcad#7659): asked when a
  // body has one.
  gp_Trsf placement;
  if (looksHaveGrain(looks)) {
    try {
      placement = stands ? *stands : insertedAt(insert, context);
    } catch (const std::exception&) {
      // Refused there: the component is not placed so.
      return {};
    }
  }
  return placedBodiesOf(looks, shape, placement);
}

// Where an occurrence stands in the design.
gp_Trsf placeOf(const QString& path, const CommandContext& context) {
  gp_Trsf place;
  cmd::eachOccurrence(context, [&](const QJsonObject& node, const QString& at) {
    if (at == path) {
      place = trsfOf(node.value(QStringLiteral("world")).toArray());
    }
  });
  return place;
}

// What the target is, in words and for the log.
QString targetText(const CommandState& state, const CommandContext& context, bool log) {
  const QJsonObject target = part(state, "target");
  const QString kind = str(target, "kind");
  if (kind == QStringLiteral("end")) {
    return log ? QStringLiteral("%1 %2").arg(str(target, "path_name"), str(target, "frame")) : endText(target);
  }
  const Selection& picks = state.items(kConnectTo);
  if (picks.isEmpty()) {
    return kind;
  }
  return log ? kind : context.itemText(picks.first());
}

// The angles of a pipe laid to an end aside in its two joints; none for one
// that stands straight in them.
QList<double> aslantAngles(const CommandState& state) {
  QList<double> angles;
  double widest = 0.0;
  for (const QJsonValue& angle : part(state, "length").value(QStringLiteral("angles")).toArray()) {
    // To a hundredth of a degree.
    angles << std::round(angle.toDouble() * 180.0 / kPi * 100.0) / 100.0;
    widest = std::max(widest, angles.last());
  }
  return widest > 0.0 ? angles : QList<double>();
}

// "6 mm aside, 0.3° in the joints", under the component's name.
QString aslantText(const CommandState& state, const CommandContext& context) {
  const QList<double> angles = aslantAngles(state);
  if (angles.size() != 2) {
    return {};
  }
  const double aside = part(state, "length").value(QStringLiteral("aside")).toDouble();
  const QString off = cmd::lengthText(std::round(aside * 100.0) / 100.0, context);
  return angles[0] == angles[1]
             ? QObject::tr("%1 aside, %2° in the joints").arg(off, cmd::number(angles[0]))
             : QObject::tr("%1 aside, %2° and %3° in the joints").arg(off, cmd::number(angles[0]), cmd::number(angles[1]));
}

// What the panel stands at, for the log and the UI tests.
QString logText(const CommandState& state, const CommandContext& context) {
  const QJsonObject choice = part(state, "choice");
  const QJsonObject picked = part(state, "picked");
  QString text = QStringLiteral("%1, %2, %3, size %4: %5 of %6")
                     .arg(str(choice, "material"), str(choice, "joint"), str(choice, "shape"), str(choice, "size"),
                          str(picked, "component"), str(picked, "library"));
  if (hasTarget(state)) {
    text += QStringLiteral(" by %1 on %2, rotate %3")
                .arg(str(picked, "connected_end"), targetText(state, context, true),
                     cmd::degrees(part(state, "rotate").value(QStringLiteral("value")).toDouble()));
  }
  const QJsonObject depth = part(state, "depth");
  if (!depth.isEmpty()) {
    text += QStringLiteral(", %1 %2").arg(str(depth, "kind"), cmd::number(depth.value(QStringLiteral("value")).toDouble()));
  }
  const QJsonObject length = part(state, "length");
  if (length.value(QStringLiteral("value")).isDouble()) {
    text += QStringLiteral(", length %1%2")
                .arg(QString::number(length.value(QStringLiteral("value")).toDouble(), 'f', 3),
                     length.value(QStringLiteral("run")).toBool() ? QStringLiteral(" to an end") : QString());
  }
  if (const QList<double> angles = aslantAngles(state); angles.size() == 2) {
    text += QStringLiteral(", %1 aside at %2 and %3 deg")
                .arg(QString::number(length.value(QStringLiteral("aside")).toDouble(), 'f', 2),
                     cmd::number(angles[0]), cmd::number(angles[1]));
  }
  if (offersThreads(state)) {
    text += QStringLiteral(", threads %1")
                .arg(state.checked(kModeledThreads) ? QStringLiteral("modeled") : QStringLiteral("as data"));
  }
  return text;
}

Inspection inspectPiping(Panel& panel, const CommandState& state, const CommandContext& context) {
  Inspection result;
  if (!panel.getting.isEmpty()) {
    result.waits = panel.getting;
    result.log = QStringLiteral("getting a library");
    return result;
  }
  const QJsonObject answer = answerOf(state);
  QString problem = str(state.object(kRefused), "text");
  if (problem.isEmpty()) {
    problem = modelMessage(str(answer, "problem"));
  }
  const QJsonObject picked = part(state, "picked");
  if (problem.isEmpty() && picked.isEmpty()) {
    problem = QObject::tr("No component is chosen.");
  }
  if (!problem.isEmpty()) {
    result.error = problem;
    result.log = QStringLiteral("refused: %1").arg(logname::text(problem));
    return result;
  }
  const QString name = str(picked, "name");
  if (!editing(state) && !hasTarget(state)) {
    result.viewHint =
        QObject::tr("Click a free pipe end, a round end, a hole or a flat face; Enter places %1 at the origin").arg(name);
  }
  const QJsonObject insert = part(state, "insert");
  const bool offered = !str(picked, "offered").isEmpty();
  if (drawn(state) && !insert.isEmpty()) {
    QJsonObject request = insert;
    request.insert(QStringLiteral("shape"), QStringLiteral("mount_preview"));
    try {
      result.shape = context.analysisShape(request);
    } catch (const std::exception& error) {
      result.error = errorText(error);
      return result;
    }
    std::optional<gp_Trsf> stands;
    if (editing(state)) {
      const QString path = str(state.object(kEditing), "path");
      if (!insert.contains(QStringLiteral("mount")) && !result.shape.IsNull()) {
        // Joined to nothing: where it stands, not at the origin.
        stands = placeOf(path, context);
        const gp_Trsf move = *stands * cmd::activeOf(context).world.Inverted();
        result.shape = result.shape.Moved(TopLoc_Location(move));
      }
      result.hides = {path};
    }
    result.placed = bodiesInOwnLook(panel, insert, result.shape, stands, context);
  }
  QStringList lines{QStringLiteral("<b>%1</b>").arg(name.toHtmlEscaped())};
  if (hasTarget(state)) {
    lines << QObject::tr("On %1").arg(targetText(state, context, false).toHtmlEscaped());
  }
  if (const QString aslant = aslantText(state, context); !aslant.isEmpty()) {
    lines << aslant;
  }
  if (offered) {
    lines << QObject::tr("Its library is not on this computer. Place gets it from MitCad Cloud first.");
  }
  result.text = lines.join(QStringLiteral("<br>"));
  for (const QJsonValue& note : answer.value(QStringLiteral("notes")).toArray()) {
    result.notices.append(note);
  }
  result.log = logText(state, context) + (offered            ? QStringLiteral("; its library is offered")
                                          : drawn(state)     ? QString()
                                                             : QStringLiteral("; not drawn yet"));
  return result;
}

// --- The handles

// The angle's ring round the target's axis, 0 where the model has it.
std::optional<Manipulator> rotateRing(const CommandState& state) {
  const std::optional<Frame> at = frameFrom(part(state, "at"));
  if (!at || !hasTarget(state)) {
    return std::nullopt;
  }
  const QJsonObject rotate = part(state, "rotate");
  Manipulator ring = cmd::ring(at->origin, at->z);
  ring.reference = at->x.Rotated(gp_Ax1(at->origin, at->z), rotate.value(QStringLiteral("base")).toDouble());
  ring.ringStep = rotate.value(QStringLiteral("step")).toDouble();
  ring.ringFine = rotate.value(QStringLiteral("fine")).toDouble();
  // Round the pipe, not in it.
  ring.radius = part(state, "target").value(QStringLiteral("diameter")).toDouble() / 2.0;
  return ring;
}

// The length's arrow at the pipe's free end.
std::vector<Manipulator> lengthArrow(const CommandState& state) {
  const QJsonObject length = part(state, "length");
  const std::optional<Frame> at = frameFrom(part(state, "at"));
  const QJsonValue value = length.value(QStringLiteral("value"));
  if (!at || !hasTarget(state) || !value.isDouble() || length.value(QStringLiteral("run")).toBool()) {
    return {};
  }
  const gp_Pnt start = at->origin.Translated(gp_Vec(at->z) * length.value(QStringLiteral("from")).toDouble());
  Manipulator arrow = cmd::arrow(start, at->z);
  arrow.element = 0;
  arrow.autoValue = value.toDouble();
  arrow.minimum = length.value(QStringLiteral("min")).toDouble(0.0);
  if (length.value(QStringLiteral("max")).isDouble()) {
    arrow.maximum = length.value(QStringLiteral("max")).toDouble();
  }
  return {arrow};
}

// --- Placing

// A library MitCad Cloud offers is got first, after the usual question; the
// component is placed when it is there. In a turn of its own: Place has
// ended when the question comes.
void getLibrary(const PanelPtr& panel, const QString& command, const QJsonObject& picked) {
  CloudCommunity* cloud = panel->hooks.community ? panel->hooks.community() : nullptr;
  if (cloud == nullptr || !cloud->enabled() || !cloud->hasAccount()) {
    panel->host->showStatus(
        QObject::tr("The library of this component is not on this computer. Sign in to MitCad Cloud to get it."),
        NoticeLevel::Error);
    return;
  }
  const QString library = str(picked, "library");
  const QString version = str(picked, "offered");
  const QString what = QObject::tr("%1 %2").arg(library, version);
  if (sheetQuestion(panel->hooks.window, QObject::tr("Get Library"),
                    QObject::tr("Get the library %1 from the MitCad Cloud Community library?\n\n%2 is in it and is "
                                "placed when it is here.")
                        .arg(what, str(picked, "name"))) != QMessageBox::Yes) {
    qInfo().noquote() << QStringLiteral("Piping: getting %1 %2 not asked").arg(library, version);
    return;
  }
  qInfo().noquote() << QStringLiteral("Piping: getting %1 %2 from the Community library").arg(library, version);
  panel->getting = QObject::tr("Getting %1 from MitCad Cloud…").arg(what);
  panel->host->chooseInCommand(command, kFetched, QStringLiteral("getting"));
  const QPointer<QWidget> window = panel->hooks.window;
  cloud->command(
      cloudlibrary::fetchCommand(cloud->service(), library, version, librariesDirectory()),
      [panel, window, command, library, version, what, shown = cloud->subscriberLibrariesShown()](
          const QJsonObject& answer) {
        panel->getting.clear();
        if (window == nullptr) {
          return;
        }
        const QString error = cloudlibrary::fetchErrorText(answer, shown);
        qInfo().noquote() << (error.isEmpty() ? QStringLiteral("Piping: got %1 %2").arg(library, version)
                                              : QStringLiteral("Piping: getting %1 %2 failed: %3")
                                                    .arg(library, version, logname::text(error)));
        const bool open = panel->host->chooseInCommand(
            command, kFetched, error.isEmpty() ? QStringLiteral("here") : QStringLiteral("failed"));
        if (!error.isEmpty()) {
          panel->host->showStatus(QObject::tr("Could not get %1: %2").arg(what, error), NoticeLevel::Error);
        } else if (open) {
          panel->host->confirmCommand(command);
        }
      });
}

// The next end of the line, picked by itself (`next` of build_piping's
// answer); the pick gone without one.
void takeNext(CommandState& state, const CommandContext& context, const QJsonObject& next) {
  readEnds(state, context);
  state.setItems(kConnectTo, {});
  state.setObject(kConnectTo + QStringLiteral("_pick"), {});
  state.setObject(kConnectTo + QStringLiteral("_toward"), {});
  for (const QJsonValue& value : endsOf(state)) {
    const QJsonObject end = value.toObject();
    if (!next.isEmpty() && str(end, "occurrence") == str(next, "occurrence") &&
        str(end, "frame") == str(next, "frame") && end.value(QStringLiteral("free")).toBool()) {
      state.setItems(kConnectTo, {itemOf(state, end)});
      qInfo().noquote() << QStringLiteral("Piping: next end %1 %2").arg(str(end, "path_name"), str(end, "frame"));
      return;
    }
  }
  qInfo().noquote() << QStringLiteral("Piping: no next end");
}

void clearValue(CommandState& state, const QString& key, const QString& text) {
  state.setText(key, text);
  state.setExpression(key, text);
  state.setValue(key, std::numeric_limits<double>::quiet_NaN()); // evaluated again
}

QStringList textsOf(const QJsonValue& list) {
  QStringList texts;
  for (const QJsonValue& text : list.toArray()) {
    texts << modelMessage(text.toString());
  }
  return texts;
}

bool place(const PanelPtr& panel, CommandState& state, const CommandContext& context) {
  DocumentHost& host = *panel->host;
  const QJsonObject picked = part(state, "picked");
  const bool edits = editing(state);
  const QString id = edits ? QString::fromLatin1(kPipingEditCommand) : PipingLibraries::commandId();
  if (!str(picked, "offered").isEmpty()) {
    TestSync::singleShot(0, panel->hooks.window, [panel, id, picked] { getLibrary(panel, id, picked); });
    return false;
  }
  QString problem;
  QJsonObject command = fieldsOf(state, context, problem);
  if (!problem.isEmpty()) {
    host.showStatus(problem, NoticeLevel::Error);
    return false;
  }
  command.insert(QStringLiteral("cmd"), edits ? QStringLiteral("build_piping_edit") : QStringLiteral("build_piping"));
  const QString line = logText(state, context);
  QJsonObject result;
  if (!host.runModelCommand(command, &result)) {
    return false;
  }
  const QStringList warnings = textsOf(result.value(QStringLiteral("warnings")));
  const QString name = str(result, "name");
  qInfo().noquote() << QStringLiteral("Piping %1 %2 (%3): %4")
                           .arg(edits ? QStringLiteral("changed") : QStringLiteral("placed"), name,
                                str(result, "occurrence"), line);
  QStringList set;
  for (const QJsonValue& value : result.value(QStringLiteral("set")).toArray()) {
    set << str(value.toObject(), "role");
  }
  if (!set.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Piping flange set: %1").arg(set.join(QStringLiteral(", ")));
  }
  if (const auto welds = result.value(QStringLiteral("welds")).toArray(); !welds.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Piping weld seams: %1").arg(welds.size());
  }
  const QString done = edits ? QObject::tr("Changed %1.").arg(name) : QObject::tr("Placed %1.").arg(name);
  if (warnings.isEmpty()) {
    host.showStatus(done, NoticeLevel::Information);
  } else {
    qInfo().noquote() << QStringLiteral("Piping warnings: %1").arg(logname::text(warnings.join(QStringLiteral(" | "))));
    host.showStatus(done + QLatin1Char(' ') + warnings.join(QLatin1Char(' ')), NoticeLevel::Warning);
  }
  if (edits) {
    return true;
  }
  QJsonObject last = part(state, "choice");
  // The component and its options were chosen for this place: the next one
  // follows its own end and that end's wall.
  QJsonArray hand;
  for (const QJsonValue& field : last.value(QStringLiteral("by_hand")).toArray()) {
    if (field.toString() != kComponent && field.toString() != QStringLiteral("options")) {
      hand.append(field);
    }
  }
  QJsonObject answer = answerOf(state);
  last.insert(QStringLiteral("by_hand"), hand);
  answer.insert(QStringLiteral("choice"), last);
  state.setObject(kAnswer, answer);
  last.remove(QStringLiteral("by_hand"));
  panel->last = last;
  takeNext(state, context, result.value(QStringLiteral("next")).toObject());
  // The next one starts straight, and a pipe as long as the last one typed.
  clearValue(state, kRotate, QStringLiteral("0 deg"));
  if (!state.items(kTo).isEmpty()) {
    state.setItems(kTo, {});
    clearValue(state, kLength, str(state.object(kLengthKept), "text"));
  }
  ask(state, context);
  state.setObject(kPlacedWith, {{QStringLiteral("choice"), part(state, "choice")}});
  return true;
}

// --- The start of the panel

// The active component, the ends and, once a run, whether opening the panel
// read a library's design: the lists come from the libraries' indexes.
void start(CommandState& state, const CommandContext& context) {
  const cmd::Active active = cmd::activeOf(context);
  state.setObject(kActive, {{QStringLiteral("path"), active.path}, {QStringLiteral("name"), active.name}});
  readEnds(state, context);
  state.setObject(kPlacedWith, {});
  state.setObject(kTouched, {});
  state.setObject(kDepthKind, {});
  state.setObject(kLengthKept, {});
}

void logOpened(const CommandState& state) {
  const QJsonObject read = libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_piping")}});
  qInfo().noquote() << QStringLiteral("Piping opened: %1 material(s), %2 end(s) in the design, %3 library design(s) read")
                           .arg(listOf(state, "materials").size())
                           .arg(endsOf(state).size())
                           .arg(read.value(QStringLiteral("designs_read")).toInt());
}

void startPlacing(const PanelPtr& panel, CommandState& state, const CommandContext& context) {
  panel->getting.clear();
  state.setObject(kEditing, {});
  start(state, context);
  state.setObject(kAnswer, {{QStringLiteral("choice"), panel->last}});
  ask(state, context);
  logOpened(state);
}

// The placed component as `build_piping_part` gives it, in the inputs.
void startEditing(const PanelPtr& panel, CommandState& state, const CommandContext& context) {
  panel->getting.clear();
  const QJsonObject target = state.object(kEditing);
  start(state, context);
  QJsonObject now;
  try {
    now = context.queryObject({{QStringLiteral("query"), QStringLiteral("build_piping_part")},
                               {QStringLiteral("occurrence"), str(target, "occurrence")}});
  } catch (const std::exception& error) {
    state.setObject(kRefused, {{QStringLiteral("text"), errorText(error)}});
    return;
  }
  state.setObject(kAnswer, {{QStringLiteral("choice"), now.value(QStringLiteral("choice"))}});
  clearValue(state, kRotate, cmd::degrees(now.value(QStringLiteral("rotate")).toDouble()) + QStringLiteral(" deg"));
  state.setChecked(kModeledThreads, now.value(kModeledThreads).toBool());
  const QJsonValue depth = now.value(QStringLiteral("depth"));
  clearValue(state, kDepth, depth.isDouble() ? cmd::lengthText(depth.toDouble(), context) : QString());
  const QJsonValue allowed = now.value(kAllowedAngle);
  clearValue(state, kAllowedAngle,
             allowed.isDouble() ? cmd::degrees(allowed.toDouble()) + QStringLiteral(" deg") : QString());
  const QJsonValue length = now.value(QStringLiteral("length"));
  const QString lengthText = length.isDouble() ? cmd::lengthText(length.toDouble(), context) : QString();
  state.setObject(kLengthKept, {{QStringLiteral("text"), lengthText}});
  const QJsonObject to = now.value(QStringLiteral("to")).toObject();
  state.setItems(kTo, {});
  if (!to.isEmpty()) {
    const QJsonValue geometry = to.value(QStringLiteral("geometry"));
    SelectionItem item = str(to, "frame").isEmpty()
                             ? cmd::itemOf(geometry, context)
                             : SelectionItem{SelectKind::Plane, geometry.toString(), QString(), QStringLiteral("plane")};
    item.occurrence = rootPath(state, str(to, "occurrence"));
    if (item.isValid()) {
      state.setItems(kTo, {item});
    }
  }
  clearValue(state, kLength, state.items(kTo).isEmpty() ? lengthText : QString());
  ask(state, context);
  qInfo().noquote() << QStringLiteral("Piping edits %1: %2").arg(str(now, "name"), logText(state, context));
}

// The design changed under the panel (Undo of the last one placed): its ends
// again, and a pick on one that is gone let go.
void modelChanged(CommandState& state, const CommandContext& context) {
  const Selection picks = state.items(kConnectTo);
  const bool end = !picks.isEmpty() && !endOf(state, picks.first()).isEmpty();
  readEnds(state, context);
  if (end && endOf(state, picks.first()).isEmpty()) {
    state.setItems(kConnectTo, {});
  }
  ask(state, context);
}

// --- The inputs

InputDef connectTo() {
  InputDef input = selectionInput(kConnectTo, QObject::tr("Connect To"),
                                  SelectKind::Face | SelectKind::Edge | SelectKind::Plane, 0, 1);
  input
      .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Face | SelectKind::Edge | SelectKind::Plane); },
                    [](const SelectionItem& item, const CommandState& state) {
                      if (ofPiping(state, item)) {
                        return true;
                      }
                      if (item.kind == SelectKind::Plane) {
                        return item.occurrence == str(state.object(kActive), "path") || !endOf(state, item).isEmpty();
                      }
                      return item.kind == SelectKind::Edge ? cmd::isCircular(item)
                                                           : cmd::isPlanar(item) || cmd::isAxial(item);
                    })
      .withoutMeshes()
      // A click on what is picked already picks it again where it is now:
      // another end of the same component.
      .withOnPick([](const SelectionItem& item, CommandState& state,
                     const CommandContext& context) { keepClick(kConnectTo, item, state, context); },
                  true)
      .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
      .withShiftClickApplies()
      .withItemsText(pickText)
      .withToggles([](const CommandState& state, const CommandContext&, const QJsonObject&) {
        return endDots(state, kConnectTo);
      })
      .withToggledItem([](int element, const CommandState& state, const CommandContext&) { return dotItem(state, element); })
      .withVisible([](const CommandState& state) { return !editing(state); });
  input.tooltip = QObject::tr("A free pipe end, a round end, a hole or a flat face; none places it at the origin");
  input.togglesUnpreviewed = true;
  input.togglesWhileActive = true;
  return input;
}

// To was picked or cleared: the typed length goes, and comes back without it.
void toChanged(CommandState& state, const CommandContext& context) {
  if (state.items(kTo).isEmpty()) {
    clearValue(state, kLength, str(state.object(kLengthKept), "text"));
  } else {
    if (!state.text(kLength).trimmed().isEmpty()) {
      state.setObject(kLengthKept, {{QStringLiteral("text"), state.text(kLength)}});
    }
    clearValue(state, kLength, QString());
  }
  ask(state, context);
}

// What the pipe's axis meets first ahead of the pipe.
struct Ahead {
  SelectionItem item;
  double along = std::numeric_limits<double>::infinity();
  bool flat = true;
};

// The nearest face of the shown bodies that the axis goes in by; the pipe's
// own component and the one it is on are left out.
std::optional<Ahead> faceAhead(const Frame& from, const QStringList& except, const CommandContext& context) {
  std::optional<Ahead> next;
  const QJsonArray placed =
      context.query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("shown"), true}}).toArray();
  for (const QJsonValue& value : placed) {
    const QJsonObject instance = value.toObject();
    QStringList steps;
    for (const QJsonValue& step : instance.value(QStringLiteral("path")).toArray()) {
      steps << step.toString();
    }
    const QString path = steps.join(QLatin1Char('/'));
    const QString uid = str(instance, "body");
    const auto body = except.contains(path) ? nullptr : context.bodyShape(uid);
    if (!body) {
      continue;
    }
    const gp_Trsf there = trsfOf(instance.value(QStringLiteral("transform")).toArray());
    const gp_Lin axis = gp_Lin(from.origin, from.z).Transformed(there.Inverted());
    try {
      Bnd_Box box;
      BRepBndLib::Add(body->occt(), box);
      if (box.IsOut(axis)) {
        continue;
      }
      IntCurvesFace_ShapeIntersector hits;
      hits.Load(body->occt(), Precision::Confusion());
      hits.Perform(axis, kOnAxis, next ? next->along : Precision::Infinite());
      for (int i = 1; hits.IsDone() && i <= hits.NbPnt(); ++i) {
        const double along = hits.WParameter(i);
        if (next && along >= next->along) {
          continue;
        }
        const BRepAdaptor_Surface surface(hits.Face(i));
        gp_Pnt on;
        gp_Vec u;
        gp_Vec v;
        surface.D1(hits.UParameter(i), hits.VParameter(i), on, u, v);
        const double facing = u.Crossed(v).Dot(gp_Vec(axis.Direction())) *
                              (hits.Face(i).Orientation() == TopAbs_REVERSED ? -1.0 : 1.0);
        if (facing >= 0.0) {
          continue; // where the axis comes out of the body, or along the face
        }
        const bool flat = surface.GetType() == GeomAbs_Plane;
        for (int face = 0; face < body->face_count(); ++face) {
          if (!body->face(face).IsSame(hits.Face(i)) || body->face_names(face).empty()) {
            continue;
          }
          SelectionItem item{SelectKind::Face, uid, QString::fromStdString(body->face_names(face).front()),
                             flat ? QStringLiteral("plane") : QStringLiteral("other"), path};
          const gp_Pnt at = hits.Pnt(i);
          item.at = {at.X(), at.Y(), at.Z()};
          next = Ahead{item, along, flat};
          break;
        }
      }
    } catch (const Standard_Failure&) {
      continue; // a body the axis cannot be met with
    }
  }
  return next;
}

// To Next: To becomes the free pipe end or the flat face the pipe meets first
// on its axis, as a click on it would; says why when there is none.
void runToNext(const PanelPtr& panel, CommandState& state, const CommandContext& context) {
  const std::optional<Frame> from = frameFrom(part(state, "at"));
  if (!from || !hasTarget(state)) {
    return;
  }
  std::optional<Ahead> next;
  const QJsonArray ends = endsOf(state);
  for (const int index : offeredEnds(state, kTo)) {
    const QJsonObject end = ends.at(index).toObject();
    const std::optional<Frame> at = frameFrom(end.value(QStringLiteral("at")).toObject());
    const double along = at ? gp_Vec(from->origin, at->origin).Dot(gp_Vec(from->z)) : 0.0;
    if (at && (!next || along < next->along)) {
      next = Ahead{itemOf(state, end), along, true};
    }
  }
  QStringList except{rootPath(state, str(state.object(kEditing), "occurrence"))};
  if (!state.items(kConnectTo).isEmpty()) {
    except << state.items(kConnectTo).first().occurrence;
  }
  if (!editing(state)) {
    except.removeFirst();
  }
  try {
    const std::optional<Ahead> face = faceAhead(*from, except, context);
    // An end lies on a face of its component: the end goes first there. (The
    // axis meets that face a little nearer where the end is aside.)
    if (face && (!next || (face->along < next->along - kOnAxis && face->item.occurrence != next->item.occurrence))) {
      next = face;
    }
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Piping: the faces ahead are not known: %1")
                                .arg(logname::text(modelText(error)));
  }
  if (!next || !next->flat) {
    qInfo().noquote() << QStringLiteral("Piping To Next: %1").arg(next ? QStringLiteral("a curved face") : QStringLiteral("nothing"));
    // The length stays as it was, so nothing of the panel is wrong.
    panel->host->showStatus(next ? QObject::tr("The next face on the pipe's axis is not flat. Type the length instead.")
                                 : QObject::tr("There is no pipe end or face ahead on the pipe's axis."),
                            NoticeLevel::Hint);
    return;
  }
  qInfo().noquote() << QStringLiteral("Piping To Next: %1 at %2")
                           .arg(next->item.kind == SelectKind::Plane ? QStringLiteral("an end") : QStringLiteral("a face"),
                                QString::number(next->along, 'f', 3));
  state.setItems(kTo, {next->item});
  keepClick(kTo, next->item, state, context);
  toChanged(state, context);
}

InputDef runTo() {
  InputDef input = selectionInput(kTo, QObject::tr("To"), SelectKind::Face | SelectKind::Edge | SelectKind::Plane, 0, 1);
  input
      .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Face | SelectKind::Edge | SelectKind::Plane); },
                    [](const SelectionItem& item, const CommandState& state) {
                      if (ofPiping(state, item)) {
                        return true;
                      }
                      return item.kind == SelectKind::Plane ? !endOf(state, item).isEmpty()
                                                            : item.kind == SelectKind::Face && cmd::isPlanar(item);
                    })
      .withoutMeshes()
      .withOnPick([](const SelectionItem& item, CommandState& state,
                     const CommandContext& context) { keepClick(kTo, item, state, context); },
                  true)
      .withOnChange(toChanged)
      .withChosenByClick()
      .withItemsText(pickText)
      .withToggles([](const CommandState& state, const CommandContext&, const QJsonObject&) { return endDots(state, kTo); })
      .withToggledItem([](int element, const CommandState& state, const CommandContext&) { return dotItem(state, element); })
      .withVisible([](const CommandState& state) { return isPipe(state) && hasTarget(state); });
  input.tooltip = QObject::tr("The end or flat face that the pipe runs to, an end also aside within Allowed Angle");
  input.togglesUnpreviewed = true;
  input.togglesWhileActive = true;
  return input;
}

QString depthLabel(const CommandState& state) {
  const QString kind = str(part(state, "depth"), "kind");
  return kind == QStringLiteral("insertion_depth") ? QObject::tr("Insertion Depth")
         : kind == QStringLiteral("root_gap")      ? QObject::tr("Root Gap")
         : kind == QStringLiteral("gasket")        ? QObject::tr("Gasket")
                                                   : QObject::tr("Gap");
}

QString depthTip(const CommandState& state) {
  const QString kind = str(part(state, "depth"), "kind");
  return kind == QStringLiteral("insertion_depth")
             ? QObject::tr("How far the pipe goes into the fitting; empty: the fitting's own depth")
         : kind == QStringLiteral("root_gap") ? QObject::tr("The gap the weld fills; empty: the component's own")
         : kind == QStringLiteral("gasket")   ? QObject::tr("The gasket's thickness between the flanges; empty: the "
                                                            "component's own")
                                              : QObject::tr("The gap between the threaded ends; empty: as far as the "
                                                            "threads go");
}

// Between two flanges the angle is a whole number of bolt holes: the field
// shows the one it went to, once it is typed or the ring let go.
void showWholeHole(CommandState& state) {
  const QJsonValue kept = part(state, "rotate").value(QStringLiteral("value"));
  const double typed = state.value(kRotate);
  if (!kept.isDouble() || !std::isfinite(typed) ||
      std::abs(std::remainder(kept.toDouble() - typed, 2.0 * kPi)) <= 1e-6) {
    return;
  }
  const QString text = cmd::degrees(kept.toDouble()) + QStringLiteral(" deg");
  qInfo().noquote() << QStringLiteral("Piping: rotated to a whole bolt hole, %1").arg(text);
  state.setText(kRotate, text);
  state.setExpression(kRotate, text);
  state.setValue(kRotate, kept.toDouble());
}

QVector<InputDef> pipingInputs(const PanelPtr& panel, const QString& command) {
  const auto several = [](const char* list) {
    return [list](const CommandState& state) { return answerOf(state).value(QLatin1String(list)).toArray().size() > 1; };
  };
  QVector<InputDef> inputs;
  // The pick first, as on every card.
  if (command != QLatin1String(kPipingEditCommand)) {
    inputs << connectTo();
  }

  // The component
  inputs << choiceInput(kMaterial, QObject::tr("Material"), {}, QString())
                .withChoices([](const CommandState& state) { return namesOf(listOf(state, "materials")); })
                .withOnChange(onChoice(kMaterial))
                .withTooltip(QObject::tr("The materials of the piping components in the libraries"));
  inputs << choiceInput(kJoint, QObject::tr("Joint"), kJoints, QStringLiteral("threaded"))
                .withChoiceIcons(iconsOf(QStringLiteral("joint"), kJoints))
                .withChoices([](const CommandState& state) { return possibleOf(state, "joints", kJoints); })
                .withOnChange(onChoice(kJoint))
                .withTooltip(QObject::tr("How the connected end is joined"));
  inputs << choiceInput(kShape, QObject::tr("Shape"), kShapes, QStringLiteral("pipe"))
                .withChoiceIcons(iconsOf(QStringLiteral("shape"), kShapes))
                .withChoices([](const CommandState& state) { return possibleOf(state, "shapes", kShapes); })
                .withOnChange(onChoice(kShape))
                .withTooltip(QObject::tr("The next component of the line"));
  inputs << choiceInput(kOtherEnd, QObject::tr("Other End"), kSides, QStringLiteral("inside"))
                .withChoiceIcons(iconsOf(QStringLiteral("end"), kSides))
                .withVisible(several("other_ends"))
                .withOnChange(onChoice(kOtherEnd))
                .withTooltip(QObject::tr("Whether the end across from the connected one takes the next component inside "
                                         "it or goes into it"));
  inputs << choiceInput(kSize, QObject::tr("Size"), {}, QString())
                .withChoices([](const CommandState& state) { return namesOf(listOf(state, "sizes")); })
                .withOnChange(onChoice(kSize))
                .withTooltip(QObject::tr("By the end it connects to, until it is chosen here"));
  inputs << choiceInput(kComponent, QObject::tr("Component"), {}, QString())
                .withChoices([](const CommandState& state) {
                  cmd::Choices choices;
                  for (const build::Part& one : partsOf(state)) {
                    choices.append({one.key, one.name});
                  }
                  return choices;
                })
                .withChoiceTile([panel](const CommandState& state) { return componentTile(*panel, state); })
                .withButton(QStringLiteral("…"), QObject::tr("Opens the component picker: the components as pictures"),
                            [panel, command](const CommandState& state, const CommandContext&) {
                              if (panel->hooks.ask) {
                                panel->hooks.ask(command, partsOf(state), state.choice(kComponent));
                              }
                            })
                // One chosen by hand that does not fit is shown too, with the reason.
                .withVisible([several](const CommandState& state) {
                  return several("components")(state) ||
                         (part(state, "picked").isEmpty() && !state.choice(kComponent).isEmpty());
                })
                .withOnChange([](CommandState& state, const CommandContext& context) {
                  const QString key = state.choice(kComponent);
                  chosen(kComponent,
                         QJsonObject{{QStringLiteral("library"), key.section(QLatin1Char('|'), 0, 0)},
                                     {QStringLiteral("component"), key.section(QLatin1Char('|'), 1)}},
                         true, state, context);
                })
                .withTooltip(QObject::tr("The components that fit all the choices; one that you choose stays until you "
                                         "choose another"));
  const auto filter = [&inputs, &several](const QString& key, const QString& label, const char* list, const QString& all,
                                          const QString& tip) {
    inputs << choiceInput(key, label, {}, QString())
                  .withChoices([list, all](const CommandState& state) {
                    cmd::Choices choices;
                    choices.append({QString(), all});
                    return choices + namesOf(listOf(state, list));
                  })
                  .withVisible(several(list))
                  .withOnChange(onChoice(key, false))
                  .withTooltip(tip);
  };
  filter(kSupplier, QObject::tr("Supplier"), "suppliers", QObject::tr("All"),
         QObject::tr("Only the components of this supplier"));
  filter(kStandard, QObject::tr("Standard"), "standards", QObject::tr("All"),
         QObject::tr("Only the components of this standard"));

  inputs << valueInput(kLength, QObject::tr("Length"), ValueKind::Length, QStringLiteral("500 mm"))
                .withStepMinimum(0.0, true)
                .withAuto([](const CommandState& state, const CommandContext& context) {
                  const QJsonValue now = part(state, "length").value(QStringLiteral("value"));
                  return now.isDouble() ? cmd::lengthText(now.toDouble(), context) : QString();
                })
                .withManipulators([](const CommandState& state, const CommandContext&) { return lengthArrow(state); })
                // Typed or dragged, the length is its own again.
                .withOnChange([](CommandState& state, const CommandContext& context) {
                  if (!state.text(kLength).trimmed().isEmpty()) {
                    state.setItems(kTo, {});
                    state.setObject(kLengthKept, {{QStringLiteral("text"), state.text(kLength)}});
                  }
                  ask(state, context);
                })
                .withButtonEdit(QObject::tr("To Next"),
                                QObject::tr("To Next: runs to the next free pipe end or flat face on its axis"),
                                [panel](CommandState& state, const CommandContext& context) {
                                  runToNext(panel, state, context);
                                })
                .withButtonIcon(QStringLiteral("piping-length-to-next"))
                .withButtonEnabled(hasTarget)
                .withVisible(isPipe)
                .withTooltip(QObject::tr("From end to end; empty with To: up to there"));
  inputs << runTo();
  for (int i = 0; i < kOptions; ++i) {
    const auto option = [i](const CommandState& state) {
      return answerOf(state).value(QStringLiteral("options")).toArray().at(i).toObject();
    };
    inputs << choiceInput(optionKey(i), QObject::tr("Option"), {}, QString())
                  .withLabel([option](const CommandState& state) {
                    // The card's Material is chosen above: a component's own is its grade.
                    const QString name = str(option(state), "name");
                    return name.compare(QLatin1String("Material"), Qt::CaseInsensitive) == 0 ? QObject::tr("Grade") : name;
                  })
                  .withChoices([option](const CommandState& state) {
                    QStringList values;
                    for (const QJsonValue& value : option(state).value(QStringLiteral("values")).toArray()) {
                      values << value.toString();
                    }
                    return namesOf(values);
                  })
                  .withOnChange([i, option](CommandState& state, const CommandContext& context) {
                    QJsonObject options = part(state, "choice").value(QStringLiteral("options")).toObject();
                    options.insert(str(option(state), "name"), state.choice(optionKey(i)));
                    chosen(QStringLiteral("options"), options, true, state, context);
                  })
                  .withoutMakeDefault()
                  .withVisible([option](const CommandState& state) { return !option(state).isEmpty(); })
                  .withTooltip(QObject::tr("An option of the component, by its library"));
  }
  if (command != QLatin1String(kPipingEditCommand)) {
    inputs << checkInput(kFlangeSet, QObject::tr("Matching Flange, Gasket and Bolts"))
                  .withTextBeside()
                  .withRemembered()
                  .withVisible(offersFlangeSet)
                  .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
                  .withTooltip(QObject::tr("Places the flange it is bolted to, the gasket between them and the bolts "
                                           "with their nuts"));
    inputs << checkInput(kWeldSeam, QObject::tr("Weld Seam"))
                  .withTextBeside()
                  .withRemembered()
                  .withVisible(offersWeld)
                  .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
                  .withTooltip(QObject::tr("Makes the weld at the joint: round a butt weld's gap or a socket's rim"));
  }

  InputDef threads =
      checkInput(kModeledThreads, QObject::tr("Modeled Threads"))
          .withTextBeside()
          .withVisible(offersThreads)
          .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
          .withTooltip(QObject::tr("Cuts the grooves of the threads into the body; off, a thread is shown as rings"));
  // An edit starts from what the component has.
  if (command != QLatin1String(kPipingEditCommand)) {
    threads.withRemembered();
  }
  inputs << threads;

  // Its place
  inputs << choiceInput(kConnectedEnd, QObject::tr("Connected End"), {}, QString())
                .withHeading(QObject::tr("Position"))
                .withChoices([](const CommandState& state) {
                  cmd::Choices choices;
                  for (const QString& name : listOf(state, "connected_ends")) {
                    choices.append({name, mountFrameWords(name)});
                  }
                  return choices;
                })
                .withViewKey(Qt::Key_F)
                .withVisible([](const CommandState& state) { return listOf(state, "connected_ends").size() > 2; })
                .withOnChange(onChoice(kConnectedEnd))
                .withTooltip(QObject::tr("The component's end that is joined; F over the view takes the next one"));
  // With two ends there is nothing to choose from: a button turns it round.
  inputs << flipInput(kTurnEnds, QObject::tr("Connected End"))
                .withFlipAction()
                .withViewKey(Qt::Key_F)
                .withVisible([](const CommandState& state) { return listOf(state, "connected_ends").size() == 2; })
                .withOnChange([](CommandState& state, const CommandContext& context) {
                  const QStringList ends = listOf(state, "connected_ends");
                  if (ends.size() == 2) {
                    const QString other = ends.at(state.choice(kConnectedEnd) == ends.first() ? 1 : 0);
                    qInfo().noquote() << QStringLiteral("Piping: turned round to %1").arg(other);
                    chosen(kConnectedEnd, other, true, state, context);
                  }
                })
                .withTooltip(QObject::tr("Turns the component round: its other end is joined; F over the view does the same"));
  inputs << valueInput(kRotate, QObject::tr("Rotate"), ValueKind::Angle, QStringLiteral("0 deg"))
                .withSteps([](const CommandState& state) {
                  const QJsonObject rotate = part(state, "rotate");
                  const auto step = [&rotate](const char* key) {
                    return rotate.value(QLatin1String(key)).toDouble() * 180.0 / kPi;
                  };
                  return std::pair<double, double>(step("step"), step("fine"));
                })
                .withManipulator([](const CommandState& state, const CommandContext&) { return rotateRing(state); })
                .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
                .withOnCommit([](CommandState& state, const CommandContext&) { showWholeHole(state); })
                .withHandleReleased([](CommandState& state, const CommandContext&) { showWholeHole(state); })
                .withVisible(hasTarget)
                .withTooltip(QObject::tr("The turn about the line; 0 is up, or along X on an upright line"));
  inputs << valueInput(kDepth, QObject::tr("Gap"), ValueKind::Length, QString())
                .withLabel(depthLabel)
                .withTooltipFor(depthTip)
                .withStepMinimum(0.0)
                .withAuto([](const CommandState& state, const CommandContext& context) {
                  const QJsonValue own = part(state, "depth").value(QStringLiteral("default"));
                  return own.isDouble() ? cmd::lengthText(own.toDouble(), context) : QString();
                })
                .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
                .withVisible([](const CommandState& state) { return hasTarget(state) && !part(state, "depth").isEmpty(); });
  inputs << valueInput(kAllowedAngle, QObject::tr("Allowed Angle"), ValueKind::Angle, QString())
                .withStepMinimum(0.0)
                .withAuto([](const CommandState& state, const CommandContext&) {
                  const QJsonValue own = part(state, "allowed_angle").value(QStringLiteral("default"));
                  return own.isDouble() ? cmd::degrees(own.toDouble()) + QStringLiteral(" deg") : QString();
                })
                .withOnChange([](CommandState& state, const CommandContext& context) { ask(state, context); })
                .withVisible([](const CommandState& state) {
                  return isPipe(state) && !state.items(kTo).isEmpty() && !part(state, "allowed_angle").isEmpty();
                })
                .withTooltip(QObject::tr("How much the pipe may tilt in each joint to meet an end off its axis; 0: not at all"));
  inputs << textInput(kFetched, QObject::tr("Library"))
                .withVisible([](const CommandState&) { return false; })
                .withOnChange([](CommandState& state, const CommandContext& context) {
                  if (state.text(kFetched) == QStringLiteral("here")) {
                    // Its design is on this computer now, and may have choices that an older index did not name
                    // (mitcad#7573): what was shown is what is placed.
                    chosen(QStringLiteral("options"), part(state, "picked").value(QStringLiteral("options")).toObject(),
                           false, state, context);
                  }
                });
  return inputs;
}

CommandDef pipingCommand(const PanelPtr& panel, bool edits) {
  CommandDef def;
  def.id = edits ? QString::fromLatin1(kPipingEditCommand) : PipingLibraries::commandId();
  def.name = edits ? QObject::tr("Edit Piping") : QObject::tr("Piping");
  def.icon = QStringLiteral("build-piping");
  def.tooltip = edits ? QObject::tr("Changes a placed pipe or fitting; what is joined to it stays joined")
                      : QObject::tr("Joins pipes and fittings end by end, the size by the clicked end");
  def.keywords = {QStringLiteral("pipe"),   QStringLiteral("tube"),   QStringLiteral("fitting"), QStringLiteral("elbow"),
                  QStringLiteral("tee"),    QStringLiteral("flange"), QStringLiteral("plumbing"), QStringLiteral("press"),
                  QStringLiteral("thread"), QStringLiteral("line"),   QStringLiteral("build")};
  def.enabled = [] { return PipingLibraries::instance().shown(); };
  def.inputs = pipingInputs(panel, def.id);
  def.autoTextsFollowInputs = true;
  def.inspect = [panel](const CommandState& state, const CommandContext& context) {
    return inspectPiping(*panel, state, context);
  };
  def.apply = [panel](CommandState& state, const CommandContext& context) { return place(panel, state, context); };
  def.ended = [panel, id = def.id](bool) {
    if (panel->hooks.ended) {
      panel->hooks.ended(id);
    }
    const std::lock_guard<std::mutex> lock(panel->guard);
    panel->looksOf.clear();
    panel->looks = {};
  };
  if (edits) {
    def.hiddenInUi = true; // opened on a placed component
    def.preselect = [](const Selection& items, CommandState& state, const CommandContext& context) {
      const QString path = items.isEmpty() ? QString() : items.first().occurrence;
      state.setObject(kEditing, {{QStringLiteral("occurrence"), pipingPartAt(path, context)},
                                 {QStringLiteral("path"), path}});
    };
    def.init = [panel](CommandState& state, const CommandContext& context) { startEditing(panel, state, context); };
    return def;
  }
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  // An end, a hole or a face selected before is where the first one goes.
  def.preselected = [](const Selection&, CommandState& state, const CommandContext& context) {
    const Selection items = state.items(kConnectTo);
    if (!items.isEmpty()) {
      keepClick(kConnectTo, items.first(), state, context);
    }
  };
  def.init = [panel](CommandState& state, const CommandContext& context) { startPlacing(panel, state, context); };
  def.modelChanged = modelChanged;
  return def;
}

} // namespace

QString pipingPartAt(const QString& occurrence, const CommandContext& context) {
  if (occurrence.isEmpty()) {
    return {};
  }
  const std::optional<QString> path = cmd::pathFromActive(occurrence, cmd::activeOf(context));
  if (!path || path->isEmpty() || path->contains(QLatin1Char('/'))) {
    return {};
  }
  try {
    context.queryObject({{QStringLiteral("query"), QStringLiteral("build_piping_part")},
                         {QStringLiteral("occurrence"), *path}});
  } catch (const std::exception&) {
    return {}; // no piping component
  }
  return *path;
}

void registerPipingCommands(CommandRegistry& registry, DocumentHost& host, const PipingHooks& hooks) {
  const auto panel = std::make_shared<Panel>();
  panel->hooks = hooks;
  panel->host = &host;
  registry.add(pipingCommand(panel, false));
  registry.add(pipingCommand(panel, true));
}

} // namespace mitcad
