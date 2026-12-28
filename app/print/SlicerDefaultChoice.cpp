// SPDX-License-Identifier: MIT
#include "SlicerDefaultChoice.hpp"

#include <QColorDialog>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QPushButton>
#include <QSignalBlocker>
#include <QVariant>

#include "../framework/Dialogs.hpp"

namespace mitcad {
namespace {

// The words of an unset field.
QString slicerDefault() { return QCoreApplication::translate("mitcad::SettingField", "Slicer default"); }

} // namespace

void offerSlicerDefault(QComboBox* combo, bool offered) {
  const bool there = combo->count() > 0 && !combo->itemData(0).isValid();
  if (there == offered) {
    return;
  }
  const QSignalBlocker block(combo);
  const int shown = combo->currentIndex();
  if (offered) {
    combo->insertItem(0, slicerDefault());
    combo->setCurrentIndex(shown < 0 ? -1 : shown + 1);
  } else {
    combo->removeItem(0);
    combo->setCurrentIndex(shown <= 0 ? -1 : shown - 1);
  }
}

void addSlicerDefaultButton(QDialogButtonBox* buttons, const std::function<void()>& chosen) {
  QPushButton* button = buttons->addButton(slicerDefault(), QDialogButtonBox::ResetRole);
  button->setObjectName(QStringLiteral("slicerDefault"));
  button->setAutoDefault(false);
  QObject::connect(button, &QPushButton::clicked, buttons, [chosen] { chosen(); });
}

std::optional<QColor> pickColorOrSlicerDefault(const QColor& initial, QWidget* parent, const QString& title) {
  // Qt's own dialog: the system's takes no button of ours.
  QColorDialog dialog(parent);
  dialog.setOption(QColorDialog::DontUseNativeDialog);
  dialog.setWindowTitle(title);
  dialog.setCurrentColor(initial);
  bool cleared = false;
  if (auto* buttons = dialog.findChild<QDialogButtonBox*>()) {
    addSlicerDefaultButton(buttons, [&dialog, &cleared] {
      cleared = true;
      dialog.reject();
    });
  }
  prepareModal(&dialog);
  const int answer = execDialog(&dialog);
  if (cleared) {
    return QColor();
  }
  return answer == QDialog::Accepted ? std::optional<QColor>(dialog.selectedColor()) : std::nullopt;
}

} // namespace mitcad
