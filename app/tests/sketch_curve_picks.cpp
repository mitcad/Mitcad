// SPDX-License-Identifier: MIT
// The pick tests of sketch curves (mitcad#6628, commands/SketchCurvePicks.hpp):
// the view asks them for each curve under the pointer or in a window, so a
// pass over a hundred curves of one sketch reads the sketch's type and its
// profiles once, the type without what the sketch draws; a change of the
// model, another document or a refused read is read again; and what is taken
// stays: with Type Extrude a curve that bounds no profile (mitcad#2594), of
// a 3D sketch one in its sketch plane that is no reference curve
// (mitcad#1550). A 3D sketch's own answer, the whole sketch, is read once
// too, for walls and for paths (mitcad#6639). The types of a sketch's curves,
// which an edited feature's inputs ask curve by curve, take one read of the
// sketch (mitcad#6640). A 3D sketch's closed flat loop out of its sketch
// plane is a profile by its curves (mitcad#7383).
#include "UnitTests.hpp"
#include "commands/SketchCurvePicks.hpp"

#include <cstdio>
#include <memory>
#include <optional>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

#include <TopoDS_Shape.hxx>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_curve_picks.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using mitcad::cmd::boundsNoProfile;
using mitcad::cmd::hasOpenEnd;
using mitcad::cmd::holdsSpatialLoop;
using mitcad::cmd::isSpatialSketch;
using mitcad::cmd::openCurveTakes;
using mitcad::cmd::planeCurveRefusal;
using mitcad::cmd::planeCurveTakes;
using mitcad::cmd::profileCurveRefusal;
using mitcad::cmd::sketchCurveType;
using mitcad::cmd::spatialLoopItems;
using mitcad::cmd::spatialLoopOf;
using mitcad::cmd::spatialPathTakes;

constexpr int kCurves = 100;
const char* const kLoop = "r{c1[c50],c50[c1]}";

QString curveId(int number) { return QStringLiteral("c%1").arg(number); }

SelectionItem curve(const char* sketch, int number) {
  return {SelectKind::SketchCurve, QString::fromLatin1(sketch), curveId(number), QStringLiteral("line"), QString()};
}

QJsonObject row(const char* sketch, const char* region) {
  return QJsonObject{{QStringLiteral("sketch"), QString::fromLatin1(sketch)},
                     {QStringLiteral("region"), QString::fromLatin1(region)}};
}

// A model with a 2D sketch F1 on a body's face and a 3D sketch F7, each of
// a hundred curves, whose answers count what is asked. F1's c1 to c4 bound
// a profile and its c5 another, whose key also names c60, another sketch's
// curve, in the edge of the face it is bounded by. F7's c1 to c4 bound its
// profile; its c50 lies out of the sketch plane and its c51 is a reference
// curve; its curves are one chain. Its c1 and c50 bound a loop that leans
// out of the sketch plane (mitcad#7383).
class CountingModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& request) const override {
    if (busy) {
      ++askedBusy; // the window stops the program here in a debug build
      throw std::runtime_error("the model is busy");
    }
    const QString name = request.value(QStringLiteral("query")).toString();
    const QString uid = request.value(QStringLiteral("uid")).toString();
    if (name == QStringLiteral("feature")) {
      ++features;
      if (!request.value(QStringLiteral("brief")).toBool()) {
        ++wholeFeatures;
      }
      if (uid != QStringLiteral("F1") && uid != QStringLiteral("F7")) {
        throw std::runtime_error("no such feature");
      }
      const bool spatial = uid == QStringLiteral("F7") || converted;
      return QJsonObject{{QStringLiteral("uid"), uid},
                         {QStringLiteral("type"), spatial ? QStringLiteral("spatial_sketch") : QStringLiteral("sketch")}};
    }
    if (name == QStringLiteral("profiles")) {
      ++profiles;
      if (refuseProfiles) {
        throw std::runtime_error("not now");
      }
      const QString only = request.value(QStringLiteral("sketch")).toString();
      if (only == QStringLiteral("F7")) {
        throw std::runtime_error("F7 is not a sketch: F7 is a spatial_sketch");
      }
      QJsonArray rows;
      if (only.isEmpty() || only == QStringLiteral("F1")) {
        rows.append(row("F1", "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"));
        rows.append(row("F1", "r{c5,b{E{F2:end(r{c60})|F2:side(c60)}}}"));
        if (closed) {
          rows.append(row("F1", "r{c80}"));
        }
      }
      if (only.isEmpty()) {
        rows.append(row("F7", "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"));
      }
      return rows;
    }
    if (name == QStringLiteral("sketch")) {
      ++sketches;
      if (refuseSketch || uid != QStringLiteral("F1")) {
        throw std::runtime_error("no such sketch");
      }
      QJsonArray entities;
      for (int i = 1; i <= kCurves; ++i) {
        entities.append(QJsonObject{{QStringLiteral("id"), curveId(i)}, {QStringLiteral("type"), planarType(i)}});
      }
      // An end of c60 meets nothing; at c70 a closed outline breaks.
      const QJsonArray ends{QJsonObject{{QStringLiteral("curve"), curveId(60)}},
                            QJsonObject{{QStringLiteral("curve"), curveId(70)}, {QStringLiteral("loop_break"), true}}};
      return QJsonObject{{QStringLiteral("entities"), entities}, {QStringLiteral("open_ends"), ends}};
    }
    if (name == QStringLiteral("sketch3d") && uid == QStringLiteral("F7")) {
      ++sketches3d;
      if (refuseSketch3d) {
        throw std::runtime_error("not now");
      }
      QJsonArray curves;
      QJsonArray inPlane;
      for (int i = 1; i <= kCurves; ++i) {
        curves.append(QJsonObject{{QStringLiteral("id"), curveId(i)},
                                  {QStringLiteral("type"), i == 51 ? QStringLiteral("reference") : QStringLiteral("line")}});
        if ((i != 50 || flattened) && i != 51) {
          inPlane.append(curveId(i));
        }
      }
      const QJsonObject chain{
          {QStringLiteral("path"), QJsonObject{{QStringLiteral("curves"), QJsonArray{curveId(1), curveId(2)}}}}};
      QJsonObject answer{{QStringLiteral("name"), QStringLiteral("3DSketch1")},
                         {QStringLiteral("curves"), curves},
                         {QStringLiteral("chains"), twoChains ? QJsonArray{chain, chain} : QJsonArray{chain}}};
      if (!unsolved) {
        answer.insert(QStringLiteral("plane_curves"), inPlane);
      }
      return answer;
    }
    if (name == QStringLiteral("spatial_profiles")) {
      ++loops;
      if (refuseLoops) {
        throw std::runtime_error("not now");
      }
      // Of one sketch, or those a feature's profile of curves takes.
      const QJsonArray taken = request.value(QStringLiteral("profile_curves")).toArray();
      const bool leans = request.contains(QStringLiteral("profile_curves"))
                             ? taken.at(0).toObject().value(QStringLiteral("curves")).toArray().contains(curveId(50))
                             : request.value(QStringLiteral("sketch")).toString() == QStringLiteral("F7");
      if (!leans || flattened) {
        return QJsonArray();
      }
      QJsonObject loop = row("F7", kLoop);
      loop.insert(QStringLiteral("profile_curves"),
                  QJsonArray{QJsonObject{{QStringLiteral("sketch"), QStringLiteral("F7")},
                                         {QStringLiteral("curves"), QJsonArray{curveId(1), curveId(50)}}}});
      loop.insert(QStringLiteral("frame"), QJsonObject{{QStringLiteral("normal"), QJsonArray{0.0, -0.6, 0.8}}});
      return QJsonArray{loop};
    }
    throw std::runtime_error("not asked here");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
  std::optional<ModelState> modelState() const override { return busy ? std::nullopt : state; }
  bool modelBusy() const override { return busy; }

  // F1's curves are of four types in turn.
  QString planarType(int number) const {
    static const QStringList types{QStringLiteral("line"), QStringLiteral("arc"), QStringLiteral("circle"),
                                   QStringLiteral("spline")};
    return types.at((number + (redrawn ? 1 : 0)) % 4);
  }

  void forget() const { features = wholeFeatures = profiles = sketches = sketches3d = loops = 0; }

  std::optional<ModelState> state = ModelState{nullptr, 1};
  bool closed = false;         // F1's c80 drawn closed
  bool converted = false;      // F1 made a 3D sketch
  bool refuseProfiles = false; // the `profiles` query refused
  bool flattened = false;      // F7's c50 moved into the sketch plane
  bool twoChains = false;      // F7's curves in two chains
  bool unsolved = false;       // F7 did not solve
  bool refuseSketch3d = false; // the `sketch3d` query refused
  bool redrawn = false;        // F1's curves of other types
  bool refuseSketch = false;   // the `sketch` query refused
  bool refuseLoops = false;    // the `spatial_profiles` query refused
  bool busy = false;           // a job computes the model

  mutable int features = 0;
  mutable int wholeFeatures = 0; // of them, those with what the sketch draws
  mutable int profiles = 0;
  mutable int sketches = 0;
  mutable int sketches3d = 0;
  mutable int loops = 0;
  mutable int askedBusy = 0; // queries while a job computes the model
};

// The curves of a sketch that Extrude takes, asked one after another as the
// view asks a window's.
QStringList takenOf(const char* sketch, const CommandContext& model) {
  QStringList taken;
  for (int i = 1; i <= kCurves; ++i) {
    if (openCurveTakes(curve(sketch, i), model)) {
      taken << curveId(i);
    }
  }
  return taken;
}

// Those a path input takes, of a kind of curve that is looked up (a line,
// an arc and a spline are pieces of a path in any sketch).
QStringList pathPiecesOf(const char* sketch, const CommandContext& model) {
  QStringList taken;
  for (int i = 1; i <= kCurves; ++i) {
    SelectionItem item = curve(sketch, i);
    item.geometry = QStringLiteral("circle");
    if (spatialPathTakes(item, model)) {
      taken << curveId(i);
    }
  }
  return taken;
}

SelectionItem whole(SelectKind kind, const char* sketch) {
  return {kind, QString::fromLatin1(sketch), QString(), QString(), QString()};
}

QStringList allBut(const QStringList& left) {
  QStringList ids;
  for (int i = 1; i <= kCurves; ++i) {
    if (!left.contains(curveId(i))) {
      ids << curveId(i);
    }
  }
  return ids;
}

const QStringList kOpenF1 = allBut({QStringLiteral("c1"), QStringLiteral("c2"), QStringLiteral("c3"),
                                    QStringLiteral("c4"), QStringLiteral("c5")});
const QStringList kOpenF7 = allBut({QStringLiteral("c1"), QStringLiteral("c2"), QStringLiteral("c3"),
                                    QStringLiteral("c4"), QStringLiteral("c50"), QStringLiteral("c51")});

// A pass over the 100 curves of a 2D sketch.
void planarTests() {
  const CountingModel model{};
  CHECK(takenOf("F1", model) == kOpenF1);
  CHECK(model.features == 1);
  CHECK(model.wholeFeatures == 0);
  CHECK(model.profiles == 1);
  // The pointer moved over them again: nothing read.
  model.forget();
  CHECK(!openCurveTakes(curve("F1", 1), model));
  CHECK(openCurveTakes(curve("F1", 60), model));
  CHECK(planeCurveTakes(curve("F1", 1), model)); // as Thin Extrude takes it
  CHECK(model.features == 0 && model.profiles == 0);
  // A path takes every curve of a 2D sketch, and not the sketch whole.
  CHECK(pathPiecesOf("F1", model) == allBut({}));
  CHECK(!spatialPathTakes(whole(SelectKind::Sketch, "F1"), model));
  CHECK(model.features == 0 && model.sketches3d == 0);
}

// And of a 3D sketch, which the `profiles` query's `sketch` refuses.
void spatialTests() {
  const CountingModel model{};
  CHECK(takenOf("F7", model) == kOpenF7);
  CHECK(model.features == 1);
  CHECK(model.wholeFeatures == 0);
  CHECK(model.profiles == 1);
  CHECK(model.sketches3d == 1);
  CHECK(planeCurveTakes(curve("F7", 1), model));
  CHECK(planeCurveRefusal(curve("F7", 50), model).contains(QStringLiteral("does not lie in its sketch plane")));
  CHECK(planeCurveRefusal(curve("F7", 51), model).contains(QStringLiteral("is a reference curve")));
  // The two sketches side by side: each read once.
  model.forget();
  CHECK(openCurveTakes(curve("F1", 6), model) && openCurveTakes(curve("F7", 6), model));
  CHECK(openCurveTakes(curve("F1", 7), model) && openCurveTakes(curve("F7", 7), model));
  CHECK(model.features == 1 && model.profiles == 1);
  CHECK(model.sketches3d == 0);
}

SelectionItem profile(const char* sketch, const char* region) {
  return {SelectKind::Profile, QString::fromLatin1(sketch), QString::fromLatin1(region), QStringLiteral("plane"),
          QString()};
}

QJsonArray entriesOf(const char* sketch, int first, int second) {
  return {QJsonObject{{QStringLiteral("sketch"), QString::fromLatin1(sketch)},
                      {QStringLiteral("curves"), QJsonArray{curveId(first), curveId(second)}}}};
}

// The 3D sketch's loop out of its sketch plane (mitcad#7383): the profile
// of curves it is written as and its own plane, none of them for the region
// in the sketch plane; read once, gone with the loop, asked again after a
// refusal; an edited feature's curves back as the loop; and a click on one
// of its curves told to go inside.
void spatialLoopTests() {
  CountingModel model;
  const SelectionItem loop = profile("F7", kLoop);
  const SelectionItem region = profile("F7", "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}");
  model.refuseLoops = true;
  CHECK(!spatialLoopOf(loop, model));
  model.refuseLoops = false;
  model.forget();
  const auto found = spatialLoopOf(loop, model);
  CHECK(found && found->entry == entriesOf("F7", 1, 50).at(0).toObject());
  CHECK(found && found->frame.value(QStringLiteral("normal")).toArray().size() == 3);
  CHECK(!spatialLoopOf(region, model) && !spatialLoopOf(curve("F7", 50), model));
  CHECK(!spatialLoopOf(profile("F1", kLoop), model));
  CHECK(holdsSpatialLoop({region, loop}, model) && !holdsSpatialLoop({region}, model));
  CHECK(profileCurveRefusal(curve("F7", 50), model).contains(QStringLiteral("click inside the profile")));
  CHECK(profileCurveRefusal(curve("F7", 51), model).contains(QStringLiteral("is a reference curve")));
  CHECK(profileCurveRefusal(curve("F7", 1), model).isEmpty());
  CHECK(model.loops == 1);

  const auto loaded = spatialLoopItems(entriesOf("F7", 50, 1), model);
  CHECK(loaded && *loaded == mitcad::Selection{loop});
  CHECK(!spatialLoopItems(entriesOf("F7", 1, 2), model)); // in the sketch plane
  CHECK(!spatialLoopItems(entriesOf("F1", 1, 50), model));

  model.flattened = true;
  model.state->changes = 2;
  CHECK(!spatialLoopOf(loop, model) && !spatialLoopItems(entriesOf("F7", 1, 50), model));
}

// While a preview computes, a panel looks at which of its rows show (a drag
// let go, a value box closed): the profiles held are what they were last
// read as, and the model is not asked, for a 2D sketch's region either.
void busyLoopTests() {
  CountingModel model;
  const SelectionItem loop = profile("F7", kLoop);
  const SelectionItem region = profile("F1", "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}");
  model.busy = true;
  CHECK(!holdsSpatialLoop({region}, model) && !holdsSpatialLoop({loop}, model)); // never read
  model.busy = false;
  CHECK(!holdsSpatialLoop({region}, model) && holdsSpatialLoop({loop}, model));
  model.busy = true;
  CHECK(!holdsSpatialLoop({region}, model) && holdsSpatialLoop({region, loop}, model));
  const auto held = spatialLoopOf(loop, model);
  CHECK(held && held->entry == entriesOf("F7", 1, 50).at(0).toObject());
  // The job over and the loop gone with it: known at the next look, and to
  // the job after that.
  model.busy = false;
  model.flattened = true;
  model.state->changes = 2;
  CHECK(!holdsSpatialLoop({loop}, model));
  model.busy = true;
  CHECK(!holdsSpatialLoop({loop}, model));
  CHECK(model.askedBusy == 0);

  // An edit's loop, loaded right before the edit's first job.
  CountingModel edited;
  CHECK(spatialLoopItems(entriesOf("F7", 1, 50), edited).has_value());
  edited.busy = true;
  CHECK(holdsSpatialLoop({loop}, edited) && edited.askedBusy == 0);
}

// A path input's pass over the 3D sketch, and the sketch picked whole.
void pathTests() {
  const CountingModel model{};
  CHECK(spatialPathTakes(curve("F7", 51), model)); // a line by its pick: not looked up
  CHECK(model.features == 0 && model.sketches3d == 0);
  CHECK(pathPiecesOf("F7", model) == allBut({QStringLiteral("c51")}));
  CHECK(spatialPathTakes(whole(SelectKind::Sketch, "F7"), model));
  CHECK(spatialPathTakes(whole(SelectKind::Feature, "F7"), model));
  CHECK(!planeCurveTakes(curve("F7", 50), model));
  CHECK(model.features == 1 && model.wholeFeatures == 0);
  CHECK(model.sketches3d == 1);
  // An Intersection Curve's curve and an edge: taken, nothing read. A
  // feature that is no sketch: not taken.
  model.forget();
  CHECK(spatialPathTakes(mitcad::featureCurveItem(QStringLiteral("F9")), model));
  CHECK(spatialPathTakes({SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("e"), QString(), QString()}, model));
  CHECK(model.features == 0 && model.sketches3d == 0);
  CHECK(!spatialPathTakes(whole(SelectKind::Feature, "F9"), model));
}

// What is kept is of one state of one document.
void changeTests() {
  CountingModel model;
  CHECK(openCurveTakes(curve("F1", 80), model));
  model.closed = true;
  model.state->changes = 2;
  model.forget();
  CHECK(!openCurveTakes(curve("F1", 80), model));
  CHECK(!openCurveTakes(curve("F1", 80), model));
  CHECK(model.features == 1 && model.profiles == 1);
  // Converted to a 3D sketch.
  CHECK(!isSpatialSketch(QStringLiteral("F1"), model));
  model.converted = true;
  model.state->changes = 3;
  CHECK(isSpatialSketch(QStringLiteral("F1"), model));
  // Another document, the count as it was.
  model.converted = false;
  model.closed = false;
  model.state->document = &model;
  CHECK(!isSpatialSketch(QStringLiteral("F1"), model));
  CHECK(openCurveTakes(curve("F1", 80), model));
  // A 3D sketch's curve moved into the sketch plane, its chain cut in two.
  CHECK(!planeCurveTakes(curve("F7", 50), model));
  CHECK(spatialPathTakes(whole(SelectKind::Sketch, "F7"), model));
  model.flattened = true;
  model.twoChains = true;
  model.state->changes = 4;
  model.forget();
  CHECK(planeCurveTakes(curve("F7", 50), model));
  CHECK(!spatialPathTakes(whole(SelectKind::Sketch, "F7"), model));
  CHECK(model.sketches3d == 1);
  // It no longer solves: every curve taken, the model says what is wrong.
  model.unsolved = true;
  model.state->changes = 5;
  CHECK(planeCurveTakes(curve("F7", 50), model) && planeCurveTakes(curve("F7", 51), model));
}

// A context that cannot tell its state (a job computes the model): the same
// answers, each read anew.
void statelessTests() {
  CountingModel model;
  model.state.reset();
  CHECK(takenOf("F1", model) == kOpenF1);
  CHECK(model.profiles == kCurves);
  CHECK(takenOf("F7", model) == kOpenF7);
  CHECK(model.sketches3d == kCurves);
  CHECK(pathPiecesOf("F7", model) == allBut({QStringLiteral("c51")}));
  model.closed = true;
  CHECK(!openCurveTakes(curve("F1", 80), model));
}

// A read the model refuses takes nothing and is asked again; a curve whose
// 3D sketch it refuses is taken, as a 2D sketch's.
void refusedTests() {
  CountingModel model;
  model.refuseSketch3d = true;
  CHECK(planeCurveTakes(curve("F7", 50), model));
  CHECK(!spatialPathTakes(whole(SelectKind::Sketch, "F7"), model));
  model.refuseSketch3d = false;
  CHECK(!planeCurveTakes(curve("F7", 50), model));
  CHECK(spatialPathTakes(whole(SelectKind::Sketch, "F7"), model));
  model.refuseProfiles = true;
  CHECK(!openCurveTakes(curve("F1", 6), model));
  model.refuseProfiles = false;
  CHECK(openCurveTakes(curve("F1", 6), model));
  CHECK(!isSpatialSketch(QStringLiteral("F9"), model));
  model.forget();
  CHECK(!isSpatialSketch(QString(), model));
  CHECK(model.features == 0);
  // A text's outline and an item that is no sketch curve: not asked for.
  CHECK(!boundsNoProfile({SelectKind::SketchCurve, QStringLiteral("F1"), QStringLiteral("t5"), QString(), QString()},
                         model));
  CHECK(!boundsNoProfile({SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("c6"), QString(), QString()},
                         model));
  CHECK(model.profiles == 0);
}

// The types of all of a sketch's curves, asked one after another as an
// edited feature's inputs ask them.
QStringList typesOf(const char* sketch, const CommandContext& model) {
  QStringList types;
  for (int i = 1; i <= kCurves; ++i) {
    types << sketchCurveType(QString::fromLatin1(sketch), curveId(i), model);
  }
  return types;
}

// Those the sketch's own answer gives, by the list that holds its curves.
QStringList answeredTypes(const char* query, const char* list, const char* sketch, const CommandContext& model) {
  const QJsonObject answer = model.queryObject(
      {{QStringLiteral("query"), QString::fromLatin1(query)}, {QStringLiteral("uid"), QString::fromLatin1(sketch)}});
  QStringList types;
  for (const QJsonValue& value : answer.value(QString::fromLatin1(list)).toArray()) {
    types << value.toObject().value(QStringLiteral("type")).toString();
  }
  return types;
}

// The curves' types of an edited feature (mitcad#6640).
void typeTests() {
  CountingModel model;
  const QStringList planar = answeredTypes("sketch", "entities", "F1", model);
  const QStringList spatial = answeredTypes("sketch3d", "curves", "F7", model);
  CHECK(planar.size() == kCurves && spatial.size() == kCurves);
  model.forget();
  CHECK(typesOf("F1", model) == planar);
  CHECK(model.sketches == 1 && model.sketches3d == 0);
  CHECK(model.features == 1 && model.wholeFeatures == 0);
  model.forget();
  CHECK(typesOf("F7", model) == spatial);
  CHECK(model.sketches3d == 1 && model.sketches == 0);
  // The pick tests' read of the 3D sketch is the same one.
  CHECK(!planeCurveTakes(curve("F7", 50), model));
  CHECK(model.sketches3d == 1);
  // A curve the sketch does not have, and a sketch the model does not know.
  CHECK(sketchCurveType(QStringLiteral("F1"), QStringLiteral("c999"), model).isEmpty());
  CHECK(sketchCurveType(QStringLiteral("F7"), QStringLiteral("c999"), model).isEmpty());
  CHECK(sketchCurveType(QStringLiteral("F9"), QStringLiteral("c1"), model).isEmpty());
  // The sketch redrawn: read again, once.
  model.redrawn = true;
  model.state->changes = 2;
  const QStringList redrawn = answeredTypes("sketch", "entities", "F1", model);
  CHECK(redrawn != planar);
  model.forget();
  CHECK(typesOf("F1", model) == redrawn);
  CHECK(model.sketches == 1);
  // A read the model refuses gives no type and is asked again.
  model.state->changes = 3;
  model.refuseSketch = true;
  CHECK(sketchCurveType(QStringLiteral("F1"), curveId(1), model).isEmpty());
  model.refuseSketch = false;
  CHECK(typesOf("F1", model) == redrawn);
  // While a job computes the model nothing is kept: the same types.
  model.state.reset();
  CHECK(typesOf("F1", model) == redrawn);
  CHECK(typesOf("F7", model) == spatial);
}

// What a command's handles stand on (CommandContext::handleFacts,
// mitcad#8055): kept from one making of the handles to the next while one is
// dragged, and worked out anew once the model may have changed, the shown
// bodies did, a job computes the model or no handle is held. A middle kept
// too long would have the handles stand where the component was.
void handleFactsTests() {
  CountingModel model;
  const QString items = QStringLiteral("component O1");
  const auto keeps = [&model, &items] {
    const CommandContext::HandleFacts* facts = model.handleFacts();
    return facts != nullptr && facts->middles.contains(items);
  };
  const auto work = [&model, &items] {
    if (CommandContext::HandleFacts* facts = model.handleFacts()) {
      facts->middles.insert(items, std::nullopt);
    }
  };
  CHECK(model.handleFacts() == nullptr); // no handles are made
  {
    const CommandContext::KeptHandleFacts step(model, true);
    CHECK(!keeps());
    work();
    CHECK(keeps()); // for the next handle
  }
  CHECK(model.handleFacts() == nullptr);
  {
    const CommandContext::KeptHandleFacts step(model, true);
    CHECK(keeps()); // for the drag's next step
    model.state->changes = 2;
    CHECK(!keeps());
    work();
  }
  model.forgetHandleFacts(); // other bodies are shown
  {
    const CommandContext::KeptHandleFacts step(model, true);
    CHECK(!keeps());
    work();
    model.busy = true;
    CHECK(model.handleFacts() == nullptr);
    model.busy = false;
    CHECK(!keeps());
    work();
  }
  {
    const CommandContext::KeptHandleFacts released(model, false);
    CHECK(!keeps());
    work();
    CHECK(keeps());
  }
  const CommandContext::KeptHandleFacts next(model, true);
  CHECK(!keeps());
}

// Which curves have an open end (mitcad#8067), of the read their types take:
// not one named by a join where a closed outline is lost, nor a 3D sketch's.
void openEndTests() {
  CountingModel model;
  CHECK(hasOpenEnd(curve("F1", 60), model));
  CHECK(!hasOpenEnd(curve("F1", 61), model));
  CHECK(!hasOpenEnd(curve("F1", 70), model));
  CHECK(sketchCurveType(QStringLiteral("F1"), curveId(60), model) == model.planarType(60));
  CHECK(model.sketches == 1);
  CHECK(!hasOpenEnd(curve("F7", 60), model));
  CHECK(model.sketches == 1);
  // A read the model refuses says no and is asked again.
  model.state->changes = 2;
  model.refuseSketch = true;
  CHECK(!hasOpenEnd(curve("F1", 60), model));
  model.refuseSketch = false;
  CHECK(hasOpenEnd(curve("F1", 60), model));
}

} // namespace

int sketchCurvePicksTests() {
  failures = 0;
  planarTests();
  spatialTests();
  spatialLoopTests();
  busyLoopTests();
  pathTests();
  changeTests();
  statelessTests();
  refusedTests();
  typeTests();
  openEndTests();
  handleFactsTests();
  if (failures == 0) {
    std::printf("sketch curve picks tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(sketchCurvePicksTests);
