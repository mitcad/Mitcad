// SPDX-License-Identifier: MIT
#include "CamSavePlace.hpp"

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QObject>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../print/LibraryPlaces.hpp"

namespace mitcad::cam {

std::optional<SavePlace> askSavePlace(QWidget* parent, const QString& title, const QString& text,
                                      const QString& name, bool inProject) {
  if (!inProject) {
    bool accepted = false;
    const QString typed = dialogText(parent, title, text, name, &accepted).simplified();
    if (!accepted || typed.isEmpty()) {
      return std::nullopt;
    }
    return SavePlace{typed, QStringLiteral("user")};
  }
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camSaveDialog"));
  dialog.setWindowTitle(title);
  auto* layout = new QVBoxLayout(&dialog);
  auto* said = new QLabel(text);
  said->setWordWrap(true);
  layout->addWidget(said);
  auto* field = new QLineEdit(name);
  field->setObjectName(QStringLiteral("camSaveName"));
  said->setBuddy(field);
  field->selectAll();
  layout->addWidget(field);
  auto* form = new QFormLayout;
  auto* where = new QComboBox;
  where->setObjectName(QStringLiteral("camSaveLibrary"));
  where->setToolTip(QObject::tr("This project: everyone who has the project gets it with it"));
  // My library first: where it went before there was a choice.
  for (const QString& place : {QStringLiteral("user"), QStringLiteral("project")}) {
    where->addItem(placeName(place), place);
  }
  form->addRow(QObject::tr("Save In"), where);
  layout->addLayout(form);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  prepareModal(&dialog);
  field->setFocus();
  const int answer = execDialog(&dialog);
  const QString typed = field->text().simplified();
  if (answer != QDialog::Accepted || typed.isEmpty()) {
    return std::nullopt;
  }
  const QString library = where->currentData().toString();
  qInfo().noquote() << QStringLiteral("CAM save in: %1").arg(library);
  return SavePlace{typed, library};
}

QString savedWhere(const QString& library) {
  return library == QStringLiteral("project") ? QObject::tr("in this project's library")
                                              : QObject::tr("in your library");
}

} // namespace mitcad::cam
