// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QTimer>

class QLabel;
class QLineEdit;
class QListWidget;

namespace mitcad {

// Search in the Notebook (mitcad#8137): text on every page of the design,
// each line it stands on as a row; a click opens the page there. Not modal.
// For UI tests it logs "Notebook search: 3 found".
class NotebookSearch : public QDialog {
  Q_OBJECT

public:
  explicit NotebookSearch(QWidget* parent);
  // The `notebook_search` query's answer for these words.
  std::function<QJsonObject(const QString& words)> find;
  std::function<QString(const QString& page)> nameOf;
  std::function<void(const QString& page, int line)> open;

protected:
  void showEvent(QShowEvent* event) override;

private:
  void search();

  QLineEdit* m_words = nullptr;
  QListWidget* m_list = nullptr;
  QLabel* m_count = nullptr;
  QTimer m_wait;
  QJsonArray m_found;
};

} // namespace mitcad
