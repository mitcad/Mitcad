// SPDX-License-Identifier: MIT
#include "NotebookSearch.hpp"

#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../agent/PrivateMark.hpp"

namespace mitcad {

NotebookSearch::NotebookSearch(QWidget* parent) : QDialog(parent) {
  setObjectName(QStringLiteral("notebookSearch"));
  setWindowTitle(tr("Search Notebook"));
  auto* layout = new QVBoxLayout(this);
  m_words = new QLineEdit(this);
  m_words->setObjectName(QStringLiteral("notebookSearchText"));
  m_words->setPlaceholderText(tr("Text on any page of the design"));
  m_words->setAccessibleName(tr("Text to find"));
  m_words->setClearButtonEnabled(true);
  layout->addWidget(m_words);
  m_list = new QListWidget(this);
  m_list->setObjectName(QStringLiteral("notebookSearchFound"));
  m_list->setAccessibleName(tr("Lines found"));
  m_list->setWordWrap(true);
  // The pages' words: in no picture an agent gets.
  agent::markPrivateFromAgents(m_list);
  layout->addWidget(m_list, 1);
  m_count = new QLabel(this);
  m_count->setTextFormat(Qt::PlainText);
  layout->addWidget(m_count);
  resize(440, 420);
  m_wait.setSingleShot(true);
  m_wait.setInterval(200);
  connect(&m_wait, &QTimer::timeout, this, [this] { search(); });
  connect(m_words, &QLineEdit::textChanged, &m_wait, qOverload<>(&QTimer::start));
  const auto chosen = [this](QListWidgetItem* item) {
    const QJsonObject found = m_found.at(m_list->row(item)).toObject();
    if (open && !found.isEmpty()) {
      open(found.value(QStringLiteral("page")).toString(), found.value(QStringLiteral("line")).toInt());
    }
  };
  connect(m_list, &QListWidget::itemClicked, this, chosen);
  connect(m_list, &QListWidget::itemActivated, this, chosen);
}

void NotebookSearch::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  m_words->setFocus();
  m_words->selectAll();
  search(); // the pages may have changed
}

void NotebookSearch::search() {
  m_wait.stop();
  m_list->clear();
  m_found = {};
  const QString words = m_words->text().trimmed();
  if (words.isEmpty()) {
    m_count->setText(QString());
    return;
  }
  const QJsonObject answer = find(words);
  m_found = answer.value(QStringLiteral("found")).toArray();
  for (const QJsonValue& value : m_found) {
    const QJsonObject found = value.toObject();
    m_list->addItem(tr("%1: %2").arg(nameOf(found.value(QStringLiteral("page")).toString()),
                                     found.value(QStringLiteral("text")).toString().trimmed()));
  }
  const int total = answer.value(QStringLiteral("total")).toInt();
  m_count->setText(total == 0                 ? tr("Nothing found")
                   : total > m_found.size()   ? tr("The first %1 of %2 lines").arg(m_found.size()).arg(total)
                                              : tr("%n line(s)", nullptr, total));
  qDebug().noquote() << QStringLiteral("Notebook search: %1 found").arg(total);
}

} // namespace mitcad
