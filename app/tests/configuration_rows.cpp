// SPDX-License-Identifier: MIT
// How the configuration's rows are offered (mitcad#2691; the owner, 29
// November 2026; docs/ui-conventions.md, Configurations: Preset, Row), on a
// synthetic drawer front: one option, Length, and rows 300 mm, 400 mm and
// 500 mm that set it (and, with Only these rows, a parameter column).
// Checks forms::rowChoice and its words, the form panel built from the
// `form` query of an open table (the Preset chooser, Custom for a
// combination of no preset), of a closed table whose options choose the row
// (no chooser, the row shown under the fields: its designation, else its
// name) and of a closed table whose options do not (the Row chooser, No row
// for none); the Options tab's rows' values of a closed table
// (configurations::rowValues); and Edit Options following the row a closed
// table's options chose (componentform::followRow). On Qt's offscreen
// platform.
#include "UnitTests.hpp"
#include "browser/ConfigurationsData.hpp"
#include "forms/FormData.hpp"
#include "forms/ParameterForm.hpp"
#include "library/ComponentForm.hpp"

#include <cstdio>

#include <QComboBox>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QList>
#include <QPair>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "configuration_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
namespace cfg = configurations;

// The drawer front's form: Length an option of no group, its rows with a
// designation on 300 mm only, `row` the row the values match (empty: none).
QJsonObject drawerFront(bool closed, bool rowsByOptions, const QString& row) {
  const QJsonObject length{{QStringLiteral("name"), QStringLiteral("Length")},
                           {QStringLiteral("label"), QString()},
                           {QStringLiteral("help"), QString()},
                           {QStringLiteral("type"), QStringLiteral("number")},
                           {QStringLiteral("unit"), QStringLiteral("mm")},
                           {QStringLiteral("widget"), QStringLiteral("field")},
                           {QStringLiteral("expression"), QStringLiteral("400 mm")},
                           {QStringLiteral("value"), 400.0},
                           {QStringLiteral("text"), QStringLiteral("400 mm")},
                           {QStringLiteral("formula"), QJsonValue(QJsonValue::Null)},
                           {QStringLiteral("overridden"), false},
                           {QStringLiteral("driven"), false},
                           {QStringLiteral("option"), true},
                           {QStringLiteral("restricted_by"), QJsonArray()},
                           {QStringLiteral("visible"), true}};
  const auto rowOf = [](const QString& name, const QJsonValue& designation) {
    return QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("designation"), designation}};
  };
  return QJsonObject{
      {QStringLiteral("fields"), QJsonArray{length}},
      {QStringLiteral("sections"), QJsonArray()},
      {QStringLiteral("rows"), QJsonArray{rowOf(QStringLiteral("300 mm"), QStringLiteral("Drawer front 300 mm")),
                                          rowOf(QStringLiteral("400 mm"), QJsonValue(QJsonValue::Null)),
                                          rowOf(QStringLiteral("500 mm"), QJsonValue(QJsonValue::Null))}},
      {QStringLiteral("row"), row.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(row)},
      {QStringLiteral("closed"), closed},
      {QStringLiteral("rows_by_options"), rowsByOptions},
      {QStringLiteral("problems"), QJsonArray()},
      {QStringLiteral("warnings"), QJsonArray()}};
}

// Lets the posted layout requests run.
void settle() {
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::processEvents();
  }
}

QLabel* rowLabel(const ParameterForm& form) {
  return form.findChild<QLabel*>(QStringLiteral("parameterFormConfigurationRowLabel"));
}

void choiceAndWords() {
  CHECK(forms::rowChoice(false, false, false) == forms::RowChoice::None);
  CHECK(forms::rowChoice(false, true, true) == forms::RowChoice::None);
  CHECK(forms::rowChoice(true, false, false) == forms::RowChoice::Preset);
  // An open table's rows are presets, whatever rows_by_options says.
  CHECK(forms::rowChoice(true, false, true) == forms::RowChoice::Preset);
  CHECK(forms::rowChoice(true, true, false) == forms::RowChoice::Row);
  CHECK(forms::rowChoice(true, true, true) == forms::RowChoice::Shown);
  CHECK(forms::rowChooserLabel(forms::RowChoice::Preset) == QStringLiteral("Preset"));
  CHECK(forms::rowChooserLabel(forms::RowChoice::Row) == QStringLiteral("Row"));
  CHECK(forms::rowChooserLabel(forms::RowChoice::Shown).isEmpty());
  CHECK(forms::noRowText(forms::RowChoice::Preset) == QStringLiteral("Custom"));
  CHECK(forms::noRowText(forms::RowChoice::Row) == QStringLiteral("No row"));
  CHECK(forms::rowChooserTip(forms::RowChoice::Preset).startsWith(QStringLiteral("Choose a preset")));
  CHECK(forms::rowChooserTip(forms::RowChoice::Row).startsWith(QStringLiteral("Choose a row")));
  CHECK(forms::shownRow(QStringLiteral("300 mm"), QStringLiteral("Drawer front 300 mm")) ==
        QStringLiteral("Drawer front 300 mm"));
  CHECK(forms::shownRow(QStringLiteral("400 mm"), QString()) == QStringLiteral("400 mm"));
  CHECK(forms::shownRowTip(QStringLiteral("400 mm")).endsWith(QStringLiteral("400 mm")));
  // Read from the query.
  const forms::Form closed = forms::readForm(drawerFront(true, true, QStringLiteral("400 mm")));
  CHECK(closed.closed && closed.rowsByOptions && closed.rowChoice() == forms::RowChoice::Shown);
  CHECK(closed.findRow(QStringLiteral("300 mm")) != nullptr &&
        closed.findRow(QStringLiteral("300 mm"))->designation == QStringLiteral("Drawer front 300 mm"));
  CHECK(closed.findRow(QStringLiteral("600 mm")) == nullptr);
  const forms::Form open = forms::readForm(drawerFront(false, false, QString()));
  CHECK(!open.closed && !open.rowsByOptions && open.rowChoice() == forms::RowChoice::Preset);
  // A form of an older answer, without the fields: an open table's.
  QJsonObject older = drawerFront(true, true, QString());
  older.remove(QStringLiteral("closed"));
  older.remove(QStringLiteral("rows_by_options"));
  CHECK(forms::readForm(older).rowChoice() == forms::RowChoice::Preset);
}

void openTableOffersPresets() {
  ParameterForm form([](const QJsonObject&) {});
  form.setForm(drawerFront(false, false, QStringLiteral("400 mm")));
  QComboBox* rows = form.rowChooser();
  CHECK(rows->isVisibleTo(&form) && rows->count() == 3 && rows->currentText() == QStringLiteral("400 mm"));
  CHECK(rowLabel(form) != nullptr && rowLabel(form)->text() == QStringLiteral("Preset"));
  CHECK(rows->accessibleName() == QStringLiteral("Preset"));
  CHECK(rows->toolTip().startsWith(QStringLiteral("Choose a preset")));
  CHECK(!form.shownRow()->isVisibleTo(&form));
  CHECK(form.focusOrder().contains(rows));
  // A combination of no preset: Custom.
  form.setForm(drawerFront(false, false, QString()));
  CHECK(rows->currentIndex() == -1 && rows->placeholderText() == QStringLiteral("Custom"));
}

void closedTableShowsTheRow() {
  ParameterForm form([](const QJsonObject&) {});
  form.resize(500, 400);
  form.setForm(drawerFront(true, true, QStringLiteral("300 mm")));
  form.show();
  settle();
  // The options choose the row: no chooser, the row under the fields.
  CHECK(!form.rowChooser()->isVisibleTo(&form));
  CHECK(!form.focusOrder().contains(form.rowChooser()));
  QLabel* shown = form.shownRow();
  CHECK(shown->isVisibleTo(&form) && shown->text() == QStringLiteral("Drawer front 300 mm"));
  CHECK(shown->toolTip().endsWith(QStringLiteral("300 mm")));
  // Under the fields.
  QWidget* length = form.control(QStringLiteral("Length"));
  CHECK(length != nullptr);
  if (length != nullptr) {
    CHECK(shown->mapTo(&form, QPoint(0, 0)).y() > length->mapTo(&form, QPoint(0, 0)).y());
  }
  // A row without a designation: its name.
  form.setForm(drawerFront(true, true, QStringLiteral("400 mm")));
  CHECK(shown->isVisibleTo(&form) && shown->text() == QStringLiteral("400 mm"));
  // Values that are no row: nothing shown.
  form.setForm(drawerFront(true, true, QString()));
  CHECK(!shown->isVisibleTo(&form));
  // The options do not choose the row: the Row chooser, No row for none.
  form.setForm(drawerFront(true, false, QString()));
  CHECK(form.rowChooser()->isVisibleTo(&form) && !shown->isVisibleTo(&form));
  CHECK(rowLabel(form) != nullptr && rowLabel(form)->text() == QStringLiteral("Row"));
  CHECK(form.rowChooser()->placeholderText() == QStringLiteral("No row"));
  CHECK(form.rowChooser()->toolTip().startsWith(QStringLiteral("Choose a row")));
}

cfg::Row tableRow(const QString& length, const QString& depth) {
  cfg::Row row;
  row.name = length;
  row.values = {qMakePair(QStringLiteral("Length"), length), qMakePair(QStringLiteral("Depth"), depth)};
  return row;
}

void rowsValues() {
  cfg::Table table;
  table.options = {QStringLiteral("Length")};
  table.closed = true;
  table.parameters = {QStringLiteral("Depth")};
  table.rows = {tableRow(QStringLiteral("300 mm"), QStringLiteral("12 mm")),
                tableRow(QStringLiteral("400 mm"), QStringLiteral("14 mm")),
                tableRow(QStringLiteral("400mm"), QStringLiteral("16 mm"))};
  // Each value once, as the Rows sheet shows it.
  CHECK(cfg::rowValues(table, QStringLiteral("Length"), false) ==
        QStringList({QStringLiteral("300 mm"), QStringLiteral("400 mm")}));
  // An open table's options are free of the rows.
  table.closed = false;
  CHECK(cfg::rowValues(table, QStringLiteral("Length"), false).isEmpty());
  // Nor a closed table's open option.
  table.closed = true;
  table.other.insert(QStringLiteral("open"), QJsonArray{QStringLiteral("Length")});
  CHECK(cfg::rowValues(table, QStringLiteral("Length"), false).isEmpty());
  // A domain free of its own.
  cfg::Domain domain;
  CHECK(domain.isFree());
  domain.kind = cfg::Domain::Kind::Range;
  CHECK(domain.isFree());
  domain.min = 300.0;
  CHECK(!domain.isFree());
}

void editOptionsFollowsTheRow() {
  componentform::ComponentEdit edit;
  edit.component = QStringLiteral("C1");
  edit.startConfig = QStringLiteral("300 mm");
  // An open table: the options leave the row as it is.
  CHECK(!componentform::followRow(edit, forms::readForm(drawerFront(false, false, QStringLiteral("400 mm")))));
  CHECK(edit.config.isEmpty());
  // A closed table whose options chose 400 mm: the component starts from it.
  CHECK(componentform::followRow(edit, forms::readForm(drawerFront(true, true, QStringLiteral("400 mm")))));
  CHECK(edit.config == QStringLiteral("400 mm"));
  CHECK(!componentform::followRow(edit, forms::readForm(drawerFront(true, true, QStringLiteral("400 mm")))));
  // Its own row again: its own.
  CHECK(componentform::followRow(edit, forms::readForm(drawerFront(true, true, QStringLiteral("300 mm")))));
  CHECK(edit.config.isEmpty());
  // Values that are no row, or rows chosen by name: as it is.
  CHECK(!componentform::followRow(edit, forms::readForm(drawerFront(true, true, QString()))));
  CHECK(!componentform::followRow(edit, forms::readForm(drawerFront(true, false, QStringLiteral("400 mm")))));
}

} // namespace

int configurationRowsTests() {
  failures = 0;
  choiceAndWords();
  openTableOffersPresets();
  closedTableShowsTheRow();
  rowsValues();
  editOptionsFollowsTheRow();
  return failures;
}
MITCAD_UNIT_TEST(configurationRowsTests);
