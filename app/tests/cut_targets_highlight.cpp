// SPDX-License-Identifier: MIT
// What the Objects to Cut list tells the view to highlight (mitcad#6402):
// once per change. The list turns stale at every typed character, and the
// command draws every pick's highlight anew when told, 271 profiles of a
// dense drawing at each key.
#include "UnitTests.hpp"
#include "framework/CutTargetsPanel.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QMetaObject>
#include <QModelIndex>
#include <QString>
#include <QTreeWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cut_targets_highlight.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject preview() {
  const QJsonObject row{{QStringLiteral("component"), QStringLiteral("C2")},
                        {QStringLiteral("occurrence"), QStringLiteral("O2")},
                        {QStringLiteral("path_name"), QStringLiteral("Root/Plate")},
                        {QStringLiteral("eligible"), true},
                        {QStringLiteral("checked"), true},
                        {QStringLiteral("intersects"), true},
                        {QStringLiteral("bodies"),
                         QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                                                {QStringLiteral("checked"), true}}}}};
  return {{QStringLiteral("rows"), QJsonArray{row}},
          {QStringLiteral("selected_components"), 1},
          {QStringLiteral("selected_bodies"), 1},
          {QStringLiteral("can_commit"), true}};
}

int cutTargetsHighlightTests() {
  mitcad::CutTargetsPanel panel;
  auto* tree = panel.findChild<QTreeWidget*>(QStringLiteral("cut_targets_list"));
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return failures;
  }
  int told = 0;
  mitcad::Selection highlighted;
  QObject::connect(&panel, &mitcad::CutTargetsPanel::highlightChanged, &panel,
                   [&told, &highlighted](const mitcad::Selection& items) {
                     ++told;
                     highlighted = items;
                   });
  const QJsonObject context{{QStringLiteral("component"), QStringLiteral("C0")},
                            {QStringLiteral("occurrence"), QString()}};
  panel.setScope(mitcad::selectCutTargets({{QStringLiteral("context"), context}}, true));
  // "12.5 mm" typed: stale at each character, no row hovered.
  for (int character = 0; character < 7; ++character) {
    panel.setPreview({});
  }
  CHECK(told == 0);
  panel.setPreview(preview());
  CHECK(told == 0);
  // A row hovered, and hovered again.
  CHECK(tree->topLevelItemCount() == 1);
  const QModelIndex row = tree->model()->index(0, 0);
  QMetaObject::invokeMethod(tree, "entered", Qt::DirectConnection, Q_ARG(QModelIndex, row));
  CHECK(told == 1 && !highlighted.isEmpty());
  QMetaObject::invokeMethod(tree, "entered", Qt::DirectConnection, Q_ARG(QModelIndex, row));
  CHECK(told == 1);
  // Stale: the highlight goes, once however much is typed.
  panel.setPreview({});
  panel.setPreview({});
  CHECK(told == 2 && highlighted.isEmpty());
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cutTargetsHighlightTests);
