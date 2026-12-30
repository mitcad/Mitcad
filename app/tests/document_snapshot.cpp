// SPDX-License-Identifier: MIT
// The document snapshot's feature lookup (mitcad#833): a feature found by
// its uid through the index read() makes, as the browser and the view look
// one up per row, body and profile of a design with thousands of features;
// a missing uid; and a snapshot whose features were added otherwise. A
// feature's remarks (mitcad#1914) mark nothing in the timeline. Curve
// features as the model marks them and by their types (mitcad#5358). A
// Flat Pack's icon (mitcad#5940). The key changes with every list the
// Browser shows (mitcad#6412).
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"

#include <cstdio>
#include <memory>
#include <utility>

#include <QByteArray>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "document_snapshot.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model whose timeline has `count` features F1..F<count>, the even ones
// sketches; every other query has an empty answer.
class TimelineModel : public CommandContext {
public:
  explicit TimelineModel(QJsonObject timeline) : m_timeline(std::move(timeline)) {}
  explicit TimelineModel(int count) {
    QJsonArray features;
    for (int i = 1; i <= count; ++i) {
      features.append(QJsonObject{{QStringLiteral("uid"), QStringLiteral("F%1").arg(i)},
                                  {QStringLiteral("name"), QStringLiteral("Feature%1").arg(i)},
                                  {QStringLiteral("type"), i % 2 == 0 ? QStringLiteral("sketch")
                                                                      : QStringLiteral("extrude")},
                                  {QStringLiteral("status"), QStringLiteral("ok")}});
    }
    m_timeline = QJsonObject{{QStringLiteral("features"), features}, {QStringLiteral("marker"), count}};
  }

  QJsonValue query(const QJsonObject& query) const override {
    if (query.value(QStringLiteral("query")).toString() == QStringLiteral("timeline")) {
      return m_timeline;
    }
    return QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QJsonObject m_timeline;
};

void readTests() {
  const TimelineModel model(5000);
  const DocumentSnapshot snapshot = DocumentSnapshot::read(model);
  CHECK(snapshot.features.size() == 5000);
  CHECK(snapshot.featureIndex.size() == 5000);
  for (int i = 1; i <= 5000; ++i) {
    const DocumentSnapshot::Feature* found = snapshot.feature(QStringLiteral("F%1").arg(i));
    CHECK(found != nullptr && found->name == QStringLiteral("Feature%1").arg(i) && found->index == i - 1);
  }
  const DocumentSnapshot::Feature* sketch = snapshot.feature(QStringLiteral("F42"));
  CHECK(sketch != nullptr && sketch->isSketch());
  CHECK(snapshot.feature(QStringLiteral("F5001")) == nullptr);
  CHECK(snapshot.feature(QString()) == nullptr);
  // A copy keeps its index with its features.
  const DocumentSnapshot copy = snapshot;
  const DocumentSnapshot::Feature* copied = copy.feature(QStringLiteral("F7"));
  CHECK(copied != nullptr && copied == &copy.features.at(6));
}

void handMadeTests() {
  // Features appended without the index (a test's snapshot) are still found.
  DocumentSnapshot snapshot;
  CHECK(snapshot.feature(QStringLiteral("F1")) == nullptr);
  DocumentSnapshot::Feature feature;
  feature.uid = QStringLiteral("F1");
  feature.name = QStringLiteral("Sketch1");
  snapshot.features.append(feature);
  feature.uid = QStringLiteral("F2");
  feature.name = QStringLiteral("Extrude1");
  snapshot.features.append(feature);
  const DocumentSnapshot::Feature* found = snapshot.feature(QStringLiteral("F2"));
  CHECK(found != nullptr && found->name == QStringLiteral("Extrude1"));
  CHECK(snapshot.feature(QStringLiteral("F3")) == nullptr);
}

// A 2D sketch turned into a 3D sketch in place (mitcad#1544) keeps its uid
// and name; its type, and with it its kind and icon, changes.
void convertedSketchTests() {
  DocumentSnapshot::Feature feature;
  feature.uid = QStringLiteral("F1");
  feature.name = QStringLiteral("Sketch1");
  feature.type = QStringLiteral("sketch");
  CHECK(feature.isSketch() && !feature.isSpatialSketch() && feature.isAnySketch());
  CHECK(featureIcon(feature.type) == QStringLiteral("sketch-feature"));
  feature.type = QStringLiteral("spatial_sketch");
  CHECK(!feature.isSketch() && feature.isSpatialSketch() && feature.isAnySketch());
  CHECK(featureIcon(feature.type) == QStringLiteral("sketch-3d-feature"));
}

// A fillet whose tangent chain stops short (mitcad#1914): the timeline
// gives the remark as an information notice with its places and in its
// `remarks`, its level none. The snapshot's feature is not noted (no
// badge, no tooltip line) and takes neither the remark's message nor its
// places; a warning beside it is kept with its places.
void remarkTests() {
  const QString remark =
      QStringLiteral("The fillet's tangent chain stops where other sharp edges meet: 2 edges that continue "
                     "it are left sharp.");
  QJsonArray edges;
  edges.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("edge")},
                           {QStringLiteral("body"), QStringLiteral("F2.b0")},
                           {QStringLiteral("name"), QStringLiteral("E{F2:a|F2:b}")}});
  QJsonArray remarks;
  remarks.append(remark);
  const QJsonObject remarkNotice{{QStringLiteral("level"), QStringLiteral("info")},
                                 {QStringLiteral("message"), remark},
                                 {QStringLiteral("target"), QStringLiteral("F3")},
                                 {QStringLiteral("places"), edges}};
  QJsonArray notices;
  notices.append(remarkNotice);
  QJsonObject fillet{{QStringLiteral("uid"), QStringLiteral("F3")},
                     {QStringLiteral("name"), QStringLiteral("Fillet1")},
                     {QStringLiteral("type"), QStringLiteral("fillet")},
                     {QStringLiteral("status"), QStringLiteral("ok")},
                     {QStringLiteral("level"), QJsonValue()},
                     {QStringLiteral("notices"), notices},
                     {QStringLiteral("remarks"), remarks}};
  QJsonArray features;
  features.append(fillet);
  {
    const TimelineModel model(QJsonObject{{QStringLiteral("features"), features}, {QStringLiteral("marker"), 1}});
    const DocumentSnapshot snapshot = DocumentSnapshot::read(model);
    const DocumentSnapshot::Feature* found = snapshot.feature(QStringLiteral("F3"));
    CHECK(found != nullptr);
    if (found != nullptr) {
      CHECK(!found->noted());
      CHECK(found->error.isEmpty());
      CHECK(found->places.isEmpty());
      CHECK(found->status == QStringLiteral("ok"));
    }
  }
  // With a warning too: the warning's message and places, not the remark's.
  QJsonArray point;
  point.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                           {QStringLiteral("at"), QJsonArray{1.0, 2.0, 3.0}}});
  QJsonArray both;
  both.append(QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                          {QStringLiteral("message"), QStringLiteral("The fillet folds back on itself")},
                          {QStringLiteral("target"), QStringLiteral("F3")},
                          {QStringLiteral("places"), point}});
  both.append(remarkNotice);
  fillet.insert(QStringLiteral("status"), QStringLiteral("warning"));
  fillet.insert(QStringLiteral("level"), QStringLiteral("warning"));
  fillet.insert(QStringLiteral("notices"), both);
  QJsonArray warned;
  warned.append(fillet);
  const TimelineModel model(QJsonObject{{QStringLiteral("features"), warned}, {QStringLiteral("marker"), 1}});
  const DocumentSnapshot snapshot = DocumentSnapshot::read(model);
  const DocumentSnapshot::Feature* found = snapshot.feature(QStringLiteral("F3"));
  CHECK(found != nullptr);
  if (found != nullptr) {
    CHECK(found->error == QStringLiteral("The fillet folds back on itself"));
    CHECK(found->places == point);
  }
}

// Curve features (mitcad#5358, GitHub mitcad/Mitcad#1727): an Offset Curve
// and a Curve on Face are curve features by their type, as the model's
// FeatureDef::CURVE_FEATURE_TYPES has them (its test reads makesCurve's
// list): construction geometry with a light bulb. A feature the model marks
// `curve_feature` is one whatever its type, so that a new curve type is
// never missed; an Extrude is none.
void curveFeatureTests() {
  QJsonArray features;
  const auto add = [&features](const char* uid, const char* type, bool marked) {
    QJsonObject feature{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                        {QStringLiteral("name"), QString::fromLatin1(uid)},
                        {QStringLiteral("type"), QString::fromLatin1(type)},
                        {QStringLiteral("status"), QStringLiteral("ok")},
                        {QStringLiteral("visible"), true}};
    if (marked) {
      feature.insert(QStringLiteral("curve_feature"), true);
    }
    features.append(feature);
  };
  add("F1", "extrude", false);
  add("F2", "offset_curve", true);
  add("F3", "curve_on_face", true);
  add("F4", "a_future_curve", true);
  add("F5", "offset_curve", false);
  const TimelineModel model(QJsonObject{{QStringLiteral("features"), features}, {QStringLiteral("marker"), 5}});
  const DocumentSnapshot snapshot = DocumentSnapshot::read(model);
  for (const char* uid : {"F2", "F3", "F4", "F5"}) {
    const DocumentSnapshot::Feature* found = snapshot.feature(QString::fromLatin1(uid));
    CHECK(found != nullptr);
    if (found != nullptr) {
      CHECK(found->makesCurve());
      CHECK(found->isConstruction());
      CHECK(snapshot.featureShown.contains(found->uid));
    }
  }
  const DocumentSnapshot::Feature* extrude = snapshot.feature(QStringLiteral("F1"));
  CHECK(extrude != nullptr && !extrude->makesCurve() && !extrude->isConstruction());
  CHECK(DocumentSnapshot::Feature::makesCurve(QStringLiteral("offset_curve")));
  CHECK(DocumentSnapshot::Feature::makesCurve(QStringLiteral("curve_on_face")));
  // Silhouette Curve (mitcad#7003), with its own icon.
  CHECK(DocumentSnapshot::Feature::makesCurve(QStringLiteral("silhouette_curve")));
  CHECK(featureIcon(QStringLiteral("silhouette_curve")) == QStringLiteral("silhouette-curve"));
  CHECK(QFile::exists(QStringLiteral(":/icons/silhouette-curve.svg")));
  CHECK(!DocumentSnapshot::Feature::makesCurve(QStringLiteral("a_future_curve")));
}

// A Flat Pack in the timeline (mitcad#5940) shows its command's drawing,
// which is in the icons, not the generic feature icon.
void flatPackIconTests() {
  CHECK(featureIcon(QStringLiteral("flat_pack")) == QStringLiteral("cut-sheet"));
  CHECK(QFile::exists(QStringLiteral(":/icons/cut-sheet.svg")));
}

// A model that gives one query an answer of its own; every other is empty.
class AnswerModel : public CommandContext {
public:
  AnswerModel(QString name, QJsonValue answer) : m_name(std::move(name)), m_answer(std::move(answer)) {}

  QJsonValue query(const QJsonObject& query) const override {
    return query.value(QStringLiteral("query")).toString() == m_name ? m_answer : QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QString m_name;
  QJsonValue m_answer;
};

QByteArray keyWith(const char* query, const QJsonValue& answer) {
  return DocumentSnapshot::read(AnswerModel(QString::fromLatin1(query), answer)).key;
}

// The Browser is rebuilt when the key changes (mitcad#6412, GitHub
// mitcad/Mitcad#1904: a deleted sketch block kept its row): an item added
// to any of the lists read() gathers changes it, whichever list it is.
void keyListTests() {
  struct List {
    const char* query;
    const char* field; // of the answer's object; nullptr: the answer is the list
  };
  static const List kLists[] = {
      {"named_views", nullptr},       {"analyses", nullptr},         {"joints", "joints"},
      {"sheet_bodies", nullptr},      {"motion_studies", nullptr},   {"contact_sets", nullptr},
      {"assembly_positions", "positions"}, {"measurements", nullptr}, {"drawings", nullptr},
      {"image_references", nullptr},  {"sketch_blocks", "blocks"},   {"selection_sets", nullptr},
      {"point_clouds", nullptr},      {"decals", nullptr},           {"explode_views", nullptr},
      {"construction_sets", nullptr}, {"cam_setups", "setups"},      {"cam_setups", "machines"},
      {"build_mounts", "mounts"},     {"display_states", nullptr},   {"purchased_items", "items"},
      {"simulation_studies", nullptr}, {"build_piping_cells", "cells"},
  };
  for (const List& list : kLists) {
    const auto answer = [&list](const QJsonArray& items) {
      return list.field == nullptr ? QJsonValue(items)
                                   : QJsonValue(QJsonObject{{QString::fromLatin1(list.field), items}});
    };
    QJsonArray one;
    one.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("Item")}});
    if (keyWith(list.query, answer(one)) == keyWith(list.query, answer(QJsonArray()))) {
      std::fprintf(stderr, "document_snapshot.cpp: the key leaves out %s\n", list.query);
      ++failures;
    }
  }
}

// A sketch block's row shows its name and how many instances it has: both
// are in the key, its outline is not, and equal answers give equal keys.
void sketchBlockKeyTests() {
  const auto blocks = [](const char* name, int instances, double length) {
    QJsonArray outline;
    outline.append(length);
    QJsonArray list;
    list.append(QJsonObject{{QStringLiteral("name"), QString::fromLatin1(name)},
                            {QStringLiteral("instances"), instances},
                            {QStringLiteral("outline"), outline}});
    return keyWith("sketch_blocks", QJsonObject{{QStringLiteral("blocks"), list}});
  };
  const QByteArray key = blocks("Slot", 0, 20);
  CHECK(key == blocks("Slot", 0, 20));
  CHECK(key != blocks("Long slot", 0, 20));
  CHECK(key != blocks("Slot", 1, 20));
  CHECK(key == blocks("Slot", 0, 30));
}

// A display state's row shows its name alone.
void displayStateKeyTests() {
  const auto states = [](const char* name, bool origin) {
    QJsonArray list;
    list.append(QJsonObject{{QStringLiteral("name"), QString::fromLatin1(name)}, {QStringLiteral("origin"), origin}});
    return keyWith("display_states", list);
  };
  CHECK(states("Review", false) != states("Front", false));
  CHECK(states("Review", false) == states("Review", true));
}

} // namespace

int documentSnapshotTests() {
  failures = 0;
  readTests();
  handMadeTests();
  convertedSketchTests();
  remarkTests();
  curveFeatureTests();
  flatPackIconTests();
  keyListTests();
  sketchBlockKeyTests();
  displayStateKeyTests();
  return failures;
}
MITCAD_UNIT_TEST(documentSnapshotTests);
