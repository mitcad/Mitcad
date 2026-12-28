// SPDX-License-Identifier: MIT
#include "CommandKeyTexts.hpp"

#include <memory>

#include <QAction>
#include <QKeySequence>
#include <QList>
#include <QObject>

#include "CommandRegistry.hpp"

namespace mitcad {
namespace {

const QString kExtrude = QStringLiteral("solid.extrude");
const QString kConstruction = QStringLiteral("sketch.construction");

} // namespace

void followCommandKeys(const CommandRegistry& registry, const QString& id, QObject* receiver,
                       const std::function<void()>& update) {
  update();
  const QAction* action = registry.action(id);
  if (action == nullptr) {
    return;
  }
  // An action changes for more than its keys (enabled, its tooltip).
  const auto shown = std::make_shared<QList<QKeySequence>>(action->shortcuts());
  QObject::connect(action, &QAction::changed, receiver, [action, shown, update] {
    const QList<QKeySequence> keys = action->shortcuts();
    if (keys != *shown) {
      *shown = keys;
      update();
    }
  });
}

QString sketchFinishedHint(const CommandRegistry& registry) {
  //: %1 the command Extrude with its key, if it has one: "Extrude (E)".
  return QObject::tr("%1 a profile, or create another sketch.").arg(registry.shortcutHint(kExtrude));
}

QString insertedSketchHint(const CommandRegistry& registry, const QString& name) {
  //: %1 a file's name, %2 the command Extrude with its key, if it has one: "Extrude (E)".
  return QObject::tr("Inserted %1. %2 a profile of it.").arg(name, registry.shortcutHint(kExtrude));
}

QString insertedLayersHint(const CommandRegistry& registry, const QString& name, int sketches) {
  const QString extrude = registry.shortcutHint(kExtrude);
  if (sketches == 1) {
    //: %1 a file's name, %2 the command Extrude with its key, if it has one: "Extrude (E)".
    return QObject::tr("Inserted %1 into a sketch of its layer. %2 a profile of it.").arg(name, extrude);
  }
  //: %1 a file's name, %2 a number, %3 the command Extrude with its key, if it has one: "Extrude (E)".
  return QObject::tr("Inserted %1 into %2 sketches, one per layer. %3 a profile of them.")
      .arg(name, QString::number(sketches), extrude);
}

QString insertedRegionsHint(const CommandRegistry& registry, const QString& name) {
  //: %1 a file's name, %2 the command Extrude with its key, if it has one: "Extrude (E)".
  return QObject::tr("Inserted %1: its filled regions are selected. %2 them.").arg(name, registry.shortcutHint(kExtrude));
}

QString insertedProfileHint(const CommandRegistry& registry, const QString& name) {
  //: %1 a file's name, %2 the command Extrude with its key, if it has one: "Extrude (E)".
  return QObject::tr("Inserted %1: its profile is selected. %2 it.").arg(name, registry.shortcutHint(kExtrude));
}

QString constructionLabel(const CommandRegistry& registry) { return registry.shortcutHint(kConstruction); }

QString constructionModeHint(const CommandRegistry& registry, bool construction) {
  const QString key = registry.shortcutAside(kConstruction);
  //: %1 a space and the command's key, " (X)", or nothing when it has none.
  return (construction ? QObject::tr("New geometry is construction geometry%1.")
                       //: %1 a space and the command's key, " (X)", or nothing when it has none.
                       : QObject::tr("New geometry is normal geometry%1."))
      .arg(key);
}

QString projectConstructionHint(const CommandRegistry& registry, bool construction) {
  const QString key = registry.shortcutAside(kConstruction);
  //: %1 a space and the command's key, " (X)", or nothing when it has none.
  return (construction ? QObject::tr("Project: the next picks are construction geometry%1.")
                       //: %1 a space and the command's key, " (X)", or nothing when it has none.
                       : QObject::tr("Project: the next picks are normal geometry%1."))
      .arg(key);
}

QString keepSelectionTooltip(const CommandRegistry& registry) {
  //: %1 the command Construction with its key in parentheses, such as (X), if it has one.
  return QObject::tr("Keep the selected geometry selected after a constraint, for the next constraint or %1")
      .arg(constructionLabel(registry));
}

} // namespace mitcad
