// SPDX-License-Identifier: MIT
// The document snapshot's key, made of the model's answers' own bytes
// (mitcad#6624, browser/SnapshotKey.hpp): it changes with each kind of
// answer the Browser shows, and not when only the profiles' hashes do, the
// document's undo steps, a sketch block's outline or a display state's light
// bulbs; the parts of a JSON text it is made of; and a query over 20 ms named
// on the UI test driver's slow step, a short one not.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/SnapshotKey.hpp"
#include "framework/StepTimings.hpp"

#include <chrono>
#include <cstdio>
#include <memory>
#include <thread>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "snapshot_key.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model that answers each query with the text given for it, "{}" without
// one, and takes its time over the query `slow`.
class TextModel : public CommandContext {
public:
  explicit TextModel(QHash<QString, QByteArray> texts, QString slow = QString())
      : m_texts(std::move(texts)), m_slow(std::move(slow)) {}

  QJsonValue query(const QJsonObject& request) const override { return queryAnswer(request).value; }
  QueryAnswer queryAnswer(const QJsonObject& request) const override {
    const QString name = request.value(QStringLiteral("query")).toString();
    if (name == m_slow) {
      std::this_thread::sleep_for(std::chrono::milliseconds(StepTimings::kSlowQueryMs + 5));
    }
    const QByteArray text = m_texts.value(name, QByteArrayLiteral("{}"));
    const QJsonDocument answer = QJsonDocument::fromJson(text);
    return {answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object()), text};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QHash<QString, QByteArray> m_texts;
  QString m_slow;
};

// A design with something of every kind: two answers of each query (or of a
// member of it), the second changed as an edit changes it.
struct Kind {
  const char* query;
  const char* first;
  const char* second;
};
const Kind kKinds[] = {
    {"timeline", R"({"features":[{"name":"Extrude1","uid":"F1"}],"marker":1})",
     R"({"features":[{"name":"Extrude1","status":"error","uid":"F1"}],"marker":1})"},
    {"components", R"({"active":"C0","components":[{"name":"Design","uid":"C0"}],"occurrences":[]})",
     R"({"active":"C0","components":[{"name":"Bracket","uid":"C0"}],"occurrences":[]})"},
    // (Its Show When condition asks the parameters.)
    {"bodies", R"([{"dependencies":["w"],"name":"Body1","uid":"F1.b0","visible_when":"w > 1"}])",
     R"([{"dependencies":["w"],"name":"Plate","uid":"F1.b0","visible_when":"w > 1"}])"},
    {"parameters", R"([{"name":"w","text":"2 mm","unit":"mm"}])", R"([{"name":"w","text":"3 mm","unit":"mm"}])"},
    {"profiles", R"([{"consumed":false,"hash":"a1","region":"r{c1}","sketch":"F2"}])",
     R"([{"consumed":true,"hash":"a1","region":"r{c1}","sketch":"F2"}])"},
    {"document", R"({"display":{"center_of_mass":{},"origin":true},"undo_depth":1,"units":{"length":"mm"}})",
     R"({"display":{"center_of_mass":{},"origin":true},"undo_depth":1,"units":{"length":"in"}})"},
    {"document", R"({"display":{"center_of_mass":{},"origin":true},"undo_depth":1,"units":{"length":"mm"}})",
     R"({"display":{"center_of_mass":{},"origin":false},"undo_depth":1,"units":{"length":"mm"}})"},
    {"center_of_mass", R"({"point":[0,0,1]})", R"({"point":[0,0,2]})"},
    {"named_views", R"([{"name":"Home"}])", "[]"},
    {"analyses", R"([{"name":"Section1"}])", "[]"},
    {"joints", R"({"joints":[{"name":"Rigid1"}]})", R"({"joints":[]})"},
    {"sheet_bodies", R"([{"body":"F1.b0","flat_pattern":{"area":800.0}}])",
     R"([{"body":"F1.b0","flat_pattern":{"area":900.0}}])"},
    {"motion_studies", R"([{"name":"Study1"}])", "[]"},
    {"contact_sets", R"([{"name":"Set1"}])", "[]"},
    {"assembly_positions", R"({"positions":[{"name":"Open"}]})", R"({"positions":[]})"},
    {"measurements", R"([{"name":"M1","value":4.5}])", R"([{"name":"M1","value":4.75}])"},
    {"drawings", R"([{"name":"Drawing1"}])", "[]"},
    {"image_references", R"([{"name":"Image1"}])", "[]"},
    {"sketch_blocks", R"({"blocks":[{"instances":1,"name":"Slot","outline":[1,2]}]})",
     R"({"blocks":[{"instances":2,"name":"Slot","outline":[1,2]}]})"},
    {"selection_sets", R"([{"name":"Holes"}])", "[]"},
    {"point_clouds", R"([{"name":"Scan"}])", "[]"},
    {"decals", R"([{"name":"Logo"}])", "[]"},
    {"explode_views", R"([{"name":"View1"}])", "[]"},
    {"construction_sets", R"([{"name":"Datums"}])", "[]"},
    {"cam_setups", R"({"machines":[{"id":"m"}],"setups":[{"id":1}]})", R"({"machines":[{"id":"m"}],"setups":[]})"},
    {"cam_setups", R"({"machines":[{"id":"m"}],"setups":[{"id":1}]})", R"({"machines":[],"setups":[{"id":1}]})"},
    {"build_mounts", R"({"mounts":[{"component":"C1"}]})", R"({"mounts":[]})"},
    {"build_piping_cells", R"({"cells":[{"occurrence":"O1"}]})", R"({"cells":[]})"},
    {"simulation_studies", R"([{"name":"Load"}])", R"([{"name":"Heat"}])"},
    {"simulation_check", R"({"notes":[],"problems":["No load"]})", R"({"notes":[],"problems":[]})"},
    {"display_states", R"([{"name":"Review","origin":true}])", R"([{"name":"Front","origin":true}])"},
    {"purchased_items", R"({"items":[{"name":"Screw","quantity":4}]})",
     R"({"items":[{"name":"Screw","quantity":6}]})"},
};

QHash<QString, QByteArray> wholeDesign() {
  QHash<QString, QByteArray> texts;
  for (const Kind& kind : kKinds) {
    texts.insert(QString::fromLatin1(kind.query), QByteArray(kind.first));
  }
  return texts;
}

QByteArray keyWith(const char* query, const QByteArray& text) {
  QHash<QString, QByteArray> texts = wholeDesign();
  texts.insert(QString::fromLatin1(query), text);
  return DocumentSnapshot::read(TextModel(texts)).key;
}

void eachKindTests() {
  const QByteArray key = DocumentSnapshot::read(TextModel(wholeDesign())).key;
  CHECK(key == DocumentSnapshot::read(TextModel(wholeDesign())).key);
  for (const Kind& kind : kKinds) {
    if (keyWith(kind.query, kind.second) == key) {
      std::fprintf(stderr, "snapshot_key.cpp: the key stays when %s changes to %s\n", kind.query, kind.second);
      ++failures;
    }
  }
}

void leftOutTests() {
  const QByteArray key = DocumentSnapshot::read(TextModel(wholeDesign())).key;
  // The regions' hashes, which change with their geometry, and none at all.
  CHECK(!key.contains("a1"));
  const QByteArray otherHash = R"([{"consumed":false,"hash":"b2","region":"r{c1}","sketch":"F2"}])";
  const QByteArray noHash = R"([{"consumed":false,"region":"r{c1}","sketch":"F2"}])";
  CHECK(keyWith("profiles", otherHash) == key);
  CHECK(keyWith("profiles", noHash) == key);
  // What each command changes of the document's answer.
  const QByteArray anotherStep =
      R"({"display":{"center_of_mass":{},"origin":true},"undo_depth":2,"units":{"length":"mm"}})";
  CHECK(keyWith("document", anotherStep) == key);
  // What no row shows.
  const QByteArray otherOutline = R"({"blocks":[{"instances":1,"name":"Slot","outline":[3]}]})";
  const QByteArray otherBulb = R"([{"name":"Review","origin":false}])";
  CHECK(keyWith("sketch_blocks", otherOutline) == key);
  CHECK(keyWith("display_states", otherBulb) == key);
}

void textTests() {
  using namespace mitcad::snapshotkey;
  const QByteArray object = R"({"a":"x\"},{\\","b":{"a":1,"c":[1,{"d":"]"}]},"n":-2.5e3,"t":true})";
  // (Raw strings outside the macro, which some compilers cannot quote.)
  const QByteArray escaped = R"("x\"},{\\")";
  const QByteArray nested = R"({"a":1,"c":[1,{"d":"]"}]})";
  const QByteArray cutShort = R"({"a":)";
  CHECK(member(object, "a").toByteArray() == escaped);
  CHECK(member(object, "b").toByteArray() == nested);
  CHECK(member(object, "n").toByteArray() == QByteArray("-2.5e3"));
  CHECK(member(object, "t").toByteArray() == QByteArray("true"));
  CHECK(member(object, "c").isEmpty()); // only its own members
  CHECK(member("[1]", "a").isEmpty());
  CHECK(member("", "a").isEmpty());
  CHECK(member(cutShort, "a").isEmpty());

  // First, between others, last, alone and not there; one inside another
  // member stays.
  const QByteArray with = R"([{"h":"1","a":2},{"a":2,"h":"1","b":3},{"a":2,"h":"1"},{"h":"1"},{"a":{"h":1}}])";
  const QByteArray without = R"([{"a":2},{"a":2,"b":3},{"a":2},{},{"a":{"h":1}}])";
  CHECK(withoutMember(with, "h") == without);
  CHECK(withoutMember("[]", "h") == QByteArray("[]"));
  CHECK(withoutMember("", "h").isEmpty());

  // Two rows of parts that differ only in where a part ends.
  Builder one;
  one.add("[1]");
  one.add("");
  Builder other;
  other.add("");
  other.add("[1]");
  CHECK(one.take() != other.take());
}

void slowQueryTests() {
  // Over 20 ms, each query by its name, the costliest first.
  std::vector<StepTimings::Part> slow;
  StepTimings::noteQuery(slow, QStringLiteral("timeline"), 20);
  CHECK(slow.empty());
  StepTimings::noteQuery(slow, QStringLiteral("profiles"), 21);
  StepTimings::noteQuery(slow, QStringLiteral("sheet_bodies"), 822);
  StepTimings::noteQuery(slow, QStringLiteral("profiles"), 48);
  CHECK(StepTimings::queryNote(slow) ==
        QStringLiteral(" (snapshot queries: sheet_bodies 822 ms; profiles 69 ms, 2 times)"));
  CHECK(StepTimings::queryNote({}).isEmpty());

  // As a snapshot reads them: the step's text names the slow one, once.
  StepTimings::setEnabledForTest(true);
  StepTimings::take();
  DocumentSnapshot::read(TextModel(wholeDesign(), QStringLiteral("sheet_bodies")));
  QString every;
  const QString text = StepTimings::take(&every);
  CHECK(text.contains(QStringLiteral(" (snapshot queries: ")) && text.contains(QStringLiteral("sheet_bodies ")));
  CHECK(every.contains(QStringLiteral("sheet_bodies ")));
  CHECK(!StepTimings::take().contains(QStringLiteral("sheet_bodies")));
  StepTimings::setEnabledForTest(false);
}

} // namespace

int snapshotKeyTests() {
  failures = 0;
  eachKindTests();
  leftOutTests();
  textTests();
  slowQueryTests();
  return failures;
}
MITCAD_UNIT_TEST(snapshotKeyTests);
