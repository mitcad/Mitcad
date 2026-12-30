// SPDX-License-Identifier: MIT
// The BUILD lists' tables as text (mitcad#1641): csvOf's rows end in CRLF,
// and the plain-text table of Copy as Text and Save as Text… pads its
// columns to their widest cell with the numbers right-aligned.
//
// The cut list's, stock's and panels' tables in the design's length unit
// (mitcad#4287, build/CutListTables.hpp): a mm design as before, an inch
// design with 2x4 lumber in inches (decimal, fractional, feet and inches),
// lb, ft, board feet and ft²; the Kerf field's typed texts.
//
// A profile's holes in Machining and in the code columns (mitcad#7783), a
// joinery cut and a mitered end (mitcad#7789).
//
// Steel frames' plates with their holes and coped ends (mitcad#7286).
#include "UnitTests.hpp"
#include "build/CutListTables.hpp"
#include "build/ListTables.hpp"

#include <cmath>
#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "list_tables.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::build::ListTable;

QString s(const char* text) {
  return QString::fromUtf8(text);
}

// Every line ends in CRLF: no bare LF, no bare CR, the last line ended too.
bool crlfOnly(const QString& text) {
  if (!text.endsWith(QStringLiteral("\r\n"))) {
    return false;
  }
  for (qsizetype i = 0; i < text.size(); ++i) {
    if (text.at(i) == QLatin1Char('\n') && (i == 0 || text.at(i - 1) != QLatin1Char('\r'))) {
      return false;
    }
    if (text.at(i) == QLatin1Char('\r') && (i + 1 == text.size() || text.at(i + 1) != QLatin1Char('\n'))) {
      return false;
    }
  }
  return true;
}

// A cut list of three rows, one with a long component name.
ListTable cutRows() {
  return ListTable{s("Cut List"),
                   {s("Quantity"), s("Component"), s("Length (mm)"), s("End A")},
                   {{s("2"), s("Bracket"), s("500.0"), s("square")},
                    {s("1"), s("A component with a rather long name"), s("1200.0"), s("45 deg (x)")},
                    {s("12"), s("Plate"), s("80.5"), s("square")}}};
}

void csvTests() {
  // One table: the header and the rows, each ending in CRLF.
  const QString one = mitcad::build::csvOf({cutRows()});
  CHECK(crlfOnly(one));
  CHECK(one == s("Quantity,Component,Length (mm),End A\r\n"
                 "2,Bracket,500.0,square\r\n"
                 "1,A component with a rather long name,1200.0,45 deg (x)\r\n"
                 "12,Plate,80.5,square\r\n"));
  // Several tables: each one's heading, a blank line between them.
  const ListTable other{s("Other Components"), {s("Quantity"), s("Component")}, {{s("4"), s("Screw, M5")}}};
  const QString two = mitcad::build::csvOf({cutRows(), other});
  CHECK(crlfOnly(two));
  CHECK(two.startsWith(s("Cut List\r\nQuantity,Component,")));
  CHECK(two.endsWith(s("12,Plate,80.5,square\r\n\r\nOther Components\r\nQuantity,Component\r\n4,\"Screw, M5\"\r\n")));
  // A field with a line break is quoted, its break kept inside the quotes.
  const ListTable broken{QString(), {s("Name")}, {{s("two\r\nlines")}}};
  CHECK(mitcad::build::csvOf({broken}) == s("Name\r\n\"two\r\nlines\"\r\n"));
  // Property values grouped by thousands in the table (mitcad#4791): the
  // CSV writes the row's own ungrouped texts, so a spreadsheet reads them
  // as numbers; the plain text table shows them as the table does.
  ListTable grouped{QString(), {s("Component"), s("Mass")}, {{s("Frame"), s("1,234.500 kg")}}};
  grouped.csvRows = {QStringList{s("Frame"), s("1234.500 kg")}};
  CHECK(mitcad::build::csvOf({grouped}) == s("Component,Mass\r\nFrame,1234.500 kg\r\n"));
  CHECK(mitcad::build::textTableOf({grouped}).contains(s("1,234.500 kg")));
  // CSV texts that do not match the rows are not used.
  grouped.csvRows.append(QStringList{s("Other"), s("1 kg")});
  CHECK(mitcad::build::csvOf({grouped}) == s("Component,Mass\r\nFrame,\"1,234.500 kg\"\r\n"));
}

void textTests() {
  // The ticket's case: three rows, one long name. Quantity and Length are
  // numbers, right-aligned with their names; Component and End A are
  // padded to their widest cell; no spaces at a line's end.
  const QString text = mitcad::build::textTableOf({cutRows()});
  CHECK(crlfOnly(text));
  CHECK(text == s("Quantity  Component                            Length (mm)  End A\r\n"
                  "       2  Bracket                                    500.0  square\r\n"
                  "       1  A component with a rather long name       1200.0  45 deg (x)\r\n"
                  "      12  Plate                                       80.5  square\r\n"));

  // Several tables: each one's heading, a blank line between them; a cell's
  // line break becomes a space; a column with a word among its numbers keeps
  // its name on the left, its numbers still on the right.
  const ListTable stock{s("Stock"),
                        {s("Component"), s("Too Long (mm)")},
                        {{s("Profile\nlong"), s("yes")}, {s("Rail"), s("3000.0")}}};
  const QString two = mitcad::build::textTableOf({cutRows(), stock});
  CHECK(crlfOnly(two));
  CHECK(two.startsWith(s("Cut List\r\nQuantity  Component ")));
  CHECK(two.endsWith(s("      12  Plate                                       80.5  square\r\n"
                       "\r\n"
                       "Stock\r\n"
                       "Component     Too Long (mm)\r\n"
                       "Profile long  yes\r\n"
                       "Rail                 3000.0\r\n")));

  // A table without rows: its header alone. One table: no heading.
  const ListTable empty{s("Bill of Materials"), {s("Quantity"), s("Component")}, {}};
  CHECK(mitcad::build::textTableOf({empty}) == s("Quantity  Component\r\n"));

  // Widths count characters: a combining mark takes no room, ³ and ü one.
  const ListTable wide{QString(), {s("Name"), s("Volume (m³)")},
                       {{s("Bu\xcc\x88ro"), s("0.0125")}, {s("Würth"), s("1.5")}}};
  CHECK(mitcad::build::textTableOf({wide}) == s("Name   Volume (m³)\r\n"
                                                "Bu\xcc\x88ro        0.0125\r\n"
                                                "Würth          1.5\r\n"));
  // A row shorter than the columns gets empty cells; a longer one is cut.
  const ListTable ragged{QString(), {s("A"), s("B")}, {{s("x")}, {s("y"), s("z"), s("extra")}}};
  CHECK(mitcad::build::textTableOf({ragged}) == s("A  B\r\nx\r\ny  z\r\n"));

  // Lengths in fractional inches are numbers too (mitcad#4287): right-aligned.
  const ListTable inches{QString(), {s("Length (in)")}, {{s("96\"")}, {s("1 1/2\"")}, {s("8' 0\"")}}};
  CHECK(mitcad::build::textTableOf({inches}) == s("Length (in)\r\n"
                                                  "        96\"\r\n"
                                                  "     1 1/2\"\r\n"
                                                  "      8' 0\"\r\n"));
}

// `~` as the nonbreaking space that keeps a size on one line.
QString kept(const char* text) { return s(text).replace(QLatin1Char('~'), QChar(0x00A0)); }

// mitcad#4287: the build_cut_list answer of a design with four 2x4 studs
// of 8 ft (96 in: 2438.4 mm), 1-1/2 x 3-1/2 in as surfaced, cut from 8, 10
// and 12 ft stock, one end mitered and a half-lap cut into each
// (mitcad#7789); 10 lb each; 32 running feet, 14 board feet; and one
// panel of 24 x 30 x 1/2 in (5 ft², 360 in³, 2.5 board feet) with a dado
// and edge banding.
QJsonObject cutAnswer() {
  const QJsonObject square{{s("angle"), 0.0}};
  const QJsonObject stud{
      {s("quantity"), 4},
      {s("designation"), s("Stud")},
      {s("length"), 2438.4},
      {s("ends"), QJsonObject{{s("a"), QJsonObject{{s("angle"), 0.78539816339744831}, {s("tilt"), s("x")}}},
                              {s("b"), square}}},
      {s("machining"),
       QJsonArray{QJsonObject{{s("kind"), s("half_lap")}, {s("size"), QJsonArray{148.0, 24.0, 148.0}}}}},
      {s("features"), 0},
      {s("mass"), 4.5359237},
      {s("kind"), s("timber")},
      {s("material"), QJsonObject{{s("species"), s("SPF")}, {s("grade"), s("No. 2")}, {s("finish"), s("S4S")}}},
      {s("nominal"), QJsonObject{{s("width"), 101.6}, {s("height"), 50.8}, {s("name"), s("2x4")}}},
      {s("section"), QJsonObject{{s("width"), 88.9}, {s("height"), 38.1}}},
      {s("running_metres"), 9.7536},
      {s("volume"), 0.033036321024}};
  const QJsonObject stock{{s("designation"), s("Stud")},
                          {s("stock_length"), 2438.4},
                          {s("pieces"), QJsonArray{2438.4, 2438.4, 2438.4, 2438.4}},
                          {s("bars"), QJsonArray{1, 2, 3, 4}},
                          {s("needed"), 4},
                          {s("offcut"), 0.0},
                          {s("too_long"), QJsonArray()},
                          {s("config"), s("2x4")},
                          {s("stock_lengths"), QJsonArray{2438.4, 3048.0, 3657.6}}};
  const QJsonObject panel{
      {s("quantity"), 2},
      {s("designation"), s("Side")},
      {s("width"), 609.6},
      {s("height"), 762.0},
      {s("thickness"), 12.7},
      {s("grain"), s("height")},
      {s("material"), QJsonObject{{s("species"), s("Birch")}}},
      {s("machining"), QJsonArray{QJsonObject{{s("kind"), s("dado")}, {s("size"), QJsonArray{12.7, 5.08}}},
                                  QJsonObject{{s("kind"), s("tongue")}, {s("size"), QJsonArray{609.6, 5.08, 5.08}}}}},
      {s("area"), 0.4645152},
      {s("volume"), 0.00589934304},
      {s("board_feet"), 2.5},
      {s("mass"), 4.5359237},
      {s("edge_banding"), QJsonObject{{s("edges"), QJsonArray{s("width_1")}}, {s("thickness"), 0.508}}},
      {s("cut_width"), 609.6},
      {s("cut_height"), 761.492},
      {s("banding_length"), 1219.2}};
  return {{s("timber"), true},
          {s("rows"), QJsonArray{stud}},
          {s("totals"), QJsonObject{{s("mass"), 18.1436948}, {s("running_metres"), 9.7536},
                                    {s("volume"), 0.033036321024}}},
          {s("stock"), QJsonArray{stock}},
          {s("other"), QJsonArray()},
          {s("sheets"), QJsonArray{panel}}};
}

// A size as the lists write it (mitcad#7793): its spaces nonbreaking.
QString size(const char* text) { return s(text).replace(QLatin1Char(' '), QChar(0x00A0)); }

void inchDesignTests() {
  using mitcad::LengthDisplay;
  using mitcad::LengthFormat;
  using mitcad::build::cutListTables;
  // A design in inches with decimal lengths: the reported case.
  const QVector<ListTable> inch = cutListTables(cutAnswer(), LengthFormat{s("in"), LengthDisplay::Decimal});
  CHECK(inch.size() == 4);
  if (inch.size() == 4 && inch[0].rows.size() == 2 && inch[0].columns.size() == 17) {
    const ListTable& rows = inch[0];
    CHECK(rows.columns[2] == s("Length (in)"));
    CHECK(rows.columns[9] == s("Mass Each (lb)"));
    CHECK(rows.columns[13] == s("Nominal"));
    CHECK(rows.columns[14] == s("Actual (in)"));
    CHECK(rows.columns[15] == s("Running Feet (ft)"));
    CHECK(rows.columns[16] == s("Volume (board feet)"));
    const QStringList& stud = rows.rows[0];
    CHECK(stud[0] == s("4"));
    CHECK(stud[2] == s("96"));
    CHECK(stud[3] == s("45° about +X"));
    CHECK(stud[4] == s("square"));
    CHECK(stud[5] == kept("Half-lap 5.827~×~0.945~×~5.827~in"));
    CHECK(stud[9] == s("10.000"));
    CHECK(stud[13] == s("2x4"));
    CHECK(stud[14] == size("1.5 × 3.5"));
    CHECK(stud[15] == s("32.00"));
    CHECK(stud[16] == s("14.00"));
    const QStringList& total = rows.rows[1];
    CHECK(total[1] == s("Total timber"));
    CHECK(total[9] == s("40.000"));
    CHECK(total[15] == s("32.00"));
    CHECK(total[16] == s("14.00"));
  } else {
    CHECK(false);
  }
  if (inch.size() == 4 && inch[1].rows.size() == 1 && inch[1].columns.size() == 8) {
    const ListTable& stock = inch[1];
    CHECK(stock.columns[1] == s("Maximum Stock Length (in)"));
    CHECK(stock.columns[2] == s("Pieces (in, in cutting order; | between stock pieces)"));
    CHECK(stock.columns[4] == s("Offcut (in)"));
    CHECK(stock.columns[5] == s("Too Long for the Stock (in)"));
    CHECK(stock.columns[7] == s("Stock Lengths Used (in)"));
    const QStringList& row = stock.rows[0];
    CHECK(row[1] == s("96"));
    CHECK(row[2] == s("96 | 96 | 96 | 96"));
    CHECK(row[3] == s("4"));
    CHECK(row[4] == s("0"));
    CHECK(row[5].isEmpty());
    CHECK(row[6] == s("2x4"));
    CHECK(row[7] == s("96, 120, 144"));
  } else {
    CHECK(false);
  }
  if (inch.size() == 4 && inch[3].rows.size() == 1 && inch[3].columns.size() == 15) {
    const ListTable& panels = inch[3];
    CHECK(panels.heading == s("Panels"));
    CHECK(panels.columns[2] == s("Width (in)"));
    CHECK(panels.columns[3] == s("Height (in)"));
    CHECK(panels.columns[4] == s("Thickness (in)"));
    CHECK(panels.columns[9] == s("Size Before Banding (in)"));
    CHECK(panels.columns[10] == s("Area (ft²)"));
    CHECK(panels.columns[11] == s("Volume (ft³)"));
    CHECK(panels.columns[12] == s("Board Feet"));
    CHECK(panels.columns[13] == s("Mass Each (lb)"));
    const QStringList& row = panels.rows[0];
    CHECK(row[2] == s("24"));
    CHECK(row[3] == s("30"));
    CHECK(row[4] == s("0.5"));
    CHECK(row[7] == kept("Dado 0.5~×~0.2~in, Tongue 24~×~0.2~×~0.2~in"));
    CHECK(row[8] == kept("Width 1; 0.02~in thick; 4.00~ft"));
    CHECK(row[9] == kept("24~×~29.98"));
    CHECK(row[10] == s("5.00"));
    CHECK(row[11] == s("0.208"));
    CHECK(row[12] == s("2.50"));
    CHECK(row[13] == s("10.000"));
  } else {
    CHECK(false);
  }

  // Fractional inches: the design's texts, the header naming inches.
  const QVector<ListTable> fractions =
      cutListTables(cutAnswer(), LengthFormat{s("in"), LengthDisplay::FractionalInches});
  if (fractions.size() == 4 && !fractions[0].rows.isEmpty() && !fractions[1].rows.isEmpty() &&
      !fractions[3].rows.isEmpty()) {
    CHECK(fractions[0].columns[2] == s("Length (in)"));
    CHECK(fractions[0].rows[0][2] == s("96\""));
    CHECK(fractions[0].rows[0][14] == size("1 1/2\" × 3 1/2\""));
    CHECK(fractions[1].rows[0][7] == s("96\", 120\", 144\""));
    CHECK(fractions[3].rows[0][4] == s("1/2\""));
    CHECK(fractions[3].rows[0][8] == kept("Width 1; 1/64\" thick; 4.00~ft"));
  } else {
    CHECK(false);
  }
  // Feet and inches.
  const QVector<ListTable> feet = cutListTables(cutAnswer(), LengthFormat{s("in"), LengthDisplay::FeetInches});
  if (!feet.isEmpty() && !feet[0].rows.isEmpty()) {
    CHECK(feet[0].columns[2] == s("Length (ft, in)"));
    CHECK(feet[0].rows[0][2] == s("8' 0\""));
  } else {
    CHECK(false);
  }
  // A cm design: lengths in cm, the metric quantities as before.
  const QVector<ListTable> cm = cutListTables(cutAnswer(), LengthFormat{s("cm"), LengthDisplay::Decimal});
  if (!cm.isEmpty() && !cm[0].rows.isEmpty()) {
    CHECK(cm[0].columns[2] == s("Length (cm)"));
    CHECK(cm[0].rows[0][2] == s("243.84"));
    CHECK(cm[0].rows[0][14] == size("3.81 × 8.89"));
    CHECK(cm[0].columns[15] == s("Running Meters (m)"));
    CHECK(cm[0].columns[9] == s("Mass Each (kg)"));
  } else {
    CHECK(false);
  }

  // A design in mm: as before (mitcad#4287's acceptance).
  for (const LengthFormat& units : {LengthFormat(), LengthFormat{s("mm"), LengthDisplay::Decimal}}) {
    const QVector<ListTable> mm = cutListTables(cutAnswer(), units);
    if (mm.size() == 4 && mm[0].rows.size() == 2 && mm[1].rows.size() == 1 && mm[3].rows.size() == 1) {
      CHECK(mm[0].columns[2] == s("Length (mm)"));
      CHECK(mm[0].columns[9] == s("Mass Each (kg)"));
      CHECK(mm[0].columns[14] == s("Actual (mm)"));
      CHECK(mm[0].columns[15] == s("Running Meters (m)"));
      CHECK(mm[0].columns[16] == s("Volume (m³)"));
      CHECK(mm[0].rows[0][2] == s("2438.4"));
      CHECK(mm[0].rows[0][3] == s("45° about +X"));
      CHECK(mm[0].rows[0][5] == kept("Half-lap 148.0~×~24.0~×~148.0~mm"));
      CHECK(mm[0].rows[0][9] == s("4.536"));
      CHECK(mm[0].rows[0][14] == size("38.1 × 88.9"));
      CHECK(mm[0].rows[0][15] == s("9.754"));
      CHECK(mm[0].rows[0][16] == s("0.0330"));
      CHECK(mm[1].columns[1] == s("Maximum Stock Length (mm)"));
      CHECK(mm[1].columns[7] == s("Stock Lengths Used (mm)"));
      CHECK(mm[1].columns[2] == s("Pieces (mm, in cutting order; | between stock pieces)"));
      CHECK(mm[1].rows[0][1] == s("2438.4"));
      CHECK(mm[1].rows[0][4] == s("0.0"));
      CHECK(mm[1].rows[0][7] == s("2438.4, 3048.0, 3657.6"));
      CHECK(mm[3].columns[2] == s("Width (mm)"));
      CHECK(mm[3].columns[10] == s("Area (m²)"));
      CHECK(mm[3].columns[11] == s("Volume (m³)"));
      CHECK(mm[3].rows[0][2] == s("609.6"));
      CHECK(mm[3].rows[0][7] == kept("Dado 12.7~×~5.1~mm, Tongue 609.6~×~5.1~×~5.1~mm"));
      CHECK(mm[3].rows[0][8] == kept("Width 1; 0.5~mm thick; 1.22~m"));
      CHECK(mm[3].rows[0][9] == kept("609.6~×~761.5"));
      CHECK(mm[3].rows[0][10] == s("0.465"));
      CHECK(mm[3].rows[0][11] == s("0.0059"));
    } else {
      CHECK(false);
    }
  }
}

// A metric 48 x 98 member sold by its size (mitcad#7793), alone and beside
// a 2x4, whose name stays as it is.
void metricTimberTests() {
  using mitcad::LengthDisplay;
  using mitcad::LengthFormat;
  const auto shows = [](bool lumber, const char* unit, const QString& nominal, const QString& actual) {
    QJsonObject answer = cutAnswer();
    QJsonArray rows = answer.value(s("rows")).toArray();
    const QJsonObject stud = rows.at(0).toObject();
    QJsonObject member = stud;
    const QJsonObject section{{s("width"), 98.0}, {s("height"), 48.0}};
    member.insert(s("nominal"), section);
    member.insert(s("section"), section);
    rows = lumber ? QJsonArray{member, stud} : QJsonArray{member};
    answer.insert(s("rows"), rows);
    const QVector<ListTable> tables =
        mitcad::build::cutListTables(answer, LengthFormat{s(unit), LengthDisplay::Decimal});
    if (tables.isEmpty() || tables[0].rows.size() < rows.size() || tables[0].columns.size() != 17) {
      return false;
    }
    const QStringList& row = tables[0].rows[0];
    // Copy as CSV and as Text write the cells as they are shown.
    const QString csv = mitcad::build::csvOf({tables[0]});
    const QString text = mitcad::build::textTableOf({tables[0]});
    return row[13] == nominal && row[14] == actual && csv.contains(nominal) && csv.contains(actual) &&
           text.contains(nominal) && text.contains(actual) && (!lumber || tables[0].rows[1][13] == s("2x4"));
  };
  CHECK(shows(false, "mm", size("48 × 98"), size("48 × 98")));
  CHECK(shows(true, "mm", size("48 × 98 mm"), size("48 × 98")));
  CHECK(shows(false, "in", size("48 × 98"), size("1.89 × 3.858")));
  CHECK(shows(true, "in", size("48 × 98 mm"), size("1.89 × 3.858")));
}

// The reported cut list (mitcad#7302): a 48 x 98 member 1200 long at a
// kerf of 6 mm from the standard lengths (2700 to 5400) and from 5400 alone,
// beside a profile cut from 6000: the answer as build_cut_list gives it.
QJsonObject offcutAnswer(bool timber) {
  const auto entry = [](const char* name, double longest, double piece, double offcut) {
    return QJsonObject{{s("designation"), s(name)},  {s("stock_length"), longest}, {s("pieces"), QJsonArray{piece}},
                       {s("bars"), QJsonArray{1}},   {s("needed"), 1},             {s("offcut"), offcut},
                       {s("too_long"), QJsonArray()}};
  };
  QJsonObject standard = entry("Timber 48x98", 5400.0, 1200.0, 1494.0);
  standard.insert(s("stock_lengths"), QJsonArray{2700.0});
  QJsonObject longest = entry("Timber 48x98 long", 5400.0, 1200.0, 4194.0);
  longest.insert(s("stock_lengths"), QJsonArray{5400.0});
  const QJsonObject profile = entry("Profile 30", 6000.0, 1000.0, 4994.0);
  QJsonObject answer{{s("rows"), QJsonArray()}, {s("other"), QJsonArray()}};
  if (timber) {
    answer.insert(s("timber"), true);
    answer.insert(s("stock"), QJsonArray{standard, longest, profile});
  } else {
    answer.insert(s("stock"), QJsonArray{profile});
  }
  return answer;
}

// The longest stock length and the lengths used told apart in a list with
// timber (mitcad#7302), a profile's row among them, in the table, the CSV
// and the text; a list of profiles alone as before.
void stockLengthTests() {
  using mitcad::LengthDisplay;
  using mitcad::LengthFormat;
  using mitcad::build::cutListTables;
  const QVector<ListTable> mm = cutListTables(offcutAnswer(true), LengthFormat());
  if (mm.size() >= 2 && mm[1].rows.size() == 3) {
    const ListTable& stock = mm[1];
    CHECK(stock.columns == (QStringList{s("Component"), s("Maximum Stock Length (mm)"),
                                        s("Pieces (mm, in cutting order; | between stock pieces)"), s("Stock Pieces"),
                                        s("Offcut (mm)"), s("Too Long for the Stock (mm)"), s("Size"),
                                        s("Stock Lengths Used (mm)")}));
    CHECK(stock.rows[0] == (QStringList{s("Timber 48x98"), s("5400.0"), s("1200.0"), s("1"), s("1494.0"), QString(),
                                        QString(), s("2700.0")}));
    CHECK(stock.rows[1] == (QStringList{s("Timber 48x98 long"), s("5400.0"), s("1200.0"), s("1"), s("4194.0"),
                                        QString(), QString(), s("5400.0")}));
    // The profile among them: its one stock length, no lengths used.
    CHECK(stock.rows[2] == (QStringList{s("Profile 30"), s("6000.0"), s("1000.0"), s("1"), s("4994.0"), QString(),
                                        QString(), QString()}));
    CHECK(mitcad::build::csvOf({stock}) ==
          s("Component,Maximum Stock Length (mm),\"Pieces (mm, in cutting order; | between stock pieces)\",Stock "
            "Pieces,Offcut (mm),Too Long for the Stock (mm),Size,Stock Lengths Used (mm)\r\n"
            "Timber 48x98,5400.0,1200.0,1,1494.0,,,2700.0\r\n"
            "Timber 48x98 long,5400.0,1200.0,1,4194.0,,,5400.0\r\n"
            "Profile 30,6000.0,1000.0,1,4994.0,,,\r\n"));
    const QString text = mitcad::build::textTableOf({stock});
    CHECK(text.startsWith(s("Component          Maximum Stock Length (mm)  Pieces (mm, ")));
    CHECK(text.contains(s("  Stock Lengths Used (mm)\r\n")));
    CHECK(text.contains(s("1494.0")) && text.contains(s("4194.0")));
  } else {
    CHECK(false);
  }
  // Every other unit names both columns the same way.
  const QVector<ListTable> feet = cutListTables(offcutAnswer(true), LengthFormat{s("in"), LengthDisplay::FeetInches});
  if (feet.size() >= 2 && feet[1].columns.size() == 8) {
    CHECK(feet[1].columns[1] == s("Maximum Stock Length (ft, in)"));
    CHECK(feet[1].columns[7] == s("Stock Lengths Used (ft, in)"));
  } else {
    CHECK(false);
  }
  // Profiles alone: the headings as before.
  for (const char* unit : {"mm", "in"}) {
    const QVector<ListTable> profiles =
        cutListTables(offcutAnswer(false), LengthFormat{s(unit), LengthDisplay::Decimal});
    if (profiles.size() >= 2 && profiles[1].columns.size() == 6) {
      CHECK(profiles[1].columns[1] == s("Stock Length (%1)").arg(s(unit)));
      CHECK(!profiles[1].columns.join(QLatin1Char(' ')).contains(s("Used")));
    } else {
      CHECK(false);
    }
  }
}

// mitcad#7783: a profile with an access hole across it (the supplier's
// code D4,5), a thread in the core at its other end (M5), a counterbored
// hole no code covers and one made with Hole, as build_cut_list gives them.
QJsonObject holesAnswer() {
  const auto hole = [](const QJsonValue& at, double diameter, const QJsonValue& depth, const QJsonValue& thread,
                       const char* end, double fromEnd, const char* side, const char* style, const QJsonValue& mouth,
                       bool own) {
    return QJsonObject{{s("at"), at},
                       {s("diameter"), diameter},
                       {s("depth"), depth},
                       {s("thread"), thread},
                       {s("place"), QJsonObject{{s("end"), s(end)},
                                                {s("from_end"), fromEnd},
                                                {s("side"), s(side)},
                                                {s("style"), s(style)},
                                                {s("mouth"), mouth},
                                                {s("through"), depth.isNull()}}},
                       {s("own"), own}};
  };
  const QJsonValue none;
  const QJsonArray machining{
      hole(s("slot_x+_1"), 4.5, none, none, "a", 10.0, "x+", "simple", none, false),
      hole(s("end_b"), 4.2, 15.0, s("M5"), "b", 0.0, "end", "simple", none, false),
      hole(s("slot_y-_1"), 5.5, none, none, "a", 60.0, "y-", "counterbore", QJsonArray{10.0, 5.5}, false),
      hole(s(""), 3.2, 5.0, none, "b", 190.0, "y+", "simple", none, true)};
  const QJsonObject square{{s("angle"), 0.0}};
  const QJsonObject row{
      {s("quantity"), 1},
      {s("designation"), s("Profile 20x20")},
      {s("length"), 500.0},
      {s("ends"), QJsonObject{{s("a"), square}, {s("b"), square}}},
      {s("machining"), machining},
      {s("codes"), QJsonObject{{s("a"), QJsonObject{{s("code"), s("D4,5")}, {s("own"), QJsonArray{2}}}},
                               {s("b"), QJsonObject{{s("code"), s("M5")}, {s("own"), QJsonArray{3}}}}}},
      {s("features"), 0},
      {s("mass"), 0.2}};
  return {{s("rows"), QJsonArray{row}}, {s("stock"), QJsonArray()}, {s("other"), QJsonArray()}};
}

void holeTextTests() {
  using mitcad::LengthDisplay;
  using mitcad::LengthFormat;
  // Machining and the two code columns; `~` is the nonbreaking space that
  // keeps a size on one line.
  const auto shows = [](const LengthFormat& units, const char* machining, const char* codeA, const char* codeB) {
    const auto wanted = [](const char* text) { return s(text).replace(QLatin1Char('~'), QChar(0x00A0)); };
    const QVector<ListTable> tables = mitcad::build::cutListTables(holesAnswer(), units);
    if (tables.isEmpty() || tables[0].rows.size() != 1 || tables[0].columns.size() != 12) {
      return false;
    }
    const QStringList& row = tables[0].rows[0];
    for (const auto& [shown, expected] :
         {std::pair(row[5], wanted(machining)), std::pair(row[10], wanted(codeA)), std::pair(row[11], wanted(codeB))}) {
      if (shown != expected) {
        std::fprintf(stderr, "shown:  %s\nwanted: %s\n", qPrintable(shown), qPrintable(expected));
        return false;
      }
    }
    // Copy as CSV and as Text write the cell as it is shown.
    return mitcad::build::csvOf({tables[0]}).contains(row[5]) && mitcad::build::textTableOf({tables[0]}).contains(row[5]);
  };
  CHECK(shows(LengthFormat{s("mm"), LengthDisplay::Decimal},
              "Ø4.5~mm through from its +X side, 10.0~mm from End A; "
              "M5 Ø4.2~×~15.0~mm at End B; "
              "Ø5.5~mm through, counterbore Ø10.0~×~5.5~mm from its -Y side, 60.0~mm from End A; "
              "Ø3.2~×~5.0~mm from its +Y side, 190.0~mm from End B",
              "D4,5; own work: Ø5.5~mm through, counterbore Ø10.0~×~5.5~mm from its -Y side, 60.0~mm from End A",
              "M5; own work: Ø3.2~×~5.0~mm from its +Y side, 190.0~mm from End B"));
  CHECK(shows(LengthFormat{s("in"), LengthDisplay::Decimal},
              "Ø0.177~in through from its +X side, 0.394~in from End A; "
              "M5 Ø0.165~×~0.591~in at End B; "
              "Ø0.217~in through, counterbore Ø0.394~×~0.217~in from its -Y side, 2.362~in from End A; "
              "Ø0.126~×~0.197~in from its +Y side, 7.48~in from End B",
              "D4,5; own work: Ø0.217~in through, counterbore Ø0.394~×~0.217~in from its -Y side, 2.362~in from End A",
              "M5; own work: Ø0.126~×~0.197~in from its +Y side, 7.48~in from End B"));
  // The panels' holes (mitcad#7789), without a place: of build_parts, by
  // the end, and of build_preview, by the mount frame.
  const QJsonArray machining{
      QJsonObject{{s("end"), s("b")},
                  {s("hole"), QJsonObject{{s("diameter"), 6.8}, {s("depth"), 15.0}, {s("thread"), s("M8")}}}},
      QJsonObject{{s("at"), s("F2:mount(slot_x+_1)")}, {s("diameter"), 4.5}, {s("depth"), QJsonValue()}}};
  CHECK(mitcad::build::machiningText(machining, LengthFormat{s("mm"), LengthDisplay::Decimal}) ==
        kept("M8 Ø6.8~×~15.0~mm at End B; Ø4.5~mm through from its +X side"));
}

// A steel frame's Cut List (mitcad#7286): a coped end and one cut to a level
// plate by their angles, the plates with their holes; end caps alone keep
// their own table's name and columns.
void steelFrameTests() {
  using mitcad::build::cutListTables;
  const double degree = 3.14159265358979323846 / 180.0;
  const QJsonObject member{
      {s("quantity"), 1},
      {s("designation"), s("Brace")},
      {s("length"), 409.566},
      {s("coped"), QJsonObject{{s("a"), 45.0 * degree}, {s("b"), QJsonValue::Null}}},
      {s("level"), QJsonObject{{s("a"), QJsonValue::Null}, {s("b"), 5.5 * degree}}}};
  const QJsonObject cap{{s("quantity"), 2},   {s("designation"), s("Plate 40 x 40 x 5")},
                        {s("width"), 40.0},   {s("height"), 40.0},
                        {s("thickness"), 5.0}, {s("area"), 1600.0},
                        {s("holes"), QJsonValue::Null}, {s("frame"), false}};
  QJsonObject plate = cap;
  plate.insert(s("designation"), s("Plate 120 x 120 x 10"));
  plate.insert(s("holes"), s("4 x 13.5 mm"));
  plate.insert(s("frame"), true);
  QJsonObject answer{{s("rows"), QJsonArray{member}}, {s("plates"), QJsonArray{cap, plate}}};
  const QVector<ListTable> frame = cutListTables(answer);
  if (frame.size() == 4 && frame[0].rows.size() == 1 && frame[3].rows.size() == 2) {
    CHECK(frame[0].rows[0][3] == s("Coped, 45°"));
    CHECK(frame[0].rows[0][4] == s("Level plate, 5.5°"));
    CHECK(frame[3].heading == s("Plates"));
    CHECK(frame[3].columns.last() == s("Holes"));
    CHECK(frame[3].rows[0].last().isEmpty());
    CHECK(frame[3].rows[1].last() == s("4 x 13.5 mm"));
    CHECK(frame[3].rows[1].size() == frame[3].columns.size());
  } else {
    CHECK(false);
  }
  answer.insert(s("plates"), QJsonArray{cap});
  const QVector<ListTable> caps = cutListTables(answer);
  if (caps.size() == 4) {
    CHECK(caps[3].heading == s("End Cap Plates"));
    CHECK(caps[3].columns.size() == 8);
  } else {
    CHECK(false);
  }
}

void kerfTests() {
  using mitcad::build::kerfMillimetres;
  const auto sameLength = [](std::optional<double> value, double expected) {
    return value && std::abs(*value - expected) < 1e-9;
  };
  // A plain number in the design's unit; a number with a unit in its own.
  CHECK(sameLength(kerfMillimetres(s("0.125"), s("in")), 3.175));
  CHECK(sameLength(kerfMillimetres(s("3 mm"), s("in")), 3.0));
  CHECK(sameLength(kerfMillimetres(s("0.125 in"), s("in")), 3.175));
  CHECK(sameLength(kerfMillimetres(s("3"), s("mm")), 3.0));
  CHECK(sameLength(kerfMillimetres(s("0,125 in"), s("mm")), 3.175));
  CHECK(sameLength(kerfMillimetres(s("3.0 mm"), QString()), 3.0));
  // Anything else is no kerf.
  CHECK(!kerfMillimetres(s("abc"), s("in")));
  CHECK(!kerfMillimetres(s("3 parsecs"), s("in")));
  CHECK(!kerfMillimetres(QString(), s("in")));
}

} // namespace

int listTablesTests() {
  csvTests();
  textTests();
  inchDesignTests();
  metricTimberTests();
  stockLengthTests();
  holeTextTests();
  steelFrameTests();
  kerfTests();
  return failures;
}
MITCAD_UNIT_TEST(listTablesTests);
