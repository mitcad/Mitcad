// SPDX-License-Identifier: MIT
#include "JointEyes.hpp"

#include <utility>

#include <QJsonObject>
#include <QVector>

namespace mitcad {

namespace {

QJsonObject jointCommand(const QString& uid, bool shown) {
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_joint_shown")},
                     {QStringLiteral("joint"), uid},
                     {QStringLiteral("shown"), shown}};
}

QJsonObject folderCommand(const QString& component, bool visible) {
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_folder_visible")},
                     {QStringLiteral("component"), component},
                     {QStringLiteral("folder"), DocumentSnapshot::folderKey(DocumentSnapshot::Folder::Joints)},
                     {QStringLiteral("visible"), visible}};
}

} // namespace

QJsonArray jointEyeCommands(const DocumentSnapshot& snapshot, const QString& component, const QString& joint,
                            bool show) {
  // The component's joints with eyes, in timeline order.
  QVector<QString> joints;
  for (const DocumentSnapshot::Feature& feature : snapshot.features) {
    if (feature.component == component && feature.isActive() && DocumentSnapshot::hasJointEye(feature)) {
      joints.append(feature.uid);
    }
  }
  const bool folderShown = snapshot.folderShown(component, DocumentSnapshot::Folder::Joints);
  QJsonArray commands;
  if (joint.isEmpty()) {
    if (folderShown != show) {
      commands.append(folderCommand(component, show));
    }
    if (!show) {
      for (const QString& uid : std::as_const(joints)) {
        if (snapshot.shownJoints.contains(uid)) {
          commands.append(jointCommand(uid, false));
        }
      }
    }
    return commands;
  }
  const bool own = snapshot.shownJoints.contains(joint);
  if (show || !folderShown) {
    if (own != show) {
      commands.append(jointCommand(joint, show));
    }
    return commands;
  }
  // Drawn with its shown folder: only this joint goes.
  commands.append(folderCommand(component, false));
  for (const QString& uid : std::as_const(joints)) {
    const bool on = snapshot.shownJoints.contains(uid);
    if (uid == joint) {
      if (on) {
        commands.append(jointCommand(uid, false));
      }
    } else if (!on) {
      commands.append(jointCommand(uid, true));
    }
  }
  return commands;
}

} // namespace mitcad
