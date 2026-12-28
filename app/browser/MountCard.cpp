// SPDX-License-Identifier: MIT
#include "MountCard.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractItemView>
#include <QApplication>
#include <QContextMenuEvent>
#include <QEnterEvent>
#include <QEvent>
#include <QGuiApplication>
#include <QHideEvent>
#include <QKeyEvent>
#include <QListWidget>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPointF>
#include <QScreen>
#include <QStyle>
#include <QStyledItemDelegate>
#include <QtLogging>

#include "BrowserRows.hpp"
#include "ComponentColors.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Icons.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {

namespace {

// How long the card stays after the pointer left the cell or the card:
// time to move from the cell up into the card.
constexpr int kClosingMs = 450;
// At most this many rows show at once; the list scrolls past them.
constexpr int kShownRows = 12;
// Between the cell and the card.
constexpr int kAnchorGap = 4;
// A row's least height: the Browser card's rows' (SidebarDelegate).
constexpr int kRowHeight = 26;
// A row's component colour (mitcad#4578): its index into the component
// palette, -1 for none (the root's features, as the timeline's cells).
constexpr int kColourRole = Qt::UserRole + 1;
// The room at a row's left for its colour mark, before its icon.
constexpr int kMarkRoom = 8;
// A tree's rows (mitcad#7328): a component's row with its arrow, folded or
// open, and an item's row under one; None in a mount's own list.
constexpr int kTreeRole = Qt::UserRole + 2;
enum class TreeRow { None, Folded, Open, Under };
// The room of a component's arrow, and how far an item is moved in under it.
constexpr int kArrowRoom = 16;
// A tree shows at least this many rows, so that a component's items have
// room when it is opened: the card keeps its size then, and its rows their
// places under the pointer.
constexpr int kTreeRows = 8;

// A row's colour mark as the log names it: the colour, `root` for a row
// with none, `none` while None is chosen in Component colors.
QString markName(int colour, bool dark) {
  if (!componentColorsShown()) {
    return QStringLiteral("none");
  }
  return colour < 0 ? QStringLiteral("root") : componentColor(colour, dark).name();
}

// The rows as the Browser card's (docs/ui-conventions.md, 14. Cards): the
// row under the pointer a band of HoverFill, the chrome's hovered row,
// across the list at the rows' radius; none of the style's own selection,
// focus or hover marks.
class MountRowDelegate : public QStyledItemDelegate {
public:
  MountRowDelegate(std::function<int()> hovered, QObject* parent)
      : QStyledItemDelegate(parent), m_hovered(std::move(hovered)) {}

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    if (index.row() == m_hovered()) {
      const QRectF band = QRectF(option.rect).adjusted(panel::kRowInset, 1, -panel::kRowInset, -1);
      painter->save();
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(Qt::NoPen);
      painter->setBrush(themeColor(ColorRole::HoverFill, option.palette));
      painter->drawRoundedRect(band, panel::kRowRadius, panel::kRowRadius);
      painter->restore();
    }
    // The colour mark of the row's component (mitcad#4578), as the
    // Browser's bars: the timeline's colour, in the room before the icon;
    // none for the root's features and while None is chosen in Component
    // colors (mitcad#4122).
    const int room = uiRoomSize(kMarkRoom);
    const QRect content = option.rect.adjusted(panel::kRowInset + room, 0, 0, 0);
    const int colour = index.data(kColourRole).toInt();
    if (colour >= 0 && componentColorsShown()) {
      browserRows::paintComponentBar(painter, content, room, componentColor(colour, isDarkPalette(option.palette)));
    }
    // A tree's component row has its fold arrow before the icon, an item
    // under one stands in from it (mitcad#7328).
    int left = content.left();
    const TreeRow tree = static_cast<TreeRow>(index.data(kTreeRole).toInt());
    if (tree != TreeRow::None) {
      const int arrowRoom = uiRoomSize(kArrowRoom);
      if (tree != TreeRow::Under) {
        const QPointF middle(left + arrowRoom / 2.0, option.rect.center().y() + 0.5);
        const QPointF rightwards[] = {middle + QPointF(-2, -4), middle + QPointF(2, 0), middle + QPointF(-2, 4)};
        const QPointF downwards[] = {middle + QPointF(-4, -2), middle + QPointF(0, 2), middle + QPointF(4, -2)};
        painter->save();
        painter->setRenderHint(QPainter::Antialiasing);
        painter->setBrush(Qt::NoBrush);
        painter->setPen(
            QPen(option.palette.color(QPalette::Text), 1.6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        painter->drawPolyline(tree == TreeRow::Open ? downwards : rightwards, 3);
        painter->restore();
      }
      left += tree == TreeRow::Under ? 2 * arrowRoom : arrowRoom;
    }
    QStyleOptionViewItem plain = option;
    plain.rect.setLeft(left);
    plain.state &= ~(QStyle::State_Selected | QStyle::State_MouseOver | QStyle::State_HasFocus);
    QStyledItemDelegate::paint(painter, plain, index);
  }

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QSize size = QStyledItemDelegate::sizeHint(option, index);
    size.setHeight(std::max(size.height(), uiRoomSize(kRowHeight)));
    return size;
  }

private:
  std::function<int()> m_hovered;
};

} // namespace

MountCard::MountCard(Actions actions, QWidget* window)
    : GlassCard(window), m_actions(std::move(actions)), m_window(window) {
  setObjectName(QStringLiteral("timelineMountCard"));
  m_list = new QListWidget(this);
  m_list->setObjectName(QStringLiteral("timelineMountList"));
  // Inside the card: its material shows through (as the Browser card's
  // tree), the rows painted by MountRowDelegate.
  m_list->setFrameShape(QFrame::NoFrame);
  m_list->setAttribute(Qt::WA_MacShowFocusRect, false);
  QPalette colours = m_list->palette();
  for (const QPalette::ColorRole role : {QPalette::Base, QPalette::AlternateBase, QPalette::Highlight}) {
    colours.setColor(role, Qt::transparent);
  }
  m_list->setPalette(colours);
  m_list->viewport()->setAutoFillBackground(false);
  m_list->setItemDelegate(new MountRowDelegate([this] { return m_hovered; }, m_list));
  m_list->setIconSize(uiIconSize(16, 16));
  m_list->setMouseTracking(true);
  m_list->setSelectionMode(QAbstractItemView::NoSelection);
  m_list->setFocusPolicy(Qt::NoFocus);
  m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_list->viewport()->installEventFilter(this);
  setContent(m_list); // the cards' margins
  hide();
  if (glassActive()) {
    setWindowed(true); // as the other cards: the system's glass and shadow
  }
  m_closing.setSingleShot(true);
  m_closing.setInterval(kClosingMs);
  connect(&m_closing, &QTimer::timeout, this, &MountCard::dismiss);
}

QWidget* MountCard::hostFor(const QRect& anchor) const {
  QWidget* design = m_window.data();
  QWidget* under = QApplication::widgetAt(anchor.center());
  if (under == nullptr || under == this || isAncestorOf(under)) {
    return design;
  }
  QWidget* top = GlassCard::hostWindow(under);
  if (top == nullptr || top->windowType() == Qt::ToolTip || top->windowType() == Qt::Popup) {
    return design; // a tooltip or a menu over the cell
  }
  if (design != nullptr && top == GlassCard::hostWindow(design)) {
    return design; // in the design window (a document's page of it too)
  }
  return top; // the Timeline's own window, a floating dock
}

void MountCard::placeIn(QWidget* host) {
  if (host == nullptr || host == parentWidget()) {
    return;
  }
  const bool windowed = isWindowed();
  if (windowed) {
    setWindowed(false);
  }
  setParent(host);
  hide();
  if (windowed) {
    setWindowed(true);
  }
}

void MountCard::showFor(const QString& joint, const QString& title, const QVector<Row>& rows, const QRect& anchor) {
  QVector<Entry> entries;
  for (const Row& row : rows) {
    entries.append(Entry{row, false, false, false});
  }
  showRows(joint, title, title, std::move(entries), anchor);
}

void MountCard::showTree(const QString& joint, const QString& title, const QString& logTitle,
                         const QVector<Row>& mounts, const QRect& anchor) {
  QVector<Entry> entries;
  for (const Row& row : mounts) {
    entries.append(Entry{row, true, false, false});
  }
  showRows(joint, title, logTitle, std::move(entries), anchor);
}

QListWidgetItem* MountCard::listItem(const Entry& entry) {
  auto* item = new QListWidgetItem(themeIcon(entry.row.icon), entry.row.text);
  item->setFlags(Qt::ItemIsEnabled);
  item->setData(kColourRole, entry.row.colour);
  const TreeRow tree = entry.under    ? TreeRow::Under
                       : !entry.folds ? TreeRow::None
                       : entry.open   ? TreeRow::Open
                                      : TreeRow::Folded;
  item->setData(kTreeRole, static_cast<int>(tree));
  return item;
}

void MountCard::toggle(int row) {
  if (row < 0 || row >= m_rows.size() || !m_rows[row].folds) {
    return;
  }
  const QString name = m_rows[row].row.logText();
  const bool open = !m_rows[row].open;
  m_rows[row].open = open;
  m_list->item(row)->setData(kTreeRole, static_cast<int>(open ? TreeRow::Open : TreeRow::Folded));
  if (open) {
    QStringList logged;
    const QVector<Row> items = m_actions.items ? m_actions.items(m_rows[row].row) : QVector<Row>();
    int at = row;
    for (const Row& item : items) {
      ++at;
      const Entry entry{item, false, false, true};
      m_rows.insert(at, entry);
      m_list->insertItem(at, listItem(entry));
      logged << item.logText();
    }
    qDebug().noquote() << QStringLiteral("Mount list %1 opened: %2").arg(name, logged.join(QStringLiteral(", ")));
    // The first of them in sight, also under the last row.
    if (at > row) {
      m_list->scrollToItem(m_list->item(std::min(at, row + 3)), QAbstractItemView::EnsureVisible);
    }
  } else {
    while (row + 1 < m_rows.size() && m_rows[row + 1].under) {
      m_rows.removeAt(row + 1);
      delete m_list->takeItem(row + 1);
    }
    qDebug().noquote() << QStringLiteral("Mount list %1 folded").arg(name);
  }
  logArrows();
}

bool MountCard::onArrow(int row, const QPoint& at) const {
  if (row < 0 || row >= m_rows.size() || !m_rows[row].folds) {
    return false;
  }
  const QRect rect = m_list->visualItemRect(m_list->item(row));
  return at.x() < rect.left() + panel::kRowInset + uiRoomSize(kMarkRoom) + uiRoomSize(kArrowRoom);
}

void MountCard::logArrows() const {
  const QRect shown = m_list->viewport()->rect();
  for (int row = 0; row < m_rows.size(); ++row) {
    const QRect rect = m_rows[row].folds ? m_list->visualItemRect(m_list->item(row)) : QRect();
    if (!rect.isEmpty() && shown.contains(rect.center())) {
      const int x = rect.left() + panel::kRowInset + uiRoomSize(kMarkRoom) + uiRoomSize(kArrowRoom) / 2;
      const QPoint at = mapToHost(m_list->viewport(), QPoint(x, rect.center().y()));
      qDebug().noquote()
          << QStringLiteral("Mount list arrow %1 at %2,%3").arg(m_rows[row].row.logText()).arg(at.x()).arg(at.y());
    }
  }
}

void MountCard::showRows(const QString& joint, const QString& title, const QString& logTitle, QVector<Entry> rows,
                         const QRect& anchor) {
  m_closing.stop();
  if (isVisible() && joint == m_joint) {
    return; // the pointer rests on the same cell again
  }
  hoverRow(-1);
  placeIn(hostFor(anchor));
  m_joint = joint;
  m_rows = std::move(rows);
  setTitle(title);
  m_list->clear();
  QStringList logged;
  QStringList marks;
  const bool dark = isDarkPalette(m_list->palette());
  bool tree = false;
  for (const Entry& entry : std::as_const(m_rows)) {
    m_list->addItem(listItem(entry));
    tree = tree || entry.folds;
    logged << entry.row.logText();
    marks << QStringLiteral("%1 %2").arg(entry.row.logText(), markName(entry.row.colour, dark));
  }
  // Where the card may be: the screen, and the window it is a part of
  // (unless it is a window of its own).
  QWidget* host = parentWidget();
  const QScreen* display = QGuiApplication::screenAt(anchor.center());
  QRect room = display != nullptr ? display->availableGeometry() : QRect(QPoint(0, 0), QSize(4096, 4096));
  if (!isWindowed() && host != nullptr) {
    room &= QRect(host->mapToGlobal(QPoint(0, 0)), host->size());
  }
  // As high as its rows (up to kShownRows, fewer where the room is lower),
  // as wide as a command panel.
  const int rowHeight = m_list->sizeHintForRow(0) > 0 ? m_list->sizeHintForRow(0) : uiRoomSize(kRowHeight);
  const int listExtra = 2 * m_list->frameWidth() + 2;
  const auto cardHeight = [&](int count) { return heightForContent(count * rowHeight + listExtra); };
  const int above = anchor.top() - kAnchorGap - room.top();
  const int below = room.bottom() - anchor.bottom() - kAnchorGap;
  int shown = std::max(tree ? kTreeRows : 1, std::min(static_cast<int>(m_rows.size()), kShownRows));
  while (shown > 1 && cardHeight(shown) > std::max(above, below)) {
    --shown;
  }
  m_list->setFixedHeight(shown * rowHeight + listExtra);
  const QSize wanted(std::min(commandPanelMinimumWidth(), std::max(1, room.width())), cardHeight(shown));
  // Above the cell, starting at it; below it when it does not fit above.
  const bool up = wanted.height() <= above || (wanted.height() > below && above >= below);
  QPoint at(anchor.left(), up ? anchor.top() - kAnchorGap - wanted.height() : anchor.bottom() + kAnchorGap);
  at.setX(std::clamp(at.x(), room.left(), std::max(room.left(), room.right() - wanted.width())));
  at.setY(std::clamp(at.y(), room.top(), std::max(room.top(), room.bottom() - wanted.height())));
  setSlot(QRect(host != nullptr ? host->mapFromGlobal(at) : at, wanted));
  show();
  raise();
  qDebug().noquote() << QStringLiteral("Mount list shown for %1: %2")
                            .arg(logTitle, logged.join(QStringLiteral(", ")));
  qDebug().noquote() << QStringLiteral("Mount list marks for %1: %2")
                            .arg(logTitle, marks.join(QStringLiteral(", ")));
  if (tree) {
    // Once the card has its place.
    TestSync::singleShot(0, this, [this] {
      if (isVisible()) {
        logArrows();
      }
    });
  }
}

void MountCard::cellLeft() {
  if (isVisible()) {
    m_closing.start();
  }
}

void MountCard::dismiss() {
  m_closing.stop();
  if (!isHidden()) {
    hide();
  }
}

void MountCard::hoverRow(int row) {
  if (row == m_hovered) {
    return;
  }
  m_hovered = row;
  m_list->viewport()->update(); // the hovered row's band
  if (row >= 0 && row < m_rows.size()) {
    qDebug().noquote() << QStringLiteral("Mount list row %1 hovered").arg(m_rows[row].row.logText());
    if (m_actions.hover) {
      m_actions.hover(&m_rows[row].row);
    }
  } else if (m_actions.hover) {
    m_actions.hover(nullptr);
  }
}

bool MountCard::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_list->viewport()) {
    switch (event->type()) {
    case QEvent::MouseMove: {
      m_closing.stop();
      const auto* move = static_cast<QMouseEvent*>(event);
      hoverRow(m_list->indexAt(move->position().toPoint()).row());
      break;
    }
    case QEvent::MouseButtonRelease: {
      const auto* release = static_cast<QMouseEvent*>(event);
      const int row = m_list->indexAt(release->position().toPoint()).row();
      // A component's arrow in a tree (mitcad#7328): the card stays.
      if (release->button() == Qt::LeftButton && onArrow(row, release->position().toPoint())) {
        toggle(row);
        return true;
      }
      if (release->button() == Qt::LeftButton && row >= 0 && row < m_rows.size()) {
        const Row chosen = m_rows[row].row;
        qDebug().noquote() << QStringLiteral("Mount list row %1 clicked").arg(chosen.logText());
        dismiss();
        // After the click has returned: the edit may ask in a dialog.
        if (m_actions.edit) {
          QTimer::singleShot(0, this, [edit = m_actions.edit, chosen] { edit(chosen); });
        }
        return true;
      }
      break;
    }
    case QEvent::ContextMenu: {
      // The menu of the row's mount (mitcad#7328), the card closed first.
      const auto* asked = static_cast<QContextMenuEvent*>(event);
      const int row = m_list->indexAt(asked->pos()).row();
      if (row >= 0 && row < m_rows.size() && m_actions.menu && (m_rows[row].folds || m_rows[row].under)) {
        const Row chosen = m_rows[row].row;
        const QPoint at = asked->globalPos();
        dismiss();
        QTimer::singleShot(0, this, [menu = m_actions.menu, chosen, at] { menu(chosen, at); });
        return true;
      }
      break;
    }
    case QEvent::Leave:
      hoverRow(-1);
      break;
    default:
      break;
    }
  }
  return GlassCard::eventFilter(watched, event);
}

void MountCard::enterEvent(QEnterEvent* event) {
  m_closing.stop();
  GlassCard::enterEvent(event);
}

void MountCard::leaveEvent(QEvent* event) {
  m_closing.start();
  GlassCard::leaveEvent(event);
}

void MountCard::keyPressEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_Escape) {
    dismiss();
    return;
  }
  GlassCard::keyPressEvent(event);
}

void MountCard::hideEvent(QHideEvent* event) {
  m_closing.stop();
  hoverRow(-1);
  if (!m_joint.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Mount list closed");
  }
  m_joint.clear();
  if (!isHidden()) {
    // Hidden with the window it is a part of (another document's page
    // shown): it stays closed when that window comes back.
    QTimer::singleShot(0, this, &MountCard::dismiss);
  }
  GlassCard::hideEvent(event);
}

} // namespace mitcad
