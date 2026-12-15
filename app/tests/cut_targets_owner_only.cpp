// SPDX-License-Identifier: MIT
// A part's new cut starts with its own component alone (mitcad#4588): an
// explicit scope that includes it. What the view hides of that component
// starts unchecked there too, as in an automatic scope (mitcad#475): a
// hidden body goes to `excluded_bodies`, a hidden occurrence out of
// `included`; other components, not included, stay as they are, and a row
// seen before keeps the user's choice.
#include "UnitTests.hpp"
#include "framework/CutTargetsPanel.hpp"

#include <cstdio>

#include <QJsonArray>

namespace {

QJsonObject target(const QString& component, const QString& occurrence) {
  return {{QStringLiteral("component"), component}, {QStringLiteral("occurrence"), occurrence}};
}

QJsonObject row(const QString& component, const QString& occurrence, bool checked, const QStringList& bodies) {
  QJsonObject result = target(component, occurrence);
  result.insert(QStringLiteral("eligible"), true);
  result.insert(QStringLiteral("checked"), checked);
  result.insert(QStringLiteral("intersects"), true);
  QJsonArray list;
  for (const QString& body : bodies) {
    list.append(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("checked"), checked}});
  }
  result.insert(QStringLiteral("bodies"), list);
  return result;
}

QJsonObject report(const QJsonArray& rows) {
  return {{QStringLiteral("cut_targets"), QJsonObject{{QStringLiteral("rows"), rows}}}};
}

QJsonObject ownerOnly(const QJsonObject& owner) {
  return {{QStringLiteral("context"), owner},
          {QStringLiteral("targets"), QJsonObject{{QStringLiteral("type"), QStringLiteral("explicit")},
                                                  {QStringLiteral("included"), QJsonArray{owner}},
                                                  {QStringLiteral("excluded_bodies"), QJsonArray()}}}};
}

QJsonArray list(const QJsonObject& scope, const char* key) {
  return scope.value(QStringLiteral("targets")).toObject().value(QLatin1String(key)).toArray();
}

} // namespace

int cutTargetsOwnerOnlyTests() {
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "cut targets owner only: %s\n", message);
      ++failures;
    }
  };
  // Part A (C1, O1) with F1.b0 shown and F2.b0 hidden; Part B (C2, O2), its
  // light bulb off, overlapping it.
  const QJsonObject components{
      {QStringLiteral("occurrences"),
       QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("O1")}, {QStringLiteral("visible"), true}},
                  QJsonObject{{QStringLiteral("uid"), QStringLiteral("O2")}, {QStringLiteral("visible"), false}}}}};
  const QJsonArray bodies{QJsonObject{{QStringLiteral("uid"), QStringLiteral("F1.b0")}, {QStringLiteral("visible"), true}},
                          QJsonObject{{QStringLiteral("uid"), QStringLiteral("F2.b0")}, {QStringLiteral("visible"), false}}};
  const QJsonObject partA = target(QStringLiteral("C1"), QStringLiteral("O1"));
  const QJsonObject partB = target(QStringLiteral("C2"), QStringLiteral("O2"));
  const QJsonObject a = row(QStringLiteral("C1"), QStringLiteral("O1"), true, {QStringLiteral("F1.b0"), QStringLiteral("F2.b0")});
  const QJsonObject b = row(QStringLiteral("C2"), QStringLiteral("O2"), false, {QStringLiteral("F3.b0")});

  QJsonObject view = mitcad::cutTargetVisibility(components, bodies, {});
  QJsonObject scope = ownerOnly(partA);
  QJsonObject answer = report({a, b});
  check(mitcad::excludeHiddenCutTargets(scope, view, answer), "the owner's hidden body changes the scope");
  check(list(scope, "included") == QJsonArray{partA}, "the owner stays included, Part B is not added");
  QJsonObject hidden = partA;
  hidden.insert(QStringLiteral("body"), QStringLiteral("F2.b0"));
  check(list(scope, "excluded_bodies") == QJsonArray{hidden}, "the owner's hidden body starts unchecked");
  check(!scope.value(QStringLiteral("targets")).toObject().contains(QStringLiteral("excluded")),
        "an explicit scope gets no automatic scope's exclusions");
  check(scope.value(QStringLiteral("targets")).toObject().value(QStringLiteral("type")) == QStringLiteral("explicit"),
        "the scope stays explicit");
  const QJsonArray rows = answer.value(QStringLiteral("cut_targets")).toObject().value(QStringLiteral("rows")).toArray();
  check(rows[1].toObject().value(QStringLiteral("hidden")).toBool(), "Part B's row is marked hidden");

  // Seen before: the user's choices stay.
  scope = mitcad::setCutTargetChecked(scope, partA, QStringLiteral("F2.b0"), true);
  answer = report({a, b});
  check(!mitcad::excludeHiddenCutTargets(scope, view, answer) && list(scope, "excluded_bodies").isEmpty(),
        "a row seen before keeps the user's choice");

  // The owner's occurrence hidden: it starts unchecked as a whole.
  const QJsonObject hiddenOwner{
      {QStringLiteral("occurrences"),
       QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("O1")}, {QStringLiteral("visible"), false}}}}};
  QJsonObject ownerView = mitcad::cutTargetVisibility(hiddenOwner, {}, {});
  QJsonObject hiddenScope = ownerOnly(partA);
  answer = report({a});
  check(mitcad::excludeHiddenCutTargets(hiddenScope, ownerView, answer) && list(hiddenScope, "included").isEmpty(),
        "a hidden owner leaves the included list");

  // Part B checked by hand: included with Part A.
  scope = mitcad::setCutTargetChecked(ownerOnly(partA), partB, QString(), true);
  check(list(scope, "included") == (QJsonArray{partA, partB}), "checking another part includes it");
  return failures;
}

MITCAD_UNIT_TEST(cutTargetsOwnerOnlyTests);
