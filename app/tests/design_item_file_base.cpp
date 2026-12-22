// SPDX-License-Identifier: MIT
// The suggested file names of exports and prints of one item of a design
// (mitcad#5484, GitHub mitcad/Mitcad#1747; files/Print3d.hpp):
// designItemFileBase: a saved design's only drawing (or only sketch)
// suggests the design's file name, the second of two "<design> - <item>";
// names a file cannot take are made safe; a design not saved yet keeps the
// item's own name; an item named as the design gives its name once
// (mitcad#5790). designDrawingFileBase counts drawings and cut sheets
// together; designBodyFileBase (a Flat Pattern's DXF, a die line) always
// joins the design's and the body's names.
#include "UnitTests.hpp"
#include "files/Print3d.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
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

using mitcad::designBodyFileBase;
using mitcad::designDrawingFileBase;
using mitcad::designItemFileBase;

void savedDesign() {
  const QString design = QStringLiteral("/home/user/designs/ABC-0003.mitcad");
  // The only drawing: Export… suggests ABC-0003.pdf (.svg, .dxf, .dwg).
  CHECK(designItemFileBase(design, QStringLiteral("Drawing1"), 1) == QStringLiteral("ABC-0003"));
  // The second of two drawings.
  CHECK(designItemFileBase(design, QStringLiteral("Drawing2"), 2) == QStringLiteral("ABC-0003 - Drawing2"));
  // The only sketch's print job, and one of three sketches.
  CHECK(designItemFileBase(design, QStringLiteral("Sketch1"), 1) == QStringLiteral("ABC-0003"));
  CHECK(designItemFileBase(design, QStringLiteral("Outline"), 3) == QStringLiteral("ABC-0003 - Outline"));
  // Only the last extension goes: a design named with dots keeps them.
  CHECK(designItemFileBase(QStringLiteral("/d/Lid v1.2.mitcad"), QStringLiteral("Drawing1"), 1) ==
        QStringLiteral("Lid v1.2"));
  // An item's name with characters a file cannot take.
  CHECK(designItemFileBase(design, QStringLiteral("Top/Side: A"), 2) == QStringLiteral("ABC-0003 - Top_Side_ A"));
  // A count that could not be read is not more than one.
  CHECK(designItemFileBase(design, QStringLiteral("Drawing1"), 0) == QStringLiteral("ABC-0003"));
}

void itemNamedAsDesign() {
  // Two drawings, one named as the design (mitcad#5790): ABC-0003.pdf and
  // ABC-0003 - Drawing2.pdf, not ABC-0003 - ABC-0003.pdf.
  const QString design = QStringLiteral("/home/user/designs/ABC-0003.mitcad");
  CHECK(designItemFileBase(design, QStringLiteral("ABC-0003"), 2) == QStringLiteral("ABC-0003"));
  CHECK(designItemFileBase(design, QStringLiteral("Drawing2"), 2) == QStringLiteral("ABC-0003 - Drawing2"));
  // Compared ignoring case, as Windows and macOS compare file names, and
  // after the name is made safe.
  CHECK(designItemFileBase(design, QStringLiteral("abc-0003"), 2) == QStringLiteral("ABC-0003"));
  CHECK(designItemFileBase(QStringLiteral("/d/A_B.mitcad"), QStringLiteral("A/B"), 3) == QStringLiteral("A_B"));
  CHECK(designItemFileBase(design, QStringLiteral("ABC-0003 "), 2) == QStringLiteral("ABC-0003"));
}

void drawingsAndCutSheets() {
  const QString design = QStringLiteral("/home/user/designs/ABC-0003.mitcad");
  // One drawing and one cut sheet (the `drawings` query's answer, both
  // kinds): counted together, each suggests its own name (mitcad#5790).
  const QJsonArray both = {
      QJsonObject{{QStringLiteral("drawing"), QStringLiteral("D1")},
                  {QStringLiteral("name"), QStringLiteral("Drawing1")},
                  {QStringLiteral("kind"), QStringLiteral("drawing")}},
      QJsonObject{{QStringLiteral("drawing"), QStringLiteral("D2")},
                  {QStringLiteral("name"), QStringLiteral("Plates")},
                  {QStringLiteral("kind"), QStringLiteral("cut_sheet")}},
  };
  CHECK(designDrawingFileBase(design, QStringLiteral("Drawing1"), both) == QStringLiteral("ABC-0003 - Drawing1"));
  CHECK(designDrawingFileBase(design, QStringLiteral("Plates"), both) == QStringLiteral("ABC-0003 - Plates"));
  // One drawing alone, or one cut sheet alone: the design's name.
  const QJsonArray drawing = {both.at(0)};
  const QJsonArray cutSheet = {both.at(1)};
  CHECK(designDrawingFileBase(design, QStringLiteral("Drawing1"), drawing) == QStringLiteral("ABC-0003"));
  CHECK(designDrawingFileBase(design, QStringLiteral("Plates"), cutSheet) == QStringLiteral("ABC-0003"));
  // Drawings not counted (the query failed): the design's name.
  CHECK(designDrawingFileBase(design, QStringLiteral("Drawing1"), QJsonArray()) == QStringLiteral("ABC-0003"));
  // A design not saved yet: the drawing's name.
  CHECK(designDrawingFileBase(QString(), QStringLiteral("Drawing1"), both) == QStringLiteral("Drawing1"));
}

void bodies() {
  // A Flat Pattern's DXF and a die line (mitcad#5790): "<design> - <body>"
  // with one sheet-metal body as with two.
  const QString design = QStringLiteral("/home/user/designs/PAC-COL-0003.mitcad");
  CHECK(designBodyFileBase(design, QStringLiteral("Body1")) == QStringLiteral("PAC-COL-0003 - Body1"));
  CHECK(designBodyFileBase(design, QStringLiteral("Body2")) == QStringLiteral("PAC-COL-0003 - Body2"));
  CHECK(designBodyFileBase(QStringLiteral("/d/Carton.mitcad"), QStringLiteral("Box")) == QStringLiteral("Carton - Box"));
  // A body named as the design: its name once.
  CHECK(designBodyFileBase(QStringLiteral("/d/Carton.mitcad"), QStringLiteral("Carton")) == QStringLiteral("Carton"));
  CHECK(designBodyFileBase(QStringLiteral("/d/Bracket.mitcad"), QStringLiteral("BRACKET")) == QStringLiteral("Bracket"));
  // A body's name with characters a file cannot take.
  CHECK(designBodyFileBase(design, QStringLiteral("Lid: top")) == QStringLiteral("PAC-COL-0003 - Lid_ top"));
  // A design not saved yet: the body's name, made safe.
  CHECK(designBodyFileBase(QString(), QStringLiteral("Body1")) == QStringLiteral("Body1"));
  CHECK(designBodyFileBase(QString(), QStringLiteral("Lid: top")) == QStringLiteral("Lid_ top"));
}

void unsavedDesign() {
  // Today's names: the item's own, as it is.
  CHECK(designItemFileBase(QString(), QStringLiteral("Drawing1"), 1) == QStringLiteral("Drawing1"));
  CHECK(designItemFileBase(QString(), QStringLiteral("Drawing2"), 2) == QStringLiteral("Drawing2"));
  CHECK(designItemFileBase(QString(), QStringLiteral("Sketch1"), 3) == QStringLiteral("Sketch1"));
}

} // namespace

int designItemFileBaseTests() {
  savedDesign();
  itemNamedAsDesign();
  drawingsAndCutSheets();
  bodies();
  unsavedDesign();
  return failures;
}
MITCAD_UNIT_TEST(designItemFileBaseTests);
