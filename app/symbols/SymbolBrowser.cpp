// SPDX-License-Identifier: MIT
#include "SymbolBrowser.hpp"

#include <algorithm>
#include <utility>

#include <QComboBox>
#include <QDebug>
#include <QDialogButtonBox>
#include <QGuiApplication>
#include <QHideEvent>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QScreen>
#include <QSignalBlocker>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/UiSizes.hpp"
#include "SymbolTexts.hpp"

namespace mitcad::symbols {

namespace {

constexpr int kLibraryRole = Qt::UserRole;
constexpr int kGroupRole = Qt::UserRole + 1;
// The browser's height, and the least it does with.
constexpr int kBrowserHeight = 560;
constexpr int kBrowserLeast = 260;
// The quick search: its width and the rows it lists.
constexpr int kSearchWidth = 280;
constexpr int kSearchRows = 6;

// Whether `group` is `place` or in it.
bool inGroup(const QString& group, const QString& place) {
  return place.isEmpty() || group == place || group.startsWith(place + QLatin1Char('/'));
}

// The keys that a list beside a field takes from it: true when taken.
bool listKey(const QKeyEvent& key, SymbolList* list) {
  switch (key.key()) {
  case Qt::Key_Down:
    list->step(1);
    return true;
  case Qt::Key_Up:
    list->step(-1);
    return true;
  case Qt::Key_PageDown:
    list->step(kSearchRows);
    return true;
  case Qt::Key_PageUp:
    list->step(-kSearchRows);
    return true;
  default:
    return false;
  }
}

} // namespace

SymbolBrowser::SymbolBrowser(SymbolQuery query, QWidget* window, std::function<QRect()> area)
    : SymbolCard(window, std::move(area)), m_query(std::move(query)) {
  setObjectName(QStringLiteral("symbolBrowser"));
  setTitle(tr("Add Symbol"));
  auto* page = new QWidget(this);
  auto* column = new QVBoxLayout(page);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(8);
  m_filter = new QLineEdit(page);
  m_filter->setObjectName(QStringLiteral("symbolFilter"));
  m_filter->setPlaceholderText(tr("Search Symbols"));
  m_filter->setClearButtonEnabled(true);
  m_filter->setToolTip(tr("Finds symbols by name, group and search words"));
  column->addWidget(m_filter);
  m_place = new QComboBox(page);
  m_place->setObjectName(QStringLiteral("symbolPlace"));
  m_place->setToolTip(tr("The library or the group whose symbols are listed"));
  m_place->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  column->addWidget(m_place);
  m_list = new SymbolList(m_query, page);
  m_list->setObjectName(QStringLiteral("symbolList"));
  column->addWidget(m_list, 1);
  m_empty = new QLabel(page);
  m_empty->setObjectName(QStringLiteral("symbolEmpty"));
  m_empty->setWordWrap(true);
  m_empty->hide();
  column->addWidget(m_empty);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close, page);
  buttons->button(QDialogButtonBox::Close)->setObjectName(QStringLiteral("symbolBrowserClose"));
  buttons->button(QDialogButtonBox::Close)->setToolTip(tr("Closes the card; the symbols placed stay"));
  connect(buttons, &QDialogButtonBox::rejected, this, &SymbolCard::dismiss);
  column->addWidget(buttons);
  setContent(page);
  for (QWidget* each : {static_cast<QWidget*>(m_filter), static_cast<QWidget*>(m_place),
                        static_cast<QWidget*>(m_list),
                        static_cast<QWidget*>(buttons->button(QDialogButtonBox::Close))}) {
    takeKeysOf(each);
  }
  setHeights(uiRoomSize(kBrowserHeight), uiRoomSize(kBrowserLeast));
  connect(m_filter, &QLineEdit::textChanged, this, &SymbolBrowser::fillList);
  connect(m_place, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_filling) {
      fillList();
    }
  });
  connect(m_list, &SymbolList::chosen, this, &SymbolBrowser::choose);
  connect(this, &SymbolCard::closed, this, [] { qDebug().noquote() << QStringLiteral("Add Symbol card closed"); });
}

void SymbolBrowser::choose(const QJsonObject& symbol) {
  if (symbol.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Add Symbol chosen: %1").arg(symbol.value(QStringLiteral("name")).toString());
  emit chosen(symbol);
}

void SymbolBrowser::entered() { choose(m_list->currentSymbol()); }

void SymbolBrowser::opened() {
  {
    // The last search ended with the card; the library or group stays.
    const QSignalBlocker quiet(m_filter);
    m_filter->clear();
  }
  refresh();
  qDebug().noquote() << QStringLiteral("Add Symbol card shown: %1 symbols").arg(m_list->count());
  m_filter->setFocus(Qt::OtherFocusReason);
}

void SymbolBrowser::refresh() {
  if (!isOpen()) {
    return; // read when it opens
  }
  fillPlaces(findSymbols(m_query, QString(), QString(), 1).value(QStringLiteral("libraries")).toArray());
  fillList();
}

void SymbolBrowser::fillPlaces(const QJsonArray& libraries) {
  m_filling = true;
  const QString library = m_place->currentData(kLibraryRole).toString();
  const QString group = m_place->currentData(kGroupRole).toString();
  m_place->clear();
  m_place->addItem(tr("All Symbols"));
  int current = 0;
  const auto add = [this, &current, &library, &group](const QString& text, const QString& inLibrary,
                                                      const QString& ofGroup) {
    m_place->addItem(text);
    const int row = m_place->count() - 1;
    m_place->setItemData(row, inLibrary, kLibraryRole);
    m_place->setItemData(row, ofGroup, kGroupRole);
    if (inLibrary == library && ofGroup == group) {
      current = row;
    }
  };
  for (const QJsonValue& value : libraries) {
    const QJsonObject each = value.toObject();
    const QString key = each.value(QStringLiteral("library")).toString();
    if (each.value(QStringLiteral("count")).toInt() == 0) {
      continue;
    }
    const QString title = symbolLibraryTitle(key);
    add(title, key, QString());
    // Every level of the groups' paths, each once.
    QStringList levels;
    for (const QJsonValue& path : each.value(QStringLiteral("groups")).toArray()) {
      const QStringList parts = path.toString().split(QLatin1Char('/'), Qt::SkipEmptyParts);
      for (int depth = 1; depth <= parts.size(); ++depth) {
        const QString level = parts.mid(0, depth).join(QLatin1Char('/'));
        if (!levels.contains(level)) {
          levels << level;
          add(title + QStringLiteral(" › ") +
                  shownSymbolGroup(level).replace(QLatin1Char('/'), QStringLiteral(" › ")),
              key, level);
        }
      }
    }
  }
  m_place->setCurrentIndex(current);
  m_filling = false;
}

void SymbolBrowser::fillList() {
  const QString library = m_place->currentData(kLibraryRole).toString();
  const QString group = m_place->currentData(kGroupRole).toString();
  const QJsonObject answer = findSymbols(m_query, m_filter->text(), library);
  QJsonArray shown;
  for (const QJsonValue& value : answer.value(QStringLiteral("symbols")).toArray()) {
    if (inGroup(value.toObject().value(QStringLiteral("group")).toString(), group)) {
      shown.append(value);
    }
  }
  m_list->showSymbols(shown);
  m_list->setVisible(!shown.isEmpty());
  m_empty->setVisible(shown.isEmpty());
  m_empty->setText(m_filter->text().trimmed().isEmpty() ? tr("There are no symbols here yet.")
                                                        : tr("No symbol matches the search."));
  qDebug().noquote() << QStringLiteral("Add Symbol lists: %1").arg(m_list->names().join(QStringLiteral(" | ")));
}

bool SymbolBrowser::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_filter && event->type() == QEvent::KeyPress &&
      listKey(*static_cast<QKeyEvent*>(event), m_list)) {
    return true;
  }
  return SymbolCard::eventFilter(watched, event);
}

SymbolSearch::SymbolSearch(SymbolQuery query, QWidget* parent)
    : QFrame(parent, Qt::Popup), m_query(std::move(query)) {
  setObjectName(QStringLiteral("symbolSearch"));
  setFrameShape(QFrame::StyledPanel);
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(4, 4, 4, 4);
  column->setSpacing(4);
  m_field = new QLineEdit(this);
  m_field->setObjectName(QStringLiteral("symbolSearchField"));
  m_field->setPlaceholderText(tr("Search Symbols"));
  m_field->setToolTip(tr("Finds symbols by name, group and search words; Enter puts one on the pointer"));
  m_field->installEventFilter(this);
  column->addWidget(m_field);
  m_list = new SymbolList(m_query, this);
  m_list->setObjectName(QStringLiteral("symbolSearchList"));
  m_list->setFocusPolicy(Qt::NoFocus); // the keys stay in the field
  column->addWidget(m_list, 1);
  connect(m_field, &QLineEdit::textChanged, this, &SymbolSearch::fill);
  connect(m_field, &QLineEdit::returnPressed, this, [this] { choose(m_list->currentSymbol()); });
  connect(m_list, &SymbolList::chosen, this, &SymbolSearch::choose);
}

void SymbolSearch::openAt(const QPoint& global) {
  {
    const QSignalBlocker quiet(m_field);
    m_field->clear();
  }
  const int row = std::max(m_list->iconSize().height() + 4, 2 * m_list->fontMetrics().lineSpacing() + 4);
  const QSize size(uiRoomSize(kSearchWidth),
                   m_field->sizeHint().height() + kSearchRows * row + 16);
  // Beside the pointer, whole on its screen.
  QPoint at = global + QPoint(8, 8);
  const QScreen* display = QGuiApplication::screenAt(global);
  if (display != nullptr) {
    const QRect room = display->availableGeometry();
    at.setX(std::clamp(at.x(), room.left(), std::max(room.left(), room.right() - size.width())));
    at.setY(std::clamp(at.y(), room.top(), std::max(room.top(), room.bottom() - size.height())));
  }
  setGeometry(QRect(at, size));
  m_waiting = true;
  show();
  m_field->setFocus(Qt::PopupFocusReason);
  qDebug().noquote() << QStringLiteral("Symbol search shown at %1,%2").arg(at.x()).arg(at.y());
  fill();
}

void SymbolSearch::fill() {
  const QJsonObject answer = findSymbols(m_query, m_field->text(), QString(), 4 * kSearchRows);
  m_list->showSymbols(answer.value(QStringLiteral("symbols")).toArray());
  qDebug().noquote() << QStringLiteral("Symbol search lists: %1").arg(m_list->names().join(QStringLiteral(" | ")));
}

void SymbolSearch::choose(const QJsonObject& symbol) {
  if (symbol.isEmpty() || !m_waiting) {
    return;
  }
  m_waiting = false;
  hide();
  qDebug().noquote() << QStringLiteral("Symbol search chosen: %1").arg(symbol.value(QStringLiteral("name")).toString());
  // After the key or the click has returned: the symbol's tool takes the
  // next ones.
  QTimer::singleShot(0, this, [this, symbol] { emit chosen(symbol); });
}

bool SymbolSearch::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_field && event->type() == QEvent::KeyPress &&
      listKey(*static_cast<QKeyEvent*>(event), m_list)) {
    return true;
  }
  return QFrame::eventFilter(watched, event);
}

void SymbolSearch::hideEvent(QHideEvent* event) {
  if (m_waiting) {
    m_waiting = false;
    qDebug().noquote() << QStringLiteral("Symbol search closed");
    QTimer::singleShot(0, this, [this] { emit dismissed(); });
  }
  QFrame::hideEvent(event);
}

} // namespace mitcad::symbols
