// SPDX-License-Identifier: MIT
#include "CommandIconGrid.hpp"

#include <algorithm>

#include <QApplication>
#include <QContextMenuEvent>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QScrollBar>
#include <QStyle>
#include <QStyleOptionFocusRect>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>

#include "RecentCommandGrid.hpp"

namespace mitcad {
namespace {

constexpr int kIdRole = Qt::UserRole;
constexpr int kRunnableRole = Qt::UserRole + 1;
// The icon (24 px, "11. Icons") and 4 px above and below it ("8. Spacing"):
// two rows of room stay small (mitcad#4104).
constexpr int kIconSize = 24;
constexpr int kIconPadding = 4;

// An icon centred in its cell over the view's own hover and the focus
// frame; grayed when its command cannot run now, so that it still takes the
// keys, the menu and a drag.
class IconDelegate : public QStyledItemDelegate {
public:
  using QStyledItemDelegate::QStyledItemDelegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QStyleOptionViewItem panel(option);
    initStyleOption(&panel, index);
    const QWidget* widget = option.widget;
    QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    panel.text.clear();
    panel.icon = QIcon();
    // No selection mark (mitcad#4104): in the icon mode the style paints the
    // selection over the text's place under the icon, which without a text
    // is a thin bar that says nothing. The current icon shows as the focus
    // frame around its cell below; a hover fills the whole cell.
    panel.state &= ~QStyle::State_Selected;
    panel.showDecorationSelected = true;
    style->drawPrimitive(QStyle::PE_PanelItemViewItem, &panel, painter, widget);
    const bool runnable = index.data(kRunnableRole).toBool();
    const QIcon icon = index.data(Qt::DecorationRole).value<QIcon>();
    const QSize size(kIconSize, kIconSize);
    const QRect place = QStyle::alignedRect(option.direction, Qt::AlignCenter, size, option.rect);
    icon.paint(painter, place, Qt::AlignCenter, runnable ? QIcon::Normal : QIcon::Disabled);
    if (option.state.testFlag(QStyle::State_HasFocus)) {
      QStyleOptionFocusRect focus;
      focus.QStyleOption::operator=(option);
      focus.rect = option.rect.adjusted(1, 1, -1, -1);
      style->drawPrimitive(QStyle::PE_FrameFocusRect, &focus, painter, widget);
    }
  }

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    Q_UNUSED(index);
    const auto* view = qobject_cast<const QListView*>(option.widget);
    const QSize grid = view != nullptr ? view->gridSize() : QSize();
    return grid.isValid() ? grid : QSize(kIconSize + 2 * kIconPadding, kIconSize + 2 * kIconPadding);
  }
};

} // namespace

CommandIconGrid::CommandIconGrid(bool reorder, QWidget* parent) : QListWidget(parent), m_reorder(reorder) {
  setViewMode(QListView::IconMode);
  // Moved only by the drag of our own below, which keeps the order.
  setMovement(QListView::Static);
  setFlow(QListView::LeftToRight);
  setWrapping(true);
  setResizeMode(QListView::Adjust);
  setUniformItemSizes(true);
  setSpacing(0);
  setIconSize(QSize(kIconSize, kIconSize));
  setSelectionMode(QAbstractItemView::SingleSelection);
  setDragEnabled(false);
  setEditTriggers(QAbstractItemView::NoEditTriggers);
  setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
  setFocusPolicy(Qt::StrongFocus);
  setTabKeyNavigation(false);
  setItemDelegate(new IconDelegate(this));
}

int CommandIconGrid::cellHeight() {
  return kIconSize + 2 * kIconPadding;
}

void CommandIconGrid::setEntries(const std::vector<Entry>& entries) {
  const QListWidgetItem* current = currentItem();
  const QString keep = current != nullptr ? current->data(kIdRole).toString() : QString();
  clear();
  QListWidgetItem* again = nullptr;
  for (const Entry& entry : entries) {
    auto* item = new QListWidgetItem(entry.icon, QString(), this);
    item->setData(kIdRole, entry.id);
    item->setData(kRunnableRole, entry.runnable);
    item->setData(Qt::AccessibleTextRole, entry.name);
    item->setData(Qt::AccessibleDescriptionRole, entry.tip);
    item->setToolTip(entry.tip);
    item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
    if (!keep.isEmpty() && entry.id == keep) {
      again = item;
    }
  }
  if (again != nullptr) {
    setCurrentItem(again);
  }
  // Empty, its line says how it fills (drawn by paintEvent).
  setAccessibleDescription(entries.empty() ? m_placeholder : QString());
  viewport()->update();
}

void CommandIconGrid::setPlaceholder(const QString& text) {
  m_placeholder = text;
  if (count() == 0) {
    setAccessibleDescription(text);
  }
  viewport()->update();
}

void CommandIconGrid::paintEvent(QPaintEvent* event) {
  QListWidget::paintEvent(event);
  if (count() > 0 || m_placeholder.isEmpty()) {
    return;
  }
  // "An empty list says how to fill it" (docs/ui-conventions.md, chapter 6):
  // the placeholder text color at the view's top left.
  QPainter painter(viewport());
  painter.setPen(palette().color(QPalette::PlaceholderText));
  const QRect area = viewport()->rect().adjusted(2 * kIconPadding, kIconPadding, -2 * kIconPadding, -kIconPadding);
  painter.drawText(area, Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, m_placeholder);
}

QStringList CommandIconGrid::ids() const {
  QStringList shown;
  for (int row = 0; row < count(); ++row) {
    shown.append(item(row)->data(kIdRole).toString());
  }
  return shown;
}

void CommandIconGrid::fitWidth(int width) {
  const int frame = frameWidth();
  const bool scrolls = search::gridRows(count()) > search::kGridRowsShown;
  // The bar's room kept only when there are more rows, so that a bar shown
  // for a pixel never narrows the rows to four icons.
  setVerticalScrollBarPolicy(scrolls ? Qt::ScrollBarAlwaysOn : Qt::ScrollBarAlwaysOff);
  const int bar = scrolls ? style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, this) : 0;
  const int cellWidth = std::max(cellHeight(), (width - 2 * frame - bar) / search::kGridColumns);
  setGridSize(QSize(cellWidth, cellHeight()));
  // Always the room of two rows (mitcad#4104): the window keeps its size
  // as icons come and go, and an empty grid shows its placeholder there.
  setFixedSize(width, search::kGridRowsShown * cellHeight() + 2 * frame);
  verticalScrollBar()->setSingleStep(cellHeight());
  doItemsLayout();
}

void CommandIconGrid::runItem(const QListWidgetItem* item) {
  if (item == nullptr || !item->data(kRunnableRole).toBool()) {
    return;
  }
  emit run(item->data(kIdRole).toString());
}

void CommandIconGrid::moveItem(QListWidgetItem* item, int index) {
  const int from = row(item);
  const int to = std::clamp(index, 0, count() - 1);
  if (from < 0 || from == to) {
    return;
  }
  takeItem(from);
  insertItem(to, item);
  setCurrentItem(item);
}

void CommandIconGrid::keyPressEvent(QKeyEvent* event) {
  QListWidgetItem* current = currentItem();
  switch (event->key()) {
  case Qt::Key_Return:
  case Qt::Key_Enter:
    runItem(current);
    event->accept();
    return;
  case Qt::Key_Escape:
    emit escaped();
    event->accept();
    return;
  case Qt::Key_Left:
  case Qt::Key_Right:
    // Ctrl and an arrow move a pinned icon one place.
    if (m_reorder && current != nullptr && event->modifiers().testFlag(Qt::ControlModifier)) {
      const int from = row(current);
      moveItem(current, from + (event->key() == Qt::Key_Left ? -1 : 1));
      if (row(current) != from) {
        emit moved(current->data(kIdRole).toString(), row(current));
      }
      event->accept();
      return;
    }
    break;
  case Qt::Key_F10:
    if (event->modifiers().testFlag(Qt::ShiftModifier) && current != nullptr) {
      emit menuRequested(current->data(kIdRole).toString(),
                         viewport()->mapToGlobal(visualItemRect(current).center()));
      event->accept();
      return;
    }
    break;
  default:
    break;
  }
  QListWidget::keyPressEvent(event);
}

void CommandIconGrid::contextMenuEvent(QContextMenuEvent* event) {
  // The mouse's from the viewport (its coordinates), the keyboard's (the
  // Menu key) for the current icon.
  const QListWidgetItem* item = event->reason() == QContextMenuEvent::Mouse ? itemAt(event->pos()) : currentItem();
  if (item == nullptr) {
    return;
  }
  const QPoint at = event->reason() == QContextMenuEvent::Mouse
                        ? event->globalPos()
                        : viewport()->mapToGlobal(visualItemRect(item).center());
  emit menuRequested(item->data(kIdRole).toString(), at);
  event->accept();
}

void CommandIconGrid::mousePressEvent(QMouseEvent* event) {
  m_dragging = false;
  m_pressed = event->button() == Qt::LeftButton ? itemAt(event->position().toPoint()) : nullptr;
  m_pressAt = event->position().toPoint();
  QListWidget::mousePressEvent(event);
}

void CommandIconGrid::mouseMoveEvent(QMouseEvent* event) {
  if (!m_reorder || m_pressed == nullptr || !event->buttons().testFlag(Qt::LeftButton)) {
    QListWidget::mouseMoveEvent(event);
    return;
  }
  const QPoint at = event->position().toPoint();
  if (!m_dragging) {
    if ((at - m_pressAt).manhattanLength() < QApplication::startDragDistance()) {
      QListWidget::mouseMoveEvent(event);
      return;
    }
    m_dragging = true;
    viewport()->setCursor(Qt::ClosedHandCursor);
  }
  // The icon goes where the pointer is, while it moves; past the last icon
  // it is the last.
  int target = row(m_pressed);
  if (const QListWidgetItem* over = itemAt(at)) {
    target = row(over);
  } else if (count() > 0) {
    const QRect last = visualItemRect(item(count() - 1));
    if (at.y() > last.bottom() || (at.y() >= last.top() && at.x() > last.right())) {
      target = count() - 1;
    }
  }
  moveItem(m_pressed, target);
  event->accept();
}

void CommandIconGrid::mouseReleaseEvent(QMouseEvent* event) {
  QListWidgetItem* pressed = m_pressed;
  m_pressed = nullptr;
  if (m_dragging) {
    m_dragging = false;
    viewport()->unsetCursor();
    event->accept();
    if (pressed != nullptr) {
      emit moved(pressed->data(kIdRole).toString(), row(pressed));
    }
    return;
  }
  const bool click = event->button() == Qt::LeftButton && pressed != nullptr &&
                     itemAt(event->position().toPoint()) == pressed;
  QListWidget::mouseReleaseEvent(event);
  if (click) {
    runItem(pressed);
  }
}

} // namespace mitcad
