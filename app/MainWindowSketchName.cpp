// SPDX-License-Identifier: MIT
// The open sketch's name in the title row of the Sketch Palette and the 3D
// Sketch Palette (mitcad#6699, GitHub mitcad/Mitcad#1925;
// app/command-notes/feature-name-in-panel.md). What is typed there is kept with the
// open sketch, also when it turns into a 3D sketch or back, and given by
// Finish Sketch: rename_feature merged into the edit's one undo step, a new
// sketch's into its creation. Cancel Sketch drops it.
#include "MainWindow.hpp"

#include <exception>

#include <QDebug>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "framework/FeatureName.hpp"
#include "framework/FeatureNameField.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/Sketch3dPalette.hpp"
#include "sketch/SketchController.hpp"
#include "sketch/SketchPalette.hpp"

namespace mitcad {

void MainWindow::setUpSketchName() {
  SketchNaming naming;
  naming.name = [this] { return openSketchName(); };
  naming.typed = [this](const QString& text) {
    m_sketchNameTyped = text;
    refreshSketchName();
  };
  naming.left = [this] { m_viewer->setFocus(); };
  m_palette->setNaming(naming);
  m_palette3d->setNaming(naming);
}

FeatureName MainWindow::openSketchName() const {
  FeatureName name;
  const QString uid = editingSketchUid();
  const bool spatial = m_sketch3d != nullptr && m_sketch3d->isActive();
  if (uid.isEmpty() || (!spatial && m_sketch->openBlockIsTemporary())) {
    return name; // a block's own sketch goes with its edit
  }
  name.shown = true;
  name.sketch = true;
  name.kind = spatial ? tr("3D Sketch") : tr("Sketch");
  name.existing = true;
  name.name = editingSketchName();
  name.typed = m_sketchNameTyped;
  const QString type = spatial ? QStringLiteral("spatial_sketch") : QStringLiteral("sketch");
  const QString key = QStringList{m_mcpDocumentId, uid, type, name.name}.join(QLatin1Char('\n'));
  if (key != m_sketchDefaultNameKey && !modelBusy()) {
    try {
      m_sketchDefaultName = queryObject({{QStringLiteral("query"), QStringLiteral("default_feature_name")},
                                         {QStringLiteral("def"), QJsonObject{{QStringLiteral("type"), type}}},
                                         {QStringLiteral("uid"), uid}})
                                .value(QStringLiteral("name"))
                                .toString();
      m_sketchDefaultNameKey = key;
    } catch (const std::exception&) {
      m_sketchDefaultNameKey.clear(); // asked again when the palette shows it next
    }
  }
  if (key == m_sketchDefaultNameKey) {
    name.defaultName = m_sketchDefaultName;
  }
  return name;
}

void MainWindow::refreshSketchName() {
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    m_palette3d->refreshName();
  } else {
    m_palette->refreshName();
  }
}

QString MainWindow::giveSketchName(const QString& uid) {
  const QString name = openSketchName().toGive();
  if (name.isEmpty() || !runCommand({{QStringLiteral("cmd"), QStringLiteral("rename_feature")},
                                     {QStringLiteral("uid"), uid},
                                     {QStringLiteral("name"), name}})) {
    return {};
  }
  if (!m_sketchCreation.isEmpty()) {
    m_sketchCreation = QStringLiteral("Add ") + name; // the one undo step's label
  }
  m_sketchNameTyped.reset();
  qDebug().noquote() << QStringLiteral("Sketch named %1 in its palette").arg(name);
  return name;
}

bool MainWindow::dropSketchName() {
  const QString name = openSketchName().toGive();
  if (name.isEmpty()) {
    return false;
  }
  m_sketchNameTyped.reset();
  refreshSketchName();
  qDebug().noquote() << QStringLiteral("Undo: the name %1 typed in the palette taken back").arg(name);
  return true;
}

void MainWindow::keepKeyboardInView(const QWidget* palette) {
  // The palette stays when its sketch is left and remembers which of its
  // widgets had the keyboard last: shown in place of a page that has it, it
  // gets it back, and a tool's letter would be typed into the name.
  auto* field = qobject_cast<FeatureNameField*>(palette->window()->focusWidget());
  if (field != nullptr && palette->isAncestorOf(field)) {
    field->clearFocus();
    m_viewer->setFocus();
  }
}

} // namespace mitcad
