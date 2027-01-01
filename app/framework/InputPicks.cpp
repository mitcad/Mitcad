// SPDX-License-Identifier: MIT
#include "InputPicks.hpp"

#include "Command.hpp"
#include "Theme.hpp"

#include <algorithm>
#include <cstddef>
#include <vector>

#include <QJsonValue>

#include <QCoreApplication>
#include <QEvent>
#include <QHash>
#include <QListWidget>
#include <QMouseEvent>
#include <QSet>
#include <QWidget>

#include <utility>

namespace mitcad {

QHash<QString, QColor> commandInputColors(const QVector<InputDef>& inputs, const CommandState& state,
                                          bool darkBackground) {
  const auto shown = [](const InputDef& input, const CommandState& scope) {
    return !input.windowPick && (!input.visible || input.visible(scope));
  };
  QHash<QString, QColor> colors;
  QSet<QRgb> flatColors;
  int nextFlat = 0;
  for (const InputDef& input : inputs) {
    if (input.type != InputDef::Type::Selection) {
      continue;
    }
    const QColor color = input.color.isValid() ? input.color : commandInputColor(nextFlat, darkBackground);
    colors.insert(input.id, color);
    // Click-only fields follow the next pick's color and consume no slot.
    if (shown(input, state)) {
      flatColors.insert(color.rgba());
      if (!input.chosenByClick) {
        ++nextFlat;
      }
    }
  }

  QVector<QColor> rowPalette;
  for (int i = 0; i < kCommandInputPaletteSize; ++i) {
    const QColor color = commandInputColor(i, darkBackground);
    if (!flatColors.contains(color.rgba())) {
      rowPalette.append(color);
    }
  }
  QSet<QRgb> used;
  for (const InputDef& list : inputs) {
    if (list.type != InputDef::Type::List || !shown(list, state) ||
        std::none_of(list.children.cbegin(), list.children.cend(), [](const InputDef& child) {
          return child.type == InputDef::Type::Selection;
        })) {
      continue;
    }
    QVector<QColor> earlierRows;
    int repeated = 0;
    for (int row = 0; row < state.rows(list.id); ++row) {
      const CommandState scope = state.row(list.id, row);
      QColor rowColor;
      for (const InputDef& child : list.children) {
        if (child.type != InputDef::Type::Selection || !shown(child, scope)) {
          continue;
        }
        if (child.color.isValid()) {
          colors.insert(CommandState::rowKey(list.id, row, child.id), child.color);
          used.insert(child.color.rgba());
          continue;
        }
        if (!rowColor.isValid()) {
          const auto free = std::find_if(rowPalette.cbegin(), rowPalette.cend(),
                                        [&used](const QColor& color) { return !used.contains(color.rgba()); });
          if (free != rowPalette.cend()) {
            rowColor = *free;
            earlierRows.append(rowColor);
            used.insert(rowColor.rgba());
          } else if (!earlierRows.isEmpty()) {
            rowColor = earlierRows.at(repeated++ % earlierRows.size());
          } else {
            // A later list can start after every free color has been used.
            // Share a list color then, using neutral view ink if flat inputs
            // have taken the entire palette.
            rowColor = rowPalette.isEmpty() ? themeColor(ColorRole::Text, darkBackground) : rowPalette.front();
            earlierRows.append(rowColor);
          }
        }
        colors.insert(CommandState::rowKey(list.id, row, child.id), rowColor);
      }
    }
  }
  return colors;
}

QString targetScopeText(int count, bool shownOnly) {
  if (count > 0) {
    return QObject::tr("%1 selected").arg(count);
  }
  return shownOnly ? QObject::tr("All shown bodies") : QObject::tr("All eligible bodies");
}

QStringList targetPickRows(const QStringList& words, bool shownOnly) {
  if (words.isEmpty()) {
    return {targetScopeText(0, shownOnly)};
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

bool placeNamesPick(const QJsonObject& place, const SelectionItem& item) {
  const QString kind = place.value(QStringLiteral("kind")).toString();
  const QString name = place.value(QStringLiteral("name")).toString();
  if (name.isEmpty() || name != item.name) {
    return false;
  }
  const auto owner = [&place, &item](const char* field) {
    const QString value = place.value(QLatin1String(field)).toString();
    return value.isEmpty() || value == item.owner;
  };
  switch (item.kind) {
  case SelectKind::Face:
    return kind == QStringLiteral("face") && owner("body");
  case SelectKind::Edge:
    return kind == QStringLiteral("edge") && owner("body");
  case SelectKind::Vertex:
    return kind == QStringLiteral("vertex") && owner("body");
  case SelectKind::Profile:
    return kind == QStringLiteral("region") && owner("sketch");
  default:
    return false;
  }
}

QList<PickNotice> noticedPicks(const QJsonArray& notices, const Selection& items) {
  std::vector<PickNotice> found(static_cast<std::size_t>(items.size()));
  for (const QJsonValue& value : notices) {
    const QJsonObject notice = value.toObject();
    const QString level = notice.value(QStringLiteral("level")).toString();
    const bool error = level == QStringLiteral("error");
    if (!error && level != QStringLiteral("warning")) {
      continue;
    }
    // The references it is about where it names them (a reference a sketch
    // change renamed: never what was found in its place), else its places.
    const QJsonArray picks = notice.value(QStringLiteral("picks")).toArray();
    const QJsonArray places = picks.isEmpty() ? notice.value(QStringLiteral("places")).toArray() : picks;
    for (int i = 0; i < items.size(); ++i) {
      const bool named = std::any_of(places.begin(), places.end(), [&items, i](const QJsonValue& place) {
        return placeNamesPick(place.toObject(), items[i]);
      });
      PickNotice& known = found[static_cast<std::size_t>(i)];
      // The first notice of the worst level.
      if (named && (known.index < 0 || (error && !known.error))) {
        known = PickNotice{i, error, notice.value(QStringLiteral("message")).toString()};
      }
    }
  }
  QList<PickNotice> marked;
  for (const PickNotice& pick : found) {
    if (pick.index >= 0) {
      marked << pick;
    }
  }
  return marked;
}

} // namespace mitcad
