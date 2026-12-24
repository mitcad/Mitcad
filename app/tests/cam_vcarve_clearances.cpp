// SPDX-License-Identifier: MIT
// The V-Carve panel's Clearance Tools (mitcad#5844, cam/CamToolFit.hpp):
// a V-Carve Clearance cuts with a flat end mill only; the list shows the
// machine's flat end mills largest first; a new clearance goes before the
// first smaller one of its V-Carve, else right before the V-Carve; Finish
// deletes the clearances of tools not ticked and those left in another
// setup, keeps the others (also one of a tool the list does not show) and
// adds the tools ticked without one, largest first, each at its place.
#include "UnitTests.hpp"
#include "cam/CamToolFit.hpp"

#include <cstdio>
#include <initializer_list>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_vcarve_clearances.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject tool(int number, const char* kind, double diameter) {
  return {{QStringLiteral("number"), number},
          {QStringLiteral("name"), QStringLiteral("%1 mm %2").arg(diameter).arg(QString::fromLatin1(kind))},
          {QStringLiteral("diameter"), diameter},
          {QStringLiteral("shape"), QJsonObject{{QStringLiteral("kind"), QString::fromLatin1(kind)}}}};
}

QJsonObject operation(int id, const char* type, int toolNumber, const char* name) {
  return {{QStringLiteral("id"), id},
          {QStringLiteral("name"), QString::fromLatin1(name)},
          {QStringLiteral("tool"), toolNumber},
          {QStringLiteral("kind"), QJsonObject{{QStringLiteral("type"), QString::fromLatin1(type)}}}};
}

QJsonObject clearance(int id, int carve, int toolNumber, const char* name) {
  return {{QStringLiteral("id"), id},
          {QStringLiteral("name"), QString::fromLatin1(name)},
          {QStringLiteral("tool"), toolNumber},
          {QStringLiteral("kind"), QJsonObject{{QStringLiteral("type"), QStringLiteral("v_carve_clearance")},
                                               {QStringLiteral("v_carve"), carve}}}};
}

QJsonObject setup(int id, const QJsonArray& operations) {
  return {{QStringLiteral("id"), id}, {QStringLiteral("operations"), operations}};
}

QStringList numbers(const QJsonArray& tools) {
  QStringList out;
  for (const QJsonValue& value : tools) {
    out << QString::number(value.toObject().value(QStringLiteral("number")).toInt());
  }
  return out;
}

QStringList texts(std::initializer_list<const char*> items) {
  QStringList out;
  for (const char* item : items) {
    out << QString::fromLatin1(item);
  }
  return out;
}

// The plan's commands in words: "delete 8", "add 3 at 2".
QStringList words(const QJsonArray& commands) {
  QStringList out;
  for (const QJsonValue& value : commands) {
    const QJsonObject command = value.toObject();
    if (command.value(QStringLiteral("cmd")).toString() == QStringLiteral("cam_operation_delete")) {
      out << QStringLiteral("delete %1").arg(command.value(QStringLiteral("operation")).toInt());
      continue;
    }
    const QJsonObject op = command.value(QStringLiteral("operation")).toObject();
    const QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
    QString line = QStringLiteral("add %1 for %2 in %3")
                       .arg(op.value(QStringLiteral("tool")).toInt())
                       .arg(kind.value(QStringLiteral("v_carve")).toInt())
                       .arg(command.value(QStringLiteral("setup")).toInt());
    if (kind.value(QStringLiteral("type")).toString() != QStringLiteral("v_carve_clearance")) {
      line += QStringLiteral(" (not a clearance)");
    }
    if (command.contains(QStringLiteral("index"))) {
      line += QStringLiteral(" at %1").arg(command.value(QStringLiteral("index")).toInt());
    }
    out << line;
  }
  return out;
}

} // namespace

int camVCarveClearancesTests() {
  failures = 0;
  namespace cam = mitcad::cam;
  // A flat end mill only: not a bull nose, ball or V-bit; the first flat
  // one by default.
  CHECK(cam::cuttersOf(QStringLiteral("v_carve_clearance"), QString()) == cam::Cutters::FlatEndMill);
  CHECK(cam::toolFits(tool(1, "flat", 6.0), cam::Cutters::FlatEndMill));
  CHECK(!cam::toolFits(tool(1, "bull", 6.0), cam::Cutters::FlatEndMill));
  CHECK(!cam::toolFits(tool(1, "ball", 6.0), cam::Cutters::FlatEndMill));
  CHECK(!cam::toolFits(tool(1, "engraver", 6.0), cam::Cutters::FlatEndMill));
  const QJsonArray tools{tool(1, "flat", 3.0), tool(2, "bull", 6.0),  tool(3, "flat", 6.0),
                         tool(4, "engraver", 6.0), tool(5, "flat", 10.0), tool(6, "flat", 6.0)};
  CHECK(cam::defaultTool(QJsonArray{tool(2, "bull", 6.0), tool(3, "flat", 6.0)}, QStringLiteral("v_carve_clearance"),
                         QString()) == QStringLiteral("3"));
  CHECK(cam::defaultTool(QJsonArray{tool(2, "bull", 6.0)}, QStringLiteral("v_carve_clearance"), QString()).isEmpty());

  // The list: flat end mills, largest first, equal ones in the machine's
  // order.
  CHECK(numbers(cam::clearanceMills(tools)) == texts({"5", "3", "6", "1"}));
  CHECK(cam::clearanceMills(QJsonArray{tool(2, "bull", 6.0)}).isEmpty());

  // A new clearance of V-Carve 9: before its first smaller clearance, else
  // right before it; -1 when the V-Carve is not there.
  const QJsonArray ops{operation(1, "pocket", 5, "Pocket 1"), clearance(7, 9, 5, "V-Carve Clearance 1"),
                       clearance(8, 9, 1, "V-Carve Clearance 2"), operation(9, "v_carve", 4, "V-Carve 1")};
  CHECK(cam::clearsFor(ops.at(1).toObject(), 9));
  CHECK(!cam::clearsFor(ops.at(1).toObject(), 8));
  CHECK(!cam::clearsFor(ops.at(0).toObject(), 9));
  CHECK(cam::clearanceIndex(ops, 9, 6.0, tools) == 2);
  CHECK(cam::clearanceIndex(ops, 9, 12.0, tools) == 1);
  CHECK(cam::clearanceIndex(ops, 9, 2.0, tools) == 3);
  CHECK(cam::clearanceIndex(ops, 9, 3.0, tools) == 3); // an equal one: after it
  CHECK(cam::clearanceIndex(ops, 4, 6.0, tools) == -1);

  // Finish with the 10 mm and the 6 mm ones ticked: the 3 mm one's goes,
  // and so does one left in another setup; the 10 mm one's stays (its
  // feeds and Allowance as they are); the 6 mm bull nose one (not listed)
  // stays; the 6 mm flat one is added after the equal bull nose one, right
  // before the V-Carve.
  QJsonArray withBull = ops;
  withBull.insert(3, clearance(11, 9, 2, "V-Carve Clearance 4"));
  const QJsonArray setups{setup(1, withBull), setup(2, QJsonArray{clearance(10, 9, 3, "V-Carve Clearance 3")})};
  const cam::ClearancePlan plan = cam::clearancePlan(setups, 1, 9, QList<int>{5, 3}, tools);
  CHECK(words(plan.commands) == texts({"delete 8", "delete 10", "add 3 for 9 in 1 at 3"}));
  CHECK(plan.kept == texts({"V-Carve Clearance 1", "V-Carve Clearance 4"}));
  CHECK(plan.deleted == texts({"V-Carve Clearance 2", "V-Carve Clearance 3"}));
  CHECK(plan.added == texts({"3: 6 mm flat"}));

  // A new V-Carve (10) with two tools ticked in any order: the larger
  // first, right before it, then the smaller after the larger.
  const QJsonArray fresh{setup(1, QJsonArray{operation(1, "pocket", 5, "Pocket 1"),
                                             operation(10, "v_carve", 4, "V-Carve 2")})};
  const cam::ClearancePlan made = cam::clearancePlan(fresh, 1, 10, QList<int>{1, 5}, tools);
  CHECK(words(made.commands) == texts({"add 5 for 10 in 1 at 1", "add 1 for 10 in 1 at 2"}));
  CHECK(made.kept.isEmpty());
  CHECK(made.deleted.isEmpty());

  // Nothing ticked and none there: nothing to do; a tool the machine lacks
  // is not added.
  CHECK(cam::clearancePlan(fresh, 1, 10, QList<int>{}, tools).commands.isEmpty());
  CHECK(cam::clearancePlan(fresh, 1, 10, QList<int>{42}, tools).commands.isEmpty());
  // All unticked: every listed one goes.
  CHECK(words(cam::clearancePlan(QJsonArray{setup(1, ops)}, 1, 9, QList<int>{}, tools).commands) ==
        texts({"delete 7", "delete 8"}));
  return failures;
}

MITCAD_UNIT_TEST(camVCarveClearancesTests);
