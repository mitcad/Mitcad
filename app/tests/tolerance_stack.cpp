// SPDX-License-Identifier: MIT
// The Tolerance Stack panel's result (mitcad#7237) for the model's answers:
// the user guide's shaft and housing with each method's gap, passed or not
// in words, what matters most and the dimensions; the arrow of every
// dimension and the gap; a chain that does not add up, dimensions without a
// tolerance and one whose pick is gone, never shown as passed; a coating
// counted twice and unequal deviations; the options it is for; an inch
// design; and the tables as CSV.
#include "UnitTests.hpp"
#include "commands/ToleranceStackResult.hpp"

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tolerance_stack.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using Values = std::vector<mitcad::Inspection::Value>;

QString s(const char* text) { return QString::fromUtf8(text); }

// The text with ordinary spaces.
QString plain(QString text) { return text.replace(QChar(0x00A0), QLatin1Char(' ')); }

// A row's value by its name; empty when there is none.
QString valueOf(const Values& values, const char* name) {
  for (const mitcad::Inspection::Value& value : values) {
    if (value.name == s(name)) {
      return plain(value.value);
    }
  }
  return QString();
}

QStringList namesOf(const Values& values) {
  QStringList names;
  for (const mitcad::Inspection::Value& value : values) {
    names << value.name;
  }
  return names;
}

QString warningAt(const mitcad::Inspection& result, int index) {
  return plain(result.notices.at(index).toObject().value(s("message")).toString());
}

QJsonObject json(const char* text) {
  const QJsonObject object = QJsonDocument::fromJson(QByteArray(text)).object();
  CHECK(!object.isEmpty());
  return object;
}

mitcad::Inspection shown(const QJsonObject& answer, const char* unit = "mm") {
  mitcad::LengthFormat format;
  format.unit = s(unit);
  return mitcad::toleranceStackInspection(answer, format);
}

// The user guide's example: 0.3 mm, -0.1 to 0.7 in the worst case and 0.1
// to 0.5 by statistics, for a gap of 0.05 to 0.6.
QJsonObject guide() {
  return json(R"({
    "calculated": true, "direction": [0, 0, 1], "direction_from": "picks", "nominal": 0.3,
    "gap": {"measured": 0.3, "difference": 0, "adds_up": true},
    "gap_arrow": [[0, 0, 52], [0, 0, 52.3]], "without_tolerance": [],
    "target": {"least": 0.05, "largest": 0.6},
    "rows": [
      {"row": 0, "name": "Housing", "sign": "opens", "times": 1, "nominal": 52.3, "upper": 0.15, "lower": -0.15,
       "tolerance_from": "row", "arrow": [[0, 0, 0], [0, 0, 52.3]]},
      {"row": 1, "name": "Bearing", "sign": "closes", "times": 1, "nominal": 15, "upper": 0.05, "lower": -0.05,
       "tolerance_from": "row", "arrow": [[0, 0, 15], [0, 0, 0]]},
      {"row": 2, "name": "Spacer", "sign": "closes", "times": 1, "nominal": 20, "upper": 0.1, "lower": -0.1,
       "tolerance_from": "general", "arrow": [[0, 0, 35], [0, 0, 15]]},
      {"row": 3, "name": "Bearing", "sign": "closes", "times": 1, "nominal": 15, "upper": 0.05, "lower": -0.05,
       "tolerance_from": "annotation", "arrow": [[0, 0, 50], [0, 0, 35]]},
      {"row": 4, "name": "", "sign": "closes", "times": 1, "nominal": 2, "upper": 0.05, "lower": -0.05,
       "tolerance_from": "row", "direction_unknown": true, "arrow": [[0, 0, 52], [0, 0, 50]]}],
    "worst_case": {"minimum": -0.1, "maximum": 0.7, "under": 0.15, "over": 0.1, "passed": false},
    "statistical": {"minimum": 0.1, "maximum": 0.5, "under": 0, "over": 0, "passed": true, "mean": 0.3,
                    "deviation": 0.0666667, "outside": 0.0000918, "cpk": 1},
    "simulated": {"minimum": 0.101, "maximum": 0.499, "under": 0, "over": 0, "passed": true, "outside": 0.0001,
                  "least_seen": 0.02, "largest_seen": 0.58, "tries": 100000, "seed": 1},
    "matters_most": [
      {"row": 0, "name": "Housing", "worst_case": 0.375, "variance": 0.5625},
      {"row": 2, "name": "Spacer", "worst_case": 0.25, "variance": 0.25},
      {"row": 1, "name": "Bearing", "worst_case": 0.125, "variance": 0.0625},
      {"row": 3, "name": "Bearing", "worst_case": 0.125, "variance": 0.0625},
      {"row": 4, "name": "", "worst_case": 0.125, "variance": 0.0625}]})");
}

void guideTests() {
  const mitcad::Inspection result = shown(guide());
  CHECK(result.error.isEmpty() && result.notices.isEmpty());
  CHECK(valueOf(result.values, "Nominal gap") == s("0.3 mm"));
  CHECK(valueOf(result.values, "Gap in the model") == s("0.3 mm"));
  CHECK(result.values.size() == 2); // no difference, no options
  CHECK(result.groups.size() == 5);
  if (result.groups.size() != 5) {
    return;
  }

  const Values& worst = result.groups[0].values;
  CHECK(result.groups[0].title == s("Worst case"));
  CHECK(valueOf(worst, "Gap") == s("-0.1 mm to 0.7 mm"));
  // Why not, in rows short enough for the panel's default width.
  CHECK(namesOf(worst) == QStringList({s("Gap"), s("Result"), s("Too small"), s("Too large")}));
  CHECK(valueOf(worst, "Result") == s("Does not pass"));
  CHECK(valueOf(worst, "Too small") == s("up to 0.15 mm"));
  CHECK(valueOf(worst, "Too large") == s("up to 0.1 mm"));
  CHECK(!namesOf(worst).contains(s("Outside target")));

  const Values& statistical = result.groups[1].values;
  CHECK(result.groups[1].title == s("Statistical (Cpk 1)"));
  CHECK(valueOf(statistical, "Gap") == s("0.1 mm to 0.5 mm"));
  CHECK(valueOf(statistical, "Result") == s("Passes"));
  CHECK(valueOf(statistical, "Outside target") == s("0.0092 %"));
  CHECK(namesOf(statistical) ==
        QStringList({s("Gap"), s("Result"), s("Outside target"), s("Assumes"), s("Also assumes")}));
  CHECK(valueOf(statistical, "Assumes") == s("Independent dimensions"));
  CHECK(valueOf(statistical, "Also assumes") == s("Centered processes"));

  const Values& simulated = result.groups[2].values;
  CHECK(result.groups[2].title == s("Simulated (100000 assemblies)"));
  CHECK(valueOf(simulated, "Result") == s("Passes"));
  CHECK(valueOf(simulated, "Assumes") == s("Independent dimensions"));
  CHECK(valueOf(simulated, "Also assumes") == s("Centered processes"));

  // The largest first; two of one name are told apart, one without a name
  // is called by its place in the chain.
  const Values& matters = result.groups[3].values;
  CHECK(result.groups[3].title == s("Matters most in the worst case"));
  CHECK(namesOf(matters) == QStringList({s("Housing"), s("Spacer"), s("Bearing"), s("Bearing (2)"), s("Dimension 5")}));
  CHECK(valueOf(matters, "Housing").startsWith(s("37.5 % (56.")));
  CHECK(valueOf(matters, "Spacer") == s("25.0 % (25.0 % of variance)"));

  const Values& listed = result.groups[4].values;
  CHECK(namesOf(listed) == QStringList({s("Housing"), s("Bearing"), s("Spacer"), s("Bearing (2)"), s("Dimension 5")}));
  CHECK(valueOf(listed, "Housing") == s("+52.3 mm ±0.15 mm"));
  CHECK(valueOf(listed, "Bearing") == s("−15 mm ±0.05 mm"));
  CHECK(valueOf(listed, "Spacer") == s("−20 mm ±0.1 mm (general)")); // marked as the general tolerance's
  CHECK(listed.size() == 5 && listed[0].tip == s("Opens the gap"));
  CHECK(listed.size() == 5 && listed[4].tip.contains(s("does not know which way")));

  CHECK(result.log.startsWith(s("nominal 0.3; model 0.3 adds up; worst case -0.1 to 0.7 fails, under 0.15, over 0.1; "
                                "statistical 0.1 to 0.5 passes; simulated 0.101 to 0.499 passes; outside 0.0092 %; "
                                "matters most Housing 37.5 %, Spacer 25.0 %, ")));
}

void arrowTests() {
  const mitcad::Inspection result = shown(guide());
  CHECK(result.measurementWire && !result.shape.IsNull());
  CHECK(result.log.endsWith(s("; arrows 5")));
  // Every dimension draws its own arrow stronger, and the gap's row the gap.
  if (result.groups.size() == 5) {
    for (const mitcad::Inspection::Value& value : result.groups[4].values) {
      CHECK(!value.emphasis.IsNull());
    }
  }
  CHECK(result.values.size() == 2 && result.values[0].emphasis.IsNull() && !result.values[1].emphasis.IsNull());
  const QJsonArray markers = result.report.value(s("markers")).toArray();
  CHECK(markers.size() == 6);
  CHECK(plain(markers.at(0).toObject().value(s("label")).toString()) == s("Gap 0.3 mm"));
  CHECK(markers.at(1).toObject().value(s("label")).toString() == s("Housing"));
  CHECK(std::abs(markers.at(1).toObject().value(s("at")).toArray().at(2).toDouble() - 26.15) < 1e-9);

  // Typed dimensions alone have no direction: numbers, no arrows.
  QJsonObject typed = guide();
  typed.insert(s("direction"), QJsonValue());
  typed.insert(s("gap"), QJsonValue());
  typed.insert(s("gap_arrow"), QJsonValue());
  const mitcad::Inspection flat = shown(typed);
  CHECK(flat.shape.IsNull() && flat.log.endsWith(s("; arrows 0")));
  CHECK(flat.values.size() == 1 && flat.groups.size() == 5);
}

// A chain 2 mm over the gap: not passed by any method, though each range is
// within the target.
void notAddingUpTests() {
  QJsonObject answer = guide();
  answer.insert(s("nominal"), 2.3);
  answer.insert(s("gap"), json(R"({"measured": 0.3, "difference": 2, "adds_up": false})"));
  for (const char* method : {"worst_case", "statistical", "simulated"}) {
    QJsonObject gap = answer.value(s(method)).toObject();
    gap.insert(s("passed"), false);
    gap.insert(s("under"), 0);
    gap.insert(s("over"), 0);
    answer.insert(s(method), gap);
  }
  const mitcad::Inspection result = shown(answer);
  CHECK(result.error.isEmpty());
  CHECK(valueOf(result.values, "Difference") == s("+2 mm"));
  CHECK(result.notices.size() == 1);
  CHECK(warningAt(result, 0) ==
        s("The dimensions add up to 2.3 mm, 2 mm more than the gap in the model (0.3 mm). A dimension is missing, "
          "counted twice or on the wrong side."));
  CHECK(result.groups.size() == 5);
  for (std::size_t i = 0; i < 3 && i < result.groups.size(); ++i) {
    CHECK(valueOf(result.groups[i].values, "Result") == s("Does not pass"));
    CHECK(valueOf(result.groups[i].values, "Reason") == s("Does not add up"));
  }
  CHECK(!result.text.contains(s("Passes")));
}

void notCalculatedTests() {
  // Without a tolerance: which ones, and what to do.
  QJsonObject answer = json(R"({
    "calculated": false, "error": "rows 1 and 2 have no tolerance", "nominal": 32.3, "without_tolerance": [0, 1],
    "direction": null, "direction_from": "none", "target": {"least": null, "largest": null},
    "rows": [
      {"row": 0, "name": "Housing", "sign": "opens", "times": 1, "nominal": 52.3, "tolerance_from": null},
      {"row": 1, "name": "", "sign": "closes", "times": 1, "nominal": 20, "tolerance_from": null}]})");
  const mitcad::Inspection without = shown(answer);
  CHECK(without.error.isEmpty() && without.notices.size() == 1);
  CHECK(warningAt(without, 0) == s("Not calculated: no tolerance on Housing, Dimension 2. Give each one, or choose a "
                                   "General Tolerance."));
  CHECK(without.groups.size() == 1); // the dimensions alone
  if (without.groups.size() == 1) {
    CHECK(valueOf(without.groups[0].values, "Housing") == s("+52.3 mm, no tolerance"));
  }
  CHECK(without.log.contains(s("not calculated")));

  // A pick that is gone: the row by its name.
  answer.insert(s("error"), s("row 1: gone"));
  answer.insert(s("nominal"), QJsonValue());
  answer.insert(s("rows"), QJsonArray{json(R"({"row": 0, "name": "Housing", "sign": "opens", "times": 1,
                                              "error": "what it was picked from is gone", "broken": true})")});
  const mitcad::Inspection gone = shown(answer);
  CHECK(gone.error.startsWith(s("Housing: ")));
  CHECK(gone.values.empty() && gone.groups.empty());
}

void dimensionTests() {
  QJsonObject answer = guide();
  answer.insert(s("rows"), QJsonArray{
      json(R"({"row": 0, "name": "Bore", "sign": "opens", "times": 1, "nominal": 10, "upper": 0.015, "lower": 0,
               "tolerance_from": "row"})"),
      json(R"({"row": 1, "name": "Coating", "sign": "closes", "times": 2, "nominal": 0.02, "upper": 0.005,
               "lower": -0.005, "tolerance_from": "row"})")});
  answer.insert(s("shown_for"),
                json(R"({"configuration": null, "options": [{"name": "Size", "value": "Long"}]})"));
  const mitcad::Inspection result = shown(answer);
  CHECK(valueOf(result.values, "Calculated for") == s("Size Long"));
  CHECK(result.groups.size() == 5);
  if (result.groups.size() == 5) {
    CHECK(valueOf(result.groups[4].values, "Bore") == s("+10 mm +0.015 mm / 0 mm"));
    CHECK(valueOf(result.groups[4].values, "Coating") == s("−0.02 mm × 2 ±0.005 mm"));
  }

  CHECK(mitcad::stackPercent(0.0) == s("0 %"));
  CHECK(mitcad::stackPercent(1e-8) == s("less than 0.0001 %"));
  CHECK(mitcad::stackPercent(0.0047) == s("0.47 %"));
  CHECK(mitcad::stackPercent(0.375) == s("37.5 %"));
  CHECK(mitcad::stackRowTitle(s("  "), 2) == s("Dimension 3"));
}

void inchTests() {
  const mitcad::Inspection result = shown(guide(), "in");
  CHECK(valueOf(result.values, "Nominal gap") == s("0.0118 in"));
  if (!result.groups.empty()) {
    CHECK(valueOf(result.groups[0].values, "Gap") == s("-0.0039 in to 0.0276 in"));
  }
  CHECK(result.log.startsWith(s("nominal 0.3; "))); // the log stays in mm
}

void tableTests() {
  const QStringList lines =
      plain(mitcad::build::csvOf(mitcad::toleranceStackTables(guide(), s("mm")))).split(s("\r\n"));
  CHECK(lines.value(0) == s("Dimensions"));
  CHECK(lines.value(1) == s("Dimension,Effect on Gap,Count,Nominal (mm),Upper Deviation (mm),Lower Deviation (mm),"
                            "Tolerance From,Worst Case (%),Variance (%)"));
  CHECK(lines.value(2) == s("Housing,Opens,1,52.3,0.15,-0.15,Its own,37.50,56.25"));
  CHECK(lines.value(4) == s("Spacer,Closes,1,20,0.1,-0.1,General tolerance,25.00,25.00"));
  CHECK(lines.contains(s("Method,Least Gap (mm),Largest Gap (mm),Outside Target (%),Result")));
  CHECK(lines.contains(
      s("Worst case,-0.1,0.7,,Does not pass: up to 0.15 mm too small and up to 0.1 mm too large")));
  CHECK(lines.contains(s("Statistical (Cpk 1),0.1,0.5,0.0092,Passes")));
  CHECK(lines.contains(s("Least gap allowed (mm),0.05")));
  CHECK(lines.contains(s("Assumes,\"Independent dimensions, centered processes\"")));

  const QStringList inches =
      mitcad::build::csvOf(mitcad::toleranceStackTables(guide(), s("in"))).split(s("\r\n"));
  CHECK(inches.value(2).startsWith(s("Housing,Opens,1,2.0591,0.0059,-0.0059,")));
}

} // namespace

int toleranceStackTests() {
  failures = 0;
  guideTests();
  arrowTests();
  notAddingUpTests();
  notCalculatedTests();
  dimensionTests();
  inchTests();
  tableTests();
  return failures;
}
MITCAD_UNIT_TEST(toleranceStackTests);
