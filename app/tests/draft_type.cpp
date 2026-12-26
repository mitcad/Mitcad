// SPDX-License-Identifier: MIT
// Draft's Type (mitcad#4618), on a command state: the choice Fixed Plane
// (the default) or Parting Line; a draft from a parting line opens in
// Parting Line, its Pull Direction from `pull` or else from `plane`; any
// other draft (one about fixed edges too, mitcad#4619) in Fixed Plane. A
// Parting Line draft writes Other Side, Flip and Tangent Chain
// only where set; on both sides it keeps the faces (Fixed Plane's, hidden
// in the type) only where each edge of the parting line is an edge of one
// of them, all of the edges' body: an imported draft opened for edit keeps
// its faces, faces picked elsewhere are left to the model. Draft Sides in
// both types and Pull Direction's tooltip by the type (mitcad#4819). One
// Side's own Faces (mitcad#5808): picking, clearing, picks that cannot be
// drafted from the line, Other Side while it holds faces, and a saved
// draft's faces loaded and written back.
#include "UnitTests.hpp"
#include "commands/DraftType.hpp"
#include "framework/Command.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "draft_type.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandState;
using mitcad::InputDef;
using mitcad::Selection;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using namespace mitcad::cmd;

const QString kBody = QStringLiteral("F2.b0");
const QString kUpper = QStringLiteral("F2:side(c1)#0");
const QString kLower = QStringLiteral("F2:side(c1)#1");
const QString kTop = QStringLiteral("F2:end(r{c1})");

SelectionItem face(const QString& name, const QString& body = kBody) {
  return {SelectKind::Face, body, name, QStringLiteral("cylinder")};
}

SelectionItem edge(const QString& a, const QString& b) {
  return {SelectKind::Edge, kBody, QStringLiteral("E{%1|%2}").arg(a, b), QStringLiteral("other")};
}

void choiceTests() {
  const InputDef type = draftTypeInput();
  CHECK(type.id == kDraftType);
  CHECK(type.label == QStringLiteral("Type"));
  CHECK(type.defaultChoice == kFixedPlane);
  CHECK(type.choices.size() == 2);
  if (type.choices.size() == 2) {
    CHECK(type.choices.at(0).first == kFixedPlane);
    CHECK(type.choices.at(0).second == QStringLiteral("Fixed Plane"));
    CHECK(type.choices.at(1).first == kPartingLine);
    CHECK(type.choices.at(1).second == QStringLiteral("Parting Line"));
  }
  CommandState state;
  state.setChoice(kDraftType, kFixedPlane);
  CHECK(draftAboutPlane(state));
  CHECK(!draftFromPartingLine(state));
  state.setChoice(kDraftType, kPartingLine);
  CHECK(draftFromPartingLine(state));
  CHECK(!draftAboutPlane(state));
}

void openTests() {
  QJsonObject plain{{QStringLiteral("type"), QStringLiteral("draft")}, {QStringLiteral("body"), kBody},
                    {QStringLiteral("faces"), QJsonArray{kUpper}}};
  CHECK(draftTypeOf(plain) == kFixedPlane);
  QJsonObject fixed = plain;
  fixed.insert(QStringLiteral("fixed_edges"), QJsonArray{QStringLiteral("E{a|b}")});
  CHECK(draftTypeOf(fixed) == kFixedPlane);
  QJsonObject parting{{QStringLiteral("type"), QStringLiteral("draft")}, {QStringLiteral("body"), kBody},
                      {QStringLiteral("parting_edges"), QJsonArray{QStringLiteral("E{a|b}")}}};
  CHECK(draftTypeOf(parting) == kPartingLine);
  // The pull direction from `pull`, or from the plane without one.
  parting.insert(QStringLiteral("plane"), QStringLiteral("xy"));
  CHECK(partingPullKey(parting) == QStringLiteral("plane"));
  parting.insert(QStringLiteral("pull"), QJsonObject{{QStringLiteral("axis"), QStringLiteral("z")}});
  CHECK(partingPullKey(parting) == QStringLiteral("pull"));
}

void writeTests() {
  // A new draft: no faces, nothing but what is set.
  CommandState state;
  state.setChoice(kDraftType, kPartingLine);
  state.setItems(QStringLiteral("parting_edges"), {edge(kLower, kUpper)});
  state.setChecked(QStringLiteral("tangent_chain"), true);
  QJsonObject def;
  writePartingOptions(state, kBody, def);
  CHECK(def.isEmpty());
  state.setChecked(QStringLiteral("other_side"), true);
  state.setChecked(QStringLiteral("flip"), true);
  state.setChecked(QStringLiteral("tangent_chain"), false);
  writePartingOptions(state, kBody, def);
  CHECK(def.value(QStringLiteral("other_side")).toBool());
  CHECK(def.value(QStringLiteral("flip")).toBool());
  CHECK(def.contains(QStringLiteral("tangent_chain")) && !def.value(QStringLiteral("tangent_chain")).toBool(true));
  CHECK(!def.contains(QStringLiteral("faces")));

  // One Side: the faces picked in its own Faces, in their order, and no
  // Other Side beside them (mitcad#5808); Fixed Plane's hidden Faces are
  // not One Side's.
  state.setItems(QStringLiteral("faces"), {face(kLower)});
  QJsonObject hidden;
  writePartingOptions(state, kBody, hidden);
  CHECK(!hidden.contains(QStringLiteral("faces")));
  CHECK(hidden.value(QStringLiteral("other_side")).toBool());
  state.setItems(kPartingFaces, {face(kUpper)});
  QJsonObject picked;
  writePartingOptions(state, kBody, picked);
  CHECK(picked.value(QStringLiteral("faces")).toArray() == QJsonArray{kUpper});
  CHECK(!picked.contains(QStringLiteral("other_side")));
  CHECK(picked.value(QStringLiteral("flip")).toBool());
  // Cleared: automatic again, Other Side as it was checked.
  state.setItems(kPartingFaces, {});
  QJsonObject cleared;
  writePartingOptions(state, kBody, cleared);
  CHECK(!cleared.contains(QStringLiteral("faces")));
  CHECK(cleared.value(QStringLiteral("other_side")).toBool());

  // Two Sides: the hidden faces that each edge borders are kept (an
  // imported draft opened for edit), in their order.
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("two"));
  state.setItems(QStringLiteral("faces"), {face(kUpper)});
  QJsonObject kept;
  writePartingOptions(state, kBody, kept);
  CHECK(kept.value(QStringLiteral("faces")).toArray() == QJsonArray{kUpper});

  // An edge none of the faces borders: the faces are left to the model.
  state.setItems(QStringLiteral("parting_edges"), {edge(kLower, kUpper), edge(kTop, QStringLiteral("F2:x"))});
  QJsonObject left;
  writePartingOptions(state, kBody, left);
  CHECK(!left.contains(QStringLiteral("faces")));

  // A face of another body, or a face whose name is only part of another
  // face's name: not kept.
  CHECK(partingFaces({face(kUpper, QStringLiteral("F3.b0"))}, {edge(kLower, kUpper)}, kBody).isEmpty());
  CHECK(partingFaces({face(QStringLiteral("F2:side(c1)"))}, {edge(kLower, kUpper)}, kBody).isEmpty());
  CHECK(partingFaces({face(kLower)}, {edge(kLower, kUpper)}, kBody) == QJsonArray{kLower});
  CHECK(partingFaces({}, {edge(kLower, kUpper)}, kBody).isEmpty());
}

// Draft Sides in either type (mitcad#4819): Two Sides writes the second
// angle alone (not with `symmetric`, which the model refuses), Symmetric
// writes `symmetric`; a Parting Line draft on both sides has no Other
// Side. Pull Direction's tooltip follows the type.
void sidesTests() {
  CommandState state;
  state.setChoice(kDraftType, kPartingLine);
  state.setItems(QStringLiteral("parting_edges"), {edge(kLower, kUpper)});
  state.setChecked(QStringLiteral("tangent_chain"), true);
  state.setChecked(QStringLiteral("other_side"), true);
  state.setText(QStringLiteral("angle2"), QStringLiteral("3 deg"));
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("one"));
  CHECK(draftOnOneSide(state));
  QJsonObject one;
  writePartingOptions(state, kBody, one);
  CHECK(one.value(QStringLiteral("other_side")).toBool());
  CHECK(!one.contains(QStringLiteral("angle2")) && !one.contains(QStringLiteral("symmetric")));

  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("two"));
  CHECK(!draftOnOneSide(state));
  QJsonObject two;
  writePartingOptions(state, kBody, two);
  CHECK(two.value(QStringLiteral("angle2")).toString() == QStringLiteral("3 deg"));
  CHECK(!two.contains(QStringLiteral("symmetric")));
  CHECK(!two.contains(QStringLiteral("other_side")));

  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("symmetric"));
  QJsonObject symmetric;
  writePartingOptions(state, kBody, symmetric);
  CHECK(symmetric.value(QStringLiteral("symmetric")).toBool());
  CHECK(!symmetric.contains(QStringLiteral("angle2")));
  CHECK(!symmetric.contains(QStringLiteral("other_side")));

  // Fixed Plane's Two Sides likewise.
  state.setChoice(kDraftType, kFixedPlane);
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("two"));
  QJsonObject plane;
  writeDraftSides(state, plane);
  CHECK(plane.value(QStringLiteral("angle2")).toString() == QStringLiteral("3 deg"));
  CHECK(!plane.contains(QStringLiteral("symmetric")));

  // The tooltip: the plane's normal without a pick in Fixed Plane only.
  const QString aboutPlane = pullDirectionTooltip(state);
  CHECK(aboutPlane.contains(QStringLiteral("none: the plane's normal")));
  state.setChoice(kDraftType, kPartingLine);
  const QString fromLine = pullDirectionTooltip(state);
  CHECK(!fromLine.contains(QStringLiteral("none")));
  CHECK(fromLine.contains(QStringLiteral("draft along")));
  InputDef pull;
  pull.tooltip = aboutPlane;
  pull.withTooltipFor(pullDirectionTooltip);
  CHECK(pull.tooltipIn(state) == fromLine);
  CHECK(pull.tooltipIn(CommandState()) == aboutPlane);
}

// Parting Line's own Faces (mitcad#5808): shown in Parting Line with One
// Side, none needed; Other Side has no say while it holds faces; the
// faces picked are checked against the body and the parting line's edges
// (what is wrong said, not the faces left out), edges whose names do not
// tell their faces left to the model; a saved draft's faces load into it
// and write back as they were saved.
void partingFacesTests() {
  const InputDef input = partingFacesInput();
  CHECK(input.id == kPartingFaces);
  CHECK(input.label == QStringLiteral("Faces"));
  CHECK(input.type == InputDef::Type::Selection);
  CHECK(input.min == 0 && input.max == 0);
  CommandState state;
  state.setChoice(kDraftType, kFixedPlane);
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("one"));
  CHECK(input.visible && !input.visible(state));
  state.setChoice(kDraftType, kPartingLine);
  CHECK(input.visible && input.visible(state));
  CHECK(partingFacesShown(state));
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("two"));
  CHECK(!input.visible(state));
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("symmetric"));
  CHECK(!partingFacesShown(state));
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("one"));

  // Picking and clearing: Other Side off while Faces holds a face.
  const QString kWall = QStringLiteral("F2:side(c13)");
  const QString kCap = QStringLiteral("F2:end(r{c13})");
  const QString kBase = QStringLiteral("F2:start(r{c13})");
  state.setItems(QStringLiteral("parting_edges"), {edge(kCap, kWall)});
  state.setChecked(QStringLiteral("tangent_chain"), false);
  state.setChecked(QStringLiteral("other_side"), true);
  CHECK(otherSideEnabled(state));
  CHECK(partingFacesProblem(state, kBody).isEmpty());
  state.setItems(kPartingFaces, {face(kWall)});
  CHECK(!otherSideEnabled(state));
  CHECK(partingFacesProblem(state, kBody).isEmpty());
  QJsonObject wall;
  writePartingOptions(state, kBody, wall);
  CHECK(wall.value(QStringLiteral("faces")).toArray() == QJsonArray{kWall});
  CHECK(!wall.contains(QStringLiteral("other_side")));
  state.setItems(kPartingFaces, {});
  CHECK(otherSideEnabled(state));
  QJsonObject automatic;
  writePartingOptions(state, kBody, automatic);
  CHECK(!automatic.contains(QStringLiteral("faces")));
  CHECK(automatic.value(QStringLiteral("other_side")).toBool());

  // Picks that cannot be drafted from the line, said under Faces.
  state.setItems(kPartingFaces, {face(kWall, QStringLiteral("F3.b0"))});
  CHECK(partingFacesProblem(state, kBody).contains(QStringLiteral("body the parting line is on")));
  SelectionItem notAFace = edge(kCap, kWall);
  state.setItems(kPartingFaces, {notAFace});
  CHECK(partingFacesProblem(state, kBody).contains(QStringLiteral("body the parting line is on")));
  state.setItems(kPartingFaces, {face(kWall), face(kCap)});
  CHECK(partingFacesProblem(state, kBody).contains(QStringLiteral("not both")));
  state.setItems(kPartingFaces, {face(kBase)});
  CHECK(partingFacesProblem(state, kBody).contains(QStringLiteral("pick a face beside each edge")));
  state.setItems(kPartingFaces, {face(kWall), face(kBase)});
  CHECK(partingFacesProblem(state, kBody).contains(QStringLiteral("does not border the parting line")));
  // With Tangent Chain the line may be carried on to the face's edge: the
  // model checks it.
  state.setChecked(QStringLiteral("tangent_chain"), true);
  CHECK(partingFacesProblem(state, kBody).isEmpty());
  state.setChecked(QStringLiteral("tangent_chain"), false);
  // A face whose name is only part of the face's in the edge's name.
  state.setItems(kPartingFaces, {face(QStringLiteral("F2:side"))});
  CHECK(!partingFacesProblem(state, kBody).isEmpty());
  // An edge whose name does not tell its faces (an imported draft's), and
  // a face of a nested edge name: left to the model, found.
  state.setItems(QStringLiteral("parting_edges"),
                 {SelectionItem{SelectKind::Edge, kBody, QStringLiteral("e12"), QStringLiteral("other")}});
  state.setItems(kPartingFaces, {face(kBase)});
  CHECK(partingFacesProblem(state, kBody).isEmpty());
  const QString nested = QStringLiteral("F36:side(E{F35:side(c13[c27,c12])|F35:start(r{c13})})");
  state.setItems(QStringLiteral("parting_edges"), {edge(kCap, nested)});
  state.setItems(kPartingFaces, {face(nested)});
  CHECK(partingFacesProblem(state, kBody).isEmpty());
  state.setItems(kPartingFaces, {face(QStringLiteral("F35:start(r{c13})"))});
  CHECK(!partingFacesProblem(state, kBody).isEmpty());
  // Hidden (Two Sides): nothing to say.
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("two"));
  CHECK(partingFacesProblem(state, kBody).isEmpty());
  state.setChoice(QStringLiteral("draft_type"), QStringLiteral("one"));

  // Round trip: the definition written, loaded into a new panel as Edit
  // loads it, written again the same.
  state.setItems(QStringLiteral("parting_edges"), {edge(kCap, kWall)});
  state.setItems(kPartingFaces, {face(kWall)});
  state.setChecked(QStringLiteral("flip"), true);
  QJsonObject saved{{QStringLiteral("type"), QStringLiteral("draft")},
                    {QStringLiteral("body"), kBody},
                    {QStringLiteral("parting_edges"), QJsonArray{edge(kCap, kWall).name}},
                    {QStringLiteral("pull"), QStringLiteral("xy")}};
  writePartingOptions(state, kBody, saved);
  CHECK(saved.value(QStringLiteral("faces")).toArray() == QJsonArray{kWall});
  CHECK(saved.value(QStringLiteral("flip")).toBool());
  CommandState edited;
  edited.setChoice(kDraftType, draftTypeOf(saved));
  edited.setChoice(QStringLiteral("draft_type"), QStringLiteral("one"));
  edited.setItems(QStringLiteral("parting_edges"), {edge(kCap, kWall)});
  edited.setChecked(QStringLiteral("flip"), saved.value(QStringLiteral("flip")).toBool());
  edited.setChecked(QStringLiteral("other_side"), saved.value(QStringLiteral("other_side")).toBool());
  edited.setChecked(QStringLiteral("tangent_chain"), saved.value(QStringLiteral("tangent_chain")).toBool(true));
  Selection loaded;
  for (const QJsonValue& name : saved.value(QStringLiteral("faces")).toArray()) {
    loaded.append(face(name.toString()));
  }
  loadPartingFaces(saved, loaded, edited);
  CHECK(edited.items(kPartingFaces).size() == 1);
  CHECK(!otherSideEnabled(edited));
  CHECK(partingFacesProblem(edited, kBody).isEmpty());
  QJsonObject again{{QStringLiteral("type"), QStringLiteral("draft")},
                    {QStringLiteral("body"), kBody},
                    {QStringLiteral("parting_edges"), QJsonArray{edge(kCap, kWall).name}},
                    {QStringLiteral("pull"), QStringLiteral("xy")}};
  writePartingOptions(edited, kBody, again);
  CHECK(again == saved);
  // A draft about a fixed plane loads nothing into it.
  QJsonObject plain{{QStringLiteral("type"), QStringLiteral("draft")},
                    {QStringLiteral("body"), kBody},
                    {QStringLiteral("faces"), QJsonArray{kWall}}};
  loadPartingFaces(plain, loaded, edited);
  CHECK(edited.items(kPartingFaces).isEmpty());
}

// Move Parting Line (mitcad#5972): a check box, off by default, shown in
// Fixed Plane while Fixed Edges is empty; written only
// where it shows and is on; a saved draft's loaded, off where it is not
// written.
void movePartingLineTests() {
  const InputDef input = movePartingLineInput();
  CHECK(input.id == kMovePartingLine);
  CHECK(input.id == QStringLiteral("move_parting_line"));
  CHECK(input.label == QStringLiteral("Move Parting Line"));
  CHECK(!input.defaultChecked);
  CHECK(!input.tooltip.isEmpty());
  CommandState state;
  state.setChoice(kDraftType, kFixedPlane);
  CHECK(movePartingLineShown(state));
  CHECK(input.visible && input.visible(state));
  QJsonObject off;
  writeMovePartingLine(state, off);
  CHECK(off.isEmpty());
  state.setChecked(kMovePartingLine, true);
  QJsonObject on;
  writeMovePartingLine(state, on);
  CHECK(on.value(kMovePartingLine).toBool());
  // Hidden with Fixed Edges picked, and in Parting Line: not written.
  state.setItems(QStringLiteral("fixed_edges"), {edge(kLower, kTop)});
  CHECK(!movePartingLineShown(state));
  CHECK(input.visible && !input.visible(state));
  QJsonObject fixed;
  writeMovePartingLine(state, fixed);
  CHECK(fixed.isEmpty());
  state.setItems(QStringLiteral("fixed_edges"), {});
  state.setChoice(kDraftType, kPartingLine);
  CHECK(!movePartingLineShown(state));
  CHECK(input.visible && !input.visible(state));
  QJsonObject parting;
  writeMovePartingLine(state, parting);
  CHECK(parting.isEmpty());
  // Opened for edit.
  QJsonObject saved{{QStringLiteral("type"), QStringLiteral("draft")},
                    {QStringLiteral("body"), kBody},
                    {QStringLiteral("faces"), QJsonArray{kUpper}},
                    {QStringLiteral("plane"), QStringLiteral("xz")},
                    {QStringLiteral("symmetric"), true},
                    {kMovePartingLine, true}};
  CommandState edited;
  loadMovePartingLine(saved, edited);
  CHECK(edited.checked(kMovePartingLine));
  saved.remove(kMovePartingLine);
  loadMovePartingLine(saved, edited);
  CHECK(!edited.checked(kMovePartingLine));
}

} // namespace

int draftTypeTests() {
  failures = 0;
  choiceTests();
  openTests();
  writeTests();
  sidesTests();
  partingFacesTests();
  movePartingLineTests();
  return failures;
}
MITCAD_UNIT_TEST(draftTypeTests);
