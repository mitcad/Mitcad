// SPDX-License-Identifier: MIT
// The CAM in Dependencies… (mitcad#7223): the rows of a sketch that two
// operations cut, in words without ids and with their icons, a click on an
// operation's row that selects it in the Browser (a feature's click does
// not), Find in Browser and Edit on a setup and an operation, neither on a
// nest, and the names a deletion's question lists.
#include "UnitTests.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QPushButton>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>

#include "browser/DependenciesDialog.hpp"
#include "browser/DependencyRows.hpp"

namespace {

int failures = 0;

void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "dependencies_cam.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

QJsonObject operation(int id, const char* name, bool suppressed = false) {
  QJsonObject node{{QStringLiteral("kind"), QStringLiteral("cam_operation")},
                   {QStringLiteral("id"), id},
                   {QStringLiteral("name"), QLatin1String(name)},
                   {QStringLiteral("type"), QStringLiteral("pocket")},
                   {QStringLiteral("setup"), 1},
                   {QStringLiteral("setup_name"), QStringLiteral("Setup 1")}};
  if (suppressed) {
    node.insert(QStringLiteral("suppressed"), true);
  }
  return node;
}

QJsonObject branch(const char* node, const char* reason, const QJsonArray& branches = {}) {
  return {{QStringLiteral("node"), QLatin1String(node)},
          {QStringLiteral("reason"), QLatin1String(reason)},
          {QStringLiteral("state"), QStringLiteral("ok")},
          {QStringLiteral("branches"), branches}};
}

// Sketch2, cut by Pocket 1, which Rest 1 goes by; on a sheet of a nest.
QJsonObject sketchAnswer() {
  const QJsonObject nodes{
      {QStringLiteral("feature:F3"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("feature")},
                                                 {QStringLiteral("uid"), QStringLiteral("F3")},
                                                 {QStringLiteral("name"), QStringLiteral("Sketch2")},
                                                 {QStringLiteral("type"), QStringLiteral("sketch")},
                                                 {QStringLiteral("status"), QStringLiteral("ok")}}},
      {QStringLiteral("cam_operation:2"), operation(2, "Pocket 1")},
      {QStringLiteral("cam_operation:3"), operation(3, "Rest 1", true)},
      {QStringLiteral("cam_setup:1"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("cam_setup")},
                                                  {QStringLiteral("id"), 1},
                                                  {QStringLiteral("name"), QStringLiteral("Setup 1")}}},
      {QStringLiteral("cam_nest:1"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("cam_nest")},
                                                 {QStringLiteral("id"), 1},
                                                 {QStringLiteral("name"), QStringLiteral("Nest 1")}}},
  };
  return {{QStringLiteral("of"), QJsonArray{QStringLiteral("feature:F3")}},
          {QStringLiteral("placement"), QJsonValue()},
          {QStringLiteral("parents"), QJsonArray()},
          {QStringLiteral("children"),
           QJsonArray{branch("cam_operation:2", "input", {branch("cam_operation:3", "operation")}),
                      branch("cam_nest:1", "input", {branch("cam_setup:1", "nest")})}},
          {QStringLiteral("truncated"), false},
          {QStringLiteral("nodes"), nodes}};
}

QTreeWidgetItem* rowOf(QTreeWidget* tree, const char* key) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if ((*it)->data(0, Qt::UserRole).toString() == QLatin1String(key)) {
      return *it;
    }
  }
  return nullptr;
}

QPushButton* button(const mitcad::DependenciesDialog& dialog, const char* text) {
  for (QPushButton* one : dialog.findChildren<QPushButton*>()) {
    if (one->text() == QLatin1String(text)) {
      return one;
    }
  }
  return nullptr;
}

void rowsTests() {
  QStringList selected;
  QStringList edited;
  mitcad::DependencySource source;
  source.query = [](const QJsonObject&) { return sketchAnswer(); };
  source.findInBrowser = [&selected](const QString& key, const QJsonObject&) {
    selected << key;
    return true;
  };
  source.edit = [&edited](const QString& key, const QJsonObject&) { edited << key; };
  source.icon = [](const QJsonObject& node) { return mitcad::dependencyNodeIcon(node, QStringLiteral("up_to_date")); };
  mitcad::DependenciesDialog dialog(source, {{QStringLiteral("feature"), QStringLiteral("F3")}});
  QTreeWidget* tree = dialog.tree();
  QTreeWidgetItem* pocket = rowOf(tree, "cam_operation:2");
  QTreeWidgetItem* rest = rowOf(tree, "cam_operation:3");
  QTreeWidgetItem* setup = rowOf(tree, "cam_setup:1");
  QTreeWidgetItem* nest = rowOf(tree, "cam_nest:1");
  QTreeWidgetItem* sketch = rowOf(tree, "feature:F3");
  CHECK(pocket != nullptr && rest != nullptr && setup != nullptr && nest != nullptr && sketch != nullptr);
  if (pocket == nullptr || rest == nullptr || setup == nullptr || nest == nullptr || sketch == nullptr) {
    return;
  }
  CHECK(pocket->text(0) == QStringLiteral("Pocket 1 in Setup 1") && pocket->text(1) == QStringLiteral("Input"));
  CHECK(rest->text(0) == QStringLiteral("Rest 1 in Setup 1 (suppressed)"));
  CHECK(rest->text(1) == QStringLiteral("Operation") && rest->parent() == pocket);
  CHECK(nest->text(0) == QStringLiteral("Nest 1"));
  CHECK(setup->text(0) == QStringLiteral("Setup 1") && setup->text(1) == QStringLiteral("Nest"));
  for (const QTreeWidgetItem* row : {pocket, rest, setup, nest, sketch}) {
    CHECK(!row->icon(0).isNull());
  }

  // Choosing a row selects nothing; a click on an operation's or a
  // setup's row does, on a feature's or a nest's it does not.
  CHECK(dialog.chooseNode(QStringLiteral("cam_operation:2")));
  CHECK(selected.isEmpty());
  emit tree->itemClicked(pocket, 0);
  emit tree->itemClicked(setup, 0);
  emit tree->itemClicked(sketch, 0);
  emit tree->itemClicked(nest, 0);
  emit tree->itemClicked(tree->topLevelItem(0), 0); // Made From
  CHECK(selected == (QStringList{QStringLiteral("cam_operation:2"), QStringLiteral("cam_setup:1")}));

  const QPushButton* browser = button(dialog, "Find in Browser");
  const QPushButton* timeline = button(dialog, "Find in Timeline");
  const QPushButton* edit = button(dialog, "Edit");
  CHECK(browser != nullptr && timeline != nullptr && edit != nullptr);
  if (browser == nullptr || timeline == nullptr || edit == nullptr) {
    return;
  }
  CHECK(browser->isEnabledTo(&dialog) && !timeline->isEnabledTo(&dialog) && edit->isEnabledTo(&dialog));
  CHECK(edit->toolTip() == QStringLiteral("Close this window and edit the chosen operation"));
  CHECK(dialog.chooseNode(QStringLiteral("cam_setup:1")));
  CHECK(browser->isEnabledTo(&dialog) && edit->isEnabledTo(&dialog));
  CHECK(edit->toolTip() == QStringLiteral("Close this window and edit the chosen setup"));
  CHECK(dialog.chooseNode(QStringLiteral("cam_nest:1")));
  CHECK(!browser->isEnabledTo(&dialog) && !edit->isEnabledTo(&dialog));
  dialog.editChosen();
  CHECK(dialog.editKey().isEmpty());
  CHECK(dialog.chooseNode(QStringLiteral("cam_operation:2")));
  dialog.editChosen();
  CHECK(dialog.editKey() == QStringLiteral("cam_operation:2") && edited.isEmpty());
}

void wordsTests() {
  using namespace mitcad;
  CHECK(camDependencyReason(QStringLiteral("stock")) == QStringLiteral("Stock"));
  CHECK(camDependencyReason(QStringLiteral("fixture")) == QStringLiteral("Fixture"));
  CHECK(camDependencyReason(QStringLiteral("work_zero")) == QStringLiteral("Work zero"));
  CHECK(camDependencyReason(QStringLiteral("setup")) == QStringLiteral("Setup"));
  CHECK(camDependencyReason(QStringLiteral("toolpath_pattern")) == QStringLiteral("Toolpath pattern"));
  CHECK(camDependencyReason(QStringLiteral("profile")).isEmpty());
  // As the Browser's rows have them.
  const QJsonObject pocket = operation(2, "Pocket 1");
  CHECK(dependencyNodeIcon(pocket, QStringLiteral("out_of_date")) == QStringLiteral("cnc-op-outdated"));
  CHECK(dependencyNodeIcon(pocket) == QStringLiteral("cnc-op-pending"));
  CHECK(dependencyNodeIcon({{QStringLiteral("kind"), QStringLiteral("cam_setup")}}) == QStringLiteral("cnc-setup"));
  CHECK(camDependencyTarget(pocket) == (QJsonObject{{QStringLiteral("cam_operation"), 2}}));
  CHECK(camDependencyTarget({{QStringLiteral("kind"), QStringLiteral("cam_nest")}, {QStringLiteral("id"), 1}}).isEmpty());
  // A deletion's question: the `dependents` query's `cam`.
  CHECK(dependencyUserText({{QStringLiteral("cam_operation"), 2},
                            {QStringLiteral("name"), QStringLiteral("Pocket 1")},
                            {QStringLiteral("setup"), 1},
                            {QStringLiteral("setup_name"), QStringLiteral("Setup 1")}}) ==
        QStringLiteral("Pocket 1 in Setup 1"));
  CHECK(dependencyUserText({{QStringLiteral("cam_setup"), 1}, {QStringLiteral("name"), QStringLiteral("Setup 1")}}) ==
        QStringLiteral("Setup 1"));
}

int dependenciesCamTests() {
  wordsTests();
  rowsTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(dependenciesCamTests);
