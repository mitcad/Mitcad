// SPDX-License-Identifier: MIT
#pragma once

// The question of Save as Holder, Save as Fixture and Save as Template
// (mitcad#7226): the item's name and, in a project, the library it goes to:
// My library, as before, or This project. Outside a project it is the name
// alone.

#include <optional>

#include <QString>

class QWidget;

namespace mitcad::cam {

struct SavePlace {
  QString name;
  QString library; // `user` or `project`, as the save commands take it
};

// None when it was cancelled or the name left empty. `text` says what is
// saved and ends with the name's label.
std::optional<SavePlace> askSavePlace(QWidget* parent, const QString& title, const QString& text,
                                      const QString& name, bool inProject);

// "in My library", "in this project's library": the end of what a save
// reports.
QString savedWhere(const QString& library);

} // namespace mitcad::cam
