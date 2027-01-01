// SPDX-License-Identifier: MIT
#include "MainWindow.hpp"
#include "WindowManager.hpp"

#include <algorithm>
#include <functional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <QAbstractItemView>
#include <QAction>
#include <QApplication>
#include <QCloseEvent>
#include <QCryptographicHash>
#include <QElapsedTimer>
#include <QEvent>
#include <QFileInfo>
#include <QLabel>
#include <QLayout>
#include <QMenu>
#include <QMenuBar>
#include <QModelIndex>
#include <QObject>
#include <QPalette>
#include <QSet>
#include <QSettings>
#include <QStringList>
#include <QStackedWidget>
#include <QTimer>
#include <QTabBar>
#include <QTextDocument>
#include <QToolBar>
#include <QToolButton>
#include <QtLogging>

#include "browser/BrowserController.hpp"
#include "browser/ConfigurationBar.hpp"
#include "browser/TimelineWidget.hpp"
#include "files/ProjectIndicator.hpp"
#include "files/LockController.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/AppSettings.hpp"
#include "framework/AutoselectPanel.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ComputeProgress.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Icons.hpp"
#include "framework/JobDialogFocus.hpp"
#include "framework/MenuSort.hpp"
#include "framework/MessageBand.hpp"
#include "framework/QuickAccess.hpp"
#include "framework/QuickAccessGroup.hpp"
#include "framework/Ribbon.hpp"
#include "mcp/AgentIndicator.hpp"
#include "platform/NativeDialogs.hpp"
#include "platform/NativeForms.hpp"
#include "projects/ProjectsPanel.hpp"
#include "platform/NativeMacWindow.hpp"
#include "report/ReportCenter.hpp"
#include "sketch/SketchPalette.hpp"

namespace mitcad {
namespace {

// The embedded Qt window keeps its notice bars above the CAD view. Follow
// the laid-out central widget, including bars added after the shell exists.
class NativeContentWatcher : public QObject {
public:
  NativeContentWatcher(QWidget* content, std::function<void(int)> changed)
      : QObject(content), m_content(content), m_changed(std::move(changed)) {
    content->installEventFilter(this);
  }

  bool eventFilter(QObject*, QEvent* event) override {
    if (!m_pending && (event->type() == QEvent::Move || event->type() == QEvent::Resize ||
                       event->type() == QEvent::Show)) {
      m_pending = true;
      QTimer::singleShot(0, this, [this] {
        m_pending = false;
        m_changed(m_content->y());
      });
    }
    return false;
  }

private:
  QWidget* m_content;
  std::function<void(int)> m_changed;
  bool m_pending = false;
};

// AppKit holds rendered icon images, so a Qt palette change must replace
// those images after Qt finishes updating the application's palette.
class NativePaletteWatcher : public QObject {
public:
  NativePaletteWatcher(QWidget* root, std::function<void()> refresh)
      : QObject(root), m_root(root), m_refresh(std::move(refresh)), m_palette(QApplication::palette()) {
    root->installEventFilter(this);
    qApp->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if ((watched == m_root || watched == qApp) && !m_pending &&
        (event->type() == QEvent::ApplicationPaletteChange || event->type() == QEvent::PaletteChange)) {
      m_pending = true;
      QTimer::singleShot(0, this, [this] {
        m_pending = false;
        const QPalette palette = QApplication::palette();
        if (palette == m_palette) {
          return;
        }
        m_palette = palette;
        m_refresh();
      });
    }
    return false;
  }

private:
  QWidget* m_root;
  std::function<void()> m_refresh;
  QPalette m_palette;
  bool m_pending = false;
};

QString menuLabel(QString text) {
  text.remove(QLatin1Char('&'));
  return text;
}

QString symbolForAction(const QString& id) {
  static const QHash<QString, QString> symbols = {
      {QStringLiteral("edit.undo"), QStringLiteral("arrow.uturn.backward")},
      {QStringLiteral("edit.redo"), QStringLiteral("arrow.uturn.forward")},
      {QStringLiteral("file.new"), QStringLiteral("doc.badge.plus")},
      {QStringLiteral("file.open"), QStringLiteral("folder")},
      {QStringLiteral("file.save"), QStringLiteral("square.and.arrow.down")},
      {QStringLiteral("view.fit"), QStringLiteral("arrow.up.left.and.arrow.down.right")},
      {QStringLiteral("view.home"), QStringLiteral("house")},
      {QStringLiteral("tools.search"), QStringLiteral("magnifyingglass")},
      {QStringLiteral("tools.preferences"), QStringLiteral("gearshape")},
      {QStringLiteral("sketch.create"), QStringLiteral("pencil.and.outline")},
      {QStringLiteral("sketch.finish"), QStringLiteral("checkmark")},
      {QStringLiteral("sketch.cancel"), QStringLiteral("xmark")}};
  return symbols.value(id);
}

QString symbolForNode(const BrowserNode& node) {
  switch (node.type) {
  case BrowserNode::Type::Body: return QStringLiteral("cube");
  case BrowserNode::Type::Component: return QStringLiteral("square.stack.3d.up");
  case BrowserNode::Type::Sketch: return QStringLiteral("pencil.and.outline");
  case BrowserNode::Type::Settings:
  case BrowserNode::Type::Units: return QStringLiteral("gearshape");
  case BrowserNode::Type::ExportOnSave: return QStringLiteral("square.and.arrow.up");
  case BrowserNode::Type::NamedView: return QStringLiteral("viewfinder");
  case BrowserNode::Type::Joint: return QStringLiteral("link");
  default: return node.isFolder() ? QStringLiteral("folder") : QStringLiteral("square.dashed");
  }
}

// The side cards' widths dragged by their edges (mitcad#818): Projects's
// in the Floating card's setting (projects/cardWidth, mitcad#529), so that
// both frontends open it as wide; Browser's and the inspector's in
// browser/cardWidth and inspector/cardWidth.
void rememberNativeCardWidth(const QString& card, int width) {
  if (card == QLatin1String("projects")) {
    ProjectsSettings settings = ProjectsSettings::load();
    settings.cardWidth = width;
    settings.save();
  } else {
    QSettings().setValue(card + QStringLiteral("/cardWidth"), width);
  }
  qInfo().noquote() << QStringLiteral("Native %1 card: width %2 remembered").arg(card).arg(width);
}

void restoreNativeCardWidths(NativeMacWindow& window) {
  const QSettings settings;
  const int projects = ProjectsSettings::load().cardWidth;
  const int browser = std::max(0, settings.value(QStringLiteral("browser/cardWidth")).toInt());
  const int inspector = std::max(0, settings.value(QStringLiteral("inspector/cardWidth")).toInt());
  // The Chat card's left edge (mitcad#3197), as the Floating Qt card's.
  const int chat = std::max(0, settings.value(QStringLiteral("chat/cardWidth")).toInt());
  window.setCardWidth(QStringLiteral("projects"), projects);
  window.setCardWidth(QStringLiteral("browser"), browser);
  window.setCardWidth(QStringLiteral("inspector"), inspector);
  window.setCardWidth(QStringLiteral("chat"), chat);
  if (projects > 0 || browser > 0 || inspector > 0 || chat > 0) {
    qInfo().noquote() << QStringLiteral("Native card widths: projects %1, browser %2, inspector %3, chat %4 (remembered)")
                             .arg(projects).arg(browser).arg(inspector).arg(chat);
  }
}

// The left column's split (mitcad#1020): the open cards' heights by name,
// kept as the Floating layout keeps its own ("<card>=<height>"), under the
// AppKit frontend's key.
const QString kNativeSplitKey = QStringLiteral("native/leftSplit");
// The Configuration card's disclosure, shared with the Floating card.
const QString kConfigurationCollapsedKey = QStringLiteral("configuration/panelCollapsed");

QString nativeSplitText(const std::vector<std::pair<QString, int>>& split) {
  QStringList parts;
  for (const auto& [name, height] : split) parts << QStringLiteral("%1 %2").arg(name).arg(height);
  return parts.join(QStringLiteral(", "));
}

void rememberNativeSplit(const std::vector<std::pair<QString, int>>& split) {
  QSettings settings;
  if (split.empty()) {
    settings.remove(kNativeSplitKey);
    qInfo().noquote() << QStringLiteral("Native split: automatic");
    return;
  }
  QStringList kept;
  for (const auto& [name, height] : split) kept << QStringLiteral("%1=%2").arg(name).arg(height);
  settings.setValue(kNativeSplitKey, kept);
  qInfo().noquote() << QStringLiteral("Native split remembered: %1").arg(nativeSplitText(split));
}

void restoreNativeColumn(NativeMacWindow& window) {
  const QSettings settings;
  std::vector<std::pair<QString, int>> split;
  for (const QString& entry : settings.value(kNativeSplitKey).toStringList()) {
    const qsizetype at = entry.lastIndexOf(QLatin1Char('='));
    bool ok = false;
    const int height = at > 0 ? entry.mid(at + 1).toInt(&ok) : 0;
    if (ok && height > 0) split.emplace_back(entry.left(at), height);
  }
  if (!split.empty()) {
    window.setColumnSplit(split);
    qInfo().noquote() << QStringLiteral("Native split restored: %1").arg(nativeSplitText(split));
  }
  if (settings.value(kConfigurationCollapsedKey, false).toBool()) {
    window.setConfigurationCollapsed(true);
    qInfo().noquote() << QStringLiteral("Configuration panel: collapsed (remembered)");
  }
}

} // namespace

void MainWindow::createNativeWindow() {
  m_viewer->setNativeControls(true);
  mac::NativeMacWindowCallbacks callbacks;
  callbacks.cancelPointerInteraction = [this] { m_viewer->cancelPointerInteraction(); };
  callbacks.action = [this](const QString& id) {
    // AppKit may be dispatching an action from a menu that a command
    // rebuilds. Run it after that dispatch and the viewport's paint.
    QTimer::singleShot(0, this, [this, id] { nativeAction(id); });
  };
  callbacks.confirm = [this] {
    if (!m_confirmAction->isEnabled()) {
      return false;
    }
    QTimer::singleShot(0, this, [this] {
      if (!m_session && modelBusy()) {
        whenIdle(this, [this] { confirm(); });
      } else {
        confirm();
      }
    });
    return true;
  };
  callbacks.cancel = [this] {
    QTimer::singleShot(0, this, [this] { cancel(); });
    return true;
  };
  callbacks.selection = [this](const QStringList& keys) {
    m_controller->browser()->setPresentationSelection(keys);
    Selection items;
    QStringList features;
    for (const QString& key : keys) {
      const BrowserNode node = m_nativeNodes.value(key);
      if (node.type == BrowserNode::Type::Feature) {
        if (!features.contains(node.uid)) features.append(node.uid);
        continue;
      }
      const SelectionItem item = node.item();
      if (item.isValid()) {
        items.append(item);
      }
    }
    emit m_controller->browser()->rowsPicked(items, features);
  };
  callbacks.activate = [this](const QString& key) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.isValid()) {
      emit m_controller->browser()->doubleClicked(node);
    }
  };
  // A plain click on a named view's row shows the view (mitcad#5677).
  callbacks.treeClick = [this](const QString& key) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.type == BrowserNode::Type::NamedView) {
      emit m_controller->browser()->namedViewClicked(node);
    }
  };
  callbacks.rename = [this](const QString& key, const QString& name) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.isValid()) {
      emit m_controller->browser()->renamed(node, name);
    }
  };
  callbacks.treeBindings = [this](const QString& key, const QRect& anchor, bool pinned) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.isValid()) {
      QTimer::singleShot(0, this, [this, node, anchor, pinned] {
        emit m_controller->browser()->bindingsRequested(node, anchor, pinned);
      });
    }
  };
  callbacks.historyBindings = [this](const QString& uid, const QRect& anchor, bool pinned) {
    QTimer::singleShot(0, this, [this, uid, anchor, pinned] {
      emit m_controller->timeline()->bindingsRequested(uid, anchor, pinned);
    });
  };
  callbacks.treeVisibility = [this](const QString& key) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.hasEye) {
      emit m_controller->browser()->eyeClicked(node);
    }
  };
  callbacks.componentActivated = [this](const QString& key) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.isValid()) emit m_controller->browser()->activateClicked(node);
  };
  callbacks.treeExpanded = [this](const QString& key, bool expanded) {
    m_controller->browser()->setPresentationExpanded(key, expanded);
  };
  callbacks.browserIssues = [this](bool warnings, const QPoint& position) {
    m_controller->showIssues(warnings, position);
    QTimer::singleShot(0, this, [this] { refreshNativeWindow(); });
  };
  callbacks.treeContextMenu = [this](const QString& key, const QPoint& point) {
    const BrowserNode node = m_nativeNodes.value(key);
    if (node.isValid()) {
      emit m_controller->browser()->contextMenuRequested(node, point);
    }
  };
  callbacks.treeDelete = [this](const QStringList& keys) {
    QVector<BrowserNode> nodes;
    for (const QString& key : keys) {
      const BrowserNode node = m_nativeNodes.value(key);
      if (node.isValid()) nodes.append(node);
    }
    // The Center of Mass marker alone is display state: deleted also in
    // Sketch mode and read-only designs, as the shared controller allows
    // (mitcad#1094, mitcad#1358).
    const bool markerOnly = std::all_of(nodes.cbegin(), nodes.cend(), [](const BrowserNode& node) {
      return node.type == BrowserNode::Type::CenterOfMass;
    });
    if (!nodes.isEmpty() && !modelBusy() && canChangeModel(markerOnly)) {
      emit m_controller->browser()->deleteRequested(nodes);
    }
  };
  callbacks.historyDelete = [this](const QStringList& uids) {
    if (!modelBusy() && canChangeModel()) emit m_controller->timeline()->deleteRequested(uids);
  };
  // F2 in the timeline and the timeline menu's Rename (mitcad#1356) ask
  // for the name in the same dialog.
  const auto renameFeature = [this](const QString& uid) {
    QTimer::singleShot(0, this, [this, uid] {
      const auto* feature = m_snapshot.feature(uid);
      if (!feature || modelBusy() || !canChangeModel()) return;
      qDebug().noquote() << QStringLiteral("Renaming %1 in the timeline").arg(feature->name);
      bool accepted = false;
      const QString name = dialogText(this, tr("Rename Feature"), tr("Name:"), feature->name, &accepted).trimmed();
      if (accepted && !name.isEmpty() && !modelBusy() && canChangeModel()) {
        emit m_controller->timeline()->renamed(uid, name);
      }
    });
  };
  callbacks.historyRename = renameFeature;
  // The slow second click goes as the Qt timeline's: started through the
  // presentation renamer (renameFeature), or refused with the reason
  // (mitcad#5426).
  callbacks.historySlowRename = [this](const QString& uid) {
    if (!modelBusy()) m_controller->timelineRenameClicked(uid);
  };
  callbacks.historyActivated = [this](const QString& uid) {
    emit m_controller->timeline()->editRequested(uid);
  };
  callbacks.historySelection = [this](const QStringList& uids) {
    m_controller->timeline()->setSelectedFeatures(uids);
    emit m_controller->timeline()->featuresClicked(uids);
  };
  callbacks.historyMarkerChanged = [this](int marker) {
    emit m_controller->timeline()->markerRequested(marker);
  };
  callbacks.historyCanChange = [this] { return !modelBusy() && canChangeModel(); };
  callbacks.historyMarkerDragStarted = [this] {
    if (!modelBusy() && canChangeModel()) {
      emit m_controller->timeline()->markerDragStarted();
    }
  };
  callbacks.historyMarkerDragged = [this](int marker) {
    emit m_controller->timeline()->markerDragged(marker);
  };
  callbacks.historyMarkerDragFinished = [this](int marker) {
    emit m_controller->timeline()->markerDragFinished(marker);
  };
  callbacks.historyReordered = [this](const QString& uid, int position) {
    emit m_controller->timeline()->reorderRequested(uid, position);
  };
  callbacks.historyContextMenu = [this](const QString& uid, const QPoint& point) {
    emit m_controller->timeline()->contextMenuRequested(uid, point);
  };
  callbacks.historyFilterMenu = [this](const QPoint& point) {
    m_controller->timeline()->showFilterMenu(point);
  };
  callbacks.timelineSearchOpened = [this] { m_controller->timeline()->beginExternalSearch(); };
  callbacks.timelineSearchChanged = [this](const QString& text) { m_controller->timeline()->setSearchText(text); };
  callbacks.timelineSearchStepped = [this](int delta) { m_controller->timeline()->stepSearch(delta); };
  callbacks.timelineSearchSelected = [this](int index) { m_controller->timeline()->goToMatch(index); };
  callbacks.timelineSearchClosed = [this] { m_controller->timeline()->closeSearch(); };
  callbacks.timelineSearchFilterMenu = [this](const QPoint& point) { m_controller->timeline()->showSearchMenu(point); };
  callbacks.projectMenu = [this](const QPoint& point) {
    if (!m_indicator || !m_indicator->menu()) {
      return;
    }
    execMenu(m_indicator->menu(), point);
  };
  // The agent indicator (mitcad#710): a click connects an assistant while
  // none is connected, else (connected or unavailable) opens the menu, as
  // the Qt indicator does.
  callbacks.agentClicked = [this](const QPoint& point) {
    if (!m_agentIndicator) {
      return;
    }
    if (m_agentIndicator->state() == mcp::AgentIndicator::State::NoAgent) {
      m_agentIndicator->openConnect();
    } else {
      execMenu(m_agentIndicator->agentMenu(), point);
    }
  };
  callbacks.agentMenu = [this](const QPoint& point) {
    if (m_agentIndicator) {
      execMenu(m_agentIndicator->agentMenu(), point);
    }
  };
  callbacks.workspaceChanged = [this](int index) {
    m_ribbon->tabBar()->setCurrentIndex(index);
    refreshNativeWindow();
  };
  callbacks.requestClose = [this] { return requestNativeClose(); };
  callbacks.closed = [this] {
    if (m_windowManager) m_windowManager->windowClosed(this);
    else QCoreApplication::quit();
  };
  callbacks.requestQuit = [this] {
    if (m_windowManager) m_windowManager->quit();
    else if (requestNativeClose()) QCoreApplication::quit();
  };
  callbacks.activated = [this] { if (m_windowManager) m_windowManager->setActiveWindow(this); };
  callbacks.presentationVisible = [this](bool visible) { setDocumentVisible(visible); };
  callbacks.openFile = [this](const QString& path) {
    whenIdle(this, [this, path] { openExternalFile(path); });
  };
  callbacks.viewportOverlays = [this](const QMargins& insets, const std::vector<QRect>& covered) {
    m_viewer->setOverlayInsets(insets);
    m_viewer->setCoveredRects(covered);
  };
  callbacks.cubeArrow = [this](const QString& id) {
    QTimer::singleShot(0, this, [this, id] { m_viewer->pressCubeArrow(id); });
  };
  callbacks.cardWidthChosen = rememberNativeCardWidth;
  // The focused Projects outline's keys are the shared panel's (mitcad#816).
  callbacks.projectsKey = [this](int key) { return m_projectsPanel != nullptr && m_projectsPanel->treeKey(key); };
  // The timeline's hover and tooltip (mitcad#1076): the shared timeline's
  // preview of the hovered cell, its tooltip as plain text for AppKit.
  callbacks.historyHovered = [this](const QString& uid) {
    QTimer::singleShot(0, this, [this, uid] { m_controller->timeline()->hoverFeature(uid); });
  };
  callbacks.historyToolTip = [this](const QString& uid) {
    QTextDocument text;
    text.setHtml(m_controller->timeline()->featureToolTip(uid));
    return text.toPlainText();
  };
  // Timeline groups (mitcad#1077): folded and opened in the shared
  // timeline, whose group menu is the Qt timeline's.
  callbacks.historyGroupCollapsed = [this](const QString& name, bool collapsed) {
    m_controller->timeline()->setGroupCollapsed(name, collapsed);
  };
  callbacks.historyGroupMenu = [this](const QString& name, const QPoint& point) {
    emit m_controller->timeline()->groupMenuRequested(name, point);
  };
  // A group menu's Pin to Toolbar and Change Keyboard Shortcut, a pinned
  // button's menu (mitcad#1074): the shared pins (the retained ribbon's
  // pinned buttons in their groups, mitcad#1084, read back below) and
  // Keyboard Shortcuts at the command, once AppKit's menu has closed.
  callbacks.pinCommand = [this](const QString& tab, const QString& id, bool pin) {
    QTimer::singleShot(0, this, [this, tab, id, pin] {
      if (pin) {
        m_ribbon->pin(tab, id);
      } else {
        m_ribbon->unpin(tab, id);
      }
      refreshNativeActions();
    });
  };
  callbacks.commandShortcut = [this](const QString& id) {
    QTimer::singleShot(0, this, [this, id] { editShortcuts(id); });
  };
  // The row under the pointer highlights its bodies or its joint in the
  // view, through the shared panel's hover as the Qt rows (mitcad#1072).
  callbacks.treeHovered = [this](const QString& key) {
    m_controller->browser()->hoverNode(m_nativeNodes.value(key));
  };
  // The left column's split and the Configuration card's disclosure
  // (mitcad#1020), remembered as the Floating layout's.
  callbacks.columnSplitChosen = rememberNativeSplit;
  callbacks.configurationCollapsed = [](bool collapsed) {
    QSettings settings;
    if (settings.value(kConfigurationCollapsedKey, false).toBool() != collapsed) {
      settings.setValue(kConfigurationCollapsedKey, collapsed);
      qInfo().noquote() << QStringLiteral("Configuration panel: %1, remembered")
                               .arg(collapsed ? QStringLiteral("collapsed") : QStringLiteral("expanded"));
    }
  };
  // The quick-access group's menu (mitcad#1113): the shared setting, as
  // the Qt group keeps it (QuickAccessSettings), then the group again.
  callbacks.quickAccessChosen = [this](const QString& id, bool on) {
    QuickAccessSettings chosen = QuickAccessSettings::load();
    if (chosen.setChosen(id, on)) {
      chosen.save();
      qDebug().noquote() << QStringLiteral("Quick access %1 %2")
                                .arg(on ? QStringLiteral("added") : QStringLiteral("removed"), id);
    }
    refreshNativeActions();
  };
  // Its Move Button Left and Right (mitcad#6694): the shared setting, whose
  // notifier refreshes every window's toolbar (below).
  callbacks.quickAccessMoved = [](const QString& id, const QStringList& shown, int step) {
    QuickAccessSettings::move(id, shown, step);
  };
  callbacks.quickAccessReset = [this] {
    QuickAccessSettings::reset();
    qDebug().noquote() << QStringLiteral("Quick access reset to the default");
    refreshNativeActions();
  };
  // Its Hide Quick-Access Toolbar (mitcad#1189): the shared setting, whose
  // notifier refreshes the toolbar (below).
  callbacks.quickAccessHidden = [] {
    qDebug().noquote() << QStringLiteral("Hide Quick-Access Toolbar chosen");
    QuickAccessSettings::saveVisible(false);
  };
  // The message band above the timeline (mitcad#1098): the shared
  // messages' × and their history's rows, as the Qt band's.
  callbacks.messageClosed = [this] { m_messages->close(); };
  callbacks.messageFeatureChosen = [this](const QString& uid) {
    emit m_messageHistory->featureChosen(uid);
    QTimer::singleShot(0, this, [this] { refreshNativeWindow(); });
  };
  // The pointer over the band's message paints its feature's notice places
  // (mitcad#1379), as the Qt band's noticeHovered; after the AppKit event,
  // which may come while the band shows the shared log's change.
  callbacks.messageNoticeHovered = [this](const QString& uid) {
    QTimer::singleShot(0, this, [this, uid] { previewNoticePlaces(QStringLiteral("message band"), uid); });
  };
  // And holds the message shown in full (mitcad#6253), as over the Qt band.
  callbacks.messageTextHovered = [this](bool over) { m_messages->setPointerOver(over); };
  m_nativeWindow = std::make_unique<NativeMacWindow>(this, std::move(callbacks));
  // Rename in the Browser and timeline menus, and a double-click on a body
  // or a component, name the row in the visible AppKit outline or ask in
  // the timeline's dialog, as F2 does, never in the hidden Qt rows
  // (mitcad#1356).
  m_controller->browser()->setPresentationRenamer(
      [this](const QString& key) { return m_nativeWindow != nullptr && m_nativeWindow->editModelRow(key); });
  // New Component's row, for F2 (mitcad#7598).
  m_controller->browser()->setPresentationFocuser([this](const QString& key) {
    if (m_nativeWindow != nullptr) m_nativeWindow->focusModelRow(key);
  });
  m_controller->timeline()->setPresentationRenamer(renameFeature);
  if (!m_nativeWindow->isEmbedded()) {
    throw std::runtime_error(m_nativeWindow->embeddingError().toStdString());
  }
  m_nativeWindow->setMessages(&m_messages->log());
  // The quick-access group shown or hidden (mitcad#1189), from Settings ›
  // Display or the group's menu: at once.
  connect(&QuickAccessNotifier::instance(), &QuickAccessNotifier::visibilityChanged, this, [this](bool visible) {
    qDebug().noquote() << (visible ? QStringLiteral("Quick access toolbar shown")
                                   : QStringLiteral("Quick access toolbar hidden"));
    refreshNativeActions();
  });
  connect(&QuickAccessNotifier::instance(), &QuickAccessNotifier::commandsChanged, this,
          [this] { refreshNativeActions(); });
  connect(m_messages, &MessageCenter::changed, this, [this] {
    if (m_nativeWindow) m_nativeWindow->setMessages(&m_messages->log());
  });
  restoreNativeCardWidths(*m_nativeWindow);
  restoreNativeColumn(*m_nativeWindow);
  // The Configuration card's header reads Configuration, the row combo's
  // caption Row (mitcad#1020).
  if (ConfigurationBar* configuration = m_controller->configurationBar()) configuration->setHeaderTitled(true);
  // The orientation cube's arrows are AppKit buttons at the hidden Qt
  // arrows' places, in the view's coordinates: the shell adds the notice
  // bars' height above the view as it changes (mitcad#1317).
  const auto showCubeArrows = [this] {
    QList<mac::NativeMacCubeArrow> arrows;
    for (const OcctViewer::CubeArrow& arrow : m_viewer->shownCubeArrows()) {
      arrows.append({arrow.id, arrow.toolTip, arrow.symbol, arrow.geometry});
    }
    m_nativeWindow->setCubeArrows(arrows);
  };
  connect(m_viewer, &OcctViewer::cubeArrowsChanged, this, showCubeArrows);
  showCubeArrows();
  bindNativeDialogWindow(this, m_nativeWindow->nativeWindow());
  connect(m_controller->browser(), &BrowserPanel::contentHeightChanged, this, [this] {
    m_nativeSnapshotKey.clear();
    QTimer::singleShot(0, this, [this] { refreshNativeWindow(); });
  });
  // The Make markers and an analysis row's later note restyle the shared
  // rows without a new snapshot (mitcad#1352): the outline reads them again.
  connect(m_controller->browser(), &BrowserPanel::rowsRestyled, this, [this] {
    m_nativeSnapshotKey.clear();
    QTimer::singleShot(0, this, [this] { refreshNativeWindow(); });
  });
  createProjectsPanel();
  m_projectsPanel->setParent(this);
  m_projectsPanel->hide();
  m_projectsContainer = m_projectsPanel;
  m_nativeProjectsShown = projectsPanelShownAtStart();
  m_projectsPanel->setNativePresented(m_nativeProjectsShown);
  if (QAction* action = m_registry->action(QStringLiteral("view.projects"))) action->setChecked(m_nativeProjectsShown);
  // AppKit expansion/model notifications must finish before measuring rows.
  connect(m_projectsPanel, &ProjectsPanel::contentHeightChanged, this,
          &MainWindow::refreshNativeProjects, Qt::QueuedConnection);
  // New Design, New Folder and Rename name the row in the visible AppKit
  // outline, and its rows move by dragging, with the panel's own rules
  // (mitcad#816). Registered before the outline is first presented.
  const QPointer<ProjectsPanel> projects(m_projectsPanel);
  m_projectsPanel->setNativeEditor(
      [this, projects](const QModelIndex& index, const QString& text) {
        // The row the panel added or renames must be in the outline first.
        refreshNativeProjects();
        const QString identifier = index.data(NativeControlIdentifierRole).toString();
        return m_nativeWindow != nullptr &&
               m_nativeWindow->editProjectsRow(identifier, text, [projects](const QString& name, bool accepted) {
                 if (projects != nullptr) projects->finishNativeEditing(name, accepted);
               });
      },
      [this] {
        if (m_nativeWindow != nullptr) m_nativeWindow->closeProjectsEditor();
      });
  if (auto* tree = m_projectsPanel->findChild<QAbstractItemView*>(QStringLiteral("projectsTree"))) {
    NativeRowMoves moves;
    moves.draggable = [projects](const QModelIndex& row) { return projects != nullptr && projects->canDragRow(row); };
    moves.allowed = [projects](const QModelIndex& dragged, const QModelIndex& over) {
      return projects != nullptr && projects->canDropRow(dragged, over);
    };
    moves.drop = [projects](const QModelIndex& dragged, const QModelIndex& over) {
      if (projects != nullptr) projects->dropRow(dragged, over);
    };
    moves.dragging = [projects](const QModelIndex& dragged, bool dragging) {
      if (projects != nullptr) projects->setNativeDragging(dragged, dragging);
    };
    setNativeRowMoves(tree, std::move(moves));
  }
  if (QMenu* view = findChild<QMenu*>(QStringLiteral("viewMenu"))) {
    QAction* browser = view->addAction(tr("Browser"));
    browser->setCheckable(true);
    browser->setChecked(true);
    connect(browser, &QAction::toggled, this, [this](bool shown) { m_nativeWindow->showSidebar(shown); });
    QAction* timeline = view->addAction(tr("Timeline"));
    timeline->setCheckable(true);
    timeline->setChecked(true);
    connect(timeline, &QAction::toggled, this, [this](bool shown) { m_nativeWindow->showHistory(shown); });
  }

  new NativePaletteWatcher(this, [this] {
    m_nativeSnapshotKey.clear();
    refreshNativeWindow(); // A busy document refreshes from busyChanged after it becomes idle.
  });
  connect(m_controller->timeline(), &TimelineWidget::filterChanged, this, [this] {
    m_nativeSnapshotKey.clear();
    refreshNativeWindow();
  }, Qt::QueuedConnection);
  // A group folded or opened (mitcad#1077) changes no snapshot.
  connect(m_controller->timeline(), &TimelineWidget::groupCollapsedChanged, this, [this] {
    m_nativeSnapshotKey.clear();
    refreshNativeWindow();
  }, Qt::QueuedConnection);
  // Search navigation changes the shared selection without a model snapshot.
  // Refresh after BrowserController's queued pick has updated the browser too.
  connect(m_controller->timeline(), &TimelineWidget::featuresClicked, this, [this] {
    refreshNativeWindow();
  }, Qt::QueuedConnection);
  connect(m_controller->timeline(), &TimelineWidget::searchChanged, this, [this] {
    auto* timeline = m_controller->timeline();
    QList<mac::NativeMacHistoryItem> results;
    const auto items = m_snapshot.timelineItems(); // with the entries (mitcad#6671)
    for (const QString& uid : timeline->searchMatches()) {
      const auto feature = std::find_if(items.cbegin(), items.cend(), [&uid](const auto& item) { return item.uid == uid; });
      if (feature != items.cend()) {
        mac::NativeMacHistoryItem item;
        item.id = uid;
        item.title = feature->shownName();
        item.detail = m_snapshot.componentName(feature->component);
        item.icon = themeIcon(featureIcon(feature->type));
        // The failed ones in the error colour, the state in the tooltip
        // and the component's swatch, as the shared results show them
        // (mitcad#1358, mitcad#1380).
        item.status = feature->status;
        item.toolTip = timeline->searchResultToolTip(uid);
        item.swatch = timeline->searchResultColor(uid);
        results.append(item);
      }
    }
    m_nativeWindow->setTimelineSearchResults(timeline->searchText(), timeline->searchCountText(), results,
                                             timeline->currentSearchMatch());
  });
  connect(m_controller->timeline(), &TimelineWidget::searchStarted, this,
          [this] { m_nativeWindow->saveTimelineSearchScroll(); });
  // BrowserController's queued restoration runs first, then the native
  // scroll positions are restored after its selection refresh.
  connect(m_controller->timeline(), &TimelineWidget::searchRestored, this, [this] {
    refreshNativeWindow();
    m_nativeWindow->restoreTimelineSearchScroll();
  }, Qt::QueuedConnection);
  connect(m_indicator, &ProjectIndicator::presentationChanged, this, [this] {
    if (m_nativeWindow) {
      m_nativeWindow->setProjectStatus(m_indicator->shownText(), m_indicator->toolTip());
    }
  });
  m_nativeWindow->setProjectStatus(m_indicator->shownText(), m_indicator->toolTip());
  const auto agentStatus = [this] {
    if (m_nativeWindow) {
      const auto state = m_agentIndicator->state();
      m_nativeWindow->setAgentStatus(m_agentIndicator->shownText(), m_agentIndicator->toolTip(),
                                     state == mcp::AgentIndicator::State::Connected,
                                     state != mcp::AgentIndicator::State::Unavailable);
    }
  };
  connect(m_agentIndicator, &mcp::AgentIndicator::presentationChanged, this, agentStatus);
  agentStatus();
  // Hide the old toolbars. Notice bars are created later by startUp();
  // their laid-out height reserves space above the native overlay cards.
  auto* noticeStore = new QWidget(this);
  noticeStore->hide();
  // These retained Qt presenters must never paint beside the native card.
  for (QToolButton* badge : {m_controller->failures(), m_controller->warnings(), m_controller->findButton()}) {
    const bool shown = !badge->isHidden();
    badge->setParent(noticeStore);
    badge->setVisible(shown);
  }
  for (auto* toolbar : findChildren<QToolBar*>(QString(), Qt::FindDirectChildrenOnly)) {
    removeToolBar(toolbar);
    toolbar->setParent(noticeStore);
    toolbar->hide();
  }
  new NativeContentWatcher(centralWidget(), [this](int top) {
    if (m_nativeWindow) m_nativeWindow->setViewportContentTop(top);
  });
  connect(m_documentSession, &DocumentSession::busyChanged, this, [this](bool busy) {
    refreshNativeActions();
    if (!busy) {
      QTimer::singleShot(0, this, [this] {
        if (!modelBusy()) {
          refreshNativeWindow();
        }
      });
    }
  });
  connect(m_documentSession, &DocumentSession::jobStarted, this,
          [this](const QString& label, const QString& stage) {
    // Send to Slicer's bed plan runs in the background, its panel saying
    // Planning… (mitcad#1121): no progress dialog either; nor the selection
    // card's reads, which its busy mark shows (mitcad#4944).
    if (!m_documentSession->asynchronousJob() || label == QStringLiteral("preview") ||
        label == QStringLiteral("bed plan") || label == QStringLiteral("selection card") ||
        (label == QStringLiteral("inspection") && m_session)) {
      return;
    }
    const quint64 generation = ++m_nativeJobGeneration;
    QTimer::singleShot(400, this, [this, generation, label, stage] {
      if (generation != m_nativeJobGeneration || !m_documentSession->asynchronousJob()) {
        return;
      }
      m_nativeProgress = new ComputeProgress(this);
      connect(m_nativeProgress, &ComputeProgress::cancelRequested, m_documentSession,
              &DocumentSession::cancelJob);
      if (ModelJob* job = m_documentSession->activeJob()) {
        m_nativeProgress->showProgress(stage, job->control().progress(), 400);
      }
      JobDialogFocus focus;
      focus.show(m_nativeProgress);
      qDebug().noquote() << QStringLiteral("Progress dialog shown: %1%2").arg(label, focus.logNote());
    });
  });
  connect(m_documentSession, &DocumentSession::jobProgress, this,
          [this](const QString& stage, quint64, quint64, qint64 elapsed) {
    if (m_nativeProgress) {
      if (ModelJob* job = m_documentSession->activeJob()) {
        m_nativeProgress->showProgress(stage, job->control().progress(), elapsed);
      }
    }
  });
  connect(m_documentSession, &DocumentSession::jobFinished, this, [this] {
    ++m_nativeJobGeneration;
    if (m_nativeProgress) {
      delete m_nativeProgress.data();
    }
  });
  // A tool family's split button showing another variant (mitcad#3202,
  // the Sketch Palette's choice shared with the toolbar): the native
  // toolbar reads the buttons' actions again.
  connect(m_ribbon, &Ribbon::splitVariantChanged, this, [this] { refreshNativeActions(); });
  // The Chat card (mitcad#1075, agent/MainWindowChat.cpp).
  createNativeChat();
  // The navigation bar at the bottom of the view (mitcad#1099).
  createNativeNavigationBar();
  refreshNativeWindow();
  qInfo() << "Native UI: AppKit shell with embedded OCCT viewport";
}

void MainWindow::nativeAction(const QString& id) {
  if (id == QStringLiteral("tools.search")) {
    m_nativeWindow->showCommandSearch();
    return;
  }
  if (id == QStringLiteral("native.quit")) {
    m_nativeWindow->close();
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this, id] { nativeAction(id); });
    return;
  }
  // A variant chosen from a native toolbar menu is its family's choice
  // while the Sketch Palette shares its choices with the toolbar
  // (mitcad#3202): the Qt submenu that would tell it is not shown.
  m_ribbon->noteToolbarVariant(id);
  if (const QPointer<QAction> action = m_nativeActions.value(id); action && action->isEnabled()) {
    action->trigger();
  } else if (m_registry->find(id)) {
    trigger(id);
  }
  if (!modelBusy()) {
    refreshNativeWindow();
  }
}

void MainWindow::refreshNativeActions() {
  if (!m_nativeWindow) {
    return;
  }
  QList<mac::NativeMacAction> actions;
  QSet<QAction*> assigned;
  // The commands in the layout's order (mitcad#1951), the others after.
  QHash<QString, int> commandOrder;
  int order = 0;
  for (const QString& id : commandLayout().placedCommands()) {
    commandOrder.insert(id, order++);
  }
  for (const auto& def : m_registry->commands()) {
    if (!commandOrder.contains(def->id)) commandOrder.insert(def->id, order++);
  }
  m_nativeActions.clear();
  // The commands that are a button of their group (Qt's ribbon_<id>, also a
  // split button's default): nothing to pin (mitcad#1084).
  QSet<QString> ownButtons;
  for (const QToolButton* button : m_ribbon->findChildren<QToolButton*>()) {
    if (button->objectName().startsWith(QStringLiteral("ribbon_"))) ownButtons.insert(button->objectName().mid(7));
  }
  const auto append = [this, &actions, &assigned, &commandOrder, &ownButtons](QAction* action, const QString& menu) {
    if (action->isSeparator()) {
      mac::NativeMacAction separator;
      separator.menu = menu;
      separator.separator = true;
      actions.append(separator);
      return;
    }
    if (!action->isVisible()) {
      return;
    }
    if (action->menuRole() == QAction::QuitRole) {
      assigned.insert(action);
      return; // AppKit's Quit action passes through the native close policy.
    }
    mac::NativeMacAction item;
    if (action->objectName().startsWith(QStringLiteral("command_"))) {
      item.id = action->objectName().mid(8);
    } else {
      item.id = action->property("mitcadNativeActionId").toString();
      if (item.id.isEmpty()) {
        const QString key = !action->objectName().isEmpty()
                                ? QStringLiteral("named/") + action->objectName()
                                : action->menu() && !action->menu()->objectName().isEmpty()
                                ? QStringLiteral("menu/") + action->menu()->objectName()
                                : menu + QLatin1Char('/') + menuLabel(action->text());
        item.id = QStringLiteral("native.menu.") + QString::fromLatin1(
            QCryptographicHash::hash(key.toUtf8(), QCryptographicHash::Sha256).toHex());
        // A changing presentation (for example Undo's caption) must not
        // change an action's identity during this process either.
        action->setProperty("mitcadNativeActionId", item.id);
      }
    }
    item.label = menuLabel(action->text());
    item.menu = menu;
    if (action->menu()) item.submenu = QStringLiteral("ribbon.popup.") + item.id;
    const bool fileMenu = menu == QStringLiteral("File") || menu.startsWith(QStringLiteral("File/"));
    item.enabled = action->isEnabled() && !modelBusy() && !(m_session && fileMenu);
    item.checked = action->isChecked();
    item.tooltip = action->toolTip();
    // The ribbon and Sketch Palette share the same coloured CAD artwork,
    // including its palette-dependent light/dark rendering.
    item.icon = action->icon();
    item.iconTemplate = false;
    item.symbol = (item.id == QStringLiteral("edit.undo") || item.id == QStringLiteral("edit.redo"))
                      ? symbolForAction(item.id) : QString();
    item.shortcut = action->shortcut().toString(QKeySequence::PortableText);
    for (const QKeySequence& key : action->shortcuts()) item.shortcuts.append(key.toString(QKeySequence::PortableText));
    if (const CommandDef* def = m_registry->find(item.id)) {
      // Its place: its home in the layout (mitcad#1951).
      const LayoutPlace home = commandLayout().home(def->id);
      item.group = home.group;
      item.workspace = home.tab;
      item.keywords = def->keywords;
      item.toolbarPinned = ownButtons.contains(def->id);
      item.toolbarOrder = commandOrder.value(def->id);
      // Pin to Toolbar as the Qt row menu offers it (mitcad#1084): pinned
      // in its own group, or pinnable unless a button of its group already.
      item.pinnedToToolbar = m_ribbon->pins().isPinned(home.tab, def->id);
      item.pinnable = !item.pinnedToToolbar && !ownButtons.contains(def->id);
      if (!item.workspace.isEmpty()) {
        item.symbol.clear(); // Keep the familiar CAD command drawing.
      }
      item.shortcuts.clear();
      for (const QKeySequence& key : m_registry->effectiveShortcuts(item.id)) {
        item.shortcuts.append(key.toString(QKeySequence::PortableText));
      }
      item.shortcut = item.shortcuts.value(0);
    }
    if (action->menuRole() == QAction::PreferencesRole || action->menuRole() == QAction::AboutRole ||
        action->menuRole() == QAction::AboutQtRole) {
      item.menu = QStringLiteral("MitCad");
    }
    m_nativeActions.insert(item.id, action);
    actions.append(item);
    assigned.insert(action);
  };
  const auto addMenu = [&append](const auto& self, QMenu* menu, const QString& path) -> void {
    for (QAction* action : menu->actions()) {
      if (action->menu()) {
        self(self, action->menu(), path + QLatin1Char('/') + menuLabel(action->text()));
      } else {
        append(action, path);
      }
    }
  };
  for (QAction* top : menuBar()->actions()) {
    if (top->menu()) {
      addMenu(addMenu, top->menu(), menuLabel(top->text()));
    }
  }
  for (const auto& def : m_registry->commands()) {
    QAction* action = m_registry->action(def->id);
    if (action && !assigned.contains(action)) {
      append(action, QString());
    }
  }
  // Read the actual Qt ribbon rather than maintaining an AppKit command list.
  // Menu order, section separators, subgroup defaults and extra filters now
  // have one source in both frontends.
  const auto actionId = [&](QAction* entry) {
    if (!assigned.contains(entry)) append(entry, QString());
    return entry->objectName().startsWith(QStringLiteral("command_"))
               ? entry->objectName().mid(8) : entry->property("mitcadNativeActionId").toString();
  };
  const auto menuItems = [&](const auto& self, QMenu* menu) -> QList<mac::NativeMacMenuItem> {
    QList<mac::NativeMacMenuItem> items;
    // Sort menus (mitcad#3260): the native menus in the order the Qt menus
    // show, from A to Z across separators, their submenus too.
    const QList<QAction*> entries = sortMenus() ? sortedMenuActions(menu->actions()) : menu->actions();
    for (QAction* entry : entries) {
      if (!entry->isVisible()) continue;
      mac::NativeMacMenuItem item;
      item.separator = entry->isSeparator();
      item.title = menuLabel(entry->text());
      item.icon = entry->icon();
      item.submenu = entry->menu() != nullptr;
      if (!item.separator) item.action = actionId(entry);
      if (entry->menu()) item.children = self(self, entry->menu());
      items.append(item);
    }
    return items;
  };
  QList<mac::NativeMacRibbonGroup> groups;
  QStringList workspaces;
  QTabBar* tabs = m_ribbon->tabBar();
  for (int tab = 0; tab < tabs->count(); ++tab) workspaces.append(tabs->tabText(tab).toUpper());
  // Keep the hidden sketch page available before its tab is added.
  // MAKE (mitcad#1049) as SOLID and BUILD: the native toolbar reads its groups here;
  // SURFACE, SHEET PARTS and MANAGE (mitcad#1975) likewise, ASSEMBLY
  // (mitcad#2690) and MESH (mitcad#5250) too.
  // DRAWING and CUT SHEET (mitcad#1008, mitcad#1073): the tab a drawing
  // shows alone while it is open (Ribbon::setDrawingMode).
  for (const QString& workspace :
       {QStringLiteral("SOLID"), QStringLiteral("SURFACE"), QStringLiteral("MESH"), QStringLiteral("SHEET PARTS"),
        QStringLiteral("ASSEMBLY"),
        QStringLiteral("BUILD"),
        QStringLiteral("MAKE_PRINT"), QStringLiteral("MAKE_LASER"), QStringLiteral("MAKE_SAW"), QStringLiteral("MAKE_CNC"), QStringLiteral("MANAGE"), QStringLiteral("SKETCH"),
        QStringLiteral("DRAWING"), QStringLiteral("CUT SHEET")}) {
    for (const QString& name : Ribbon::groups(workspace)) {
      auto* caption = m_ribbon->findChild<QToolButton*>(QStringLiteral("ribbonMenu_") + workspace + QLatin1Char('/') + name);
      if (!caption || !caption->menu()) continue;
      mac::NativeMacRibbonGroup group;
      group.workspace = workspace;
      group.name = name;
      group.title = displayName(name);
      const auto widths = m_ribbon->groupWidths(workspace, name);
      group.fullWidth = widths.first;
      group.collapsedWidth = widths.second;
      for (const int width : m_ribbon->pinnedGroupWidths(workspace, name)) group.pinnedWidths.append(width);
      group.menu = menuItems(menuItems, caption->menu());
      for (QToolButton* button : caption->parentWidget()->findChildren<QToolButton*>()) {
        if (!button->defaultAction() || button->parentWidget()->parentWidget() != caption->parentWidget()) continue;
        // A command the user pinned in the group, after its own buttons
        // (Ribbon::addPinnedButtons, mitcad#1084); one remade by a pin
        // change is out of the row's layout until it is deleted.
        const bool pinnedButton = button->property("mitcadPinId").isValid();
        const QLayout* row = button->parentWidget()->layout();
        if (pinnedButton && row != nullptr && row->indexOf(button) < 0) continue;
        mac::NativeMacRibbonButton item;
        item.pinned = pinnedButton;
        item.action = actionId(button->defaultAction());
        item.width = button->sizeHint().width();
        item.iconSize = button->iconSize().width();
        item.menuOnly = button->popupMode() == QToolButton::InstantPopup;
        if (button->menu()) {
          item.menu = menuItems(menuItems, button->menu());
        }
        group.buttons.append(item);
      }
      // Extras such as Selection Filters use the same native popup as in Qt.
      groups.append(group);
    }
  }
  m_nativeWindow->setActions(actions);
  m_nativeWindow->setRibbon(groups, workspaces, tabs->currentIndex());

  // The quick-access group (mitcad#1113) from the File, Edit, View and
  // Tools menus by the Qt group's rules (QuickAccessGroup): its commands,
  // their tooltips with the native state's reason, and its menu's checks
  // as the Qt group's mirrorMenu offers them.
  QList<QMenu*> quickMenus;
  for (const char* name : {"fileMenu", "editMenu", "viewMenu", "toolsMenu"}) {
    if (auto* menu = menuBar()->findChild<QMenu*>(QLatin1String(name), Qt::FindDirectChildrenOnly)) {
      quickMenus.append(menu);
    }
  }
  mac::NativeMacQuickAccess quick;
  quick.chosen = QuickAccessSettings::load().chosen;
  quick.visible = QuickAccessSettings::loadVisible(); // mitcad#1189
  // In the saved order (mitcad#6694).
  quick.shown = quickAccessItems(quick.chosen, QuickAccessGroup::availableIds(*m_registry, quickMenus), {});
  const auto reason = [this](const QString& id) {
    const CommandDef* def = m_registry->find(id);
    return def != nullptr ? unavailableReason(*def) : QString();
  };
  for (const QString& id : std::as_const(quick.shown)) {
    bool enabled = false;
    for (const auto& item : std::as_const(actions)) {
      if (item.id == id) {
        enabled = item.enabled;
        break;
      }
    }
    quick.tooltips.append(QuickAccessGroup::tooltipOf(*m_registry, id, enabled, reason));
  }
  const auto mirror = [this](const auto& self, const QMenu* menu) -> QList<mac::NativeMacMenuItem> {
    QList<mac::NativeMacMenuItem> entries;
    for (const QAction* entry : menu->actions()) {
      if (entry->isSeparator() || !entry->isVisible()) continue;
      mac::NativeMacMenuItem item;
      item.title = quickAccessLabel(entry->text());
      if (const QMenu* submenu = entry->menu()) {
        item.submenu = true;
        item.children = self(self, submenu);
        if (!item.children.isEmpty()) entries.append(item);
        continue;
      }
      const QString name = entry->objectName();
      item.action = name.startsWith(QStringLiteral("command_")) ? name.mid(8) : QString();
      if (!item.action.isEmpty() && m_registry->find(item.action) != nullptr) entries.append(item);
    }
    return entries;
  };
  for (const QMenu* menu : std::as_const(quickMenus)) {
    mac::NativeMacMenuItem top;
    top.title = quickAccessLabel(menu->title());
    top.submenu = true;
    top.children = mirror(mirror, menu);
    if (!top.children.isEmpty()) quick.menus.append(top);
  }
  m_nativeWindow->setQuickAccess(quick);
}

void MainWindow::refreshNativeWindow() {
  if (!m_nativeWindow || modelBusy()) {
    return;
  }
  const auto* failed = m_controller->failures();
  const auto* warned = m_controller->warnings();
  m_nativeWindow->setBrowserIssues(failed->isHidden() ? QString() : failed->text(), failed->toolTip(),
                                  warned->isHidden() ? QString() : warned->text(), warned->toolTip());
  ConfigurationBar* configuration = m_controller->configurationBar();
  if (configuration != nullptr && !configuration->isHidden()) {
    // Its own card between Projects and Browser (mitcad#1020); each option
    // is one row, its caption, field and slider side by side, as in Qt.
    if (!m_nativeConfigurationForm) m_nativeConfigurationForm = createNativeWidgetView(configuration);
    else m_nativeConfigurationForm->refresh();
    m_nativeWindow->setConfigurationView(m_nativeConfigurationForm ? m_nativeConfigurationForm->nativeView() : nullptr);
  } else {
    m_nativeWindow->setConfigurationView(nullptr);
  }
  refreshNativeActions();
  m_nativeWindow->setDocument(documentName(), m_filePath, isModified());
  m_nativeWindow->setSketchMode(m_sketch->isActive());
  m_nativeWindow->setHistoryFilter(m_controller->timeline()->filterLabel(),
                                 m_controller->timeline()->hidesFeatures());
  const bool canRename = canChangeModel();
  const bool canToggleVisibility = canChangeModel(true);
  if (m_nativeSnapshotKey != m_snapshot.key || m_nativeNodes.isEmpty() || m_nativeCanRename != canRename ||
      m_nativeCanToggleVisibility != canToggleVisibility) {
    QList<mac::NativeMacTreeItem> rows;
    m_nativeNodes.clear();
    for (const auto& row : m_controller->browser()->presentationRows()) {
      mac::NativeMacTreeItem item;
      item.id = row.key;
      item.parentId = row.parent;
      item.title = row.node.shownName();
      item.detail = row.tooltip;
      item.symbol = symbolForNode(row.node);
      item.icon = row.icon;
      item.expanded = row.expanded;
      item.hasActivation = row.hasActivation;
      item.active = row.active;
      item.kind = row.node.isFolder() ? QStringLiteral("folder") : QString::number(static_cast<int>(row.node.type));
      item.editable = canRename && (row.node.type == BrowserNode::Type::Body || row.node.type == BrowserNode::Type::Sketch ||
                                   row.node.type == BrowserNode::Type::Component || row.node.type == BrowserNode::Type::Datum ||
                                   row.node.type == BrowserNode::Type::Analysis || row.node.type == BrowserNode::Type::Joint ||
                                   row.node.type == BrowserNode::Type::Feature ||
                                   row.node.type == BrowserNode::Type::Drawing ||
                                   row.node.type == BrowserNode::Type::ImageReference ||
                                   row.node.type == BrowserNode::Type::Decal ||
                                   (row.node.type == BrowserNode::Type::NamedView && row.node.uid.startsWith(QStringLiteral("named:"))));
      item.clickShows = row.node.type == BrowserNode::Type::NamedView; // mitcad#5677
      item.editTitle = row.node.editName; // mitcad#2692
      item.hasVisibility = row.node.hasEye;
      // Bodies, sketches, construction and components in every mode (mitcad#295),
      // kept analyses and image references too (mitcad#1263).
      item.canToggleVisibility =
          row.node.hasEye && (canToggleVisibility || BrowserController::visibilityInEveryMode(row.node));
      // What the view shows: off while Isolate leaves the row out (mitcad#1700).
      item.visible = row.node.hasEye ? row.eyeOn : row.node.visible;
      item.checked = item.visible;
      item.bindings = row.bindings;
      item.tone = row.tone; // mitcad#1079
      item.eyeTip = row.eyeTip;
      item.eyeBound = row.eyeBound;
      item.makeTip = row.makeTip;         // mitcad#1049
      item.linkTip = row.linkTip;         // mitcad#3288
      item.transparent = row.transparent; // mitcad#1093
      rows.append(item);
      m_nativeNodes.insert(row.key, row.node);
    }
    m_nativeWindow->setModelItems(rows);
    QList<mac::NativeMacHistoryItem> history;
    const QSet<QString> filtered = m_controller->timeline()->filteredFeatures();
    // The features and the entries of made and copied components between
    // them (mitcad#6671), as the shared timeline's items.
    const auto items = m_snapshot.timelineItems();
    for (const auto& feature : items) {
      mac::NativeMacHistoryItem item;
      item.id = feature.uid;
      item.title = feature.shownName();
      QStringList detail = {feature.shownName(), feature.type};
      if (!feature.error.isEmpty()) detail.append(feature.error);
      if (feature.suppressed) detail.append(tr("Suppressed"));
      else if (feature.isEntry() ? feature.status == QStringLiteral("rolled_back")
                                 : feature.index >= m_snapshot.marker || feature.status == QStringLiteral("rolled_back")) {
        detail.append(tr("Rolled back"));
      } else if (feature.status == QStringLiteral("pending")) {
        detail.append(tr("Pending"));
      }
      item.detail = detail.join(QLatin1Char('\n'));
      item.symbol = feature.isSketch() ? QStringLiteral("pencil.and.outline") : QStringLiteral("cube");
      item.icon = themeIcon(featureIcon(feature.type));
      item.status = feature.status;
      item.noted = feature.noted();
      item.suppressed = feature.suppressed;
      item.filtered = filtered.contains(feature.uid);
      item.bindings = feature.suppressedWhen.isEmpty() ? 0 : 1;
      history.append(item);
    }
    // Their timeline groups as the shared timeline shows them (mitcad#1077).
    for (const TimelineWidget::ShownGroup& group : m_controller->timeline()->shownGroups()) {
      const auto at = [&history](const QString& uid) {
        return std::find_if(history.begin(), history.end(), [&uid](const auto& item) { return item.id == uid; });
      };
      const auto first = at(group.first);
      const auto last = at(group.last);
      if (first == history.end() || last == history.end() || last < first) continue;
      for (auto item = first; item <= last; ++item) {
        if (item->filtered) continue;
        item->group = group.name;
        item->groupFirst = group.first;
        item->groupCollapsed = group.collapsed;
      }
    }
    m_nativeWindow->setHistory(history, m_snapshot.markerPlace());
    m_nativeSnapshotKey = m_snapshot.key;
    m_nativeCanRename = canRename;
    m_nativeCanToggleVisibility = canToggleVisibility;
  }
  m_nativeWindow->setSelection(m_controller->browser()->selectedPresentationKeys());
  QStringList historySelected = m_controller->timeline()->selectedFeatures();
  if (const QString entry = m_controller->timeline()->selectedEntry(); !entry.isEmpty()) {
    historySelected = QStringList{entry}; // mitcad#6671
  }
  m_nativeWindow->setHistorySelection(historySelected);
  refreshNativeInspector();
  refreshNativeProjects();
}

void MainWindow::refreshNativeProjects() {
  if (!m_nativeWindow || !m_projectsPanel) return;
  if (!m_nativeProjectsForm) m_nativeProjectsForm = createNativeWidgetView(m_projectsPanel);
  else m_nativeProjectsForm->refresh();
  m_nativeWindow->setProjectsView(m_nativeProjectsForm ? m_nativeProjectsForm->nativeView() : nullptr,
                                 m_nativeProjectsShown);
}

void MainWindow::refreshNativeInspector() {
  if (m_nativeForm || !m_nativeWindow) {
    return;
  }
  QWidget* page = m_mode == Mode::Sketch ? static_cast<QWidget*>(m_palette) : m_idlePage;
  m_nativeWindow->showInspector(m_mode == Mode::Sketch || !m_selection.isEmpty() ||
                                (m_mode == Mode::Idle && m_autoselect->available()));
  if (m_nativeIdlePage != page || !m_nativeIdleForm) {
    m_nativeIdleForm = createNativeWidgetView(page);
    m_nativeIdlePage = page;
  } else {
    m_nativeIdleForm->refresh();
  }
  void* footer = nullptr;
  if (m_mode == Mode::Sketch && m_nativeSketchFooter) {
    if (!m_nativeSketchFooterForm) {
      m_nativeSketchFooterForm = createNativeWidgetView(m_nativeSketchFooter);
    } else {
      m_nativeSketchFooterForm->refresh();
    }
    if (m_nativeSketchFooterForm) footer = m_nativeSketchFooterForm->nativeView();
  }
  m_nativeWindow->setInspectorView(m_nativeIdleForm ? m_nativeIdleForm->nativeView() : nullptr, footer);
}

bool MainWindow::requestNativeClose() {
  if (m_session) {
    if (!m_nativeClosingCommand) {
      m_nativeClosingCommand = true;
      deferForNativeCommand([this] { m_nativeWindow->close(); });
    }
    return false;
  }
  QCloseEvent event;
  closeEvent(&event);
  return event.isAccepted();
}

bool MainWindow::modelCommandAsync(const QJsonObject& request, QObject* context, AsyncCompletion completion) {
  if (!m_nativeUi) {
    return false;
  }
  const QString name = request.value(QStringLiteral("cmd")).toString();
  // Native jobs bypass command(), so apply the same edit-lock policy
  // before giving the worker access to the document. A refusal completes
  // asynchronously rather than looking like a busy job to its caller.
  if (keepsNoChange() && !m_writeAnyway && !readOnlyModelCommand(name)) {
    const QString error = keepsNoChangeReason(); // read-only, or the Mode Play (mitcad#5279)
    m_lastError = error;
    m_lastCancelled = false;
    qInfo().noquote() << QStringLiteral("Read-only: refused %1").arg(name);
    QTimer::singleShot(0, context ? context : this, [error, completion = std::move(completion)] {
      completion({{}, error, false});
    });
    return true;
  }
  if (m_reports) {
    m_reports->noteAction(QStringLiteral("model ") + name);
  }
  QElapsedTimer clock;
  clock.start();
  return m_documentSession->commandAsync(request, context, [this, clock, name, completion = std::move(completion)](
                                                               const DocumentSession::AsyncResult& result) {
    if (result.succeeded()) {
      reportRecompute(result.answer, static_cast<double>(clock.nsecsElapsed()) / 1.0e6);
      notePlacement(result.answer);
      noteKeptParameters(result.answer); // own parameters kept as user parameters (mitcad#1536)
      noteShownParents(name, result.answer); // hidden parents shown with what it added (mitcad#1995)
      noteRemarks(name, result.answer);      // what the feature's panel pointed out (mitcad#2810)
      noteLinkMessages(name, result.answer); // own values a design linked with options lost (mitcad#4253)
      noteInserted(name, result.answer);     // its rows come in folded (mitcad#5418)
      m_activity->work();
    } else if (result.cancelled) {
      showHint(tr("Computation canceled."));
      qInfo().noquote() << QStringLiteral("Command %1 cancelled").arg(name);
    }
    completion({result.answer, result.error, result.cancelled});
  });
}

bool MainWindow::modelInspectionAsync(const QString& name, QObject* context, InspectionTask task,
                                     InspectionCompletion completion) {
  if (!m_nativeUi) {
    return false;
  }
  return m_documentSession->inspectionAsync(name, context, std::move(task),
      [completion = std::move(completion)](const Inspection& inspection,
                                          const DocumentSession::AsyncResult& result) {
        completion(inspection, {result.answer, result.error, result.cancelled});
      });
}

} // namespace mitcad
