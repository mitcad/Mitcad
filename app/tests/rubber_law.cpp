// SPDX-License-Identifier: MIT
// A material's rubber in the Materials window (mitcad#6862,
// print/RubberLaw.hpp): the values a law takes and what is still missing,
// what the model gets of them, its fit in words and drawn over the measured
// points; and the Results panel's stretch, force over the movement and first
// picture (simulate/NonlinearSteps.hpp).
#include "UnitTests.hpp"
#include "framework/NoteTable.hpp"
#include "print/RubberLaw.hpp"
#include "simulate/NonlinearSteps.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "rubber_law.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool nearlyEqual(double a, double b) { return std::abs(a - b) < 1e-9; }

QJsonObject step(const QString& name, double stretch) {
  return {{QStringLiteral("name"), name},
          {QStringLiteral("max_stretch"),
           QJsonObject{{QStringLiteral("value"), stretch}, {QStringLiteral("body"), QStringLiteral("Seal")}}}};
}

QJsonObject squeezed(const QString& support, double distance, double force) {
  return {{QStringLiteral("support"), support},
          {QStringLiteral("points"), QJsonArray{QJsonObject{{QStringLiteral("step"), QStringLiteral("Step 1")},
                                                            {QStringLiteral("distance"), distance / 2.0},
                                                            {QStringLiteral("force"), force / 4.0}},
                                                QJsonObject{{QStringLiteral("step"), QStringLiteral("Step 2")},
                                                            {QStringLiteral("distance"), distance},
                                                            {QStringLiteral("force"), force}}}}};
}

void drafts() {
  using mitcad::RubberDraft;
  RubberDraft draft = RubberDraft::of(QJsonObject());
  CHECK(!draft.isRubber() && draft.missing().isEmpty() && draft.rubber().isEmpty() && draft.fields().isEmpty());

  // The constants a law takes, all of them before the model gets any.
  draft.law = QStringLiteral("yeoh");
  CHECK(draft.missing() == QStringLiteral("Type the constants this law takes: C10, C20, C30."));
  draft.values = {{QStringLiteral("c10"), 0.5}, {QStringLiteral("c20"), -0.01}};
  CHECK(draft.missing() == QStringLiteral("Type the constants this law takes: C30."));
  draft.values.insert(QStringLiteral("c30"), 0.001);
  draft.values.insert(QStringLiteral("max_stretch"), 3.0);
  CHECK(draft.missing().isEmpty());
  const QJsonObject yeoh = draft.rubber();
  CHECK(yeoh.value(QStringLiteral("law")).toString() == QStringLiteral("yeoh"));
  CHECK(yeoh.size() == 5);
  CHECK(RubberDraft::of(yeoh).rubber() == yeoh);

  // Another law takes its own only; the others come back with the first.
  draft.law = QStringLiteral("neo_hookean");
  CHECK(draft.missing().isEmpty() && draft.rubber().size() == 3);
  CHECK(!draft.rubber().contains(QStringLiteral("c20")));
  draft.law = QStringLiteral("yeoh");
  CHECK(draft.rubber() == yeoh);

  // A hardness goes without the constants, a curve needs a point more for
  // each constant; the undeformed point counts for none.
  draft.law = QStringLiteral("neo_hookean");
  draft.source = QStringLiteral("shore_a");
  CHECK(draft.missing() == QStringLiteral("Type the Shore A hardness."));
  draft.values.insert(QStringLiteral("shore_a"), 70.0);
  CHECK(draft.missing().isEmpty() && draft.rubber().size() == 2);
  draft.law = QStringLiteral("mooney_rivlin");
  draft.source = QStringLiteral("curve");
  draft.curve = {QJsonArray{1.0, 0.0}, QJsonArray{1.5, 0.6}};
  CHECK(!draft.missing().isEmpty());
  draft.curve.append(QJsonArray{2.0, 1.0});
  CHECK(draft.missing().isEmpty());
  CHECK(draft.rubber().value(QStringLiteral("curve")).toArray().size() == 3);
  CHECK(!draft.rubber().contains(QStringLiteral("c10")) && !draft.rubber().contains(QStringLiteral("max_stretch")));
  CHECK(RubberDraft::of(draft.rubber()).source == QStringLiteral("curve"));
}

void fits() {
  // A curve's fit: the constants with their unit, the distances, the range.
  const QJsonObject fit{
      {QStringLiteral("law"), QStringLiteral("mooney_rivlin")},
      {QStringLiteral("source"), QStringLiteral("curve")},
      {QStringLiteral("estimate"), false},
      {QStringLiteral("constants"), QJsonObject{{QStringLiteral("c10"), 0.4}, {QStringLiteral("c01"), 0.1}}},
      {QStringLiteral("unit"), QStringLiteral("MPa")},
      {QStringLiteral("youngs_modulus"), 3.0},
      {QStringLiteral("deviation"), 0.032},
      {QStringLiteral("holds_to"), 2.5},
      {QStringLiteral("measured"), QJsonArray{QJsonArray{1.0, 0.0}, QJsonArray{2.5, 2.0}}},
      {QStringLiteral("fitted"), QJsonArray{QJsonArray{1.0, 0.0}, QJsonArray{1.7, 1.1}, QJsonArray{2.5, 1.9}}},
      {QStringLiteral("laws"),
       QJsonArray{QJsonObject{{QStringLiteral("law"), QStringLiteral("neo_hookean")}, {QStringLiteral("deviation"), 0.12}},
                  QJsonObject{{QStringLiteral("law"), QStringLiteral("yeoh")},
                              {QStringLiteral("problem"), QStringLiteral("too few points")}}}}};
  const QStringList lines = mitcad::rubberFitLines(fit);
  CHECK(lines.size() == 5);
  CHECK(lines.value(0) == QStringLiteral("C10 = 0.4\u00a0MPa, C01 = 0.1\u00a0MPa"));
  CHECK(lines.value(1) == QStringLiteral("At most 3.2\u00a0% from the measured points"));
  CHECK(lines.value(2) == QStringLiteral("Each law's distance: Neo-Hookean 12\u00a0%, Yeoh not usable"));
  CHECK(lines.value(3) == QStringLiteral("Holds to a stretch of 2.5"));
  CHECK(lines.value(4) == QStringLiteral("Young's modulus at a small stretch: 3\u00a0MPa"));
  CHECK(mitcad::rubberEstimateWarning(fit, QStringLiteral("Gent")).isEmpty());

  // Drawn: the points as rings, the law a line; the axes reach a point
  // above the line.
  const mitcad::NoteChart chart = mitcad::rubberFitChart(fit);
  CHECK(chart.xTitle == QStringLiteral("Stretch") && chart.yTitle == QStringLiteral("Nominal stress (MPa)"));
  CHECK(chart.series.size() == 2);
  CHECK(chart.series[0].points.empty() && chart.series[0].marks.size() == 2 && chart.series[1].points.size() == 3);
  CHECK(mitcad::chartAxes(chart, 6).y.back() >= 2.0);
  CHECK(mitcad::chartLog(chart) == QStringLiteral("Stretch / Nominal stress (MPa): curves Measured, Mooney–Rivlin; "
                                                  "5 points, x 1 to 2.5, y 0 to 2"));

  // A hardness: marked as an estimate with its source, no range, no chart.
  const QJsonObject estimate{
      {QStringLiteral("law"), QStringLiteral("neo_hookean")},
      {QStringLiteral("source"), QStringLiteral("shore_a")},
      {QStringLiteral("estimate"), true},
      {QStringLiteral("constants"), QJsonObject{{QStringLiteral("c10"), 0.92}}},
      {QStringLiteral("unit"), QStringLiteral("MPa")},
      {QStringLiteral("youngs_modulus"), 5.52},
      {QStringLiteral("deviation"), QJsonValue()},
      {QStringLiteral("holds_to"), QJsonValue()}};
  CHECK(mitcad::rubberEstimateWarning(estimate, QStringLiteral("Gent")).contains(QStringLiteral("(Gent)")));
  CHECK(mitcad::rubberFitLines(estimate).size() == 3);
  CHECK(mitcad::rubberFitLines(estimate).value(1).startsWith(QStringLiteral("Not known to which stretch")));
  CHECK(mitcad::rubberFitChart(estimate).isEmpty());
}

void results() {
  using namespace mitcad::simulate;
  const QuantityUnit mm{QStringLiteral("mm"), 1.0};
  const QuantityUnit newton{QStringLiteral("N"), 1.0};
  const QuantityUnit inch{QStringLiteral("in"), 25.4};
  const QuantityUnit pound{QStringLiteral("lbf"), 4.4482216152605};

  QJsonObject nonlinear{
      {QStringLiteral("steps"), QJsonArray{step(QStringLiteral("Step 1"), 1.2), step(QStringLiteral("Step 2"), 1.4236)}},
      {QStringLiteral("squeeze"), QJsonArray{squeezed(QStringLiteral("Lid"), 2.54, 8.896443230521)}}};
  CHECK(stretchLine(nonlinear, QStringLiteral("Step 2")) ==
        QStringLiteral("Largest stretch 1.424 in Seal (1 is the undeformed length)"));
  CHECK(stretchLine(nonlinear, QStringLiteral("Step 9")).isEmpty());

  // One support: a marked curve from the start; in inches and pounds too.
  // Its numbers with the unit in the heading, on their decimal axes
  // (mitcad#6998).
  const mitcad::NoteTable metric = squeezeTable(nonlinear, mm, newton);
  CHECK(metric.decimalAxis);
  CHECK(mitcad::tableLog(metric) ==
        QStringLiteral("Movement (mm) | Force (N); Step 1: 1.27 | 2.224; Step 2: 2.54 | 8.896"));
  CHECK(mitcad::tableLog(squeezeTable(nonlinear, inch, pound)) ==
        QStringLiteral("Movement (in) | Force (lbf); Step 1: 0.05 | 0.5; Step 2: 0.1 | 2"));
  CHECK(squeezeSupport(nonlinear) == QStringLiteral("Lid"));
  const mitcad::NoteChart chart = squeezeChart(nonlinear, inch, pound);
  CHECK(chart.xTitle == QStringLiteral("Movement (in)") && chart.yTitle == QStringLiteral("Force (lbf)"));
  CHECK(chart.series.empty() && chart.points.size() == 3 && chart.points[0] == QPointF(0.0, 0.0));
  CHECK(nearlyEqual(chart.points[2].x(), 0.1) && nearlyEqual(chart.points[2].y(), 2.0));

  // Two supports: named curves. None: no chart.
  nonlinear.insert(QStringLiteral("squeeze"), QJsonArray{squeezed(QStringLiteral("Lid"), 1.0, 2.0),
                                                         squeezed(QStringLiteral("Plug"), 3.0, 4.0)});
  const mitcad::NoteChart both = squeezeChart(nonlinear, mm, newton);
  CHECK(both.points.empty() && both.series.size() == 2 && both.series[1].name == QStringLiteral("Plug"));
  // Their table's lines are named with their support's.
  CHECK(mitcad::tableLog(squeezeTable(nonlinear, mm, newton)) ==
        QStringLiteral("Movement (mm) | Force (N); Lid: Step 1: 0.5 | 0.5; Lid: Step 2: 1 | 2; "
                       "Plug: Step 1: 1.5 | 1; Plug: Step 2: 3 | 4"));
  CHECK(squeezeSupport(nonlinear).isEmpty() && squeezeSupport(QJsonObject()).isEmpty());
  CHECK(squeezeChart(QJsonObject(), mm, newton).isEmpty() && squeezeTable(QJsonObject(), mm, newton).isEmpty());
  // A small and a large number are written out, never as a power of ten.
  nonlinear.insert(QStringLiteral("squeeze"), QJsonArray{squeezed(QStringLiteral("Lid"), 0.0157484, 49382.4)});
  CHECK(mitcad::tableLog(squeezeTable(nonlinear, mm, newton)) ==
        QStringLiteral("Movement (mm) | Force (N); Step 1: 0.007874 | 12346; Step 2: 0.01575 | 49382"));

  // The first picture: the contact pressure with contacts, else the
  // stretch; other results keep their own.
  const auto answer = [&nonlinear](const QJsonObject& last) {
    return QJsonObject{{QStringLiteral("nonlinear"), nonlinear}, {QStringLiteral("cases"), QJsonArray{last}}};
  };
  CHECK(firstRubberQuantity(answer({{QStringLiteral("contacts"), QJsonArray{QJsonObject()}}})) ==
        QStringLiteral("contact_pressure"));
  CHECK(firstRubberQuantity(answer(QJsonObject())) == QStringLiteral("stretch"));
  nonlinear.insert(QStringLiteral("steps"), QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Step 1")}}});
  CHECK(firstRubberQuantity(answer({{QStringLiteral("contacts"), QJsonArray{QJsonObject()}}})).isEmpty());
  CHECK(firstRubberQuantity(QJsonObject()).isEmpty());
}

} // namespace

int rubberLawTests() {
  failures = 0;
  drafts();
  fits();
  const QLocale previousLocale;
  QLocale::setDefault(QLocale::c());
  results();
  QLocale::setDefault(previousLocale);
  return failures;
}

MITCAD_UNIT_TEST(rubberLawTests);
