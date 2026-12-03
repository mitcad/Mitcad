// SPDX-License-Identifier: MIT
#pragma once

// Circuit boards' 3D model folders (mitcad#3110, app/COMMANDS.md "Circuit
// boards: 3D model folders for variables"): Preferences › Assembly's
// folders for the variables a board's 3D model paths use, a built-in
// library variable pointed at another folder or a name of the user's own,
// which Insert Board, Update Link, opening a design and the links' check
// read. Saved as import/boardModelFolders (`NAME=folder` lines), kept on
// this computer (not in Export Settings), and handed to the model at start
// and when they change.

#include <QList>
#include <QString>
#include <QWidget>

class QPushButton;
class QTableWidget;

namespace mitcad {

// A variable's name and its folder.
struct BoardModelFolder {
  QString variable;
  QString folder;

  bool operator==(const BoardModelFolder& other) const {
    return variable == other.variable && folder == other.folder;
  }
};

// The variable's name as typed, without spaces at its ends and without
// the `${…}` or `$(…)` around it.
QString boardVariableName(const QString& typed);

// The folders saved (none the first time).
QList<BoardModelFolder> savedBoardModelFolders();

// Saves them and hands them to the model.
void saveBoardModelFolders(const QList<BoardModelFolder>& folders);

// Hands the saved folders to the model (at start).
void applyBoardModelFolders();

// The row of Preferences › Assembly: a table of Variable and Folder,
// Add… (chooses a folder and starts the name's cell) and Remove.
class BoardModelFoldersBox : public QWidget {
  Q_OBJECT

public:
  explicit BoardModelFoldersBox(QWidget* parent = nullptr);

  // The rows with a name and a folder, as the table shows them.
  QList<BoardModelFolder> chosen() const;
  // Saves them when they changed and logs "Preferences: circuit board
  // model folders <NAME=folder, …|none>".
  void apply();

signals:
  void changed();

private:
  void addRow(const QString& variable, const QString& folder);

  QTableWidget* m_table = nullptr;
  QPushButton* m_add = nullptr;
  QPushButton* m_remove = nullptr;
};

} // namespace mitcad
