// SPDX-License-Identifier: MIT
#include "NewDesignPreset.hpp"

#include <QCheckBox>
#include <QMessageBox>
#include <QObject>
#include <QPushButton>
#include <QtGlobal>

#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"

namespace mitcad {

QStringList newDesignPresetIds() {
  return {QStringLiteral("ask"), QStringLiteral("hybrid"), QStringLiteral("assembly"), QStringLiteral("part")};
}

bool isDesignPresetId(const QString& id) {
  return id == QStringLiteral("hybrid") || id == QStringLiteral("assembly") || id == QStringLiteral("part");
}

QString newDesignPresetLabel(const QString& id) {
  if (id == QStringLiteral("hybrid")) {
    return QObject::tr("Hybrid");
  }
  if (id == QStringLiteral("assembly")) {
    return QObject::tr("Assembly");
  }
  if (id == QStringLiteral("part")) {
    return QObject::tr("Component");
  }
  return QObject::tr("Ask every time");
}

std::optional<QString> rememberedDesignPreset() {
  const QString environment = qEnvironmentVariable("MITCAD_DESIGN_PRESET").trimmed();
  if (environment == QStringLiteral("ask")) {
    return std::nullopt;
  }
  if (isDesignPresetId(environment)) {
    return environment;
  }
  const QString preference = GeneralSettings::load().newDesignPreset;
  if (isDesignPresetId(preference)) {
    return preference;
  }
  return std::nullopt;
}

std::optional<NewDesignPresetAnswer> askNewDesignPreset(QWidget* parent) {
  QMessageBox box(QMessageBox::Question, QObject::tr("New Design"), QObject::tr("Choose a design preset."),
                  QMessageBox::NoButton, parent);
  box.setObjectName(QStringLiteral("newDesignPresetQuestion"));
  box.setInformativeText(QObject::tr("Hybrid allows every modeling operation. Assembly starts with a "
                                     "components-only root. Component keeps its sketches, features and bodies "
                                     "directly in Root, which takes no components, with outgoing links disabled."));
  QPushButton* hybrid = box.addButton(QObject::tr("&Hybrid"), QMessageBox::AcceptRole);
  hybrid->setObjectName(QStringLiteral("newDesignPresetHybrid"));
  QPushButton* assembly = box.addButton(QObject::tr("&Assembly"), QMessageBox::AcceptRole);
  assembly->setObjectName(QStringLiteral("newDesignPresetAssembly"));
  QPushButton* component = box.addButton(QObject::tr("&Component"), QMessageBox::AcceptRole);
  component->setObjectName(QStringLiteral("newDesignPresetComponent"));
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  auto* remember = new QCheckBox(QObject::tr("&Remember my choice"), &box);
  remember->setObjectName(QStringLiteral("newDesignPresetRemember"));
  remember->setToolTip(QObject::tr("Default design preset on the General page of Tools › Preferences asks again"));
  box.setCheckBox(remember);
  box.setDefaultButton(hybrid);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  NewDesignPresetAnswer answer;
  if (box.clickedButton() == hybrid) {
    answer.preset = QStringLiteral("hybrid");
  } else if (box.clickedButton() == assembly) {
    answer.preset = QStringLiteral("assembly");
  } else if (box.clickedButton() == component) {
    answer.preset = QStringLiteral("part");
  } else {
    return std::nullopt;
  }
  answer.remember = remember->isChecked();
  return answer;
}

} // namespace mitcad
