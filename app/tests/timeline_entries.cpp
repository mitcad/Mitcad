// SPDX-License-Identifier: MIT
// The Timeline's entries of made and copied components (mitcad#6671) in the
// document snapshot: read from the `timeline` answer, listed between the
// features as items of their own, and the places among those items (the
// marker, a dragged marker or feature) told as the model's commands take
// them: features before, and entries of those that lie there.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"

#include <cstdio>
#include <memory>

#include <QByteArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QVector>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timeline_entries.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model with a `timeline` answer; every other query's is empty.
class TimelineAnswer : public CommandContext {
public:
  explicit TimelineAnswer(const char* json) : m_timeline(QJsonDocument::fromJson(QByteArray(json)).object()) {}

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

// Sketch1, New Component Block:1, Sketch2, Paste Block:2 | Paste Block:3,
// Extrude1: the marker between the two pastes.
const char* const kTimeline = R"({
  "features": [
    {"uid": "F1", "name": "Sketch1", "type": "sketch", "status": "ok", "component": "C0"},
    {"uid": "F2", "name": "Sketch2", "type": "sketch", "status": "ok", "component": "C1"},
    {"uid": "F3", "name": "Extrude1", "type": "extrude", "status": "rolled_back", "component": "C0"}
  ],
  "marker": 2,
  "marker_entries": 1,
  "entries": [
    {"occurrence": "O1", "kind": "new_component", "name": "Block:1", "component": "C1", "parent": "C0",
     "position": 1, "before_marker": true},
    {"occurrence": "O2", "kind": "paste", "name": "Block:2", "component": "C1", "parent": "C0",
     "position": 2, "before_marker": true},
    {"occurrence": "O3", "kind": "paste", "name": "Block:3", "component": "C1", "parent": "C0",
     "position": 2, "before_marker": false}
  ]
})";

// The same two features without entries: a design saved before.
const char* const kWithout = R"({
  "features": [
    {"uid": "F1", "name": "Sketch1", "type": "sketch", "status": "ok", "component": "C0"},
    {"uid": "F2", "name": "Extrude1", "type": "extrude", "status": "ok", "component": "C0"}
  ],
  "marker": 2
})";

QStringList names(const DocumentSnapshot& snapshot) {
  QStringList found;
  const QVector<DocumentSnapshot::Feature> items = snapshot.timelineItems();
  for (const DocumentSnapshot::Feature& item : items) {
    found << item.name;
  }
  return found;
}

bool placed(const DocumentSnapshot::TimelinePlace& place, int position, int entries, int there) {
  return place.position == position && place.entries == entries && place.there == there;
}

void itemTests() {
  const DocumentSnapshot snapshot = DocumentSnapshot::read(TimelineAnswer(kTimeline));
  const QStringList expected{QStringLiteral("Sketch1"),       QStringLiteral("New Component Block:1"),
                             QStringLiteral("Sketch2"),       QStringLiteral("Paste Block:2"),
                             QStringLiteral("Paste Block:3"), QStringLiteral("Extrude1")};
  CHECK(names(snapshot) == expected);
  // The features are what they were: three, without the entries.
  CHECK(snapshot.features.size() == 3 && snapshot.marker == 2);
  CHECK(snapshot.feature(QStringLiteral("entry:O2")) == nullptr);
  const QVector<DocumentSnapshot::Feature> items = snapshot.timelineItems();
  if (items.size() != 6) {
    return;
  }
  CHECK(!items.at(0).isEntry() && items.at(3).isEntry());
  CHECK(items.at(3).uid == QStringLiteral("entry:O2") && items.at(3).entryOccurrence == QStringLiteral("O2"));
  CHECK(items.at(3).component == QStringLiteral("C0") && items.at(3).madeComponent == QStringLiteral("C1"));
  CHECK(featureIcon(items.at(3).type) == QStringLiteral("paste"));
  CHECK(featureIcon(items.at(1).type) == QStringLiteral("new-component"));
  const DocumentSnapshot::TimelineEntry* entry = snapshot.timelineEntry(QStringLiteral("entry:O3"));
  CHECK(entry != nullptr && entry->title() == QStringLiteral("Paste Block:3") && !entry->beforeMarker);
  CHECK(snapshot.timelineEntry(QStringLiteral("F1")) == nullptr);
  CHECK(snapshot.timelineIndex(QStringLiteral("F3")) == 5);
  CHECK(snapshot.timelineIndex(QStringLiteral("entry:O9")) == -1);
}

void placeTests() {
  const DocumentSnapshot snapshot = DocumentSnapshot::read(TimelineAnswer(kTimeline));
  CHECK(snapshot.markerPlace() == 4);
  CHECK(snapshot.itemBeforeMarker() == QStringLiteral("entry:O2"));
  // The marker at each place, as `set_marker` takes it.
  CHECK(placed(snapshot.timelinePlace(0), 0, 0, 0));
  CHECK(placed(snapshot.timelinePlace(1), 1, 0, 1));
  CHECK(placed(snapshot.timelinePlace(2), 1, 1, 1));
  CHECK(placed(snapshot.timelinePlace(3), 2, 0, 2));
  CHECK(placed(snapshot.timelinePlace(4), 2, 1, 2));
  CHECK(placed(snapshot.timelinePlace(5), 2, 2, 2));
  CHECK(placed(snapshot.timelinePlace(6), 3, 0, 0));
  CHECK(placed(snapshot.timelinePlace(99), 3, 0, 0));
  // Extrude1 dropped between the pastes, and Sketch1 at the end: places
  // among the items without the one that moves.
  CHECK(placed(snapshot.reorderPlace(QStringLiteral("F3"), 4), 2, 1, 2));
  CHECK(placed(snapshot.reorderPlace(QStringLiteral("F1"), 5), 2, 0, 0));
}

// A design without entries: the features alone, and places that are
// feature counts.
void withoutEntriesTests() {
  const DocumentSnapshot snapshot = DocumentSnapshot::read(TimelineAnswer(kWithout));
  const QStringList expected{QStringLiteral("Sketch1"), QStringLiteral("Extrude1")};
  CHECK(names(snapshot) == expected);
  CHECK(snapshot.markerPlace() == 2);
  CHECK(placed(snapshot.timelinePlace(1), 1, 0, 0));
  CHECK(placed(snapshot.reorderPlace(QStringLiteral("F2"), 0), 0, 0, 0));
}

} // namespace

int timelineEntriesTests() {
  failures = 0;
  itemTests();
  placeTests();
  withoutEntriesTests();
  return failures;
}

MITCAD_UNIT_TEST(timelineEntriesTests);
