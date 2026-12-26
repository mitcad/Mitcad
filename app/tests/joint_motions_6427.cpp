// SPDX-License-Identifier: MIT
// Drive Joint's and Motion Link's availability (mitcad#6427): both are
// available exactly when a joint has a free motion (anyFreeMotion, the
// `enabled` of both), and what they ask the model leaves the degrees of
// freedom out, whose analysis took seconds in a large assembly at every
// operation. That the window's whole availability update asks for none is
// checked by tools/ui-motion-link-test.sh.
#include "UnitTests.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "commands/JointMotions.hpp"
#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "joint_motions_6427.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A design with these joints, which counts what it is asked: the `joints`
// query answers the degrees of freedom too unless `dof` is false, as the
// model does.
class JointModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    if (refuses) {
      throw std::runtime_error("no document");
    }
    if (query.value(QStringLiteral("query")).toString() != QStringLiteral("joints")) {
      ++others;
      return QJsonObject();
    }
    ++asked;
    QJsonObject answer{{QStringLiteral("joints"), joints}};
    if (query.value(QStringLiteral("dof")).toBool(true)) {
      ++withDof;
      answer.insert(QStringLiteral("dof"), QJsonArray());
    }
    return answer;
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  void add(const QString& uid, const QString& kind, const QStringList& motions) {
    joints.append(QJsonObject{{QStringLiteral("uid"), uid},
                              {QStringLiteral("kind"), kind},
                              {QStringLiteral("motions"), QJsonArray::fromStringList(motions)}});
  }

  QJsonArray joints;
  bool refuses = false;
  mutable int asked = 0;
  mutable int withDof = 0;
  mutable int others = 0;
};

} // namespace

int jointMotions6427Tests() {
  failures = 0;
  JointModel model;
  CHECK(!cmd::anyFreeMotion(model));
  model.add(QStringLiteral("F1"), QStringLiteral("rigid"), {});
  model.add(QStringLiteral("F2"), QStringLiteral("rigid"), {});
  CHECK(!cmd::anyFreeMotion(model));
  model.add(QStringLiteral("F3"), QStringLiteral("cylindrical"), {QStringLiteral("tz"), QStringLiteral("rz")});
  CHECK(cmd::anyFreeMotion(model));
  model.add(QStringLiteral("F4"), QStringLiteral("rigid"), {});
  CHECK(cmd::anyFreeMotion(model));

  const QJsonArray joints = cmd::jointList(model);
  CHECK(joints == model.joints);
  CHECK(cmd::jointMotions(joints.at(0).toObject()).isEmpty());
  CHECK(cmd::jointMotions(joints.at(2).toObject()) == (QStringList{QStringLiteral("tz"), QStringLiteral("rz")}));

  // One query each, none of them with the degrees of freedom.
  CHECK(model.asked == 5);
  CHECK(model.withDof == 0);
  CHECK(model.others == 0);

  // A model that refuses the query has no joint to drive.
  model.refuses = true;
  CHECK(!cmd::anyFreeMotion(model));
  CHECK(cmd::jointList(model).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(jointMotions6427Tests);
