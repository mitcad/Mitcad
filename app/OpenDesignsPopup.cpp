// SPDX-License-Identifier: MIT
#include "OpenDesignsPopup.hpp"

#include "MainWindow.hpp"
#include "framework/DesignSwitch.hpp"
#include "framework/DesignTags.hpp"
#include "framework/Theme.hpp"
#include "framework/UiSizes.hpp"
#include "mcp/LogNames.hpp"

#include <QApplication>
#include <QCursor>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QHideEvent>
#include <QKeyEvent>
#include <QLineEdit>
#include <QListWidget>
#include <QPainter>
#include <QScreen>
#include <QStyle>
#include <QStyledItemDelegate>
#include <QVBoxLayout>
#include <QtLogging>
#include <algorithm>

namespace mitcad {
namespace {

constexpr int kEntryRole = Qt::UserRole + 1; // the line's index into the entries

// A line's room: the mark of the shown design, the tag dot, then the name.
int markRoom() { return uiIconSize(16); }
int dotDiameter() { return uiIconSize(8); }
int nameLeft() { return 8 + markRoom() + dotDiameter() + 8; }

QString lineText(const OpenDesignEntry& entry) {
  return entry.modified ? entry.name + QStringLiteral(" •") : entry.name;
}

// Paints the lines: a design's on the accent while selected (the chosen
// tab's look, docs/ui-conventions.md), on the hover fill under the pointer;
// a window's name in the quieter text; the separator a hairline.
class EntryDelegate final : public QStyledItemDelegate {
public:
  EntryDelegate(const QList<OpenDesignEntry>& entries, QObject* parent)
      : QStyledItemDelegate(parent), m_entries(entries) {}

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    const OpenDesignEntry* entry = entryAt(index);
    const QFontMetrics metrics(option.font);
    if (entry == nullptr || entry->kind == OpenDesignEntry::Kind::Separator) return QSize(10, 9);
    if (entry->kind == OpenDesignEntry::Kind::Window) return QSize(metrics.horizontalAdvance(entry->name) + 24, metrics.height() + 8);
    int width = nameLeft() + nameMetrics(option.font, true).horizontalAdvance(lineText(*entry)) + 12;
    if (!entry->folder.isEmpty()) width += metrics.horizontalAdvance(entry->folder) + 16;
    return QSize(width, std::max(metrics.height() + 10, uiIconSize(18) + 8));
  }

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    const OpenDesignEntry* entry = entryAt(index);
    if (entry == nullptr) return;
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    const QPalette pal = option.palette;
    const QRect line = option.rect;
    if (entry->kind == OpenDesignEntry::Kind::Separator) {
      painter->fillRect(QRect(line.left() + 8, line.center().y(), line.width() - 16, 1), cardBorderColor(pal));
      painter->restore();
      return;
    }
    if (entry->kind == OpenDesignEntry::Kind::Window) {
      QFont font = option.font;
      font.setWeight(QFont::DemiBold);
      painter->setFont(font);
      painter->setPen(themeColor(ColorRole::TextSecondary, pal));
      painter->drawText(line.adjusted(12, 0, -8, 0), Qt::AlignVCenter | Qt::AlignLeft,
                        QFontMetrics(font).elidedText(entry->name, Qt::ElideMiddle, line.width() - 20));
      painter->restore();
      return;
    }
    const bool selected = option.state.testFlag(QStyle::State_Selected);
    const bool hovered = option.state.testFlag(QStyle::State_MouseOver);
    const QRectF block = QRectF(line).adjusted(4.5, 1.5, -4.5, -1.5);
    if (selected || hovered) {
      painter->setPen(Qt::NoPen);
      painter->setBrush(selected ? accentColor(pal) : themeColor(ColorRole::HoverFill, pal));
      painter->drawRoundedRect(block, kControlRadius, kControlRadius);
    }
    const QColor text = selected ? themeColor(ColorRole::AccentText, pal) : themeColor(ColorRole::Text, pal);
    const QColor quiet = selected ? themeColor(ColorRole::AccentText, pal) : themeColor(ColorRole::TextSecondary, pal);
    // The shown design's mark, as the Window menu checks it.
    if (entry->shown) {
      painter->setPen(text);
      painter->setFont(option.font);
      painter->drawText(QRect(line.left() + 8, line.top(), markRoom(), line.height()), Qt::AlignCenter,
                        QStringLiteral("✓"));
    }
    if (entry->dot.isValid()) {
      paintDesignDot(*painter, QPointF(line.left() + 8 + markRoom() + dotDiameter() / 2.0, line.center().y() + 0.5),
                     dotDiameter(), entry->dot, selected ? themeColor(ColorRole::AccentText, pal) : QColor());
    }
    const QFont font = nameMetricsFont(option.font, entry->shown);
    painter->setFont(font);
    painter->setPen(text);
    const int right = line.right() - 10;
    int left = line.left() + nameLeft();
    const QFontMetrics metrics(font);
    const QString name = lineText(*entry);
    const int folderRoom = entry->folder.isEmpty() ? 0 : std::min(QFontMetrics(option.font).horizontalAdvance(entry->folder) + 16,
                                                                 (right - left) / 2);
    const QString shownName = metrics.elidedText(name, Qt::ElideMiddle, right - left - folderRoom);
    painter->drawText(QRect(left, line.top(), right - left - folderRoom, line.height()), Qt::AlignVCenter | Qt::AlignLeft,
                      shownName);
    if (!entry->folder.isEmpty()) {
      left += metrics.horizontalAdvance(shownName) + 16;
      painter->setFont(option.font);
      painter->setPen(quiet);
      painter->drawText(QRect(left, line.top(), std::max(0, right - left), line.height()), Qt::AlignVCenter | Qt::AlignLeft,
                        QFontMetrics(option.font).elidedText(entry->folder, Qt::ElideMiddle, std::max(0, right - left)));
    }
    painter->restore();
  }

private:
  static QFont nameMetricsFont(const QFont& base, bool shown) {
    QFont font = base;
    font.setWeight(shown ? QFont::DemiBold : QFont::Normal);
    return font;
  }
  static QFontMetrics nameMetrics(const QFont& base, bool shown) { return QFontMetrics(nameMetricsFont(base, shown)); }
  const OpenDesignEntry* entryAt(const QModelIndex& index) const {
    const int entry = index.data(kEntryRole).toInt();
    return entry >= 0 && entry < m_entries.size() ? &m_entries.at(entry) : nullptr;
  }
  const QList<OpenDesignEntry>& m_entries;
};

} // namespace

OpenDesignsPopup::OpenDesignsPopup(Mode mode, QWidget* parent) : QFrame(parent, Qt::Popup), m_mode(mode) {
  setObjectName(mode == Mode::List ? QStringLiteral("openDesignsList") : QStringLiteral("designSwitchList"));
  setAttribute(Qt::WA_DeleteOnClose);
  setFrameShape(QFrame::StyledPanel);
  setAccessibleName(mode == Mode::List ? tr("Open designs") : tr("Switch designs"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(6, 6, 6, 6);
  layout->setSpacing(6);
  if (mode == Mode::List) {
    m_search = new QLineEdit(this);
    m_search->setObjectName(QStringLiteral("openDesignsSearch"));
    m_search->setPlaceholderText(tr("Search open designs"));
    m_search->setClearButtonEnabled(true);
    m_search->installEventFilter(this);
    layout->addWidget(m_search);
    connect(m_search, &QLineEdit::textChanged, this, &OpenDesignsPopup::filter);
  }
  m_list = new QListWidget(this);
  m_list->setObjectName(QStringLiteral("openDesignsListView"));
  m_list->setAccessibleName(accessibleName());
  m_list->setFrameShape(QFrame::NoFrame);
  m_list->setSelectionMode(QAbstractItemView::SingleSelection);
  m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_list->setMouseTracking(true);
  m_list->setAttribute(Qt::WA_Hover);
  // The search field keeps the keyboard; in Switch the keys are the
  // document frame's.
  m_list->setFocusPolicy(mode == Mode::List ? Qt::NoFocus : Qt::StrongFocus);
  m_list->setItemDelegate(new EntryDelegate(m_entries, m_list));
  layout->addWidget(m_list, 1);
  connect(m_list, &QListWidget::itemClicked, this, [this](QListWidgetItem* item) { choose(item); });
  connect(m_list, &QListWidget::currentRowChanged, this, [this] { logSelection(); });
}

int OpenDesignsPopup::entryOf(const QListWidgetItem* item) const {
  return item != nullptr ? item->data(kEntryRole).toInt() : -1;
}

void OpenDesignsPopup::setEntries(const QList<OpenDesignEntry>& entries, int selected) {
  m_entries = entries;
  m_list->clear();
  int shown = -1;
  int first = -1;
  for (int index = 0; index < m_entries.size(); ++index) {
    const OpenDesignEntry& entry = m_entries.at(index);
    auto* item = new QListWidgetItem(entry.kind == OpenDesignEntry::Kind::Design ? lineText(entry) : entry.name, m_list);
    item->setData(kEntryRole, index);
    if (entry.kind != OpenDesignEntry::Kind::Design) {
      item->setFlags(Qt::NoItemFlags);
      continue;
    }
    if (!entry.folder.isEmpty()) item->setToolTip(entry.folder);
    if (first < 0) first = index;
    if (entry.shown && shown < 0) shown = index;
  }
  if (m_search != nullptr && !m_search->text().isEmpty()) {
    filter(m_search->text());
    return;
  }
  selectEntry(selected >= 0 ? selected : shown >= 0 ? shown : first);
  logList();
}

void OpenDesignsPopup::selectEntry(int entry) {
  for (int row = 0; row < m_list->count(); ++row) {
    QListWidgetItem* item = m_list->item(row);
    if (entryOf(item) == entry && !item->isHidden() && (item->flags() & Qt::ItemIsSelectable)) {
      m_list->setCurrentItem(item);
      m_list->scrollToItem(item);
      return;
    }
  }
  m_list->setCurrentRow(-1);
}

void OpenDesignsPopup::removeDesign(const MainWindow* design) {
  bool changed = false;
  for (int row = m_list->count() - 1; row >= 0; --row) {
    QListWidgetItem* item = m_list->item(row);
    const int entry = entryOf(item);
    if (entry >= 0 && entry < m_entries.size() && m_entries.at(entry).design == design) {
      // Its entry stays (the indexes are the frame's), without its design.
      m_entries[entry].design.clear();
      const bool current = m_list->currentItem() == item;
      delete m_list->takeItem(row);
      changed = true;
      if (current) moveSelection(0);
    }
  }
  if (changed) {
    if (m_search != nullptr) filter(m_search->text());
    logList();
  }
}

MainWindow* OpenDesignsPopup::selectedDesign() const {
  const QListWidgetItem* item = m_list->currentItem();
  const int entry = entryOf(item);
  if (item == nullptr || item->isHidden() || entry < 0 || entry >= m_entries.size()) return nullptr;
  return m_entries.at(entry).design.data();
}

QString OpenDesignsPopup::describe() const {
  QStringList parts;
  for (int row = 0; row < m_list->count(); ++row) {
    const QListWidgetItem* item = m_list->item(row);
    const int index = entryOf(item);
    if (item->isHidden() || index < 0 || index >= m_entries.size()) continue;
    const OpenDesignEntry& entry = m_entries.at(index);
    switch (entry.kind) {
    case OpenDesignEntry::Kind::Separator:
      parts << QStringLiteral("|");
      break;
    case OpenDesignEntry::Kind::Window:
      parts << QStringLiteral("window '%1':").arg(entry.name);
      break;
    case OpenDesignEntry::Kind::Design: {
      QString part = QStringLiteral("'%1'").arg(lineText(entry));
      if (!entry.folder.isEmpty()) part += QStringLiteral(" (in %1)").arg(entry.folder);
      if (entry.shown) part += QStringLiteral(" (shown)");
      parts << part;
      break;
    }
    }
  }
  return parts.join(QLatin1Char(' '));
}

void OpenDesignsPopup::logList() {
  const QString shown = describe();
  const QString line = (m_mode == Mode::List ? QStringLiteral("Open designs list: ") : QStringLiteral("Design switch list: ")) +
                       (shown.isEmpty() ? QStringLiteral("no design") : shown);
  if (line == m_loggedList) return;
  m_loggedList = line;
  qInfo().noquote() << line;
  logSelection();
}

void OpenDesignsPopup::logSelection() {
  const QListWidgetItem* item = m_list->currentItem();
  const int entry = entryOf(item);
  const QString name = item != nullptr && !item->isHidden() && entry >= 0 && entry < m_entries.size()
                           ? QStringLiteral("'%1'").arg(m_entries.at(entry).name)
                           : QStringLiteral("none");
  const QString line =
      (m_mode == Mode::List ? QStringLiteral("Open designs list selected: ") : QStringLiteral("Design switch list selected: ")) + name;
  if (line == m_loggedSelection) return;
  m_loggedSelection = line;
  qInfo().noquote() << line;
}

void OpenDesignsPopup::filter(const QString& search) {
  QStringList names;
  QList<int> rows;
  for (int row = 0; row < m_list->count(); ++row) {
    const int entry = entryOf(m_list->item(row));
    if (entry >= 0 && entry < m_entries.size() && m_entries.at(entry).kind == OpenDesignEntry::Kind::Design) {
      names << m_entries.at(entry).name;
      rows << row;
    }
  }
  const QList<int> matches = openDesignsMatches(names, search);
  for (int at = 0; at < rows.size(); ++at) m_list->item(rows.at(at))->setHidden(!matches.contains(at));
  // A window's name while one of its designs is shown, the separator while
  // any other window's is.
  bool otherShown = false;
  for (int row = m_list->count() - 1; row >= 0; --row) {
    QListWidgetItem* item = m_list->item(row);
    const int entry = entryOf(item);
    if (entry < 0 || entry >= m_entries.size()) continue;
    const OpenDesignEntry::Kind kind = m_entries.at(entry).kind;
    if (kind == OpenDesignEntry::Kind::Window) {
      bool any = false;
      for (int below = row + 1; below < m_list->count(); ++below) {
        const int next = entryOf(m_list->item(below));
        if (next < 0 || next >= m_entries.size() || m_entries.at(next).kind != OpenDesignEntry::Kind::Design) break;
        any = any || !m_list->item(below)->isHidden();
      }
      item->setHidden(!any);
      otherShown = otherShown || any;
    } else if (kind == OpenDesignEntry::Kind::Separator) {
      item->setHidden(!otherShown);
    }
  }
  // The selection on a shown line: the shown design's when it matches,
  // else the first match; none when nothing matches.
  const QListWidgetItem* current = m_list->currentItem();
  if (current == nullptr || current->isHidden()) {
    int pick = -1;
    for (int row = 0; row < m_list->count() && pick < 0; ++row) {
      const QListWidgetItem* item = m_list->item(row);
      const int entry = entryOf(item);
      if (!item->isHidden() && (item->flags() & Qt::ItemIsSelectable) && entry >= 0 && m_entries.at(entry).shown) pick = entry;
    }
    for (int row = 0; row < m_list->count() && pick < 0; ++row) {
      const QListWidgetItem* item = m_list->item(row);
      if (!item->isHidden() && (item->flags() & Qt::ItemIsSelectable)) pick = entryOf(item);
    }
    selectEntry(pick);
  } else {
    m_list->scrollToItem(current);
  }
  logList();
}

void OpenDesignsPopup::moveSelection(int step) {
  QList<int> rows;
  for (int row = 0; row < m_list->count(); ++row) {
    const QListWidgetItem* item = m_list->item(row);
    if (!item->isHidden() && (item->flags() & Qt::ItemIsSelectable)) rows << row;
  }
  if (rows.isEmpty()) {
    m_list->setCurrentRow(-1);
    return;
  }
  const int at = int(rows.indexOf(m_list->currentRow()));
  int next = 0;
  if (at < 0) {
    next = 0;
  } else if (m_mode == Mode::Switch) {
    next = wrappedIndex(at, step, int(rows.size()));
  } else {
    next = std::clamp(at + step, 0, int(rows.size()) - 1);
  }
  QListWidgetItem* item = m_list->item(rows.at(next));
  m_list->setCurrentItem(item);
  m_list->scrollToItem(item);
}

void OpenDesignsPopup::choose(QListWidgetItem* item) {
  const int entry = entryOf(item);
  if (item == nullptr || item->isHidden() || entry < 0 || entry >= m_entries.size() ||
      m_entries.at(entry).kind != OpenDesignEntry::Kind::Design) {
    return;
  }
  QPointer<MainWindow> design = m_entries.at(entry).design;
  if (!design) return;
  m_done = true;
  qInfo().noquote() << QStringLiteral("%1 chose '%2'")
                           .arg(m_mode == Mode::List ? QStringLiteral("Open designs list") : QStringLiteral("Design switch list"),
                                logname::design(m_entries.at(entry).name));
  // Closed first (deleted later): the choice may activate another window.
  close();
  if (design) emit chosen(design.data());
}

bool OpenDesignsPopup::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_search && event->type() == QEvent::KeyPress) {
    auto* key = static_cast<QKeyEvent*>(event);
    switch (key->key()) {
    case Qt::Key_Escape:
      close();
      return true;
    case Qt::Key_Return:
    case Qt::Key_Enter:
      // Nothing with no match.
      choose(m_list->currentItem());
      return true;
    case Qt::Key_Down:
      moveSelection(1);
      return true;
    case Qt::Key_Up:
      moveSelection(-1);
      return true;
    case Qt::Key_PageDown:
      moveSelection(std::max(1, m_list->viewport()->height() / std::max(1, m_list->sizeHintForRow(0)) - 1));
      return true;
    case Qt::Key_PageUp:
      moveSelection(-std::max(1, m_list->viewport()->height() / std::max(1, m_list->sizeHintForRow(0)) - 1));
      return true;
    default:
      break;
    }
  }
  return QFrame::eventFilter(watched, event);
}

void OpenDesignsPopup::keyPressEvent(QKeyEvent* event) {
  switch (event->key()) {
  case Qt::Key_Escape:
    close();
    return;
  case Qt::Key_Return:
  case Qt::Key_Enter:
    choose(m_list->currentItem());
    return;
  case Qt::Key_Down:
  case Qt::Key_Tab:
    moveSelection(1);
    return;
  case Qt::Key_Up:
  case Qt::Key_Backtab:
    moveSelection(-1);
    return;
  default:
    QFrame::keyPressEvent(event);
  }
}

void OpenDesignsPopup::hideEvent(QHideEvent* event) {
  QFrame::hideEvent(event);
  if (!m_done) {
    m_done = true;
    qInfo().noquote() << (m_mode == Mode::List ? QStringLiteral("Open designs list closed without a choice")
                                               : QStringLiteral("Design switch list closed"));
    emit dismissed();
  }
}

void OpenDesignsPopup::fitSize(QWidget* over) {
  int width = uiRoomSize(280);
  int height = 0;
  for (int row = 0; row < m_list->count(); ++row) {
    const QSize hint = m_list->sizeHintForIndex(m_list->model()->index(row, 0));
    width = std::max(width, hint.width() + 24);
    height += hint.height();
  }
  const QMargins margins = contentsMargins() + layout()->contentsMargins();
  const int extra = margins.top() + margins.bottom() + (m_search != nullptr ? m_search->sizeHint().height() + layout()->spacing() : 0) +
                    2 * m_list->frameWidth() + 4;
  const QRect room = over != nullptr ? over->rect() : QRect(0, 0, 1280, 800);
  width = std::min(width, std::max(uiRoomSize(280), std::min(room.width() - 32, uiRoomSize(560))));
  height = std::min(height + extra, std::max(uiRoomSize(200), room.height() * 7 / 10));
  resize(width, height);
}

void OpenDesignsPopup::popUp(QWidget* over, const QRect& anchor) {
  fitSize(over);
  QPoint at;
  if (over == nullptr) {
    at = QCursor::pos();
  } else if (m_mode == Mode::List && anchor.isValid()) {
    // Under the ˅ at the tabs' end, its right edge at the button's.
    at = QPoint(anchor.right() + 1 - width(), anchor.bottom() + 4);
  } else {
    const QPoint centre = over->mapToGlobal(over->rect().center());
    const int top = m_mode == Mode::List ? over->mapToGlobal(QPoint(0, 0)).y() + uiRoomSize(48) : centre.y() - height() / 2;
    at = QPoint(centre.x() - width() / 2, top);
  }
  if (const QScreen* screen = over != nullptr ? over->screen() : QGuiApplication::primaryScreen()) {
    const QRect free = screen->availableGeometry();
    at.setX(std::clamp(at.x(), free.left(), std::max(free.left(), free.right() + 1 - width())));
    at.setY(std::clamp(at.y(), free.top(), std::max(free.top(), free.bottom() + 1 - height())));
  }
  move(at);
  show();
  raise();
  activateWindow();
  if (m_search != nullptr) {
    m_search->setFocus(Qt::PopupFocusReason);
  } else {
    m_list->setFocus(Qt::PopupFocusReason);
  }
  if (QListWidgetItem* current = m_list->currentItem()) m_list->scrollToItem(current);
  qInfo().noquote() << (m_mode == Mode::List ? QStringLiteral("Open designs list shown") : QStringLiteral("Design switch list shown"));
}

} // namespace mitcad
