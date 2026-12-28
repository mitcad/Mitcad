// SPDX-License-Identifier: MIT
// The fx of the Material and Appearance tools (mitcad#1059): the rows of an
// option from a binding read back, the expression the rows give, and the
// table kept in a command's state.
#include "UnitTests.hpp"
#include "commands/MaterialBinding.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QVector>

#include "browser/Bindings.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "material_tool.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::BindingOption;
using mitcad::BindingTable;
using mitcad::OptionMapping;

QJsonObject listedValue(const char* expression, const char* text) {
  return QJsonObject{{QStringLiteral("expression"), QString::fromUtf8(expression)},
                     {QStringLiteral("text"), QString::fromUtf8(text)}};
}

// A configuration with Color ('Red', 'Black'; now Black) and a user
// parameter Size with a list of values; Count is a plain parameter.
QVector<BindingOption> options() {
  QJsonArray colorValues;
  colorValues.append(listedValue("'Red'", "Red"));
  colorValues.append(listedValue("'Black'", "Black"));
  QJsonObject color{{QStringLiteral("name"), QStringLiteral("Color")},
                    {QStringLiteral("kind"), QStringLiteral("text")},
                    {QStringLiteral("expression"), QStringLiteral("'Black'")},
                    {QStringLiteral("text"), QStringLiteral("Black")},
                    {QStringLiteral("domain"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("list")},
                                                           {QStringLiteral("values"), colorValues}}}};
  QJsonArray configured;
  configured.append(color);
  const QJsonObject configure{{QStringLiteral("options"), configured}};
  QJsonArray sizes;
  sizes.append(QStringLiteral("10 mm"));
  sizes.append(QStringLiteral("20 mm"));
  QJsonArray parameters;
  parameters.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("Size")},
                                {QStringLiteral("kind"), QStringLiteral("user")},
                                {QStringLiteral("expression"), QStringLiteral("20 mm")},
                                {QStringLiteral("limits"), QJsonObject{{QStringLiteral("values"), sizes}}}});
  parameters.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("Count")},
                                {QStringLiteral("kind"), QStringLiteral("user")},
                                {QStringLiteral("expression"), QStringLiteral("4")}});
  // The configuration's option again as a parameter: listed once.
  QJsonArray colors;
  colors.append(QStringLiteral("'Red'"));
  parameters.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("Color")},
                                {QStringLiteral("kind"), QStringLiteral("user")},
                                {QStringLiteral("limits"), QJsonObject{{QStringLiteral("values"), colors}}}});
  return mitcad::bindingOptions(configure, parameters);
}

void tableTests() {
  const QVector<BindingOption> listed = options();
  const BindingOption* color = mitcad::findBindingOption(listed, QStringLiteral("Color"));
  CHECK(color != nullptr);
  // A binding made earlier (in the windows, mitcad#861) read back: its
  // rows in the option's order, the default kept for a closed list.
  OptionMapping mapping;
  CHECK(OptionMapping::parse(QStringLiteral("switch(Color; 'Black'; 'petg'; 'Red'; 'Shop PETG'; 'pla')"), &mapping));
  BindingTable table = mitcad::bindingTable(QStringLiteral("Color"), color, &mapping, QString());
  CHECK(table.rows.size() == 2);
  CHECK(table.rows.value(0).shown == QStringLiteral("Red"));
  CHECK(table.rows.value(0).result == QStringLiteral("'Shop PETG'"));
  CHECK(table.rows.value(1).result == QStringLiteral("'petg'"));
  CHECK(table.keptOtherwise == QStringLiteral("'pla'"));
  CHECK(!mitcad::isCurrentRow(table, color, 0));
  CHECK(mitcad::isCurrentRow(table, color, 1)); // Black is the design's value now
  // Written back in the option's order, the default last.
  CHECK(mitcad::bindingExpression(table) == QStringLiteral("switch(Color; 'Red'; 'Shop PETG'; 'Black'; 'petg'; 'pla')"));
  // A row left as the default is left out; none left: the default alone.
  table.rows[0].result.clear();
  CHECK(mitcad::bindingExpression(table) == QStringLiteral("switch(Color; 'Black'; 'petg'; 'pla')"));
  table.rows[1].result.clear();
  CHECK(mitcad::bindingExpression(table) == QStringLiteral("'pla'"));
  table.keptOtherwise.clear();
  CHECK(mitcad::bindingExpression(table).isEmpty());

  // A new table of an option: every value prefilled, nothing changes until
  // a row does.
  const BindingTable fresh = mitcad::bindingTable(QStringLiteral("Color"), color, nullptr, QStringLiteral("'steel'"));
  CHECK(fresh.rows.size() == 2);
  CHECK(fresh.rows.value(0).result == QStringLiteral("'steel'"));
  CHECK(fresh.keptOtherwise.isEmpty());

  // An option the design no longer lists: the mapping's values and Other.
  OptionMapping gone;
  CHECK(OptionMapping::parse(QStringLiteral("switch(Finish; 'Matt'; 'paint_black'; 'paint_white')"), &gone));
  const BindingTable old = mitcad::bindingTable(QStringLiteral("Finish"), nullptr, &gone, QString());
  CHECK(old.rows.size() == 2);
  CHECK(old.rows.value(0).shown == QStringLiteral("Matt"));
  CHECK(old.rows.value(1).other && old.rows.value(1).result == QStringLiteral("'paint_white'"));
  CHECK(mitcad::bindingExpression(old) == QStringLiteral("switch(Finish; 'Matt'; 'paint_black'; 'paint_white')"));

  // Kept in a command's state and read back.
  const BindingTable back = mitcad::bindingTableOf(mitcad::bindingTableJson(old));
  CHECK(back.option == QStringLiteral("Finish"));
  CHECK(back.rows.size() == 2);
  CHECK(back.rows.value(1).other);
  CHECK(mitcad::bindingExpression(back) == mitcad::bindingExpression(old));
}

} // namespace

int materialToolTests() {
  tableTests();
  return failures;
}
MITCAD_UNIT_TEST(materialToolTests);
