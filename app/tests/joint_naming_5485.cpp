// SPDX-License-Identifier: MIT
// Joints and motion links named after their type (mitcad#5485, GitHub
// mitcad/Mitcad#1751): Preferences > Assembly's four check boxes, off by
// default; the options the Joint and Motion Link commands add with them
// (`name_by_kind` while the first of a pair is on, `follow_kind` while both
// are); each second check box enabled only while its first is checked; and
// what applying them saves.
#include "UnitTests.hpp"
#include "commands/JointNaming.hpp"

#include <cstdio>
#include <memory>

#include <QCheckBox>
#include <QCoreApplication>
#include <QJsonObject>
#include <QSettings>
#include <QStringList>
#include <QTemporaryDir>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "joint_naming_5485.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QStringList kKeys{QStringLiteral("assembly/jointNamesByType"), QStringLiteral("assembly/jointNamesFollowType"),
                        QStringLiteral("assembly/motionLinkNamesByType"),
                        QStringLiteral("assembly/motionLinkNamesFollowType")};

QJsonObject added() {
  return {{QStringLiteral("cmd"), QStringLiteral("add_feature")}, {QStringLiteral("def"), QJsonObject()}};
}

QJsonObject edited() {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_feature")}, {QStringLiteral("def"), QJsonObject()}};
}

// The options a command gets: off by default, the first of a pair adds
// name_by_kind, both follow_kind; a second without its first adds nothing.
void optionTests() {
  for (const QString& key : kKeys) {
    QSettings().remove(key);
  }
  for (const KindNaming which : {KindNaming::Joints, KindNaming::MotionLinks}) {
    CHECK(!namesByType(which));
    CHECK(!namesFollowType(which));
    QJsonObject command = added();
    addKindNaming(command, which);
    CHECK(command == added());
    command = edited();
    addKindFollowing(command, which);
    CHECK(command == edited());
  }
  // The second alone: nothing.
  setNamesFollowType(KindNaming::Joints, true);
  QJsonObject command = edited();
  addKindFollowing(command, KindNaming::Joints);
  CHECK(!command.contains(QStringLiteral("follow_kind")));
  // The first: new joints named by their kind; edits rename them with both.
  setNamesByType(KindNaming::Joints, true);
  command = added();
  addKindNaming(command, KindNaming::Joints);
  CHECK(command.value(QStringLiteral("name_by_kind")).toBool());
  command = edited();
  addKindFollowing(command, KindNaming::Joints);
  CHECK(command.value(QStringLiteral("follow_kind")).toBool());
  // Motion links have their own pair.
  command = added();
  addKindNaming(command, KindNaming::MotionLinks);
  CHECK(!command.contains(QStringLiteral("name_by_kind")));
  setNamesByType(KindNaming::MotionLinks, true);
  command = added();
  addKindNaming(command, KindNaming::MotionLinks);
  CHECK(command.value(QStringLiteral("name_by_kind")).toBool());
  command = edited();
  addKindFollowing(command, KindNaming::MotionLinks);
  CHECK(!command.contains(QStringLiteral("follow_kind")));
  CHECK(QSettings().value(QStringLiteral("assembly/jointNamesByType")).toBool());
  CHECK(QSettings().value(QStringLiteral("assembly/motionLinkNamesByType")).toBool());
}

// Preferences' check boxes: as saved, each second enabled only while its
// first is checked, saved when applied.
void checkBoxTests() {
  for (const QString& key : kKeys) {
    QSettings().remove(key);
  }
  setNamesByType(KindNaming::MotionLinks, true);
  KindNamingChecks checks = kindNamingChecks();
  const std::unique_ptr<QWidget> box(checks.box);
  CHECK(!checks.jointsByType->isChecked());
  CHECK(!checks.jointsFollow->isChecked());
  CHECK(checks.linksByType->isChecked());
  CHECK(!checks.linksFollow->isChecked());
  CHECK(!checks.jointsFollow->isEnabled());
  CHECK(checks.linksFollow->isEnabled());
  checks.jointsByType->setChecked(true);
  CHECK(checks.jointsFollow->isEnabled());
  checks.jointsByType->setChecked(false);
  CHECK(!checks.jointsFollow->isEnabled());
  checks.linksByType->setChecked(false);
  CHECK(!checks.linksFollow->isEnabled());
  // Applied: saved, and a second apply changes nothing.
  checks.jointsByType->setChecked(true);
  checks.jointsFollow->setChecked(true);
  CHECK(applyKindNamingChecks(checks));
  CHECK(namesByType(KindNaming::Joints));
  CHECK(namesFollowType(KindNaming::Joints));
  CHECK(!namesByType(KindNaming::MotionLinks));
  CHECK(!namesFollowType(KindNaming::MotionLinks));
  CHECK(!applyKindNamingChecks(checks));
  // The texts as Preferences shows them, with their Alt letters.
  CHECK(checks.jointsByType->text() == QStringLiteral("Name new &joints after their type"));
  CHECK(checks.jointsFollow->text() == QStringLiteral("Rename a joint when its t&ype changes"));
  CHECK(checks.linksByType->text() == QStringLiteral("Name new &motion links after their type"));
  CHECK(checks.linksFollow->text() == QStringLiteral("Rename a motion lin&k when its type changes"));
}

} // namespace

int jointNaming5485Tests() {
  failures = 0;
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("joint_naming_5485"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());
  optionTests();
  checkBoxTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(jointNaming5485Tests);
