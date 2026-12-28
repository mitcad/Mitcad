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
  // A number and its unit stay on one line (mitcad#6612), but not in a
  // solve's log line (stepsLog).
  CHECK(percentText(0.75) == QStringLiteral("75\u00a0%"));
  CHECK(percentText(0.825) == QStringLiteral("82.5\u00a0%"));
  CHECK(percentText(1.0) == QStringLiteral("100\u00a0%"));
  CHECK(stepLabel({{QStringLiteral("name"), QStringLiteral("Step 3")}, {QStringLiteral("factor"), 0.75}}) ==
        QStringLiteral("Step 3: 75\u00a0%"));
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
  CHECK(lines.value(0) == QStringLiteral("0\u00a0% to 50\u00a0%: 2 iteration(s), residuals 1, 0.0123, 3.4e-11"));
  CHECK(lines.value(1) == QStringLiteral("50\u00a0% to 100\u00a0%: did not converge, residuals 1, 3.2, ∞"));
  CHECK(mitcad::simulate::stepsLog(QStringLiteral("Bar"), nonlinear) ==
        QStringLiteral("Simulation steps of Bar: 1 kept to 50 %, stopped: the load was carried only to 50 % of "
                       "its full value"));

  // A running solve's increments (mitcad#7002) read as the results' history,
  // with why one did not converge.
  QJsonArray running = nonlinear.value(QStringLiteral("history")).toArray();
  QJsonObject tried = running.at(1).toObject();
  tried.insert(QStringLiteral("reason"), QStringLiteral("an element turned inside out"));
  tried.insert(QStringLiteral("halved"), true);
  QJsonObject carried = running.at(0).toObject();
  carried.insert(QStringLiteral("reason"), QJsonValue());
  carried.insert(QStringLiteral("halved"), false);
  running = QJsonArray{carried, tried};
  tried.insert(QStringLiteral("halved"), false);
  running.append(tried);
  const QStringList live = mitcad::simulate::convergenceLines({{QStringLiteral("history"), running}});
  CHECK(live.size() == 3);
  CHECK(live.value(0) == lines.value(0));
  CHECK(live.value(1) == lines.value(1) + QStringLiteral("; halved: an element turned inside out"));
  CHECK(live.value(2) == lines.value(1) + QStringLiteral("; stopped: an element turned inside out"));

  // Where a running solve is (mitcad#6789).
  using mitcad::simulate::loopSolvingText;
  const QString bar = QStringLiteral("Bar");
  const auto loadStep = [](double reached, int halvings) {
    return QJsonObject{{QStringLiteral("stage"), QStringLiteral("solve")},
                       {QStringLiteral("fraction"), reached},
                       {QStringLiteral("nonlinear"), QJsonObject{{QStringLiteral("step"), 2},
                                                                 {QStringLiteral("steps"), 100},
                                                                 {QStringLiteral("reached"), reached},
                                                                 {QStringLiteral("from"), reached},
                                                                 {QStringLiteral("to"), 0.02},
                                                                 {QStringLiteral("iteration"), 7},
                                                                 {QStringLiteral("max_iterations"), 50},
                                                                 {QStringLiteral("halvings"), halvings},
                                                                 {QStringLiteral("max_halvings"), 10},
                                                                 {QStringLiteral("increments"), 4}}}};
  };
  CHECK(loopSolvingText(bar, loadStep(0.015, 0)) ==
        QStringLiteral("Solving Bar: step 2 of 100, 1.5% of the load, iteration 7 of 50"));
  const QString halved = loopSolvingText(bar, loadStep(0.015, 3));
  CHECK(halved.startsWith(
      QStringLiteral("Solving Bar: step 2 of 100, 1.5% of the load, iteration 7 of 50, halved 3 time")));
  // The load carried moves past 0 with the smallest increment, and is all of
  // it only at the end.
  CHECK(loopSolvingText(bar, loadStep(0.0, 0)).contains(QStringLiteral(", 0% of the load, ")));
  CHECK(loopSolvingText(bar, loadStep(0.01 / 1024.0, 0)).contains(QStringLiteral(", 0.0009% of the load, ")));
  CHECK(loopSolvingText(bar, loadStep(0.29, 0)).contains(QStringLiteral(", 29% of the load, ")));
  CHECK(loopSolvingText(bar, loadStep(0.99999, 0)).contains(QStringLiteral(", 99.99% of the load, ")));
  CHECK(loopSolvingText(bar, loadStep(1.0, 0)).contains(QStringLiteral(", 100% of the load, ")));
  QJsonObject contact{{QStringLiteral("load_case"), QStringLiteral("Service")},
                      {QStringLiteral("step"), 2},
                      {QStringLiteral("steps"), 4},
                      {QStringLiteral("iteration"), 7}};
  CHECK(loopSolvingText(bar, QJsonObject{{QStringLiteral("contact"), contact}}) ==
        QStringLiteral("Solving Bar: Service, step 2 of 4, iteration 7"));
  contact.insert(QStringLiteral("load_case"), QJsonValue());
  CHECK(loopSolvingText(bar, QJsonObject{{QStringLiteral("contact"), contact}}) ==
        QStringLiteral("Solving Bar: Bolt preload, step 2 of 4, iteration 7"));
  const QJsonObject radiation{{QStringLiteral("iteration"), 3}, {QStringLiteral("max_iterations"), 50}};
  CHECK(loopSolvingText(bar, QJsonObject{{QStringLiteral("radiation"), radiation}}) ==
        QStringLiteral("Solving Bar: iteration 3 of 50"));
  // Another solve's line is its stage's, as before.
  CHECK(loopSolvingText(bar, QJsonObject{{QStringLiteral("stage"), QStringLiteral("factorisation")},
                                         {QStringLiteral("fraction"), 1.0}})
            .isEmpty());

  // An ended increment in the session log.
  using mitcad::simulate::incrementLog;
  QJsonObject ended{{QStringLiteral("from"), 0.005},   {QStringLiteral("to"), 0.0075},
                    {QStringLiteral("iterations"), 7}, {QStringLiteral("converged"), true},
                    {QStringLiteral("halved"), false}, {QStringLiteral("reason"), QJsonValue()}};
  CHECK(incrementLog(QStringLiteral("Bar"), 3, ended) ==
        QStringLiteral("Simulation increment 3 of Bar: 0.5 % to 0.75 %: converged in 7 iteration(s)"));
  ended.insert(QStringLiteral("converged"), false);
  ended.insert(QStringLiteral("reason"), QStringLiteral("an element turned inside out"));
  ended.insert(QStringLiteral("halved"), true);
  CHECK(incrementLog(QStringLiteral("Bar"), 4, ended) ==
        QStringLiteral("Simulation increment 4 of Bar: 0.5 % to 0.75 %: not converged after 7 iteration(s) (an element "
                       "turned inside out), halved"));
  ended.insert(QStringLiteral("halved"), false);
  CHECK(incrementLog(QStringLiteral("Bar"), 5, ended).endsWith(QStringLiteral("inside out), stopped")));

  const QJsonArray curve{QJsonObject{{QStringLiteral("factor"), 0.5}, {QStringLiteral("magnitude"), 0.25}},
                         QJsonObject{{QStringLiteral("factor"), 1.0}, {QStringLiteral("magnitude"), 0.508}}};
  const QStringList millimetres = mitcad::simulate::curveLines(curve, {QStringLiteral("mm"), 1.0});
  CHECK(millimetres.size() == 2);
  CHECK(millimetres.value(1) == QStringLiteral("100\u00a0%: 0.508\u00a0mm"));
  CHECK(mitcad::simulate::curveLines(curve, {QStringLiteral("in"), 25.4}).value(1) ==
        QStringLiteral("100\u00a0%: 0.02\u00a0in"));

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
