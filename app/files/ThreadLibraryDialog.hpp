// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QJsonObject>
#include <QJsonValue>

#include <functional>

class QLabel;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

class DocumentHost;

// Tools › Libraries › Thread Library… (mitcad#4520, app/COMMANDS.md
// "Thread Library"): the thread lists of My library and This project with
// their sizes, the lists that did not load, and the design's uses with a
// newer library size. Every change is a model command
// (`thread_library.*`, core/model-api/src/reference/holes-machine-elements.md "Thread libraries of
// one's own"), one undo step that writes the list files back; the window
// reads the folders again after each one and on Refresh.
class ThreadLibraryDialog : public QDialog {
  Q_OBJECT

public:
  using Query = std::function<QJsonValue(const QJsonObject&)>;

  ThreadLibraryDialog(DocumentHost& host, Query query, QWidget* parent = nullptr);

  // Reads the libraries again (Refresh).
  void refresh();

private:
  // The selected row's data: `library`, and `list`, `stamp`, `id` where it
  // has them.
  QJsonObject selected() const;
  // The place a new list or an import goes to: the selection's, else My
  // library.
  QString selectedPlace() const;
  QJsonObject withProject(QJsonObject command) const;
  bool run(const QJsonObject& command, QJsonObject* result = nullptr);
  QJsonObject query(const QJsonObject& request) const;

  void newList();
  void newSize();
  void duplicate();
  void editSize();
  void remove();
  void copyToOtherPlace();
  void exportList();
  void importList();
  void showFolder();
  void update(bool all);
  void keep();
  void updateButtons();
  // The log lines a UI test reads (mitcad#4647): the tree as shown after
  // each reading, and the selected row.
  void logTree() const;
  void logSelection() const;

  DocumentHost& m_host;
  Query m_query;
  QJsonObject m_library;
  QTreeWidget* m_tree = nullptr;
  QLabel* m_problems = nullptr;
  QTreeWidget* m_updates = nullptr;
  QPushButton* m_newSize = nullptr;
  QPushButton* m_duplicate = nullptr;
  QPushButton* m_edit = nullptr;
  QPushButton* m_delete = nullptr;
  QPushButton* m_copy = nullptr;
  QPushButton* m_export = nullptr;
  QPushButton* m_update = nullptr;
  QPushButton* m_updateAll = nullptr;
  QPushButton* m_keep = nullptr;
};

} // namespace mitcad
