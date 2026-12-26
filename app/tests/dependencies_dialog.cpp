// SPDX-License-Identifier: MIT
// Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809): the rows in
// words without ids, what a selection item asks the dependencies of, and
// the read-only window on a source of the test's own: a failed fillet's
// parents through its extrusion and sketch to the lost projection and the
// master sketch, the highlight of the chosen row and its end when the
// window closes, Find in Browser, Find in Timeline and Edit on the chosen
// row, Show Dependencies of another object, What If's impact of a deletion
// and of an edit (a path never reads as built), a design that is computing,
// and nothing asked of the design but queries.
#include "UnitTests.hpp"

#include <cstdio>
#include <stdexcept>

#include <QComboBox>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

#include "browser/DependenciesDialog.hpp"
#include "framework/ModelBusy.hpp"

namespace {

int failures = 0;

void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "dependencies_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

QJsonObject feature(const char* uid, const char* name, const char* type) {
  return {{QStringLiteral("kind"), QStringLiteral("feature")},
          {QStringLiteral("uid"), QLatin1String(uid)},
          {QStringLiteral("name"), QLatin1String(name)},
          {QStringLiteral("type"), QLatin1String(type)},
          {QStringLiteral("status"), QStringLiteral("ok")}};
}

QJsonObject branch(const char* node, const char* reason, QJsonArray branches = {}, const char* state = "ok") {
  return {{QStringLiteral("node"), QLatin1String(node)},
          {QStringLiteral("reason"), QLatin1String(reason)},
          {QStringLiteral("state"), QLatin1String(state)},
          {QStringLiteral("branches"), branches}};
}

// The failed fillet's answer: Fillet1 (F6) from Extrude2 (F5), from
// Sketch2 (F4), whose projection of Extrude1 (F2) lost its source, from
// Sketch1 (F1) with the user parameter width.
QJsonObject filletAnswer() {
  QJsonObject fillet = feature("F6", "Fillet1", "fillet");
  fillet.insert(QStringLiteral("status"), QStringLiteral("error"));
  fillet.insert(QStringLiteral("message"), QStringLiteral("the fillet could not be made"));
  const QJsonObject nodes{
      {QStringLiteral("feature:F6"), fillet},
      {QStringLiteral("feature:F5"), feature("F5", "Extrude2", "extrude")},
      {QStringLiteral("feature:F4"), feature("F4", "Sketch2", "sketch")},
      {QStringLiteral("feature:F2"), feature("F2", "Extrude1", "extrude")},
      {QStringLiteral("feature:F1"), feature("F1", "Sketch1", "sketch")},
      {QStringLiteral("parameter:width"),
       QJsonObject{{QStringLiteral("kind"), QStringLiteral("parameter")},
                   {QStringLiteral("name"), QStringLiteral("width")},
                   {QStringLiteral("expression"), QStringLiteral("12 mm")}}},
  };
  const QJsonArray master{branch("parameter:width", "parameter")};
  const QJsonArray parents{branch(
      "feature:F5", "input",
      {branch("feature:F4", "profile",
              {branch("feature:F2", "projection", {branch("feature:F1", "profile", master)}, "lost")})})};
  return {{QStringLiteral("of"), QJsonArray{QStringLiteral("feature:F6")}},
          {QStringLiteral("placement"), QJsonValue()},
          {QStringLiteral("parents"), parents},
          {QStringLiteral("children"), QJsonArray()},
          {QStringLiteral("truncated"), false},
          {QStringLiteral("nodes"), nodes}};
}

// The master sketch's answer, with What If's impact when asked: Extrude1
// loses its input, Sketch2 is reached through it and fails in the held
// preview, Fillet1 fails now and the preview left it rolled back.
QJsonObject masterAnswer(const QString& impact) {
  QJsonObject fillet = feature("F6", "Fillet1", "fillet");
  fillet.insert(QStringLiteral("status"), QStringLiteral("error"));
  QJsonObject pocket = feature("F8", "Pocket", "extrude");
  pocket.insert(QStringLiteral("component_name"), QStringLiteral("Bracket"));
  const QJsonObject nodes{
      {QStringLiteral("feature:F1"), feature("F1", "Sketch1", "sketch")},
      {QStringLiteral("feature:F2"), feature("F2", "Extrude1", "extrude")},
      {QStringLiteral("feature:F4"), feature("F4", "Sketch2", "sketch")},
      {QStringLiteral("feature:F6"), fillet},
      {QStringLiteral("feature:F8"), pocket},
  };
  QJsonObject onFace = branch("feature:F8", "plane");
  onFace.insert(QStringLiteral("source_name"), QStringLiteral("Base:1"));
  QJsonObject answer{{QStringLiteral("of"), QJsonArray{QStringLiteral("feature:F1")}},
                     {QStringLiteral("placement"), QJsonValue()},
                     {QStringLiteral("children"),
                      QJsonArray{branch("feature:F2", "profile", {branch("feature:F4", "projection"), onFace})}},
                     {QStringLiteral("truncated"), false},
                     {QStringLiteral("nodes"), nodes}};
  if (!impact.isEmpty()) {
    const bool tried = impact == QStringLiteral("edit");
    QJsonObject lost{{QStringLiteral("node"), QStringLiteral("feature:F2")},
                     {QStringLiteral("depth"), 1},
                     {QStringLiteral("via"), QJsonArray()},
                     {QStringLiteral("loses_input"), !tried},
                     {QStringLiteral("failing_now"), false},
                     {QStringLiteral("trial"), tried ? QStringLiteral("ok") : QStringLiteral("not_tried")}};
    QJsonObject sketch{{QStringLiteral("node"), QStringLiteral("feature:F4")},
                       {QStringLiteral("depth"), 2},
                       {QStringLiteral("via"), QJsonArray{QStringLiteral("feature:F2")}},
                       {QStringLiteral("loses_input"), false},
                       {QStringLiteral("failing_now"), false},
                       {QStringLiteral("trial"), tried ? QStringLiteral("new_error") : QStringLiteral("not_tried")}};
    if (tried) {
      sketch.insert(QStringLiteral("message"), QStringLiteral("the projection's source is gone"));
    }
    QJsonObject failed{{QStringLiteral("node"), QStringLiteral("feature:F6")},
                       {QStringLiteral("depth"), 3},
                       {QStringLiteral("via"), QJsonArray{QStringLiteral("feature:F2"), QStringLiteral("feature:F4")}},
                       {QStringLiteral("loses_input"), false},
                       {QStringLiteral("failing_now"), true},
                       {QStringLiteral("trial"), tried ? QStringLiteral("unevaluated") : QStringLiteral("not_tried")}};
    answer.insert(QStringLiteral("impact"),
                  QJsonObject{{QStringLiteral("change"), impact},
                              {QStringLiteral("tried"), tried},
                              {QStringLiteral("items"), QJsonArray{lost, sketch, failed}},
                              {QStringLiteral("components"),
                               QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("C0")},
                                                      {QStringLiteral("name"), QStringLiteral("Design")}},
                                          QJsonObject{{QStringLiteral("uid"), QStringLiteral("C1")},
                                                      {QStringLiteral("name"), QStringLiteral("Bracket")}}}}});
  }
  return answer;
}

struct Source {
  mitcad::DependencySource source;
  int queries = 0;
  QJsonObject lastQuery;
  QStringList highlights; // each key highlighted; "" for an end
  QStringList browser;
  QStringList timeline;
  QStringList edits;
  bool busy = false;
};

void makeSource(Source& s) {
  s.source.query = [&s](const QJsonObject& query) -> QJsonObject {
    ++s.queries;
    s.lastQuery = query;
    if (s.busy) {
      throw mitcad::ModelBusy();
    }
    const QJsonObject of = query.value(QStringLiteral("of")).toObject();
    const QString impact = query.value(QStringLiteral("impact")).toString();
    if (of.value(QStringLiteral("feature")).toString() == QStringLiteral("F6")) {
      return filletAnswer();
    }
    return masterAnswer(impact);
  };
  s.source.highlight = [&s](const QString& key, const QJsonObject&) { s.highlights << key; };
  s.source.findInBrowser = [&s](const QString& key, const QJsonObject&) {
    s.browser << key;
    return true;
  };
  s.source.findInTimeline = [&s](const QString& key, const QJsonObject&) {
    s.timeline << key;
    return true;
  };
  s.source.edit = [&s](const QString& key, const QJsonObject&) { s.edits << key; };
}

void wordsTests() {
  using mitcad::dependencyEffectText;
  using mitcad::dependencyNodeText;
  using mitcad::dependencyReasonText;
  using mitcad::dependencyStateText;
  QJsonObject pocket = feature("F8", "Pocket", "extrude");
  pocket.insert(QStringLiteral("component_name"), QStringLiteral("Bracket"));
  CHECK(dependencyNodeText(pocket) == QStringLiteral("Pocket in Bracket"));
  pocket.insert(QStringLiteral("suppressed"), true);
  CHECK(dependencyNodeText(pocket) == QStringLiteral("Pocket in Bracket (suppressed)"));
  CHECK(dependencyNodeText({{QStringLiteral("kind"), QStringLiteral("parameter")},
                            {QStringLiteral("name"), QStringLiteral("spacing")},
                            {QStringLiteral("expression"), QStringLiteral("10 mm")}}) ==
        QStringLiteral("spacing = 10 mm"));
  CHECK(dependencyNodeText({{QStringLiteral("kind"), QStringLiteral("origin")},
                            {QStringLiteral("plane"), QStringLiteral("xz")},
                            {QStringLiteral("component_name"), QStringLiteral("Bracket")}}) ==
        QStringLiteral("XZ Plane of Bracket"));
  CHECK(dependencyNodeText({{QStringLiteral("kind"), QStringLiteral("link")},
                            {QStringLiteral("file"), QStringLiteral("part.mitcad")}}) ==
        QStringLiteral("Linked file part.mitcad"));
  CHECK(dependencyNodeText({{QStringLiteral("kind"), QStringLiteral("assembly")},
                            {QStringLiteral("file"), QStringLiteral("holder.mitcad")}}) ==
        QStringLiteral("Assembly around the design (holder.mitcad)"));
  // A missing source names no id.
  const QString missing = dependencyNodeText({{QStringLiteral("kind"), QStringLiteral("missing")},
                                              {QStringLiteral("uid"), QStringLiteral("F9")}});
  CHECK(missing == QStringLiteral("A feature the design no longer has"));
  CHECK(!missing.contains(QStringLiteral("F9")));

  QJsonObject plane = branch("feature:F8", "plane");
  CHECK(dependencyReasonText(plane) == QStringLiteral("Sketch plane"));
  plane.insert(QStringLiteral("source_name"), QStringLiteral("Base:1"));
  CHECK(dependencyReasonText(plane) == QStringLiteral("Sketch plane at Base:1"));
  QJsonObject parameter = branch("parameter:width", "parameter");
  parameter.insert(QStringLiteral("detail"), QStringLiteral("width"));
  CHECK(dependencyReasonText(parameter) == QStringLiteral("Parameter width"));
  CHECK(dependencyReasonText(branch("feature:J1", "positioning")) == QStringLiteral("Positions it"));
  CHECK(dependencyReasonText(branch("assembly:holder.mitcad", "assembly_projection")) ==
        QStringLiteral("Linked to the assembly"));

  QJsonObject failed = feature("F6", "Fillet1", "fillet");
  failed.insert(QStringLiteral("status"), QStringLiteral("error"));
  failed.insert(QStringLiteral("message"), QStringLiteral("the fillet could not be made"));
  CHECK(dependencyStateText(branch("feature:F2", "projection", {}, "lost"), {}) == QStringLiteral("Source is gone"));
  CHECK(dependencyStateText(branch("feature:F2", "projection", {}, "stale"), {}) ==
        QStringLiteral("No longer matches its source"));
  CHECK(dependencyStateText(branch("missing:F9", "input", {}, "broken"), {}) == QStringLiteral("Missing"));
  CHECK(dependencyStateText(branch("feature:F6", "input"), failed).startsWith(QStringLiteral("Fails: ")));
  CHECK(dependencyStateText(branch("feature:F2", "input"), feature("F2", "Extrude1", "extrude")).isEmpty());
  QJsonObject cycle = branch("feature:F4", "used_at");
  cycle.insert(QStringLiteral("cycle"), true);
  CHECK(dependencyStateText(cycle, {}) == QStringLiteral("Circular: leads back to an object above"));
  QJsonObject repeat = branch("feature:F2", "input");
  repeat.insert(QStringLiteral("repeat"), true);
  CHECK(dependencyStateText(repeat, {}) == QStringLiteral("Also listed above"));
  CHECK(dependencyStateText(branch("link:C1", "link"), {{QStringLiteral("kind"), QStringLiteral("link")},
                                                         {QStringLiteral("external"), true}}) ==
        QStringLiteral("External"));

  const auto item = [](bool loses, bool failing, const char* trial) {
    return QJsonObject{{QStringLiteral("loses_input"), loses},
                       {QStringLiteral("failing_now"), failing},
                       {QStringLiteral("trial"), QLatin1String(trial)}};
  };
  CHECK(dependencyEffectText(item(true, false, "not_tried")) == QStringLiteral("Loses an input"));
  CHECK(dependencyEffectText(item(false, false, "not_tried")) == QStringLiteral("May change"));
  CHECK(dependencyEffectText(item(false, true, "not_tried")) == QStringLiteral("Fails now"));
  CHECK(dependencyEffectText(item(false, false, "ok")) == QStringLiteral("Built in the preview"));
  // What the preview did not evaluate never reads as built.
  const QString unevaluated = dependencyEffectText(item(false, false, "unevaluated"));
  CHECK(unevaluated == QStringLiteral("Not evaluated in the preview"));
  CHECK(!unevaluated.contains(QStringLiteral("Built")));
  QJsonObject newError = item(false, false, "new_error");
  newError.insert(QStringLiteral("message"), QStringLiteral("the profile is open"));
  CHECK(dependencyEffectText(newError).startsWith(QStringLiteral("Fails with the change: ")));
}

void targetTests() {
  using mitcad::dependencyTarget;
  using mitcad::SelectionItem;
  using mitcad::SelectKind;
  const QJsonObject face =
      dependencyTarget(SelectionItem{SelectKind::Face, QStringLiteral("F2.b0"), QStringLiteral("F2:end(r1)"), QString()});
  CHECK(face == (QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}}));
  CHECK(dependencyTarget(SelectionItem{SelectKind::SketchCurve, QStringLiteral("F1"), QStringLiteral("c3"), QString()}) ==
        (QJsonObject{{QStringLiteral("feature"), QStringLiteral("F1")}}));
  CHECK(dependencyTarget(SelectionItem{SelectKind::Plane, QStringLiteral("F7"), QString(), QString()}) ==
        (QJsonObject{{QStringLiteral("feature"), QStringLiteral("F7")}}));
  CHECK(dependencyTarget(SelectionItem{SelectKind::Plane, QStringLiteral("xy"), QString(), QString()},
                         QStringLiteral("C1")) ==
        (QJsonObject{{QStringLiteral("origin"), QStringLiteral("xy")}, {QStringLiteral("component"), QStringLiteral("C1")}}));
  CHECK(dependencyTarget(SelectionItem{SelectKind::Component, QStringLiteral("C1"), QString(), QString(),
                                       QStringLiteral("O1/O3")}) ==
        (QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O1/O3")}}));
  CHECK(dependencyTarget(SelectionItem{SelectKind::Component, QStringLiteral("C0"), QString(), QString()}) ==
        (QJsonObject{{QStringLiteral("component"), QStringLiteral("C0")}}));
  // The origin's axes and point have no dependencies of their own.
  CHECK(dependencyTarget(SelectionItem{SelectKind::Axis, QStringLiteral("x"), QString(), QString()}).isEmpty());
  CHECK(dependencyTarget(SelectionItem{}).isEmpty());
}

void dialogTests() {
  Source s;
  makeSource(s);
  {
    // The failed fillet: its parents above it, nothing below.
    mitcad::DependenciesDialog dialog(s.source, {{QStringLiteral("feature"), QStringLiteral("F6")}});
    QTreeWidget* tree = dialog.tree();
    CHECK(tree->topLevelItemCount() == 3);
    if (tree->topLevelItemCount() != 3) {
      return;
    }
    CHECK(tree->topLevelItem(0)->text(0) == QStringLiteral("Made From (1)"));
    CHECK(tree->topLevelItem(1)->text(0) == QStringLiteral("Fillet1"));
    CHECK(tree->topLevelItem(1)->text(2).startsWith(QStringLiteral("Fails: ")));
    CHECK(tree->topLevelItem(2)->text(0) == QStringLiteral("Used By (0)"));
    // Through the extrusion and its sketch to the lost projection and the
    // master sketch.
    const QTreeWidgetItem* extrusion = tree->topLevelItem(0)->child(0);
    CHECK(extrusion != nullptr && extrusion->text(0) == QStringLiteral("Extrude2"));
    const QTreeWidgetItem* sketch = extrusion != nullptr ? extrusion->child(0) : nullptr;
    CHECK(sketch != nullptr && sketch->text(1) == QStringLiteral("Profile"));
    const QTreeWidgetItem* projected = sketch != nullptr ? sketch->child(0) : nullptr;
    CHECK(projected != nullptr && projected->text(0) == QStringLiteral("Extrude1"));
    CHECK(projected != nullptr && projected->text(1) == QStringLiteral("Projection"));
    CHECK(projected != nullptr && projected->text(2) == QStringLiteral("Source is gone"));
    const QTreeWidgetItem* master = projected != nullptr ? projected->child(0) : nullptr;
    CHECK(master != nullptr && master->text(0) == QStringLiteral("Sketch1"));
    CHECK(dialog.summary() == QStringLiteral("Fillet1 is made from 1 object(s) and used by 0."));
    // The selection is chosen and highlighted first.
    CHECK(dialog.chosenKey() == QStringLiteral("feature:F6"));
    CHECK(!s.highlights.isEmpty() && s.highlights.last() == QStringLiteral("feature:F6"));
    // Choosing a row highlights it; the buttons go to it.
    CHECK(dialog.chooseNode(QStringLiteral("feature:F4")));
    CHECK(s.highlights.last() == QStringLiteral("feature:F4"));
    dialog.findChosenInBrowser();
    dialog.findChosenInTimeline();
    CHECK(s.browser == QStringList{QStringLiteral("feature:F4")});
    CHECK(s.timeline == QStringList{QStringLiteral("feature:F4")});
    // Cancelled: the highlight ends with the window, nothing edited.
    dialog.reject();
    CHECK(s.highlights.last().isEmpty());
    CHECK(dialog.editKey().isEmpty());
  }
  {
    // Show Dependencies of the chosen row: the master sketch's, asked by
    // its node.
    mitcad::DependenciesDialog dialog(s.source, {{QStringLiteral("feature"), QStringLiteral("F6")}});
    CHECK(dialog.chooseNode(QStringLiteral("feature:F1")));
    dialog.showChosen();
    CHECK(s.lastQuery.value(QStringLiteral("of")).toObject() ==
          (QJsonObject{{QStringLiteral("node"), QStringLiteral("feature:F1")}}));
    QTreeWidget* tree = dialog.tree();
    CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(1)->text(0) == QStringLiteral("Sketch1"));
    CHECK(tree->topLevelItem(2)->text(0) == QStringLiteral("Used By (1)"));
    const QTreeWidgetItem* pocket = tree->topLevelItem(2)->child(0)->child(1);
    CHECK(pocket != nullptr && pocket->text(0) == QStringLiteral("Pocket in Bracket"));
    CHECK(pocket != nullptr && pocket->text(1) == QStringLiteral("Sketch plane at Base:1"));

    // What If: a deletion's impact, then an edit's with a held preview.
    QTreeWidget* impact = dialog.impactList();
    CHECK(impact->isHidden());
    dialog.setImpact(2);
    CHECK(s.lastQuery.value(QStringLiteral("impact")).toString() == QStringLiteral("delete"));
    CHECK(!impact->isHidden() && impact->topLevelItemCount() == 3);
    if (impact->topLevelItemCount() == 3) {
      CHECK(impact->topLevelItem(0)->text(1) == QStringLiteral("Loses an input"));
      CHECK(impact->topLevelItem(0)->text(2) == QStringLiteral("Directly"));
      CHECK(impact->topLevelItem(1)->text(1) == QStringLiteral("May change"));
      CHECK(impact->topLevelItem(2)->text(1) == QStringLiteral("Fails now"));
      CHECK(impact->topLevelItem(2)->text(2) == QStringLiteral("Extrude1 › Sketch2"));
    }
    auto* impactSummary = dialog.findChild<QLabel*>(QStringLiteral("dependenciesImpactSummary"));
    CHECK(impactSummary != nullptr &&
          impactSummary->text().startsWith(QStringLiteral("Deleting it affects 3 object(s) in Design, Bracket.")));
    dialog.setImpact(1);
    CHECK(s.lastQuery.value(QStringLiteral("impact")).toString() == QStringLiteral("edit"));
    if (impact->topLevelItemCount() == 3) {
      CHECK(impact->topLevelItem(0)->text(1) == QStringLiteral("Built in the preview"));
      CHECK(impact->topLevelItem(1)->text(1).startsWith(QStringLiteral("Fails with the change: ")));
      // Failing now and not evaluated by the preview: never built.
      CHECK(impact->topLevelItem(2)->text(1) == QStringLiteral("Fails now; Not evaluated in the preview"));
    }
    CHECK(impactSummary != nullptr && impactSummary->text().contains(QStringLiteral("fails 1 of them")));
    // Choosing an affected row chooses and highlights its object.
    impact->setCurrentItem(impact->topLevelItem(1));
    CHECK(dialog.chosenKey() == QStringLiteral("feature:F4"));
    CHECK(s.highlights.last() == QStringLiteral("feature:F4"));
    dialog.setImpact(0);
    CHECK(impact->isHidden());
    // Edit: the window closes, the highlight ends, the edit is asked for.
    dialog.editChosen();
    CHECK(dialog.editKey() == QStringLiteral("feature:F4"));
    CHECK(s.highlights.last().isEmpty());
  }
  {
    // A design that is computing: said in words, no rows.
    s.busy = true;
    mitcad::DependenciesDialog dialog(s.source, {{QStringLiteral("feature"), QStringLiteral("F6")}});
    CHECK(dialog.tree()->topLevelItemCount() == 0);
    CHECK(dialog.summary().startsWith(QStringLiteral("Could not list the dependencies")));
    s.busy = false;
  }
  // Only queries: nothing edited without Edit.
  CHECK(s.queries > 0);
  CHECK(s.edits.isEmpty());
}

// Extrude1 (F2) from Sketch1 (F1), used by Fillet1 (F3) and, while
// `fillet2`, by Fillet2 (F4).
QJsonObject extrudeAnswer(bool fillet2) {
  QJsonObject nodes{
      {QStringLiteral("feature:F1"), feature("F1", "Sketch1", "sketch")},
      {QStringLiteral("feature:F2"), feature("F2", "Extrude1", "extrude")},
      {QStringLiteral("feature:F3"), feature("F3", "Fillet1", "fillet")},
  };
  QJsonArray children{branch("feature:F3", "input")};
  if (fillet2) {
    nodes.insert(QStringLiteral("feature:F4"), feature("F4", "Fillet2", "fillet"));
    children.append(branch("feature:F4", "input"));
  }
  return {{QStringLiteral("of"), QJsonArray{QStringLiteral("feature:F2")}},
          {QStringLiteral("placement"), QJsonValue()},
          {QStringLiteral("parents"), QJsonArray{branch("feature:F1", "profile")}},
          {QStringLiteral("children"), children},
          {QStringLiteral("truncated"), false},
          {QStringLiteral("nodes"), nodes}};
}

bool listsNode(QTreeWidget* tree, const QString& key) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if ((*it)->data(0, Qt::UserRole).toString() == key) {
      return true;
    }
  }
  return false;
}

// The design changed while the window is open (mitcad#5799): an Undo that
// takes the chosen row's object away leaves no row of it and no highlight
// of it; a recompute keeps the chosen row; an Undo that takes the shown
// object away says so, with no rows and no highlight.
void designChangeTests() {
  bool fillet2 = true;
  bool extrude = true;
  QStringList highlights;
  mitcad::DependencySource source;
  source.query = [&fillet2, &extrude](const QJsonObject&) -> QJsonObject {
    if (!extrude) {
      throw std::runtime_error("feature F2 does not exist");
    }
    return extrudeAnswer(fillet2);
  };
  source.highlight = [&highlights](const QString& key, const QJsonObject&) { highlights << key; };
  mitcad::DependenciesDialog dialog(source, {{QStringLiteral("feature"), QStringLiteral("F2")}});
  QTreeWidget* tree = dialog.tree();
  CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(2)->text(0) == QStringLiteral("Used By (2)"));
  CHECK(dialog.chooseNode(QStringLiteral("feature:F4")));
  CHECK(!highlights.isEmpty() && highlights.last() == QStringLiteral("feature:F4"));

  // Undo: Fillet2 is gone. Its row and its highlight go; Extrude1 is chosen.
  fillet2 = false;
  highlights.clear();
  dialog.designChanged();
  CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(2)->text(0) == QStringLiteral("Used By (1)"));
  CHECK(!listsNode(tree, QStringLiteral("feature:F4")));
  CHECK(listsNode(tree, QStringLiteral("feature:F3")));
  CHECK(dialog.chosenKey() == QStringLiteral("feature:F2"));
  CHECK(highlights == (QStringList{QString(), QStringLiteral("feature:F2")}));

  // A recompute: nothing gone, the chosen row stays chosen and highlighted.
  CHECK(dialog.chooseNode(QStringLiteral("feature:F3")));
  dialog.designChanged();
  CHECK(dialog.chosenKey() == QStringLiteral("feature:F3"));
  CHECK(!highlights.isEmpty() && highlights.last() == QStringLiteral("feature:F3"));
  CHECK(dialog.summary() == QStringLiteral("Extrude1 is made from 1 object(s) and used by 1."));

  // Undo again: Extrude1 itself is gone. Said in words, no rows, no
  // highlight; still so after another change.
  extrude = false;
  dialog.designChanged();
  CHECK(tree->topLevelItemCount() == 0);
  CHECK(dialog.chosenKey().isEmpty());
  CHECK(!highlights.isEmpty() && highlights.last().isEmpty());
  CHECK(dialog.summary() == QStringLiteral("Extrude1 is no longer in the design."));
  dialog.designChanged();
  CHECK(dialog.summary() == QStringLiteral("Extrude1 is no longer in the design."));

  // Redo: it is back, with its rows.
  extrude = true;
  dialog.designChanged();
  CHECK(tree->topLevelItemCount() == 3 && dialog.chosenKey() == QStringLiteral("feature:F2"));
  CHECK(highlights.last() == QStringLiteral("feature:F2"));
  dialog.reject();
  CHECK(highlights.last().isEmpty());
}

int dependenciesDialogTests() {
  wordsTests();
  targetTests();
  dialogTests();
  designChangeTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(dependenciesDialogTests);
