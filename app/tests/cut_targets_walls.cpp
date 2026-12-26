// SPDX-License-Identifier: MIT
// The Affected components of a Combine Cut across an assembly with walls
// square to the sheet (mitcad#3176): a row whose bodies the tools' own walls
// cut says why under its name, wrapped as a reason or a note is; a row
// without it shows its name alone.
#include "UnitTests.hpp"
#include "framework/CutTargetsPanel.hpp"

#include <cstdio>
#include <QJsonArray>
#include <QTreeWidget>

namespace {

QJsonObject row(const QString& component, const QString& occurrence, const QString& body) {
  return {{QStringLiteral("component"), component},
          {QStringLiteral("occurrence"), occurrence},
          {QStringLiteral("path_name"), QStringLiteral("Root/Part ") + component},
          {QStringLiteral("eligible"), true},
          {QStringLiteral("checked"), true},
          {QStringLiteral("intersects"), true},
          {QStringLiteral("bodies"),
           QJsonArray{QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("checked"), true}}}}};
}

int cutTargetsWallsTests() {
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "cut targets walls: %s\n", message);
      ++failures;
    }
  };
  const QString lost = QStringLiteral("No longer sheet metal, so its walls cannot be made square to the sheet: the "
                                      "tool's own walls are cut.");
  QJsonObject fused = row(QStringLiteral("C3"), QStringLiteral("O3"), QStringLiteral("F10.b0"));
  fused.insert(QStringLiteral("walls"), lost);
  const QJsonObject sheet = row(QStringLiteral("C1"), QStringLiteral("O1"), QStringLiteral("F3.b0"));
  const QJsonObject included{{QStringLiteral("type"), QStringLiteral("explicit")},
                             {QStringLiteral("included"),
                              QJsonArray{QJsonObject{{QStringLiteral("component"), QStringLiteral("C1")},
                                                     {QStringLiteral("occurrence"), QStringLiteral("O1")}},
                                         QJsonObject{{QStringLiteral("component"), QStringLiteral("C3")},
                                                     {QStringLiteral("occurrence"), QStringLiteral("O3")}}}}};
  const QJsonObject scope{{QStringLiteral("context"), QJsonObject{{QStringLiteral("component"), QStringLiteral("C0")},
                                                                   {QStringLiteral("occurrence"), QString()}}},
                          {QStringLiteral("targets"), included}};
  const QJsonObject report{{QStringLiteral("rows"), QJsonArray{sheet, fused}},
                           {QStringLiteral("selected_components"), 2},
                           {QStringLiteral("selected_bodies"), 2}};
  mitcad::CutTargetsPanel panel;
  auto* tree = panel.findChild<QTreeWidget*>(QStringLiteral("cut_targets_list"));
  check(tree != nullptr, "the list");
  if (tree == nullptr) {
    return failures;
  }
  panel.setScope(scope);
  panel.setPreview(report);
  check(tree->topLevelItemCount() == 2, "two rows");
  if (tree->topLevelItemCount() != 2) {
    return failures;
  }
  check(tree->topLevelItem(0)->text(0) == QStringLiteral("Root/Part C1"), "a sheet cut square shows its name alone");
  check(tree->topLevelItem(1)->text(0) == QStringLiteral("Root/Part C3\n") + lost,
        "the fused weldment says why under its name");
  check(tree->topLevelItem(1)->toolTip(0).contains(QStringLiteral("No longer sheet metal")), "and in its tooltip");
  check(!tree->topLevelItem(1)->toolTip(0).contains(QStringLiteral("F10")), "no ids in what a person reads");
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cutTargetsWallsTests);
