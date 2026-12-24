// SPDX-License-Identifier: MIT
// Nonlinear results in the Simulate workspace (mitcad#3279,
// simulate/NonlinearSteps.hpp): the load steps' labels, the convergence
// history's and the load–displacement curve's lines, the solve's log line
// and the animation over the steps (one colour scale, each step held).
#include "UnitTests.hpp"
#include "simulate/NonlinearSteps.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "nonlinear_steps.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::simulate::ResultsMesh;
using mitcad::simulate::StepAnimation;

ResultsMesh step(double low, double high) {
  ResultsMesh mesh;
  mesh.points = {0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f};
  mesh.values = {0.0f, 0.5f, 1.0f};
  mesh.triangles = {0, 1, 2};
  mesh.study = QStringLiteral("Bar");
  mesh.min = low;
  mesh.max = high;
  return mesh;
}

} // namespace

int nonlinearStepsTests() {
  failures = 0;
  using mitcad::simulate::percentText;
  using mitcad::simulate::stepLabel;
  CHECK(percentText(0.75) == QStringLiteral("75 %"));
  CHECK(percentText(0.825) == QStringLiteral("82.5 %"));
  CHECK(percentText(1.0) == QStringLiteral("100 %"));
  CHECK(stepLabel({{QStringLiteral("name"), QStringLiteral("Step 3")}, {QStringLiteral("factor"), 0.75}}) ==
        QStringLiteral("Step 3: 75 %"));
  CHECK(stepLabel(QJsonObject()).isEmpty());

  const QJsonObject nonlinear{
      {QStringLiteral("steps"), QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Step 1")},
                                                       {QStringLiteral("factor"), 0.5}}}},
      {QStringLiteral("history"),
       QJsonArray{QJsonObject{{QStringLiteral("from"), 0.0},
                              {QStringLiteral("to"), 0.5},
                              {QStringLiteral("converged"), true},
                              {QStringLiteral("residuals"), QJsonArray{1.0, 0.0123, 3.4e-11}}},
                  QJsonObject{{QStringLiteral("from"), 0.5},
                              {QStringLiteral("to"), 1.0},
                              {QStringLiteral("converged"), false},
                              {QStringLiteral("residuals"), QJsonArray{1.0, 3.2, QJsonValue()}}}}},
      {QStringLiteral("stopped"), QStringLiteral("the load was carried only to 50 % of its full value")}};
  const QStringList lines = mitcad::simulate::convergenceLines(nonlinear);
  CHECK(lines.size() == 2);
  CHECK(lines.value(0) == QStringLiteral("0 % to 50 %: 2 iteration(s), residuals 1, 0.0123, 3.4e-11"));
  CHECK(lines.value(1) == QStringLiteral("50 % to 100 %: did not converge, residuals 1, 3.2, ∞"));
  CHECK(mitcad::simulate::stepsLog(QStringLiteral("Bar"), nonlinear) ==
        QStringLiteral("Simulation steps of Bar: 1 kept to 50 %, stopped: the load was carried only to 50 % of "
                       "its full value"));

  const QJsonArray curve{QJsonObject{{QStringLiteral("factor"), 0.5}, {QStringLiteral("magnitude"), 0.25}},
                         QJsonObject{{QStringLiteral("factor"), 1.0}, {QStringLiteral("magnitude"), 0.508}}};
  const QStringList millimetres = mitcad::simulate::curveLines(curve, {QStringLiteral("mm"), 1.0});
  CHECK(millimetres.size() == 2);
  CHECK(millimetres.value(1) == QStringLiteral("100 %: 0.508 mm"));
  CHECK(mitcad::simulate::curveLines(curve, {QStringLiteral("in"), 25.4}).value(1) ==
        QStringLiteral("100 %: 0.02 in"));

  // Two steps on one colour scale, each held, the last twice as long.
  const StepAnimation animation({step(0.0, 1.0), step(0.5, 3.0)});
  CHECK(!animation.empty());
  CHECK(animation.count() == 2);
  CHECK(animation.frame(0).min == 0.0 && animation.frame(0).max == 3.0);
  CHECK(animation.frame(StepAnimation::kHold).max == 3.0);
  CHECK(&animation.frame(0) == &animation.frame(StepAnimation::kHold - 1));
  CHECK(&animation.frame(StepAnimation::kHold) == &animation.frame(3 * StepAnimation::kHold - 1));
  CHECK(&animation.frame(0) == &animation.frame(3 * StepAnimation::kHold));
  CHECK(animation.log() == QStringLiteral("Simulation step animation: Bar, 2 steps"));
  CHECK(StepAnimation({step(0.0, 1.0)}).empty());
  CHECK(StepAnimation().log() == QStringLiteral("Simulation step animation: none"));
  return failures;
}

MITCAD_UNIT_TEST(nonlinearStepsTests);
