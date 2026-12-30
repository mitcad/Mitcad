// SPDX-License-Identifier: MIT
// The feature a picked wall of a sheet metal body marks in the Timeline
// (mitcad#7818, SelectionItem::wallFeature): the one that generated the
// wall's boundary, also of a piece and in a bend; none for a boundary a
// sketch drew, for a face of a copied body, which is the copy's, and for a
// face or an edge that only refers to such a wall.
#include "UnitTests.hpp"
#include "framework/Selection.hpp"

#include <cstdio>

#include <QString>

namespace {

using namespace mitcad;

int failures = 0;

void expectWall(SelectKind kind, const char* name, const char* feature) {
  const SelectionItem item{kind, QStringLiteral("F3.b0"), QString::fromLatin1(name), QString()};
  const QString found = item.wallFeature();
  if (found != QString::fromLatin1(feature)) {
    std::fprintf(stderr, "sheet_wall_marks.cpp: %s: '%s', not '%s'\n", name, qPrintable(found), feature);
    ++failures;
  }
}

} // namespace

int sheetWallMarksTests() {
  failures = 0;
  expectWall(SelectKind::Face, "F3:sheet_side0(F5:sheet_curve(2))", "F5");
  expectWall(SelectKind::Face, "F4:sheet_bend_side100007(F12:sheet_curve(700000001))#1#0", "F12");
  expectWall(SelectKind::Face, "F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))#1", "");
  expectWall(SelectKind::Face, "F6:inst1(F3:sheet_side0(F5:sheet_curve(2)))", "");
  expectWall(SelectKind::Face, "F8:fillet(E{F3:sheet_front(0)|F3:sheet_side0(F5:sheet_curve(2))})", "");
  expectWall(SelectKind::Edge, "E{F3:sheet_front(0)|F3:sheet_side0(F5:sheet_curve(2))}", "");
  return failures;
}

MITCAD_UNIT_TEST(sheetWallMarksTests);
