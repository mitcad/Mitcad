// SPDX-License-Identifier: MIT
// Intersection Curve in the Sketch tab (mitcad#4713, GitHub
// mitcad/Mitcad#1621): in the shipped default layout Sketch › Create ›
// References (captioned Project / Intersect) holds Intersection Curve right
// after Intersect with Options…, marked as a repeat, so that its home stays
// the Solid tab's Create › Curves submenu and the Surface tab's Curves
// group keeps it as before; the submenu's sketch commands keep their order.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"

#include <cstdio>
#include <vector>

#include <QFile>
#include <QIODevice>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonParseError>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_intersection_curve_entry.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::LayoutEntry;

const QString kCommand = QStringLiteral("solid.intersection_curve");

// The submenu `key` among `entries`, or null.
const LayoutEntry* submenu(const std::vector<LayoutEntry>* entries, const QString& key) {
  if (entries == nullptr) {
    return nullptr;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Submenu && entry.id == key) {
      return &entry;
    }
  }
  return nullptr;
}

int sketchIntersectionCurveEntryTests() {
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QJsonParseError parse;
  const QJsonDocument document = QJsonDocument::fromJson(file.readAll(), &parse);
  CHECK(parse.error == QJsonParseError::NoError);
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(document.object(), &error);
  CHECK(error.isEmpty());
  // Sketch › Create › References: the sketch's own commands in their order,
  // Intersection Curve after Intersect with Options…, a repeat without a
  // button of its own.
  const LayoutEntry* references = submenu(layout.entries(QStringLiteral("SKETCH/CREATE")), QStringLiteral("References"));
  CHECK(references != nullptr);
  if (references != nullptr) {
    QStringList ids;
    for (const LayoutEntry& entry : references->entries) {
      if (entry.kind == LayoutEntry::Kind::Command) {
        ids << entry.id;
        if (entry.id == kCommand) {
          CHECK(entry.repeat);
          CHECK(!entry.button);
        }
      }
    }
    CHECK(ids == (QStringList{QStringLiteral("sketch.project"), QStringLiteral("sketch.project_with_options"),
                              QStringLiteral("sketch.intersect"), QStringLiteral("sketch.intersect_with_options"),
                              kCommand, QStringLiteral("sketch.clean_up_projections"),
                              QStringLiteral("sketch.clean_up_stale_projections"),
                              QStringLiteral("sketch.project_again"), QStringLiteral("sketch.project_sketch_again"),
                              QStringLiteral("sketch.trace_image")}));
  }
  // Its home stays Solid › Create › Curves; the Surface tab's Curves group
  // and the Sketch tab are among its repeats.
  CHECK(layout.home(kCommand).tab == QStringLiteral("SOLID"));
  CHECK(layout.home(kCommand).group == QStringLiteral("CREATE"));
  const QStringList places = layout.placesOf(kCommand);
  CHECK(!places.isEmpty() && places.first() == QStringLiteral("SOLID/CREATE/Curves"));
  CHECK(places.contains(QStringLiteral("SURFACE/CURVES")));
  CHECK(places.contains(QStringLiteral("SKETCH/CREATE/References")));
  // Written back with its mark (a user's layout layer keeps it a repeat).
  const CommandLayout again = CommandLayout::fromJson(layout.toJson(), &error);
  CHECK(error.isEmpty());
  CHECK(again.home(kCommand).tab == QStringLiteral("SOLID"));
  CHECK(again.placesOf(kCommand) == places);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(sketchIntersectionCurveEntryTests);
