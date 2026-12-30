// SPDX-License-Identifier: MIT
// Wing Parameter (commands/WingParameterCommand.hpp) in a component without a
// wing (mitcad#7926): what it waits for is told as a hint, for which the panel
// keeps OK off, not as an error. The component's own wing is taken.
#include "UnitTests.hpp"
#include "commands/WingParameterCommand.hpp"
#include "framework/Command.hpp"

#include <cstdio>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wing_parameter.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::builtAsks;
using mitcad::CommandDef;
using mitcad::CommandState;

QString q(const char* text) { return QString::fromUtf8(text); }

// A design whose only wing, F1, is in the component C1.
class Model : public mitcad::CommandContext {
public:
  explicit Model(const char* component) : m_active(q(component)) {}

  QJsonValue query(const QJsonObject& request) const override {
    const QString name = request.value(q("query")).toString();
    if (name == q("components")) {
      return QJsonObject{{q("active"), m_active}};
    }
    if (name == q("timeline")) {
      return QJsonObject{{q("features"), QJsonArray{QJsonObject{{q("uid"), q("F1")},
                                                                {q("type"), q("wing")},
                                                                {q("name"), q("Wing1")},
                                                                {q("component"), q("C1")}}}}};
    }
    return QJsonArray();
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QString m_active;
};

int wingParameterTests() {
  failures = 0;
  const CommandDef def = mitcad::wingParameterCommand();

  const Model without("C0");
  CommandState state = def.initialState();
  def.init(state, without);
  const Built asked = def.build(state, without);
  CHECK(asked.def.isEmpty() && !asked.error.isEmpty() && builtAsks(def.inputs, state, asked));

  const Model with("C1");
  state = def.initialState();
  def.init(state, with);
  const Built built = def.build(state, with);
  CHECK(built.error.isEmpty() && built.def.value(q("wing")).toString() == q("F1"));
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(wingParameterTests);
