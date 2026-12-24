// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "SymbolList.hpp"

class QLabel;
class QLineEdit;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad::symbols {

// Tools › Libraries › Symbol Library… (mitcad#6225, app/COMMANDS.md "The
// Symbol Library"): the symbols of This Design, My Library and MitCad by
// their groups, with their pictures; those of the first two renamed,
// regrouped, given other search words, deleted, copied between the two and
// written to and read from a library file. A change of This Design is one
// undo step; My Library is this computer's.
//
// Logged for UI tests: `Symbol Library: This Design: Marks/Angle | My
// Library: none | MitCad: 64 symbols` after each reading, and `Symbol
// Library <what>: done` or `…: refused: <why>` for each change.
class SymbolLibraryDialog : public QDialog {
  Q_OBJECT

public:
  // Runs a `symbol.*` command; the reason in words when it was refused.
  using Run = std::function<QString(const QJsonObject& command, QJsonObject* result)>;

  SymbolLibraryDialog(SymbolQuery query, Run run, QWidget* parent = nullptr);

  // Reads the libraries again.
  void refresh();

signals:
  // A library changed: the other windows that list it read it again.
  void changed();

private:
  struct Chosen {
    QString library;
    QList<QJsonObject> symbols;
    QStringList ids() const;
  };
  // The selected symbols, all of one library; none when they are of more.
  Chosen chosen() const;
  // The library the selection is in, else This Design.
  QString selectedLibrary() const;
  // Runs a change, says why it was refused, and reads the libraries again.
  bool change(const QString& what, const QJsonObject& command, QJsonObject* result = nullptr);
  // What becomes of the symbols of these names in `library`: `replace`,
  // `keep_both` or `skip`; empty when cancelled.
  QString askClash(const QString& library, const QStringList& names);
  void edit();
  void remove();
  void copyTo(const QString& library);
  void exportLibrary();
  void importLibrary();
  void applyFilter();
  void updateButtons();

  SymbolQuery m_query;
  Run m_run;
  QLineEdit* m_filter = nullptr;
  QTreeWidget* m_tree = nullptr;
  QLabel* m_problems = nullptr;
  QPushButton* m_edit = nullptr;
  QPushButton* m_delete = nullptr;
  QPushButton* m_toDesign = nullptr;
  QPushButton* m_toMy = nullptr;
  QPushButton* m_export = nullptr;
  QPushButton* m_import = nullptr;
};

} // namespace mitcad::symbols
