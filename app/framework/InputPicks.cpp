// SPDX-License-Identifier: MIT
#include "InputPicks.hpp"

#include <QCoreApplication>
#include <QEvent>
#include <QHash>
#include <QListWidget>
#include <QMouseEvent>
#include <QWidget>

#include <utility>

namespace mitcad {

QString targetScopeText(int count) {
  return count == 0 ? QObject::tr("All eligible bodies") : QObject::tr("%1 selected").arg(count);
}

QStringList targetPickRows(const QStringList& words) {
  if (words.isEmpty()) {
    return {targetScopeText(0)};
  }
  QStringList rows;
  rows.reserve(words.size());
  for (int i = 0; i < words.size(); ++i) {
    rows << QStringLiteral("%1. %2").arg(i + 1).arg(words.at(i));
  }
  return rows;
}

QStringList pickWords(const Selection& items, const std::function<QString(const SelectionItem&)>& text) {
  QStringList words;
  words.reserve(items.size());
  QHash<QString, QString> byOwner;
  for (const SelectionItem& item : items) {
    const bool named =
        item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point;
    if (named) {
      words << text(item);
      continue;
    }
    // A whole text (mitcad#4339) is named apart from its sketch's regions.
    const QString key = QStringLiteral("%1|%2%3")
                            .arg(static_cast<unsigned>(item.kind))
                            .arg(item.owner, isWholeTextProfile(item) ? QStringLiteral("|text") : QString());
    auto found = byOwner.constFind(key);
    if (found == byOwner.cend()) {
      found = byOwner.insert(key, text(item));
    }
    words << *found;
  }
  return words;
}

QStringList pickRowWords(const Selection& items, const QStringList& words) {
  QStringList rows;
  rows.reserve(items.size());
  for (int i = 0; i < items.size(); ++i) {
    // The user's own name keeps its case (mitcad#3823); itemText gives the
    // kinds and "Edge of …" their capital already.
    if (i < words.size() && !words.at(i).isEmpty()) {
      rows << words.at(i);
      continue;
    }
    QString kind = SelectionItem::kindText(items[i].kind);
    if (!kind.isEmpty()) {
      kind[0] = kind[0].toUpper();
    }
    rows << kind;
  }
  return rows;
}

QString inputPicksTooltip(const QStringList& words, const QString& hint) {
  if (words.isEmpty()) {
    return hint;
  }
  QStringList lines = words.mid(0, kInputPicksTipItems);
  const int more = static_cast<int>(words.size()) - kInputPicksTipItems;
  if (more > 0) {
    lines << QCoreApplication::translate("mitcad::CommandPanel", "and %n more", nullptr, more);
  }
  if (!hint.isEmpty()) {
    lines << hint;
  }
  return lines.join(QLatin1Char('\n'));
}

PickHoverWatch::PickHoverWatch(QListWidget* list, std::function<void(int)> hovered)
    : QObject(list), m_list(list), m_hovered(std::move(hovered)) {
  // Moves without a button reach the viewport only with tracking on.
  list->setMouseTracking(true);
  list->viewport()->setMouseTracking(true);
  list->viewport()->installEventFilter(this);
}

bool PickHoverWatch::eventFilter(QObject* watched, QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseMove: {
    const QListWidgetItem* item = m_list->itemAt(static_cast<QMouseEvent*>(event)->position().toPoint());
    update(item != nullptr ? m_list->row(item) : -1);
    break;
  }
  case QEvent::Leave:
  case QEvent::Hide:
    update(-1);
    break;
  default:
    break;
  }
  return QObject::eventFilter(watched, event);
}

void PickHoverWatch::update(int row) {
  if (row != m_row) {
    m_row = row;
    m_hovered(row);
  }
}

FieldHoverWatch::FieldHoverWatch(QWidget* field, std::function<void(bool)> hovered)
    : QObject(field), m_field(field), m_hovered(std::move(hovered)) {
  // Moves without a button reach the button only with tracking on (and a
  // test driver's enter only a widget that tracks the mouse).
  field->setMouseTracking(true);
  field->installEventFilter(this);
}

bool FieldHoverWatch::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_field) {
    switch (event->type()) {
    case QEvent::Enter:
      update(true);
      break;
    case QEvent::MouseMove:
      update(m_field->rect().contains(static_cast<QMouseEvent*>(event)->position().toPoint()));
      break;
    case QEvent::Leave:
    case QEvent::Hide:
      update(false);
      break;
    default:
      break;
    }
  }
  return QObject::eventFilter(watched, event);
}

void FieldHoverWatch::update(bool on) {
  if (on != m_on) {
    m_on = on;
    m_hovered(on);
  }
}

Selection chainPicks(const Selection& own, const Selection& chains) {
  if (own.isEmpty()) {
    return {};
  }
  Selection picks = own;
  const SelectionItem& first = own.first();
  if (first.owner.isEmpty()) {
    return picks;
  }
  for (const SelectionItem& item : chains) {
    if (item.owner == first.owner && item.occurrence == first.occurrence && !picks.contains(item)) {
      picks.append(item);
    }
  }
  return picks;
}

} // namespace mitcad
