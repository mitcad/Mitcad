// SPDX-License-Identifier: MIT
// What a roll of the timeline's job reads for the window's refresh
// (mitcad#5714, framework/RollReads.hpp): the regions whose faces it builds
// (those of the shown sketches, a used one only where the sketch shows its
// used profiles, none the window has a face of), the profiles not asked a
// second time, each sketch's answer given on, a sketch the model refuses
// left out, and no snapshot where the model refuses that.
#include "UnitTests.hpp"
#include "framework/RollReads.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "roll_reads.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject profile(const QString& sketch, const QString& region, const QString& hash, bool consumed) {
  return QJsonObject{{QStringLiteral("sketch"), sketch},
                     {QStringLiteral("region"), region},
                     {QStringLiteral("hash"), hash},
                     {QStringLiteral("consumed"), consumed}};
}

// A list as the model's answer, with its text.
QueryAnswer answered(const QJsonArray& list) {
  return {list, QJsonDocument(list).toJson(QJsonDocument::Compact)};
}

// A model with the sketches F1 and F2, the marker before F3: F3's `sketch`
// query is refused, and the timeline's when `refusesTimeline`.
class RolledModel : public CommandContext {
public:
  explicit RolledModel(bool refusesTimeline) : m_refusesTimeline(refusesTimeline) {}

  QJsonValue query(const QJsonObject& request) const override {
    const QString name = request.value(QStringLiteral("query")).toString();
    asked << name;
    if (name == QStringLiteral("timeline")) {
      if (m_refusesTimeline) {
        throw std::runtime_error("no timeline");
      }
      QJsonArray features;
      for (const QString& uid : {QStringLiteral("F1"), QStringLiteral("F2"), QStringLiteral("F3")}) {
        features.append(QJsonObject{{QStringLiteral("uid"), uid},
                                    {QStringLiteral("name"), uid},
                                    {QStringLiteral("type"), QStringLiteral("sketch")},
                                    {QStringLiteral("status"), QStringLiteral("ok")}});
      }
      return QJsonObject{{QStringLiteral("features"), features}, {QStringLiteral("marker"), 2}};
    }
    if (name == QStringLiteral("sketch")) {
      const QString uid = request.value(QStringLiteral("uid")).toString();
      if (uid == QStringLiteral("F3")) {
        throw std::runtime_error("not there at the marker");
      }
      return QJsonObject{{QStringLiteral("uid"), uid}};
    }
    return QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  mutable QStringList asked;

private:
  bool m_refusesTimeline;
};

void regionTests() {
  RollReads reads;
  reads.sketches.append({QStringLiteral("F1"), true});
  reads.sketches.append({QStringLiteral("F2"), false});
  reads.keptFaces.insert(QStringLiteral("F1|kept"), QStringLiteral("h1"));
  reads.keptFaces.insert(QStringLiteral("F1|changed"), QStringLiteral("old"));
  reads.keptFaces.insert(QStringLiteral("F2|curved"), QStringLiteral("h5|cylinder"));
  const QJsonArray profiles{
      profile(QStringLiteral("F1"), QStringLiteral("kept"), QStringLiteral("h1"), true),
      profile(QStringLiteral("F1"), QStringLiteral("changed"), QStringLiteral("h2"), true),
      profile(QStringLiteral("F1"), QStringLiteral("new"), QStringLiteral("h3"), true),
      profile(QStringLiteral("F1"), QStringLiteral("unhashed"), QString(), false),
      profile(QStringLiteral("F2"), QStringLiteral("used"), QStringLiteral("h4"), true),
      profile(QStringLiteral("F2"), QStringLiteral("curved"), QStringLiteral("h5"), false),
      profile(QStringLiteral("F2"), QStringLiteral("free"), QStringLiteral("h6"), false),
      profile(QStringLiteral("F9"), QStringLiteral("hidden"), QStringLiteral("h7"), false)};
  const QVector<RollReads::Region> regions = reads.regionsToBuild(profiles);
  QStringList keys;
  for (const RollReads::Region& region : regions) {
    keys << region.key + QLatin1Char('=') + region.hash;
    CHECK(region.key == region.sketch + QLatin1Char('|') + region.region);
  }
  CHECK((keys == QStringList{QStringLiteral("F1|changed=h2"), QStringLiteral("F1|new=h3"),
                             QStringLiteral("F2|free=h6")}));
}

void readTests() {
  const RolledModel model(false);
  RollReads reads;
  reads.sketches.append({QStringLiteral("F1"), true});
  reads.sketches.append({QStringLiteral("F3"), true});
  reads.sketches.append({QStringLiteral("F2"), false});
  QStringList given;
  reads.read(model,
             answered(QJsonArray{profile(QStringLiteral("F1"), QStringLiteral("r"), QStringLiteral("h9"), false)}),
             [&given](const QString& uid, const QJsonObject& sketch) {
               given << uid + QLatin1Char('=') + sketch.value(QStringLiteral("uid")).toString();
             });
  CHECK(reads.snapshot.has_value());
  CHECK(reads.snapshot && reads.snapshot->features.size() == 3 && reads.snapshot->marker == 2);
  // The snapshot took the profiles it was given.
  CHECK(!model.asked.contains(QStringLiteral("profiles")));
  // Their text among them, without the hashes (mitcad#6624).
  const QByteArray region = R"("region":"r")";
  CHECK(reads.snapshot && reads.snapshot->key.contains(region) && !reads.snapshot->key.contains("h9"));
  CHECK((given == QStringList{QStringLiteral("F1=F1"), QStringLiteral("F2=F2")}));
  CHECK(reads.sketchAnswers.size() == 2);
  CHECK(!reads.sketchAnswers.contains(QStringLiteral("F3")));
}

void refusedSnapshotTests() {
  const RolledModel model(true);
  RollReads reads;
  reads.sketches.append({QStringLiteral("F1"), false});
  reads.read(model, answered(QJsonArray()), {});
  CHECK(!reads.snapshot.has_value());
  CHECK(reads.sketchAnswers.contains(QStringLiteral("F1")));
}

} // namespace

int rollReadsTests() {
  failures = 0;
  regionTests();
  readTests();
  refusedSnapshotTests();
  return failures;
}
MITCAD_UNIT_TEST(rollReadsTests);
