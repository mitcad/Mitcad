// SPDX-License-Identifier: MIT
// The suggested file names of exports and prints of one item of a design
// (mitcad#5484, GitHub mitcad/Mitcad#1747; files/Print3d.hpp
// designItemFileBase): a saved design's only drawing (or only sheet-metal
// body, or only sketch) suggests the design's file name, the second of two
// "<design> - <item>"; names a file cannot take are made safe; a design not
// saved yet keeps the item's own name.
#include "UnitTests.hpp"
#include "files/Print3d.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_item_file_base.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::designItemFileBase;

void savedDesign() {
  const QString design = QStringLiteral("/home/user/designs/ABC-0003.mitcad");
  // The only drawing: Export… suggests ABC-0003.pdf (.svg, .dxf, .dwg).
  CHECK(designItemFileBase(design, QStringLiteral("Drawing1"), 1) == QStringLiteral("ABC-0003"));
  // The second of two drawings.
  CHECK(designItemFileBase(design, QStringLiteral("Drawing2"), 2) == QStringLiteral("ABC-0003 - Drawing2"));
  // The only sheet-metal body's Flat Pattern, and one of three.
  CHECK(designItemFileBase(design, QStringLiteral("Body1"), 1) == QStringLiteral("ABC-0003"));
  CHECK(designItemFileBase(design, QStringLiteral("Bracket"), 3) == QStringLiteral("ABC-0003 - Bracket"));
  // Only the last extension goes: a design named with dots keeps them.
  CHECK(designItemFileBase(QStringLiteral("/d/Lid v1.2.mitcad"), QStringLiteral("Drawing1"), 1) ==
        QStringLiteral("Lid v1.2"));
  // An item's name with characters a file cannot take.
  CHECK(designItemFileBase(design, QStringLiteral("Top/Side: A"), 2) == QStringLiteral("ABC-0003 - Top_Side_ A"));
  // A count that could not be read is not more than one.
  CHECK(designItemFileBase(design, QStringLiteral("Drawing1"), 0) == QStringLiteral("ABC-0003"));
}

void unsavedDesign() {
  // Today's names: the item's own, as it is.
  CHECK(designItemFileBase(QString(), QStringLiteral("Drawing1"), 1) == QStringLiteral("Drawing1"));
  CHECK(designItemFileBase(QString(), QStringLiteral("Drawing2"), 2) == QStringLiteral("Drawing2"));
  CHECK(designItemFileBase(QString(), QStringLiteral("Body1"), 3) == QStringLiteral("Body1"));
}

} // namespace

int designItemFileBaseTests() {
  savedDesign();
  unsavedDesign();
  return failures;
}
MITCAD_UNIT_TEST(designItemFileBaseTests);
