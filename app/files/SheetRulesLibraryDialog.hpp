// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QStringList>

#include "../print/PrintItemsHost.hpp"

class QLabel;
class QLineEdit;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;
class QWidget;

namespace mitcad {

class DocumentHost;

// Tools › Libraries › Sheet Rules Library… (mitcad#6984,
// app/command-notes/sheet-rules-library.md): the sheet rules of the design,
// of This project, of My library and the built-in ones, each place a heading
// with its count and in it the categories. Every change is a model command
// (`sheet_rules_library.*`, core/model-api/src/reference/sheet-metal.md
// "The Sheet Rules Library"), one undo step that writes the item files back.
// With no design open it works on the libraries alone, as the Materials
// manager does (ManagerHosts).
class SheetRulesLibraryDialog : public QDialog {
  Q_OBJECT

public:
  SheetRulesLibraryDialog(DocumentHost& host, QWidget* parent = nullptr);

  // Reads the libraries and the design again (Refresh).
  void refresh();

private:
  // What the selected row is: a place's or a category's heading, rules of a
  // library, or rules of the design.
  struct Row {
    QString place; // design, project, user or built_in
    QString category;
    bool heading = false;
    bool categoryHeading = false;
    QJsonObject item; // the query's entry; empty for a heading
    bool isRules() const { return !item.isEmpty(); }
    bool ofDesign() const { return place == QStringLiteral("design"); }
    bool writable() const { return place == QStringLiteral("user") || place == QStringLiteral("project"); }
  };

  Row selected() const;
  // Selects the row of `key`, for the next refresh.
  void selectNext(const QString& key) { m_current = key; }
  bool inProject() const { return !m_project.isEmpty(); }
  QJsonObject withProject(QJsonObject command) const;
  // Runs a command and reads the libraries again; false with refusal().
  bool run(const QJsonObject& command, QJsonObject* result = nullptr);
  void setMessage(const QString& message);
  QString shownName(const Row& row) const;
  // The place New… and Import… go to: the selected one, else asked.
  QString targetPlace(QPushButton* button, const QString& logName);

  void showList();
  void addPlace(const QString& place, const QJsonArray& items);
  QTreeWidgetItem* addRules(QTreeWidgetItem* under, const Row& row);
  bool listed(const Row& row) const;
  void showUpdates();
  void updateButtons();
  void logList() const;
  void logSelection() const;
  // Asks once about the selected design rules with a newer version.
  void askChanged();

  void newRules();
  void editRules();
  void renameRules();
  void duplicateRules();
  void deleteRules();
  void copyRules();
  void detachRules();
  void importRules();
  void exportRules();
  void showFolder();
  void takeUpdates(bool all);
  void keepUpdates();
  bool openForm(const QString& title, const QString& place, const QJsonObject& item);
  QJsonArray selectedUpdates() const;

  ManagerHosts m_hosts;
  DocumentHost& m_document;
  QString m_project;
  QJsonObject m_library; // the query's answer
  QHash<QString, Row> m_rows;
  QString m_current;  // the selected row's key
  QString m_refusal;  // of the last command, in words
  QSet<QString> m_asked; // the newer versions asked about in this window
  bool m_building = false;
  QLineEdit* m_search = nullptr;
  QTreeWidget* m_tree = nullptr;
  QLabel* m_message = nullptr;
  QLabel* m_problems = nullptr;
  QWidget* m_updatesPart = nullptr;
  QTreeWidget* m_updates = nullptr;
  QPushButton* m_new = nullptr;
  QPushButton* m_edit = nullptr;
  QPushButton* m_rename = nullptr;
  QPushButton* m_duplicate = nullptr;
  QPushButton* m_delete = nullptr;
  QPushButton* m_copy = nullptr;
  QPushButton* m_detach = nullptr;
  QPushButton* m_import = nullptr;
  QPushButton* m_export = nullptr;
  QPushButton* m_folder = nullptr;
  QPushButton* m_update = nullptr;
  QPushButton* m_updateAll = nullptr;
  QPushButton* m_keep = nullptr;
};

} // namespace mitcad
