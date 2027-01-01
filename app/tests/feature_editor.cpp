// SPDX-License-Identifier: MIT
// The panel that edits a feature of the design (mitcad#8058, GitHub
// mitcad/Mitcad#2120): a definition that could not be read is a failure of
// its own, never a feature that has no edit panel.
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ModelBusy.hpp"

#include <cstdio>
#include <stdexcept>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feature_editor.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::CommandDef editor(const char* id, const char* type) {
  mitcad::CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = def.id;
  def.kind = mitcad::CommandDef::Kind::Feature;
  def.featureType = QString::fromLatin1(type);
  def.load = [](const QJsonObject&, mitcad::CommandState&, const mitcad::CommandContext&) {};
  return def;
}

QJsonObject featureOf(const char* type) {
  return {{QStringLiteral("name"), QStringLiteral("Feature1")},
          {QStringLiteral("def"), QJsonObject{{QStringLiteral("type"), QString::fromLatin1(type)}}}};
}

} // namespace

int featureEditorTests() {
  mitcad::CommandRegistry registry;
  registry.add(editor("solid.combine", "combine"));
  registry.add(editor("solid.mesh_combine", "mesh_combine"));
  mitcad::CommandDef asking = editor("solid.hole", "hole");
  asking.canEdit = [](const QJsonObject&) -> bool { throw std::runtime_error("refused"); };
  registry.add(asking);
  mitcad::CommandDef refusing = editor("solid.mesh_smooth", "mesh_smooth");
  refusing.canEdit = [](const QJsonObject&) { return false; };
  refusing.editRefusal = [](const QJsonObject&) { return QStringLiteral("why"); };
  registry.add(refusing);
  const QString uid = QStringLiteral("F7");
  const auto found = [&](const char* type) {
    return registry.featureEditor(uid, [&](const QJsonObject& request) {
      CHECK(request.value(QStringLiteral("uid")).toString() == uid);
      return featureOf(type);
    });
  };

  // Each boolean in the panel of its own type.
  const auto solid = found("combine");
  CHECK(solid.command == registry.find(QStringLiteral("solid.combine")));
  CHECK(solid.failure.isEmpty() && solid.name == QStringLiteral("Feature1"));
  CHECK(found("mesh_combine").command == registry.find(QStringLiteral("solid.mesh_combine")));

  // Read, and without a panel: no failure.
  const auto none = found("body_transfer");
  CHECK(none.command == nullptr && none.failure.isEmpty() && none.refusal.isEmpty());
  const auto refused = found("mesh_smooth");
  CHECK(refused.command == nullptr && refused.failure.isEmpty() && refused.refusal == QStringLiteral("why"));

  // Not read: the query refused, the model computing, an answer without a
  // definition, and a command that could not ask what it needs.
  const auto thrown = registry.featureEditor(
      uid, [](const QJsonObject&) -> QJsonObject { throw std::runtime_error("feature F7 does not exist"); });
  CHECK(thrown.command == nullptr && thrown.failure == QStringLiteral("feature F7 does not exist"));
  const auto busy = registry.featureEditor(uid, [](const QJsonObject&) -> QJsonObject { throw mitcad::ModelBusy(); });
  CHECK(busy.command == nullptr && !busy.failure.isEmpty());
  const auto empty = registry.featureEditor(uid, [](const QJsonObject&) { return QJsonObject(); });
  CHECK(empty.command == nullptr && !empty.failure.isEmpty());
  const auto unasked = found("hole");
  CHECK(unasked.command == nullptr && unasked.failure == QStringLiteral("refused"));
  return failures;
}
MITCAD_UNIT_TEST(featureEditorTests);
