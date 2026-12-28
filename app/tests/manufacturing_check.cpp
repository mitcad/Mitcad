// SPDX-License-Identifier: MIT
// Manufacturing Check's words and tables (mitcad#7292,
// commands/ManufacturingCheck.hpp): a component's result and its findings
// by kind, the Automatic method as the list shows it, the property's
// command, the limits' defaults over the components with their sources, and
// an answer that fills component by component.
#include "UnitTests.hpp"
#include "commands/CheckGeometry.hpp"
#include "commands/ManufacturingCheck.hpp"

#include <cstdio>
#include <vector>

#include <QChar>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "manufacturing_check.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject limit(const char* key, const QJsonValue& standard, const char* source, const char* from) {
  return {{QStringLiteral("key"), QString::fromLatin1(key)},
          {QStringLiteral("value"), standard},
          {QStringLiteral("default"), standard},
          {QStringLiteral("default_source"), QString::fromLatin1(source)},
          {QStringLiteral("from"), QString::fromLatin1(from)}};
}

QJsonObject finding(const char* kind, const char* level, const char* title) {
  return {{QStringLiteral("kind"), QString::fromLatin1(kind)},
          {QStringLiteral("level"), QString::fromLatin1(level)},
          {QStringLiteral("title"), QString::fromLatin1(title)},
          {QStringLiteral("message"), QStringLiteral("A hole is 3 mm from a bend; this sheet needs 6 mm.")},
          {QStringLiteral("advice"), QStringLiteral("Move the hole or add a relief.")}};
}

QJsonObject component(const char* uid, const char* status, int problems, int warnings) {
  return {{QStringLiteral("component"), QString::fromLatin1(uid)},
          {QStringLiteral("name"), QString::fromLatin1(uid)},
          {QStringLiteral("status"), QString::fromLatin1(status)},
          {QStringLiteral("problems"), problems},
          {QStringLiteral("warnings"), warnings}};
}

QJsonObject answerOf(const QJsonArray& components) { return {{QStringLiteral("components"), components}}; }

const mitcad::ManufacturingLimit& limitOf(const char* key) {
  for (const mitcad::ManufacturingLimit& one : mitcad::manufacturingLimits()) {
    if (QLatin1String(one.key) == QLatin1String(key)) {
      return one;
    }
  }
  CHECK(false);
  return mitcad::manufacturingLimits().front();
}

void results() {
  using mitcad::manufacturingResult;
  CHECK(manufacturingResult(component("A", "no_problems", 0, 0)) == QStringLiteral("No problems"));
  CHECK(manufacturingResult(component("A", "choose_method", 0, 0)) == QStringLiteral("Choose a method"));
  CHECK(manufacturingResult(component("A", "not_checked", 0, 0)) ==
        QStringLiteral("Not checked: MitCad has no check for this method yet"));
  CHECK(mitcad::manufacturingResultLog(component("A", "findings", 2, 1)) ==
        QStringLiteral("2 problems, 1 warnings"));
  CHECK(mitcad::manufacturingResultLog(component("A", "canceled", 0, 0)) == QStringLiteral("canceled"));
}

void methods() {
  using namespace mitcad;
  CHECK(manufacturingMethods().size() == 8);
  CHECK(manufacturingMethods().first() == QStringLiteral("Automatic"));
  QJsonObject one = component("C1", "findings", 1, 0);
  one.insert(QStringLiteral("method"), QStringLiteral("Milling"));
  one.insert(QStringLiteral("method_from"), QStringLiteral("automatic"));
  CHECK(manufacturingAutomaticLabel(one) == QStringLiteral("Milling (automatic)"));
  one.insert(QStringLiteral("method_from"), QStringLiteral("chosen"));
  CHECK(manufacturingAutomaticLabel(one) == QStringLiteral("Automatic"));
  const QJsonObject command = manufacturingMethodCommand(QStringLiteral("C1"), QStringLiteral("Turning"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("set_property"));
  CHECK(command.value(QStringLiteral("owner")).toString() == QStringLiteral("C1"));
  CHECK(command.value(QStringLiteral("set")).toString() == QStringLiteral("Bill of Materials"));
  CHECK(command.value(QStringLiteral("key")).toString() == QStringLiteral("Manufacturing Method"));
  CHECK(command.value(QStringLiteral("value")).toString() == QStringLiteral("Turning"));
}

void kinds() {
  QJsonObject one = component("C1", "findings", 3, 1);
  one.insert(QStringLiteral("findings"),
             QJsonArray{finding("overhang", "warning", "Overhangs"), finding("hole_to_bend", "problem", "Holes near a bend"),
                        finding("web", "problem", "Narrow webs"), finding("hole_to_bend", "problem", "Holes near a bend"),
                        finding("setups", "info", "Setups needed")});
  const std::vector<mitcad::ManufacturingKind> kinds = mitcad::manufacturingKinds(one);
  CHECK(kinds.size() == 4);
  if (kinds.size() == 4) {
    // Problems first in the order found, then warnings, then facts.
    CHECK(kinds[0].kind == QStringLiteral("hole_to_bend") && kinds[0].findings.size() == 2);
    CHECK(kinds[0].title == QStringLiteral("Holes near a bend"));
    CHECK(kinds[1].kind == QStringLiteral("web"));
    CHECK(kinds[2].kind == QStringLiteral("overhang") && kinds[2].title == QStringLiteral("Overhangs"));
    CHECK(kinds[3].kind == QStringLiteral("setups"));
  }
  CHECK(mitcad::manufacturingMessage(finding("hole_to_bend", "problem", "Holes near a bend")) ==
        QStringLiteral("A hole is 3 mm from a bend; this sheet needs 6 mm. Move the hole or add a relief."));
  // A click frames the place with something round it.
  QJsonObject placed = finding("web", "problem", "Narrow webs");
  CHECK(mitcad::checkFindingLink(placed).isEmpty());
  placed.insert(QStringLiteral("min"), QJsonArray{0.0, 0.0, 0.0});
  placed.insert(QStringLiteral("max"), QJsonArray{10.0, 5.0, 0.0});
  CHECK(mitcad::checkFindingLink(placed) == QStringLiteral("box:-1.5,-1.5,-1.5,11.5,6.5,1.5"));
}

void defaults() {
  using mitcad::manufacturingDefault;
  const QString mm = QStringLiteral("mm");
  const QChar space(0x00A0);
  // Every key once, each method's together.
  QSet<QString> keys;
  QStringList order;
  for (const mitcad::ManufacturingLimit& one : mitcad::manufacturingLimits()) {
    keys.insert(QString::fromLatin1(one.key));
    if (order.isEmpty() || order.last() != QLatin1String(one.method)) {
      order << QString::fromLatin1(one.method);
    }
  }
  CHECK(keys.size() == 25 && mitcad::manufacturingLimits().size() == 25);
  CHECK(order.size() == 4);

  QJsonObject steel = component("C1", "no_problems", 0, 0);
  steel.insert(QStringLiteral("limits"),
               QJsonArray{limit("hole_to_bend", 6.0, "sheet_rules", "Steel"), limit("longest_bend", QJsonValue(), "default", "")});
  QJsonObject other = component("C2", "no_problems", 0, 0);
  other.insert(QStringLiteral("limits"), QJsonArray{limit("hole_to_bend", 6.0, "default", ""),
                                                   limit("smallest_draft", 1.0, "plastic_rule", "ABS"),
                                                   limit("sink_ratio", 1.5, "default", "")});
  const QJsonObject one = answerOf({steel});
  const mitcad::ManufacturingDefault bend = manufacturingDefault(one, limitOf("hole_to_bend"), mm);
  CHECK(bend.shown && bend.value == QStringLiteral("6") + space + QStringLiteral("mm"));
  CHECK(bend.source == QStringLiteral("From the Sheet Rules Steel"));
  CHECK(manufacturingDefault(one, limitOf("longest_bend"), mm).value == QStringLiteral("not checked"));
  CHECK(!manufacturingDefault(one, limitOf("smallest_draft"), mm).shown);
  const QJsonObject both = answerOf({steel, other});
  CHECK(manufacturingDefault(both, limitOf("hole_to_bend"), mm).value == bend.value);
  CHECK(manufacturingDefault(both, limitOf("hole_to_bend"), mm).source == QStringLiteral("Each component's own"));
  CHECK(manufacturingDefault(both, limitOf("smallest_draft"), mm).value == QStringLiteral("1") + QChar(0x00B0));
  CHECK(manufacturingDefault(both, limitOf("sink_ratio"), mm).value == QStringLiteral("1.5"));
  CHECK(manufacturingDefault(both, limitOf("sink_ratio"), mm).source == QStringLiteral("Default"));
}

void answers() {
  const auto order = [](const QJsonObject& answer) {
    QString names;
    for (const QJsonValue& value : answer.value(QStringLiteral("components")).toArray()) {
      names += value.toObject().value(QStringLiteral("name")).toString();
    }
    return names;
  };
  QJsonObject answer = answerOf({component("A", "no_problems", 0, 0), component("B", "waiting", 0, 0),
                                 component("C", "waiting", 0, 0), component("D", "choose_method", 0, 0)});
  answer = mitcad::withManufacturingResult(answer, component("B", "findings", 0, 2));
  CHECK(order(answer) == QStringLiteral("ABCD")); // as they were while the check goes on
  CHECK(answer.value(QStringLiteral("warnings")).toInt() == 2);
  const QJsonObject stopped = mitcad::withManufacturingWaiting(answer, QStringLiteral("canceled"));
  const QJsonArray after = stopped.value(QStringLiteral("components")).toArray();
  CHECK(after.at(1).toObject().value(QStringLiteral("status")).toString() == QStringLiteral("findings"));
  CHECK(after.at(2).toObject().value(QStringLiteral("status")).toString() == QStringLiteral("canceled"));
  answer = mitcad::withManufacturingResult(answer, component("C", "findings", 1, 0));
  const QJsonObject sorted = mitcad::sortedManufacturingAnswer(answer);
  CHECK(order(sorted) == QStringLiteral("CBAD"));
  CHECK(mitcad::manufacturingLog(sorted) ==
        QStringLiteral("4 components, 1 problems, 2 warnings, 1 without a method, 0 left out"));
  CHECK(mitcad::manufacturingSummary(answerOf({})) == QStringLiteral("There is nothing to check."));
}

} // namespace

int manufacturingCheckTests() {
  failures = 0;
  results();
  methods();
  kinds();
  defaults();
  answers();
  return failures;
}
MITCAD_UNIT_TEST(manufacturingCheckTests);
