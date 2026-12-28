// SPDX-License-Identifier: MIT
// What the rows of Dependencies… show of a setup, an operation and a nest
// of the CAM, and each row's icon (mitcad#7223; DependenciesDialog has the
// other rows' words).
#pragma once

#include <QJsonObject>
#include <QString>

namespace mitcad {

// Whether an answer's node is a setup or an operation: it has a row in the
// Browser, which a click on its row here selects, and an editor.
bool isCamDependency(const QJsonObject& node);

// Such a node as the Browser's target (CamRows.hpp): `{"cam_setup": 1}`,
// `{"cam_operation": 4}`; empty for any other node.
QJsonObject camDependencyTarget(const QJsonObject& node);

// Why a branch of the CAM depends, in words: "Stock", "Fixture", "Work
// zero", "Setup", "Operation", "Nest"; empty for another reason.
QString camDependencyReason(const QString& reason);

// One of the `dependents` query's `cam` in words: "Pocket 1 in Setup 1",
// "Setup 1", a nest's name.
QString dependencyUserText(const QJsonObject& user);

// The icon (app/icons) of a node: a feature's as the Timeline shows it, a
// setup's and an operation's as the Browser does, the operation's by its
// toolpath's `camState`.
QString dependencyNodeIcon(const QJsonObject& node, const QString& camState = QString());

} // namespace mitcad
