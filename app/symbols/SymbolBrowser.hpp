// SPDX-License-Identifier: MIT
#pragma once

#include <QFrame>
#include <QJsonObject>
#include <QPoint>
#include <QString>

#include "SymbolCard.hpp"
#include "SymbolList.hpp"

class QComboBox;
class QLabel;
class QLineEdit;

namespace mitcad::symbols {

// Add Symbol (mitcad#6225, app/COMMANDS.md "The Symbol Library"): the
// libraries and their groups, a filter over names, groups and search words,
// and the symbols with their pictures, the ones used last first. A click on
// one puts it on the pointer (`chosen`); the card stays for the next.
//
// Logged for UI tests: `Add Symbol card shown: 64 symbols`, `Add Symbol
// lists: Lamp | LED | …`, `Add Symbol chosen: Lamp`, `Add Symbol card
// closed`.
class SymbolBrowser : public SymbolCard {
  Q_OBJECT

public:
  SymbolBrowser(SymbolQuery query, QWidget* window, std::function<QRect()> area);

  // Reads the libraries again (a symbol was added, changed or deleted).
  void refresh();

signals:
  void chosen(const QJsonObject& symbol);

protected:
  void opened() override;
  void entered() override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void fillPlaces(const QJsonArray& libraries);
  void fillList();
  void choose(const QJsonObject& symbol);

  SymbolQuery m_query;
  QLineEdit* m_filter = nullptr;
  QComboBox* m_place = nullptr;
  SymbolList* m_list = nullptr;
  QLabel* m_empty = nullptr;
  bool m_filling = false;
};

// The quick search (mitcad#6225): a small search at the pointer. Typing
// lists the symbols found, best match first (before anything is typed those
// used last); Enter or a click takes one, Esc or a click elsewhere closes
// it.
//
// Logged for UI tests: `Symbol search shown at x,y`, `Symbol search lists:
// …`, `Symbol search chosen: Lamp`, `Symbol search closed`.
class SymbolSearch : public QFrame {
  Q_OBJECT

public:
  SymbolSearch(SymbolQuery query, QWidget* parent);

  void openAt(const QPoint& global);

signals:
  void chosen(const QJsonObject& symbol);
  // Closed without a choice.
  void dismissed();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  void fill();
  void choose(const QJsonObject& symbol);

  SymbolQuery m_query;
  QLineEdit* m_field = nullptr;
  SymbolList* m_list = nullptr;
  bool m_waiting = false;
};

} // namespace mitcad::symbols
