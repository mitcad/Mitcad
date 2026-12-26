// SPDX-License-Identifier: MIT
// View › Panels › Timeline and Timeline in Separate Window (mitcad#3663,
// GitHub mitcad/Mitcad#1238; app/COMMANDS.md "The Timeline hidden, revealed
// and in a window of its own"; docs/ui-conventions.md, the bottom bar):
//   - View › Panels › Timeline (view.timeline, Alt+Shift+T, in Keyboard
//     Shortcuts) shows or hides the Timeline's panel in both layouts, in
//     every window by one application setting (view/timelineHidden), kept
//     between starts, as View › Toolbar Panel does for the toolbar panel.
//     Hidden, the view takes its room (Docked: the view grows; Floating: the
//     cards near the bottom move down). Starts shown.
//   - Hidden while it is the strip at the bottom (not the History list, not
//     in a window of its own), a rest of the pointer on a band a few pixels
//     high at the view's bottom edge shows the strip over the view, which
//     keeps its place (ToolbarPanelReveal, as the toolbar panel at the top
//     edge), until the pointer has left it and nothing opened from it is
//     open (its menus, its search field, a drag of a feature or the
//     marker); a command started from it keeps it while its command panel
//     is open.
//   - Timeline in Separate Window (view.timeline_window): the Timeline in a
//     window of its own that the system moves, resizes and tiles on either
//     display, and back. Docked: the Timeline's dock floated, a system
//     window (FloatingPanelWindow, as the Browser and Command panels), kept
//     with the docks' arrangement; dragging its title strip out does it as
//     well. Floating: a TimelineWindow holding the timeline's place, its
//     place kept under floating/timelineWindow/ and restored in the first
//     window of the next start, on a connected display
//     (timelineWindowGeometry); dragging the strip by its edge (the card's
//     margins, not the timeline) out of its place does it as well, unless
//     Preferences › Browser and Timeline › Drag the Timeline out by its
//     edge is off (timelineDragOut, mitcad#6989): then the strip stays.
//     Never hidden at the edge: it stays until it is hidden or closed.
//   - Restore Default Layout: shown, at the bottom of the window.
// Logged:
//   Timeline hidden (Alt+Shift+T)            the command, with its key
//   Timeline shown
//   Timeline hidden (kept setting)           a window set up with it hidden
//   Timeline reveal band at x,y: wxh         the band's middle (ToolbarPanelReveal)
//   Timeline revealed at bottom edge: panel x,y wxh
//   Timeline hidden again (the pointer left it)
//   Timeline edge at x,y                     the strip's lower edge, for the UI tests
//   Timeline dragged out of the window
//   Timeline drag-out off: the strip stays   a drag-out the setting refused
//   Timeline in its own window: x,y wxh on <screen>
//   Timeline back in the design window
//   Timeline window placed: x,y wxh on <screen>   kept after a move or resize
//   Timeline restored to the default layout
#include "../MainWindow.hpp"

#include <algorithm>
#include <functional>
#include <memory>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QDockWidget>
#include <QEvent>
#include <QFrame>
#include <QGuiApplication>
#include <QKeySequence>
#include <QMouseEvent>
#include <QPointer>
#include <QScreen>
#include <QSettings>
#include <QStackedWidget>
#include <QTimer>
#include <QVBoxLayout>
#include <QWindow>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/FloatingPanelWindow.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/ToolbarPanelReveal.hpp"
#include "../framework/WindowPlace.hpp"
#include "../render/RenderWorkspace.hpp"
#include "../sketch/SketchController.hpp"
#include "BrowserController.hpp"
#include "BrowserPreferences.hpp"
#include "TimelineWidget.hpp"
#include "TimelineWindow.hpp"
#include "TimelineWindowPlace.hpp"

namespace mitcad {
namespace {

const QString kCommandId = QStringLiteral("view.timeline");
const QString kWindowCommandId = QStringLiteral("view.timeline_window");
// The setting every window follows, and whether the way back was told.
const QString kHiddenKey = QStringLiteral("view/timelineHidden");
const QString kToldKey = QStringLiteral("view/timelineHiddenTold");
// The Floating layout's Timeline window: whether it is in one, and its
// place (the window's own area, its frame and its screen's name).
const QString kWindowGroup = QStringLiteral("floating/timelineWindow");
const QString kDetachedKey = QStringLiteral("floating/timelineWindow/detached");
const QString kGeometryKey = QStringLiteral("floating/timelineWindow/geometry");
const QString kFrameKey = QStringLiteral("floating/timelineWindow/frame");
const QString kScreenKey = QStringLiteral("floating/timelineWindow/screen");
const QString kDockName = QStringLiteral("timelineDock");
// How far the strip is dragged by its edge before it becomes a window.
constexpr int kDragOut = 24;

bool hiddenSetting() { return QSettings().value(kHiddenKey, false).toBool(); }

QString placeText(const QWidget* window) {
  const QRect area = window->geometry();
  const QScreen* screen = window->screen();
  return QStringLiteral("%1,%2 %3x%4 on %5")
      .arg(area.x())
      .arg(area.y())
      .arg(area.width())
      .arg(area.height())
      .arg(screen != nullptr ? screen->name() : QStringLiteral("no screen"));
}

// An event filter that calls a function for the events of the objects it is
// installed on; the function returns true to take the event.
class EventHook : public QObject {
public:
  EventHook(QObject* parent, std::function<bool(QObject*, QEvent*)> hook) : QObject(parent), m_hook(std::move(hook)) {}

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    return m_hook(watched, event) || QObject::eventFilter(watched, event);
  }

private:
  std::function<bool(QObject*, QEvent*)> m_hook;
};

} // namespace

void MainWindow::registerTimelinePanelCommands() {
  CommandDef panel;
  panel.id = kCommandId;
  panel.name = tr("Timeline");
  panel.icon = QStringLiteral("timeline");
  panel.tooltip = tr("Shows or hides the Timeline; hidden, the view's bottom edge shows the strip");
  panel.kind = CommandDef::Kind::Action;
  panel.mode = CommandDef::Mode::Any;
  panel.duringCommands = true;
  // Option+Shift+T on macOS.
  panel.shortcut = QKeySequence(Qt::ALT | Qt::SHIFT | Qt::Key_T);
  panel.keywords = {QStringLiteral("timeline"), QStringLiteral("history"), QStringLiteral("panel"),
                    QStringLiteral("hide"),     QStringLiteral("show"),    QStringLiteral("room"),
                    QStringLiteral("space"),    QStringLiteral("strip"),   QStringLiteral("features")};
  // The AppKit frontend shows its own history.
  panel.enabled = [this] { return !m_nativeUi; };
  panel.run = [this] {
    // Docked, its window minimized by the system (mitcad#4555): its entry
    // off, the window back on the screen, the setting unchanged.
    if (!m_timelineHidden && m_floating == nullptr &&
        FloatingPanelWindow::showAgain(findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly))) {
      applyTimelineHidden();
      return;
    }
    setTimelineHiddenEverywhere(!m_timelineHidden);
  };
  m_registry->add(panel);

  CommandDef window;
  window.id = kWindowCommandId;
  window.name = tr("Timeline in Separate Window");
  window.icon = QStringLiteral("timeline-window");
  window.tooltip = tr("Shows the Timeline in a window of its own; cleared, back in the design window");
  window.kind = CommandDef::Kind::Action;
  window.mode = CommandDef::Mode::Any;
  window.duringCommands = true;
  window.keywords = {QStringLiteral("timeline"), QStringLiteral("window"),  QStringLiteral("detach"),
                     QStringLiteral("pop out"),  QStringLiteral("float"),   QStringLiteral("monitor"),
                     QStringLiteral("display"),  QStringLiteral("screen"),  QStringLiteral("tile")};
  window.enabled = [this] { return !m_nativeUi; };
  window.run = [this] { setTimelineDetached(!timelineDetached()); };
  m_registry->add(window);
}

QWidget* MainWindow::timelinePanelWidget() const {
  if (m_nativeUi) {
    return nullptr;
  }
  if (m_floating != nullptr) {
    return m_timelineCard.data();
  }
  return m_timelineRevealHolder.data();
}

bool MainWindow::timelineDetached() const {
  if (m_floating != nullptr) {
    return m_timelineDetached;
  }
  const auto* dock = findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly);
  return dock != nullptr && dock->isFloating();
}

void MainWindow::setUpTimelinePanel() {
  if (m_nativeUi || m_timelinePlace == nullptr) {
    return;
  }
  QAction* action = m_registry->action(kCommandId);
  QAction* windowAction = m_registry->action(kWindowCommandId);
  if (action != nullptr) {
    action->setCheckable(true);
    addPanelEntry(action, 2); // View › Panels › Timeline (mitcad#1975), under the Browser
  }
  if (windowAction != nullptr) {
    windowAction->setCheckable(true);
    addPanelEntry(windowAction, 3);
  }
  m_timelineHidden = hiddenSetting();
  if (m_floating != nullptr && m_timelineCard != nullptr) {
    // Dragged by its edge (the card's margins, not the timeline, whose
    // drags move features and the marker) out of its place: a window.
    GlassCard* card = m_timelineCard;
    // Not while Preferences keeps the strip in its place (mitcad#6989): the
    // tooltip goes too, in every window at once.
    const auto showTip = [card] {
      card->setToolTip(timelineDragOut()
                           ? tr("Drag the strip by its edge to put the Timeline in a window of its own")
                           : QString());
    };
    showTip();
    connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::timelineDragOutChanged, card,
            showTip);
    if (uiPlacesLogged()) {
      // The middle of the card's lower margin, where a UI test takes hold
      // of the strip's edge.
      auto* places = new EventHook(card, [card](QObject* watched, QEvent* event) {
        if (watched == card && card->isVisible() &&
            (event->type() == QEvent::Show || event->type() == QEvent::Move || event->type() == QEvent::Resize)) {
          const QPoint at = GlassCard::mapToHost(
              card, QPoint(card->width() / 2, card->height() - GlassCard::barMargins().bottom() / 2));
          qInfo().noquote() << QStringLiteral("Timeline edge at %1,%2").arg(at.x()).arg(at.y());
        }
        return false;
      });
      card->installEventFilter(places);
    }
    auto start = std::make_shared<QPoint>();
    auto* drag = new EventHook(card, [this, start](QObject* watched, QEvent* event) {
      const auto* widget = qobject_cast<QWidget*>(watched);
      if (widget == nullptr || (m_timelinePlace != nullptr && (widget == m_timelinePlace ||
                                                              m_timelinePlace->isAncestorOf(widget)))) {
        return false;
      }
      switch (event->type()) {
      case QEvent::MouseButtonPress: {
        const auto* press = static_cast<QMouseEvent*>(event);
        *start = press->button() == Qt::LeftButton ? press->globalPosition().toPoint() : QPoint();
        break;
      }
      case QEvent::MouseMove: {
        const auto* move = static_cast<QMouseEvent*>(event);
        const QPoint at = move->globalPosition().toPoint();
        if (!start->isNull() && move->buttons().testFlag(Qt::LeftButton) &&
            (at - *start).manhattanLength() >= kDragOut && !m_timelineDetached &&
            timelinePresentation() == TimelinePresentation::Strip) {
          *start = QPoint(); // once for each press
          if (!timelineDragOut()) {
            qInfo().noquote() << QStringLiteral("Timeline drag-out off: the strip stays");
            break;
          }
          qInfo().noquote() << QStringLiteral("Timeline dragged out of the window");
          setTimelineDetached(true, at);
          return true;
        }
        break;
      }
      case QEvent::MouseButtonRelease:
        *start = QPoint();
        break;
      default:
        break;
      }
      return false;
    });
    card->installEventFilter(drag);
    for (QWidget* child : card->findChildren<QWidget*>()) {
      if (child != m_timelinePlace && !m_timelinePlace->isAncestorOf(child)) {
        child->installEventFilter(drag);
      }
    }
  } else if (auto* dock = findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly)) {
    // The dock's own close button and the window's menu of its panels are
    // the same choice as View › Panels › Timeline. Not while the window
    // closes or goes (its docks hide with it).
    auto* closeWatch = new EventHook(dock, [this, dock](QObject* watched, QEvent* event) {
      if (watched == dock && event->type() == QEvent::Close && isVisible()) {
        setTimelineHiddenEverywhere(true);
      }
      return false;
    });
    dock->installEventFilter(closeWatch);
    connect(dock->toggleViewAction(), &QAction::triggered, this, [this](bool on) {
      if (isVisible() && on == m_timelineHidden) {
        setTimelineHiddenEverywhere(!on);
      }
    });
    // Its window minimized and restored by the system (mitcad#4555): View ›
    // Panels › Timeline off and on with it, as the Browser's and Command's
    // entries go, the setting unchanged.
    connect(dock->toggleViewAction(), &QAction::toggled, this, [this] { updateTimelineEntry(); });
    // Floated or docked by its Float button, a drag of its title strip or a
    // restored arrangement: Timeline in Separate Window's check mark.
    connect(dock, &QDockWidget::topLevelChanged, this, [this] {
      if (QAction* entry = m_registry->action(kWindowCommandId)) {
        entry->setChecked(timelineDetached());
      }
      if (m_timelineReveal != nullptr) {
        m_timelineReveal->updateBand();
      }
    });
    // Over the view's bottom while revealed: the timeline's place taken
    // out of the dock (which stays hidden), on the window's color.
    auto* holder = new QFrame(this);
    holder->setObjectName(QStringLiteral("timelineRevealHolder"));
    holder->setAutoFillBackground(true);
    auto* column = new QVBoxLayout(holder);
    column->setContentsMargins(0, 0, 0, 0);
    holder->hide();
    m_timelineRevealHolder = holder;
  }
  // The band at the view's bottom edge (Floating: in the layout over the
  // view; Docked: the window's, over the view's bottom).
  QWidget* bandParent = m_floating != nullptr ? static_cast<QWidget*>(m_floating) : static_cast<QWidget*>(this);
  ToolbarPanelReveal::Hooks hooks;
  hooks.subject = QStringLiteral("Timeline");
  hooks.bandName = QStringLiteral("timelineRevealBand");
  hooks.panel = [this] { return timelinePanelWidget(); };
  hooks.band = [this] { return timelineBand(); };
  hooks.canReveal = [this] { return timelineRevealable(); };
  hooks.reveal = [this] { revealTimeline(); };
  hooks.conceal = [this](const QString& how) { concealTimeline(how); };
  hooks.place = [this] { placeTimelineRevealHolder(); };
  m_timelineReveal = new ToolbarPanelReveal(bandParent, std::move(hooks));
  m_timelineReveal->watch(m_viewer);
  if (QWidget* central = centralWidget()) {
    m_timelineReveal->watch(central);
  }
  // This window shown or hidden (a design behind another's tab, the window
  // minimized): the Timeline's own window with it.
  auto* follow = new EventHook(this, [this](QObject* watched, QEvent* event) {
    if (watched == this && (event->type() == QEvent::Show || event->type() == QEvent::Hide)) {
      TestSync::singleShot(0, this, [this] { applyTimelineHidden(); });
    }
    return false;
  });
  installEventFilter(follow);
  // The first window of a start takes the Floating Timeline's window back
  // where it was; a window opened beside it starts with the strip, as the
  // Docked layout's new window docks its floating panels.
  if (m_floating != nullptr && QSettings().value(kDetachedKey, false).toBool()) {
    bool another = false;
    for (QWidget* widget : QApplication::allWidgets()) {
      auto* other = qobject_cast<MainWindow*>(widget);
      another = another || (other != nullptr && other != this);
    }
    if (!another) {
      setTimelineDetached(true);
    }
  }
  if (m_timelineHidden) {
    qInfo().noquote() << QStringLiteral("Timeline hidden (kept setting)");
  }
  m_timelinePanelReady = true;
  applyTimelineHidden();
}

void MainWindow::setTimelineHiddenEverywhere(bool hidden) {
  QSettings settings;
  settings.setValue(kHiddenKey, hidden);
  const QAction* action = m_registry->action(kCommandId);
  const QKeySequence key = action != nullptr ? action->shortcut() : QKeySequence();
  if (hidden) {
    qInfo().noquote() << QStringLiteral("Timeline hidden (%1)")
                             .arg(key.isEmpty() ? QStringLiteral("no key") : key.toString(QKeySequence::PortableText));
  } else {
    qInfo().noquote() << QStringLiteral("Timeline shown");
  }
  // This window first, then every other one.
  applyTimelineHidden();
  const QList<QWidget*> widgets = QApplication::allWidgets();
  for (QWidget* widget : widgets) {
    auto* other = qobject_cast<MainWindow*>(widget);
    if (other != nullptr && other != this) {
      other->applyTimelineHidden();
    }
  }
  // The way back, said once: the edge only where it shows the strip.
  if (hidden && !settings.value(kToldKey, false).toBool()) {
    settings.setValue(kToldKey, true);
    const bool edge = timelineRevealable();
    QString text;
    if (key.isEmpty()) {
      text = edge ? tr("Timeline hidden. Choose View › Panels › Timeline or move the pointer to the bottom edge to "
                       "show it.")
                  : tr("Timeline hidden. Choose View › Panels › Timeline to show it.");
    } else {
      text = edge ? tr("Timeline hidden. Press %1 or move the pointer to the bottom edge to show it.")
                        .arg(key.toString(QKeySequence::NativeText))
                  : tr("Timeline hidden. Press %1 or choose View › Panels › Timeline to show it.")
                        .arg(key.toString(QKeySequence::NativeText));
    }
    showStatus(text, NoticeLevel::Information);
  }
}

bool MainWindow::timelineRevealable() const {
  if (m_nativeUi || !m_timelineHidden || startPageShown() || !isVisible() ||
      timelinePresentation() != TimelinePresentation::Strip) {
    return false;
  }
  if (m_floating != nullptr) {
    return m_timelineCard != nullptr && !m_timelineCard->isSuppressed() && !m_timelineDetached;
  }
  auto* dock = findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly);
  const bool render = m_renderWorkspace != nullptr && m_renderWorkspace->isOpen();
  return dock != nullptr && !dock->isFloating() && dockWidgetArea(dock) == Qt::BottomDockWidgetArea &&
         !m_drawingDocksHidden && !render && m_timelineRevealHolder != nullptr;
}

bool MainWindow::timelineRevealed() const { return m_timelineReveal != nullptr && m_timelineReveal->revealed(); }

void MainWindow::updateTimelineEntry() {
  QAction* action = m_registry != nullptr ? m_registry->action(kCommandId) : nullptr;
  if (action == nullptr) {
    return;
  }
  // Docked and floated: the window the system minimized is not in sight,
  // and the entry says so (as the Browser's and Command's do).
  const auto* dock = m_floating == nullptr ? findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly) : nullptr;
  action->setChecked(!m_timelineHidden && !FloatingPanelWindow::hiddenBySystem(dock));
}

void MainWindow::applyTimelineHidden() {
  if (!m_timelinePanelReady) {
    return;
  }
  m_timelineHidden = hiddenSetting();
  updateTimelineEntry();
  if (QAction* action = m_registry->action(kWindowCommandId)) {
    action->setChecked(timelineDetached());
  }
  const bool revealed = m_timelineReveal != nullptr && m_timelineReveal->revealed();
  if (revealed && !timelineRevealable()) {
    m_timelineReveal->concealNow(m_timelineHidden ? QStringLiteral("no edge now") : QStringLiteral("shown for good"));
  }
  const bool stillRevealed = m_timelineReveal != nullptr && m_timelineReveal->revealed();
  if (m_floating != nullptr) {
    if (m_timelineCard != nullptr && !stillRevealed) {
      m_timelineCard->setVisible(!m_timelineHidden && !m_timelineDetached);
    }
    if (m_timelineWindow != nullptr) {
      const bool shown = m_timelineDetached && !m_timelineHidden && isVisible();
      if (m_timelineWindow->isVisible() != shown) {
        m_timelineWindow->setVisible(shown);
        if (shown) {
          m_timelineWindow->raise();
          qInfo().noquote() << QStringLiteral("Timeline window shown: %1").arg(placeText(m_timelineWindow));
        }
      }
    }
    m_floating->requestLayout();
  } else if (auto* dock = findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly); dock != nullptr &&
                                                                                           !stillRevealed) {
    if (m_timelineHidden) {
      // Hidden for good: a page that hid it, its design's tab or the active
      // design's floating panels do not show it again (mitcad#4494).
      keepDockHidden(kDockName);
      if (!dock->isHidden()) {
        if (!dock->isFloating()) {
          m_timelineDockHeight = dock->height();
        }
        dock->hide();
      }
    } else if (dock->isHidden()) {
      // Shown, unless a page (the Start page, Render, a drawing) keeps it
      // hidden until it closes.
      showDocksAgain({kDockName});
    }
  }
  if (m_timelineReveal != nullptr) {
    m_timelineReveal->updateBand();
  }
}

QRect MainWindow::timelineBand() const {
  if (!timelineRevealable()) {
    return {};
  }
  const int high = ToolbarPanelReveal::kBandHeight;
  if (m_floating != nullptr) {
    // Across the view, at its bottom edge, below the bottom margin.
    const QPoint view = m_viewer->mapTo(m_floating, QPoint(0, 0));
    return QRect(view.x(), view.y() + m_viewer->height() - high, m_viewer->width(), high);
  }
  const QWidget* central = centralWidget();
  if (central == nullptr || !central->isVisible()) {
    return {};
  }
  return QRect(central->mapTo(this, QPoint(0, central->height() - high)), QSize(central->width(), high));
}

void MainWindow::placeTimelineRevealHolder() {
  QWidget* holder = m_timelineRevealHolder;
  const QWidget* central = centralWidget();
  if (m_floating != nullptr || holder == nullptr || central == nullptr || holder->isHidden()) {
    return;
  }
  // Over the view's bottom, as wide as it, as high as the dock was.
  const int wanted = m_timelineDockHeight > 0 ? m_timelineDockHeight
                                              : (m_timelinePlace != nullptr ? m_timelinePlace->sizeHint().height() : 0);
  const int high = std::min(std::max(wanted, 24), std::max(24, central->height() / 2));
  const QPoint at = central->mapTo(this, QPoint(0, central->height() - high));
  const QRect area(at, QSize(central->width(), high));
  if (holder->geometry() != area) {
    holder->setGeometry(area);
  }
}

void MainWindow::revealTimeline() {
  QWidget* panel = nullptr;
  if (m_floating != nullptr && m_timelineCard != nullptr) {
    // At its place at the bottom, over the view and the cards near it,
    // which keep theirs.
    m_floating->setCardOverlay(m_timelineCard, true);
    m_timelineCard->setVisible(true);
    m_floating->layoutNow();
    panel = m_timelineCard;
  } else if (QWidget* holder = m_timelineRevealHolder; holder != nullptr && m_timelinePlace != nullptr) {
    // The timeline's place out of the hidden dock, over the view's bottom:
    // the view keeps its size.
    holder->layout()->addWidget(m_timelinePlace);
    m_timelinePlace->show();
    holder->show();
    placeTimelineRevealHolder();
    holder->raise();
    panel = holder;
  }
  if (panel == nullptr) {
    return;
  }
  if (m_timelineReveal != nullptr && m_timelineReveal->band() != nullptr) {
    m_timelineReveal->band()->raise();
  }
  const QPoint at = GlassCard::mapToHost(panel, QPoint(0, 0));
  qInfo().noquote() << QStringLiteral("Timeline revealed at bottom edge: panel %1,%2 %3x%4")
                           .arg(at.x())
                           .arg(at.y())
                           .arg(panel->width())
                           .arg(panel->height());
}

void MainWindow::concealTimeline(const QString& how) {
  if (m_floating != nullptr && m_timelineCard != nullptr) {
    m_timelineCard->setVisible(!m_timelineHidden && !m_timelineDetached);
    m_floating->setCardOverlay(m_timelineCard, false);
  } else if (QWidget* holder = m_timelineRevealHolder; holder != nullptr) {
    // Back into its dock, hidden or shown as the setting has it.
    holder->hide();
    if (auto* dock = findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly);
        dock != nullptr && m_timelinePlace != nullptr && m_timelinePlace->parentWidget() == holder) {
      dock->setWidget(m_timelinePlace);
      if (!m_timelineHidden && dock->isHidden()) {
        showDocksAgain({kDockName});
      }
    }
  }
  qInfo().noquote() << QStringLiteral("Timeline %1 (%2)")
                           .arg(m_timelineHidden ? QStringLiteral("hidden again") : QStringLiteral("back in place"), how);
}

void MainWindow::keepTimelineFor(CommandSession& session) {
  if (m_timelineReveal == nullptr || !m_timelineReveal->revealed()) {
    return;
  }
  // A feature edited from the revealed strip (a double-click, its menu):
  // the strip stays while the command's panel is open.
  m_timelineReveal->keepFor(&session, session.def().name);
  if (m_timelineReveal->kept()) {
    ToolbarPanelReveal* reveal = m_timelineReveal;
    connect(&session, &CommandSession::finished, reveal,
            [reveal, owner = QPointer<CommandSession>(&session)] { reveal->release(owner.data()); });
  }
}

void MainWindow::setTimelineDetached(bool detached, const QPoint& grab) {
  if (m_nativeUi || m_timelinePlace == nullptr) {
    return;
  }
  // Put in a window of its own by the user, the Timeline is wanted in sight
  // (not when a window takes the kept state at its start).
  if (detached && m_timelinePanelReady && hiddenSetting()) {
    setTimelineHiddenEverywhere(false);
  }
  if (m_timelineReveal != nullptr && m_timelineReveal->revealed()) {
    m_timelineReveal->concealNow(QStringLiteral("moved"));
  }
  if (m_floating == nullptr) {
    // Docked: the dock floated, a system window (FloatingPanelWindow), or
    // docked again.
    auto* dock = findChild<QDockWidget*>(kDockName, Qt::FindDirectChildrenOnly);
    if (dock != nullptr && dock->isFloating() != detached) {
      dock->setFloating(detached);
      if (detached && dock->isHidden() && !m_timelineHidden) {
        showDocksAgain({kDockName});
      }
      qInfo().noquote() << (detached ? QStringLiteral("Timeline in its own window: %1").arg(placeText(dock))
                                     : QStringLiteral("Timeline back in the design window"));
    }
    applyTimelineHidden();
    return;
  }
  if (m_timelineCard == nullptr || detached == m_timelineDetached) {
    applyTimelineHidden();
    return;
  }
  GlassCard* card = m_timelineCard;
  QSettings settings;
  if (detached) {
    if (m_timelineWindow == nullptr) {
      auto* window = new TimelineWindow(this, m_registry->action(kWindowCommandId));
      window->closed = [this] { setTimelineHiddenEverywhere(true); };
      window->placed = [this] { saveTimelineWindowPlace(); };
      m_timelineWindow = window;
    }
    TimelineWindow* window = m_timelineWindow;
    const QRect cardArea(card->mapToGlobal(QPoint(0, 0)), card->size());
    const bool cardShown = card->isVisible();
    if (QWidget* place = card->takeContent()) {
      window->setPlace(place);
    }
    card->hide();
    // Its size: the strip's, its place where it was kept, else where the
    // strip was (dragged out: under the pointer, by its strip's button).
    const int high = std::max(m_timelinePlace->sizeHint().height(), 40) + 8;
    QSize wanted(cardShown ? cardArea.width() : width() * 2 / 3, high);
    QRect area;
    if (!grab.isNull()) {
      wanted.setWidth(std::min(wanted.width(), std::max(480, width() / 2)));
      area = QRect(grab - QPoint(14, high / 2), wanted);
    } else {
      const QList<ScreenArea> screens = connectedScreenAreas();
      int preferred = 0;
      const QScreen* designScreen = screen();
      for (int i = 0; i < screens.size(); ++i) {
        if (designScreen != nullptr && screens.at(i).name == designScreen->name()) {
          preferred = i;
        }
      }
      area = timelineWindowGeometry(settings.value(kFrameKey).toRect(), settings.value(kGeometryKey).toRect(),
                                    settings.value(kScreenKey).toString(), screens, preferred);
      if (!area.isValid()) {
        const QRect design(mapToGlobal(QPoint(0, 0)), this->size());
        area = cardShown ? QRect(cardArea.topLeft() - QPoint(0, 40), wanted)
                         : QRect(design.left() + design.width() / 6, design.bottom() - high - 60, wanted.width(),
                                 wanted.height());
      }
    }
    window->setGeometry(area);
    m_timelineDetached = true;
    settings.setValue(kDetachedKey, true);
    applyTimelineHidden(); // shown while this window is
    if (window->isVisible()) {
      window->raise();
      window->activateWindow();
      qInfo().noquote() << QStringLiteral("Timeline in its own window: %1").arg(placeText(window));
      // Dragged out: the drag goes on as the system's move of the window
      // (where the system offers one), so that it is dropped where wanted.
      if (!grab.isNull()) {
        QTimer::singleShot(0, window, [window] {
          if (QGuiApplication::mouseButtons().testFlag(Qt::LeftButton) && window->windowHandle() != nullptr) {
            window->windowHandle()->startSystemMove();
          }
        });
      }
    }
  } else {
    if (m_timelineWindow != nullptr) {
      saveTimelineWindowPlace();
      QWidget* place = m_timelineWindow->takePlace();
      m_timelineWindow->hide();
      if (place != nullptr) {
        const bool list = card->property("timelineHistoryList").toBool();
        card->setContent(place, list ? QMargins(6, 0, 6, 8) : GlassCard::barMargins());
      }
    }
    m_timelineDetached = false;
    settings.setValue(kDetachedKey, false);
    sizeTimelinePlace(m_sketch->isActive() && sketchStepsReplaceTimeline()); // mitcad#5214
    applyTimelineHidden();
    qInfo().noquote() << QStringLiteral("Timeline back in the design window");
  }
}

void MainWindow::saveTimelineWindowPlace() const {
  const TimelineWindow* window = m_timelineWindow;
  if (window == nullptr || !window->isVisible() || window->isMaximized() || window->isFullScreen()) {
    return;
  }
  QSettings settings;
  settings.setValue(kGeometryKey, window->geometry());
  settings.setValue(kFrameKey, window->frameGeometry());
  const QScreen* screen = window->screen();
  settings.setValue(kScreenKey, screen != nullptr ? screen->name() : QString());
  qInfo().noquote() << QStringLiteral("Timeline window placed: %1").arg(placeText(window));
}

void MainWindow::forgetTimelinePanelSettings() {
  QSettings settings;
  // Shown, written rather than forgotten: Export Settings carries the
  // choice, and a file without it leaves another computer's hidden
  // Timeline hidden (SettingsTransfer's kKeptWhenAbsent).
  settings.setValue(kHiddenKey, false);
  settings.remove(kWindowGroup);
}

void MainWindow::restoreDefaultTimeline() {
  if (m_nativeUi || !m_timelinePanelReady) {
    return;
  }
  // Floating: back at the bottom (Docked: restoreDefaultDocks docked it).
  if (m_floating != nullptr && m_timelineDetached) {
    setTimelineDetached(false);
    // Its kept place forgotten again: the step back kept where it was.
    QSettings().remove(kWindowGroup);
  }
  applyTimelineHidden();
  qInfo().noquote() << QStringLiteral("Timeline restored to the default layout");
}

} // namespace mitcad
