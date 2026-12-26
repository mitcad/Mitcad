// SPDX-License-Identifier: MIT
// The open drawing sketch (mitcad#6820, DrawingTools.hpp, SketchSession):
// which model commands are its own, by its drawing's id or name; which
// finish it first (a revision, a view turned, another sketch) and which
// leave no undo step and so do not (the selection, a file written, the
// history); and the undo depth below its own steps, which follows an Undo
// past the depth it was opened at and an older edit redone in it.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <QByteArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

#include <cstdio>

namespace {

using mitcad::drawings::SketchSession;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_sketch_session.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject command(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// Sketch 2 of view 1 of D1 (Drawing1), opened at the undo depth 5.
SketchSession opened() {
  SketchSession session;
  session.drawing = QStringLiteral("D1");
  session.drawingName = QStringLiteral("Drawing1");
  session.view = 1;
  session.sketch = 2;
  session.name = QStringLiteral("Sketch2");
  session.enterDepth = 5;
  session.topDepth = 5;
  return session;
}

void commandTests() {
  const SketchSession open = opened();
  const char* const own[] = {
      R"({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 2, "edits": []})",
      R"({"cmd": "edit_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 2, "shown": false})",
      R"({"cmd": "sketch.add_line", "drawing_sketch": {"drawing": "D1", "view": 1, "sketch": 2}})",
  };
  for (const char* json : own) {
    CHECK(open.owns(command(json)));
    CHECK(!open.endedBy(command(json)));
  }
  const char* const others[] = {
      R"({"cmd": "add_drawing_revision", "drawing": "D1", "description": "First issue"})",
      R"({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90})",
      R"({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0})",
      R"({"cmd": "edit_drawing", "drawing": "D1", "snap_grid": true})",
      R"({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1, "shown": false})",
      R"({"cmd": "edit_drawing_sketch", "drawing": "D2", "view": 1, "sketch": 2, "edits": []})",
      R"({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 3, "sketch": 2, "edits": []})",
      R"({"cmd": "sketch.add_line", "sketch": "F1"})",
      R"({"cmd": "set_parameter", "name": "d1", "value": 4})",
  };
  for (const char* json : others) {
    CHECK(!open.owns(command(json)));
    CHECK(open.endedBy(command(json)));
    // Nothing is finished while no sketch is open.
    CHECK(!SketchSession().endedBy(command(json)));
  }
  const char* const stepless[] = {
      R"({"cmd": "undo"})",
      R"({"cmd": "redo"})",
      R"({"cmd": "merge_undo", "depth": 5, "label": "Edit Sketch2"})",
      R"({"cmd": "drafting_select", "drawing": "D1", "how": "clear"})",
      R"({"cmd": "drafting_font_setup", "folders": [], "map": ""})",
      R"({"cmd": "export_drawing", "drawing": "D1", "path": "sheet.pdf"})",
      R"({"cmd": "mark_saved"})",
      R"({})",
  };
  for (const char* json : stepless) {
    CHECK(!open.owns(command(json)));
    CHECK(!open.endedBy(command(json)));
  }
}

void stepTests() {
  // The sketch's own edits, undone and redone: the depth stays.
  SketchSession session = opened();
  session.stepMade(5, 6);
  session.stepMade(6, 7);
  CHECK(session.enterDepth == 5 && session.topDepth == 7);
  session.stepRedone(5, 6);
  session.stepRedone(6, 7);
  CHECK(session.enterDepth == 5 && session.topDepth == 7);
  // Several edits merged into one step.
  session.stepMade(7, 9);
  session.stepMade(9, 8);
  CHECK(session.enterDepth == 5 && session.topDepth == 8);
  // Undone past its start, then an edit of its own: its steps start there.
  session = opened();
  session.stepMade(3, 4);
  CHECK(session.enterDepth == 3 && session.topDepth == 4);
  // Undone past its start and redone: as it was.
  session = opened();
  session.stepMade(5, 6);
  session.stepRedone(4, 5);
  session.stepRedone(5, 6);
  CHECK(session.enterDepth == 5 && session.topDepth == 6);
  // An edit undone before the sketch was opened, redone in it: below the
  // sketch's own steps, which start after it.
  session = opened();
  session.stepRedone(5, 6);
  CHECK(session.enterDepth == 6 && session.topDepth == 6);
  session.stepMade(6, 7);
  CHECK(session.enterDepth == 6 && session.topDepth == 7);
  // A command that made no step, and a depth that could not be asked.
  session = opened();
  session.stepMade(3, 3);
  session.stepMade(-1, 4);
  session.stepRedone(5, -1);
  CHECK(session.enterDepth == 5 && session.topDepth == 5);
  session.enterDepth = -1;
  session.stepMade(5, 6);
  CHECK(session.enterDepth == -1);
}

} // namespace

int drawingSketchSessionTests() {
  failures = 0;
  commandTests();
  stepTests();
  return failures;
}
MITCAD_UNIT_TEST(drawingSketchSessionTests);
