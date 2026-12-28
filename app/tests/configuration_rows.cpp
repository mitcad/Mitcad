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
// platform. On a tool card the row is shown by its designation alone, and
// Place Component's options take the size a hole chose (mitcad#6920); the
// card says a designation once (forms::cardShowsDesignation, mitcad#7050).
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
  // The tooltip gives the row's name, not its designation.
  CHECK(shown->toolTip() == forms::shownRowTip(QStringLiteral("300 mm")));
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

// On a tool card (Place Component, Edit Options; mitcad#6920) the row is
// shown by its designation alone, when no field shows it already.
void cardShowsTheDesignation() {
  // A bare name ("400 mm", with no designation): nothing.
  CHECK(forms::cardDesignation(forms::readForm(drawerFront(true, true, QStringLiteral("400 mm")))).isEmpty());
  CHECK(forms::cardDesignation(forms::readForm(drawerFront(true, true, QString()))).isEmpty());
  // A designation no field shows.
  QJsonObject named = drawerFront(true, true, QStringLiteral("300 mm"));
  CHECK(forms::cardDesignation(forms::readForm(named)) == QStringLiteral("Drawer front 300 mm"));
  // One the field Length shows ("400 mm").
  QJsonArray rows = named.value(QStringLiteral("rows")).toArray();
  QJsonObject first = rows.at(0).toObject();
  first.insert(QStringLiteral("designation"), QStringLiteral("400 mm"));
  rows.replace(0, first);
  named.insert(QStringLiteral("rows"), rows);
  CHECK(forms::cardDesignation(forms::readForm(named)).isEmpty());

  // Whether the card's own Designation line would say it again (mitcad#7050):
  // the row under the fields, a field, and the row a chooser shows do.
  const QString front = QStringLiteral("Drawer front 300 mm");
  const auto shows = [](const QJsonObject& json, const QString& designation) {
    return forms::cardShowsDesignation(forms::readForm(json), designation);
  };
  CHECK(shows(drawerFront(true, true, QStringLiteral("300 mm")), front));
  CHECK(shows(drawerFront(true, true, QStringLiteral("500 mm")), QStringLiteral("400 mm"))); // the field Length
  CHECK(shows(drawerFront(true, false, QStringLiteral("500 mm")), QStringLiteral("500 mm")));
  CHECK(shows(drawerFront(false, false, QStringLiteral("500 mm")), QStringLiteral("500 mm")));
  // Shown nowhere: a chooser has the row's name, a row without a designation
  // of its own nothing (the library named the size), and no size none.
  CHECK(!shows(drawerFront(true, false, QStringLiteral("300 mm")), front));
  CHECK(!shows(drawerFront(false, false, QStringLiteral("300 mm")), front));
  CHECK(!shows(drawerFront(true, true, QStringLiteral("500 mm")), QStringLiteral("Drawer front 500 mm")));
  CHECK(!shows(drawerFront(true, true, QString()), front));
  CHECK(!shows(drawerFront(true, true, QStringLiteral("300 mm")), QString()));

  ParameterForm form([](const QJsonObject&) {});
  form.setDesignationOnly(true);
  form.setForm(drawerFront(true, true, QStringLiteral("300 mm")));
  CHECK(form.shownRow()->isVisibleTo(&form) && form.shownRow()->text() == QStringLiteral("Drawer front 300 mm"));
  form.setForm(drawerFront(true, true, QStringLiteral("400 mm")));
  CHECK(!form.shownRow()->isVisibleTo(&form) && form.shownRow()->text().isEmpty());
  form.setForm(named);
  CHECK(!form.shownRow()->isVisibleTo(&form));
}

// What an edit sets by hand, and the size a hole chose taken into the form's
// values (mitcad#6920): a closed table's row, an open table's option.
void sizeOfTheHole() {
  const forms::Form closed = forms::readForm(drawerFront(true, true, QStringLiteral("400 mm")));
  const componentform::ByHand set = componentform::byHand(
      forms::configureCommand(QStringLiteral("Length"), QStringLiteral("300 mm")), closed, closed);
  CHECK(set.set == QStringList{QStringLiteral("Length")} && set.reset.isEmpty());
  const componentform::ByHand reset =
      componentform::byHand(forms::resetCommand(QStringLiteral("Length")), closed, closed);
  CHECK(reset.set.isEmpty() && reset.reset == QStringList{QStringLiteral("Length")});
  // Another row: the row, and the fields it changed.
  QJsonObject after = drawerFront(true, true, QStringLiteral("300 mm"));
  QJsonObject length = after.value(QStringLiteral("fields")).toArray().at(0).toObject();
  length.insert(QStringLiteral("value"), 300.0);
  length.insert(QStringLiteral("text"), QStringLiteral("300 mm"));
  after.insert(QStringLiteral("fields"), QJsonArray{length});
  const componentform::ByHand row = componentform::byHand(forms::applyRowCommand(QStringLiteral("300 mm")), closed,
                                                          forms::readForm(after));
  CHECK(row.set.size() == 2 && row.set.contains(QStringLiteral("Length")));

  const QJsonObject size{{QStringLiteral("by"), QStringLiteral("diameter")},
                         {QStringLiteral("config"), QStringLiteral("300 mm")},
                         {QStringLiteral("options"), QJsonObject{{QStringLiteral("Length"), QStringLiteral("300 mm")}}}};
  componentform::LibraryEdit edit;
  CHECK(componentform::takeSize(edit, closed, size));
  CHECK(edit.config == QStringLiteral("300 mm") && edit.values.isEmpty());
  // The value tried before follows; the others stay.
  edit = componentform::LibraryEdit();
  edit.values = {{QStringLiteral("Length"), QStringLiteral("400 mm")}, {QStringLiteral("Color"), QStringLiteral("Oak")}};
  CHECK(componentform::takeSize(edit, closed, size));
  CHECK(edit.values.value(QStringLiteral("Length")).toString() == QStringLiteral("300 mm"));
  CHECK(edit.values.value(QStringLiteral("Color")).toString() == QStringLiteral("Oak"));
  // An open table: the option tried, no row; the size it has already is no
  // change.
  const forms::Form open = forms::readForm(drawerFront(false, false, QString()));
  edit = componentform::LibraryEdit();
  CHECK(componentform::takeSize(edit, open, size));
  CHECK(edit.config.isEmpty() && edit.values.value(QStringLiteral("Length")).toString() == QStringLiteral("300 mm"));
  edit = componentform::LibraryEdit();
  QJsonObject same = size;
  same.insert(QStringLiteral("options"), QJsonObject{{QStringLiteral("Length"), QStringLiteral("400 mm")}});
  CHECK(!componentform::takeSize(edit, open, same));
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
  cardShowsTheDesignation();
  sizeOfTheHole();
  rowsValues();
  editOptionsFollowsTheRow();
  return failures;
}
MITCAD_UNIT_TEST(configurationRowsTests);
