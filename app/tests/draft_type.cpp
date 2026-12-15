// SPDX-License-Identifier: MIT
// Draft's Type (mitcad#4618), on a command state: the choice Fixed Plane
// (the default) or Parting Line; a draft from a parting line opens in
// Parting Line, its Pull Direction from `pull` or else from `plane`; any
// other draft (one about fixed edges too, mitcad#4619) in Fixed Plane. A
// Parting Line draft writes Other Side, Flip and Tangent Chain
// only where set, and keeps the faces (hidden in the type) only where each
// edge of the parting line is an edge of one of them, all of the edges'
// body: an imported draft opened for edit keeps its faces, faces picked
// elsewhere are left to the model. Draft Sides in both types and Pull
// Direction's tooltip by the type (mitcad#4819).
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

  // Faces that each edge borders are kept (an imported draft opened for
  // edit), in their order.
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

} // namespace

int draftTypeTests() {
  failures = 0;
  choiceTests();
  openTests();
  writeTests();
  sidesTests();
  return failures;
}
MITCAD_UNIT_TEST(draftTypeTests);
