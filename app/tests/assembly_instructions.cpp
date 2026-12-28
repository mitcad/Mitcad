// SPDX-License-Identifier: MIT
// Assembly instructions in the application (mitcad#7285): the exploded views
// offered, the choices kept, the model's command with the pages' texts, the
// drawing's name, and a base view's Step by number and name.
#include "UnitTests.hpp"
#include "drawings/AssemblyInstructions.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>

#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "assembly_instructions.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// An `explode_views` answer: two views of the design, one of a component.
QJsonArray exploded() {
  return QJsonDocument::fromJson(R"([
    {"name": "Explode1", "component": "C0", "steps": [
      {"name": "Screws", "instruction": 2}, {"name": "Step 2", "instruction": 1}]},
    {"name": "Drawer", "component": "C3", "steps": [{"name": "Front", "instruction": 1}]},
    {"name": "Explode2", "component": "C0", "steps": []}])")
      .array();
}

} // namespace

int assemblyInstructionsTests() {
  using namespace mitcad::drawings;

  // The component's own views, the one shown in 3D first.
  QList<InstructionsView> views = instructionsViews(exploded(), QString(), QString());
  CHECK(views.size() == 2 && views.value(0).name == QStringLiteral("Explode1") && views.value(0).steps == 2);
  CHECK(views.value(1).name == QStringLiteral("Explode2") && views.value(1).steps == 0);
  views = instructionsViews(exploded(), QStringLiteral("C0"), QStringLiteral("Explode2"));
  CHECK(views.size() == 2 && views.value(0).name == QStringLiteral("Explode2"));
  views = instructionsViews(exploded(), QStringLiteral("C3"), QStringLiteral("Explode2"));
  CHECK(views.size() == 1 && views.value(0).name == QStringLiteral("Drawer"));

  // The choices: A4, portrait, one step per page, parts page and cover at
  // first; kept, and a value that is no choice left as at first.
  const QTemporaryDir folder;
  CHECK(folder.isValid());
  QSettings settings(folder.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
  InstructionsChoice choice = InstructionsChoice::load(settings);
  CHECK(choice.size == QStringLiteral("A4") && choice.orientation == QStringLiteral("portrait"));
  CHECK(choice.stepsPerPage == 1 && choice.partsPage && choice.cover);
  choice.size = QStringLiteral("500x300");
  choice.orientation = QStringLiteral("landscape");
  choice.stepsPerPage = 4;
  choice.partsPage = false;
  choice.save(settings);
  choice = InstructionsChoice::load(settings);
  CHECK(choice.size == QStringLiteral("500x300") && choice.orientation == QStringLiteral("landscape"));
  CHECK(choice.stepsPerPage == 4 && !choice.partsPage && choice.cover);
  settings.setValue(QStringLiteral("createDrawing/instructionsStepsPerPage"), 3);
  CHECK(InstructionsChoice::load(settings).stepsPerPage == 1);

  // The command, with every text of the pages and its place for the number.
  const QJsonObject command = instructionsCommand(choice, QStringLiteral("Explode1"), QStringLiteral("Box"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_assembly_instructions"));
  CHECK(command.value(QStringLiteral("explode")).toString() == QStringLiteral("Explode1"));
  CHECK(command.value(QStringLiteral("name")).toString() == QStringLiteral("Box"));
  CHECK(command.value(QStringLiteral("size")).toObject().value(QStringLiteral("width")).toDouble() == 500.0);
  CHECK(command.value(QStringLiteral("steps_per_page")).toInt() == 4);
  CHECK(!command.value(QStringLiteral("parts_page")).toBool(true) && command.value(QStringLiteral("cover")).toBool());
  const QJsonObject words = command.value(QStringLiteral("words")).toObject();
  CHECK(words.size() == 8);
  for (const char* numbered : {"step", "page", "count", "number", "scale"}) {
    CHECK(words.value(QString::fromLatin1(numbered)).toString().contains(QStringLiteral("{n}")));
  }
  for (const char* plain : {"parts", "actual_size", "cover"}) {
    CHECK(!words.value(QString::fromLatin1(plain)).toString().isEmpty());
  }
  CHECK(!instructionsCommand(choice, QStringLiteral("Explode1"), QString()).contains(QStringLiteral("name")));

  CHECK(instructionsNameFor(QStringLiteral("Cabinet"), {}) == QStringLiteral("Cabinet Instructions"));
  CHECK(instructionsNameFor(QStringLiteral("Cabinet"),
                            {QStringLiteral("Cabinet Instructions"), QStringLiteral("Cabinet Instructions 2")}) ==
        QStringLiteral("Cabinet Instructions 3"));

  // Step: all, then the first put in place first.
  const QList<QPair<QString, QString>> steps = explodeStepChoices(exploded(), QStringLiteral("Explode1"));
  CHECK(steps.size() == 3 && steps.value(0).first == QStringLiteral("0") &&
        steps.value(0).second == QStringLiteral("All Steps"));
  CHECK(steps.value(1).first == QStringLiteral("1") && steps.value(1).second == QStringLiteral("1: Step 2"));
  CHECK(steps.value(2).first == QStringLiteral("2") && steps.value(2).second == QStringLiteral("2: Screws"));
  CHECK(explodeStepChoices(exploded(), QString()).size() == 1);
  CHECK(explodeStepChoices(exploded(), QStringLiteral("Gone")).size() == 1);

  // Base View sends it with an exploded view alone; the view's edit as a
  // number.
  const DrawingToolDef* base = drawingTool(QStringLiteral("drawing.base_view"));
  ToolPicks picks;
  picks.points = {QPointF(100, 100)};
  const QString step = QStringLiteral("explode_step");
  const QHash<QString, QString> assembled{{step, QStringLiteral("2")}};
  const QHash<QString, QString> every{{QStringLiteral("explode"), QStringLiteral("Explode1")}};
  QHash<QString, QString> second = every;
  second.insert(step, QStringLiteral("2"));
  CHECK(base->command(QStringLiteral("D1"), 0, picks, second).value(step).toInt() == 2);
  CHECK(!base->command(QStringLiteral("D1"), 0, picks, assembled).contains(step));
  CHECK(!base->command(QStringLiteral("D1"), 0, picks, every).contains(step));
  const QJsonObject edit = viewEdit(QStringLiteral("D1"), 4, step, QStringLiteral("0"), QJsonObject());
  CHECK(edit.value(step).isDouble() && edit.value(step).toInt(-1) == 0);
  CHECK(viewEdit(QStringLiteral("D1"), 4, step, QStringLiteral("gone"), QJsonObject()).isEmpty());
  return failures;
}
MITCAD_UNIT_TEST(assemblyInstructionsTests);
