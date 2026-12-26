// SPDX-License-Identifier: MIT
// The undo steps of an action taken back or joined (mitcad#6469,
// framework/UndoSteps.hpp), against a stand-in for the model's undo and
// redo stacks: a roll-back leaves nothing on Redo and reads the depth once,
// ends at an undo the model refuses, tries a cancelled one again; several
// steps are joined into one, a single one renamed only when asked.
#include "UnitTests.hpp"
#include "framework/UndoSteps.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "undo_steps.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The model's stacks as `undo` and `merge_undo` change them.
struct Stacks {
  QStringList undo{QStringLiteral("Before")};
  QStringList redo;
  int depthReads = 0;
  int runs = 0;
  int refuseFrom = 1000; // the run from which every command is refused
  int cancelRuns = 0;    // this many runs are cancelled first
  bool cancelled = false;

  bool run(const QJsonObject& command) {
    ++runs;
    cancelled = false;
    if (cancelRuns > 0) {
      --cancelRuns;
      cancelled = true;
      return false;
    }
    if (runs >= refuseFrom) {
      return false;
    }
    const QString name = command.value(QStringLiteral("cmd")).toString();
    if (name == QStringLiteral("undo") && !undo.isEmpty()) {
      const QString step = undo.takeLast();
      if (command.value(QStringLiteral("keep_redo")).toBool(true)) {
        redo.append(step);
      }
    } else if (name == QStringLiteral("merge_undo")) {
      undo = undo.mid(0, command.value(QStringLiteral("depth")).toInt());
      undo.append(command.value(QStringLiteral("label")).toString());
    }
    return true;
  }

  int depth() {
    ++depthReads;
    return static_cast<int>(undo.size());
  }

  mitcad::UndoSteps steps() {
    return mitcad::UndoSteps([this](const QJsonObject& command) { return run(command); }, [this] { return depth(); },
                             [this] { return cancelled; });
  }

  mitcad::UndoSteps stepsFrom(int start) {
    return mitcad::UndoSteps(start, [this](const QJsonObject& command) { return run(command); },
                             [this] { return depth(); });
  }
};

int undoStepsTests() {
  failures = 0;
  const QStringList before{QStringLiteral("Before")};
  {
    // Three steps taken back: nothing of them on Redo, the depth read once.
    Stacks model;
    const mitcad::UndoSteps steps = model.steps();
    CHECK(steps.start() == 1);
    model.undo << QStringLiteral("A") << QStringLiteral("B") << QStringLiteral("C");
    CHECK(steps.steps() == 3);
    model.depthReads = 0;
    CHECK(steps.rollBack() == 3);
    CHECK(model.depthReads == 1);
    CHECK(model.undo == before);
    CHECK(model.redo.isEmpty());
    // Nothing left to take back: no command runs.
    model.runs = 0;
    CHECK(steps.rollBack() == 0);
    CHECK(model.runs == 0);
  }
  {
    // An undo the model refuses ends the roll-back; it never goes on for ever.
    Stacks model;
    const mitcad::UndoSteps steps = model.steps();
    model.undo << QStringLiteral("A") << QStringLiteral("B") << QStringLiteral("C");
    model.refuseFrom = 2;
    CHECK(steps.rollBack() == 1);
    CHECK(model.runs == 2);
    CHECK(model.undo.size() == 3);
  }
  {
    // One the user cancelled is tried again, but not without end.
    Stacks model;
    const mitcad::UndoSteps steps = model.steps();
    model.undo << QStringLiteral("A") << QStringLiteral("B");
    model.cancelRuns = 2;
    CHECK(steps.rollBack() == 2);
    CHECK(model.undo == before);
    model.undo << QStringLiteral("A");
    model.cancelRuns = 1000;
    model.runs = 0;
    CHECK(steps.rollBack() == 0);
    CHECK(model.runs > 1 && model.runs < 10);
  }
  {
    // A start that could not be read takes nothing back.
    Stacks model;
    model.undo << QStringLiteral("A");
    const mitcad::UndoSteps unread = model.stepsFrom(-1);
    CHECK(unread.steps() == 0);
    CHECK(unread.rollBack() == 0);
    CHECK(!unread.merge(QStringLiteral("All"), true));
    CHECK(model.runs == 0);
    CHECK(model.stepsFrom(1).rollBack() == 1);
    CHECK(model.undo == before);
  }
  {
    // Joined: several steps always, a single one only when asked.
    Stacks model;
    const mitcad::UndoSteps steps = model.steps();
    CHECK(!steps.merge(QStringLiteral("None"), true));
    model.undo << QStringLiteral("A");
    CHECK(!steps.merge(QStringLiteral("One")));
    CHECK(model.undo.last() == QStringLiteral("A"));
    CHECK(steps.merge(QStringLiteral("One"), true));
    CHECK(model.undo.last() == QStringLiteral("One"));
    model.undo << QStringLiteral("B");
    CHECK(steps.merge(QStringLiteral("Both")));
    CHECK(model.undo == QStringList({QStringLiteral("Before"), QStringLiteral("Both")}));
  }
  return failures;
}
MITCAD_UNIT_TEST(undoStepsTests);

} // namespace
