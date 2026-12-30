// SPDX-License-Identifier: MIT
// The target Lightest in words (mitcad#6645, simulate/LightestResults.hpp):
// the Results panel's lines, the message band's text, the rounds, a running
// solve's progress and the log line, from answers as the model gives them.
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "simulate/InfillResults.hpp"
#include "simulate/LightestResults.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "lightest_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

// The expected text with its no-break spaces written as underscores.
QString kept(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

QJsonObject message(const char* id, const char* level, const char* text) {
  return {{QStringLiteral("id"), QString::fromLatin1(id)},
          {QStringLiteral("level"), QString::fromLatin1(level)},
          {QStringLiteral("text"), QString::fromLatin1(text)}};
}

QJsonObject roundOf(int number, double mass, double factor, bool holds, bool chosen) {
  return {{QStringLiteral("round"), number},   {QStringLiteral("mass"), mass},
          {QStringLiteral("safety_factor"), factor}, {QStringLiteral("holds"), holds},
          {QStringLiteral("chosen"), chosen},  {QStringLiteral("share"), 0.3}};
}

QJsonObject shape() {
  QJsonObject thin = message("buckling", "warning", "a thin member can buckle in Push");
  thin.insert(QStringLiteral("at"), QJsonArray{1.0, 2.0, 3.0});
  return {{QStringLiteral("holds"), true},
          {QStringLiteral("end"), QStringLiteral("found")},
          {QStringLiteral("mass"), 0.12346},
          {QStringLiteral("safety_factor"), 2.034},
          {QStringLiteral("kept_safety_factor"), 1.5},
          {QStringLiteral("displacement"), 0.2794},
          {QStringLiteral("wanted"),
           QJsonObject{{QStringLiteral("safety_factor"), 2.0}, {QStringLiteral("max_displacement"), 0.508}}},
          {QStringLiteral("rounds"), QJsonArray{roundOf(1, 0.11, 1.996, false, false), roundOf(2, 0.12346, 2.034, true, true)}},
          {QStringLiteral("buckling"), QJsonArray{QJsonObject{{QStringLiteral("load_case"), QStringLiteral("Push")},
                                                              {QStringLiteral("multiplier"), 1.2}},
                                                  QJsonObject{{QStringLiteral("load_case"), QStringLiteral("Pull")},
                                                              {QStringLiteral("no_multiplier_up_to"), 1000.0}}}},
          {QStringLiteral("messages"), QJsonArray{message("end", "success", "the shape holds"), thin}}};
}

QJsonObject print() {
  QJsonObject lightest{
      {QStringLiteral("holds"), true},
      {QStringLiteral("end"), QStringLiteral("found")},
      {QStringLiteral("mass"), 12.34},
      {QStringLiteral("safety_factor"), 2.01},
      {QStringLiteral("material_safety"), 2.31},
      {QStringLiteral("layer_safety"), 2.01},
      {QStringLiteral("displacement"), 0.5},
      {QStringLiteral("wanted"), QJsonObject{{QStringLiteral("safety_factor"), 2.0}}},
      {QStringLiteral("less_than_own"), 0.12},
      {QStringLiteral("less_than_uniform"), 0.05},
      {QStringLiteral("own"),
       QJsonObject{{QStringLiteral("min_material_safety"), 3.0}, {QStringLiteral("min_layer_safety"), 2.5}}},
      {QStringLiteral("messages"), QJsonArray{message("end", "success", "the print holds"),
                                              message("estimate", "information", "test the part.")}}};
  const auto tried = [](int loops, const char* outcome, bool chosen, double mass) {
    return QJsonObject{{QStringLiteral("wall_loops"), loops},       {QStringLiteral("outcome"), QString::fromLatin1(outcome)},
                       {QStringLiteral("chosen"), chosen},          {QStringLiteral("mass"), mass},
                       {QStringLiteral("mean_density"), 21.44},     {QStringLiteral("min_material_safety"), 2.31},
                       {QStringLiteral("min_layer_safety"), 2.01}};
  };
  return {{QStringLiteral("wall_loops"), 3},
          {QStringLiteral("zones"), QJsonArray{QJsonObject{{QStringLiteral("density"), 15.0}, {QStringLiteral("share"), 1.0}}}},
          {QStringLiteral("uniform"), QJsonObject{{QStringLiteral("density"), 25.0}}},
          {QStringLiteral("tried"), QJsonArray{tried(2, "too_weak", false, 14.0), tried(3, "solved", true, 12.34),
                                               tried(4, "not_lighter", false, 13.0)}},
          {QStringLiteral("lightest"), lightest}};
}

void shapeTests() {
  const QStringList lines = lightestLines(shape(), 0.302, unitsFor(QStringLiteral("mm")));
  CHECK(lines == QStringList({kept("Mass 0.1235_kg, 30.2_% of the design space"),
                              QStringLiteral("Lowest safety factor 2.03, at least 2 wanted"),
                              QStringLiteral("Lowest safety factor in the kept regions 1.50"),
                              kept("Largest displacement of the loaded faces 0.2794_mm, at most 0.5080_mm allowed"),
                              QStringLiteral("Buckling multiplier in Push: 1.20, at least 2 wanted"),
                              QStringLiteral("Buckling multiplier in Pull: over 1000")}));
  const QStringList inch = lightestLines(shape(), 0.302, unitsFor(QStringLiteral("in")));
  CHECK(inch.at(0) == kept("Mass 0.2722_lb, 30.2_% of the design space"));
  CHECK(inch.at(3) == kept("Largest displacement of the loaded faces 0.01100_in, at most 0.02000_in allowed"));
  // A factor just under the wanted one is not rounded up to it.
  CHECK(lightestRoundLines(shape(), unitsFor(QStringLiteral("mm"))) ==
        QStringList({kept("Round 1: 0.1100_kg, lowest safety factor 1.99, does not hold"),
                     kept("Round 2 (chosen): 0.1235_kg, lowest safety factor 2.03, holds")}));
  CHECK(lightestLog(QStringLiteral("S"), shape()) ==
        QStringLiteral("Simulation lightest of S: holds yes, end found, mass 0.1235, safety 2.034 of 2, displacement 0.2794 "
                       "of 0.508, buckling 1.2, rounds 2"));
  CHECK(lightestLog(QStringLiteral("S"), QJsonObject()).isEmpty());
}

// Each of a round's six lines is one lookup of one whole text (mitcad#7225).
void roundTextTests() {
  const Units units = unitsFor(QStringLiteral("mm"));
  const auto line = [&units](bool chosen, bool holds) {
    return lightestRoundLine(shape(), roundOf(2, 0.12346, holds ? 2.034 : 1.996, holds, chosen), units);
  };
  AskedTexts asked;
  CHECK(line(false, true) == kept("Round 2: 0.1235_kg, lowest safety factor 2.03, holds"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1: %2, lowest safety factor %3, holds")});
  CHECK(line(true, true) == kept("Round 2 (chosen): 0.1235_kg, lowest safety factor 2.03, holds"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1 (chosen): %2, lowest safety factor %3, holds")});
  CHECK(line(false, false) == kept("Round 2: 0.1235_kg, lowest safety factor 1.99, does not hold"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1: %2, lowest safety factor %3, does not hold")});
  CHECK(line(true, false) == kept("Round 2 (chosen): 0.1235_kg, lowest safety factor 1.99, does not hold"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1 (chosen): %2, lowest safety factor %3, does not hold")});

  QJsonObject unchecked{{QStringLiteral("round"), 2}, {QStringLiteral("error"), QStringLiteral("no mesh")}};
  CHECK(lightestRoundLine(shape(), unchecked, units) == QStringLiteral("Round 2: the shape could not be checked"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1: the shape could not be checked")});
  unchecked.insert(QStringLiteral("chosen"), true);
  CHECK(lightestRoundLine(shape(), unchecked, units) ==
        QStringLiteral("Round 2 (chosen): the shape could not be checked"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1 (chosen): the shape could not be checked")});

  // Without a mass, the share of the design space.
  QJsonObject share = roundOf(2, 0.0, 2.034, true, false);
  share.remove(QStringLiteral("mass"));
  CHECK(lightestRoundLine(shape(), share, units) == kept("Round 2: 30.0_%, lowest safety factor 2.03, holds"));
  CHECK(asked.take() == QStringList{QStringLiteral("Round %1: %2, lowest safety factor %3, holds")});
}

void messageTests() {
  // The words of the end stand apart from the thin member's, whose place is
  // painted.
  CHECK(lightestSentences(shape(), false, {}) == QStringList({QStringLiteral("The shape holds.")}));
  CHECK(bucklingSentences(shape(), {}) == QStringList({QStringLiteral("A thin member can buckle in Push.")}));
  CHECK(bucklingPlaces(shape()) ==
        QJsonArray{(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                                {QStringLiteral("at"), QJsonArray{1.0, 2.0, 3.0}}})});
  CHECK(lightestWarns(shape()));
  CHECK(!lightestSucceeded(shape()));
  CHECK(lightestSucceeded(print().value(QStringLiteral("lightest")).toObject()));
  // One that does not hold, or was stopped, is never a success.
  QJsonObject weak = shape();
  weak.insert(QStringLiteral("messages"), QJsonArray{message("end", "warning", "the shape does not hold")});
  CHECK(lightestWarns(weak) && !lightestSucceeded(weak));
  QJsonObject stopped = shape();
  stopped.insert(QStringLiteral("messages"), QJsonArray{message("end", "information", "stopped")});
  CHECK(!lightestWarns(stopped) && !lightestSucceeded(stopped));
  const Say say = [](const QString& text) { return QStringLiteral("<") + text + QStringLiteral(">"); };
  const QString said = lightestSummary(QStringLiteral("S"), shape(), 0.302, unitsFor(QStringLiteral("mm")), say);
  CHECK(said.startsWith(kept("S: <the shape holds>. Mass 0.1235_kg, 30.2_% of the design space; Lowest")));
  CHECK(said.endsWith(QStringLiteral("over 1000. <a thin member can buckle in Push>.")));
}

void printTests() {
  const QJsonObject lightest = print().value(QStringLiteral("lightest")).toObject();
  CHECK(lightestLines(lightest, 0.2144, unitsFor(QStringLiteral("mm"))) ==
        QStringList({kept("Mass 12.3_g, mean infill 21.4_%"),
                     QStringLiteral("Material safety factor 2.31, at least 2 wanted"),
                     QStringLiteral("Layer adhesion safety factor 2.01, at least 2 wanted"),
                     kept("Largest displacement of the loaded faces 0.5000_mm, not limited")}));
  CHECK(lessPlasticLines(print()) ==
        QStringList({kept("12.0_% less plastic than the study's own print settings, whose lowest safety factor is 2.50"),
                     kept("5.0_% less plastic than the lightest uniform infill that holds, 25.0_%")}));
  const QStringList tried = infillTriedLines(print());
  CHECK(tried.size() == 3);
  CHECK(tried.at(0).endsWith(
      kept(": does not hold even at the highest infill, 14.0_g, safety 2.31 material, 2.01 layers")));
  CHECK(tried.at(1).endsWith(kept("(chosen): holds, 12.3_g, infill 21.4_%, safety 2.31 material, 2.01 layers")));
  CHECK(tried.at(2).endsWith(kept(": not lighter, 13.0_g even at the lowest infill")));
  CHECK(infillNote(print()).startsWith(QStringLiteral("Lightest print: 3 wall loop")));
}

void progressTests() {
  const Units units = unitsFor(QStringLiteral("mm"));
  QJsonObject at{{QStringLiteral("round"), 2},
                 {QStringLiteral("rounds"), 5},
                 {QStringLiteral("step"), QStringLiteral("optimise")},
                 {QStringLiteral("mass"), 0.123},
                 {QStringLiteral("safety_factor"), 1.9}};
  const QString study = QStringLiteral("S");
  CHECK(lightestSolvingText(study, at, 45, units) ==
        kept("Solving S: round 2 of 5, iteration 45, 0.1230_kg so far, safety factor 1.90"));
  at.insert(QStringLiteral("step"), QStringLiteral("check"));
  CHECK(lightestSolvingText(study, at, 45, units) ==
        kept("Solving S: round 2 of 5, checking the shape as a body, 0.1230_kg so far, safety factor 1.90"));
  at.insert(QStringLiteral("step"), QStringLiteral("buckling"));
  CHECK(lightestSolvingText(study, at, 45, units) ==
        kept("Solving S: round 2 of 5, checking for buckling, 0.1230_kg so far, safety factor 1.90"));
  // Bodies of different densities have no mass, and at first there is no
  // factor either.
  at.insert(QStringLiteral("mass"), QJsonValue());
  CHECK(lightestSolvingText(study, at, 45, units) ==
        QStringLiteral("Solving S: round 2 of 5, checking for buckling, safety factor 1.90"));
  at.insert(QStringLiteral("step"), QStringLiteral("optimise"));
  at.insert(QStringLiteral("safety_factor"), QJsonValue());
  CHECK(lightestSolvingText(study, at, 45, units) == QStringLiteral("Solving S: round 2 of 5, iteration 45"));
  at.insert(QStringLiteral("round"), 0);
  CHECK(lightestSolvingText(study, at, 0, units) == QStringLiteral("Solving S: analyzing the whole design space"));

  QJsonObject search{{QStringLiteral("round"), 1},
                     {QStringLiteral("rounds"), 5},
                     {QStringLiteral("mass"), 23.41},
                     {QStringLiteral("safety_factor"), 1.9}};
  const auto infill = [&study, &search] {
    return infillSolvingText(study, QJsonObject{{QStringLiteral("wall_loops"), 3},
                                                {QStringLiteral("done"), 1},
                                                {QStringLiteral("counts"), 3},
                                                {QStringLiteral("iteration"), 12},
                                                {QStringLiteral("lightest"), search}});
  };
  CHECK(infill().startsWith(QStringLiteral("Solving S: infill with 3 wall loop")));
  CHECK(infill().endsWith(kept("(2 of 3), round 1 of 5, iteration 12, 23.4_g so far, safety factor 1.90")));
  search.insert(QStringLiteral("round"), 0);
  CHECK(infill().endsWith(kept("(2 of 3), prints of one infill density, 23.4_g so far, safety factor 1.90")));
  search.insert(QStringLiteral("safety_factor"), QJsonValue());
  CHECK(infill().endsWith(QStringLiteral("(2 of 3), prints of one infill density")));
}

} // namespace

int lightestResultsTests() {
  failures = 0;
  // These expectations use a decimal point regardless of the host locale.
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  shapeTests();
  roundTextTests();
  messageTests();
  printTests();
  progressTests();
  QLocale::setDefault(before);
  return failures;
}
MITCAD_UNIT_TEST(lightestResultsTests);
