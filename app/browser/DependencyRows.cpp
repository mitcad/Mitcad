// SPDX-License-Identifier: MIT
#include "DependencyRows.hpp"

#include "CamRows.hpp"
#include "DependenciesDialog.hpp"
#include "DocumentSnapshot.hpp"

namespace mitcad {

bool isCamDependency(const QJsonObject& node) {
  const QString kind = node.value(QStringLiteral("kind")).toString();
  return kind == QStringLiteral("cam_setup") || kind == QStringLiteral("cam_operation");
}

QJsonObject camDependencyTarget(const QJsonObject& node) {
  if (!isCamDependency(node)) {
    return {};
  }
  return {{node.value(QStringLiteral("kind")).toString(), node.value(QStringLiteral("id"))}};
}

QString camDependencyReason(const QString& reason) {
  if (reason == QStringLiteral("stock")) {
    return DependenciesDialog::tr("Stock");
  }
  if (reason == QStringLiteral("fixture")) {
    return DependenciesDialog::tr("Fixture");
  }
  if (reason == QStringLiteral("work_zero")) {
    return DependenciesDialog::tr("Work zero");
  }
  if (reason == QStringLiteral("setup")) {
    return DependenciesDialog::tr("Setup");
  }
  if (reason == QStringLiteral("operation")) {
    return DependenciesDialog::tr("Operation");
  }
  if (reason == QStringLiteral("nest")) {
    return DependenciesDialog::tr("Nest");
  }
  if (reason == QStringLiteral("toolpath_pattern")) {
    return DependenciesDialog::tr("Toolpath pattern");
  }
  return {};
}

QString dependencyUserText(const QJsonObject& user) {
  QJsonObject node = user;
  if (user.contains(QStringLiteral("cam_operation"))) {
    node.insert(QStringLiteral("kind"), QStringLiteral("cam_operation"));
  }
  return dependencyNodeText(node);
}

QString dependencyNodeIcon(const QJsonObject& node, const QString& camState) {
  const QString kind = node.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("feature")) {
    return featureIcon(node.value(QStringLiteral("type")).toString());
  }
  if (kind == QStringLiteral("parameter")) {
    return QStringLiteral("parameters");
  }
  if (kind == QStringLiteral("component") || kind == QStringLiteral("occurrence")) {
    return QStringLiteral("component");
  }
  if (kind == QStringLiteral("origin")) {
    return QStringLiteral("offset-plane");
  }
  if (kind == QStringLiteral("link")) {
    return QStringLiteral("component-link");
  }
  if (kind == QStringLiteral("assembly")) {
    return QStringLiteral("design-assembly");
  }
  if (kind == QStringLiteral("missing")) {
    return QStringLiteral("warning");
  }
  if (kind == QStringLiteral("cam_setup")) {
    return QStringLiteral("cnc-setup");
  }
  if (kind == QStringLiteral("cam_operation")) {
    return camOperationIcon(camState);
  }
  if (kind == QStringLiteral("cam_nest")) {
    return QStringLiteral("cell-grid");
  }
  return {};
}

} // namespace mitcad
