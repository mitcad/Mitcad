// SPDX-License-Identifier: MIT
// The Parameters window's Search across its tabs (browser/ParametersSearch,
// mitcad#4492, GitHub mitcad/Mitcad#1572): the Form tab's matches in a
// shown field's label, help and value (a choice by its label) and a
// section's title and help, none in a hidden field or section; the Tables
// tab's in a table's name and comment, a column's label and a cell's
// text; and the tab a search opens: the current one when it matches, else
// the first matching one in the tabs' order, none for no match.
#include "UnitTests.hpp"
#include "browser/ParametersSearch.hpp"
#include "forms/FormData.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameters_search.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::parameters_search;

forms::Field field(const QString& name, const QString& label, const QString& help, const QString& text) {
  forms::Field made;
  made.name = name;
  made.label = label;
  made.help = help;
  made.type = QStringLiteral("number");
  made.unit = QStringLiteral("mm");
  made.text = text;
  return made;
}

forms::Form sampleForm() {
  forms::Form form;
  form.fields << field(QStringLiteral("width"), QStringLiteral("Shelf width"), QStringLiteral("Across the wall"),
                       QStringLiteral("600 mm"));
  forms::Field hidden = field(QStringLiteral("secret"), QStringLiteral("Hidden knob"), QString(), QStringLiteral("1 mm"));
  hidden.visible = false;
  form.fields << hidden;
  forms::Section finish;
  finish.group = QStringLiteral("Finish");
  finish.help = QStringLiteral("How the surface is treated");
  forms::Field wood;
  wood.name = QStringLiteral("wood");
  wood.type = QStringLiteral("choice");
  wood.value = QStringLiteral("oak");
  forms::Choice oak;
  oak.value = QStringLiteral("oak");
  oak.label = QStringLiteral("Smoked oak");
  forms::Choice pine;
  pine.value = QStringLiteral("pine");
  pine.label = QStringLiteral("Pine");
  wood.choices << oak << pine;
  finish.fields << wood;
  forms::Section closed;
  closed.group = QStringLiteral("Finish/Gloss");
  closed.visible = false;
  closed.fields << field(QStringLiteral("gloss"), QStringLiteral("Gloss level"), QString(), QStringLiteral("2 mm"));
  finish.sections << closed;
  form.sections << finish;
  return form;
}

void matchTests() {
  CHECK(matches(QStringLiteral("Shelf width"), QStringLiteral("  WIDTH ")));
  CHECK(!matches(QStringLiteral("Shelf width"), QStringLiteral("   ")));
  CHECK(!matches(QStringLiteral("Shelf width"), QStringLiteral("depth")));
}

void formTests() {
  const forms::Form form = sampleForm();
  QVector<FormHit> hits = formHits(form, QStringLiteral("shelf"));
  CHECK(hits.size() == 1 && hits.at(0).field == QStringLiteral("width") && hits.at(0).what == QStringLiteral("label"));
  hits = formHits(form, QStringLiteral("wall"));
  CHECK(hits.size() == 1 && hits.at(0).what == QStringLiteral("help"));
  hits = formHits(form, QStringLiteral("600"));
  CHECK(hits.size() == 1 && hits.at(0).what == QStringLiteral("value"));
  // A choice by the label it shows, in its section.
  hits = formHits(form, QStringLiteral("smoked"));
  CHECK(hits.size() == 1 && hits.at(0).field == QStringLiteral("wood") &&
        hits.at(0).section == QStringLiteral("Finish") && hits.at(0).what == QStringLiteral("value"));
  // Pine is offered, not shown.
  CHECK(formHits(form, QStringLiteral("pine")).isEmpty());
  // A section's title and help.
  hits = formHits(form, QStringLiteral("finish"));
  CHECK(hits.size() == 1 && hits.at(0).field.isEmpty() && hits.at(0).what == QStringLiteral("section"));
  CHECK(formHits(form, QStringLiteral("treated")).size() == 1);
  // Hidden fields and sections are not found.
  CHECK(formHits(form, QStringLiteral("knob")).isEmpty());
  CHECK(formHits(form, QStringLiteral("gloss")).isEmpty());
  CHECK(formHits(form, QString()).isEmpty());
}

QJsonArray sampleTables() {
  QJsonObject table{
      {QStringLiteral("name"), QStringLiteral("Screws")},
      {QStringLiteral("comment"), QStringLiteral("Metric socket heads")},
      {QStringLiteral("columns"),
       QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Size")}, {QStringLiteral("unit"), QStringLiteral("Text")}},
                  QJsonObject{{QStringLiteral("name"), QStringLiteral("Head")}, {QStringLiteral("unit"), QStringLiteral("mm")}}}},
      {QStringLiteral("rows"), QJsonArray{QJsonArray{QStringLiteral("M4"), 7.0}, QJsonArray{QStringLiteral("M5"), 8.5}}},
  };
  return QJsonArray{table};
}

void tableTests() {
  const QJsonArray tables = sampleTables();
  QVector<TableHit> hits = tableHits(tables, QStringLiteral("screw"));
  CHECK(hits.size() == 1 && hits.at(0).table == QStringLiteral("Screws") && hits.at(0).what == QStringLiteral("name"));
  hits = tableHits(tables, QStringLiteral("socket"));
  CHECK(hits.size() == 1 && hits.at(0).what == QStringLiteral("comment"));
  // A column by its header's label, its unit too.
  hits = tableHits(tables, QStringLiteral("head [mm"));
  CHECK(hits.size() == 1 && hits.at(0).what == QStringLiteral("column") && hits.at(0).column == 1);
  // A cell's text, a number as the grid shows it.
  hits = tableHits(tables, QStringLiteral("m5"));
  CHECK(hits.size() == 1 && hits.at(0).what == QStringLiteral("cell") && hits.at(0).row == 1 && hits.at(0).column == 0);
  hits = tableHits(tables, QStringLiteral("8.5"));
  CHECK(hits.size() == 1 && hits.at(0).row == 1 && hits.at(0).column == 1);
  CHECK(tableHits(tables, QStringLiteral("washer")).isEmpty());
  CHECK(tableHits(tables, QStringLiteral(" ")).isEmpty());
}

void tabTests() {
  // The current tab kept when it matches.
  CHECK(tabToOpen({true, false, true, false}, 2) == 2);
  // Else the first matching one in the tabs' order.
  CHECK(tabToOpen({false, false, true, true}, 0) == 2);
  CHECK(tabToOpen({false, true, false, true}, 2) == 1);
  // None: the current tab stays.
  CHECK(tabToOpen({false, false, false, false}, 1) == -1);
  CHECK(tabToOpen({}, 0) == -1);
}

} // namespace

int parametersSearchTests() {
  matchTests();
  formTests();
  tableTests();
  tabTests();
  return failures;
}
MITCAD_UNIT_TEST(parametersSearchTests);
