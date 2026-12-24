// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QListWidget>
#include <QString>
#include <QStringList>
#include <QTimer>

namespace mitcad::symbols {

// A query of the model; empty when it was refused.
using SymbolQuery = std::function<QJsonObject(const QJsonObject&)>;

// How a symbol is named to the model and in the recent ones: `mitcad:el-lamp`.
QString symbolKey(const QJsonObject& symbol);

// The symbols placed last, the last first, on this computer (the setting
// symbols/recent).
QStringList recentSymbols();
void rememberSymbol(const QString& key);

// What a search of the libraries finds: the `symbols` query with the names
// as shown and the recent ones. `library` empty: all three.
QJsonObject findSymbols(const SymbolQuery& query, const QString& text, const QString& library = QString(),
                        int limit = 0);

// Symbols as rows (mitcad#6225): each one's picture, its name, and under it
// its group, with "Paper Size" on those that are the same on paper at every
// scale. The pictures are drawn a few at a time after the rows are shown,
// those in sight first, and kept.
class SymbolList : public QListWidget {
  Q_OBJECT

public:
  explicit SymbolList(SymbolQuery query, QWidget* parent = nullptr);

  // The rows, in this order; the first is current.
  void showSymbols(const QJsonArray& symbols);
  // The current row's symbol; empty for none.
  QJsonObject currentSymbol() const;
  // The names shown, in order, for the log.
  QStringList names() const;
  // Moves the current row by `by` rows, within the list.
  void step(int by);

signals:
  // A row clicked, or Enter on it.
  void chosen(const QJsonObject& symbol);

protected:
  void changeEvent(QEvent* event) override;

private:
  void paintSome();

  SymbolQuery m_query;
  QHash<QString, QIcon> m_pictures;
  QTimer m_painting;
};

} // namespace mitcad::symbols
