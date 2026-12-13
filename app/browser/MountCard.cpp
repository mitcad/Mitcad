// SPDX-License-Identifier: MIT
#include "MountCard.hpp"

#include <algorithm>
#include <utility>

#include <QApplication>
#include <QEnterEvent>
#include <QEvent>
#include <QGuiApplication>
#include <QHideEvent>
#include <QKeyEvent>
#include <QListWidget>
#include <QMouseEvent>
#include <QPainter>
#include <QScreen>
#include <QStyle>
#include <QStyledItemDelegate>
#include <QtLogging>

#include "BrowserRows.hpp"
#include "ComponentColors.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Icons.hpp"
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
    QStyleOptionViewItem plain = option;
    plain.rect.setLeft(content.left());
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

void MountCard::showFor(const QString& joint, const QString& title, QVector<Row> rows, const QRect& anchor) {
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
  for (const Row& row : std::as_const(m_rows)) {
    auto* item = new QListWidgetItem(themeIcon(row.icon), row.text, m_list);
    item->setFlags(Qt::ItemIsEnabled);
    item->setData(kColourRole, row.colour);
    logged << row.text;
    marks << QStringLiteral("%1 %2").arg(row.text, markName(row.colour, dark));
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
  int shown = std::max(1, std::min(static_cast<int>(m_rows.size()), kShownRows));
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
                            .arg(title, logged.join(QStringLiteral(", ")));
  qDebug().noquote() << QStringLiteral("Mount list marks for %1: %2")
                            .arg(title, marks.join(QStringLiteral(", ")));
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
    qDebug().noquote() << QStringLiteral("Mount list row %1 hovered").arg(m_rows[row].text);
    if (m_actions.hover) {
      m_actions.hover(&m_rows[row]);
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
      if (release->button() == Qt::LeftButton && row >= 0 && row < m_rows.size()) {
        const Row chosen = m_rows[row];
        qDebug().noquote() << QStringLiteral("Mount list row %1 clicked").arg(chosen.text);
        dismiss();
        // After the click has returned: the edit may ask in a dialog.
        if (m_actions.edit) {
          QTimer::singleShot(0, this, [edit = m_actions.edit, chosen] { edit(chosen); });
        }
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
