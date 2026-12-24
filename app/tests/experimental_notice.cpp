// SPDX-License-Identifier: MIT
// Simulation is experimental (simulate/ExperimentalNotice.hpp): New Study's
// warning box, the short line of the panels of numbers, and the results'
// legend, which says it for results and not for a set-up's picture or a
// mesh's quality.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "simulate/ExperimentalNotice.hpp"
#include "simulate/SimulationResults.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "experimental_notice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expression) check((expression), #expression, __LINE__)

using mitcad::CommandState;
using mitcad::InputDef;
using mitcad::InputNote;
using mitcad::NoticeLevel;
using mitcad::simulate::ResultsMesh;

void rowTests() {
  const QString first = QStringLiteral("MitCad Simulate is experimental: its results can be wrong. ");
  const InputDef box = mitcad::simulate::experimentalBox();
  CHECK(box.type == InputDef::Type::Note);
  const InputNote warning = box.noteFor(CommandState());
  CHECK(warning.noticeLevel == NoticeLevel::Warning);
  CHECK(warning.notice.startsWith(first) && warning.notice.contains(QStringLiteral("a real part, wing or machine")));
  CHECK(warning.text.isEmpty() && warning.actions.isEmpty());
  // Test Flight's names the aircraft.
  const QString aircraft = mitcad::simulate::experimentalAircraftText();
  CHECK(aircraft.startsWith(first) && aircraft.contains(QStringLiteral("a real aircraft")));
  // Where numbers are read: one short line, no box.
  const InputDef row = mitcad::simulate::experimentalNote(QStringLiteral("results"));
  const InputNote line = row.noteFor(CommandState());
  CHECK(line.noticeLevel == NoticeLevel::Information);
  CHECK(line.notice == QStringLiteral("Experimental: check these results"));
  // Only beside results: not before the solve, nor when they are refused.
  const auto shown = [&row](const QJsonObject& answer) {
    CommandState state;
    state.setObject(QStringLiteral("results"), answer);
    return row.visible(state);
  };
  CHECK(!row.visible(CommandState()));
  CHECK(shown({{QStringLiteral("solved"), true}}));
  CHECK(!shown({{QStringLiteral("solved"), false}}));
  CHECK(!shown({{QStringLiteral("why"), QStringLiteral("no aircraft")}}));
  CHECK(shown({{QStringLiteral("rows"), QJsonArray{1}}}) && !shown({{QStringLiteral("rows"), QJsonArray()}}));
}

void legendTests() {
  ResultsMesh mesh;
  mesh.points = {0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f};
  mesh.values = {1.0f, 2.0f, 3.0f};
  mesh.triangles = {0, 1, 2};
  mesh.quantity = QStringLiteral("von_mises");
  const QString said = mitcad::simulate::experimentalLine();
  CHECK(mitcad::simulate::legendText(mesh).notice == said);
  // A flow study's bodies, and arrows without a scale.
  mesh.rigid = true;
  CHECK(mitcad::simulate::legendText(mesh).notice == said);
  mesh.triangles.clear();
  CHECK(mitcad::simulate::legendText(mesh).notice == said);
  // The log and a report picture's words stay the result's own.
  CHECK(!mitcad::simulate::legendLog(mitcad::simulate::legendText(mesh)).contains(said));
  CHECK(!mitcad::simulate::legendWords(mitcad::simulate::legendText(mesh)).contains(said));
  // No results: a panel's setting drawn, and Show Mesh.
  mesh.setting = true;
  CHECK(mitcad::simulate::legendText(mesh).notice.isEmpty());
  mesh.setting = false;
  mesh.quantity = QStringLiteral("element_quality");
  CHECK(mitcad::simulate::legendText(mesh).notice.isEmpty());
}

} // namespace

int experimentalNoticeTests() {
  failures = 0;
  rowTests();
  legendTests();
  return failures;
}
MITCAD_UNIT_TEST(experimentalNoticeTests);
