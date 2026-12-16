// SPDX-License-Identifier: MIT
// A pick still to be made is a hint, not a failure (mitcad#4890, GitHub
// mitcad/Mitcad#1648): Router Edge's panel showed "Failed: Select edges of
// the face." in the error box right after its face was picked, before an
// edge could be. builtAsks decides the level of a build's message for
// CommandSession::runPreview: a message about a shown selection row that
// has no picks yet is a hint (grey, the status line too, OK off), as
// Built::asking is; one about a row whose picks are of the wrong kind or
// body stays an error, and so does one about a value, a hidden row or no
// row at all.
#include "UnitTests.hpp"

#include <cstdio>
#include <vector>

#include <QString>
#include <QVector>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_still_to_make.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::builtAsks;
using mitcad::CommandState;
using mitcad::InputDef;
using mitcad::SelectionItem;
using mitcad::SelectKind;

const QString kFace = QStringLiteral("face");
const QString kAlong = QStringLiteral("along");
const QString kEdges = QStringLiteral("edges");
const QString kPath = QStringLiteral("path");
const QString kDepth = QStringLiteral("depth");

SelectionItem edge(const QString& body, const QString& name) {
  return {SelectKind::Edge, body, name, QStringLiteral("line")};
}

SelectionItem face(const QString& body, const QString& name) {
  return {SelectKind::Face, body, name, QStringLiteral("plane")};
}

bool alongPath(const CommandState& state) { return state.choice(kAlong) == kPath; }

// Inputs as Router Edge's were before its Edges row was required: the
// face, Along, Edges and Path of no minimum, each shown by Along, a value.
QVector<InputDef> routerLikeInputs() {
  return {
      mitcad::selectionInput(kFace, QStringLiteral("Face"), SelectKind::Face, 1, 1),
      mitcad::choiceInput(kAlong, QStringLiteral("Along"),
                          {{kEdges, QStringLiteral("Edges")}, {kPath, QStringLiteral("A Path")}}, kEdges),
      mitcad::selectionInput(kEdges, QStringLiteral("Edges"), SelectKind::Edge, 0, 0)
          .withVisible([](const CommandState& state) { return !alongPath(state); }),
      mitcad::selectionInput(kPath, QStringLiteral("Path"), SelectKind::SketchCurve, 0, 0).withVisible(alongPath),
      mitcad::valueInput(kDepth, QStringLiteral("Depth"), mitcad::ValueKind::Length, QStringLiteral("6 mm")),
  };
}

CommandState faceOnly() {
  CommandState state;
  state.setChoice(kAlong, kEdges);
  state.setItems(kFace, {face(QStringLiteral("F2.b0"), QStringLiteral("F2:top"))});
  return state;
}

void emptyRowTests() {
  const QVector<InputDef> inputs = routerLikeInputs();
  // The face picked, no edge yet: the build's "Select edges of the face."
  // is what the command waits for, a hint.
  const CommandState state = faceOnly();
  CHECK(builtAsks(inputs, state, Built::failure(QStringLiteral("Select edges of the face."), kEdges)));
  // Edges of another body picked: the row has picks, the refusal stays an
  // error.
  CommandState other = faceOnly();
  other.setItems(kEdges, {edge(QStringLiteral("F3.b0"), QStringLiteral("E1"))});
  CHECK(!builtAsks(inputs, other, Built::failure(QStringLiteral("Select edges of the face's body."), kEdges)));
  // A message about a value, or about no row at all, stays an error.
  CHECK(!builtAsks(inputs, state, Built::failure(QStringLiteral("Depth: check the value."), kDepth)));
  CHECK(!builtAsks(inputs, state, Built::failure(QStringLiteral("The bit does not fit."))));
  // A hidden row is not one to pick in: Path is shown only along a path.
  CHECK(!builtAsks(inputs, state, Built::failure(QStringLiteral("Select the sketch curves the bit follows."), kPath)));
  CommandState path = faceOnly();
  path.setChoice(kAlong, kPath);
  CHECK(builtAsks(inputs, path, Built::failure(QStringLiteral("Select the sketch curves the bit follows."), kPath)));
  // Built::asking is a hint whatever it is about; a definition has no
  // message to show.
  CHECK(builtAsks(inputs, other, Built::asking(QStringLiteral("Type a distance or drag the arrow."), kDepth)));
  CHECK(!builtAsks(inputs, other, Built::of({})));
}

void listRowTests() {
  // A list's row: its own selection input, named by its row key.
  const QVector<InputDef> inputs = {mitcad::listInput(
      QStringLiteral("sets"), QStringLiteral("Sets"),
      {mitcad::selectionInput(kEdges, QStringLiteral("Edges"), SelectKind::Edge, 0, 0)}, QStringLiteral("Add"),
      QStringLiteral("Set"))};
  CommandState state;
  state.setRows(QStringLiteral("sets"), 2);
  state.setItems(CommandState::rowKey(QStringLiteral("sets"), 0, kEdges),
                 {edge(QStringLiteral("F2.b0"), QStringLiteral("E1"))});
  const QString first = CommandState::rowKey(QStringLiteral("sets"), 0, kEdges);
  const QString second = CommandState::rowKey(QStringLiteral("sets"), 1, kEdges);
  CHECK(!builtAsks(inputs, state, Built::failure(QStringLiteral("Select edges of one body."), first)));
  CHECK(builtAsks(inputs, state, Built::failure(QStringLiteral("Select edges."), second)));
  // A row beyond the list's rows is no row of the panel.
  CHECK(!builtAsks(inputs, state,
                   Built::failure(QStringLiteral("Select edges."),
                                  CommandState::rowKey(QStringLiteral("sets"), 2, kEdges))));
}

} // namespace

int pickStillToMakeTests() {
  failures = 0;
  emptyRowTests();
  listRowTests();
  return failures;
}
MITCAD_UNIT_TEST(pickStillToMakeTests);
