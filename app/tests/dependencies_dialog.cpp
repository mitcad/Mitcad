// SPDX-License-Identifier: MIT
// Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809): the rows in
// words without ids, what a selection item asks the dependencies of, and
// the read-only window on a source of the test's own: a failed fillet's
// parents through its extrusion and sketch to the lost projection and the
// master sketch, the highlight of the chosen row and its end when the
// window closes, Find in Browser, Find in Timeline and Edit on the chosen
// row, Show Dependencies of another object, What If's impact of a deletion
// and of an edit (a path never reads as built), a design that is computing,
// and nothing asked of the design but queries. Opened beside the view
// (mitcad#6964): not modal, Fit and its keys on the chosen row, Edit once
// it has closed, gone with its design's page. Each button's tooltip on a
// row where it is enabled and on those where it is not (mitcad#7124). What a
// row's dependency uses of its object (mitcad#7005): the geometry each row
// passes to the highlight, the view framed when a row is chosen and only
// then, and the points it is framed by.
#include "UnitTests.hpp"

#include <cstddef>
#include <cstdio>
#include <stdexcept>
#include <vector>

#include <Bnd_Box.hxx>
#include <gp_Pnt.hxx>

#include <QAccessible>
#include <QApplication>
#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QList>
#include <QPointer>
#include <QPushButton>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QWidget>

#include "browser/DependenciesDialog.hpp"
#include "framework/ModelBusy.hpp"
#include "view/FramedCorners.hpp"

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
  int framed = 0;         // how often the view was framed
  QStringList browser;
  QStringList timeline;
  QStringList edits;
  QStringList fits;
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
  s.source.highlight = [&s](const mitcad::DependencyRow& row) {
    s.highlights << row.key;
    return mitcad::ShownGeometry{};
  };
  s.source.frame = [&s] {
    ++s.framed;
    return QStringLiteral("zoom");
  };
  s.source.findInBrowser = [&s](const QString& key, const QJsonObject&) {
    s.browser << key;
    return true;
  };
  s.source.findInTimeline = [&s](const QString& key, const QJsonObject&) {
    s.timeline << key;
    return true;
  };
  s.source.edit = [&s](const QString& key, const QJsonObject&) { s.edits << key; };
  // Every feature has a shape in the view; a parameter has none.
  s.source.canFit = [](const QString&, const QJsonObject& node) {
    return node.value(QStringLiteral("kind")).toString() == QStringLiteral("feature");
  };
  s.source.fit = [&s](const QString& key, const QJsonObject&) {
    s.fits << key;
    return true;
  };
  s.source.fitKeys = [] {
    return QList<QKeySequence>{QKeySequence(Qt::CTRL | Qt::Key_0), QKeySequence(Qt::Key_F6)};
  };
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
    CHECK(s.framed == 0); // opening the window moves no camera
    // Choosing a row highlights it and frames it; the buttons go to it.
    CHECK(dialog.chooseNode(QStringLiteral("feature:F4")));
    CHECK(s.highlights.last() == QStringLiteral("feature:F4"));
    CHECK(s.framed == 1);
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
QJsonObject extrudeAnswer(bool fillet2, const char* name = "Extrude1") {
  QJsonObject nodes{
      {QStringLiteral("feature:F1"), feature("F1", "Sketch1", "sketch")},
      {QStringLiteral("feature:F2"), feature("F2", name, "extrude")},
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
  const char* name = "Extrude1";
  QStringList highlights;
  mitcad::DependencySource source;
  source.query = [&fillet2, &extrude, &name](const QJsonObject&) -> QJsonObject {
    if (!extrude) {
      throw std::runtime_error("feature F2 does not exist");
    }
    return extrudeAnswer(fillet2, name);
  };
  source.highlight = [&highlights](const mitcad::DependencyRow& row) {
    highlights << row.key;
    return mitcad::ShownGeometry{};
  };
  mitcad::DependenciesDialog dialog(source, {{QStringLiteral("feature"), QStringLiteral("F2")}});
  QTreeWidget* tree = dialog.tree();
  CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(2)->text(0) == QStringLiteral("Used By (2)"));
  CHECK(dialog.chooseNode(QStringLiteral("feature:F4")));
  CHECK(!highlights.isEmpty() && highlights.last() == QStringLiteral("feature:F4"));
  // The title names the object the window was opened for, not the chosen
  // row, and follows its rename (mitcad#7662).
  CHECK(dialog.windowTitle() == QStringLiteral("Dependencies of Extrude1"));
  name = "Base";
  dialog.designChanged();
  CHECK(dialog.windowTitle() == QStringLiteral("Dependencies of Base"));
  CHECK(dialog.chosenKey() == QStringLiteral("feature:F4"));
  name = "Extrude1";
  dialog.designChanged();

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
  CHECK(dialog.windowTitle() == QStringLiteral("Dependencies of Extrude1"));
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

QJsonObject usedFace(const char* body, const char* name, const char* source) {
  return {{QStringLiteral("kind"), QStringLiteral("face")},
          {QStringLiteral("body"), QLatin1String(body)},
          {QStringLiteral("name"), QLatin1String(name)},
          {QStringLiteral("source"), QLatin1String(source)}};
}

QJsonObject usingBranch(const char* node, const char* reason, const char* usedBy, const QJsonArray& geometry,
                        const QJsonArray& branches = {}) {
  QJsonObject row = branch(node, reason, branches);
  row.insert(QStringLiteral("used_by"), QLatin1String(usedBy));
  row.insert(QStringLiteral("geometry"), geometry);
  return row;
}

// An assembly (mitcad#7005): Constraint1 (F5) holds a face of the Base (F2)
// in Bracket:1 to a face of the Base (F4) in Holder:1, and is used by
// Constraint2 (F6), which holds another face of the first Base; F2 is made
// from a sketch (F1) as a profile, which names no geometry.
QJsonObject constraintAnswer() {
  const QJsonObject nodes{
      {QStringLiteral("feature:F1"), feature("F1", "Sketch1", "sketch")},
      {QStringLiteral("feature:F2"), feature("F2", "Base", "base")},
      {QStringLiteral("feature:F4"), feature("F4", "Base", "base")},
      {QStringLiteral("feature:F5"), feature("F5", "Constraint1", "constraint_set")},
      {QStringLiteral("feature:F6"), feature("F6", "Constraint2", "constraint_set")},
  };
  const QJsonArray profile{branch("feature:F1", "profile")};
  return {{QStringLiteral("of"), QJsonArray{QStringLiteral("feature:F5")}},
          {QStringLiteral("placement"), QJsonValue()},
          {QStringLiteral("parents"),
           QJsonArray{usingBranch("feature:F2", "input", "F5", {usedFace("F2.b0", "F2:import(1)", "O1")}, profile),
                      usingBranch("feature:F4", "input", "F5", {usedFace("F4.b0", "F4:import(6)", "O2")}),
                      branch("feature:F6", "positioning",
                             {usingBranch("feature:F2", "input", "F6", {usedFace("F2.b0", "F2:import(3)", "O1")})})}},
          {QStringLiteral("children"), QJsonArray()},
          {QStringLiteral("truncated"), false},
          {QStringLiteral("nodes"), nodes}};
}

// What the dependency uses (mitcad#7005): each input row of a constraint
// highlights its own faces, where they were picked, as the feature that uses
// them; the same object under two constraints is two highlights; a row that
// names no geometry (a profile) and the shown object highlight the object.
// The view is framed when a row is chosen, not when the rows are listed anew,
// and the row chosen stays that one, not the first of its object.
void usedGeometryTests() {
  std::vector<mitcad::DependencyRow> rows; // each highlight; an empty key for an end
  int framed = 0;
  mitcad::DependencySource source;
  source.query = [](const QJsonObject&) { return constraintAnswer(); };
  source.highlight = [&rows](const mitcad::DependencyRow& row) {
    rows.push_back(row);
    return mitcad::ShownGeometry{row.geometry.isEmpty() ? 0 : 1, 0};
  };
  source.frame = [&framed] {
    ++framed;
    return QStringLiteral("zoom");
  };
  mitcad::DependenciesDialog dialog(source, {{QStringLiteral("feature"), QStringLiteral("F5")}});
  QTreeWidget* tree = dialog.tree();
  CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(0)->childCount() == 3);
  if (tree->topLevelItemCount() != 3 || tree->topLevelItem(0)->childCount() != 3) {
    return;
  }
  CHECK(!rows.empty() && rows.back().key == QStringLiteral("feature:F5") && rows.back().geometry.isEmpty());
  CHECK(framed == 0);

  QTreeWidgetItem* first = tree->topLevelItem(0)->child(0);
  QTreeWidgetItem* second = tree->topLevelItem(0)->child(1);
  QTreeWidgetItem* again = tree->topLevelItem(0)->child(2)->child(0);
  // The rows read as they did: no occurrence is added to the reason.
  CHECK(first->text(0) == QStringLiteral("Base") && first->text(1) == second->text(1));
  tree->setCurrentItem(first);
  CHECK(rows.back().key == QStringLiteral("feature:F2") && rows.back().usedBy == QStringLiteral("F5"));
  CHECK(rows.back().geometry == (QJsonArray{usedFace("F2.b0", "F2:import(1)", "O1")}));
  CHECK(framed == 1);
  tree->setCurrentItem(second);
  CHECK(rows.back().key == QStringLiteral("feature:F4") && rows.back().usedBy == QStringLiteral("F5"));
  CHECK(rows.back().geometry == (QJsonArray{usedFace("F4.b0", "F4:import(6)", "O2")}));
  CHECK(framed == 2);

  // The first Base again, under the other constraint: its other face, the
  // highlight before it ended first.
  tree->setCurrentItem(first);
  const std::size_t before = rows.size();
  tree->setCurrentItem(again);
  CHECK(rows.size() == before + 2 && rows[before].key.isEmpty());
  CHECK(rows.back().key == QStringLiteral("feature:F2") && rows.back().usedBy == QStringLiteral("F6"));
  CHECK(rows.back().geometry == (QJsonArray{usedFace("F2.b0", "F2:import(3)", "O1")}));
  CHECK(framed == 4);

  // The design recomputed: the same row, not the Base's first; the camera
  // stays where it is.
  dialog.designChanged();
  CHECK(rows.back().usedBy == QStringLiteral("F6"));
  CHECK(rows.back().geometry == (QJsonArray{usedFace("F2.b0", "F2:import(3)", "O1")}));
  CHECK(framed == 4);

  // A profile names no geometry: the sketch as a whole.
  tree->setCurrentItem(tree->topLevelItem(0)->child(0)->child(0));
  CHECK(rows.back().key == QStringLiteral("feature:F1") && rows.back().geometry.isEmpty());
  CHECK(framed == 5);
  // A group's row: nothing highlighted, nothing framed.
  tree->setCurrentItem(tree->topLevelItem(0));
  CHECK(rows.back().key.isEmpty() && framed == 5);
  // Closed with geometry highlighted: the highlight ends.
  tree->setCurrentItem(tree->topLevelItem(0)->child(1));
  CHECK(rows.back().geometry.size() == 1);
  dialog.reject();
  CHECK(rows.back().key.isEmpty() && rows.back().geometry.isEmpty());
}

// The points the view is framed by (mitcad#7005).
void framedCornersTests() {
  using mitcad::framedCorners;
  CHECK(framedCorners(Bnd_Box()).empty()); // nothing shown: the camera stays
  Bnd_Box point;
  point.Add(gp_Pnt(3.0, 4.0, 5.0));
  const std::vector<gp_Pnt> middle = framedCorners(point);
  CHECK(middle.size() == 1 && middle.front().Distance(gp_Pnt(3.0, 4.0, 5.0)) < 1e-9);
  // An edge along Z: as long as it is, a tenth of that across.
  Bnd_Box edge;
  edge.Add(gp_Pnt(10.0, 0.0, 0.0));
  edge.Add(gp_Pnt(10.0, 0.0, 40.0));
  const std::vector<gp_Pnt> across = framedCorners(edge);
  CHECK(across.size() == 8);
  if (across.size() == 8) {
    CHECK(across.front().Distance(gp_Pnt(8.0, -2.0, 0.0)) < 1e-9);
    CHECK(across.back().Distance(gp_Pnt(12.0, 2.0, 40.0)) < 1e-9);
  }
  // A box that has a size each way keeps its corners.
  Bnd_Box solid;
  solid.Add(gp_Pnt(0.0, 0.0, 0.0));
  solid.Add(gp_Pnt(20.0, 30.0, 40.0));
  const std::vector<gp_Pnt> corners = framedCorners(solid);
  CHECK(corners.size() == 8 && corners.front().Distance(gp_Pnt(0.0, 0.0, 0.0)) < 1e-9 &&
        corners.back().Distance(gp_Pnt(20.0, 30.0, 40.0)) < 1e-9);
}

// A key as the platform gives it to the focused widget: offered before any
// shortcut, then pressed. Whether the offer was taken.
bool pressKey(QWidget* focused, Qt::Key key, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QKeyEvent offer(QEvent::ShortcutOverride, key, modifiers);
  offer.ignore();
  QCoreApplication::sendEvent(focused, &offer);
  QKeyEvent press(QEvent::KeyPress, key, modifiers);
  QCoreApplication::sendEvent(focused, &press);
  return offer.isAccepted();
}

void deleteClosed() { QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete); }

// Beside the view (mitcad#6964): openDependencies returns at once with a
// window that blocks no other one; Fit and its keys frame the chosen row's
// object and do nothing on a row without one; Edit runs once the window
// has closed; the window goes with its design's page.
void besideTheViewTests() {
  using mitcad::DependenciesDialog;
  using mitcad::openDependencies;
  Source s;
  makeSource(s);
  const QJsonObject fillet{{QStringLiteral("feature"), QStringLiteral("F6")}};
  auto* page = new QWidget;
  CHECK(openDependencies(page, s.source, {}) == nullptr);
  CHECK(openDependencies(page, mitcad::DependencySource{}, fillet) == nullptr);

  QPointer<DependenciesDialog> dialog = openDependencies(page, s.source, fillet);
  CHECK(!dialog.isNull());
  if (dialog.isNull()) {
    delete page;
    return;
  }
  CHECK(dialog->isVisible() && !dialog->isModal());
  CHECK(QApplication::activeModalWidget() == nullptr);
  auto* fit = dialog->findChild<QPushButton*>(QStringLiteral("dependenciesFit"));
  CHECK(fit != nullptr && fit->text() == QStringLiteral("Fit") && fit->isEnabled());
  if (fit == nullptr) {
    delete page;
    return;
  }
  // The button, then each of View › Fit's keys, taken before any shortcut.
  CHECK(dialog->chooseNode(QStringLiteral("feature:F4")));
  fit->click();
  CHECK(s.fits == QStringList{QStringLiteral("feature:F4")});
  CHECK(pressKey(dialog->tree(), Qt::Key_F6));
  CHECK(pressKey(dialog->tree(), Qt::Key_0, Qt::ControlModifier));
  CHECK(s.fits.size() == 3 && s.fits.last() == QStringLiteral("feature:F4"));
  CHECK(!pressKey(dialog->tree(), Qt::Key_F7));
  CHECK(s.fits.size() == 3);
  // The row stays chosen and highlighted.
  CHECK(dialog->chosenKey() == QStringLiteral("feature:F4"));
  CHECK(s.highlights.last() == QStringLiteral("feature:F4"));
  // A parameter has nothing to show: disabled, its keys do nothing.
  CHECK(dialog->chooseNode(QStringLiteral("parameter:width")));
  CHECK(!fit->isEnabled());
  CHECK(pressKey(dialog->tree(), Qt::Key_F6));
  dialog->fitChosen();
  CHECK(s.fits.size() == 3);
  // Another object in the same window; Fit on it.
  dialog->showOf({{QStringLiteral("feature"), QStringLiteral("F1")}});
  CHECK(fit->isEnabled());
  fit->click();
  CHECK(s.fits.size() == 4 && s.fits.last() == QStringLiteral("feature:F1"));

  // Edit: once, after the highlight ended, and the window is deleted.
  CHECK(dialog->chooseNode(QStringLiteral("feature:F2")));
  CHECK(s.edits.isEmpty());
  dialog->editChosen();
  CHECK(s.edits == QStringList{QStringLiteral("feature:F2")});
  CHECK(s.highlights.last().isEmpty());
  CHECK(dialog.isNull() || !dialog->isVisible());
  deleteClosed();
  CHECK(dialog.isNull());

  // Closed without Edit: nothing edited.
  dialog = openDependencies(page, s.source, fillet);
  CHECK(!dialog.isNull() && s.highlights.last() == QStringLiteral("feature:F6"));
  if (!dialog.isNull()) {
    dialog->close();
  }
  CHECK(s.highlights.last().isEmpty());
  deleteClosed();
  CHECK(dialog.isNull());
  CHECK(s.edits.size() == 1);

  // Its design's page goes: the window with it, and it calls nothing of a
  // window that is being destroyed.
  dialog = openDependencies(page, s.source, fillet);
  const qsizetype highlights = s.highlights.size();
  delete page;
  CHECK(dialog.isNull());
  CHECK(s.highlights.size() == highlights);
}

// The design is worked on beside the window (mitcad#6964): each change
// lists the rows again, and a branch the user opened stays open.
void openBranchTests() {
  Source s;
  makeSource(s);
  mitcad::DependenciesDialog dialog(s.source, {{QStringLiteral("feature"), QStringLiteral("F6")}});
  QTreeWidget* tree = dialog.tree();
  CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(0)->childCount() == 1);
  if (tree->topLevelItemCount() != 3 || tree->topLevelItem(0)->childCount() != 1) {
    return;
  }
  CHECK(!tree->topLevelItem(0)->child(0)->isExpanded());
  tree->topLevelItem(0)->child(0)->setExpanded(true);
  dialog.designChanged();
  CHECK(tree->topLevelItemCount() == 3 && tree->topLevelItem(0)->childCount() == 1);
  if (tree->topLevelItemCount() == 3 && tree->topLevelItem(0)->childCount() == 1) {
    QTreeWidgetItem* extrusion = tree->topLevelItem(0)->child(0);
    CHECK(extrusion->isExpanded());
    CHECK(extrusion->childCount() == 1 && !extrusion->child(0)->isExpanded());
  }
  dialog.reject();
}

// The dialog's button of that label.
QPushButton* buttonOf(const mitcad::DependenciesDialog& dialog, const char* label) {
  for (QPushButton* button : dialog.findChildren<QPushButton*>()) {
    if (button->text() == QLatin1String(label)) {
      return button;
    }
  }
  return nullptr;
}

// Whether the button is as `enabled` and its tooltip `tip`, which a screen
// reader gets as its description.
bool says(const mitcad::DependenciesDialog& dialog, const char* label, bool enabled, const char* tip) {
  QPushButton* button = buttonOf(dialog, label);
  if (button == nullptr) {
    std::fprintf(stderr, "no button %s\n", label);
    return false;
  }
  QAccessibleInterface* read = QAccessible::queryAccessibleInterface(button);
  const QString described = read != nullptr ? read->text(QAccessible::Description) : QString();
  const bool as = button->isEnabledTo(&dialog) == enabled && button->toolTip() == QString::fromUtf8(tip) &&
                  described == button->toolTip();
  if (!as) {
    std::fprintf(stderr, "%s: %s, tooltip \"%s\", description \"%s\"\n", label,
                 button->isEnabledTo(&dialog) ? "enabled" : "disabled", qUtf8Printable(button->toolTip()),
                 qUtf8Printable(described));
  }
  return as;
}

// What the buttons say (mitcad#7124): enabled, what they do; disabled, why,
// for each kind of row that disables them.
void disabledReasonTests() {
  const auto node = [](const char* kind) { return QJsonObject{{QStringLiteral("kind"), QLatin1String(kind)}}; };
  QJsonObject answer{{QStringLiteral("of"), QJsonArray{QStringLiteral("feature:F2")}},
                     {QStringLiteral("placement"), QJsonValue()},
                     {QStringLiteral("parents"),
                      QJsonArray{branch("feature:F1", "profile"), branch("parameter:width", "parameter"),
                                 branch("origin:C0:xy", "plane"), branch("link:C1", "link"),
                                 branch("missing:F9", "input")}},
                     {QStringLiteral("children"), QJsonArray{branch("component:C1", "placement")}},
                     {QStringLiteral("truncated"), false}};
  QJsonObject suppressed = feature("F1", "Sketch1", "sketch");
  suppressed.insert(QStringLiteral("suppressed"), true);
  const QJsonObject nodes{
      {QStringLiteral("feature:F2"), feature("F2", "Extrude1", "extrude")},
      {QStringLiteral("feature:F1"), suppressed},
      {QStringLiteral("parameter:width"), node("parameter")},
      {QStringLiteral("origin:C0:xy"), node("origin")},
      {QStringLiteral("link:C1"), node("link")},
      {QStringLiteral("missing:F9"), node("missing")},
      {QStringLiteral("component:C1"), node("component")},
  };
  answer.insert(QStringLiteral("nodes"), nodes);
  Source s;
  makeSource(s);
  bool gone = false;
  bool drawing = false;
  s.source.query = [&answer, &gone](const QJsonObject&) -> QJsonObject {
    if (gone) {
      throw std::runtime_error("feature F2 does not exist");
    }
    return answer;
  };
  s.source.canFit = [&drawing](const QString&, const QJsonObject& of) {
    const QString kind = of.value(QStringLiteral("kind")).toString();
    const bool shown = kind == QStringLiteral("component") || kind == QStringLiteral("origin") ||
                       (kind == QStringLiteral("feature") && !of.value(QStringLiteral("suppressed")).toBool());
    return !drawing && shown;
  };
  s.source.drawingOpen = [&drawing] { return drawing; };
  s.source.fitKeys = [] { return QList<QKeySequence>{QKeySequence(Qt::Key_F6)}; };
  const QJsonObject extrude{{QStringLiteral("feature"), QStringLiteral("F2")}};
  mitcad::DependenciesDialog dialog(s.source, extrude);
  const char* const show = "Show what the chosen object is made from and what is made from it";
  const char* const fit = "Fit the view to the chosen object (F6)";
  const char* const edit = "Close this window and edit the chosen feature";

  // A feature in the view: all of them enabled.
  CHECK(dialog.chosenKey() == QStringLiteral("feature:F2"));
  CHECK(says(dialog, "Show Dependencies", true, show));
  CHECK(says(dialog, "Fit", true, fit));
  CHECK(says(dialog, "Find in Browser", true, ""));
  CHECK(says(dialog, "Find in Timeline", true, ""));
  CHECK(says(dialog, "Edit", true, edit));

  // A suppressed one: only Fit has nothing to go to.
  CHECK(dialog.chooseNode(QStringLiteral("feature:F1")));
  CHECK(says(dialog, "Fit", false, "Fit: the chosen object has nothing in the view"));
  CHECK(says(dialog, "Find in Browser", true, ""));
  CHECK(says(dialog, "Find in Timeline", true, ""));
  CHECK(says(dialog, "Edit", true, edit));

  // A parameter and a linked file: nothing in the view, no features.
  for (const char* key : {"parameter:width", "link:C1"}) {
    CHECK(dialog.chooseNode(QLatin1String(key)));
    CHECK(says(dialog, "Show Dependencies", true, show));
    CHECK(says(dialog, "Fit", false, "Fit: the chosen object has nothing in the view"));
    CHECK(says(dialog, "Find in Browser", false,
               "Find in Browser: the chosen object is not a feature or a component"));
    CHECK(says(dialog, "Find in Timeline", false, "Find in Timeline: the chosen object is not a feature"));
    CHECK(says(dialog, "Edit", false, "Edit: the chosen object is not a feature"));
  }

  // An origin plane is in the view, a component in the Browser too.
  CHECK(dialog.chooseNode(QStringLiteral("origin:C0:xy")));
  CHECK(says(dialog, "Fit", true, fit));
  CHECK(says(dialog, "Find in Browser", false, "Find in Browser: the chosen object is not a feature or a component"));
  CHECK(dialog.chooseNode(QStringLiteral("component:C1")));
  CHECK(says(dialog, "Fit", true, fit));
  CHECK(says(dialog, "Find in Browser", true, ""));
  CHECK(says(dialog, "Find in Timeline", false, "Find in Timeline: the chosen object is not a feature"));
  CHECK(says(dialog, "Edit", false, "Edit: the chosen object is not a feature"));

  // "A feature the design no longer has" is not told that it is no feature.
  CHECK(dialog.chooseNode(QStringLiteral("missing:F9")));
  CHECK(says(dialog, "Fit", false, "Fit: the design no longer has the chosen feature"));
  CHECK(says(dialog, "Find in Browser", false, "Find in Browser: the design no longer has the chosen feature"));
  CHECK(says(dialog, "Find in Timeline", false, "Find in Timeline: the design no longer has the chosen feature"));
  CHECK(says(dialog, "Edit", false, "Edit: the design no longer has the chosen feature"));

  // A drawing over the view holds Fit back for an object the view has; once
  // it is closed the window asks again as it is activated.
  drawing = true;
  CHECK(dialog.chooseNode(QStringLiteral("feature:F2")));
  CHECK(says(dialog, "Fit", false, "Fit: a drawing covers the 3D view"));
  CHECK(says(dialog, "Edit", true, edit));
  drawing = false;
  QEvent activated(QEvent::WindowActivate);
  QCoreApplication::sendEvent(&dialog, &activated);
  CHECK(says(dialog, "Fit", true, fit));

  // No object chosen: a group's row, then no rows at all.
  const auto noObject = [&dialog] {
    CHECK(dialog.chosenKey().isEmpty());
    CHECK(says(dialog, "Show Dependencies", false, "Show Dependencies: no object is chosen"));
    CHECK(says(dialog, "Fit", false, "Fit: no object is chosen"));
    CHECK(says(dialog, "Find in Browser", false, "Find in Browser: no object is chosen"));
    CHECK(says(dialog, "Find in Timeline", false, "Find in Timeline: no object is chosen"));
    CHECK(says(dialog, "Edit", false, "Edit: no object is chosen"));
  };
  dialog.tree()->setCurrentItem(dialog.tree()->topLevelItem(0));
  noObject();
  gone = true;
  dialog.designChanged();
  CHECK(dialog.tree()->topLevelItemCount() == 0);
  noObject();
  dialog.reject();

  // Opened without the buttons' actions: nothing untrue of the object.
  mitcad::DependencySource bare;
  bare.query = [&answer](const QJsonObject&) { return answer; };
  mitcad::DependenciesDialog without(bare, extrude);
  CHECK(says(without, "Fit", false, "Fit: not available now"));
  CHECK(says(without, "Find in Browser", false, "Find in Browser: not available now"));
  CHECK(says(without, "Find in Timeline", false, "Find in Timeline: not available now"));
  CHECK(says(without, "Edit", false, "Edit: not available now"));
  without.reject();
}

int dependenciesDialogTests() {
  wordsTests();
  targetTests();
  dialogTests();
  designChangeTests();
  usedGeometryTests();
  framedCornersTests();
  besideTheViewTests();
  openBranchTests();
  disabledReasonTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(dependenciesDialogTests);
