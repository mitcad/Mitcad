// SPDX-License-Identifier: MIT
#include "NewDesignPreset.hpp"

#include <utility>

#include <QCheckBox>
#include <QJsonDocument>
#include <QJsonValue>
#include <QMessageBox>
#include <QObject>
#include <QPushButton>
#include <QSettings>
#include <QtGlobal>

#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"

namespace mitcad {

namespace {

// The setting of the own presets (mitcad#4973): a JSON list of {name, policy}.
const QString kOwnPresets = QStringLiteral("designPolicy/ownPresets");

const QStringList& builtInIds() {
  // Drawing Only (mitcad#5815) after Component, whose start it follows.
  static const QStringList ids{QStringLiteral("hybrid"), QStringLiteral("assembly"), QStringLiteral("part"),
                               QStringLiteral("drawing")};
  return ids;
}

// An own preset's name as the list has it (any case), or an empty text.
QString ownName(const QString& id) {
  if (id.trimmed().isEmpty()) {
    return {};
  }
  for (const OwnDesignPreset& preset : ownDesignPresets()) {
    if (preset.name.compare(id.trimmed(), Qt::CaseInsensitive) == 0) {
      return preset.name;
    }
  }
  return {};
}

} // namespace

QList<OwnDesignPreset> ownDesignPresets() {
  const QSettings settings;
  const QJsonArray list = QJsonDocument::fromJson(settings.value(kOwnPresets).toString().toUtf8()).array();
  QList<OwnDesignPreset> out;
  for (const QJsonValue& value : list) {
    const QJsonObject item = value.toObject();
    const QString name = item.value(QStringLiteral("name")).toString().trimmed();
    if (name.isEmpty() || !item.value(QStringLiteral("policy")).isObject()) {
      continue;
    }
    out.append({name, item.value(QStringLiteral("policy")).toObject()});
  }
  return out;
}

QJsonArray ownDesignPresetsJson(const QList<OwnDesignPreset>& presets) {
  QJsonArray list;
  for (const OwnDesignPreset& preset : presets) {
    list.append(QJsonObject{{QStringLiteral("name"), preset.name}, {QStringLiteral("policy"), preset.policy}});
  }
  return list;
}

void writeOwnDesignPresets(const QList<OwnDesignPreset>& presets) {
  QSettings settings;
  if (presets.isEmpty()) {
    settings.remove(kOwnPresets);
    return;
  }
  settings.setValue(kOwnPresets,
                    QString::fromUtf8(QJsonDocument(ownDesignPresetsJson(presets)).toJson(QJsonDocument::Compact)));
}

QStringList newDesignPresetIds() {
  QStringList ids{QStringLiteral("ask")};
  ids << builtInIds();
  for (const OwnDesignPreset& preset : ownDesignPresets()) {
    ids << preset.name;
  }
  return ids;
}

bool isBuiltInDesignPresetId(const QString& id) { return builtInIds().contains(id); }

bool isDesignPresetId(const QString& id) { return isBuiltInDesignPresetId(id) || !ownName(id).isEmpty(); }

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
  if (id == QStringLiteral("drawing")) {
    return QObject::tr("Drawing Only");
  }
  if (id.isEmpty() || id == QStringLiteral("ask")) {
    return QObject::tr("Ask every time");
  }
  // An own preset, also one a project stores that is not among the user's.
  return id;
}

std::optional<QString> rememberedDesignPreset() {
  const QString environment = qEnvironmentVariable("MITCAD_DESIGN_PRESET").trimmed();
  if (environment == QStringLiteral("ask")) {
    return std::nullopt;
  }
  if (isDesignPresetId(environment)) {
    return isBuiltInDesignPresetId(environment) ? environment : ownName(environment);
  }
  const QString preference = GeneralSettings::load().newDesignPreset;
  if (isBuiltInDesignPresetId(preference)) {
    return preference;
  }
  // An own preset deleted since is the question.
  const QString own = ownName(preference);
  if (!own.isEmpty()) {
    return own;
  }
  return std::nullopt;
}

NewDesignPresetOffer allDesignPresetsOffer() {
  NewDesignPresetOffer offer;
  offer.presets = newDesignPresetIds().mid(1);
  offer.defaultPreset = QStringLiteral("hybrid");
  return offer;
}

std::optional<NewDesignPresetAnswer> askNewDesignPreset(QWidget* parent) {
  return askNewDesignPreset(parent, allDesignPresetsOffer());
}

std::optional<NewDesignPresetAnswer> askNewDesignPreset(QWidget* parent, const NewDesignPresetOffer& offer) {
  QMessageBox box(QMessageBox::Question, QObject::tr("New Design"), QObject::tr("Choose a design preset."),
                  QMessageBox::NoButton, parent);
  box.setObjectName(QStringLiteral("newDesignPresetQuestion"));
  QString informative = QObject::tr("Hybrid allows every modeling operation. Assembly starts with a "
                                    "components-only root. Component keeps its sketches, features and bodies "
                                    "directly in Root, which takes no components, with outgoing links disabled. "
                                    "Drawing Only holds drawings and purchased items, no model geometry, for "
                                    "schematics kept with an assembly.");
  if (!offer.note.isEmpty()) {
    informative += QStringLiteral("\n\n") + offer.note;
  }
  box.setInformativeText(informative);
  QList<std::pair<QPushButton*, QString>> buttons;
  for (const QString& preset : offer.presets) {
    QPushButton* button = nullptr;
    if (preset == QStringLiteral("hybrid")) {
      button = box.addButton(QObject::tr("&Hybrid"), QMessageBox::AcceptRole);
      button->setObjectName(QStringLiteral("newDesignPresetHybrid"));
    } else if (preset == QStringLiteral("assembly")) {
      button = box.addButton(QObject::tr("&Assembly"), QMessageBox::AcceptRole);
      button->setObjectName(QStringLiteral("newDesignPresetAssembly"));
    } else if (preset == QStringLiteral("part")) {
      button = box.addButton(QObject::tr("&Component"), QMessageBox::AcceptRole);
      button->setObjectName(QStringLiteral("newDesignPresetComponent"));
    } else if (preset == QStringLiteral("drawing")) {
      // Drawing Only (mitcad#5815).
      button = box.addButton(QObject::tr("&Drawing Only"), QMessageBox::AcceptRole);
      button->setObjectName(QStringLiteral("newDesignPresetDrawingOnly"));
    } else {
      // An own preset: its name, an ampersand in it shown as it is.
      QString text = preset;
      button = box.addButton(text.replace(QLatin1Char('&'), QStringLiteral("&&")), QMessageBox::AcceptRole);
      button->setObjectName(QStringLiteral("newDesignPresetOwn"));
      button->setProperty("preset", preset);
    }
    buttons.append({button, preset});
    if (preset == offer.defaultPreset) {
      box.setDefaultButton(button);
    }
  }
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  QCheckBox* remember = nullptr;
  if (offer.remember) {
    remember = new QCheckBox(QObject::tr("&Remember my choice"), &box);
    remember->setObjectName(QStringLiteral("newDesignPresetRemember"));
    remember->setToolTip(QObject::tr("Default design preset on the General page of Tools › Preferences asks again"));
    box.setCheckBox(remember);
  }
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  NewDesignPresetAnswer answer;
  for (const auto& [button, preset] : buttons) {
    if (box.clickedButton() == button) {
      answer.preset = preset;
    }
  }
  if (answer.preset.isEmpty()) {
    return std::nullopt;
  }
  answer.remember = remember != nullptr && remember->isChecked();
  return answer;
}

ProjectDesignPolicy projectDesignPolicyOf(const QJsonObject& shared) {
  ProjectDesignPolicy policy;
  const QJsonValue value = shared.value(QStringLiteral("design_policy"));
  if (!value.isObject()) {
    return policy;
  }
  const QJsonObject object = value.toObject();
  policy.present = true;
  policy.defaultPreset = object.value(QStringLiteral("default")).toString(QStringLiteral("hybrid"));
  policy.enforced = object.value(QStringLiteral("enforced")).toBool();
  for (const QJsonValue& id : object.value(QStringLiteral("allowed")).toArray()) {
    policy.allowed << id.toString();
  }
  if (policy.enforced && policy.allowed.isEmpty()) {
    policy.allowed << policy.defaultPreset;
  }
  policy.summary = object.value(QStringLiteral("summary")).toString();
  policy.presets = object.value(QStringLiteral("presets")).toArray();
  return policy;
}

std::optional<NewDesignPresetOffer> projectPresetOffer(const ProjectDesignPolicy& policy, QString* chosen) {
  if (policy.enforced && policy.allowed.size() == 1) {
    if (chosen != nullptr) {
      *chosen = policy.allowed.first();
    }
    return std::nullopt;
  }
  NewDesignPresetOffer offer;
  offer.remember = false;
  offer.defaultPreset = policy.defaultPreset;
  if (policy.enforced) {
    offer.presets = policy.allowed;
    QStringList labels;
    for (const QString& id : policy.allowed) {
      labels << newDesignPresetLabel(id);
    }
    offer.note = QObject::tr("This project's design policy allows only these presets: %1.")
                     .arg(labels.join(QStringLiteral(", ")));
  } else {
    offer.presets = newDesignPresetIds().mid(1);
    // An own preset the project stores that the user does not have.
    if (!offer.presets.contains(policy.defaultPreset)) {
      offer.presets << policy.defaultPreset;
    }
    offer.note = QObject::tr("This project's design policy starts new designs as %1.")
                     .arg(newDesignPresetLabel(policy.defaultPreset));
  }
  return offer;
}

} // namespace mitcad
