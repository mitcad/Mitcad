// SPDX-License-Identifier: MIT
// Joints and Motion Links named after their type (mitcad#5485,
// JointNaming.hpp).
#include "JointNaming.hpp"

#include <QCheckBox>
#include <QCoreApplication>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QSettings>
#include <QString>
#include <QStyle>
#include <QWidget>

namespace mitcad {

namespace {

QString byTypeKey(KindNaming which) {
  return which == KindNaming::Joints ? QStringLiteral("assembly/jointNamesByType")
                                     : QStringLiteral("assembly/motionLinkNamesByType");
}

QString followKey(KindNaming which) {
  return which == KindNaming::Joints ? QStringLiteral("assembly/jointNamesFollowType")
                                     : QStringLiteral("assembly/motionLinkNamesFollowType");
}

// Saves `on` when it differs from what is saved; whether it did.
bool save(const QString& key, bool on) {
  QSettings settings;
  if (settings.contains(key) && settings.value(key).toBool() == on) {
    return false;
  }
  const bool changed = settings.value(key, false).toBool() != on;
  settings.setValue(key, on);
  return changed;
}

} // namespace

bool namesByType(KindNaming which) { return QSettings().value(byTypeKey(which), false).toBool(); }

bool namesFollowType(KindNaming which) { return QSettings().value(followKey(which), false).toBool(); }

void setNamesByType(KindNaming which, bool on) { save(byTypeKey(which), on); }

void setNamesFollowType(KindNaming which, bool on) { save(followKey(which), on); }

void addKindNaming(QJsonObject& command, KindNaming which) {
  if (namesByType(which)) {
    command.insert(QStringLiteral("name_by_kind"), true);
  }
}

void addKindFollowing(QJsonObject& command, KindNaming which) {
  if (namesByType(which) && namesFollowType(which)) {
    command.insert(QStringLiteral("follow_kind"), true);
  }
}

KindNamingChecks kindNamingChecks() {
  KindNamingChecks checks;
  checks.box = new QWidget;
  checks.box->setObjectName(QStringLiteral("preferencesKindNaming"));
  auto* grid = new QGridLayout(checks.box);
  grid->setContentsMargins(0, 0, 0, 0);
  // Alt+J, Alt+Y, Alt+M and Alt+K: no other label of the Assembly page
  // takes them (tools/ui-preferences-mnemonics-test.sh).
  checks.jointsByType = new QCheckBox(QCoreApplication::translate("JointNaming", "Name new &joints after their type"));
  checks.jointsByType->setObjectName(QStringLiteral("preferencesJointNamesByType"));
  checks.jointsByType->setToolTip(
      QCoreApplication::translate("JointNaming", "A new joint is named after its type, such as Revolute1"));
  checks.jointsFollow =
      new QCheckBox(QCoreApplication::translate("JointNaming", "Rename a joint when its t&ype changes"));
  checks.jointsFollow->setObjectName(QStringLiteral("preferencesJointNamesFollowType"));
  checks.jointsFollow->setToolTip(QCoreApplication::translate(
      "JointNaming", "Revolute1 made rigid becomes Rigid1; a name you gave stays"));
  checks.linksByType =
      new QCheckBox(QCoreApplication::translate("JointNaming", "Name new &motion links after their type"));
  checks.linksByType->setObjectName(QStringLiteral("preferencesMotionLinkNamesByType"));
  checks.linksByType->setToolTip(
      QCoreApplication::translate("JointNaming", "A new motion link is named after its type, such as Gears1"));
  checks.linksFollow =
      new QCheckBox(QCoreApplication::translate("JointNaming", "Rename a motion lin&k when its type changes"));
  checks.linksFollow->setObjectName(QStringLiteral("preferencesMotionLinkNamesFollowType"));
  checks.linksFollow->setToolTip(QCoreApplication::translate(
      "JointNaming", "Gears1 made a rack and pinion becomes RackPinion1; a name you gave stays"));
  checks.jointsByType->setChecked(namesByType(KindNaming::Joints));
  checks.jointsFollow->setChecked(namesFollowType(KindNaming::Joints));
  checks.linksByType->setChecked(namesByType(KindNaming::MotionLinks));
  checks.linksFollow->setChecked(namesFollowType(KindNaming::MotionLinks));
  // The second under its first, indented to the first's text.
  const int indent = checks.box->style()->pixelMetric(QStyle::PM_IndicatorWidth) +
                     checks.box->style()->pixelMetric(QStyle::PM_CheckBoxLabelSpacing);
  const auto indented = [indent](QCheckBox* box) {
    auto* row = new QHBoxLayout;
    row->setContentsMargins(0, 0, 0, 0);
    row->addSpacing(indent);
    row->addWidget(box);
    row->addStretch(1);
    return row;
  };
  grid->addWidget(checks.jointsByType, 0, 0);
  grid->addLayout(indented(checks.jointsFollow), 1, 0);
  grid->addWidget(checks.linksByType, 0, 1);
  grid->addLayout(indented(checks.linksFollow), 1, 1);
  grid->setColumnStretch(2, 1);
  // A second only while its first is on.
  const auto follow = [](QCheckBox* first, QCheckBox* second) {
    second->setEnabled(first->isChecked());
    QObject::connect(first, &QCheckBox::toggled, second, &QCheckBox::setEnabled);
  };
  follow(checks.jointsByType, checks.jointsFollow);
  follow(checks.linksByType, checks.linksFollow);
  return checks;
}

bool applyKindNamingChecks(const KindNamingChecks& checks) {
  bool changed = save(byTypeKey(KindNaming::Joints), checks.jointsByType->isChecked());
  changed = save(followKey(KindNaming::Joints), checks.jointsFollow->isChecked()) || changed;
  changed = save(byTypeKey(KindNaming::MotionLinks), checks.linksByType->isChecked()) || changed;
  changed = save(followKey(KindNaming::MotionLinks), checks.linksFollow->isChecked()) || changed;
  return changed;
}

} // namespace mitcad
