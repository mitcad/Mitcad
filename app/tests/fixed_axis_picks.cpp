// SPDX-License-Identifier: MIT
// A fixed plane and a fixed axis of a definition as picks (mitcad#6685,
// framework/Selection.hpp): a CAM setup's work axis kept as one, in the
// coordinates of an occurrence, is read as a pick that gives the same
// reference and occurrence back; other references are none of them.
#include "UnitTests.hpp"
#include "framework/Selection.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "fixed_axis_picks.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::fixedDirectionItem;
using mitcad::SelectionItem;
using mitcad::SelectKind;

} // namespace

int fixedAxisPicksTests() {
  const QString occurrence = QStringLiteral("O1/O4");
  // Numbers whose text needs all their digits.
  const QJsonArray origin{0.1 + 0.2, -12.5, 1.0 / 3.0};
  const QJsonArray along{0.0, 0.6, 0.8};

  // A fixed plane, without and with its own X.
  const QJsonObject bare{{QStringLiteral("origin"), origin}, {QStringLiteral("normal"), along}};
  QJsonObject turned = bare;
  turned.insert(QStringLiteral("x_axis"), QJsonArray{1.0, 0.0, 0.0});
  for (const QJsonObject& plane : {bare, turned}) {
    const SelectionItem item = fixedDirectionItem(plane, occurrence);
    CHECK(item.isValid() && item.kind == SelectKind::Plane);
    CHECK(mitcad::isFixedPlane(item) && !mitcad::isFixedAxis(item));
    CHECK(item.reference() == QJsonValue(plane));
    CHECK(item.occurrence == occurrence);
  }

  // A fixed axis.
  const QJsonObject axis{{QStringLiteral("origin"), origin}, {QStringLiteral("direction"), along}};
  const SelectionItem item = fixedDirectionItem(axis, occurrence);
  CHECK(item.isValid() && item.kind == SelectKind::Axis);
  CHECK(mitcad::isFixedAxis(item) && !mitcad::isFixedPlane(item));
  CHECK(item.reference() == QJsonValue(axis));
  CHECK(item.occurrence == occurrence);
  // Made by no feature.
  CHECK(item.creatingFeature().isEmpty());
  CHECK(item.logDescription() == QStringLiteral("axis fixed in O1/O4"));
  // The design's own has no occurrence; two axes are two picks.
  CHECK(fixedDirectionItem(axis).occurrence.isEmpty());
  CHECK(fixedDirectionItem(axis) != item);
  QJsonObject other = axis;
  other.insert(QStringLiteral("direction"), QJsonArray{1.0, 0.0, 0.0});
  CHECK(fixedDirectionItem(other, occurrence) != item);

  // A construction axis stays the reference it was.
  const SelectionItem construction{SelectKind::Axis, QStringLiteral("F3"), QString(), QStringLiteral("axis"),
                                   occurrence};
  CHECK(!mitcad::isFixedAxis(construction));
  CHECK(construction.reference() == QJsonValue(QStringLiteral("F3")));

  // Other references are no fixed plane or axis.
  CHECK(!fixedDirectionItem(QJsonValue(), occurrence).isValid());
  CHECK(!fixedDirectionItem(QJsonValue(QStringLiteral("z")), occurrence).isValid());
  const QJsonObject point{{QStringLiteral("point"), origin}};
  CHECK(!fixedDirectionItem(point, occurrence).isValid());
  const QJsonObject noOrigin{{QStringLiteral("direction"), along}};
  CHECK(!fixedDirectionItem(noOrigin, occurrence).isValid());
  const QJsonObject face{{QStringLiteral("body"), QStringLiteral("F1.b0")},
                         {QStringLiteral("face"), QStringLiteral("F1:top")}};
  CHECK(!fixedDirectionItem(face, occurrence).isValid());
  return failures;
}

MITCAD_UNIT_TEST(fixedAxisPicksTests);
