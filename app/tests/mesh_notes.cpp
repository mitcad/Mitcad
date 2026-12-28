// SPDX-License-Identifier: MIT
// The mesh's and the refinement's notes in the Results panel
// (mitcad#sim-mend-mesh, simulate/MeshNotes.hpp): which lines and warnings an
// answer of simulation_results gives.
#include "UnitTests.hpp"
#include "simulate/MeshNotes.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mesh_notes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject history(bool converged, double change, double refined) {
  const QJsonObject first{{QStringLiteral("elements"), 1},
                          {QStringLiteral("value"), 100.0},
                          {QStringLiteral("change"), QJsonValue::Null}};
  const QJsonObject last{{QStringLiteral("elements"), 1250},
                         {QStringLiteral("value"), 101.0},
                         {QStringLiteral("change"), change},
                         {QStringLiteral("refined"), refined}};
  return {{QStringLiteral("tolerance"), 0.02},
          {QStringLiteral("converged"), converged},
          {QStringLiteral("rising"), false},
          {QStringLiteral("load_case"), QJsonValue::Null},
          {QStringLiteral("left"), QJsonValue::Null},
          {QStringLiteral("stopped"), QJsonValue::Null},
          {QStringLiteral("steps"), QJsonArray{first, last}}};
}

} // namespace

int meshNotesTests() {
  failures = 0;
  using mitcad::simulate::convergenceDetails;
  using mitcad::simulate::convergenceWarning;
  using mitcad::simulate::fallbackNote;
  using mitcad::simulate::meshWarnings;
  using mitcad::simulate::timeStepWarnings;

  // One load case, settled: nothing to add.
  QJsonObject settled = history(true, 0.01, 0.7);
  CHECK(convergenceDetails(settled).isEmpty());
  CHECK(convergenceWarning(settled).isEmpty());
  // The case the values are of and what is left.
  settled.insert(QStringLiteral("load_case"), QStringLiteral("Side"));
  settled.insert(QStringLiteral("left"), 0.0096);
  CHECK(convergenceDetails(settled) ==
        QStringList({QStringLiteral("Every load case watched; Side changed the most"),
                     QStringLiteral("Still finer meshes would change it by about 0.96\u00a0%")}));
  // The whole note: a value and its unit, and a percentage, stay on one
  // line (mitcad#6612). No catalogue is installed here: the counts show the
  // source's words.
  const mitcad::simulate::Units metric = mitcad::simulate::unitsFor(QStringLiteral("mm"));
  CHECK(mitcad::simulate::convergenceNote(settled, metric) ==
        QStringLiteral("Mesh convergence: settled within 2\u00a0% after 2 mesh(es)\n"
                       "1 element(s): 100\u00a0MPa\n"
                       "1250 element(s): 101\u00a0MPa, changed 1.0\u00a0%\n"
                       "Every load case watched; Side changed the most\n"
                       "Still finer meshes would change it by about 0.96\u00a0%"));
  CHECK(mitcad::simulate::convergenceNote(history(false, 0.05, 0.7), metric)
            .startsWith(QStringLiteral("Mesh convergence: not settled within 2\u00a0% in 2 mesh(es)\n")));
  // Next to nothing left, or a peak without an end: no number.
  settled.insert(QStringLiteral("left"), 0.0001);
  CHECK(convergenceDetails(settled).size() == 1);
  settled.insert(QStringLiteral("left"), 0.2);
  settled.insert(QStringLiteral("rising"), true);
  CHECK(convergenceDetails(settled).size() == 1);

  // Not settled: a change over the tolerance is said by the history itself,
  // a mesh that stayed as it was by a warning.
  CHECK(convergenceWarning(history(false, 0.05, 0.7)).isEmpty());
  CHECK(convergenceWarning(history(false, 0.05, 1.0)).isEmpty());
  CHECK(convergenceWarning(history(false, 0.0, 1.0)).contains(QStringLiteral("local size")));
  // The refinement stopped: its reason, whatever the change.
  QJsonObject stopped = history(false, 0.0, 1.0);
  stopped.insert(QStringLiteral("stopped"), QStringLiteral("not enough memory"));
  CHECK(convergenceWarning(stopped).endsWith(QStringLiteral("not enough memory")));
  CHECK(convergenceWarning(QJsonObject()).isEmpty());

  // The CPU in the place of a GPU that was too small (mitcad#7295); a
  // study that no GPU was tried for has nothing to say.
  QJsonObject solver{{QStringLiteral("method"), QStringLiteral("iterative")},
                     {QStringLiteral("device"), QStringLiteral("CPU")}};
  CHECK(fallbackNote(solver).isEmpty());
  solver.insert(QStringLiteral("fallback"), QJsonObject{{QStringLiteral("device"), QStringLiteral("Some GPU (Vulkan)")},
                                                        {QStringLiteral("reason"), QStringLiteral("memory")}});
  CHECK(fallbackNote(solver) ==
        QStringLiteral("The study did not fit in the memory of Some GPU (Vulkan), so the CPU solved it."));

  // The model's warnings, a line each.
  CHECK(meshWarnings(QJsonObject()).isEmpty());
  const QJsonArray warnings{QStringLiteral("One."), QStringLiteral("Two.")};
  CHECK(meshWarnings({{QStringLiteral("mesh"), QJsonObject{{QStringLiteral("warnings"), warnings}}}}) ==
        QStringLiteral("One.\nTwo."));
  CHECK(timeStepWarnings({{QStringLiteral("warnings"), QJsonArray{QStringLiteral("One.")}}}) == QStringLiteral("One."));
  CHECK(timeStepWarnings(QJsonObject()).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(meshNotesTests);
