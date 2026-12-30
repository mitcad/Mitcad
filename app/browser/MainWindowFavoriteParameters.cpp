// SPDX-License-Identifier: MIT
// The Published Parameters panel in the window (mitcad#2203, GitHub
// mitcad/Mitcad#547; app/COMMANDS.md "Favorite Parameters"; Favorite
// Parameters until mitcad#2691 published them on the design's form, the
// code keeps that name): MANAGE › Parameters › Published Parameters shows
// or hides it, and so do its own ×
// (the card's header, the dock's title); the choice is kept per user
// (favoriteParameters/shown). Floating: a card in the left column between
// the Configuration card and the browser's (its collapsed state kept),
// sharing the column's height as they do; its header has the chevron, the
// title, a button that opens the Parameters window and ×. Docked: a
// movable dock of its own above the browser's, its title row with the same
// button before the docks' float and close buttons, its content with the
// card's margins. The content is browser/FavoriteParametersCard, the
// design's form in its compact form, which follows the model.
#include "../MainWindow.hpp"

#include <algorithm>
#include <functional>
#include <memory>
#include <utility>

#include <QAction>
#include <QDockWidget>
#include <QEvent>
#include <QFrame>
#include <QMargins>
#include <QScrollArea>
#include <QSettings>
#include <QSignalBlocker>
#include <QStyle>
#include <QTimer>
#include <QToolButton>
#include <QtLogging>

#include "../framework/CommandRegistry.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/WindowStyle.hpp"
#include "BrowserController.hpp"
#include "FavoriteParametersCard.hpp"

namespace mitcad {
namespace {

const QString kCommandId = QStringLiteral("manage.favorite_parameters");
const QString kPanelName = QStringLiteral("favoriteParametersDock");
// The user's choice: shown or hidden at the next start (hidden until
// chosen), and the Floating card's collapsed state.
const QString kShownKey = QStringLiteral("favoriteParameters/shown");
const QString kCollapsedKey = QStringLiteral("favoriteParameters/collapsed");

// The card's rows in a scroll area of their own: the panel scrolls when
// it is lower than its rows. `transparent`: on a card's material.
// The room the card's rows need beside a vertical scroll bar: the compact
// form's whole row (label, control, reset button, help mark), so that the
// panel never clips the buttons' columns (mitcad#2691; the scroll area has
// no horizontal scroll bar).
int favoritesWidth(const FavoriteParametersCard* content) {
  return content->minimumSizeHint().width() + content->style()->pixelMetric(QStyle::PM_ScrollBarExtent);
}

QScrollArea* favoritesScroll(FavoriteParametersCard* content, bool transparent) {
  auto* scroll = new QScrollArea;
  scroll->setObjectName(QStringLiteral("favoriteParametersScroll"));
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  scroll->setWidget(content);
  content->show();
  // As wide as the rows need at least (the Docked panel follows it; the
  // Floating card's width asks favoritesWidth too).
  const auto fit = [scroll, content] { scroll->setMinimumWidth(favoritesWidth(content)); };
  fit();
  QObject::connect(content, &FavoriteParametersCard::contentChanged, scroll, fit);
  if (transparent) {
    scroll->setAutoFillBackground(false);
    scroll->viewport()->setAutoFillBackground(false);
    content->setAutoFillBackground(false);
  }
  return scroll;
}

// A small flat button of the card's header (docs/ui-conventions.md,
// "Icons": the close mark at 16, a header's other buttons at 18, on the
// cards' 24 px flat button).
QToolButton* headerButton(const QString& name, const QString& icon, int iconSize, const QString& tip) {
  auto* button = new QToolButton;
  button->setObjectName(name);
  setFlatCardButton(button);
  button->setToolButtonStyle(Qt::ToolButtonIconOnly);
  button->setIcon(themeIcon(icon));
  button->setIconSize(uiIconSize(iconSize, iconSize));
  button->setFixedSize(uiRoomSize(24), uiRoomSize(24));
  button->setToolTip(tip);
  button->setAccessibleName(tip);
  button->setFocusPolicy(Qt::NoFocus);
  return button;
}

// "<what> at x,y" (main window coordinates) when it moved, for UI tests.
void logPlace(QWidget* widget, const QString& what) {
  new PlaceWatcher(widget, [widget, what, logged = QString()]() mutable {
    if (!uiPlacesLogged() || !widget->isVisible()) {
      return;
    }
    const QPoint at = GlassCard::mapToHost(widget, widget->rect().center());
    const QString line = QStringLiteral("%1 at %2,%3").arg(what).arg(at.x()).arg(at.y());
    if (line != logged) {
      logged = line;
      qDebug().noquote() << line;
    }
  });
}

// Calls `closed` when the dock is closed by its own button (not when the
// window hides it: a page over the view, a drawing).
class DockClosed : public QObject {
public:
  DockClosed(QDockWidget* dock, std::function<void()> closed) : QObject(dock), m_closed(std::move(closed)) {
    dock->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Close) {
      m_closed();
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<void()> m_closed;
};

} // namespace

void MainWindow::registerFavoriteParametersCommands() {
  CommandDef panel;
  panel.id = kCommandId;
  panel.name = tr("Published Parameters");
  panel.icon = QStringLiteral("favorite-parameters");
  panel.tooltip = tr("Shows or hides a card that edits the published parameters' values");
  panel.kind = CommandDef::Kind::Action;
  panel.mode = CommandDef::Mode::Any;
  panel.duringCommands = true;
  panel.keywords = {QStringLiteral("published"), QStringLiteral("form"), QStringLiteral("favorite"),
                    QStringLiteral("favourite"), QStringLiteral("star"),
                    QStringLiteral("parameters"), QStringLiteral("slider"), QStringLiteral("quick edit")};
  panel.run = [this] { setFavoriteParametersShown(!m_favoriteParametersShown); };
  m_registry->add(panel);
}

bool MainWindow::favoriteParametersShownAtStart() {
  const QVariant chosen = QSettings().value(kShownKey);
  const bool shown = chosen.isValid() && chosen.toBool();
  qInfo().noquote() << QStringLiteral("Favorite parameters panel at the start: %1")
                           .arg(!chosen.isValid() ? QStringLiteral("hidden (no choice yet)")
                                : shown           ? QStringLiteral("shown (as chosen)")
                                                  : QStringLiteral("hidden (as chosen)"));
  return shown;
}

void MainWindow::followFavoriteParametersAction(bool shown) {
  m_favoriteParametersShown = shown;
  if (QAction* action = m_registry->action(kCommandId)) {
    const QSignalBlocker blocker(action);
    action->setCheckable(true);
    action->setChecked(shown);
  }
}

void MainWindow::addFavoriteParametersCard() {
  FavoriteParametersCard* content = m_controller != nullptr ? m_controller->favoriteParameters() : nullptr;
  if (content == nullptr || m_floating == nullptr) {
    return;
  }
  auto* card = new GlassCard;
  card->setObjectName(kPanelName);
  card->setTitle(tr("Published Parameters"));
  card->setCollapsible(true);
  QToolButton* window = headerButton(QStringLiteral("favoriteParametersWindow"), QStringLiteral("parameters"), 18,
                                     tr("Open the Parameters window"));
  connect(window, &QToolButton::clicked, this, [this] {
    qDebug().noquote() << QStringLiteral("Favorite parameters: the Parameters window from the header");
    trigger(QStringLiteral("solid.parameters"));
  });
  card->addHeaderWidget(window);
  QToolButton* close =
      headerButton(QStringLiteral("favoriteParametersClose"), QStringLiteral("dismiss"), 16, tr("Hide the card"));
  connect(close, &QToolButton::clicked, this, [this] {
    qDebug().noquote() << QStringLiteral("Favorite parameters: closed by its button");
    setFavoriteParametersShown(false);
  });
  card->addHeaderWidget(close);
  card->setContent(favoritesScroll(content, true), QMargins(8, 0, 8, 8));
  // Collapsed as the user left it.
  if (QSettings().value(kCollapsedKey, false).toBool()) {
    card->setCollapsed(true);
    qInfo().noquote() << QStringLiteral("Favorite parameters panel: collapsed (remembered)");
  }
  connect(card, &GlassCard::collapsedChanged, this, [](bool now) {
    QSettings settings;
    if (settings.value(kCollapsedKey, false).toBool() != now) {
      settings.setValue(kCollapsedKey, now);
      qInfo().noquote() << QStringLiteral("Favorite parameters panel: %1, remembered")
                               .arg(now ? QStringLiteral("collapsed") : QStringLiteral("expanded"));
    }
  });
  if (auto* chevron = card->findChild<QToolButton*>(QStringLiteral("cardChevron"))) {
    logPlace(chevron, QStringLiteral("Favorite parameters chevron"));
  }
  logPlace(window, QStringLiteral("Favorite parameters window"));
  logPlace(close, QStringLiteral("Favorite parameters close"));
  connect(content, &FavoriteParametersCard::openParametersRequested, this,
          [this] { trigger(QStringLiteral("solid.parameters")); });
  const bool shown = favoriteParametersShownAtStart();
  // Below the Configuration card and above the browser's (FloatingLayout
  // stacks the upper left cards in the order they were added), as high as
  // its rows, sharing the column's height with them.
  // 250 px wide, or wider when the form's rows need it with the card's
  // 8 px margins (mitcad#2691: the help marks were clipped).
  // Not while the Configuration card shows the design's form (one card, not
  // two; mitcad#2691).
  m_floating->addCard(card, FloatingLayout::Anchor::TopLeft,
                      {250, [content] { return content->contentHeight(); }, 1.0, shown && !m_configurationShowsForm,
                       [content](int, int) { return std::max(250, favoritesWidth(content) + 16); }});
  m_floating->watchContent(content);
  connect(content, &FavoriteParametersCard::contentChanged, m_floating, &FloatingLayout::requestLayout);
  m_favoriteParametersContainer = card;
  followFavoriteParametersAction(shown);
}

void MainWindow::dockFavoriteParametersPanel(QDockWidget* browserDock) {
  FavoriteParametersCard* content = m_controller != nullptr ? m_controller->favoriteParameters() : nullptr;
  if (content == nullptr || browserDock == nullptr) {
    return;
  }
  auto* dock = new QDockWidget(tr("Published Parameters"), this);
  dock->setObjectName(kPanelName);
  // Movable, and closed by its own × (the user's choice, as MANAGE's
  // toggle); not in the window's menu of its panels, whose entry would
  // be a second toggle besides MANAGE's.
  dock->setFeatures(QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable |
                    QDockWidget::DockWidgetClosable);
  dock->toggleViewAction()->setVisible(false);
  // The card's content margins (docs/ui-conventions.md, Spacing: 8 at the
  // sides and the bottom, 4 under the title), as the Floating card has
  // them: the dock's scroll area keeps none of its own.
  content->setContentsMargins(8, 4, 8, 8);
  dock->setWidget(favoritesScroll(content, false));
  addDockWidget(Qt::LeftDockWidgetArea, dock);
  // Above the browser, below the Configuration dock (made before it), in
  // the same column: the view keeps its width.
  splitDockWidget(dock, browserDock, Qt::Vertical);
  m_favoriteParametersContainer = dock;
  connect(content, &FavoriteParametersCard::openParametersRequested, this,
          [this] { trigger(QStringLiteral("solid.parameters")); });
  // As high as its rows (with the dock's title), at most half of what it
  // shares with the browser, when it shows and when its rows change.
  const auto fitted = std::make_shared<int>(-1);
  const auto fit = [this, dock, browserDock, content, fitted] {
    if (dock->isHidden() || dock->isFloating() || browserDock->isHidden() || dock->widget() == nullptr ||
        dockWidgetArea(dock) != dockWidgetArea(browserDock)) {
      return;
    }
    const int hint = content->contentHeight();
    if (hint == *fitted) {
      return;
    }
    *fitted = hint;
    const int total = dock->height() + browserDock->height();
    const int title = std::max(0, dock->height() - dock->widget()->height());
    const int wanted = std::min(total / 2, hint + title + 2);
    resizeDocks({dock, browserDock}, {wanted, total - wanted}, Qt::Vertical);
  };
  connect(content, &FavoriteParametersCard::contentChanged, dock, [dock, fit] { QTimer::singleShot(0, dock, fit); });
  connect(dock, &QDockWidget::visibilityChanged, dock, [dock, fit, fitted](bool visible) {
    if (visible) {
      *fitted = -1;
      QTimer::singleShot(0, dock, fit);
    }
  });
  // The title row's button that opens the Parameters window, as the
  // Floating card's header has it, before the row's float and close
  // buttons; the row is the window style's, made once the docks are.
  QTimer::singleShot(0, dock, [this, dock] {
    auto* bar = qobject_cast<PanelTitleBar*>(dock->titleBarWidget());
    if (bar == nullptr || bar->findChild<QToolButton*>(QStringLiteral("favoriteParametersWindow")) != nullptr) {
      return;
    }
    QToolButton* window = headerButton(QStringLiteral("favoriteParametersWindow"), QStringLiteral("parameters"), 14,
                                       tr("Open the Parameters window"));
    connect(window, &QToolButton::clicked, this, [this] {
      qDebug().noquote() << QStringLiteral("Favorite parameters: the Parameters window from the header");
      trigger(QStringLiteral("solid.parameters"));
    });
    bar->addButton(window);
    logPlace(window, QStringLiteral("Favorite parameters window"));
  });
  new DockClosed(dock, [this] {
    if (isVisible()) {
      qDebug().noquote() << QStringLiteral("Favorite parameters: closed by its button");
      setFavoriteParametersShown(false);
    }
  });
  const bool shown = favoriteParametersShownAtStart();
  dock->setVisible(shown && !m_configurationShowsForm); // one card, not two (mitcad#2691)
  followFavoriteParametersAction(shown);
}

void MainWindow::setFavoriteParametersShown(bool shown) {
  QSettings settings;
  if (settings.value(kShownKey).toBool() != shown || !settings.contains(kShownKey)) {
    settings.setValue(kShownKey, shown);
    qInfo().noquote() << QStringLiteral("Favorite parameters panel: %1 at the next start")
                             .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  }
  followFavoriteParametersAction(shown);
  if (m_favoriteParametersContainer == nullptr) {
    return;
  }
  if (auto* card = qobject_cast<GlassCard*>(m_favoriteParametersContainer.data())) {
    if (shown && card->isCollapsed()) {
      card->setCollapsed(false); // asked for: its rows in sight
    }
  }
  applyFavoriteParametersShown();
  qInfo().noquote() << QStringLiteral("Favorite parameters panel: %1")
                           .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (shown && m_configurationShowsForm) {
    showStatus(tr("The published parameters are in the Configuration panel"), NoticeLevel::Information);
  }
}

void MainWindow::followConfigurationForm(bool shown) {
  if (m_configurationShowsForm == shown) {
    return;
  }
  m_configurationShowsForm = shown;
  qInfo().noquote() << QStringLiteral("Favorite parameters panel: %1")
                           .arg(shown ? QStringLiteral("in the Configuration panel")
                                      : QStringLiteral("on its own again"));
  applyFavoriteParametersShown();
}

void MainWindow::applyFavoriteParametersShown() {
  // One card, not two (the owner, 29 November 2026): while the
  // Configuration panel shows the design's form, the card is not shown.
  const bool visible = m_favoriteParametersShown && !m_configurationShowsForm;
  if (auto* card = qobject_cast<GlassCard*>(m_favoriteParametersContainer.data())) {
    card->setVisible(visible);
    if (m_floating != nullptr) {
      m_floating->requestLayout();
    }
  } else if (auto* dock = qobject_cast<QDockWidget*>(m_favoriteParametersContainer.data())) {
    if (visible) {
      // Not over a page that hides the docks (the Start page, Render, a
      // drawing): shown again with them.
      showDocksAgain({kPanelName});
    } else {
      // Nor its design's tab or the active design's floating panels
      // (mitcad#4494).
      keepDockHidden(kPanelName);
      dock->hide();
    }
  }
  if (visible && m_controller != nullptr) {
    m_controller->favoriteParameters()->refresh();
  }
}

} // namespace mitcad
