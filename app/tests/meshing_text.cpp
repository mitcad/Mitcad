// SPDX-License-Identifier: MIT
// How far a study's meshing is, in the status line's words (mitcad#6747,
// simulate/MeshingText.hpp), of the model's progress, with a large mesh's
// count (mitcad#6941).
#include "UnitTests.hpp"
#include "simulate/MeshingText.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QJsonValue>
#include <QLocale>
#include <QSet>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "meshing_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject meshing(int bodies, int done, const QString& body, const QString& step, int round) {
  return {{QStringLiteral("bodies"), bodies},
          {QStringLiteral("done"), done},
          {QStringLiteral("body"), body.isEmpty() ? QJsonValue() : QJsonValue(body)},
          {QStringLiteral("step"), step.isEmpty() ? QJsonValue() : QJsonValue(step)},
          {QStringLiteral("round"), round}};
}

// The mesher's steps by the model's names.
QStringList allSteps() {
  return {QStringLiteral("surface"), QStringLiteral("surface_sizing"), QStringLiteral("fill"),
          QStringLiteral("sizing"),  QStringLiteral("refine"),         QStringLiteral("improve"),
          QStringLiteral("fit"),     QStringLiteral("smooth")};
}

} // namespace

int meshingTextTests() {
  failures = 0;
  using mitcad::simulate::aboutCount;
  using mitcad::simulate::meshingText;
  using mitcad::simulate::solveMeshingText;
  const QString study = QStringLiteral("Nonlinear1");
  const QString body = QStringLiteral("Body1");
  const QString fill = QStringLiteral("fill");
  const double usual = 12000.0;

  // One body: what is done to it, never a percent that stays at 0.
  CHECK(meshingText(study, usual, QJsonObject()) == QStringLiteral("Meshing Nonlinear1…"));
  CHECK(meshingText(study, usual, meshing(1, 0, QString(), QString(), 0)) == QStringLiteral("Meshing Nonlinear1…"));
  CHECK(meshingText(study, usual, meshing(1, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1: Body1, filling the volume…"));
  CHECK(meshingText(study, usual, meshing(1, 0, body, QStringLiteral("refine"), 3)) ==
        QStringLiteral("Meshing Nonlinear1: Body1, refining the elements, round 3…"));
  CHECK(meshingText(study, usual, meshing(1, 0, body, QString(), 0)) == QStringLiteral("Meshing Nonlinear1: Body1…"));

  // Every step of the model has words of its own: the line changes with it,
  // and shows no percent.
  QSet<QString> lines{meshingText(study, usual, meshing(1, 0, body, QString(), 0))};
  for (const QString& step : allSteps()) {
    const QString line = meshingText(study, usual, meshing(1, 0, body, step, 0));
    CHECK(!line.contains(QLatin1Char('%')));
    lines.insert(line);
  }
  CHECK(lines.size() == allSteps().size() + 1);

  // Several bodies: the percent of those done, once one is.
  CHECK(meshingText(study, usual, meshing(5, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1: Body1, filling the volume…"));
  CHECK(meshingText(study, usual, meshing(5, 2, QStringLiteral("Lid"), fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1: 40%, Lid, filling the volume…"));

  // A large mesh says so from its first line on, its count rounded to two
  // digits and grouped. No catalogue is installed here: the counts show the
  // source's words. The mesh may get fewer, so the line says "about"
  // (mitcad#7085).
  const double estimated = 1234567.0;
  const QString about = aboutCount(estimated);
  CHECK(about == QLocale().toString(1200000));
  CHECK(meshingText(study, estimated, QJsonObject()) ==
        QStringLiteral("Meshing Nonlinear1, about %1 element(s)…").arg(about));
  CHECK(meshingText(study, estimated, meshing(0, 0, QString(), QString(), 0)) ==
        QStringLiteral("Meshing Nonlinear1, about %1 element(s)…").arg(about));
  CHECK(meshingText(study, estimated, meshing(1, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1, about %1 element(s): Body1, filling the volume…").arg(about));
  // More than Qt's plural forms can count, and than any mesh gets.
  CHECK(meshingText(study, 7.0e9, QJsonObject()) ==
        QStringLiteral("Meshing Nonlinear1, more than %1 element(s)…").arg(QLocale().toString(2000000000)));
  // A name with a placeholder's look stays as it is.
  CHECK(meshingText(study, estimated, meshing(1, 0, QStringLiteral("%n %1"), fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1, about ") + about + QStringLiteral(" element(s): %n %1, filling the volume…"));
  // Not one at the limit.
  CHECK(meshingText(study, 500000.0, QJsonObject()) == QStringLiteral("Meshing Nonlinear1…"));

  // A solve's own meshing.
  CHECK(solveMeshingText(study, QJsonObject()) == QStringLiteral("Solving Nonlinear1: meshing…"));
  CHECK(solveMeshingText(study, meshing(1, 0, body, QStringLiteral("smooth"), 2)) ==
        QStringLiteral("Solving Nonlinear1: meshing Body1, smoothing the elements, round 2…"));
  CHECK(solveMeshingText(study, meshing(4, 1, body, fill, 0)) ==
        QStringLiteral("Solving Nonlinear1: meshing 25%, Body1, filling the volume…"));
  return failures;
}

MITCAD_UNIT_TEST(meshingTextTests);
