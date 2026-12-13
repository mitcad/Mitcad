// SPDX-License-Identifier: MIT
// The eyes of joint rows and of Joints folders (mitcad#4351, GitHub
// mitcad/Mitcad#1497): the `document` query's display.joints and
// display.folders.<component>.joints read into the snapshot (a joint drawn
// by its own eye or its shown folder; a design without them draws none),
// which rows have the eye, and the commands a click on one runs as one undo
// step. The model's side: core/model-tests/joints/src/joint_eye_4351_tests.rs.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/JointEyes.hpp"

#include <cstdio>
#include <memory>
#include <tuple>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "joint_eyes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The root's (C0) Joint1 (F5), AsBuiltJoint1 (F6) and RigidGroup1 (F7),
// and C1's Joint2 (F8); `display` the document's display.
class JointsModel : public CommandContext {
public:
  explicit JointsModel(QJsonObject display) : m_display(std::move(display)) {}

  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(QStringLiteral("query")).toString();
    if (name == QStringLiteral("timeline")) {
      QJsonArray features;
      for (const auto& [uid, type, component] :
           {std::tuple{"F5", "joint", "C0"}, std::tuple{"F6", "as_built_joint", "C0"},
            std::tuple{"F7", "rigid_group", "C0"}, std::tuple{"F8", "joint", "C1"}}) {
        QJsonObject feature{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                            {QStringLiteral("name"), QString::fromLatin1(uid)},
                            {QStringLiteral("type"), QString::fromLatin1(type)},
                            {QStringLiteral("status"), QStringLiteral("ok")}};
        if (QString::fromLatin1(component) != QStringLiteral("C0")) {
          feature.insert(QStringLiteral("component"), QString::fromLatin1(component));
        }
        features.append(feature);
      }
      return QJsonObject{{QStringLiteral("features"), features}, {QStringLiteral("marker"), 4}};
    }
    if (name == QStringLiteral("document") && !m_display.isEmpty()) {
      return QJsonObject{{QStringLiteral("display"), m_display}};
    }
    return QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QJsonObject m_display;
};

const DocumentSnapshot::Feature& featureOf(const DocumentSnapshot& snapshot, const char* uid) {
  static const DocumentSnapshot::Feature none;
  const DocumentSnapshot::Feature* feature = snapshot.feature(QString::fromLatin1(uid));
  CHECK(feature != nullptr);
  return feature != nullptr ? *feature : none;
}

// The commands as "cmd joint-or-component shown" words, for comparing.
QString text(const QJsonArray& commands) {
  QStringList words;
  for (const QJsonValue& value : commands) {
    const QJsonObject command = value.toObject();
    const QString name = command.value(QStringLiteral("cmd")).toString();
    if (name == QStringLiteral("set_joint_shown")) {
      words << QStringLiteral("joint %1 %2")
                   .arg(command.value(QStringLiteral("joint")).toString(),
                        command.value(QStringLiteral("shown")).toBool() ? QStringLiteral("on") : QStringLiteral("off"));
    } else {
      CHECK(command.value(QStringLiteral("folder")).toString() == QStringLiteral("joints"));
      words << QStringLiteral("folder %1 %2")
                   .arg(command.value(QStringLiteral("component")).toString(),
                        command.value(QStringLiteral("visible")).toBool() ? QStringLiteral("on")
                                                                          : QStringLiteral("off"));
    }
  }
  return words.join(QStringLiteral(", "));
}

} // namespace

int jointEyesTests() {
  using Folder = DocumentSnapshot::Folder;
  CHECK(DocumentSnapshot::folderKey(Folder::Joints) == QStringLiteral("joints"));

  // A design saved before the eyes (no display): no joint drawn, the
  // Joints folders hidden, the other folders shown.
  const DocumentSnapshot plain = DocumentSnapshot::read(JointsModel(QJsonObject()));
  CHECK(!plain.folderShown(QStringLiteral("C0"), Folder::Joints));
  CHECK(plain.folderShown(QStringLiteral("C0"), Folder::Origins));
  CHECK(!plain.jointDrawn(featureOf(plain, "F5")));
  CHECK(!plain.jointDrawn(featureOf(plain, "F6")));
  // Only joints and as-built joints have the eye.
  CHECK(DocumentSnapshot::hasJointEye(featureOf(plain, "F5")));
  CHECK(DocumentSnapshot::hasJointEye(featureOf(plain, "F6")));
  CHECK(!DocumentSnapshot::hasJointEye(featureOf(plain, "F7")));
  CHECK(!plain.jointDrawn(featureOf(plain, "F7")));

  // Joint1's own eye on.
  const DocumentSnapshot own =
      DocumentSnapshot::read(JointsModel(QJsonObject{{QStringLiteral("joints"), QJsonArray{QStringLiteral("F5")}}}));
  CHECK(own.jointDrawn(featureOf(own, "F5")));
  CHECK(!own.jointDrawn(featureOf(own, "F6")));
  CHECK(!own.jointDrawn(featureOf(own, "F8")));

  // The root's Joints folder shown: both of its joints, not C1's.
  const QJsonObject folders{
      {QStringLiteral("C0"), QJsonObject{{QStringLiteral("bodies"), true}, {QStringLiteral("joints"), true}}}};
  const DocumentSnapshot folder = DocumentSnapshot::read(JointsModel(QJsonObject{{QStringLiteral("folders"), folders}}));
  CHECK(folder.folderShown(QStringLiteral("C0"), Folder::Joints));
  CHECK(!folder.folderShown(QStringLiteral("C1"), Folder::Joints));
  CHECK(folder.folderShown(QStringLiteral("C0"), Folder::Bodies));
  CHECK(folder.jointDrawn(featureOf(folder, "F5")));
  CHECK(folder.jointDrawn(featureOf(folder, "F6")));
  CHECK(!folder.jointDrawn(featureOf(folder, "F8")));
  CHECK(!folder.jointDrawn(featureOf(folder, "F7")));

  // A click on an eye: one step's commands.
  const QString root = QStringLiteral("C0");
  CHECK(text(jointEyeCommands(plain, root, QStringLiteral("F5"), true)) == QStringLiteral("joint F5 on"));
  CHECK(text(jointEyeCommands(own, root, QStringLiteral("F5"), false)) == QStringLiteral("joint F5 off"));
  CHECK(jointEyeCommands(own, root, QStringLiteral("F5"), true).isEmpty()); // nothing changes
  CHECK(text(jointEyeCommands(plain, root, QString(), true)) == QStringLiteral("folder C0 on"));
  // The folder hidden: its joints' own eyes off too, none drawn.
  DocumentSnapshot both = folder;
  both.shownJoints.insert(QStringLiteral("F5"));
  CHECK(text(jointEyeCommands(both, root, QString(), false)) == QStringLiteral("folder C0 off, joint F5 off"));
  // A joint drawn by its shown folder hidden alone: the folder hidden, the
  // other joint's own eye on.
  CHECK(text(jointEyeCommands(folder, root, QStringLiteral("F5"), false)) ==
        QStringLiteral("folder C0 off, joint F6 on"));
  CHECK(text(jointEyeCommands(both, root, QStringLiteral("F5"), false)) ==
        QStringLiteral("folder C0 off, joint F5 off, joint F6 on"));
  // C1's folder is its own.
  CHECK(text(jointEyeCommands(folder, QStringLiteral("C1"), QString(), true)) == QStringLiteral("folder C1 on"));
  return failures;
}
MITCAD_UNIT_TEST(jointEyesTests);
