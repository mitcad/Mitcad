// SPDX-License-Identifier: MIT
// A new Join or Intersect without picked bodies leaves out what the view hid
// when the panel opened (mitcad#8054): which bodies count as hidden, and the
// participants that the shared operation rows then store.
#include "UnitTests.hpp"
#include "commands/OperationFields.hpp"
#include "framework/ShownTargets.hpp"

#include <cstdio>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool ok, int line) {
  if (!ok) {
    std::fprintf(stderr, "shown_targets.cpp:%d: check failed\n", line);
    ++failures;
  }
}
#define CHECK(condition) check((condition), __LINE__)

QJsonObject body(const QString& uid, const QString& component = QString(), bool mesh = false) {
  QJsonObject value{{QStringLiteral("uid"), uid}};
  if (!component.isEmpty()) {
    value.insert(QStringLiteral("component"), component);
  }
  if (mesh) {
    value.insert(QStringLiteral("mesh"), true);
  }
  return value;
}

QJsonObject instance(const QString& uid, const QString& machinedFrom = QString()) {
  QJsonObject value{{QStringLiteral("body"), uid}};
  if (!machinedFrom.isEmpty()) {
    value.insert(QStringLiteral("machined_from"), machinedFrom);
  }
  return value;
}

QJsonArray list(const QJsonObject& targets, const char* key) {
  return targets.value(QLatin1String(key)).toArray();
}

// The design a panel opens on: its bodies, all in the root component, and
// those that the view shows.
class Model final : public mitcad::CommandContext {
public:
  Model(const QJsonArray& all, const QJsonArray& seen) : m_bodies(all), m_instances(seen) {}
  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(QStringLiteral("query")).toString();
    if (name == QStringLiteral("components")) {
      return QJsonObject{{QStringLiteral("active"), QStringLiteral("C0")}};
    }
    return name == QStringLiteral("bodies") ? m_bodies : m_instances;
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }

private:
  QJsonArray m_bodies;
  QJsonArray m_instances;
};

// What the shared rows store for `operation`, the panel opened on the
// design's answers; null when they store no participants.
QJsonValue stored(const QString& operation, const QJsonArray& bodies, const QJsonArray& instances,
                  const mitcad::Selection& picked = {}, const QJsonArray& used = {}) {
  mitcad::CommandDef def;
  def.inputs = {mitcad::choiceInput(QStringLiteral("operation"), QStringLiteral("Operation"),
                                    {{QStringLiteral("join"), QStringLiteral("Join")}}, QStringLiteral("join")),
                mitcad::selectionInput(QStringLiteral("objects"), QStringLiteral("Objects"), mitcad::SelectKind::Body,
                                       0, 0)
                    .withTargetScope()};
  mitcad::CommandState state;
  mitcad::takeShownTargets(state, def, Model(bodies, instances));
  state.setChoice(QStringLiteral("operation"), operation);
  state.setItems(QStringLiteral("objects"), picked);
  QJsonObject made;
  mitcad::cmd::addOperation(made, state, used);
  return made.value(QStringLiteral("participants"));
}

} // namespace

int shownTargetsTests() {
  failures = 0;
  const QString housing = QStringLiteral("F2.b0");
  const QString cover = QStringLiteral("F6.b0");
  const QString third = QStringLiteral("F10.b0");

  // Part C1 is active and placed twice, one place hidden: its body counts as
  // shown. A piece of a machined place stands for its body; a mesh body and
  // another component's are no targets, hidden or not.
  const QJsonObject placed{
      {QStringLiteral("active"), QStringLiteral("C1")},
      {QStringLiteral("occurrences"),
       QJsonArray{QJsonObject{{QStringLiteral("component"), QStringLiteral("C2")},
                              {QStringLiteral("children"),
                               QJsonArray{QJsonObject{{QStringLiteral("component"), QStringLiteral("C1")}}}}}}}};
  const QJsonArray bodies{body(housing, QStringLiteral("C1")), body(cover, QStringLiteral("C1")),
                          body(third, QStringLiteral("C1")), body(QStringLiteral("F11.b0"), QStringLiteral("C1"), true),
                          body(QStringLiteral("F12.b0")), body(QStringLiteral("F13.b0"), QStringLiteral("C2"))};
  const QJsonArray instances{instance(third), instance(QStringLiteral("F20.b0"), cover)};
  const QJsonObject targets = mitcad::shownTargets(placed, bodies, instances);
  CHECK(list(targets, "shown") == (QJsonArray{cover, third}));
  CHECK(list(targets, "hidden") == QJsonArray{housing});
  // An active component that is placed nowhere hides nothing.
  CHECK(mitcad::shownTargets({{QStringLiteral("active"), QStringLiteral("C1")}}, bodies, {}).isEmpty());

  // Housing hidden: a Join and an Intersect name the shown bodies, a Cut
  // names none, as before, and a hidden body picked by hand is taken.
  const QJsonArray design{body(housing), body(cover), body(third)};
  const QJsonArray partly{instance(cover), instance(third)};
  const mitcad::SelectionItem byHand{mitcad::SelectKind::Body, housing, QString(), QString()};
  const mitcad::Selection picked{byHand};
  CHECK(stored(QStringLiteral("join"), design, partly) == QJsonValue(QJsonArray{cover, third}));
  CHECK(stored(QStringLiteral("intersect"), design, partly) == QJsonValue(QJsonArray{cover, third}));
  CHECK(stored(QStringLiteral("cut"), design, partly).isUndefined());
  CHECK(stored(QStringLiteral("new_body"), design, partly).isUndefined());
  CHECK(stored(QStringLiteral("join"), design, partly, picked) == QJsonValue(QJsonArray{housing}));
  // What the feature itself uses up (Thicken's surfaces) is no target.
  CHECK(stored(QStringLiteral("join"), design, partly, {}, {third}) == QJsonValue(QJsonArray{cover}));
  // All shown: every body, by the empty list. None shown: a list without
  // any, which the session refuses, never the model's "every body".
  CHECK(stored(QStringLiteral("join"), design, {instance(housing), instance(cover), instance(third)}).isUndefined());
  CHECK(stored(QStringLiteral("join"), design, {}) == QJsonValue(QJsonArray()));
  return failures;
}

MITCAD_UNIT_TEST(shownTargetsTests);
