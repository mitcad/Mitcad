// SPDX-License-Identifier: MIT
#include "CommandSearch.hpp"

#include <initializer_list>
#include <utility>
#include <vector>

#include <algorithm>

#include <QAbstractButton>
#include <QAbstractItemModel>
#include <QAction>
#include <QBrush>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QFont>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QMenu>
#include <QMouseEvent>
#include <QPalette>
#include <QPointer>
#include <QResizeEvent>
#include <QScreen>
#include <QSettings>
#include <QSignalBlocker>
#include <QSizePolicy>
#include <QStringList>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QWindow>
#include <QtLogging>

#include "CommandLayout.hpp"
#include "CommandRegistry.hpp"
#include "CommandSearchPlace.hpp"
#include "CommandSearchRank.hpp"
#include "Diagnostics.hpp"
#include "Dialogs.hpp"
#include "Icons.hpp"
#include "Language.hpp"
#include "PanelTree.hpp"
#include "PopupInputFocus.hpp"
#include "QuickAccess.hpp"
#include "Ribbon.hpp"
#include "WindowStyle.hpp"
#include "../platform/MacCommandSearch.hpp"

namespace mitcad {
namespace {

// The command chosen last in the search and the text it was chosen with,
// until takeCommandSearchText() takes them.
struct ChosenText {
  QString id;
  QString text;
};

ChosenText& chosenText() {
  static ChosenText chosen;
  return chosen;
}

// The least height of Recent Commands' list (about three rows; it is as
// high as Pinned and Recent together, mitcad#4104); the popup's width is
// kCommandSearchDefaultWidth until the user drags its edge (mitcad#4112).
constexpr int kMinListHeight = 72;
// The strip along the right edge that drags the width: the layout's right
// margin, so that it covers no control.
constexpr int kEdgeGrip = 6;

// The width the user dragged the popup to, kept for the next opening
// (mitcad#4112); logged for the UI tests.
void saveCommandSearchWidth(int width) {
  QSettings().setValue(QLatin1String(kCommandSearchWidthKey), width);
  qDebug().noquote() << QStringLiteral("Command search width: %1 px").arg(width);
}

// The available area of `screen`; empty without one.
QRect areaOf(const QScreen* screen) {
  return screen != nullptr ? screen->availableGeometry() : QRect();
}

// The widest cell of `column` over the listed rows, as the view sizes a
// column to its contents (a row spanning the columns counts for none); -1
// without rows. Public through QAbstractItemView, protected in QTreeView.
// Every row is measured: for the UI tests' checks; the columns are fitted
// with CommandSearch::widestListed.
int widestCell(const QTreeWidget* list, int column) {
  return static_cast<const QAbstractItemView*>(list)->sizeHintForColumn(column);
}

} // namespace

QString takeCommandSearchText(const QString& commandId) {
  ChosenText& chosen = chosenText();
  const QString text = chosen.id == commandId ? chosen.text : QString();
  chosen = ChosenText();
  return text;
}

CommandSearch::CommandSearch(CommandRegistry& registry, QWidget* parent)
    : QFrame(parent, Qt::Popup), m_registry(registry) {
  setObjectName(QStringLiteral("commandSearch"));
  setAccessibleName(tr("Command Search"));
  setFrameShape(QFrame::StyledPanel);
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(6, 6, 6, 6);
  m_edit = new QLineEdit;
  m_edit->setObjectName(QStringLiteral("commandSearchInput"));
  m_edit->setAccessibleName(tr("Command Search"));
  m_edit->setPlaceholderText(tr("Search commands"));
  m_edit->setClearButtonEnabled(true);
  m_edit->installEventFilter(this);
  m_list = new QTreeWidget;
  panel::setCompactIndentation(m_list, panel::Indent::Flat);
  m_list->setObjectName(QStringLiteral("commandSearchResults"));
  m_list->setAccessibleName(tr("Commands"));
  // The command, its place (mitcad#1983) and its shortcut.
  m_list->setColumnCount(3);
  m_list->setHeaderHidden(true);
  m_list->setRootIsDecorated(false);
  m_list->setFocusPolicy(Qt::NoFocus);
  // The name gets its width first, the shortcut stays whole and the place
  // takes the rest, elided at its end (mitcad#4112, fitColumns): sized to
  // the contents, the place's long lines of several tabs left the names a
  // few letters.
  m_list->header()->setStretchLastSection(false);
  m_list->header()->setMinimumSectionSize(0);
  m_list->header()->setSectionResizeMode(0, QHeaderView::Fixed);
  m_list->header()->setSectionResizeMode(1, QHeaderView::Stretch);
  m_list->header()->setSectionResizeMode(2, QHeaderView::Fixed);
  m_list->setTextElideMode(Qt::ElideRight);
  m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  // The columns fitted again when the list's width changes (the popup's
  // edge dragged, its scroll bar shown or hidden).
  m_list->viewport()->installEventFilter(this);
  // Recent Commands with nothing recorded yet (mitcad#3492): plain text.
  m_note = new QLabel(tr("No recent commands yet. Type to search all commands."));
  m_note->setObjectName(QStringLiteral("commandSearchNote"));
  m_note->setWordWrap(true);
  // In the list's place (mitcad#4104): its whole height, the text at the
  // top left as an empty list's line.
  m_note->setAlignment(Qt::AlignLeft | Qt::AlignTop);
  m_note->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
  m_note->hide();
  // Recent Commands' Pinned and Recent grids above the field (mitcad#3803),
  // each with its heading; hidden in Command Search. Each heading is as high
  // as its text, never more (mitcad#4104).
  m_pinnedLabel = new QLabel(tr("Pinned"));
  m_pinnedLabel->setObjectName(QStringLiteral("recentCommandsPinnedLabel"));
  m_pinnedLabel->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  m_pinned = new CommandIconGrid(true);
  m_pinned->setObjectName(QStringLiteral("recentCommandsPinned"));
  m_pinned->setAccessibleName(tr("Pinned commands"));
  m_pinned->setPlaceholder(tr("No pinned commands yet. Right-click a command to pin it here."));
  m_pinnedLabel->setBuddy(m_pinned);
  m_recentHeader = new QWidget;
  m_recentHeader->setObjectName(QStringLiteral("recentCommandsRecentHeader"));
  m_recentHeader->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  auto* header = new QHBoxLayout(m_recentHeader);
  header->setContentsMargins(0, 0, 0, 0);
  header->setSpacing(4);
  auto* recentLabel = new QLabel(tr("Recent"));
  recentLabel->setObjectName(QStringLiteral("recentCommandsRecentLabel"));
  m_order = new QComboBox;
  m_order->setObjectName(QStringLiteral("recentCommandsOrder"));
  m_order->setAccessibleName(tr("Order of recent commands"));
  m_order->setToolTip(tr("Newest first, or the commands you start most often first"));
  m_order->addItem(tr("Newest first"));
  m_order->addItem(tr("Most used"));
  m_order->setFocusPolicy(Qt::StrongFocus);
  header->addWidget(recentLabel);
  header->addStretch(1);
  header->addWidget(m_order);
  m_recentGrid = new CommandIconGrid(false);
  m_recentGrid->setObjectName(QStringLiteral("recentCommandsRecent"));
  m_recentGrid->setAccessibleName(tr("Recent commands"));
  m_recentGrid->setPlaceholder(tr("No recent commands yet. The commands you start are listed here."));
  recentLabel->setBuddy(m_recentGrid);
  for (QWidget* widget : {static_cast<QWidget*>(m_pinnedLabel), static_cast<QWidget*>(m_pinned), m_recentHeader,
                          static_cast<QWidget*>(m_recentGrid)}) {
    widget->hide();
    layout->addWidget(widget);
  }
  // Recent Commands' header (mitcad#3849): the handle that moves the
  // window, at the left as the toolbar panel's is, and Keep visible; as a
  // panel's title row (mitcad#4104) with the title after the handle and
  // Close at the right end.
  m_header = new QWidget;
  m_header->setObjectName(QStringLiteral("commandSearchHeader"));
  m_header->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  auto* headerRow = new QHBoxLayout(m_header);
  headerRow->setContentsMargins(0, 0, 0, 0);
  headerRow->setSpacing(4);
  m_handle = new QToolButton;
  m_handle->setObjectName(QStringLiteral("commandSearchHandle"));
  m_handle->setAccessibleName(tr("Move Recent Commands"));
  m_handle->setToolTip(tr("Drag to move Recent Commands. Double-click to center it again."));
  m_handle->setIcon(themeIcon(QStringLiteral("cube-grip")));
  m_handle->setAutoRaise(true);
  // Tab focus only, as the orientation cube's handle: a click leaves the
  // keyboard in the search field.
  m_handle->setFocusPolicy(Qt::TabFocus);
  m_handle->setCursor(Qt::OpenHandCursor);
  m_handle->installEventFilter(this);
  m_keep = new QCheckBox(tr("Keep visible"));
  m_keep->setObjectName(QStringLiteral("commandSearchKeepVisible"));
  m_keep->setToolTip(tr("Keep Recent Commands open while you work in the design"));
  m_keep->setFocusPolicy(Qt::TabFocus);
  // The title as a panel's (SectionTitle: the panels' title font and
  // color); a drag on it moves the window as one on the handle does.
  auto* title = new SectionTitle(tr("Recent Commands"));
  title->setObjectName(QStringLiteral("commandSearchTitle"));
  title->installEventFilter(this);
  m_title = title;
  m_close = newPanelCloseButton();
  m_close->setObjectName(QStringLiteral("commandSearchClose"));
  m_close->setAccessibleName(tr("Close"));
  m_close->setToolTip(tr("Close Recent Commands"));
  connect(m_close, &QAbstractButton::clicked, this, [this] {
    qDebug() << "Recent commands closed by its Close button";
    hide();
  });
  headerRow->addWidget(m_handle, 0, Qt::AlignVCenter);
  headerRow->addWidget(m_title, 0, Qt::AlignVCenter);
  headerRow->addStretch(1);
  headerRow->addWidget(m_keep, 0, Qt::AlignVCenter);
  headerRow->addWidget(m_close, 0, Qt::AlignVCenter);
  m_header->hide();
  // Queued: the window's flags change after the click is over.
  connect(m_keep, &QCheckBox::toggled, this, &CommandSearch::setKeepVisible, Qt::QueuedConnection);
  // Above the grids and the field, the layout's first row.
  layout->insertWidget(0, m_header);
  layout->addWidget(m_edit);
  layout->addWidget(m_note);
  layout->addWidget(m_list);
  // The keys' order: the field, then Pinned, then Recent and its order.
  setTabOrder(m_edit, m_pinned);
  setTabOrder(m_pinned, m_recentGrid);
  setTabOrder(m_recentGrid, m_order);
  resize(m_width, 300);
  // Explicit, so that Recent Commands' height is the sum of its sections
  // (mitcad#4104); the macOS presentation sets its own.
  layout->setSpacing(6);
  mac::styleCommandSearch(this, m_edit, m_list, layout);
  // The strip along the right edge that drags the popup's width
  // (mitcad#4112), over the layout's right margin, beside the list's
  // scroll bar; placed by resizeEvent.
  m_edge = new QWidget(this);
  m_edge->setObjectName(QStringLiteral("commandSearchEdge"));
  m_edge->setAccessibleName(tr("Command Search width"));
  m_edge->setToolTip(tr("Drag to change the width. Double-click for the default width."));
  m_edge->setCursor(Qt::SizeHorCursor);
  m_edge->installEventFilter(this);
  connect(m_edit, &QLineEdit::textChanged, this, &CommandSearch::fill);
  // The place lines are made again after the user changed the layout.
  connect(&CommandLayoutStore::instance(), &CommandLayoutStore::changed, this, [this] { m_placeLines.clear(); });
  connect(m_list, &QTreeWidget::itemActivated, this, &CommandSearch::choose);
  connect(m_list, &QTreeWidget::itemClicked, this, &CommandSearch::choose);
  m_list->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_list, &QWidget::customContextMenuRequested, this, &CommandSearch::openRowMenu);
  for (CommandIconGrid* grid : {m_pinned, m_recentGrid}) {
    connect(grid, &CommandIconGrid::run, this, &CommandSearch::runFromGrid);
    connect(grid, &CommandIconGrid::escaped, this, [this] {
      if (m_recent && m_keepVisible) {
        returnToDesign(); // kept visible (mitcad#3849)
      } else {
        hide();
      }
    });
    connect(grid, &CommandIconGrid::menuRequested, this,
            [this, grid](const QString& id, const QPoint& at) { openMenuOf(id, at, grid); });
  }
  // A pinned icon dragged or moved with Ctrl and an arrow: the pins' order.
  connect(m_pinned, &CommandIconGrid::moved, this, [this](const QString& id, int index) {
    if (m_pins.move(id, index)) {
      qDebug().noquote() << QStringLiteral("Recent commands pin %1 moved to %2").arg(id).arg(index + 1);
    }
  });
  connect(m_order, &QComboBox::currentIndexChanged, this, [this](int index) {
    const search::RecentOrder order = index == 1 ? search::RecentOrder::MostUsed : search::RecentOrder::Newest;
    if (order == search::recentCommandOrder()) {
      return;
    }
    search::setRecentCommandOrder(order);
    qDebug().noquote() << QStringLiteral("Recent commands order: %1").arg(m_order->currentText());
    fillGrids();
    layoutPopup(nullptr);
  });
  // The header's controls come last (mitcad#3849): the field, Pinned,
  // Recent and its order, then Keep visible and the handle.
  setTabOrder(m_order, m_keep);
  setTabOrder(m_keep, m_handle);
  // Its design window hidden or shown (closed, another design's tab): the
  // kept window goes and comes with it (mitcad#3849).
  if (parent != nullptr) {
    parent->installEventFilter(this);
  }
  // A screen disconnected or changed: the window back on the screens left.
  const auto watch = [this](QScreen* screen) {
    connect(screen, &QScreen::availableGeometryChanged, this, &CommandSearch::refitToScreens, Qt::QueuedConnection);
  };
  for (QScreen* screen : QGuiApplication::screens()) {
    watch(screen);
  }
  connect(qGuiApp, &QGuiApplication::screenAdded, this, watch);
  connect(qGuiApp, &QGuiApplication::screenRemoved, this, &CommandSearch::refitToScreens, Qt::QueuedConnection);
}

QPoint CommandSearch::ownerCenter() const {
  const QWidget* owner = parentWidget();
  return owner != nullptr ? owner->window()->frameGeometry().center() : frameGeometry().center();
}

namespace {

QList<QRect> availableAreas() {
  QList<QRect> areas;
  for (const QScreen* screen : QGuiApplication::screens()) {
    areas.append(screen->availableGeometry());
  }
  return areas;
}

QString placeText(const QRect& frame) {
  return QStringLiteral("%1,%2 %3x%4").arg(frame.x()).arg(frame.y()).arg(frame.width()).arg(frame.height());
}

} // namespace

bool CommandSearch::wholeOnScreen() const {
  for (const QRect& area : availableAreas()) {
    if (area.contains(frameGeometry())) {
      return true;
    }
  }
  return false;
}

void CommandSearch::placeAt(const QRect& frame, const char* how) {
  const QRect fitted = fitCommandSearchFrame(frame, availableAreas(), ownerCenter());
  if (fitted.size() != size()) {
    setPopupSize(fitted.size());
  }
  move(fitted.topLeft());
  m_moved = true;
  m_place = fitted.topLeft();
  qDebug().noquote() << QStringLiteral("Recent commands moved %1 to %2%3")
                            .arg(QString::fromLatin1(how), placeText(fitted),
                                 fitted != frame ? QStringLiteral(" (fitted to the screens)") : QString());
}

void CommandSearch::resetPlace() {
  m_moved = false;
  const QRect frame = fitCommandSearchFrame(defaultCommandSearchFrame(m_center, size()), availableAreas(),
                                            ownerCenter());
  move(frame.topLeft());
  qDebug().noquote() << QStringLiteral("Recent commands centered again at %1").arg(placeText(frame));
}

void CommandSearch::refitToScreens() {
  const QList<QRect> areas = availableAreas();
  if (m_moved) {
    m_place = fitCommandSearchFrame(QRect(m_place, size()), areas, ownerCenter()).topLeft();
  }
  if (!isVisible() || m_dragging) {
    return;
  }
  const QRect fitted = fitCommandSearchFrame(frameGeometry(), areas, ownerCenter());
  if (fitted != frameGeometry()) {
    setPopupSize(fitted.size());
    move(fitted.topLeft());
    qDebug().noquote() << QStringLiteral("Recent commands fitted to the screens at %1").arg(placeText(fitted));
  }
}

bool CommandSearch::ownWindow() const {
  return windowType() != Qt::Popup;
}

bool CommandSearch::placesItself() const {
  return commandSearchPlacesItself(QGuiApplication::platformName(), ownWindow());
}

bool CommandSearch::handleEvent(QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseButtonPress: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    if (mouse->button() != Qt::LeftButton) {
      return false;
    }
    if (commandSearchDrag(QGuiApplication::platformName(), ownWindow()) == CommandSearchDrag::SystemMove) {
      // Wayland (mitcad#3921): the compositor moves a window of its own and
      // keeps its place; the application cannot.
      QWindow* window = windowHandle();
      if (window != nullptr && window->startSystemMove()) {
        qDebug() << "Recent commands moved by its handle through the window system";
      } else {
        qDebug() << "Recent commands: the window system did not start a move";
      }
      m_edit->setFocus();
      return true;
    }
    m_dragging = true;
    m_dragStart = pos();
    m_grab = mouse->globalPosition().toPoint() - pos();
    m_handle->setCursor(Qt::ClosedHandCursor);
    return true;
  }
  case QEvent::MouseMove: {
    if (!m_dragging) {
      return false;
    }
    // Anywhere while dragged, onto another screen too; fitted on the drop.
    move(static_cast<QMouseEvent*>(event)->globalPosition().toPoint() - m_grab);
    return true;
  }
  case QEvent::MouseButtonRelease: {
    if (!m_dragging || static_cast<QMouseEvent*>(event)->button() != Qt::LeftButton) {
      return false;
    }
    m_dragging = false;
    m_handle->setCursor(Qt::OpenHandCursor);
    // A click without a move (a double-click's first) moves nothing.
    if (pos() != m_dragStart) {
      placeAt(frameGeometry(), "by its handle");
    }
    m_edit->setFocus();
    return true;
  }
  case QEvent::MouseButtonDblClick:
    m_dragging = false;
    m_handle->setCursor(Qt::OpenHandCursor);
    if (placesItself()) {
      resetPlace();
    }
    return true;
  case QEvent::KeyPress: {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (m_dragging && key->key() == Qt::Key_Escape) {
      // Esc during a drag puts it back where the drag started.
      m_dragging = false;
      m_handle->setCursor(Qt::OpenHandCursor);
      move(m_dragStart);
      return true;
    }
    QPoint step;
    switch (key->key()) {
    case Qt::Key_Left:
      step = QPoint(-kCommandSearchStep, 0);
      break;
    case Qt::Key_Right:
      step = QPoint(kCommandSearchStep, 0);
      break;
    case Qt::Key_Up:
      step = QPoint(0, -kCommandSearchStep);
      break;
    case Qt::Key_Down:
      step = QPoint(0, kCommandSearchStep);
      break;
    case Qt::Key_Delete:
    case Qt::Key_Backspace:
      break;
    default:
      return false;
    }
    if (!placesItself()) {
      // A window of its own on Wayland (mitcad#3921): the compositor places
      // it, the keys move nothing; still the handle's, never a shortcut's.
      qDebug() << "Recent commands: the window system places this window";
      return true;
    }
    if (step.isNull()) {
      resetPlace();
    } else {
      placeAt(frameGeometry().translated(step), "by the keyboard");
    }
    return true;
  }
  case QEvent::ShortcutOverride: {
    // The handle's own keys, never a shortcut's.
    const int key = static_cast<QKeyEvent*>(event)->key();
    if (key == Qt::Key_Left || key == Qt::Key_Right || key == Qt::Key_Up || key == Qt::Key_Down ||
        key == Qt::Key_Delete || key == Qt::Key_Backspace) {
      event->accept();
      return true;
    }
    return false;
  }
  default:
    return false;
  }
}

void CommandSearch::dragHandleBy(const QString& offset) {
  const QStringList parts = offset.split(QLatin1Char(','));
  bool xRead = false;
  bool yRead = false;
  const int dx = parts.size() == 2 ? parts.at(0).trimmed().toInt(&xRead) : 0;
  const int dy = parts.size() == 2 ? parts.at(1).trimmed().toInt(&yRead) : 0;
  if (!xRead || !yRead || !m_handle->isVisible()) {
    qWarning().noquote() << QStringLiteral("Recent commands: no drag by '%1'").arg(offset);
    return;
  }
  const QPoint local = m_handle->rect().center();
  const QPoint global = m_handle->mapToGlobal(local);
  const QPoint moved = global + QPoint(dx, dy);
  QMouseEvent press(QEvent::MouseButtonPress, QPointF(local), QPointF(local), QPointF(global), Qt::LeftButton,
                    Qt::LeftButton, Qt::NoModifier);
  QCoreApplication::sendEvent(m_handle, &press);
  const QPointF movedLocal = QPointF(local + QPoint(dx, dy));
  QMouseEvent move(QEvent::MouseMove, movedLocal, movedLocal, QPointF(moved), Qt::NoButton, Qt::LeftButton,
                   Qt::NoModifier);
  QCoreApplication::sendEvent(m_handle, &move);
  QMouseEvent release(QEvent::MouseButtonRelease, movedLocal, movedLocal, QPointF(moved), Qt::LeftButton,
                      Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(m_handle, &release);
}

void CommandSearch::setKeepVisible(bool keep) {
  if (keep == m_keepVisible) {
    return;
  }
  m_keepVisible = keep;
  const bool shown = isVisible();
  const QPoint at = pos();
  // Changing the flags hides the window: not a close (hideEvent).
  m_switching = true;
  setWindowFlags(keep ? Qt::Tool | Qt::FramelessWindowHint : Qt::Popup);
  move(at);
  if (shown) {
    show();
    if (keep) {
      // A window of its own takes the keyboard as any window does.
      raise();
      activateWindow();
      m_edit->setFocus();
    } else {
      // A popup again: activated where the system allows it, so that the
      // input method follows the field (mitcad#5556).
      focusPopupField(this, m_edit, Qt::OtherFocusReason, "Recent commands");
    }
  }
  m_switching = false;
  if (m_keep->isChecked() != keep) {
    const QSignalBlocker blocker(m_keep);
    m_keep->setChecked(keep);
  }
  qDebug().noquote() << QStringLiteral("Recent commands keep visible: %1")
                            .arg(keep ? QStringLiteral("on") : QStringLiteral("off"));
}

void CommandSearch::returnToDesign() {
  if (QWidget* owner = parentWidget()) {
    owner->window()->activateWindow();
  }
  qDebug() << "Recent commands: the design has the keyboard";
}

void CommandSearch::refreshKept() {
  if (!isVisible()) {
    return;
  }
  const QTreeWidgetItem* current = m_list->currentItem();
  const QString id = current != nullptr ? current->data(0, Qt::UserRole).toString() : QString();
  fillGrids();
  fill(m_edit->text());
  layoutPopup(nullptr);
  for (int row = 0; !id.isEmpty() && row < m_list->topLevelItemCount(); ++row) {
    QTreeWidgetItem* item = m_list->topLevelItem(row);
    if (item->data(0, Qt::UserRole).toString() == id && (item->flags() & Qt::ItemIsEnabled)) {
      m_list->setCurrentItem(item);
      break;
    }
  }
}

// Kept visible, R is a tool window, and Qt keeps its design window's window
// shortcuts working while a tool window has the keyboard: Esc would cancel
// the design's command instead of reaching R (mitcad#3849). R claims the
// keys it handles itself, as a popup gets them.
bool CommandSearch::event(QEvent* event) {
  if (event->type() == QEvent::LanguageChange) {
    m_placeLines.clear();
  }
  if (event->type() == QEvent::ShortcutOverride && m_recent && m_keepVisible &&
      static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    event->accept();
    return true;
  }
  return QFrame::event(event);
}

void CommandSearch::keyPressEvent(QKeyEvent* event) {
  // Esc with the keyboard on Keep visible or the handle.
  if (event->key() == Qt::Key_Escape) {
    if (m_recent && m_keepVisible) {
      returnToDesign();
    } else {
      hide();
    }
    event->accept();
    return;
  }
  QFrame::keyPressEvent(event);
}

void CommandSearch::openRowMenu(const QPoint& at) {
  const QTreeWidgetItem* item = m_list->itemAt(at);
  const QString id = item != nullptr ? item->data(0, Qt::UserRole).toString() : QString();
  openMenuOf(id, m_list->viewport()->mapToGlobal(at), m_list);
}

void CommandSearch::openMenuOf(const QString& id, const QPoint& globalPos, QWidget* over) {
  if (id.isEmpty() || (!m_quickAccessEntries && !m_recent && !m_navigationBarPinned)) {
    return; // the mode hint's row has no command
  }
  QMenu menu(over != nullptr ? over : this);
  menu.setObjectName(QStringLiteral("commandSearchRowMenu"));
  // Recent Commands (mitcad#3803): pinned without being run, from an icon
  // or a typed row; unpinned the same way.
  QAction* pin = nullptr;
  const bool pinned = m_pins.isPinned(id);
  if (m_recent) {
    pin = menu.addAction(pinned ? tr("Unpin from Recent Commands") : tr("Pin to Recent Commands"));
    pin->setObjectName(QStringLiteral("recentCommandsPin"));
    qDebug().noquote() << QStringLiteral("Recent commands menu %1: %2").arg(id, pin->text());
  }
  // A command that cannot run now can still be added: the group shows it
  // disabled, with the reason in its tooltip.
  QAction* quick = nullptr;
  const bool chosen = QuickAccessSettings::isChosen(id);
  if (m_quickAccessEntries) {
    quick = menu.addAction(chosen ? tr("Remove from Quick Access") : tr("Add to Quick Access"));
    qDebug().noquote() << QStringLiteral("Command search menu %1: %2").arg(id, quick->text());
  }
  // The navigation bar's pin (mitcad#3858, GitHub mitcad/Mitcad#1298), as a
  // toolbar row's menu has it: also for a command without a toolbar place
  // (View › Turntable), so that one the user unpinned can be pinned again.
  QAction* navigation = nullptr;
  const bool onBar = m_navigationBarPinned && m_navigationBarPinned(id);
  if (m_navigationBarPinned) {
    navigation = menu.addAction(onBar ? tr("Unpin from Navigation Bar") : tr("Pin to Navigation Bar"));
    navigation->setObjectName(QStringLiteral("commandSearchNavigationBarPin"));
    qDebug().noquote() << QStringLiteral("Command search menu %1: %2").arg(id, navigation->text());
  }
  // The shared presenter: it closes with its design (mitcad#3341).
  const QPointer<CommandSearch> self(this);
  QAction* picked = execMenu(&menu, globalPos);
  if (self.isNull() || picked == nullptr) {
    return;
  }
  if (picked == quick) {
    QuickAccessSettings::choose(id, !chosen);
  } else if (picked == navigation) {
    emit navigationBarPinRequested(id, !onBar);
  } else if (picked == pin) {
    if (pinned ? m_pins.unpin(id) : m_pins.pin(id)) {
      qDebug().noquote() << (pinned ? QStringLiteral("Recent commands unpinned %1")
                                    : QStringLiteral("Recent commands pinned %1"))
                                .arg(id);
    }
    if (isVisible()) {
      fillGrids();
      layoutPopup(nullptr);
    }
  }
}

void CommandSearch::openCommandMenu(const QString& id) {
  openMenuForTest(id, true);
}

void CommandSearch::openResultMenu(const QString& id) {
  openMenuForTest(id, false);
}

void CommandSearch::openMenuForTest(const QString& id, bool icons) {
  // After the step that asked for it, as a right-click opens it.
  QTimer::singleShot(0, this, [this, id, icons] {
    for (CommandIconGrid* grid : {m_pinned, m_recentGrid}) {
      const qsizetype index = icons && grid->isVisible() ? grid->ids().indexOf(id) : -1;
      if (index >= 0) {
        QListWidgetItem* item = grid->item(static_cast<int>(index));
        grid->setCurrentItem(item);
        grid->scrollToItem(item);
        openMenuOf(id, grid->viewport()->mapToGlobal(grid->visualItemRect(item).center()), grid);
        return;
      }
    }
    for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
      QTreeWidgetItem* item = m_list->topLevelItem(row);
      if (m_list->isVisible() && item->data(0, Qt::UserRole).toString() == id) {
        openRowMenu(m_list->visualItemRect(item).center());
        return;
      }
    }
    qWarning().noquote() << QStringLiteral("Recent commands: no icon or row of %1 to open its menu").arg(id);
  });
}

QString CommandSearch::pinnedCommands() const {
  return m_pinned->ids().join(QLatin1Char(','));
}

QString CommandSearch::recentGridCommands() const {
  return m_recentGrid->ids().join(QLatin1Char(','));
}

search::PlaceCaptions CommandSearch::placeCaptions() const {
  // Where each command sits (mitcad#1983): from the layout held in memory
  // (the default with the user's layer), never read from its file here.
  search::PlaceCaptions captions;
  captions.ribbon = [](const QString& key) { return displayName(key); };
  captions.menu = [this](const QString& key) {
    const QString title = m_menuCaption ? m_menuCaption(key) : QString();
    return title.isEmpty() ? displayName(key) : title;
  };
  captions.menuBar = tr("Menu bar");
  captions.nowhere = tr("No toolbar place");
  return captions;
}

QString CommandSearch::placeOf(const QString& id) const {
  if (m_placeLines.isEmpty()) {
    m_placeLines = search::placeLines(commandLayout(), placeCaptions());
  }
  const auto line = m_placeLines.constFind(id);
  return line != m_placeLines.cend() ? line.value() : tr("No toolbar place");
}

std::vector<CommandIconGrid::Entry> CommandSearch::gridEntries(const QStringList& ids) const {
  std::vector<CommandIconGrid::Entry> entries;
  for (const QString& id : ids) {
    const CommandDef* def = m_registry.find(id);
    QAction* action = def != nullptr ? m_registry.action(def->id) : nullptr;
    // Not there at all for this run (mitcad#2988): kept pinned, not shown.
    if (action == nullptr || commandUnavailable(action)) {
      continue;
    }
    CommandIconGrid::Entry entry;
    entry.id = def->id;
    entry.icon = action->icon();
    entry.name = def->name;
    entry.runnable = action->isEnabled();
    // The name and its place as the search's row says it: "Extrude (Solid ›
    // Create)"; grayed, its mode hint or why it cannot run.
    QString why;
    if (!entry.runnable) {
      why = m_modeHint ? m_modeHint(*def) : QString();
      if (why.isEmpty()) {
        const QString reason = m_unavailableReason ? m_unavailableReason(*def) : QString();
        why = reason.isEmpty() ? tr("Cannot run now") : tr("Cannot run now: %1").arg(reason);
      }
    }
    entry.tip = search::iconToolTip(def->name, placeOf(def->id), why);
    entries.push_back(std::move(entry));
  }
  return entries;
}

QStringList CommandSearch::recentUsed() const {
  return m_sketchList ? search::recentSketchCommandList() : search::recentCommandList();
}

void CommandSearch::followSketchList() {
  if (m_recent && m_keepVisible && isVisible() && (m_inSketch && m_inSketch()) != m_sketchList) {
    refreshKept();
  }
}

void CommandSearch::fillGrids() {
  // In a sketch the sketch's own list (mitcad#4127), read on each filling.
  const bool sketch = m_recent && m_inSketch && m_inSketch();
  if (sketch != m_sketchList) {
    m_sketchList = sketch;
    if (m_recent) {
      qDebug().noquote() << QStringLiteral("Recent commands list: %1")
                                .arg(sketch ? QStringLiteral("sketch") : QStringLiteral("model"));
    }
  }
  if (!m_recent) {
    m_pinned->setEntries({});
    m_recentGrid->setEntries({});
    return;
  }
  m_pinned->setEntries(gridEntries(m_pins.pins()));
  const search::RecentOrder order = search::recentCommandOrder();
  m_order->blockSignals(true);
  m_order->setCurrentIndex(order == search::RecentOrder::MostUsed ? 1 : 0);
  m_order->blockSignals(false);
  m_recentGrid->setEntries(gridEntries(
      search::recentGrid(recentUsed(), m_pins.pins(),
                         m_sketchList ? search::recentSketchCommandCounts() : search::recentCommandCounts(), order)));
}

void CommandSearch::layoutPopup(const QPoint* center) {
  auto* box = static_cast<QVBoxLayout*>(layout());
  const QMargins margins = box->contentsMargins();
  const int inner = m_width - margins.left() - margins.right();
  const bool typed = !m_edit->text().isEmpty();
  // Recent Commands (mitcad#4104): both grids always, each with the room
  // of two rows (empty, its placeholder line), so that the window keeps its
  // size as icons come and go.
  for (QWidget* widget : {static_cast<QWidget*>(m_pinnedLabel), static_cast<QWidget*>(m_pinned), m_recentHeader,
                          static_cast<QWidget*>(m_recentGrid)}) {
    widget->setVisible(m_recent);
  }
  m_pinned->fitWidth(inner);
  m_recentGrid->fitWidth(inner);
  // The list always under the field (mitcad#4104: the recent rows with
  // nothing typed); nothing recorded yet, the note in its place says so.
  const bool note = m_recent && !typed && m_list->topLevelItemCount() == 0;
  m_note->setVisible(note);
  m_list->setVisible(!note);
  if (!m_recent) {
    setPopupSize(QSize(m_width, 300));
  } else {
    // Every part but the list (or the note) has a fixed height, so the
    // layout gives the list what is left: the window exactly as high as
    // its sections, no heading stretched (mitcad#4104).
    const int spacing = std::max(0, box->spacing());
    // Each part as high as the layout makes it: its layout item's size (the
    // size hint grown to the minimum size hint and the minimum size), not
    // the bare size hint; with the bare hints the list came out 2 px short.
    const auto partHeight = [box, inner](QWidget* part) {
      QLayoutItem* item = box->itemAt(box->indexOf(part));
      if (item == nullptr) {
        return part->sizeHint().height();
      }
      return item->hasHeightForWidth() ? item->heightForWidth(inner) : item->sizeHint().height();
    };
    const int header = partHeight(m_header);
    const int pinned = partHeight(m_pinnedLabel) + spacing + partHeight(m_pinned);
    const int recent = partHeight(m_recentHeader) + spacing + partHeight(m_recentGrid);
    const int field = partHeight(m_edit);
    // Pinned and Recent each about a quarter, the field with its results
    // the other half.
    m_listHeight = std::max(kMinListHeight, pinned + spacing + recent - field - spacing);
    // The frame's width (StyledPanel, in the widget's contents margins)
    // around the layout's margins: the layout gets the contents rectangle.
    const QMargins frame = contentsMargins();
    m_sectionsHeight = frame.top() + margins.top() + header + spacing + pinned + spacing + recent + spacing + field +
                       spacing + m_listHeight + margins.bottom() + frame.bottom();
    setPopupSize(QSize(m_width, m_sectionsHeight));
  }
  QPoint topLeft = center != nullptr ? *center - QPoint(width() / 2, height() / 3) : pos();
  // Kept in the work area of the screen it opens on: a small display
  // shortens it, the list scrolls (mitcad#3803).
  const QPoint probe = center != nullptr ? *center : geometry().center();
  if (const QScreen* screen = QGuiApplication::screenAt(probe)) {
    const QRect placed = search::placeInArea(QRect(topLeft, size()), screen->availableGeometry());
    topLeft = placed.topLeft();
    if (placed.size() != size()) {
      setPopupSize(placed.size());
    }
  }
  move(topLeft);
}

void CommandSearch::setPopupSize(const QSize& size) {
  if (m_recent) {
    // Fixed (mitcad#4104): a layout minimum left from rows shown before
    // cannot keep the window taller than its sections, and the system
    // cannot stretch it.
    setFixedSize(size);
    return;
  }
  setMinimumSize(0, 0);
  setMaximumSize(QWIDGETSIZE_MAX, QWIDGETSIZE_MAX);
  resize(size);
}

QString CommandSearch::sizeCheck() const {
  if (!m_recent) {
    return QStringLiteral("ok");
  }
  QStringList differs;
  if (height() != m_sectionsHeight) {
    differs.append(QStringLiteral("the window is %1 px high, its sections %2 px").arg(height()).arg(m_sectionsHeight));
  }
  const std::initializer_list<const QWidget*> headings = {m_header, m_pinnedLabel, m_recentHeader};
  for (const QWidget* heading : headings) {
    if (heading->isVisible() && heading->height() != heading->sizeHint().height()) {
      differs.append(QStringLiteral("%1 is %2 px high, its text %3 px")
                         .arg(heading->objectName().isEmpty() ? QStringLiteral("a heading") : heading->objectName())
                         .arg(heading->height())
                         .arg(heading->sizeHint().height()));
    }
  }
  // Every fixed part as high as it was counted, so that a difference names
  // the part that takes the list's room.
  const auto* box = static_cast<const QVBoxLayout*>(layout());
  const std::initializer_list<QWidget*> parts = {m_header, m_pinnedLabel, m_pinned, m_recentHeader, m_recentGrid, m_edit};
  for (QWidget* part : parts) {
    QLayoutItem* item = box->itemAt(box->indexOf(part));
    if (!part->isVisible() || item == nullptr || item->hasHeightForWidth()) {
      continue;
    }
    if (part->height() != item->sizeHint().height()) {
      differs.append(QStringLiteral("%1 is %2 px high, counted %3 px")
                         .arg(part->objectName())
                         .arg(part->height())
                         .arg(item->sizeHint().height()));
    }
  }
  const QWidget* below = m_note->isVisible() ? static_cast<const QWidget*>(m_note) : m_list;
  if (below->height() != m_listHeight) {
    differs.append(QStringLiteral("%1 is %2 px high, wanted %3 px")
                       .arg(below->objectName())
                       .arg(below->height())
                       .arg(m_listHeight));
  }
  return differs.isEmpty() ? QStringLiteral("ok") : differs.join(QStringLiteral("; "));
}

void CommandSearch::runFromGrid(const QString& id) {
  QAction* action = m_registry.action(id);
  if (action == nullptr || !action->isEnabled()) {
    return;
  }
  chosenText() = ChosenText{id, QString()};
  if (m_recent && m_keepVisible) {
    // Kept visible (mitcad#3849): the window stays, the design takes the
    // keyboard back before the command starts, as for a row of the list.
    qDebug().noquote() << "Command search chose" << id;
    qDebug() << "Recent commands stay visible";
    returnToDesign();
    emit chosen(id);
    QMetaObject::invokeMethod(this, &CommandSearch::refreshKept, Qt::QueuedConnection);
    return;
  }
  hide();
  qDebug().noquote() << "Command search chose" << id;
  emit chosen(id);
}

void CommandSearch::popup(const QPoint& globalCenter) {
  open(globalCenter, false);
}

void CommandSearch::popupRecent(const QPoint& globalCenter) {
  open(globalCenter, true);
}

void CommandSearch::open(const QPoint& globalCenter, bool recent) {
  if (recent && m_recent && m_keepVisible && isVisible()) {
    // R again over the kept window (mitcad#3849): the keyboard in its
    // field, the text selected so that typing replaces it; where it is.
    refreshKept();
    raise();
    activateWindow();
    m_edit->setFocus();
    m_edit->selectAll();
    qDebug() << "Recent commands opened";
    return;
  }
  m_recent = recent;
  m_center = globalCenter;
  m_hiddenWithOwner = false;
  setAccessibleName(recent ? tr("Recent Commands") : tr("Command Search"));
  m_edit->setAccessibleName(accessibleName());
  // The handle and Keep visible are Recent Commands' (mitcad#3849).
  m_header->setVisible(recent);
  // The list is filled below, once.
  m_opening = true;
  m_edit->clear();
  m_opening = false;
  // The width the user dragged it to (mitcad#4112), read on each opening as
  // the pins are; within the screen it opens on.
  const QRect openArea = areaOf(QGuiApplication::screenAt(globalCenter));
  m_width = fitCommandSearchWidth(
      QSettings().value(QLatin1String(kCommandSearchWidthKey), kCommandSearchDefaultWidth).toInt(), openArea.left(),
      openArea);
  if (recent) {
    // Read again on each opening: the settings may have been imported.
    m_pins = RecentCommandPins::load([this](const QString& id) {
      const CommandDef* def = m_registry.find(id);
      return def != nullptr ? def->id : QString();
    });
  }
  fillGrids();
  fill(QString());
  if (recent) {
    // The sections' sizes (mitcad#3803), then where it was moved to in this
    // design window's session, else centred as the search opens; on the
    // connected screens either way (mitcad#3849).
    layoutPopup(&globalCenter);
    const QRect frame = m_moved ? QRect(m_place, size()) : defaultCommandSearchFrame(globalCenter, size());
    const QRect fitted = fitCommandSearchFrame(frame, availableAreas(), ownerCenter());
    setPopupSize(fitted.size());
    move(fitted.topLeft());
    if (m_moved) {
      m_place = fitted.topLeft();
    }
  } else {
    for (QWidget* widget : {static_cast<QWidget*>(m_pinnedLabel), static_cast<QWidget*>(m_pinned), m_recentHeader,
                            static_cast<QWidget*>(m_recentGrid)}) {
      widget->hide();
    }
    m_list->show();
    setPopupSize(QSize(m_width, 300));
    move(globalCenter - QPoint(width() / 2, height() / 3));
  }
  // Shown as Qt shows its own popups (menus, drop-down lists), then
  // activated where the system allows it, so that the system's input method
  // (a Japanese one) follows the field (mitcad#5556, focusPopupField). An
  // open popup is above its window and takes the keys while that window
  // stays active, but the input method stays with the focused window.
  // Where the system refuses the activation (Windows session 0,
  // mitcad#1477) it is not asked for: Qt then sees the application lose
  // the focus and closes every popup.
  show();
  if (recent && m_keepVisible) {
    // Kept visible, a window of its own: it takes the keyboard as a window
    // does.
    raise();
    activateWindow();
    m_edit->setFocus();
  } else {
    focusPopupField(this, m_edit, Qt::OtherFocusReason, recent ? "Recent commands" : "Command search");
  }
  if (recent) {
    qDebug().noquote() << QStringLiteral("Recent commands at %1, %2")
                              .arg(placeText(frameGeometry()),
                                   m_moved ? QStringLiteral("where it was moved") : QStringLiteral("centered"));
    qDebug() << "Recent commands opened";
  } else {
    qDebug() << "Command search opened";
  }
}

void CommandSearch::paintEvent(QPaintEvent* event) {
  if (!mac::paintCommandSearch(this)) {
    QFrame::paintEvent(event);
  }
}

// The window it opened over takes the keys again: its shortcuts work only
// while it is active, and the system may activate another window when the
// popup goes. Logged for the UI tests: a key sent right after Esc would race
// the popup still closing.
void CommandSearch::hideEvent(QHideEvent* event) {
  QFrame::hideEvent(event);
  // Keep visible switched (mitcad#3849): the window comes back at once.
  if (m_switching) {
    return;
  }
  m_dragging = false;
  m_resizing = false;
  // Gone with its design window: nothing to give the keyboard back to.
  if (m_hiddenWithOwner) {
    qDebug() << "Command search closed";
    return;
  }
  if (QWidget* owner = parentWidget()) {
    owner->window()->activateWindow();
  }
  qDebug() << "Command search closed";
}

void CommandSearch::fill(const QString& rawText) {
  if (m_opening) {
    return;
  }
  ScopedTiming timing("command search list");
  const QString text = search::normalizedText(rawText);
  // Recent Commands' list, the newest first (mitcad#3492); in a sketch the
  // sketch's (mitcad#4127).
  const QStringList used = m_recent ? recentUsed() : QStringList();
  std::vector<const CommandDef*> defs;
  std::vector<search::Candidate> candidates;
  for (const auto& def : m_registry.commands()) {
    QAction* action = m_registry.action(def->id);
    // Not there at all for this run (mitcad#2988, commandUnavailable).
    if (action == nullptr || commandUnavailable(action)) {
      continue;
    }
    search::Candidate candidate;
    candidate.id = def->id;
    candidate.shown = def->name;
    candidate.english = englishText(def->name);
    candidate.keywords = def->keywords;
    if (search::score(candidate, text) < 0) {
      continue;
    }
    candidate.enabled = action->isEnabled();
    // In a sketch its own Edit Parameters ahead of the Manage tab's
    // (mitcad#2951).
    candidate.ofOpenMode = m_registry.shortcutContext() == SketchShortcutContext &&
                           def->mode == CommandDef::Mode::Sketch;
    candidate.startsSketchTool = !def->startsSketchTool.isEmpty(); // mitcad#7918
    // Asked only for the matches of a text typed (an empty search ranks
    // every command alike, so no hint) and for Recent Commands' own (its
    // top row may wait for the mode): it may look at the model.
    if (!candidate.enabled && (!text.isEmpty() || used.contains(def->id)) && m_modeHint) {
      candidate.modeHint = m_modeHint(*def);
    }
    defs.push_back(def.get());
    candidates.push_back(std::move(candidate));
  }
  // Among equal matches the commands run last first (mitcad#1690).
  const search::Listing listing = m_recent ? search::listRecent(candidates, text, used, search::recentCommands())
                                           : search::list(candidates, text, search::recentCommands());
  m_list->clear();
  if (!listing.hint.isEmpty()) {
    // A row of its own above the commands that wait for the mode
    // (mitcad#1681): nothing to run, so Enter starts no weaker match; no id.
    auto* hint = new QTreeWidgetItem(m_list, {listing.hint, QString(), QString()});
    hint->setFlags(Qt::NoItemFlags);
    hint->setToolTip(0, listing.hint);
    QFont font = m_list->font();
    font.setItalic(true);
    hint->setFont(0, font);
    // Readable, not greyed as the commands that cannot run are.
    hint->setForeground(0, m_list->palette().brush(QPalette::Active, QPalette::Text));
    hint->setFirstColumnSpanned(true);
    qDebug().noquote() << QStringLiteral("Command search hint: %1").arg(listing.hint);
  }
  // Quieter than the command's name, as the shortcut is on macOS.
  const QBrush quiet = m_list->palette().brush(QPalette::Active, QPalette::PlaceholderText);
  // The rows made whole and added together (mitcad#6577): a row added alone,
  // and each of its changes in the list, has the view look at it, several
  // thousand times for every command, on every letter typed.
  QList<QTreeWidgetItem*> rows;
  rows.reserve(static_cast<qsizetype>(listing.rows.size()));
  for (const int index : listing.rows) {
    const CommandDef* def = defs[static_cast<size_t>(index)];
    QAction* action = m_registry.action(def->id);
    const QString place = placeOf(def->id);
    auto* item = new QTreeWidgetItem(
        QStringList{def->name, place, action->shortcut().toString(QKeySequence::NativeText)});
    item->setIcon(0, action->icon());
    item->setData(0, Qt::UserRole, def->id);
    item->setToolTip(0, action->toolTip());
    item->setToolTip(1, place);
    item->setForeground(1, quiet);
    if (!action->isEnabled()) {
      item->setFlags(item->flags() & ~Qt::ItemIsEnabled);
    }
    rows.append(item);
  }
  m_list->addTopLevelItems(rows);
  if (listing.current >= 0) {
    const int row = listing.current + (listing.hint.isEmpty() ? 0 : 1);
    m_list->setCurrentItem(m_list->topLevelItem(row));
  }
  // The listed names whole, the places elided in what is left (mitcad#4112).
  fitColumns();
  // Recent Commands: the note in the list's place while nothing is
  // recorded; its size stays (mitcad#4104), kept on the screen.
  if (m_recent) {
    layoutPopup(nullptr);
  } else {
    m_note->hide();
  }
}

void CommandSearch::choose() {
  QTreeWidgetItem* item = m_list->currentItem();
  if (item == nullptr || !(item->flags() & Qt::ItemIsEnabled)) {
    return;
  }
  const QString id = item->data(0, Qt::UserRole).toString();
  if (m_recent && m_keepVisible) {
    // Kept visible (mitcad#3849): the row may be older than the design's
    // state; a command that cannot run now is shown so and not started.
    const QAction* action = m_registry.action(id);
    if (action == nullptr || !action->isEnabled()) {
      refreshKept();
      return;
    }
    chosenText() = ChosenText{id, m_edit->text()};
    qDebug().noquote() << "Command search chose" << id;
    qDebug() << "Recent commands stay visible";
    // The design takes the keyboard back before the command starts, so that
    // its panel and its keys work as from any other start.
    returnToDesign();
    emit chosen(id);
    // After the command has started (chosen is queued): its start is at the
    // top of the recent list, the text and the selected command kept.
    QMetaObject::invokeMethod(this, &CommandSearch::refreshKept, Qt::QueuedConnection);
    return;
  }
  chosenText() = ChosenText{id, m_edit->text()};
  hide();
  qDebug().noquote() << "Command search chose" << id;
  emit chosen(id);
}

int CommandSearch::widestListed(int column) {
  if (m_textFont != m_list->font()) {
    m_textFont = m_list->font();
    m_textWidths.clear();
  }
  const QFontMetricsF metrics(m_textFont);
  // A cell is its text, its icon and the style's margins: the widest text
  // among the rows with an icon, and among those without one.
  int widest[2] = {-1, -1};
  qreal widths[2] = {-1.0, -1.0};
  for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
    const QTreeWidgetItem* item = m_list->topLevelItem(row);
    if (item->data(0, Qt::UserRole).toString().isEmpty()) {
      continue; // the mode hint's row spans the columns and counts for none
    }
    const QString text = item->text(column);
    auto width = m_textWidths.constFind(text);
    if (width == m_textWidths.cend()) {
      width = m_textWidths.insert(text, metrics.horizontalAdvance(text));
    }
    const size_t kind = item->icon(column).isNull() ? 0 : 1;
    if (width.value() > widths[kind]) {
      widths[kind] = width.value();
      widest[kind] = row;
    }
  }
  int cell = -1;
  for (const int row : widest) {
    if (row >= 0) {
      cell = std::max(cell, m_list->sizeHintForIndex(m_list->model()->index(row, column)).width());
    }
  }
  return cell;
}

void CommandSearch::fitColumns() {
  // The widest name and shortcut of all the listed rows (the hint's row,
  // spanning the columns, counts for none).
  const CommandSearchColumns columns =
      commandSearchColumns(m_list->viewport()->width(), widestListed(0), widestListed(2));
  QHeaderView* header = m_list->header();
  if (header->sectionSize(2) != columns.shortcut) {
    header->resizeSection(2, columns.shortcut);
  }
  if (header->sectionSize(0) != columns.name) {
    header->resizeSection(0, columns.name);
  }
}

bool CommandSearch::namesWhole() const {
  return m_list->header()->sectionSize(0) >= widestCell(m_list, 0);
}

bool CommandSearch::placesWhole() const {
  const QHeaderView* header = m_list->header();
  const int room = m_list->viewport()->width() - header->sectionSize(0) - header->sectionSize(2);
  return room >= widestCell(m_list, 1);
}

void CommandSearch::resizeEvent(QResizeEvent* event) {
  QFrame::resizeEvent(event);
  if (m_edge != nullptr) {
    m_edge->setGeometry(width() - kEdgeGrip, 0, kEdgeGrip, height());
    m_edge->raise();
  }
}

void CommandSearch::applyWidth(int wanted) {
  const int fitted = fitCommandSearchWidth(wanted, geometry().left(), areaOf(screen()));
  if (fitted == m_width && fitted == width()) {
    return;
  }
  m_width = fitted;
  // The grids, the note and the list laid out for the width, its top left
  // kept, on the screen.
  layoutPopup(nullptr);
  if (m_moved) {
    m_place = pos();
  }
}

bool CommandSearch::edgeEvent(QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseButtonPress: {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    if (mouse->button() != Qt::LeftButton) {
      return false;
    }
    m_resizing = true;
    m_resizeStart = width();
    m_resizeGrab = mouse->globalPosition().toPoint().x() - width();
    return true;
  }
  case QEvent::MouseMove:
    if (!m_resizing) {
      return false;
    }
    applyWidth(static_cast<QMouseEvent*>(event)->globalPosition().toPoint().x() - m_resizeGrab);
    return true;
  case QEvent::MouseButtonRelease:
    if (!m_resizing || static_cast<QMouseEvent*>(event)->button() != Qt::LeftButton) {
      return false;
    }
    m_resizing = false;
    if (width() != m_resizeStart) {
      saveCommandSearchWidth(width());
    }
    m_edit->setFocus();
    return true;
  case QEvent::MouseButtonDblClick:
    // The default width back, kept as a dragged one is.
    m_resizing = false;
    applyWidth(kCommandSearchDefaultWidth);
    saveCommandSearchWidth(width());
    m_edit->setFocus();
    return true;
  default:
    return false;
  }
}

void CommandSearch::dragRightEdgeBy(const QString& offset) {
  bool read = false;
  const int dx = offset.trimmed().toInt(&read);
  if (!read || !m_edge->isVisible()) {
    qWarning().noquote() << QStringLiteral("Command search: no drag of its edge by '%1'").arg(offset);
    return;
  }
  const QPoint local = m_edge->rect().center();
  const QPoint global = m_edge->mapToGlobal(local);
  const QPointF movedLocal = QPointF(local + QPoint(dx, 0));
  const QPointF movedGlobal = QPointF(global + QPoint(dx, 0));
  QMouseEvent press(QEvent::MouseButtonPress, QPointF(local), QPointF(local), QPointF(global), Qt::LeftButton,
                    Qt::LeftButton, Qt::NoModifier);
  QCoreApplication::sendEvent(m_edge, &press);
  QMouseEvent move(QEvent::MouseMove, movedLocal, movedLocal, movedGlobal, Qt::NoButton, Qt::LeftButton,
                   Qt::NoModifier);
  QCoreApplication::sendEvent(m_edge, &move);
  QMouseEvent release(QEvent::MouseButtonRelease, movedLocal, movedLocal, movedGlobal, Qt::LeftButton,
                      Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(m_edge, &release);
}

bool CommandSearch::eventFilter(QObject* watched, QEvent* event) {
  // The list's width changed (mitcad#4112): its columns fitted again.
  if (event->type() == QEvent::Resize && m_list != nullptr && watched == m_list->viewport()) {
    fitColumns();
  }
  // The right edge drags the width (mitcad#4112).
  if (m_edge != nullptr && watched == m_edge) {
    return edgeEvent(event) || QFrame::eventFilter(watched, event);
  }
  // Kept visible, the field's own keys are not its design window's
  // shortcuts (see event(), mitcad#3849).
  if (watched == m_edit && event->type() == QEvent::ShortcutOverride && m_recent && m_keepVisible) {
    switch (static_cast<QKeyEvent*>(event)->key()) {
    case Qt::Key_Up:
    case Qt::Key_Down:
    case Qt::Key_PageUp:
    case Qt::Key_PageDown:
    case Qt::Key_Return:
    case Qt::Key_Enter:
    case Qt::Key_Escape:
      event->accept();
      return true;
    default:
      break;
    }
  }
  if (watched == m_edit && event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<QKeyEvent*>(event);
    switch (key->key()) {
    case Qt::Key_Up:
    case Qt::Key_Down:
    case Qt::Key_PageUp:
    case Qt::Key_PageDown: {
      // Move in the list and skip what cannot run.
      const int step = key->key() == Qt::Key_Up || key->key() == Qt::Key_PageUp ? -1 : 1;
      int row = m_list->indexOfTopLevelItem(m_list->currentItem());
      for (int next = row + step; next >= 0 && next < m_list->topLevelItemCount(); next += step) {
        if (m_list->topLevelItem(next)->flags() & Qt::ItemIsEnabled) {
          row = next;
          break;
        }
      }
      if (row >= 0) {
        m_list->setCurrentItem(m_list->topLevelItem(row));
      }
      return true;
    }
    case Qt::Key_Return:
    case Qt::Key_Enter:
      choose();
      return true;
    case Qt::Key_Escape:
      if (m_recent && m_keepVisible) {
        returnToDesign(); // kept visible (mitcad#3849)
      } else {
        hide();
      }
      return true;
    default:
      break;
    }
  }
  // The title moves the window as the handle does (mitcad#4104); it takes no
  // keys, so only the mouse's events reach it.
  if (watched == m_handle || watched == m_title) {
    return handleEvent(event) || QFrame::eventFilter(watched, event);
  }
  // Its design window hidden or shown again (mitcad#3849): the kept window
  // goes with it and comes back with it.
  if (watched == parentWidget() && m_keepVisible) {
    if (event->type() == QEvent::Hide && isVisible()) {
      m_hiddenWithOwner = true;
      hide();
      qDebug() << "Recent commands hidden with its design";
    } else if (event->type() == QEvent::Show && m_hiddenWithOwner) {
      m_hiddenWithOwner = false;
      show();
    }
  }
  return QFrame::eventFilter(watched, event);
}

} // namespace mitcad
