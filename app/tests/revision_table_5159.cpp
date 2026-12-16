// SPDX-License-Identifier: MIT
// The title block editor's revision table (mitcad#5159): read from the
// `drawing` query's `revision_table_layout`, checked on and off (its rows
// and columns kept while it is off), its Revision Rows and its columns'
// headings and widths, and given back as `edit_drawing_title_block`'s
// `revision_table` (null for none, its columns only once they are the
// template's own or typed).
#include "UnitTests.hpp"
#include "drawings/TitleBlockEditor.hpp"

#include <cstdio>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "revision_table_5159.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// An A3 sheet's frame and a 180 x 40 block without lines or fields, with
// the revision table given (null for none).
QJsonObject sheetWith(const QJsonValue& table) {
  const QJsonObject layout{{QStringLiteral("width"), 180.0}, {QStringLiteral("height"), 40.0}};
  return {{QStringLiteral("title_block_layout"), layout},
          {QStringLiteral("frame"), QJsonArray{QJsonArray{20.0, 10.0}, QJsonArray{410.0, 287.0}}},
          {QStringLiteral("title_box"), QJsonArray{QJsonArray{230.0, 10.0}, QJsonArray{410.0, 50.0}}},
          {QStringLiteral("template"), QJsonObject{{QStringLiteral("id"), QStringLiteral("company")}}},
          {QStringLiteral("revision_table_layout"), table}};
}

QJsonObject column(const QString& heading, double width) {
  QJsonObject out{{QStringLiteral("heading"), heading}};
  if (width > 0.0) {
    out.insert(QStringLiteral("width"), width);
  }
  return out;
}

} // namespace

int revisionTable5159Tests() {
  using namespace mitcad::drawings;

  // MitCad's columns while a template gives none.
  const QVector<RevisionTableColumn> defaults = defaultRevisionColumns();
  CHECK(defaults.size() == 4);
  if (defaults.size() == 4) {
    CHECK(defaults.at(0).heading == QStringLiteral("REV") && defaults.at(0).width == 12.0);
    CHECK(defaults.at(1).heading == QStringLiteral("DESCRIPTION") && defaults.at(1).width == 0.0);
    CHECK(defaults.at(2).heading == QStringLiteral("DATE") && defaults.at(2).width == 24.0);
    CHECK(defaults.at(3).heading == QStringLiteral("BY") && defaults.at(3).width == 28.0);
  }

  // A template without a table (the report's imported block): off, null;
  // checked, a table of 4 rows with MitCad's columns, a change.
  std::optional<TitleBlockEditor> none = TitleBlockEditor::fromSheet(sheetWith(QJsonValue(QJsonValue::Null)));
  CHECK(none.has_value());
  if (none) {
    TitleBlockEditor& e = *none;
    CHECK(!e.hasRevisionTable() && !e.changed());
    CHECK(e.revisionTableJson().isNull());
    CHECK(e.revisionColumns().size() == 4 && e.revisionColumns().at(1).heading == QStringLiteral("DESCRIPTION"));
    CHECK(!e.setRevisionTable(false) && !e.changed());
    CHECK(e.setRevisionTable(true) && e.hasRevisionTable() && e.changed());
    CHECK(e.revisionTableJson().toObject() == (QJsonObject{{QStringLiteral("rows"), 4}}));
    // Revision Rows: 1 to 50.
    CHECK(e.setRevisionRows(6) && e.revisionRows() == 6);
    CHECK(e.setRevisionRows(0) && e.revisionRows() == 1);
    CHECK(e.setRevisionRows(80) && e.revisionRows() == 50);
    CHECK(!e.setRevisionRows(50));
    CHECK(e.setRevisionRows(3));
    // Cleared: null, its rows kept for when it is checked again.
    CHECK(e.setRevisionTable(false) && e.revisionTableJson().isNull());
    CHECK(e.setRevisionTable(true) && e.revisionRows() == 3);
    CHECK(e.revisionTableJson().toObject() == (QJsonObject{{QStringLiteral("rows"), 3}}));
    // A heading typed: all four columns given, the description's width
    // left out (the rest).
    CHECK(!e.setRevisionHeading(0, QStringLiteral("REV")));
    CHECK(e.setRevisionHeading(3, QStringLiteral("APPROVED")));
    CHECK(!e.setRevisionHeading(7, QStringLiteral("ZONE")));
    const QJsonArray columns = e.revisionTableJson().toObject().value(QStringLiteral("columns")).toArray();
    CHECK(columns.size() == 4);
    CHECK(columns.at(0).toObject() == column(QStringLiteral("REV"), 12.0));
    CHECK(columns.at(1).toObject() == column(QStringLiteral("DESCRIPTION"), 0.0));
    CHECK(columns.at(3).toObject() == column(QStringLiteral("APPROVED"), 28.0));
    // Widths: at least 1 mm; the description's 0 takes the rest again.
    CHECK(e.setRevisionWidth(0, 0.2) && e.revisionColumns().at(0).width == 1.0);
    CHECK(e.setRevisionWidth(1, 60.0) && e.revisionColumns().at(1).width == 60.0);
    CHECK(e.setRevisionWidth(1, -5.0) && e.revisionColumns().at(1).width == 0.0);
    CHECK(!e.setRevisionWidth(1, 0.0));
  }

  // A template's own columns read as given, a width it leaves out
  // MitCad's; given back as they were, with the layout's other keys.
  QJsonArray own;
  own.append(column(QStringLiteral("REV."), 15.0));
  own.append(column(QStringLiteral("CHANGE"), 0.0));
  own.append(QJsonObject{{QStringLiteral("heading"), QStringLiteral("DATE")}});
  own.append(column(QStringLiteral("APPROVED"), 35.0));
  const QJsonObject layout{{QStringLiteral("rows"), 3}, {QStringLiteral("columns"), own}};
  std::optional<TitleBlockEditor> company = TitleBlockEditor::fromSheet(sheetWith(layout));
  CHECK(company.has_value());
  if (company) {
    TitleBlockEditor& e = *company;
    CHECK(e.hasRevisionTable() && e.revisionRows() == 3 && !e.changed());
    CHECK(e.revisionColumns().at(0).heading == QStringLiteral("REV.") && e.revisionColumns().at(0).width == 15.0);
    CHECK(e.revisionColumns().at(1).heading == QStringLiteral("CHANGE") && e.revisionColumns().at(1).width == 0.0);
    CHECK(e.revisionColumns().at(2).width == 24.0);
    const QJsonObject back = e.revisionTableJson().toObject();
    CHECK(back.value(QStringLiteral("rows")).toInt() == 3);
    const QJsonArray columns = back.value(QStringLiteral("columns")).toArray();
    CHECK(columns.size() == 4);
    CHECK(columns.at(0).toObject() == column(QStringLiteral("REV."), 15.0));
    CHECK(columns.at(1).toObject() == column(QStringLiteral("CHANGE"), 0.0));
    CHECK(columns.at(2).toObject() == column(QStringLiteral("DATE"), 24.0));
    // Cleared and checked again: as it was.
    CHECK(e.setRevisionTable(false) && e.setRevisionTable(true));
    CHECK(e.revisionTableJson().toObject() == back);
  }

  // A sheet without the query's key (a cut sheet's answer): no table.
  QJsonObject bare = sheetWith(QJsonValue(QJsonValue::Null));
  bare.remove(QStringLiteral("revision_table_layout"));
  std::optional<TitleBlockEditor> plain = TitleBlockEditor::fromSheet(bare);
  CHECK(plain.has_value() && !plain->hasRevisionTable());
  return failures;
}
MITCAD_UNIT_TEST(revisionTable5159Tests);
