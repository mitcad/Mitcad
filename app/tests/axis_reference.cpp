// SPDX-License-Identifier: MIT
// The geometry a support's or load's axis follows (simulate/AxisReference.hpp):
// a pick as an axis_reference, an edited item's axis into the panel's row or
// kept, and when the kept one gives way to the faces picked now.
#include "UnitTests.hpp"
#include "simulate/AxisReference.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "axis_reference.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandState;
using mitcad::SelectionItem;
using mitcad::SelectKind;

const QString kAxis = QStringLiteral("axis");
const QString kKept = QStringLiteral("kept_axis");
const QString kReference = QStringLiteral("axis_reference");

// A pin on `faces` whose axis follows `by` (none when empty).
QJsonObject pin(const QStringList& faces, const QJsonObject& by) {
  QJsonObject item{{QStringLiteral("type"), QStringLiteral("pin")},
                   {QStringLiteral("faces"), QJsonArray::fromStringList(faces)},
                   {kAxis, QJsonObject{{QStringLiteral("origin"), QJsonArray{1, 2, 3}},
                                       {QStringLiteral("direction"), QJsonArray{0, 0, 1}}}}};
  if (!by.isEmpty()) {
    item.insert(kReference, by);
  }
  return item;
}

} // namespace

int axisReferenceTests() {
  using namespace mitcad::simulate;
  failures = 0;
  const QString hole = QStringLiteral("F1:side0");
  const QString other = QStringLiteral("F1:side1");
  SelectionItem face{SelectKind::Face, QStringLiteral("F1.b0"), hole, QStringLiteral("cylinder")};
  face.occurrence = QStringLiteral("O1");
  const QJsonObject by = axisReference(face);
  CHECK(by.value(QStringLiteral("reference")).toObject().value(QStringLiteral("face")).toString() == hole);
  CHECK(by.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1"));
  SelectionItem line{SelectKind::Axis, QStringLiteral("z"), QString(), kAxis};
  CHECK(axisReference(line) == (QJsonObject{{QStringLiteral("reference"), QStringLiteral("z")}}));

  // An axis of its own is shown in the row, where it was picked.
  CommandState shown;
  loadAxis(pin({other}, by), face, shown);
  CHECK(shown.items(kAxis).size() == 1 && shown.items(kAxis).first() == face);
  CHECK(shown.object(kKept).isEmpty());

  // The axis of its own face leaves the row empty and gives way to another
  // face's; with the face still picked it stays.
  const QJsonObject own = pin({hole}, by);
  CommandState kept;
  loadAxis(own, face, kept);
  CHECK(kept.items(kAxis).isEmpty());
  CHECK(kept.object(kKept).value(kReference).toObject() == by);
  CHECK(!keptAxisGivesWay(kept.object(kKept), own, pin({hole, other}, {})));
  CHECK(keptAxisGivesWay(kept.object(kKept), own, pin({other}, {})));

  // Geometry that is gone is kept as it was.
  CommandState gone;
  loadAxis(pin({other}, by), SelectionItem(), gone);
  CHECK(gone.items(kAxis).isEmpty());
  CHECK(!keptAxisGivesWay(gone.object(kKept), pin({other}, by), pin({hole}, {})));

  // Numbers: a pin's give way when other faces are picked, a moment's do not.
  CommandState typed;
  loadAxis(own, SelectionItem(), typed);
  const QJsonObject numbers = pin({hole}, {});
  loadAxis(numbers, SelectionItem(), typed);
  CHECK(!typed.object(kKept).contains(kReference));
  CHECK(!keptAxisGivesWay(typed.object(kKept), numbers, numbers));
  CHECK(keptAxisGivesWay(typed.object(kKept), numbers, pin({other}, {})));
  QJsonObject moment = pin({other}, {});
  moment.insert(QStringLiteral("type"), QStringLiteral("moment"));
  CHECK(!keptAxisGivesWay(typed.object(kKept), numbers, moment));
  return failures;
}

MITCAD_UNIT_TEST(axisReferenceTests);
