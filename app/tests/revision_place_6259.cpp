// SPDX-License-Identifier: MIT
// The title block editor's place of the revision table (mitcad#6259, the
// panel's Place): above the title block while the `drawing` query's
// `revision_table_layout` gives none, the frame's upper right corner read,
// chosen and given back as `edit_drawing_title_block`'s `revision_table`
// takes it (left out above the block).
#include "UnitTests.hpp"
#include "drawings/TitleBlockEditor.hpp"

#include <cstdio>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "revision_place_6259.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The reported ANSI B sheet: its frame and a title block as large.
QJsonObject sheetWith(const QJsonValue& table) {
  const QJsonObject layout{{QStringLiteral("width"), 406.4}, {QStringLiteral("height"), 266.7}};
  return {{QStringLiteral("title_block_layout"), layout},
          {QStringLiteral("frame"), QJsonArray{QJsonArray{12.7, 6.35}, QJsonArray{419.1, 273.05}}},
          {QStringLiteral("template"), QJsonObject{{QStringLiteral("id"), QStringLiteral("company")}}},
          {QStringLiteral("revision_table_layout"), table}};
}

} // namespace

int revisionPlace6259Tests() {
  using namespace mitcad::drawings;
  const QString above = QStringLiteral("above_block");
  const QString corner = QStringLiteral("frame_top_right");

  // A table without a place: above the block, and written without one.
  const QJsonObject four{{QStringLiteral("rows"), 4}};
  const QJsonObject inCorner{{QStringLiteral("rows"), 4}, {QStringLiteral("place"), corner}};
  std::optional<TitleBlockEditor> plain = TitleBlockEditor::fromSheet(sheetWith(four));
  CHECK(plain.has_value());
  if (plain) {
    TitleBlockEditor& e = *plain;
    CHECK(e.revisionPlace() == above);
    CHECK(e.revisionTableJson().toObject() == four);
    CHECK(!e.setRevisionPlace(above) && !e.setRevisionPlace(QStringLiteral("middle")) && !e.changed());
    // Top Right of Frame: a change, kept while the table is off.
    CHECK(e.setRevisionPlace(corner) && e.changed());
    CHECK(e.revisionTableJson().toObject() == inCorner);
    CHECK(e.setRevisionTable(false) && e.revisionTableJson().isNull());
    CHECK(e.setRevisionTable(true) && e.revisionTableJson().toObject() == inCorner);
  }

  // A template's own place read; back above the block it is left out.
  std::optional<TitleBlockEditor> own = TitleBlockEditor::fromSheet(sheetWith(inCorner));
  CHECK(own.has_value());
  if (own) {
    TitleBlockEditor& e = *own;
    CHECK(e.revisionPlace() == corner && !e.changed());
    CHECK(e.revisionTableJson().toObject() == inCorner);
    CHECK(e.setRevisionPlace(above) && e.revisionTableJson().toObject() == four);
  }
  return failures;
}
MITCAD_UNIT_TEST(revisionPlace6259Tests);
