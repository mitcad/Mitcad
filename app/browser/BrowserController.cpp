// SPDX-License-Identifier: MIT
#include "BrowserController.hpp"
#include "framework/BusyTurns.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <iterator>
#include <optional>
#include <tuple>
#include <utility>
#include <vector>

#include <limits>

#include <QClipboard>
#include <QColor>
#include <QColorDialog>
#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QElapsedTimer>
#include <QEvent>
#include <QFileInfo>
#include <QFormLayout>
#include <QGuiApplication>
#include <QHash>
#include <QInputDialog>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineEdit>
#include <QMap>
#include <QMenu>
#include <QMessageBox>
#include <QMimeData>
#include <QPair>
#include <QPointer>
#include <QPushButton>
#include <QScopeGuard>
#include <QSet>
#include <QToolButton>
#include <QUuid>
#include <QWidget>
#include <QtLogging>

#include "BrowserOrder.hpp"
#include "BrowserPreferences.hpp"
#include "../view/ComponentColorsPreference.hpp"
#include "../view/OriginPlaneNames.hpp"
#include "BrowserNotebook.hpp"
#include "BrowserVariants.hpp"
#include "ComponentColors.hpp"
#include "ComponentOrigin.hpp"
#include "ConvertToFeatures.hpp"
#include "DependenciesDialog.hpp"
#include "DependencyRows.hpp"
#include "DiscardHistory.hpp"
#include "RecognizeThreads.hpp"
#include "JointEyes.hpp"
#include "IsolationTargets.hpp"
#include "../framework/DesignWindows.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FormulaEditor.hpp"
#include "../framework/ParameterField.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/JointHighlight.hpp"
#include "../framework/MenuSort.hpp"
#include "../framework/MoveOccurrenceDialog.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/Unfinished.hpp"
#include "../framework/UserText.hpp"
#include "../build/PurchasedItemDialog.hpp"
#include "../commands/BoardSwitchCommands.hpp"
#include "../commands/BuildMountCommand.hpp"
#include "../commands/SheetRulesCopy.hpp"
#include "../commands/SurfaceAnalysis.hpp"
#include "../files/FileDialogs.hpp"
#include "../files/Libraries.hpp"
#include "../files/LibraryDialogs.hpp"
#include "../cam/CamManualCode.hpp"
#include "../cam/CamPatterns.hpp"
#include "../library/KeptThreads.hpp"
#include "../library/PartOptions.hpp"
#include "../print/MaterialTargets.hpp"
#include "../simulate/FlowStudy.hpp"
#include "../sketch/ProjectionIcons.hpp"
#include "DocumentHost.hpp"
#include "AppearanceDialog.hpp"
#include "Bindings.hpp"
#include "BindingsCard.hpp"
#include "ConfigurationBindingsPage.hpp"
#include "ConfigurationBar.hpp"
#include "FavoriteParametersCard.hpp"
#include "ConfigurationsDialog.hpp"
#include "DesignPropertiesDialog.hpp"
#include "OptimizeDesignDialog.hpp"
#include "UnitsDialog.hpp"
#include "FeatureStatus.hpp"
#include "FindDialog.hpp"
#include "ParametersDialog.hpp"
#include "PolicyDialog.hpp"
#include "ReorientDialog.hpp"
#include "ReplaceComponentDialog.hpp"
#include "SelectionSets.hpp"
#include "TimelineWidget.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

QJsonObject browserCommand(const char* name, QJsonObject fields = {}) {
  fields.insert(QStringLiteral("cmd"), QString::fromLatin1(name));
  return fields;
}

// The system clipboard's format of copied bodies (mitcad#4094): the
// `copy_bodies` answer with the design (DocumentHost::designId) and the
// copy (an id of its own) it came from.
QString bodiesMime() { return QStringLiteral("application/x-mitcad-bodies"); }

// That of components copied with their history (mitcad#8101), beside it so
// that a menu that opens does not read a whole design: `copied`, the
// `copy_components` answer, or `refused`, why they cannot be copied so.
QString componentsMime() { return QStringLiteral("application/x-mitcad-components"); }

// A context menu whose entries are logged ("Context menu: A | B") for the
// UI tests, which choose entries by their place; those that cannot be
// chosen also as "Context menu disabled: B". One with a name (the
// browser's and the timeline's context menus, "browser menu", "timeline
// menu") shows sorted while Preferences > General > Sort menus
// alphabetically is on (mitcad#3498, execMenu's sorted copy), logged
// "Menu sorted <name>: …"; the entries logged here stay in the order they
// were added. One without (the warnings badge's list of features) keeps
// its order.
//
// An entry chosen while a job computes the model (a command run while the
// menu was open: its job waits in an event loop of its own, in which the
// menu's choice can come) waits for the job and runs once the model is
// idle (mitcad#5106): the entries read the document, which the UI thread
// may not do meanwhile (MainWindow::idleDocument). Logged "Menu entry
// <text> waits until the model is idle", then "... goes on: the model is
// idle"; dropped when `context` is gone by then.
class Menu {
public:
  Menu(DocumentHost& host, QObject* context, QWidget* parent, const QString& name = QString())
      : m_host(host), m_context(context), m_menu(parent) {
    if (!name.isEmpty()) {
      m_menu.setObjectName(name);
      setMenuSortable(&m_menu);
    }
  }

  // The keys of the entry added last, shown beside it (C2: Ctrl+C, Ctrl+V);
  // the Browser takes the keys themselves. Logged as "Context menu keys:
  // Copy Ctrl+C | Paste Ctrl+V" as the menu opens (mitcad#6585).
  void keysOfLast(const QKeySequence& keys) {
    if (!m_menu.actions().isEmpty()) {
      QAction* action = m_menu.actions().last();
      action->setShortcut(keys);
      action->setShortcutContext(Qt::WidgetShortcut);
      action->setShortcutVisibleInContextMenu(true);
      m_keys << QStringLiteral("%1 %2").arg(action->text(), keys.toString(QKeySequence::PortableText));
    }
  }

  // The entries with this icon are left out, unlogged (mitcad#2219: a
  // selection set's member row has none of its item's Delete entries).
  void leaveOut(const QString& icon) { m_leftOut << icon; }

  void add(const QString& icon, const QString& text, std::function<void()> call) {
    if (m_leftOut.contains(icon)) {
      return;
    }
    QAction* action = m_menu.addAction(themeIcon(icon), text);
    QObject::connect(action, &QAction::triggered, &m_menu, waiting(text, std::move(call)));
    m_entries << text;
  }
  // An entry that cannot be chosen while `blocked` says why (its tooltip).
  void add(const QString& icon, const QString& text, std::function<void()> call, const QString& blocked) {
    if (m_leftOut.contains(icon)) {
      return;
    }
    QAction* action = m_menu.addAction(themeIcon(icon), text);
    QObject::connect(action, &QAction::triggered, &m_menu, waiting(text, std::move(call)));
    m_entries << text;
    if (!blocked.isEmpty()) {
      action->setEnabled(false);
      action->setToolTip(blocked);
      m_menu.setToolTipsVisible(true);
      m_disabled << text;
    }
  }
  // An entry with a tooltip that says what it leaves out (mitcad#863).
  void addWithTip(const QString& icon, const QString& text, std::function<void()> call, const QString& tip) {
    if (m_leftOut.contains(icon)) {
      return;
    }
    QAction* action = m_menu.addAction(themeIcon(icon), text);
    QObject::connect(action, &QAction::triggered, &m_menu, waiting(text, std::move(call)));
    m_entries << text;
    if (!tip.isEmpty()) {
      action->setToolTip(tip);
      m_menu.setToolTipsVisible(true);
    }
  }
  // An entry for a property that can follow an expression: while it does
  // (`bound`), an fx mark on its icon and after its text ("Appearance…
  // fx", mitcad#861), logged "Context menu fx: Appearance…"; the entry is
  // logged by its text alone either way.
  void addBound(const QString& icon, const QString& text, std::function<void()> call, bool bound) {
    if (m_leftOut.contains(icon)) {
      return;
    }
    QAction* action = m_menu.addAction(bound ? boundIcon(themeIcon(icon)) : themeIcon(icon),
                                       bound ? text + QStringLiteral("\tfx") : text);
    QObject::connect(action, &QAction::triggered, &m_menu, waiting(text, std::move(call)));
    m_entries << text;
    if (bound) {
      m_bound << text;
    }
  }
  // A checkable entry (mitcad#1093: Transparent), logged by its text, and
  // while checked also as "Context menu checked: Transparent".
  void addCheckable(const QString& text, bool checked, std::function<void()> call) {
    QAction* action = m_menu.addAction(text);
    action->setCheckable(true);
    action->setChecked(checked);
    QObject::connect(action, &QAction::triggered, &m_menu, waiting(text, std::move(call)));
    m_entries << text;
    if (checked) {
      m_checked << text;
    }
  }
  // A submenu (Material ▸, mitcad#1046), made with widget() as its parent,
  // logged by `text`; `bound` marks it as addBound does.
  void addSubmenu(QMenu* submenu, const QString& text, bool bound = false) {
    m_menu.addMenu(submenu);
    m_entries << text;
    if (bound) {
      m_bound << text;
    }
  }
  // An entry of addGroup's submenu: a plain one (add's), or a checkable one
  // (addCheckable's, without an icon). `blocked`, set after it is made: a
  // plain one that cannot be chosen now, and why (its tooltip).
  struct GroupEntry {
    GroupEntry(QString icon_, QString text_, std::function<void()> call_, bool checkable_ = false,
               bool checked_ = false)
        : icon(std::move(icon_)), text(std::move(text_)), call(std::move(call_)), checkable(checkable_),
          checked(checked_) {}
    QString icon;
    QString text;
    std::function<void()> call;
    bool checkable;
    bool checked;
    QString blocked;
  };
  // Rarer entries of a long menu as one submenu (mitcad#5601: Pose ▸,
  // Sketches ▸; mitcad#5640: a linked component's Link ▸; mitcad#7392: a
  // component's Order ▸ and In the View ▸; W-864: its Save As ▸; so that a component's row menu
  // fits on a 1080 px screen;
  // docs/ui-conventions.md, "Context menus"), made with widget() as its
  // parent and logged as one entry `text`; its entries run as add()'s do,
  // and are logged as "Context menu <text>: A | B" (a checked one also as
  // "Context menu checked: <entry>") as the menu opens. One entry alone is
  // an entry of the menu itself, as add() or addCheckable() adds it.
  void addGroup(const QString& text, const std::vector<GroupEntry>& entries) {
    std::vector<GroupEntry> shown;
    for (const GroupEntry& entry : entries) {
      if (entry.checkable || !m_leftOut.contains(entry.icon)) {
        shown.push_back(entry);
      }
    }
    if (shown.size() == 1) {
      const GroupEntry& entry = shown.front();
      if (entry.checkable) {
        addCheckable(entry.text, entry.checked, entry.call);
      } else {
        add(entry.icon, entry.text, entry.call, entry.blocked);
      }
      return;
    }
    if (shown.empty()) {
      return;
    }
    auto* submenu = new QMenu(text, &m_menu);
    QStringList names;
    for (const GroupEntry& entry : shown) {
      QAction* action =
          entry.checkable ? submenu->addAction(entry.text) : submenu->addAction(themeIcon(entry.icon), entry.text);
      if (entry.checkable) {
        action->setCheckable(true);
        action->setChecked(entry.checked);
        if (entry.checked) {
          m_checked << entry.text;
        }
      }
      if (!entry.blocked.isEmpty()) {
        action->setEnabled(false);
        action->setToolTip(entry.blocked);
        submenu->setToolTipsVisible(true);
        m_disabled << entry.text;
      }
      QObject::connect(action, &QAction::triggered, submenu, waiting(entry.text, entry.call));
      names << entry.text;
    }
    m_menu.addMenu(submenu);
    m_entries << text;
    m_groups << QStringLiteral("Context menu %1: %2").arg(text, names.join(QStringLiteral(" | ")));
  }
  QWidget* widget() { return &m_menu; }
  // Called when the menu closes (mitcad#3262), dismissed or with an entry
  // chosen, before the entry runs.
  void onHide(std::function<void()> call) { QObject::connect(&m_menu, &QMenu::aboutToHide, &m_menu, std::move(call)); }
  void separator() { m_menu.addSeparator(); }
  bool isEmpty() const { return m_entries.isEmpty(); }
  // False when the menu closed with its design (mitcad#3341): the caller
  // then leaves the browser alone, which may be gone.
  bool exec(const QPoint& at) {
    if (!m_bound.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Context menu fx: %1").arg(m_bound.join(QStringLiteral(" | ")));
    }
    if (!m_checked.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Context menu checked: %1").arg(m_checked.join(QStringLiteral(" | ")));
    }
    // The entries that cannot be chosen, just before the menu's line: the
    // arrow keys pass over them in Windows' menus, so the UI tests that
    // choose an entry by its place count them out (Ui-MenuSkipped).
    if (!m_disabled.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Context menu disabled: %1").arg(m_disabled.join(QStringLiteral(" | ")));
    }
    if (!m_keys.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Context menu keys: %1").arg(m_keys.join(QStringLiteral(" | ")));
    }
    // addGroup's submenus, before the menu's own line, which the tests wait for.
    for (const QString& group : std::as_const(m_groups)) {
      qDebug().noquote() << group;
    }
    qDebug().noquote() << QStringLiteral("Context menu: %1").arg(m_entries.join(QStringLiteral(" | ")));
    execMenu(&m_menu, at);
    return !menuReleased(&m_menu);
  }

private:
  // `call` as the entry runs it: now while no job computes the model, else
  // once none does (mitcad#5106).
  std::function<void()> waiting(const QString& text, std::function<void()> call) {
    return [host = &m_host, context = m_context, text, call = std::move(call)] {
      if (!host->modelBusy()) {
        call();
        return;
      }
      qInfo().noquote() << QStringLiteral("Menu entry %1 waits until the model is idle").arg(text);
      host->whenIdle(context, [text, call] {
        qInfo().noquote() << QStringLiteral("Menu entry %1 goes on: the model is idle").arg(text);
        call();
      });
    };
  }

  DocumentHost& m_host;
  QObject* m_context;
  QMenu m_menu;
  QStringList m_leftOut;
  QStringList m_entries;
  QStringList m_bound;
  QStringList m_checked;
  QStringList m_disabled;
  QStringList m_groups; // addGroup's log lines
  QStringList m_keys;   // keysOfLast's entries with their keys
};

// Show Warning History at the end of a Browser or Timeline context menu
// while Preferences › Display › Warnings at cursor is on (mitcad#4510): the
// warning history at the right click's point `at`, in the window of
// `invoker` (the Browser, the Timeline; a detached one's own). `text` is
// the entry's label.
void addWarningHistory(Menu& menu, DocumentHost& host, const QPoint& at, QWidget* invoker, const QString& text) {
  if (!host.warningHistoryOffered()) {
    return;
  }
  menu.separator();
  const QPointer<QWidget> where(invoker);
  menu.add(QStringLiteral("version-history"), text,
           [&host, at, where] { host.openWarningHistory(at, where.data()); });
}

// The targets of Transparent (mitcad#1093): the bodies (uids) of the faces,
// edges, vertices and bodies, and the occurrences (paths) of the
// components other than the root, each once.
struct TransparentTargets {
  QStringList bodies;
  QStringList occurrences;
  bool isEmpty() const { return bodies.isEmpty() && occurrences.isEmpty(); }
};
TransparentTargets transparentTargets(const Selection& items) {
  TransparentTargets targets;
  for (const SelectionItem& item : items) {
    const bool onBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                        item.kind == SelectKind::Vertex || item.kind == SelectKind::Body;
    if (onBody && !item.owner.isEmpty() && !targets.bodies.contains(item.owner)) {
      targets.bodies << item.owner;
    } else if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() &&
               !targets.occurrences.contains(item.occurrence)) {
      targets.occurrences << item.occurrence;
    }
  }
  return targets;
}

// The targets of the view's Selectable (mitcad#3292): each body of the
// faces, edges, vertices and bodies in the occurrence that places it there
// (as a body row's Selectable, mitcad#3244), and the occurrences (paths) of
// the components other than the root, each once.
struct SelectableTargets {
  QVector<QPair<QString, QString>> bodies; // body uid, occurrence path
  QStringList occurrences;
  bool isEmpty() const { return bodies.isEmpty() && occurrences.isEmpty(); }
};
SelectableTargets selectableTargets(const Selection& items) {
  SelectableTargets targets;
  for (const SelectionItem& item : items) {
    const bool onBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                        item.kind == SelectKind::Vertex || item.kind == SelectKind::Body;
    const QPair<QString, QString> body{item.owner, item.occurrence};
    if (onBody && !item.owner.isEmpty() && !targets.bodies.contains(body)) {
      targets.bodies << body;
    } else if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() &&
               !targets.occurrences.contains(item.occurrence)) {
      targets.occurrences << item.occurrence;
    }
  }
  return targets;
}

const QStringList kLengthUnits = {QStringLiteral("mm"), QStringLiteral("cm"), QStringLiteral("m"),
                                  QStringLiteral("in"), QStringLiteral("ft")};

// How many occurrences in the tree place the component.
int occurrencesOf(const QVector<DocumentSnapshot::Occurrence>& level, const QString& component) {
  int count = 0;
  for (const DocumentSnapshot::Occurrence& o : level) {
    count += (o.component == component ? 1 : 0) + occurrencesOf(o.children, component);
  }
  return count;
}

// The model's set_isolation of a list, as MainWindow::setIsolation writes
// it (mitcad#1700).
QJsonObject isolationCommand(const Selection& items) {
  QJsonArray isolated;
  for (const SelectionItem& item : items) {
    QJsonObject entry;
    if (item.kind == SelectKind::Body) {
      entry.insert(QStringLiteral("body"), item.owner);
    }
    if (!item.occurrence.isEmpty()) {
      entry.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    isolated.append(entry);
  }
  return browserCommand("set_isolation", {{QStringLiteral("items"), isolated}});
}

// Whether an entry of the isolation is a body's or an occurrence's row's
// own item.
bool isolationEntryOf(const SelectionItem& entry, const BrowserNode& node) {
  if (node.type == BrowserNode::Type::Body) {
    return entry.kind == SelectKind::Body && entry.owner == node.uid && entry.occurrence == node.occurrence;
  }
  return node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty() &&
         entry.kind == SelectKind::Component && entry.occurrence == node.occurrence;
}

// Whether an isolation shows a body's or an occurrence's row.
bool isolationShowsRow(const Selection& isolation, const BrowserNode& node) {
  return node.type == BrowserNode::Type::Body
             ? DocumentSnapshot::isolationShows(isolation, node.uid, node.occurrence)
             : DocumentSnapshot::isolationReaches(isolation, node.occurrence);
}

} // namespace

template <typename Sender, typename... Args>
void BrowserController::follow(Sender* sender, void (Sender::*signal)(Args...),
                               void (BrowserController::*slot)(Args...), bool dropWhenBusy) {
  connect(
      sender, signal, this,
      [this, slot, dropWhenBusy](Args... args) {
        if (!m_host.modelBusy()) {
          (this->*slot)(args...);
        } else if (!dropWhenBusy) {
          m_host.whenIdle(this, [this, slot, args...] { (this->*slot)(args...); });
        }
      },
      Qt::QueuedConnection);
}

template <typename Sender, typename... Args>
void BrowserController::followInOrder(Sender* sender, void (Sender::*signal)(Args...),
                                      void (BrowserController::*slot)(Args...)) {
  connect(
      sender, signal, this,
      [this, slot](Args... args) { m_eyeCalls.call([this, slot, args...] { (this->*slot)(args...); }); },
      Qt::QueuedConnection);
}

BrowserController::BrowserController(DocumentHost& host, QWidget* window)
    : QObject(window), m_host(host), m_window(window),
      m_eyeCalls([this] { return m_host.modelBusy(); },
                 [this](eye_swipe::InOrder::Call call) { m_host.whenIdle(this, std::move(call)); }) {
  m_browser = new BrowserPanel(window);
  // The Configuration bar (mitcad#807): hidden while the design has no
  // options. A panel of its own (mitcad#1020): the main window moves it
  // into its card or dock; until then (and in the AppKit frontend, which
  // presents it natively) it is a hidden child of the browser, never a
  // window of its own.
  m_configurationBar = new ConfigurationBar(host, m_browser);
  // The Favorite Parameters card's content (mitcad#2203): a hidden child of
  // the browser until the main window puts it into its card or dock.
  m_favoriteParameters = new FavoriteParametersCard(host, m_browser);
  m_favoriteParameters->hide();
  // Show used sketches under their features (mitcad#1699): as Preferences
  // has it, and every window's rows rebuilt at once when it changes.
  m_browser->setConsumeSketches(browserConsumeSketches());
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::consumeSketchesChanged, this,
          [this](bool on) {
            m_browser->setConsumeSketches(on);
            if (m_shown) {
              m_browser->rebuild(m_snapshot, m_originShown);
            }
          });
  // The Activate radio button's and the Show eye's places (mitcad#2223):
  // as Preferences has them, and every window's rows laid out again at once.
  m_browser->setControlPlaces(browserActivatePlace(), browserEyePlace());
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::controlPlacesChanged, this,
          [this] { m_browser->setControlPlaces(browserActivatePlace(), browserEyePlace()); });
  // The rows' spacing (mitcad#2513): as Preferences has it, and every
  // window's rows laid out again at once when it changes.
  m_browser->setRowSpacing(browserRowSpacing());
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::rowSpacingChanged, this,
          [this] { m_browser->setRowSpacing(browserRowSpacing()); });
  // The active component's highlight (mitcad#2618): as Preferences has it,
  // and every window's rows painted again at once when it changes.
  m_browser->setHighlightActive(browserHighlightActive());
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::highlightActiveChanged, this,
          [this] { m_browser->setHighlightActive(browserHighlightActive()); });
  // The design policy's badges (mitcad#4042): as Preferences has them, and
  // every change at once.
  m_browser->setShowDesignPolicy(browserShowDesignPolicy());
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::showDesignPolicyChanged, this,
          [this] { m_browser->setShowDesignPolicy(browserShowDesignPolicy()); });
  // The feature rows' sketch buttons, their click (mitcad#3199) and their
  // Show eyes (mitcad#7398): as Preferences has them, and every window's rows
  // laid out again at once when they change.
  const auto applySketchButtons = [this] {
    m_browser->setSketchButtons(browserSketchButtons(), browserSketchButtonClick());
    m_browser->setSketchEyes(browserSketchButtonEyes());
  };
  applySketchButtons();
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::sketchButtonsChanged, this,
          applySketchButtons);
  // A linked component's row (mitcad#3617): the control in its Activate
  // radio button's place, as Preferences › Assembly has it, and every
  // window's rows built again at once when that changes.
  m_browser->setLinkedRows([this](const QString& component) { return linkedRowControl(component); });
  connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::linkedRowEditChanged, this, [this] {
    if (m_shown) {
      m_browser->rebuild(m_snapshot, m_originShown);
    }
  });
  m_timeline = new TimelineWidget(host.model(), window);
  // The component colour palette (mitcad#3134, Preferences › Display ›
  // Component colors): every window's bars, bands, History list and search
  // results in the new palette at once.
  connect(&ComponentColorsNotifier::instance(), &ComponentColorsNotifier::changed, this, [this] {
    m_browser->refreshComponentColors();
    m_timeline->refreshComponentColors();
  });
  // The origin planes' names (mitcad#3284, Preferences › Display › Origin
  // planes): every window's Origin rows named anew at once.
  connect(&OriginPlaneNamesNotifier::instance(), &OriginPlaneNamesNotifier::changed, this, [this] {
    if (m_shown) {
      m_browser->rebuild(m_snapshot, m_originShown);
    }
  });
  m_failures = new QToolButton(window);
  m_failures->setObjectName(QStringLiteral("failuresBadge"));
  m_failures->setFocusPolicy(Qt::NoFocus);
  m_failures->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  // The timeline's badges (mitcad#961): a red circle, an amber triangle.
  m_failures->setIcon(featureStateIcon(FeatureState::Failed));
  // A red capsule with white text, readable on any background (mitcad#961).
  m_failures->setAutoRaise(false);
  m_failures->setStyleSheet(issueBadgeStyle(FeatureState::Failed));
  m_failures->setProperty(kSemanticTextToneProperty, QStringLiteral("error"));
  m_failures->hide();
  // Features with warnings, the import's among them (mitcad#170): yellow.
  m_warnings = new QToolButton(window);
  m_warnings->setObjectName(QStringLiteral("warningsBadge"));
  m_warnings->setFocusPolicy(Qt::NoFocus);
  m_warnings->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  m_warnings->setIcon(featureStateIcon(FeatureState::Warning));
  m_warnings->setAutoRaise(false);
  m_warnings->setStyleSheet(issueBadgeStyle(FeatureState::Warning));
  m_warnings->setProperty(kSemanticTextToneProperty, QStringLiteral("warning"));
  m_warnings->hide();
  // The magnifier on the browser's title row (mitcad#350): Find in Design.
  m_findButton = new QToolButton(window);
  m_findButton->setObjectName(QStringLiteral("findInDesignButton"));
  m_findButton->setAutoRaise(true);
  m_findButton->setFocusPolicy(Qt::NoFocus);
  m_findButton->setIcon(themeIcon(QStringLiteral("search")));
  m_findButton->setToolTip(tr("Find in Design: components and bodies by name"));
  m_findButton->installEventFilter(this);
  connect(m_findButton, &QToolButton::clicked, this, &BrowserController::openFind);

  follow(m_browser, &BrowserPanel::itemsPicked, &BrowserController::pickItems);
  follow(m_browser, &BrowserPanel::rowsPicked, &BrowserController::pickRows);
  follow(m_browser, &BrowserPanel::renameClicked, &BrowserController::renameClicked, true);
  // The eye swipe (mitcad#5167, BrowserEyeSwipe.cpp): the press first, also
  // when the model is busy at it (mitcad#5186).
  followInOrder(m_browser, &BrowserPanel::eyeClicked, &BrowserController::eyePressed);
  followInOrder(m_browser, &BrowserPanel::eyeSwipeStarted, &BrowserController::eyeSwipeStarted);
  followInOrder(m_browser, &BrowserPanel::eyeSwipePassed, &BrowserController::eyeSwipePassed);
  followInOrder(m_browser, &BrowserPanel::eyeSwipeEnded, &BrowserController::eyeSwipeEnded);
  follow(m_browser, &BrowserPanel::assemblyPoseClicked, &BrowserController::toggleAssemblyPose); // mitcad#3494
  follow(m_browser, &BrowserPanel::boardShapeClicked, &BrowserController::switchBoardShape);
  follow(m_browser, &BrowserPanel::activateClicked, &BrowserController::activate);
  // The Root row's preset icon (mitcad#3547): Design Policy for the root.
  // Queued as follow()'s, and dropped while the model is busy.
  connect(
      m_browser, &BrowserPanel::rootPresetClicked, this,
      [this] {
        if (!m_host.modelBusy()) {
          openPolicy(QStringLiteral("C0"), true);
        }
      },
      Qt::QueuedConnection);
  follow(m_browser, &BrowserPanel::optionsClicked, &BrowserController::optionsClicked); // mitcad#2778
  follow(m_browser, &BrowserPanel::renamed, &BrowserController::rename);
  follow(m_browser, &BrowserPanel::nameFormulaRequested, &BrowserController::editNameFormula); // mitcad#3861
  follow(m_browser, &BrowserPanel::doubleClicked, &BrowserController::browserDoubleClicked);
  follow(m_browser, &BrowserPanel::namedViewClicked, &BrowserController::namedViewClicked); // mitcad#5677
  follow(m_browser, &BrowserPanel::deleteRequested, &BrowserController::deleteKeyed);
  follow(m_browser, &BrowserPanel::camClipboardRequested, &BrowserController::camClipboardKeyed);
  follow(m_browser, &BrowserPanel::contextMenuRequested, &BrowserController::browserMenu, true);
  // CAM (mitcad#1013): an operation dragged onto another or a setup, and
  // the operation whose row is selected.
  follow(m_browser, &BrowserPanel::camOperationDropped, &BrowserController::camDropped);
  // Body, component, sketch and construction rows dragged into and out of
  // folders (mitcad#2103, mitcad#7754).
  follow(m_browser, &BrowserPanel::rowsDropped, &BrowserController::rowsDropped);
  follow(m_browser, &BrowserPanel::rowsDroppedOnSet, &BrowserController::addDroppedToSet);
  // Component rows dragged into another parent (mitcad#3194): the model's
  // verdict on each parent while they are dragged.
  m_browser->setParentCheck([this](const QStringList& occurrences) { return parentVerdicts(occurrences); });
  // Body, sketch and construction rows dragged into a component
  // (mitcad#3413): Move to Component's verdict on each destination.
  m_browser->setMoveCheck([this](const QVector<BrowserNode>& sources) { return moveVerdicts(sources); });
  connect(m_browser, &BrowserPanel::camOperationSelected, this,
          [this](int operation) { m_host.setCurrentCamOperation(operation); });
  // A simulation study's row selected (mitcad#5712): the current study,
  // its type's tab shown in the Simulate workspace.
  connect(m_browser, &BrowserPanel::simulationStudySelected, this,
          [this](const QString& study) { m_host.runSimulationAction(QStringLiteral("activate"), study); });

  follow(m_timeline, &TimelineWidget::featuresClicked, &BrowserController::featuresClicked);
  // A mount's cell goes to a command whose input takes its component
  // (mitcad#4606: a pattern of components), not to the mount's edit.
  m_timeline->setMountCellPicks([this](const QString& joint) {
    const SelectionItem mounted = mountCellComponent(joint);
    return mounted.isValid() && m_host.takesFeature(mounted);
  });
  follow(m_timeline, &TimelineWidget::editRequested, &BrowserController::editFeature);
  follow(m_timeline, &TimelineWidget::contextMenuRequested, &BrowserController::timelineMenu, true);
  follow(m_timeline, &TimelineWidget::groupMenuRequested, &BrowserController::groupMenu, true);
  follow(m_timeline, &TimelineWidget::deleteRequested, &BrowserController::deleteFeatureKeyed);
  follow(m_timeline, &TimelineWidget::renamed, &BrowserController::renameFeature);
  follow(m_timeline, &TimelineWidget::renameClicked, &BrowserController::timelineRenameClicked, true);
  follow(m_timeline, &TimelineWidget::reorderRequested, &BrowserController::reorder);
  follow(m_timeline, &TimelineWidget::markerRequested, &BrowserController::playMarker);
  // A press: never while a job computes the model, whose caller waits with
  // input queued or blocked.
  connect(m_timeline, &TimelineWidget::markerDragStarted, this, [this] {
    m_markerDepth = canChange() ? undoDepth() : -1;
    m_markerStart = m_snapshot.markerPlace();
  });
  follow(m_timeline, &TimelineWidget::markerDragged, &BrowserController::markerDragged);
  follow(m_timeline, &TimelineWidget::markerDragFinished, &BrowserController::markerDragFinished);
  // The timeline's search (mitcad#179): Ctrl+F in the browser opens it; the
  // selection from before it comes back when it is cleared.
  connect(m_browser, &BrowserPanel::searchRequested, m_timeline, &TimelineWidget::openSearch);
  // The pointer over a joint's row previews its highlight (mitcad#523).
  connect(m_browser, &BrowserPanel::jointHovered, this,
          [this](const QString& uid, const QString& occurrence) { m_host.previewJoint(uid, occurrence); });
  // The pointer over a body's, a component's or an occurrence's row
  // highlights its bodies in the view (mitcad#1022).
  connect(m_browser, &BrowserPanel::bodiesHovered, this, [this](const BrowserNode& node) {
    if (!node.isValid()) {
      showDependencyBodies(); // the Dependencies window's, else none
    } else {
      m_host.previewBodies(node.path, node.type == BrowserNode::Type::Body ? node.uid : QString(),
                           node.occurrence);
    }
  });
  connect(m_browser, &BrowserPanel::datumHovered, this,
          [this](const BrowserNode& node) { m_host.previewDatum(node); });
  // The pointer over a feature's row paints the places its notices name
  // (mitcad#1327).
  connect(m_browser, &BrowserPanel::featureHovered, this,
          [this](const QString& uid) { m_host.previewNoticePlaces(QStringLiteral("browser"), uid); });
  // A sketch's row draws the sketch with its notices' places (mitcad#4947).
  connect(m_browser, &BrowserPanel::sketchHovered, this,
          [this](const BrowserNode& node) { m_host.previewBrowserSketch(node); });
  connect(m_timeline, &TimelineWidget::searchStarted, this, [this] {
    m_searchItems = m_shownItems;
    m_searchFeatures = m_shownFeatures;
  });
  follow(m_timeline, &TimelineWidget::searchRestored, &BrowserController::restoreSearchSelection);
  // The fx badges show their bindings cards (mitcad#862); not while a job
  // computes the model.
  follow(m_browser, &BrowserPanel::bindingsRequested, &BrowserController::browserBindings, true);
  follow(m_timeline, &TimelineWidget::bindingsRequested, &BrowserController::timelineBindings, true);
  // A Build mount's cell (mitcad#4578): the list of what it contains.
  follow(m_timeline, &TimelineWidget::mountListRequested, &BrowserController::showMountList, true);
  connect(m_timeline, &TimelineWidget::mountHoverLeft, this, &BrowserController::mountHoverLeft);
  // The mounts of one operation (mitcad#7328).
  connect(m_timeline, &TimelineWidget::mountsHovered, this, &BrowserController::hoverMounts);
  connect(m_timeline, &TimelineWidget::mountItemHovered, this, &BrowserController::hoverMountItem);
  follow(m_timeline, &TimelineWidget::mountItemClicked, &BrowserController::clickMountItem);
  follow(m_timeline, &TimelineWidget::mountSetMenuRequested, &BrowserController::openMountSetMenu, true);
  // The History list's light bulbs (mitcad#2427).
  follow(m_timeline, &TimelineWidget::eyeClicked, &BrowserController::timelineEye);

  // A click on a badge goes to its feature, or lists them to go to.
  connect(m_failures, &QToolButton::clicked, this, [this] {
    showIssues(false, m_failures->mapToGlobal(QPoint(0, 0)));
  });
  connect(m_warnings, &QToolButton::clicked, this, [this] {
    showIssues(true, m_warnings->mapToGlobal(QPoint(0, 0)));
  });
}

void BrowserController::showIssues(bool warnings, const QPoint& globalPosition) {
  const auto features = warnings ? m_snapshot.warnings() : m_snapshot.failures();
  if (features.isEmpty()) return;
  // The warned features Auto Fix can fix (mitcad#1677): the badge's menu
  // offers it for them all, also when there is one.
  QStringList fixing;
  if (warnings) {
    for (const DocumentSnapshot::Feature* feature : features) {
      if (feature->autoFix > 0) {
        fixing << feature->uid;
      }
    }
  }
  // The failures' badge: one is revealed at once. The warnings' always
  // opens its menu, which offers to acknowledge them (mitcad#1935).
  if (!warnings && features.size() == 1) {
    reveal(features.first()->uid);
    return;
  }
  Menu menu(m_host, this, m_window);
  QStringList warned;
  for (const DocumentSnapshot::Feature* feature : features) {
    const QString uid = feature->uid;
    menu.add(featureIcon(feature->type), feature->noticeLine(), [this, uid] { reveal(uid); });
    warned << uid;
  }
  if (warnings) {
    // Those acknowledged (mitcad#1935), dimmed: a click shows the warning
    // again (mitcad#7264: an entry, no submenu of one).
    for (const DocumentSnapshot::Feature* feature : m_snapshot.acknowledgedWarnings()) {
      const QString uid = feature->uid;
      menu.add(featureIcon(feature->type), showWarningAgainText(feature->shownName(), feature->error),
               [this, uid] { acknowledgeWarnings({uid}, false); });
      const QIcon icon = themeIcon(featureIcon(feature->type));
      menu.widget()->actions().constLast()->setIcon(QIcon(icon.pixmap(QSize(16, 16), QIcon::Disabled)));
    }
    menu.separator();
    if (warned.size() == 1) {
      menu.add(QStringLiteral("ok"), tr("Acknowledge Warning"), [this, warned] { acknowledgeWarnings(warned, true); });
    } else {
      auto* one = new QMenu(tr("Acknowledge Warning"), menu.widget());
      for (const DocumentSnapshot::Feature* feature : features) {
        const QString uid = feature->uid;
        QObject::connect(one->addAction(themeIcon(featureIcon(feature->type)), feature->shownName()),
                         &QAction::triggered, this, [this, uid] { acknowledgeWarnings({uid}, true); });
      }
      menu.addSubmenu(one, one->title());
      menu.add(QStringLiteral("ok"), tr("Acknowledge All Warnings"),
               [this, warned] { acknowledgeWarnings(warned, true); });
    }
  }
  if (!fixing.isEmpty()) {
    menu.separator();
    menu.add(QStringLiteral("ok"), tr("Auto Fix"), [this, fixing] { autoFix(fixing); });
  }
  menu.exec(globalPosition);
}

// ---------------------------------------------------------------------------
// Keeping in step

void BrowserController::setShownExplodeView(const QString& name) {
  m_browser->setShownExplodeView(name);
  if (m_shown) {
    m_browser->rebuild(m_snapshot, m_originShown);
  }
}

void BrowserController::refresh(const DocumentSnapshot& snapshot) {
  const bool origin = m_host.originShown();
  if (!m_shown || snapshot.key != m_snapshot.key || origin != m_originShown) {
    // Component activation action (mitcad#3417): only a switch asked for
    // in this design, shown now.
    const QString previous = m_shown ? m_snapshot.activeComponent : QString();
    const bool switched = m_shown && snapshot.activeComponent != previous;
    const bool first = !m_shown;
    m_shown = true;
    m_snapshot = snapshot;
    m_originShown = origin;
    m_browser->rebuild(snapshot, origin);
    // The event loop turns here when an open's step has run for a while
    // (mitcad#5372, BusyTurns.hpp): the tree is whole, the timeline next.
    BusyTurns::turnIfDue();
    // The Timeline only when what it shows changed (mitcad#7018): not after
    // a light bulb or a moved component.
    bool cells = true;
    if (first) {
      m_timeline->rebuild(snapshot);
    } else {
      cells = m_timeline->refresh(snapshot);
    }
    if (timingLogged()) {
      // For the UI tests: what the refresh made again.
      const int rows = m_browser->rowsTaken();
      qDebug().noquote() << QStringLiteral("Refresh: Browser %1; Timeline %2")
                                .arg(rows < 0 ? QStringLiteral("rebuilt") : QStringLiteral("%1 rows changed").arg(rows),
                                     cells ? QStringLiteral("rebuilt") : QStringLiteral("kept"));
    }
    // The mount list reads the snapshot it was shown for (mitcad#4578).
    if (m_mountCard) {
      m_mountCard->dismiss();
    }
    updateFailures();
    if (switched) {
      const ActivationFollow::Switch next = m_activationFollow.switched(snapshot.activeComponent);
      if (next.apply) {
        m_activationFollow.shown(m_browser->foldForActivation(componentActivationAction(), previous,
                                                              next.previousOccurrence, snapshot.activeComponent,
                                                              next.targetOccurrence));
      }
    }
  }
  showCamCommentMarks(); // on the new rows (mitcad#7223)
  // Configurations (mitcad#807): the bar always, the window while shown.
  m_configurationBar->refresh();
  // The Favorite Parameters card (mitcad#2203): read while it is shown.
  m_favoriteParameters->refresh();
  // A bindings card shown reads its item again (mitcad#862).
  if (m_bindingsCard && m_bindingsCard->isVisible()) {
    m_bindingsCard->refresh();
  }
  refreshOpenWindows();
  if (m_find) {
    m_find->setSnapshot(m_snapshot);
  }
}

void BrowserController::refreshOpenWindows(bool parameters) {
  // Those hidden with the design's tab read it when they are back
  // (mitcad#6691).
  m_refreshMissed = m_windowsHidden;
  if (parameters && m_parameters && m_parameters->isVisible()) {
    m_parameters->refresh();
  }
  if (m_configurations && m_configurations->isVisible()) {
    m_configurations->refresh();
  }
  if (m_appearances && m_appearances->isVisible()) {
    m_appearances->refresh();
  }
  if (m_propertySets && m_propertySets->isVisible()) {
    m_propertySets->refresh();
  }
  // The print windows (mitcad#655).
  if (m_materials && m_materials->isVisible()) {
    m_materials->refresh();
  }
  ProfilesDialog* const managers[] = {m_printers.data(), m_processes.data()};
  for (ProfilesDialog* manager : managers) {
    if (manager != nullptr && manager->isVisible()) {
      manager->refresh();
    }
  }
  if (m_ownSettings && m_ownSettings->isVisible()) {
    m_ownSettings->refresh();
  }
  if (m_purgeVolumes && m_purgeVolumes->isVisible()) {
    m_purgeVolumes->refresh(); // mitcad#705
  }
  // Dependencies… (mitcad#5799): an Undo, a recompute or another command
  // changed the design. The Timeline is rebuilt by now, so that the chosen
  // row's highlight is shown on the cells there are.
  if (m_dependencies && m_dependencies->isVisible()) {
    m_dependencies->designChanged();
  }
}

void BrowserController::setWindowsHidden(bool hidden) {
  m_windowsHidden = hidden;
  if (hidden || !m_refreshMissed) {
    return;
  }
  // A Parameters window kept visible (mitcad#8100) was read at each change;
  // again now would end the cell edited in it, as an edit brings the tab back.
  const bool parameters = !(parametersOpen() && designWindowKept(m_parameters));
  // Not while a job computes the model; hidden again by then, the next
  // time they show.
  m_host.whenIdle(this, [this, parameters] {
    if (m_refreshMissed && !m_windowsHidden) {
      refreshOpenWindows(parameters);
    }
  });
}

void BrowserController::designOpened(const DesignFolds& folds) {
  closeDependencies(); // the design before's (mitcad#6964)
  m_shown = false; // rebuilt, also when it reads as the design before did
  m_activationFollow.designOpened(); // its first refresh is no switch (mitcad#3417)
  m_browser->designOpened(folds.rows);
  m_timeline->designOpened(folds.groups, folds.openMountSets, folds.openMounts);
}

std::optional<DesignFolds> BrowserController::designFolds() const {
  // Both rebuilt by the first refresh after designOpened.
  if (!m_shown) {
    return std::nullopt;
  }
  return DesignFolds{m_browser->rowFolds(), m_timeline->groupFolds(), m_timeline->openMountSets(),
                     m_timeline->openMounts()};
}

void BrowserController::showSelection(const Selection& items) {
  // A pick of features shows their rows under the sketches too (mitcad#177),
  // also when the same selection is shown again; another selection (in the
  // view) does not.
  if (m_picking) {
    m_shownFeatures = m_pickedFeatures;
    m_shownFromRows = true;
  } else if (items != m_shownItems) {
    m_shownFeatures.clear();
    m_shownFromRows = false;
    m_timeline->dropSelectedEntry(); // the entry of what was picked before (mitcad#6671)
  }
  m_shownItems = items;
  // Rows picked in the tree stay where they are: scrolling would jump to
  // another selected row (mitcad#318). A pick in the timeline, the view or
  // a command scrolls to its row when none is in sight.
  // The collection keeps its exact user-selected rows, including a folder
  // or origin that has no view item. Delete can then name what it skipped.
  // A command's input still clears/replaces its temporary row selection.
  // The rows of the picked items are selected beside them (a feature's
  // body, mitcad#177), and the shown selection stays current for a refresh
  // after Collapse All (mitcad#312). Also in Sketch mode and a read-only
  // design, where Delete still removes the Center of Mass marker, a row
  // without a view item (mitcad#1094, mitcad#1358): only a command's input
  // or a pending plane pick clears it.
  const bool fromTree = m_picking && m_fromTree;
  m_browser->showSelection(items, m_shownFeatures, !fromTree, fromTree && m_host.canChangeModel(true));
  showOwners(m_shownFromRows ? Selection() : items, !fromTree);
}

void BrowserController::showOwners(const Selection& items, bool scroll) {
  // Where what is selected in the view is (mitcad#1704): the rows of the
  // body, sketch and occurrences each item is in, and the feature that made
  // it in the timeline, get a secondary mark. Not selected: Delete and the
  // row menus act on the selection alone. A selection picked in the
  // browser's rows or the timeline is shown by its own rows and cells.
  // The occurrences first, the bodies and sketches after them: the
  // browser scrolls to the newest body's or sketch's row.
  Selection occurrences;
  Selection owners;
  QSet<SelectionItem> ownersListed;
  const auto addOwner = [&occurrences, &owners, &ownersListed](const SelectionItem& owner) {
    if (!owner.owner.isEmpty() && !ownersListed.contains(owner)) {
      ownersListed.insert(owner);
      (owner.kind == SelectKind::Component ? occurrences : owners).append(owner);
    }
  };
  QStringList features;
  QSet<QString> featuresListed;
  const auto addFeature = [this, &features, &featuresListed](const QString& uid) {
    if (!uid.isEmpty() && !featuresListed.contains(uid) &&
        (m_snapshot.feature(uid) != nullptr || m_snapshot.timelineEntry(uid) != nullptr)) {
      featuresListed.insert(uid);
      features.append(uid);
    }
  };
  // A body's last feature (the `bodies` query's `last_feature`), else the
  // feature that made it.
  const auto bodyFeature = [this](const QString& body) {
    const auto found = m_snapshot.bodies.constFind(body);
    if (found != m_snapshot.bodies.cend() && !found->lastFeature.isEmpty()) {
      return found->lastFeature;
    }
    return SelectionItem{SelectKind::Body, body, QString(), QString()}.creatingFeature();
  };
  // The picked bodies and occurrences, for the features that insert, move
  // or join them (mitcad#3536): a body seen through a placed component
  // stands for that occurrence too.
  QJsonArray picks;
  QSet<QString> picksListed;
  const auto addPick = [&picks, &picksListed](const QString& occurrence, const QString& body) {
    const QString key = occurrence + QLatin1Char('|') + body;
    if ((occurrence.isEmpty() && body.isEmpty()) || picksListed.contains(key)) {
      return;
    }
    picksListed.insert(key);
    QJsonObject pick{{QStringLiteral("occurrence"), occurrence}};
    if (!body.isEmpty()) {
      pick.insert(QStringLiteral("body"), body);
    }
    picks.append(pick);
  };
  for (const SelectionItem& item : items) {
    switch (item.kind) {
    case SelectKind::Face:
    case SelectKind::Edge:
    case SelectKind::Vertex: {
      addOwner(SelectionItem{SelectKind::Body, item.owner, QString(), QString(), item.occurrence});
      // The feature that generated a sheet's wall (a Corner Round's own
      // face, mitcad#7818), else a face's own feature (F3 of F3:side(c1)),
      // where the timeline has it; an edge, a vertex or a face of an
      // import the body's last.
      const QString wall = item.wallFeature();
      const QString made = m_snapshot.feature(wall) != nullptr ? wall : item.creatingFeature();
      addFeature(m_snapshot.feature(made) != nullptr ? made : bodyFeature(item.owner));
      addPick(item.occurrence, item.owner);
      break;
    }
    case SelectKind::Profile:
    case SelectKind::SketchCurve:
    case SelectKind::SketchPoint:
    case SelectKind::SketchConstraint:
    case SelectKind::SketchDimension:
      addOwner(SelectionItem{SelectKind::Sketch, item.owner, QString(), QString(), item.occurrence});
      addFeature(item.owner);
      break;
    case SelectKind::Body:
      addFeature(bodyFeature(item.owner));
      addPick(item.occurrence, item.owner);
      break;
    case SelectKind::Component:
      addPick(item.occurrence, QString());
      break;
    default:
      // A sketch, a construction feature or a feature: itself.
      addFeature(item.creatingFeature());
      break;
    }
    // The occurrences the item is in, from the root (a picked occurrence's
    // own row is selected).
    const QStringList path = item.occurrence.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    const int depth = static_cast<int>(path.size());
    const int last = item.kind == SelectKind::Component ? depth - 1 : depth;
    for (int at = 1; at <= last; ++at) {
      const QString occurrence = path.mid(0, at).join(QLatin1Char('/'));
      addOwner(SelectionItem{SelectKind::Component, m_snapshot.occurrenceComponent(occurrence), QString(), QString(),
                             occurrence});
    }
  }
  // Beside the features that made what is picked, those that insert, move
  // or join it (mitcad#3536): its insertion, its Move/Copy and its joints;
  // those of a sibling placement stay unmarked.
  for (const QString& uid : placementFeatures(picks)) {
    addFeature(uid);
  }
  m_browser->setOwnerMarks(occurrences + owners, scroll);
  m_timeline->setMarkedFeatures(features);
}

QStringList BrowserController::placementFeatures(const QJsonArray& picks) {
  if (picks.isEmpty()) {
    return {};
  }
  if (picks == m_placementPicks && m_snapshot.key == m_placementKey) {
    return m_placementFeatures;
  }
  // Only placements and Move/Copy of bodies have any: a design with
  // neither asks nothing.
  const bool moves = std::any_of(m_snapshot.features.cbegin(), m_snapshot.features.cend(),
                                 [](const DocumentSnapshot::Feature& f) { return f.type == QStringLiteral("move"); });
  QStringList found;
  if (!m_snapshot.occurrences.isEmpty() || moves) {
    try {
      const QJsonObject answer = m_host.model().queryObject(
          {{QStringLiteral("query"), QStringLiteral("placement_features")}, {QStringLiteral("picks"), picks}});
      for (const QJsonValue& uid : answer.value(QStringLiteral("features")).toArray()) {
        found << uid.toString();
      }
      // The entries of the picked occurrences themselves (mitcad#6671):
      // when each was made or copied.
      const QJsonArray entries = answer.value(QStringLiteral("entries")).toArray();
      for (const DocumentSnapshot::TimelineEntry& entry : std::as_const(m_snapshot.timelineEntries)) {
        if (entries.contains(QJsonValue(entry.occurrence))) {
          found << entry.uid();
        }
      }
    } catch (const std::exception& e) {
      // Not kept: asked again with the next selection shown.
      qWarning().noquote() << QStringLiteral("Placement features: %1").arg(logname::text(QString::fromUtf8(e.what())));
      m_placementPicks = QJsonArray();
      return {};
    }
  }
  m_placementPicks = picks;
  m_placementKey = m_snapshot.key;
  m_placementFeatures = found;
  return found;
}

bool BrowserController::cancelEditing() {
  return m_browser->cancelEditing() || m_timeline->cancelEditing();
}

void BrowserController::updateFailures() {
  const QVector<const DocumentSnapshot::Feature*> failed = m_snapshot.failures();
  QStringList lines;
  QStringList stored; // the log's, with the names as they are (mitcad#7050)
  for (const DocumentSnapshot::Feature* feature : failed) {
    lines << feature->noticeLine();
    stored << QStringLiteral("%1: %2").arg(feature->name, feature->error);
  }
  m_failures->setVisible(!failed.isEmpty());
  m_failures->setText(tr("%n failed", nullptr, static_cast<int>(failed.size())));
  m_failures->setToolTip(lines.join(QLatin1Char('\n')));
  const QString logged = stored.join(QStringLiteral("; "));
  if (logged != m_loggedFailures) {
    m_loggedFailures = logged;
    qDebug().noquote() << QStringLiteral("Failed features: %1")
                              .arg(logged.isEmpty() ? QStringLiteral("none") : logged);
    // Where to click, once the status bar has placed it.
    TestSync::singleShot(300, m_failures, [this] {
      if (m_failures->isVisible()) {
        const QPoint at = GlassCard::mapToHost(m_failures, m_failures->rect().center());
        qDebug().noquote() << QStringLiteral("Failures button at %1,%2").arg(at.x()).arg(at.y());
      }
    });
  }
  // Features that succeeded with warnings are yellow in the timeline (P9).
  QStringList warnings;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (feature.status == QStringLiteral("warning")) {
      warnings << QStringLiteral("%1: %2").arg(feature.name, feature.error);
    }
  }
  const QString warned = warnings.join(QStringLiteral("; "));
  if (warned != m_loggedWarnings) {
    m_loggedWarnings = warned;
    qDebug().noquote() << QStringLiteral("Feature warnings: %1")
                              .arg(warned.isEmpty() ? QStringLiteral("none") : logname::text(warned));
  }
  // The yellow badge beside the failures' (mitcad#170): those, and what the
  // import left a note on (a placeholder of a skipped item is suppressed).
  const QVector<const DocumentSnapshot::Feature*> noted = m_snapshot.warnings();
  QStringList badge;
  QStringList storedBadge; // the log's
  int fixable = 0;
  for (const DocumentSnapshot::Feature* feature : noted) {
    badge << feature->noticeLine();
    storedBadge << QStringLiteral("%1: %2").arg(feature->name, feature->error);
    fixable += std::max(feature->autoFix, 0);
  }
  // Those Auto Fix can fix: a click on the badge offers it (mitcad#1677).
  if (fixable > 0) {
    badge << autoFixBadgeHint(fixable);
    storedBadge << autoFixBadgeHint(fixable);
  }
  m_warnings->setVisible(!noted.isEmpty());
  const int warnedCount = static_cast<int>(noted.size());
  const QString warnedText = warnedCount == 1 ? tr("1 warning") : tr("%1 warnings").arg(warnedCount);
  m_warnings->setText(m_compactBadges ? QString::number(warnedCount) : warnedText);
  m_warnings->setAccessibleName(warnedText);
  m_warnings->setToolTip(badge.join(QLatin1Char('\n')));
  const QString badged = storedBadge.join(QStringLiteral("; "));
  if (badged != m_loggedBadge) {
    m_loggedBadge = badged;
    qDebug().noquote() << QStringLiteral("Warnings badge: %1").arg(badged.isEmpty() ? QStringLiteral("none") : badged);
    TestSync::singleShot(300, m_warnings, [this] {
      if (m_warnings->isVisible()) {
        const QPoint at = GlassCard::mapToHost(m_warnings, m_warnings->rect().center());
        qDebug().noquote() << QStringLiteral("Warnings button at %1,%2").arg(at.x()).arg(at.y());
      }
    });
  }
  // The warnings acknowledged (mitcad#1935): not in the badge.
  QStringList seen;
  for (const DocumentSnapshot::Feature* feature : m_snapshot.acknowledgedWarnings()) {
    seen << feature->name;
  }
  const QString acknowledged = seen.join(QStringLiteral(", "));
  if (acknowledged != m_loggedAcknowledged) {
    m_loggedAcknowledged = acknowledged;
    qDebug().noquote() << QStringLiteral("Acknowledged warnings: %1")
                              .arg(acknowledged.isEmpty() ? QStringLiteral("none") : logname::text(acknowledged));
  }
  // The sketches' degrees of freedom the browser shows (P9).
  QStringList dofs;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (feature.isAnySketch() && feature.dof >= 0) {
      dofs << QStringLiteral("%1 %2").arg(feature.name).arg(feature.dof);
    }
  }
  const QString dof = dofs.join(QStringLiteral(", "));
  if (dof != m_loggedDof) {
    m_loggedDof = dof;
    qDebug().noquote() << QStringLiteral("Browser sketch DOF: %1").arg(dof.isEmpty() ? QStringLiteral("none") : dof);
  }
  // The joints (mitcad#55): each one's state, and the degrees of freedom of
  // each component with joints.
  QStringList joints;
  for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("joints")).toArray()) {
    const QJsonObject joint = value.toObject();
    joints << QStringLiteral("%1 %2").arg(joint.value(QStringLiteral("name")).toString(),
                                          joint.value(QStringLiteral("state")).toString());
  }
  // Motion links (mitcad#466): "MotionLink1 gear placed".
  for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("links")).toArray()) {
    const QJsonObject link = value.toObject();
    joints << QStringLiteral("%1 %2 %3").arg(link.value(QStringLiteral("name")).toString(),
                                             link.value(QStringLiteral("coupling")).toString(),
                                             link.value(QStringLiteral("state")).toString());
  }
  for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("dof")).toArray()) {
    const QJsonObject component = value.toObject();
    joints << QStringLiteral("DOF %1 %2")
                  .arg(m_snapshot.componentName(component.value(QStringLiteral("component")).toString()))
                  .arg(component.value(QStringLiteral("total")).toInt());
  }
  const QString jointLog = joints.join(QStringLiteral(", "));
  if (jointLog != m_loggedJoints) {
    m_loggedJoints = jointLog;
    qDebug().noquote() << QStringLiteral("Browser joints: %1").arg(jointLog.isEmpty() ? QStringLiteral("none") : jointLog);
  }
}

bool BrowserController::reveal(const QString& uid, bool say) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr) {
    return false;
  }
  m_timeline->selectFeature(uid);
  m_browser->reveal(uid);
  // Selected as a click on its cell selects it, so that the selection card
  // names it and why it failed (mitcad#961); not into a running command's
  // input.
  if (m_host.activeCommandName().isEmpty()) {
    pick(featureItems({uid}), notTakenAsFeatures({uid}));
  }
  if (say && !feature->error.isEmpty()) {
    // At the feature's own level: a warning stays a warning (mitcad#1040);
    // about the feature, which its history row selects (mitcad#1042).
    m_host.showFeatureStatus(feature->noticeLine(), feature->noticeLevel(), uid);
  }
  qDebug().noquote() << QStringLiteral("Revealed %1").arg(feature->name);
  return true;
}

bool BrowserController::canChange(bool visibilityOnly) {
  if (m_host.canChangeModel(visibilityOnly)) {
    return true;
  }
  m_host.showStatus(changeRefusal(), NoticeLevel::Error);
  return false;
}

int BrowserController::undoDepth() const {
  try {
    return m_host.model()
        .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt();
  } catch (const std::exception&) {
    return 0;
  }
}

UndoSteps BrowserController::undoSteps(int start) {
  return UndoSteps(
      start, [this](const QJsonObject& command) { return m_host.runModelCommand(command); },
      [this] { return undoDepth(); }, [this] { return m_host.lastCancelled(); });
}

const DocumentSnapshot::Occurrence* BrowserController::occurrence(const QString& path) const {
  std::function<const DocumentSnapshot::Occurrence*(const QVector<DocumentSnapshot::Occurrence>&)> find =
      [&](const QVector<DocumentSnapshot::Occurrence>& occurrences) -> const DocumentSnapshot::Occurrence* {
    for (const DocumentSnapshot::Occurrence& o : occurrences) {
      if (o.path == path) {
        return &o;
      }
      if (const DocumentSnapshot::Occurrence* inside = find(o.children)) {
        return inside;
      }
    }
    return nullptr;
  };
  return find(m_snapshot.occurrences);
}

bool BrowserController::hasOwnJoints(const QString& component) const {
  for (const QString& list : {QStringLiteral("joints"), QStringLiteral("constraints")}) {
    for (const QJsonValue& value : m_snapshot.joints.value(list).toArray()) {
      if (value.toObject().value(QStringLiteral("component")).toString() == component) {
        return true;
      }
    }
  }
  return false;
}

// ---------------------------------------------------------------------------
// The browser

// The light bulbs of bodies, their folders, sketches, construction geometry,
// components and the Origin folder work in every mode (mitcad#295): while
// Create Sketch asks for a plane, while sketching and during commands, whose
// undo range they stay out of. So do a kept analysis's (a section turned on
// cuts the open command's preview too) and an image reference's (mitcad#1263).
// A Flat Pattern changes as the rest of the model does: outside commands, as
// it replaces the folded body an open command works on.
bool BrowserController::visibilityInEveryMode(const BrowserNode& node) {
  switch (node.type) {
  case BrowserNode::Type::Origin:
  case BrowserNode::Type::Body:
  case BrowserNode::Type::Sketch:
  case BrowserNode::Type::Datum:
  case BrowserNode::Type::Component:
  case BrowserNode::Type::Bodies:
  case BrowserNode::Type::Sketches:
  case BrowserNode::Type::Construction:
  case BrowserNode::Type::CenterOfMass: // mitcad#1094: display state, as Origin
  // mitcad#1263: a kept analysis and an image reference.
  case BrowserNode::Type::Analysis:
  case BrowserNode::Type::ImageReference:
  // mitcad#2240: a point cloud, as an image reference.
  case BrowserNode::Type::PointCloud:
  // mitcad#2244: a decal, as an image reference.
  case BrowserNode::Type::Decal:
  // mitcad#1013: a CAM setup's toolpaths, the window's display state.
  case BrowserNode::Type::CamSetup:
  // mitcad#2767: a lathe setup's points profile, as its setup.
  case BrowserNode::Type::CamPointsProfile:
  // S4b: an operation's toolpath, as its setup's.
  case BrowserNode::Type::CamOperation:
  // mitcad#1802: a folder of a Bodies folder, its bodies' light bulbs.
  case BrowserNode::Type::BodyFolder:
  // mitcad#2103: a folder of a component's occurrences, theirs.
  case BrowserNode::Type::ComponentFolder:
  // mitcad#7754: a folder of a Sketches or Construction folder.
  case BrowserNode::Type::SketchFolder:
  case BrowserNode::Type::ConstructionFolder:
  // mitcad#2041: the Annotations folder's eye, display state as the other
  // folders'.
  case BrowserNode::Type::Measurements:
  // mitcad#4351: a joint's eye and the Joints folder's, display state as
  // the other folders'.
  case BrowserNode::Type::Joints:
  case BrowserNode::Type::Joint:
  // mitcad#8137: an annotation's own eye, a Notebook's pins, a Named Place.
  case BrowserNode::Type::Annotation:
  case BrowserNode::Type::Notebook:
  case BrowserNode::Type::NamedPlace:
    return true;
  default:
    return false;
  }
}

void BrowserController::toggleAssemblyPose(const BrowserNode& node) {
  const DocumentSnapshot::Occurrence* placed = occurrence(node.occurrence);
  // A pose keeps nothing (mitcad#5279): also in a read-only window and in
  // Play, as the window's own state.
  if (placed == nullptr || !canChange(true)) {
    return;
  }
  // (Before the command: the snapshot is read again after it.)
  const bool on = !placed->assemblyPoseOn;
  const QString name = placed->name;
  if (m_host.runModelCommand(browserCommand("set_assembly_pose", {{QStringLiteral("occurrence"), node.occurrence},
                                                       {QStringLiteral("on"), on}}))) {
    qDebug().noquote() << QStringLiteral("Assembly Pose %1 %2").arg(on ? QStringLiteral("on") : QStringLiteral("off"),
                                                                    name);
  }
}

void BrowserController::switchBoardShape(const BrowserNode& node) {
  // To what the clicked badge promised; nothing when the board has that
  // shape already, or is no such board any more.
  const QString to = otherBoardShape(node.boardShape);
  const QString now = m_snapshot.boardShape(node.uid);
  if (now.isEmpty() || now == to || !canChange()) {
    return;
  }
  switchBoard(m_host, node.uid, to);
}

void BrowserController::toggleVisibility(const BrowserNode& node) {
  // A selection set's eye (mitcad#3263): its items' light bulbs.
  if (node.type == BrowserNode::Type::SelectionSet) {
    toggleSetVisibility(node);
    return;
  }
  // A simulation study's eye (mitcad#5924): its results in the view, view
  // state the window keeps, no model command; in every mode.
  if (node.type == BrowserNode::Type::SimulationStudy) {
    m_host.runSimulationAction(QStringLiteral("eye"), node.uid);
    return;
  }
  // The Origin folder's origin is drawn only while View › Show › Origins is
  // on too (mitcad#1287): its eye shows an origin that is not drawn, also
  // with its light bulb on, and hides one that is (mitcad#1642).
  // An occurrence's Origin folder's eye (mitcad#6001) is its own.
  const bool show = node.type == BrowserNode::Type::Origin && node.occurrence.isEmpty()
                        ? !(node.visible && m_snapshot.showOrigins)
                        : !node.visible;
  const QString verb = show ? QStringLiteral("shown") : QStringLiteral("hidden");
  if (!visibilityInEveryMode(node) && !canChange(true)) {
    return;
  }
  if (toggleIsolated(node)) {
    return;
  }
  if (showHiddenParents(node)) {
    return;
  }
  // A joint origin of a component whose origins are hidden for it alone
  // (mitcad#3997): its eye shows them, as the occurrence's Show Origins.
  if (show && node.type == BrowserNode::Type::Datum && node.featureType == QStringLiteral("joint_origin") &&
      !m_snapshot.folderShown(node.component, DocumentSnapshot::Folder::Origins)) {
    if (m_host.runVisibilityCommands(QJsonArray{originsCommand(node.component, true)}, QString())) {
      qDebug().noquote() << QStringLiteral("Show Origins of %1 from %2's eye")
                                .arg(m_snapshot.componentName(node.component), node.name);
    }
    return;
  }
  bool done = false;
  // The light bulbs of every mode: one undo step, outside a command's.
  QJsonArray commands;
  QString label;
  if (node.type == BrowserNode::Type::FlatPattern) {
    // The sheet shown flat in place of the folded body (mitcad#210).
    done = m_host.runModelCommand(browserCommand("set_flat_pattern", {{QStringLiteral("body"), node.uid},
                                                           {QStringLiteral("shown"), show}}));
  } else if (!eyeCommands(node, show, commands, label)) {
    return;
  }
  // A body or an occurrence that follows a Show When condition: the value
  // set by hand removes the condition in the same undo step (the model's
  // rule), which the status bar says (mitcad#863).
  QString condition;
  if (node.type == BrowserNode::Type::Body) {
    condition = m_snapshot.bodies.value(node.uid).visibleWhen;
  } else if (node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty()) {
    condition = occurrenceCondition(node.occurrence);
  }
  // Hidden by its light bulb and left out by Isolate (mitcad#1700): shown
  // and added to the isolation, one undo step.
  const bool joins = show && node.isolatedOut && !m_snapshot.isolation.isEmpty() && !commands.isEmpty();
  if (joins) {
    commands.append(isolationCommand(isolationWith(node)));
    if (label.isEmpty()) {
      label = tr("Show %1").arg(node.name);
    }
  }
  if (!commands.isEmpty()) {
    done = m_host.runVisibilityCommands(commands, label);
    if (done && joins) {
      qDebug().noquote() << QStringLiteral("Isolation: added %1").arg(node.path);
    }
  }
  if (done) {
    const QString during = m_host.activeCommandName();
    qDebug().noquote() << (during.isEmpty()
                               ? QStringLiteral("Visibility %1: %2").arg(node.path, verb)
                               : QStringLiteral("Visibility %1: %2 (during %3)").arg(node.path, verb, during));
    if (!condition.isEmpty()) {
      conditionRemoved(node.name);
    }
  }
}

bool BrowserController::eyeCommands(const BrowserNode& node, bool show, QJsonArray& commands, QString& label) {
  switch (node.type) {
  case BrowserNode::Type::CamSetup:
    // Its toolpaths in the view (mitcad#1013): the eye kept in the design,
    // one undo step (Hide Setup 1) as a body's.
    commands.append(browserCommand("cam_setup_edit", {{QStringLiteral("setup"), node.uid.toInt()},
                                           {QStringLiteral("changes"), QJsonObject{{QStringLiteral("visible"), show}}}}));
    break;
  case BrowserNode::Type::CamOperation:
    // Its toolpath in the view (S4b): the eye kept in the design, one undo
    // step (Hide Adaptive 1); it still posts and simulates.
    commands.append(browserCommand("cam_operation_edit",
                        {{QStringLiteral("operation"), node.uid.toInt()},
                         {QStringLiteral("changes"), QJsonObject{{QStringLiteral("visible"), show}}}}));
    break;
  case BrowserNode::Type::CamPointsProfile: {
    // Its faint contour in the view (mitcad#2767): the profile's `visible`
    // in its setup, display state (no toolpath goes out of date), one undo
    // step.
    const int setup = node.camSetup.toInt();
    const int id = node.uid.section(QLatin1Char(':'), 1).toInt();
    QJsonObject lathe = m_snapshot.camSetup(setup).value(QStringLiteral("lathe")).toObject();
    QJsonArray profiles = lathe.value(QStringLiteral("profiles")).toArray();
    for (int i = 0; i < profiles.size(); ++i) {
      QJsonObject profile = profiles.at(i).toObject();
      if (profile.value(QStringLiteral("id")).toInt() == id) {
        profile.insert(QStringLiteral("visible"), show);
        profiles.replace(i, profile);
      }
    }
    lathe.insert(QStringLiteral("profiles"), profiles);
    commands.append(browserCommand("cam_setup_edit", {{QStringLiteral("setup"), setup},
                                           {QStringLiteral("changes"), QJsonObject{{QStringLiteral("lathe"), lathe}}}}));
    break;
  }
  case BrowserNode::Type::Origin:
    // An occurrence's Origin folder (mitcad#6001): its own eye, display
    // state per occurrence, one undo step (Show Origin of A:1); the other
    // gates (View › Show › Origins, the root's Origin folder, the
    // component's Hide Origins) stay as they are.
    if (!node.occurrence.isEmpty()) {
      commands.append(browserCommand("set_occurrence_origin_visible",
                          {{QStringLiteral("occurrence"), node.occurrence}, {QStringLiteral("visible"), show}}));
      break;
    }
    // Shown: the light bulb and View › Show › Origins both on, one undo step
    // (mitcad#1642); either alone drew nothing. Hidden: the light bulb off.
    if (show != node.visible) {
      commands.append(browserCommand("set_origin_visible", {{QStringLiteral("visible"), show}}));
    }
    if (show && !m_snapshot.showOrigins) {
      commands.append(browserCommand("set_view_show", {{QStringLiteral("origins"), true}}));
    }
    if (commands.size() > 1) {
      label = tr("Show Origin");
    }
    break;
  case BrowserNode::Type::CenterOfMass: // mitcad#1094
    commands.append(browserCommand("set_center_of_mass_visible", {{QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::Body:
    commands.append(browserCommand("set_body_visible", {{QStringLiteral("uid"), node.uid}, {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::BodyFolder: {
    // A folder of a Bodies folder (mitcad#1802): the light bulbs of the
    // bodies in it, one undo step (Hide Glass); those that follow Show
    // When are left as they are (mitcad#863).
    const DocumentSnapshot::Component* component = m_snapshot.component(node.component);
    for (const QString& uid : component != nullptr ? component->bodies : QStringList()) {
      const DocumentSnapshot::Body body = m_snapshot.bodies.value(uid);
      if (body.folder == node.uid && body.visibleWhen.isEmpty() && body.visible != show) {
        commands.append(browserCommand("set_body_visible", {{QStringLiteral("uid"), uid}, {QStringLiteral("visible"), show}}));
      }
    }
    label = (show ? tr("Show %1") : tr("Hide %1")).arg(node.name);
    break;
  }
  case BrowserNode::Type::SketchFolder:
  case BrowserNode::Type::ConstructionFolder:
    // A folder of a Sketches or Construction folder (mitcad#7754): the
    // light bulbs of what it lists, one undo step (Hide Wing).
    for (const QString& uid : featureFolderRows(node)) {
      if (m_snapshot.isShown(uid) != show) {
        commands.append(
            browserCommand("set_feature_visible", {{QStringLiteral("uid"), uid}, {QStringLiteral("visible"), show}}));
      }
    }
    label = (show ? tr("Show %1") : tr("Hide %1")).arg(node.name);
    break;
  case BrowserNode::Type::ComponentFolder: {
    // A folder of a component's occurrences (mitcad#2103): the light bulbs
    // of the occurrences in it, one undo step (Hide Frame); those that
    // follow Show When are left as they are (mitcad#863).
    for (const QString& path : folderOccurrences(node)) {
      const DocumentSnapshot::Occurrence* placed = occurrence(path);
      if (placed != nullptr && placed->visibleWhen.isEmpty() && placed->visible != show) {
        commands.append(browserCommand("set_occurrence_visible",
                            {{QStringLiteral("occurrence"), path}, {QStringLiteral("visible"), show}}));
      }
    }
    label = (show ? tr("Show %1") : tr("Hide %1")).arg(node.name);
    break;
  }
  case BrowserNode::Type::Sketch:
  case BrowserNode::Type::Datum:
    commands.append(browserCommand("set_feature_visible", {{QStringLiteral("uid"), node.uid},
                                                {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::Component:
    commands.append(browserCommand("set_occurrence_visible",
                        {{QStringLiteral("occurrence"), node.occurrence}, {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::Bodies:
  case BrowserNode::Type::Sketches:
  case BrowserNode::Type::Construction:
  // The root's Annotations folder (mitcad#2041): its eye hides or shows
  // every annotation in the view, their own light bulbs as they are.
  case BrowserNode::Type::Measurements:
    // The folder's eye is its own (mitcad#1771): it hides or shows the
    // folder, display state the design keeps, and changes no light bulb in
    // it (nor a body's Show When, mitcad#863); one undo step, `Hide
    // Sketches`. Show All / Hide All in its menu set the light bulbs
    // (setFolderContents).
    commands.append(folderCommand(node, show));
    break;
  case BrowserNode::Type::Joints:
  case BrowserNode::Type::Joint:
    // A joint's eye and the Joints folder's (mitcad#4351): what the view
    // draws of the joints, one undo step.
    if (!jointEyeCommands(node, show, commands)) {
      return false;
    }
    if (commands.size() > 1) {
      label = (show ? tr("Show %1") : tr("Hide %1")).arg(node.name);
    }
    break;
  case BrowserNode::Type::FlatPattern:
    // The sheet shown flat in place of the folded body (mitcad#210); its
    // own click runs it as a model command (toggleVisibility), the eye
    // swipe with the rows it passes (mitcad#5167).
    commands.append(browserCommand("set_flat_pattern", {{QStringLiteral("body"), node.uid}, {QStringLiteral("shown"), show}}));
    break;
  case BrowserNode::Type::Analysis:
    // Showing it hides the others: one section at a time (mitcad#41). In
    // every mode as the bodies' light bulbs (mitcad#1263).
    commands.append(browserCommand("set_analysis_visible", {{QStringLiteral("name"), node.uid},
                                                 {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::ImageReference: // mitcad#782, in every mode since mitcad#1263
    commands.append(browserCommand("set_image_reference_visible", {{QStringLiteral("name"), node.uid},
                                                        {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::Annotation: // mitcad#8137
    commands.append(browserCommand("edit_annotation", {{QStringLiteral("name"), node.uid}, {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::Notebook:
    commands.append(browserCommand("set_notebook_pins_visible", {{QStringLiteral("component"), node.component},
                                                      {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::NamedPlace:
    commands.append(browserCommand("edit_named_place", {{QStringLiteral("id"), node.uid}, {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::PointCloud: // mitcad#2240, in every mode as an image reference
    commands.append(browserCommand("set_point_cloud_visible", {{QStringLiteral("name"), node.uid},
                                                    {QStringLiteral("visible"), show}}));
    break;
  case BrowserNode::Type::Decal: // mitcad#2244, in every mode as an image reference
    commands.append(browserCommand("set_decal_visible", {{QStringLiteral("name"), node.uid}, {QStringLiteral("visible"), show}}));
    break;
  default:
    return false;
  }
  return true;
}

bool BrowserController::jointEyeCommands(const BrowserNode& node, bool show, QJsonArray& commands) const {
  if (!node.hasEye) {
    return false; // a rigid group's, a constraint set's or a motion link's row
  }
  const QJsonArray eye = mitcad::jointEyeCommands(
      m_snapshot, node.component, node.type == BrowserNode::Type::Joints ? QString() : node.uid, show);
  for (const QJsonValue& command : eye) {
    commands.append(command);
  }
  return !eye.isEmpty();
}

QJsonObject BrowserController::folderCommand(const BrowserNode& node, bool visible) {
  const DocumentSnapshot::Folder folder = node.type == BrowserNode::Type::Bodies ? DocumentSnapshot::Folder::Bodies
                                          : node.type == BrowserNode::Type::Sketches
                                              ? DocumentSnapshot::Folder::Sketches
                                          : node.type == BrowserNode::Type::Measurements
                                              ? DocumentSnapshot::Folder::Annotations
                                              : DocumentSnapshot::Folder::Construction;
  return browserCommand("set_folder_visible", {{QStringLiteral("component"), node.component},
                                    {QStringLiteral("folder"), DocumentSnapshot::folderKey(folder)},
                                    {QStringLiteral("visible"), visible}});
}

QStringList BrowserController::folderFeatures(const BrowserNode& node) const {
  QStringList uids;
  const bool sketches = node.type == BrowserNode::Type::Sketches;
  // The sketches the folder holds: not those shown under their features
  // (mitcad#1699).
  const QHash<QString, int> used = sketches && m_browser->consumeSketches()
                                       ? BrowserPanel::sketchUsers(m_snapshot, node.component)
                                       : QHash<QString, int>();
  for (const DocumentSnapshot::Feature& feature : m_snapshot.features) {
    if (feature.component == node.component && feature.isActive() &&
        (sketches ? feature.isAnySketch() && !used.contains(feature.uid) : feature.isConstruction())) {
      uids << feature.uid;
    }
  }
  return uids;
}

bool BrowserController::folderContentsShown(const BrowserNode& node) const {
  if (!node.visible) {
    return false; // the folder hidden by its eye (mitcad#1771)
  }
  if (node.type != BrowserNode::Type::Bodies) {
    const QStringList uids = folderFeatures(node);
    return std::any_of(uids.begin(), uids.end(), [this](const QString& uid) { return m_snapshot.isShown(uid); });
  }
  // The bodies without a Show When condition, which Show All and Hide All
  // change (mitcad#863); all of them when every one has a condition.
  bool anyVisible = false;
  bool freeShown = false;
  bool allConditioned = true;
  const DocumentSnapshot::Component* component = m_snapshot.component(node.component);
  for (const QString& uid : component != nullptr ? component->bodies : QStringList()) {
    const DocumentSnapshot::Body body = m_snapshot.bodies.value(uid);
    anyVisible = anyVisible || body.visible;
    if (body.visibleWhen.isEmpty()) {
      allConditioned = false;
      freeShown = freeShown || body.visible;
    }
  }
  return allConditioned ? anyVisible : freeShown;
}

void BrowserController::setFolderContents(const BrowserNode& node, bool show) {
  QJsonArray commands;
  QString label;
  QStringList kept;
  if (node.type == BrowserNode::Type::Bodies) {
    // Bodies with a Show When condition follow it (mitcad#863): Show All
    // and Hide All change the others.
    kept = conditionedBodies(node.component);
    const DocumentSnapshot::Component* component = m_snapshot.component(node.component);
    for (const QString& uid : component != nullptr ? component->bodies : QStringList()) {
      if (m_snapshot.bodies.value(uid).visibleWhen.isEmpty()) {
        commands.append(browserCommand("set_body_visible", {{QStringLiteral("uid"), uid}, {QStringLiteral("visible"), show}}));
      }
    }
    label = show ? tr("Show Bodies") : tr("Hide Bodies");
  } else {
    for (const QString& uid : folderFeatures(node)) {
      commands.append(browserCommand("set_feature_visible", {{QStringLiteral("uid"), uid}, {QStringLiteral("visible"), show}}));
    }
    const QString what = node.type == BrowserNode::Type::Sketches ? tr("Sketches") : tr("Construction");
    label = (show ? tr("Show %1") : tr("Hide %1")).arg(what);
  }
  // Show All shows a hidden folder too (mitcad#1771), in the same undo
  // step: what it shows is then in the view.
  if (show && !node.visible) {
    commands.append(folderCommand(node, true));
  }
  if (!kept.isEmpty()) {
    keptByConditions(label, node.path, kept);
    if (commands.isEmpty()) {
      m_host.showStatus(bodiesFollowConditions(kept), NoticeLevel::Information);
      return;
    }
  }
  if (commands.isEmpty()) {
    return; // an empty folder: nothing to change
  }
  if (m_host.runVisibilityCommands(commands, label)) {
    const QString verb = show ? QStringLiteral("shown") : QStringLiteral("hidden");
    const QString during = m_host.activeCommandName();
    qDebug().noquote() << (during.isEmpty()
                               ? QStringLiteral("Visibility %1: %2").arg(node.path, verb)
                               : QStringLiteral("Visibility %1: %2 (during %3)").arg(node.path, verb, during));
  }
}

void BrowserController::setAllSketches(const QString& occurrencePath, bool show) {
  // The components in scope: every one for the design, else the
  // occurrence's component and those placed in it, however deep.
  QStringList components;
  if (occurrencePath.isEmpty()) {
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      components << c.uid;
    }
  } else {
    const DocumentSnapshot::Occurrence* placed = occurrence(occurrencePath);
    if (placed == nullptr) {
      return;
    }
    std::function<void(const DocumentSnapshot::Occurrence&)> gather = [&](const DocumentSnapshot::Occurrence& o) {
      if (!components.contains(o.component)) {
        components << o.component;
      }
      for (const DocumentSnapshot::Occurrence& child : o.children) {
        gather(child);
      }
    };
    gather(*placed);
  }
  QJsonArray commands;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (feature.isAnySketch() && feature.isActive() && components.contains(feature.component) &&
        m_snapshot.isShown(feature.uid) != show) {
      commands.append(browserCommand("set_feature_visible", {{QStringLiteral("uid"), feature.uid},
                                                  {QStringLiteral("visible"), show}}));
    }
  }
  const int changed = static_cast<int>(commands.size());
  if (show) {
    // What it shows is then in the view (as a folder's Show All, mitcad#1771).
    for (const QString& component : std::as_const(components)) {
      if (!m_snapshot.folderShown(component, DocumentSnapshot::Folder::Sketches)) {
        commands.append(browserCommand("set_folder_visible",
                            {{QStringLiteral("component"), component},
                             {QStringLiteral("folder"), DocumentSnapshot::folderKey(DocumentSnapshot::Folder::Sketches)},
                             {QStringLiteral("visible"), true}}));
      }
    }
    if (!m_snapshot.showSketches) {
      commands.append(browserCommand("set_view_show", {{QStringLiteral("sketches"), true}}));
    }
  }
  const QString path = occurrencePath.isEmpty() ? QStringLiteral("Root") : occurrencePath;
  const QString verb = show ? QStringLiteral("shown") : QStringLiteral("hidden");
  if (commands.isEmpty()) {
    qDebug().noquote() << QStringLiteral("All sketches %1: already %2").arg(path, verb);
    return;
  }
  // One undo step for them all (a single change is the model's own step).
  if (m_host.runVisibilityCommands(commands, show ? tr("Show All Sketches") : tr("Hide All Sketches"))) {
    qDebug().noquote() << QStringLiteral("All sketches %1: %2 (%3)").arg(path, verb).arg(changed);
  }
}

void BrowserController::setRootContents(bool show) {
  // The root's own bodies and the occurrences placed in the root; what is
  // inside an occurrence keeps its light bulb, so that Show All brings back
  // the top level without the items hidden in it on purpose (mitcad#3090).
  // An occurrence of a linked design is one item here, shown or hidden as a
  // whole.
  QJsonArray commands;
  QStringList names;
  QStringList kept;
  const QString root = m_snapshot.components.isEmpty() ? QString() : m_snapshot.components.constFirst().uid;
  const DocumentSnapshot::Component* component = m_snapshot.component(root);
  for (const QString& uid : component != nullptr ? component->bodies : QStringList()) {
    const VisibilityTarget target = bodyTarget(uid);
    if (!target.condition.isEmpty()) {
      kept << target.name; // follows its Show When (mitcad#863)
    } else if (target.visible != show) {
      commands.append(browserCommand("set_body_visible", {{QStringLiteral("uid"), uid}, {QStringLiteral("visible"), show}}));
      names << target.name;
    }
  }
  for (const DocumentSnapshot::Occurrence& placed : std::as_const(m_snapshot.occurrences)) {
    if (!placed.visibleWhen.isEmpty()) {
      kept << placed.name;
    } else if (placed.visible != show) {
      commands.append(browserCommand("set_occurrence_visible",
                          {{QStringLiteral("occurrence"), placed.path}, {QStringLiteral("visible"), show}}));
      names << placed.name;
    }
  }
  const int changed = static_cast<int>(commands.size());
  // What Show All shows is then in the view (as a folder's Show All,
  // mitcad#1771).
  if (show && component != nullptr && !component->bodies.isEmpty() &&
      !m_snapshot.folderShown(root, DocumentSnapshot::Folder::Bodies)) {
    commands.append(browserCommand("set_folder_visible",
                        {{QStringLiteral("component"), root},
                         {QStringLiteral("folder"), DocumentSnapshot::folderKey(DocumentSnapshot::Folder::Bodies)},
                         {QStringLiteral("visible"), true}}));
  }
  const QString label = show ? tr("Show All") : tr("Hide All");
  const QString verb = show ? QStringLiteral("shown") : QStringLiteral("hidden");
  if (!kept.isEmpty()) {
    keptByConditions(label, QStringLiteral("Root"), kept);
  }
  if (commands.isEmpty()) {
    qDebug().noquote() << QStringLiteral("All Root: already %1").arg(verb);
    return;
  }
  // One undo step for them all (a single change is the model's own step).
  if (m_host.runVisibilityCommands(commands, label)) {
    qDebug().noquote() << QStringLiteral("All Root: %1 (%2): %3")
                              .arg(verb)
                              .arg(changed)
                              .arg(names.join(QStringLiteral(", ")));
  }
}

void BrowserController::showAllNested(const QString& occurrencePath) {
  QJsonArray commands;
  QStringList names;
  QStringList kept;
  // Shown when its light bulb is off; one with a Show When condition
  // follows it (mitcad#863).
  const auto show = [&](const VisibilityTarget& target) {
    if (!target.condition.isEmpty()) {
      kept << target.name;
    } else if (!target.visible) {
      commands.append(targetCommand(target, true));
      names << target.name;
    }
  };
  // A component's own bodies, once however often it is placed: their light
  // bulbs are the component's. Its Bodies folder hidden by its eye is shown
  // too, so that they are in the view (as a folder's Show All, mitcad#1771).
  QStringList hiddenFolders;
  QSet<QString> seenComponents;
  const auto showBodies = [&](const QString& uid) {
    const DocumentSnapshot::Component* component = m_snapshot.component(uid);
    if (component == nullptr || seenComponents.contains(uid)) {
      return;
    }
    seenComponents.insert(uid);
    for (const QString& body : component->bodies) {
      show(bodyTarget(body));
    }
    if (!component->bodies.isEmpty() && !m_snapshot.folderShown(uid, DocumentSnapshot::Folder::Bodies)) {
      hiddenFolders << uid;
    }
  };
  // An occurrence and what is placed in it. Its light bulb belongs to the
  // component it is placed in, so it is set once, by its own uid (the last
  // of its path), when that component is placed more than once. A linked
  // design's occurrence is one item: what is in it keeps the light bulbs of
  // the linked file.
  QSet<QString> seenOccurrences;
  std::function<void(const DocumentSnapshot::Occurrence&)> showOccurrence =
      [&](const DocumentSnapshot::Occurrence& placed) {
        const QString uid = placed.path.section(QLatin1Char('/'), -1);
        if (seenOccurrences.contains(uid)) {
          return;
        }
        seenOccurrences.insert(uid);
        // As occurrenceTarget, without its search of the whole tree.
        VisibilityTarget target;
        target.kind = VisibilityTarget::Kind::Occurrence;
        target.id = placed.path;
        target.name = placed.name;
        target.visible = placed.visible;
        target.condition = placed.visibleWhen;
        show(target);
        const DocumentSnapshot::Component* component = m_snapshot.component(placed.component);
        if (component != nullptr && (component->linked || !component->linkedIn.isEmpty())) {
          return;
        }
        showBodies(placed.component);
        for (const DocumentSnapshot::Occurrence& child : placed.children) {
          showOccurrence(child);
        }
      };
  if (occurrencePath.isEmpty()) {
    if (!m_snapshot.components.isEmpty()) {
      showBodies(m_snapshot.components.constFirst().uid);
    }
    for (const DocumentSnapshot::Occurrence& placed : std::as_const(m_snapshot.occurrences)) {
      showOccurrence(placed);
    }
  } else {
    const DocumentSnapshot::Occurrence* placed = occurrence(occurrencePath);
    if (placed == nullptr) {
      return;
    }
    // The hidden occurrences above it, so that what is shown is in the view
    // (mitcad#1995); nothing else of theirs.
    for (qsizetype end = occurrencePath.indexOf(QLatin1Char('/')); end >= 0;
         end = occurrencePath.indexOf(QLatin1Char('/'), end + 1)) {
      const VisibilityTarget parent = occurrenceTarget(occurrencePath.left(end));
      if (!parent.visible) {
        show(parent);
      }
    }
    showOccurrence(*placed);
  }
  for (const QString& component : std::as_const(hiddenFolders)) {
    commands.append(browserCommand("set_folder_visible",
                        {{QStringLiteral("component"), component},
                         {QStringLiteral("folder"), DocumentSnapshot::folderKey(DocumentSnapshot::Folder::Bodies)},
                         {QStringLiteral("visible"), true}}));
  }
  const QString label = tr("Show All, Including Nested");
  const QString path = occurrencePath.isEmpty() ? QStringLiteral("Root") : occurrencePath;
  if (!kept.isEmpty()) {
    keptByConditions(label, path, kept);
  }
  if (commands.isEmpty()) {
    qDebug().noquote() << QStringLiteral("All nested %1: already shown").arg(path);
    return;
  }
  // One undo step for them all (a single change is the model's own step).
  if (m_host.runVisibilityCommands(commands, label)) {
    qDebug().noquote() << QStringLiteral("All nested %1: shown (%2): %3")
                              .arg(path)
                              .arg(names.size())
                              .arg(names.join(QStringLiteral(", ")));
  }
}

bool BrowserController::showHiddenParents(const BrowserNode& node) {
  if (!node.hasEye || !node.visible || node.isolatedOut || node.hiddenParents.isEmpty()) {
    return false;
  }
  QJsonArray commands;
  QStringList names;
  for (const QString& path : node.hiddenParents) {
    commands.append(browserCommand("set_occurrence_visible",
                        {{QStringLiteral("occurrence"), path}, {QStringLiteral("visible"), true}}));
    // The occurrence's name: the last of the path's uids.
    const QString uid = path.section(QLatin1Char('/'), -1);
    QString name = uid;
    std::function<bool(const QVector<DocumentSnapshot::Occurrence>&)> find =
        [&](const QVector<DocumentSnapshot::Occurrence>& occurrences) {
          for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
            if (occurrence.path == path) {
              name = occurrence.name;
              return true;
            }
            if (find(occurrence.children)) {
              return true;
            }
          }
          return false;
        };
    find(m_snapshot.occurrences);
    names << name;
  }
  // Refused (a read-only window): nothing else happens, its light bulb
  // stays as it is.
  if (!m_host.runVisibilityCommands(commands, tr("Show %1").arg(names.join(QStringLiteral(", "))))) {
    return true;
  }
  qDebug().noquote() << QStringLiteral("Visibility %1: shown with its parents (%2)")
                            .arg(node.path, node.hiddenParents.join(QStringLiteral(", ")));
  return true;
}

bool BrowserController::toggleIsolated(const BrowserNode& node) {
  const Selection& isolation = m_snapshot.isolation;
  if (isolation.isEmpty() || !node.visible ||
      (node.type != BrowserNode::Type::Body && node.type != BrowserNode::Type::Bodies &&
       (node.type != BrowserNode::Type::Component || node.occurrence.isEmpty()))) {
    return false;
  }
  Selection items;
  QString verb;
  if (node.isolatedOut) {
    // Shown by its light bulb, hidden by the isolation alone: it joins it.
    items = isolationWith(node);
    verb = QStringLiteral("added");
  } else if (node.type != BrowserNode::Type::Bodies) {
    // Isolated on its own beside other items: it leaves the isolation,
    // unless that would leave nothing isolated (all shown again) or
    // something else still isolates it; then its light bulb hides it.
    for (const SelectionItem& entry : isolation) {
      if (!isolationEntryOf(entry, node)) {
        items << entry;
      }
    }
    if (items.size() == isolation.size() || items.isEmpty() || isolationShowsRow(items, node)) {
      return false;
    }
    verb = QStringLiteral("removed");
  } else {
    return false;
  }
  QJsonArray commands;
  commands.append(isolationCommand(items));
  if (m_host.runVisibilityCommands(commands, QString())) {
    qDebug().noquote() << QStringLiteral("Isolation: %1 %2").arg(verb, node.path);
  }
  return true;
}

Selection BrowserController::isolationTargets(const Selection& items) const {
  // browser/IsolationTargets (mitcad#4572), which the unit tests read too.
  return isolationTargetsOf(items);
}

SelectionItem BrowserController::componentIsolationTarget(const Selection& items) const {
  SelectionItem target;
  for (const SelectionItem& item : items) {
    const bool onBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                        item.kind == SelectKind::Vertex || item.kind == SelectKind::Body;
    // The root's geometry has no occurrence; one of another occurrence
    // makes the pick ambiguous.
    if (!onBody || item.owner.isEmpty() || item.occurrence.isEmpty() ||
        (target.isValid() && target.occurrence != item.occurrence)) {
      return SelectionItem();
    }
    if (!target.isValid()) {
      target.kind = SelectKind::Component;
      target.occurrence = item.occurrence;
      // The component the occurrence places: the body's own.
      target.owner = m_snapshot.bodies.value(item.owner).component;
    }
  }
  return target;
}

bool BrowserController::isolateItems(const Selection& items) {
  const Selection targets = isolationTargets(items);
  if (targets.isEmpty()) {
    return false;
  }
  QStringList described;
  for (const SelectionItem& target : targets) {
    described << target.logDescription();
  }
  // As a light bulb (mitcad#2769, GitHub mitcad/Mitcad#823): in every mode,
  // during a command outside its undo range, the preview and the picks
  // following what is shown. Logged only once the change applied; a
  // refusal says its reason where it is refused.
  const QString during = m_host.activeCommandName();
  if (!m_host.runVisibilityCommands(QJsonArray{isolationCommand(targets)}, QString())) {
    qDebug().noquote() << QStringLiteral("Isolate %1 refused").arg(described.join(QStringLiteral(", ")));
    return true;
  }
  qDebug().noquote() << (during.isEmpty() ? QStringLiteral("Isolated %1").arg(described.join(QStringLiteral(", ")))
                                          : QStringLiteral("Isolated %1 (during %2)")
                                                .arg(described.join(QStringLiteral(", ")), during));
  return true;
}

bool BrowserController::unisolate() {
  if (m_host.isolation().isEmpty()) {
    return false;
  }
  const QString during = m_host.activeCommandName();
  if (!m_host.runVisibilityCommands(QJsonArray{isolationCommand({})}, QString())) {
    qDebug().noquote() << "Unisolate refused";
    return true;
  }
  qDebug().noquote() << (during.isEmpty() ? QStringLiteral("Unisolated")
                                          : QStringLiteral("Unisolated (during %1)").arg(during));
  return true;
}

Selection BrowserController::isolationWith(const BrowserNode& node) const {
  Selection items = m_snapshot.isolation;
  SelectionItem added;
  added.occurrence = node.occurrence;
  if (node.type == BrowserNode::Type::Body) {
    added.kind = SelectKind::Body;
    added.owner = node.uid;
    items << added;
  } else if (node.type == BrowserNode::Type::Component) {
    added.kind = SelectKind::Component;
    items << added;
  } else if (node.type == BrowserNode::Type::Bodies) {
    const DocumentSnapshot::Component* component = m_snapshot.component(node.component);
    for (const QString& uid : component != nullptr ? component->bodies : QStringList()) {
      added.kind = SelectKind::Body;
      added.owner = uid;
      items << added;
    }
  }
  return items;
}

QString BrowserController::occurrenceCondition(const QString& path) const {
  const DocumentSnapshot::Occurrence* placed = occurrence(path);
  return placed != nullptr ? placed->visibleWhen : QString();
}

void BrowserController::conditionRemoved(const QString& name) {
  const QString message = tr("Show When of %1 removed – Undo brings it back").arg(name);
  m_host.showStatus(message, NoticeLevel::Information);
  qDebug().noquote() << QStringLiteral("Status: %1").arg(logname::text(message));
}

void BrowserController::keptByConditions(const QString& label, const QString& where, const QStringList& kept) {
  const QString names = kept.join(QStringLiteral(", "));
  qDebug().noquote() << QStringLiteral("%1%2: kept %3 following Show When: %4")
                            .arg(label, where.isEmpty() ? QString() : QStringLiteral(" %1").arg(where))
                            .arg(kept.size())
                            .arg(names);
  const QString message = tr("%1 left Show When in place for %2").arg(label, names);
  m_host.showStatus(message, NoticeLevel::Information);
  qDebug().noquote() << QStringLiteral("Status: %1").arg(logname::text(message));
}

QStringList BrowserController::conditionedBodies(const QString& owner) const {
  QStringList names;
  const DocumentSnapshot::Component* def = m_snapshot.component(owner);
  for (const QString& uid : def != nullptr ? def->bodies : QStringList()) {
    const DocumentSnapshot::Body body = m_snapshot.bodies.value(uid);
    if (!body.visibleWhen.isEmpty()) {
      names << (body.name.isEmpty() ? uid : body.name);
    }
  }
  return names;
}

QString BrowserController::leftToConditions(const QStringList& bodies) {
  return bodies.size() == 1
             ? tr("%1 follows its Show When and is left as it is.").arg(bodies.first())
             : tr("%1 follow their Show When and are left as they are.").arg(bodies.join(QStringLiteral(", ")));
}

QString BrowserController::bodiesFollowConditions(const QStringList& bodies) {
  return QStringLiteral("%1 %2").arg(leftToConditions(bodies),
                                     tr("Show When… on a body's row changes its condition."));
}

void BrowserController::optionsClicked(const BrowserNode& node) {
  const DocumentSnapshot::Component* def = m_snapshot.component(node.uid);
  if (def == nullptr) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Browser gear click %1").arg(node.path);
  editOptions(def->uid, def->name.isEmpty() ? node.name : def->name, node.occurrence);
}

void BrowserController::activate(const BrowserNode& node) {
  if (node.type != BrowserNode::Type::Component) {
    return;
  }
  // A linked component is never activated here (mitcad#3617): its control
  // is disabled and does nothing, or, with Preferences › Assembly's Start
  // Edit in Place from a linked component's row, it starts Edit in Place.
  // A component inside a design linked with its components (mitcad#3894):
  // that design edited in place with the component active.
  if (const QString owner = linkedOwnerOf(node); !owner.isEmpty()) {
    const QString component = node.component.isEmpty() ? node.uid : node.component;
    if (linkedRowControl(component).control == BrowserPanel::LinkedControl::EditInPlace) {
      editLinkedInPlace(component, QStringLiteral("row button"));
    } else {
      qDebug().noquote() << QStringLiteral("Browser linked control unavailable: %1").arg(node.path);
    }
    return;
  }
  if (!canChange()) {
    return;
  }
  if (m_snapshot.activeComponent == node.uid) {
    return;
  }
  // The Browser's folds follow from this row (mitcad#3417): a selection
  // set's link stands for the component's own row in its occurrence.
  expectActivation(node.uid, node.occurrence);
  if (m_host.runModelCommand(browserCommand("activate_component", {{QStringLiteral("component"), node.uid}}))) {
    qDebug().noquote() << QStringLiteral("Activated %1").arg(m_snapshot.componentName(node.uid));
  } else {
    dropActivation();
  }
}

QString BrowserController::linkedOwnerOf(const BrowserNode& node) const {
  if (node.type != BrowserNode::Type::Component || node.occurrence.isEmpty()) {
    return QString(); // the root is the design itself
  }
  return linkedSourceOwner(m_snapshot, node.component.isEmpty() ? node.uid : node.component);
}

LinkedSourceCommands BrowserController::linkedCommandsOf(const QString& owner) const {
  return linkedSourceCommands(m_snapshot, owner, m_host.designReadOnly(),
                              [this](const QString& link) { return m_host.linkWithoutAccess(link); });
}

BrowserPanel::LinkedRowControl BrowserController::linkedRowControl(const QString& component) const {
  BrowserPanel::LinkedRowControl row;
  const QString owner = linkedSourceOwner(m_snapshot, component);
  if (owner.isEmpty() || component == QStringLiteral("C0")) {
    return row;
  }
  const LinkedSourceCommands commands = linkedCommandsOf(owner);
  if (commands.editInPlace && browserLinkedRowEditInPlace()) {
    row.control = BrowserPanel::LinkedControl::EditInPlace;
    row.tooltip = tr("Edit in Place");
    return row;
  }
  // Disabled: what it is linked from, and the menu's source commands.
  row.control = BrowserPanel::LinkedControl::Unavailable;
  const DocumentSnapshot::Component* def = m_snapshot.component(owner);
  const QString name = def != nullptr && !def->name.isEmpty() ? def->name : m_snapshot.componentName(owner);
  const QString file = def != nullptr ? QFileInfo(def->link).fileName() : QString();
  // A component inside a design linked with its components (mitcad#3894):
  // the linked design that owns it named too.
  if (component != owner) {
    const DocumentSnapshot::Component* inner = m_snapshot.component(component);
    const QString part =
        inner != nullptr && !inner->name.isEmpty() ? inner->name : m_snapshot.componentName(component);
    if (commands.editInPlace) {
      row.tooltip =
          tr("%1, part of %2 from %3, cannot be activated here; its menu has Edit in Place and Open Linked Design")
              .arg(part, name, file);
    } else if (commands.open) {
      row.tooltip =
          tr("%1, part of %2 from %3, cannot be activated here; its menu has Open Linked Design").arg(part, name, file);
    } else {
      row.tooltip = tr("%1, part of %2 from %3, cannot be activated here").arg(part, name, file);
    }
    return row;
  }
  if (commands.editInPlace) {
    row.tooltip =
        tr("%1, linked from %2, cannot be activated here; its menu has Edit in Place and Open Linked Design")
            .arg(name, file);
  } else if (commands.open) {
    row.tooltip = tr("%1, linked from %2, cannot be activated here; its menu has Open Linked Design").arg(name, file);
  } else {
    row.tooltip = tr("%1, linked from %2, cannot be activated here").arg(name, file);
  }
  return row;
}

void BrowserController::editLinkedInPlace(const QString& component, const QString& how) {
  // Checked again now (mitcad#3617): the owner may have gone, the window
  // turned read-only or the link lost its access since the row was built;
  // MainWindow::editInPlace checks the file, the lock and the session. A
  // component inside a design linked with its components is edited as that
  // design with it active (mitcad#3657, mitcad#3894).
  const QString owner = linkedSourceOwner(m_snapshot, component);
  if (owner.isEmpty() || !linkedCommandsOf(owner).editInPlace) {
    qDebug().noquote() << QStringLiteral("Browser linked Edit in Place %1 (%2): not available").arg(component, how);
    return;
  }
  if (!canChange()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Browser linked Edit in Place %1 (%2)").arg(component, how);
  m_host.editInPlace(component);
}

void BrowserController::rename(const BrowserNode& node, const QString& name) {
  if (!canChange()) {
    m_browser->rebuild(m_snapshot, m_originShown); // puts the old name back
    return;
  }
  QJsonObject command;
  switch (node.type) {
  case BrowserNode::Type::Component:
    command = browserCommand("rename_component", {{QStringLiteral("component"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::Body:
    command = browserCommand("rename_body", {{QStringLiteral("uid"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::Sketch:
  case BrowserNode::Type::Datum:
  case BrowserNode::Type::Joint:
  case BrowserNode::Type::Feature:
    command = browserCommand("rename_feature", {{QStringLiteral("uid"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::NamedView:
    command = browserCommand("rename_named_view",
                  {{QStringLiteral("name"), node.uid.mid(6)}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::Analysis:
    command = browserCommand("rename_analysis", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::MotionStudy:
    command = browserCommand("edit_motion_study", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::ContactSet:
    command = browserCommand("edit_contact_set", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::Position: // mitcad#3705: the projections made in it keep it
    command = browserCommand("rename_assembly_position",
                  {{QStringLiteral("position"), node.name}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::DisplayState: // mitcad#5530: the named views that bring it follow
    command = browserCommand("rename_display_state", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::Drawing: // mitcad#707
    command = browserCommand("edit_drawing", {{QStringLiteral("drawing"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::ImageReference: // mitcad#782
    command = browserCommand("rename_image_reference", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::Annotation: // mitcad#8137
    command = browserCommand("edit_annotation", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::Page:
    command = browserCommand("rename_page", {{QStringLiteral("id"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::PageFolder: { // in the folder it is in
    const QString parent = node.uid.contains(QLatin1Char('/')) ? node.uid.section(QLatin1Char('/'), 0, -2) + QLatin1Char('/')
                                                              : QString();
    command = browserCommand("rename_page_folder", {{QStringLiteral("component"), node.component},
                                         {QStringLiteral("path"), node.uid},
                                         {QStringLiteral("to"), parent + name}});
    break;
  }
  case BrowserNode::Type::NamedPlace:
    command = browserCommand("edit_named_place", {{QStringLiteral("id"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::PointCloud: // mitcad#2240: its deviations follow it
    command = browserCommand("rename_point_cloud", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::Decal: // mitcad#2244
    command = browserCommand("rename_decal", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::ExplodeView: // mitcad#2113
    command = browserCommand("edit_explode_view", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::SketchBlock: // mitcad#2110
    command = browserCommand("rename_sketch_block", {{QStringLiteral("block"), node.uid}, {QStringLiteral("name"), name}});
    break;
  case BrowserNode::Type::SelectionSet: // mitcad#2192: a taken name is refused
    command = browserCommand("rename_selection_set", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::ConstructionSet: // mitcad#2514: a taken name is refused
    command = browserCommand("rename_construction_set", {{QStringLiteral("name"), node.uid}, {QStringLiteral("new_name"), name}});
    break;
  case BrowserNode::Type::CamSetup: // mitcad#1013
    command = browserCommand("cam_setup_edit", {{QStringLiteral("setup"), node.uid.toInt()},
                                     {QStringLiteral("changes"), QJsonObject{{QStringLiteral("name"), name}}}});
    break;
  case BrowserNode::Type::CamOperation:
    command = browserCommand("cam_operation_edit", {{QStringLiteral("operation"), node.uid.toInt()},
                                         {QStringLiteral("changes"), QJsonObject{{QStringLiteral("name"), name}}}});
    break;
  case BrowserNode::Type::CamPattern: { // PT2: one edit of its setup's patterns
    const QJsonObject setup = m_snapshot.camSetup(node.camSetup.toInt());
    const int index = node.uid.section(QLatin1Char(':'), 1).toInt();
    QJsonObject pattern = setup.value(QStringLiteral("patterns")).toArray().at(index).toObject();
    pattern.insert(QStringLiteral("name"), name);
    command = browserCommand("cam_setup_edit",
                  {{QStringLiteral("setup"), node.camSetup.toInt()},
                   {QStringLiteral("changes"),
                    QJsonObject{{QStringLiteral("patterns"), cam::patternsWith(setup, index, pattern)}}}});
    break;
  }
  // A folder of bodies or of components (mitcad#2103), of sketches or of
  // construction geometry (mitcad#7754): refused when the component has a
  // folder of that name there.
  case BrowserNode::Type::BodyFolder:
  case BrowserNode::Type::ComponentFolder:
  case BrowserNode::Type::SketchFolder:
  case BrowserNode::Type::ConstructionFolder:
    command = browserCommand(node.type == BrowserNode::Type::BodyFolder           ? "rename_body_folder"
                             : node.type == BrowserNode::Type::SketchFolder       ? "rename_sketch_folder"
                             : node.type == BrowserNode::Type::ConstructionFolder ? "rename_construction_folder"
                                                                                  : "rename_occurrence_folder",
                  {{QStringLiteral("component"), node.component},
                   {QStringLiteral("folder"), node.uid},
                   {QStringLiteral("name"), name}});
    break;
  default:
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(command, &result)) {
    qDebug().noquote() << QStringLiteral("Renamed %1 to %2").arg(node.name, name);
    // A component's only, default-named body takes its name (mitcad#291);
    // the browser and the timeline show it after the refresh.
    const QJsonObject body = result.value(QStringLiteral("renamed_body")).toObject();
    if (!body.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Renamed body %1 with its component to %2")
                                .arg(body.value(QStringLiteral("uid")).toString(),
                                     body.value(QStringLiteral("name")).toString());
    }
  } else {
    m_browser->rebuild(m_snapshot, m_originShown);
  }
}

void BrowserController::editNameFormula(const BrowserNode& node) {
  const bool component = node.type == BrowserNode::Type::Component;
  if ((!component && node.type != BrowserNode::Type::Body) || !canChange()) {
    return;
  }
  const ParameterSource* source = parameterSourceOf(m_browser);
  if (source == nullptr || !source->query) {
    return;
  }
  QString name;
  QString formula;
  if (component) {
    const DocumentSnapshot::Component* def = m_snapshot.component(node.uid);
    name = def != nullptr ? def->name : m_snapshot.componentName(node.uid);
    formula = def != nullptr ? def->nameFormula : QString();
  } else {
    const auto body = m_snapshot.bodies.constFind(node.uid);
    name = body != m_snapshot.bodies.cend() ? body->name : node.name;
    formula = body != m_snapshot.bodies.cend() ? body->nameFormula : QString();
  }
  // A name without a formula yet starts as a text of itself, to be built on
  // (`'Panel'` → `'Panel ' & Width`).
  if (formula.isEmpty()) {
    QString quoted = name;
    quoted.replace(QLatin1Char('\''), QStringLiteral("''"));
    formula = QLatin1Char('\'') + quoted + QLatin1Char('\'');
  }
  ParameterFieldOptions options;
  options.kind = ParameterKind::Text;
  options.label = component ? tr("Component name") : tr("Body name");
  // A dialog would end the Formula Editor's own: no Add User Parameter….
  options.create = false;
  FormulaEditor dialog(*source, options, formula, m_browser->window());
  qDebug().noquote() << QStringLiteral("Browser name formula of %1: %2").arg(name, formula);
  while (execDialog(&dialog) == QDialog::Accepted) {
    const QString chosen = dialog.expression();
    const QJsonObject command =
        component ? browserCommand("rename_component", {{QStringLiteral("component"), node.uid}, {QStringLiteral("formula"), chosen}})
                  : browserCommand("rename_body", {{QStringLiteral("uid"), node.uid}, {QStringLiteral("formula"), chosen}});
    QJsonObject result;
    if (m_host.runPreviewCommand(command, &result)) {
      m_host.commandApplied(command);
      qDebug().noquote() << QStringLiteral("Named %1 by the formula %2: %3")
                                .arg(name, chosen, result.value(QStringLiteral("name")).toString());
      return;
    }
    if (m_host.lastCancelled()) {
      return;
    }
    // Refused (it cannot be evaluated, gives an empty name or a taken one):
    // the name stays, and the editor stays open with the reason.
    qDebug().noquote() << QStringLiteral("Name formula refused: %1").arg(logname::text(m_host.lastError()));
    sheetWarning(&dialog, dialog.windowTitle(), modelMessage(m_host.lastError()));
  }
}

void BrowserController::renameFeature(const QString& uid, const QString& name) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr || feature->name == name || !canChange()) {
    return;
  }
  const QString old = feature->name;
  if (m_host.runModelCommand(browserCommand("rename_feature", {{QStringLiteral("uid"), uid}, {QStringLiteral("name"), name}}))) {
    qDebug().noquote() << QStringLiteral("Renamed %1 to %2").arg(old, name);
  }
}

void BrowserController::browserDoubleClicked(const BrowserNode& node) {
  switch (node.type) {
  case BrowserNode::Type::Sketch:
  case BrowserNode::Type::Datum:
  case BrowserNode::Type::Joint:
  case BrowserNode::Type::Feature:
  case BrowserNode::Type::SheetRules:
    m_host.editFeature(node.uid);
    break;
  case BrowserNode::Type::Component:
    // A linked component's row in a design whose preset is Assembly
    // (mitcad#3617, by its root's policy): Edit in Place, when Preferences ›
    // Assembly starts it from the row and it is available; a rename
    // otherwise, as on every other row.
    // A component inside a design linked with its components: that design
    // with it active (mitcad#3894).
    if (const QString owner = linkedOwnerOf(node);
        !owner.isEmpty() && m_snapshot.designPreset == QStringLiteral("assembly") &&
        linkedRowControl(node.component.isEmpty() ? node.uid : node.component).control ==
            BrowserPanel::LinkedControl::EditInPlace) {
      editLinkedInPlace(node.component.isEmpty() ? node.uid : node.component, QStringLiteral("double-click"));
      break;
    }
    if (canChange()) {
      m_browser->startRename(node);
    }
    break;
  case BrowserNode::Type::Body:
    if (canChange()) {
      m_browser->startRename(node);
    }
    break;
  case BrowserNode::Type::Measurements: // the Annotations folder (mitcad#702)
    m_host.openAnnotations();
    break;
  case BrowserNode::Type::FlatPattern:
    editFlatPattern(node.uid);
    break;
  case BrowserNode::Type::Units:
    changeUnits();
    break;
  case BrowserNode::Type::ExportOnSave:
    m_host.editExportOnSave();
    break;
  case BrowserNode::Type::NamedView:
    m_host.showNamedView(node.uid);
    break;
  case BrowserNode::Type::Analysis:
    m_host.editAnalysis(node.uid);
    break;
  case BrowserNode::Type::MotionStudy:
    m_host.openMotionStudy(node.uid);
    break;
  case BrowserNode::Type::ContactSet:
    m_host.editContactSet(node.uid);
    break;
  case BrowserNode::Type::Position: // mitcad#3705: the design shown there
    showPosition(node);
    break;
  case BrowserNode::Type::DisplayState: // mitcad#5530: the display as saved
    applyDisplayState(node.uid);
    break;
  case BrowserNode::Type::Drawing: // mitcad#707: its sheet over the view
    m_host.openDrawing(node.uid);
    break;
  case BrowserNode::Type::ImageReference: // mitcad#782: its panel
    m_host.editImageReference(node.uid);
    break;
  case BrowserNode::Type::Annotation: // mitcad#8137: its editor
    m_host.runNotebookAction(QStringLiteral("annotation_edit"), node.uid, node.component);
    break;
  case BrowserNode::Type::OpenTodos:
    m_host.runNotebookAction(QStringLiteral("todos"), QString(), node.component);
    break;
  case BrowserNode::Type::InstructionsPage:
    m_host.runNotebookAction(QStringLiteral("instructions"), QString(), node.component);
    break;
  case BrowserNode::Type::Page:
    m_host.runNotebookAction(QStringLiteral("open"), node.uid, node.component);
    break;
  case BrowserNode::Type::NamedPlace:
    m_host.runNotebookAction(QStringLiteral("show_place"), node.uid, node.component);
    break;
  case BrowserNode::Type::PointCloud: // mitcad#2240: Move Point Cloud's panel
    if (canChange()) {
      m_host.movePointCloud(node.uid);
    }
    break;
  case BrowserNode::Type::Decal: // mitcad#2244: its panel
    m_host.editDecal(node.uid);
    break;
  case BrowserNode::Type::ExplodeView: // mitcad#2113: shown exploded, or assembled again
    m_host.showExplodeView(m_host.shownExplodeView() == node.uid ? QString() : node.uid);
    break;
  case BrowserNode::Type::SketchBlock: // mitcad#2110: in a sketch of its own
    if (canChange()) {
      m_host.editSketchBlock(node.uid);
    }
    break;
  case BrowserNode::Type::SimulationStudy: // mitcad#1335: the study's settings
    // One that cannot be opened here (mitcad#7998) says why instead.
    m_host.runSimulationAction(QStringLiteral("edit"), node.uid);
    break;
  case BrowserNode::Type::SimulationItem: // its support's or load's panel
    m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
    break;
  case BrowserNode::Type::CamSetup: // mitcad#1013: their panels
    m_host.editCamSetup(node.uid.toInt());
    break;
  case BrowserNode::Type::CamOperation:
  case BrowserNode::Type::CamOperationTool:
    m_host.editCamOperation(node.uid.toInt());
    break;
  case BrowserNode::Type::CamManualCode: // mitcad#2506: its setup's panel, which lists the blocks
    m_host.editCamSetup(node.camSetup.toInt());
    break;
  case BrowserNode::Type::CamPointsProfile: // mitcad#2767: Points Profile on it
    m_host.editCamPointsProfile(node.camSetup.toInt(), node.uid.section(QLatin1Char(':'), 1).toInt());
    break;
  case BrowserNode::Type::CamPattern: // PT2: Pattern on it
    m_host.editCamPattern(node.camSetup.toInt(), node.uid.section(QLatin1Char(':'), 1).toInt());
    break;
  case BrowserNode::Type::PurchasedItem: // mitcad#5005: Edit Purchased Item…
    build::editPurchasedItem(m_host, m_window, node.uid);
    break;
  default:
    break;
  }
}

void BrowserController::namedViewClicked(const BrowserNode& node) {
  // The view, as the row's Show View and its double-click show it.
  if (node.type == BrowserNode::Type::NamedView) {
    m_host.showNamedView(node.uid);
  }
}

void BrowserController::showPosition(const BrowserNode& node) {
  if (canChange() &&
      m_host.runModelCommand(browserCommand("show_assembly_position", {{QStringLiteral("position"), node.name}}))) {
    qDebug().noquote() << QStringLiteral("Showed position %1").arg(node.name);
  }
}

void BrowserController::capturePositionAgain(const BrowserNode& node) {
  if (canChange() &&
      m_host.runModelCommand(browserCommand("recapture_assembly_position", {{QStringLiteral("position"), node.name}}))) {
    qDebug().noquote() << QStringLiteral("Captured position %1 again").arg(node.name);
  }
}

void BrowserController::editFlatPattern(const QString& body) {
  if (canChange()) {
    m_host.startCommand(QStringLiteral("sheet.flat_pattern"), {SelectionItem{SelectKind::Body, body, QString(), QString()}},
                        nullptr);
  }
}

bool BrowserController::keyDeletesModel() {
  // While a drawing is open the Delete key is its views' (mitcad#707).
  if (!m_host.isDrawingOpen()) {
    return true;
  }
  m_host.showStatus(tr("The Delete key deletes the drawing's views while it is open: close the drawing to "
                       "delete model items."),
                    NoticeLevel::Error);
  return false;
}

void BrowserController::deleteKeyed(const QVector<BrowserNode>& nodes) {
  const bool drawings = std::all_of(nodes.begin(), nodes.end(), [](const BrowserNode& node) {
    return node.type == BrowserNode::Type::Drawing;
  });
  if (drawings || keyDeletesModel()) {
    deleteNodes(nodes);
  }
}

void BrowserController::deleteFeatureKeyed(const QStringList& uids) {
  if (keyDeletesModel()) {
    deleteFeatures(uids, true);
  }
}

namespace {

// Whether `node` is one of the selected rows (the same row, not another row
// of its item).
bool rowSelected(const QVector<BrowserNode>& selected, const BrowserNode& node) {
  return std::any_of(selected.begin(), selected.end(), [&node](const BrowserNode& other) {
    return other.type == node.type && other.uid == node.uid && other.occurrence == node.occurrence &&
           other.sketch == node.sketch && other.feature == node.feature && other.selectionSet == node.selectionSet;
  });
}

} // namespace

void BrowserController::deleteNode(const BrowserNode& node) {
  const QVector<BrowserNode> selected = m_browser->selectedNodes();
  // Not the selection sets' links selected with an item's own row
  // (mitcad#2219).
  deleteNodes(rowSelected(selected, node) ? BrowserPanel::rowsToDelete(selected, node) : QVector<BrowserNode>{node});
}

QStringList BrowserController::featuresToSuppress(const QString& uid, const BrowserNode& row) const {
  QStringList features;
  if (row.isValid()) {
    const QVector<BrowserNode> selected = m_browser->selectedNodes();
    if (rowSelected(selected, row)) {
      // A feature has a row under each sketch it uses: each feature once.
      for (const BrowserNode& node : BrowserPanel::rowsToDelete(selected, row)) {
        if ((node.type == BrowserNode::Type::Feature || node.type == BrowserNode::Type::Joint) &&
            !features.contains(node.uid)) {
          features.append(node.uid);
        }
      }
    }
  } else {
    features = m_timeline->selectedFeatures();
  }
  if (!features.contains(uid)) {
    features = QStringList{uid};
  }
  // The folded cell of an operation's mounts stands for all their joints
  // (mitcad#7328).
  if (!row.isValid()) {
    const QStringList cells = features;
    for (const QString& cell : cells) {
      const QStringList mounts = m_timeline->mountCellMounts(cell);
      for (const QString& component : mounts) {
        const QString joint = mountOfComponent(m_snapshot, component).value(QStringLiteral("joint")).toString();
        if (!joint.isEmpty() && !features.contains(joint)) {
          features.append(joint);
        }
      }
    }
  }
  return features;
}

void BrowserController::deleteNodes(const QVector<BrowserNode>& allNodes) {
  // A selection set's member rows (mitcad#2219): their links go, as Remove
  // from Set, never their items; the other rows as they are.
  QVector<BrowserNode> nodes;
  QVector<BrowserNode> links;
  for (const BrowserNode& node : allNodes) {
    (node.isSetMember() ? links : nodes).append(node);
  }
  if (!links.isEmpty()) {
    removeSetMembers(links);
  }
  if (nodes.isEmpty()) {
    return;
  }
  QStringList features, names, skipped, bodies;
  Selection bodyItems;
  QJsonArray commands;
  // CAM setups deleted take their operations with them (mitcad#1013).
  QStringList camSetups;
  // A lathe setup's blocks of manual G-code (mitcad#2532) and points
  // profiles (mitcad#2817), by setup id: the blocks' places in its
  // `manual_code` and the profiles' ids, taken out by one edit of the
  // setup, so that neither undoes the other.
  struct LatheRows {
    QVector<int> blocks;
    QVector<int> profiles;
  };
  QMap<int, LatheRows> latheRows;
  QStringList latheNames;
  // The operations deleted, by setup id, in the order they go.
  QMap<int, QVector<int>> operationsGone;
  // Toolpath patterns deleted (PT2), by setup id: their places in its
  // `patterns`, taken out by one edit of the setup before any operation
  // goes; their operations stay, cut once.
  QMap<int, QVector<int>> patternsGone;
  QStringList patternNames;
  for (const BrowserNode& node : nodes) {
    if (node.type == BrowserNode::Type::CamSetup) {
      camSetups << node.uid;
    }
  }
  for (const BrowserNode& node : nodes) {
    QJsonObject command;
    QString name = node.name;
    switch (node.type) {
    case BrowserNode::Type::FlatPattern:
      command = browserCommand("remove_flat_pattern", {{QStringLiteral("body"), node.uid}});
      name = tr("the flat pattern of %1").arg(m_host.model().bodyName(node.uid));
      break;
    case BrowserNode::Type::Body:
      // Only the body goes (mitcad#1287), as Delete Body in the view: a
      // Remove Body feature; the feature that made it stays, deleted from
      // its own row.
      if (!bodies.contains(node.uid)) {
        bodies.append(node.uid);
        bodyItems.append(SelectionItem{SelectKind::Body, node.uid, QString(), QString()});
      }
      continue;
    case BrowserNode::Type::Sketch:
    case BrowserNode::Type::Datum:
    case BrowserNode::Type::Joint:
    case BrowserNode::Type::Feature:
    case BrowserNode::Type::SheetRules:
      if (m_snapshot.feature(node.uid)) { features.append(node.uid); continue; }
      break;
    case BrowserNode::Type::Component:
      if (!node.occurrence.isEmpty()) {
        command = browserCommand("delete_occurrence", {{QStringLiteral("occurrence"), node.occurrence}});
      }
      break;
    case BrowserNode::Type::NamedView:
      if (node.uid.startsWith(QStringLiteral("named:"))) {
        command = browserCommand("delete_named_view", {{QStringLiteral("name"), node.uid.mid(6)}});
        name = tr("named view %1").arg(node.name);
      }
      break;
    case BrowserNode::Type::Analysis:
      command = browserCommand("delete_analysis", {{QStringLiteral("name"), node.uid}});
      name = tr("analysis %1").arg(node.name);
      break;
    case BrowserNode::Type::MotionStudy:
      command = browserCommand("delete_motion_study", {{QStringLiteral("name"), node.uid}});
      name = tr("motion study %1").arg(node.name);
      break;
    case BrowserNode::Type::ContactSet:
      command = browserCommand("delete_contact_set", {{QStringLiteral("name"), node.uid}});
      name = tr("contact set %1").arg(node.name);
      break;
    case BrowserNode::Type::Position: // mitcad#3705: its projections stay where they are shown
      command = browserCommand("delete_assembly_position", {{QStringLiteral("position"), node.name}});
      name = tr("position %1").arg(node.name);
      break;
    case BrowserNode::Type::DisplayState: // mitcad#5530: the named views keep their cameras
      command = browserCommand("delete_display_state", {{QStringLiteral("name"), node.uid}});
      name = tr("display state %1").arg(node.name);
      break;
    case BrowserNode::Type::PurchasedItem: // mitcad#5005: its row of the Bill of Materials goes
      command = browserCommand("remove_purchased_item", {{QStringLiteral("designation"), node.uid}});
      name = tr("purchased item %1").arg(node.uid);
      break;
    case BrowserNode::Type::Drawing: // mitcad#707
      command = browserCommand("delete_drawing", {{QStringLiteral("drawing"), node.uid}});
      name = tr("drawing %1").arg(node.name);
      break;
    case BrowserNode::Type::ImageReference: // mitcad#782
      command = browserCommand("delete_image_reference", {{QStringLiteral("name"), node.uid}});
      name = tr("image reference %1").arg(node.name);
      break;
    case BrowserNode::Type::Annotation: // mitcad#8137
      command = browserCommand("delete_annotation", {{QStringLiteral("name"), node.uid}});
      name = tr("annotation %1").arg(node.name);
      break;
    case BrowserNode::Type::Page: // its to-dos with it
      command = browserCommand("delete_page", {{QStringLiteral("id"), node.uid}});
      name = tr("page %1").arg(node.name);
      break;
    case BrowserNode::Type::PageFolder: // its pages with it
      command = browserCommand("delete_page_folder", {{QStringLiteral("component"), node.component},
                                           {QStringLiteral("path"), node.uid}});
      name = tr("folder %1 with its pages").arg(node.name);
      break;
    case BrowserNode::Type::NamedPlace:
      command = browserCommand("delete_named_place", {{QStringLiteral("id"), node.uid}});
      name = tr("Named Place %1").arg(node.name);
      break;
    case BrowserNode::Type::PointCloud: // mitcad#2240
      command = browserCommand("delete_point_cloud", {{QStringLiteral("name"), node.uid}});
      name = tr("point cloud %1").arg(node.name);
      break;
    case BrowserNode::Type::Decal: // mitcad#2244
      command = browserCommand("delete_decal", {{QStringLiteral("name"), node.uid}});
      name = tr("decal %1").arg(node.name);
      break;
    case BrowserNode::Type::ExplodeView: // mitcad#2113: the design stays as it is
      command = browserCommand("remove_explode_view", {{QStringLiteral("name"), node.uid}});
      name = tr("explode view %1").arg(node.name);
      break;
    case BrowserNode::Type::SketchBlock: // mitcad#2110: refused in words while it has instances
      command = browserCommand("remove_sketch_block", {{QStringLiteral("block"), node.uid}});
      name = tr("block %1").arg(node.name);
      break;
    case BrowserNode::Type::SelectionSet: // mitcad#2192: the set alone, never its items
      command = browserCommand("delete_selection_set", {{QStringLiteral("name"), node.uid}});
      name = tr("selection set %1").arg(node.name);
      break;
    case BrowserNode::Type::ConstructionSet: // mitcad#2514: the set alone; its items go back to their folders
      command = browserCommand("delete_construction_set", {{QStringLiteral("name"), node.uid}});
      name = tr("construction set %1").arg(node.name);
      break;
    case BrowserNode::Type::CenterOfMass: // mitcad#1094: display state, as its light bulb
      command = browserCommand("delete_center_of_mass");
      name = tr("the Center of Mass marker");
      break;
    case BrowserNode::Type::SimulationStudy: // mitcad#1335
      command = browserCommand("delete_simulation_study", {{QStringLiteral("name"), node.uid}});
      name = tr("simulation study %1").arg(node.uid);
      break;
    case BrowserNode::Type::SimulationItem:
      // The study without it, one undo step of its own.
      m_host.runSimulationAction(QStringLiteral("delete"), node.feature, node.featureType, node.uid);
      continue;
    case BrowserNode::Type::CamSetup: // mitcad#1013
      command = browserCommand("cam_setup_delete", {{QStringLiteral("setup"), node.uid.toInt()}});
      name = tr("setup %1 with its operations").arg(node.name);
      break;
    case BrowserNode::Type::CamOperation:
      if (camSetups.contains(node.camSetup)) {
        continue;
      }
      command = browserCommand("cam_operation_delete", {{QStringLiteral("operation"), node.uid.toInt()}});
      name = tr("operation %1").arg(node.name);
      if (!commands.contains(command)) {
        operationsGone[node.camSetup.toInt()].append(node.uid.toInt());
      }
      break;
    case BrowserNode::Type::CamManualCode: { // mitcad#2532: one edit of its setup, below
      const int block = cam::manualBlockOf(node.uid);
      if (camSetups.contains(node.camSetup) || block < 0) {
        continue;
      }
      QVector<int>& blocks = latheRows[node.camSetup.toInt()].blocks;
      if (!blocks.contains(block)) {
        blocks.append(block);
        latheNames.append(tr("manual G-code %1").arg(node.name));
      }
      continue;
    }
    case BrowserNode::Type::CamPattern: { // PT2: one edit of its setup, below
      bool known = false;
      const int pattern = node.uid.section(QLatin1Char(':'), 1).toInt(&known);
      if (camSetups.contains(node.camSetup) || !known) {
        continue;
      }
      QVector<int>& gone = patternsGone[node.camSetup.toInt()];
      if (!gone.contains(pattern)) {
        gone.append(pattern);
        patternNames.append(tr("pattern %1 (its operations stay)").arg(node.name));
      }
      continue;
    }
    case BrowserNode::Type::CamPointsProfile: { // mitcad#2817: with the blocks, one edit of its setup
      bool known = false;
      const int profile = node.uid.section(QLatin1Char(':'), 1).toInt(&known);
      if (camSetups.contains(node.camSetup) || !known) {
        continue;
      }
      QVector<int>& profiles = latheRows[node.camSetup.toInt()].profiles;
      if (!profiles.contains(profile)) {
        profiles.append(profile);
        latheNames.append(tr("points profile %1").arg(node.name));
      }
      continue;
    }
    default:
      break;
    }
    if (command.isEmpty()) skipped.append(node.name);
    else if (!commands.contains(command)) { commands.append(command); names.append(name); }
  }
  if (!latheRows.isEmpty()) {
    // Each setup's blocks and profiles out by one cam_setup_edit, before
    // any operation goes: the blocks that stay may follow it until the
    // model moves them. A profile that an operation deleted with it
    // follows goes after that operation (mitcad#2817): the model refuses a
    // profile in use, naming its operations; that edit moves the blocks
    // as the model does.
    QJsonArray first, last;
    for (auto it = latheRows.cbegin(); it != latheRows.cend(); ++it) {
      const QJsonObject setup = m_snapshot.camSetup(it.key());
      const QVector<int> gone = operationsGone.value(it.key());
      bool afterOperations = false;
      for (const QJsonValue& value : setup.value(QStringLiteral("operations")).toArray()) {
        const QJsonObject op = value.toObject();
        const QJsonValue followed =
            op.value(QStringLiteral("turning")).toObject().value(QStringLiteral("profile"));
        if (followed.isDouble() && it->profiles.contains(followed.toInt()) &&
            gone.contains(op.value(QStringLiteral("id")).toInt())) {
          afterOperations = true;
        }
      }
      const QJsonObject lathe =
          cam::latheWithout(setup, it->blocks, it->profiles, afterOperations ? gone : QVector<int>{});
      (afterOperations ? last : first)
          .append(browserCommand("cam_setup_edit", {{QStringLiteral("setup"), it.key()},
                                         {QStringLiteral("changes"), cam::manualChanges(setup, lathe)}}));
    }
    for (const QJsonValue& command : std::as_const(commands)) {
      first.append(command);
    }
    for (const QJsonValue& command : std::as_const(last)) {
      first.append(command);
    }
    commands = first;
    names = latheNames + names;
  }
  if (!patternsGone.isEmpty()) {
    // Each setup's patterns out by one cam_setup_edit, first: an operation
    // deleted with its pattern is in no pattern by then.
    QJsonArray first;
    for (auto it = patternsGone.cbegin(); it != patternsGone.cend(); ++it) {
      QJsonObject setup = m_snapshot.camSetup(it.key());
      QVector<int> places = it.value();
      std::sort(places.begin(), places.end(), std::greater<int>());
      for (const int place : std::as_const(places)) {
        setup.insert(QStringLiteral("patterns"), cam::patternsWithout(setup, place));
      }
      first.append(browserCommand("cam_setup_edit", {{QStringLiteral("setup"), it.key()},
                                          {QStringLiteral("changes"),
                                           QJsonObject{{QStringLiteral("patterns"),
                                                        setup.value(QStringLiteral("patterns")).toArray()}}}}));
    }
    for (const QJsonValue& command : std::as_const(commands)) {
      first.append(command);
    }
    commands = first;
    names = patternNames + names;
  }
  if (!bodies.isEmpty() && features.isEmpty() && commands.isEmpty() && skipped.isEmpty()) {
    deleteBodies(bodyItems); // Delete Body's undo step and log
    return;
  }
  deleteTargets(features, commands, names, skipped, bodies);
}

// ---------------------------------------------------------------------------
// CAM (mitcad#1013)

int BrowserController::camIndex(const BrowserNode& node) const {
  const QJsonArray rows = node.type == BrowserNode::Type::CamSetup
                              ? m_snapshot.camSetups
                              : m_snapshot.camSetup(node.camSetup.toInt()).value(QStringLiteral("operations")).toArray();
  for (int i = 0; i < rows.size(); ++i) {
    if (QString::number(rows.at(i).toObject().value(QStringLiteral("id")).toInt()) == node.uid) {
      return i;
    }
  }
  return -1;
}

void BrowserController::moveCamSetup(const BrowserNode& node, int index) {
  if (index < 0 || index >= m_snapshot.camSetups.size() || !canChange()) {
    return;
  }
  if (m_host.runModelCommand(browserCommand("cam_setup_move", {{QStringLiteral("setup"), node.uid.toInt()},
                                                    {QStringLiteral("index"), index}}))) {
    qDebug().noquote() << QStringLiteral("CAM setup %1 moved to %2").arg(node.name).arg(index + 1);
  }
}

void BrowserController::moveCamOperation(const BrowserNode& node, int setup, int index) {
  if (index < 0 || !canChange()) {
    return;
  }
  QJsonObject command = browserCommand("cam_operation_move", {{QStringLiteral("operation"), node.uid.toInt()},
                                                   {QStringLiteral("index"), index}});
  if (QString::number(setup) != node.camSetup) {
    command.insert(QStringLiteral("setup"), setup);
  }
  QJsonObject result;
  if (m_host.runModelCommand(command, &result)) {
    qDebug().noquote() << QStringLiteral("CAM operation %1 moved to %2 of %3")
                              .arg(node.name)
                              .arg(index + 1)
                              .arg(m_snapshot.camSetup(setup).value(QStringLiteral("name")).toString());
    // Into another setup: its points profile stayed in the one it left.
    QStringList picks;
    for (const QJsonValue& name : result.value(QStringLiteral("needs_picks")).toArray()) {
      picks << name.toString();
    }
    if (!picks.isEmpty()) {
      m_host.showStatus(tr("Pick the geometry of: %1.").arg(picks.join(QStringLiteral(", "))), NoticeLevel::Warning);
    }
  }
}

void BrowserController::moveCamManualCode(const BrowserNode& node, const BrowserNode& target, BrowserDrop place) {
  if (!canChange()) {
    return;
  }
  const int setupId = node.camSetup.toInt();
  const QJsonObject setup = m_snapshot.camSetup(setupId);
  const bool after = place == BrowserDrop::After;
  cam::ManualDrop drop = cam::ManualDrop::ProgramStart;
  int index = -1;
  switch (target.type) {
  case BrowserNode::Type::CamSetup:
    break;
  case BrowserNode::Type::CamOperation:
    drop = after ? cam::ManualDrop::AfterOperation : cam::ManualDrop::BeforeOperation;
    index = camIndex(target);
    break;
  case BrowserNode::Type::CamManualCode:
    drop = after ? cam::ManualDrop::AfterBlock : cam::ManualDrop::BeforeBlock;
    index = cam::manualBlockOf(target.uid);
    break;
  default:
    return;
  }
  const QString setupName = setup.value(QStringLiteral("name")).toString();
  const QJsonObject lathe = cam::manualCodeMoved(setup, cam::manualBlockOf(node.uid), drop, index);
  if (lathe.isEmpty()) {
    qDebug().noquote() << QStringLiteral("CAM manual G-code %1 stays in its place in %2").arg(node.name, setupName);
    return;
  }
  const QJsonArray commands{browserCommand("cam_setup_edit", {{QStringLiteral("setup"), setupId},
                                                   {QStringLiteral("changes"), cam::manualChanges(setup, lathe)}})};
  if (!m_host.runNamedModelCommands(commands, tr("Move %1").arg(node.name))) {
    return;
  }
  // Where it went: after as many of the setup's operations (0: the start).
  int operationsBefore = 0;
  if (drop == cam::ManualDrop::BeforeOperation || drop == cam::ManualDrop::AfterOperation) {
    operationsBefore = drop == cam::ManualDrop::AfterOperation ? index + 1 : index;
  } else if (drop != cam::ManualDrop::ProgramStart) {
    operationsBefore = cam::manualPlacesInOrder(setup).value(index);
  }
  const QJsonArray operations = setup.value(QStringLiteral("operations")).toArray();
  const QString where =
      operationsBefore > 0 && operationsBefore <= operations.size()
          ? QStringLiteral("after %1")
                .arg(operations.at(operationsBefore - 1).toObject().value(QStringLiteral("name")).toString())
          : QStringLiteral("to the program start");
  qDebug().noquote() << QStringLiteral("CAM manual G-code %1 moved %2 of %3").arg(node.name, where, setupName);
}

void BrowserController::camDropped(const BrowserNode& source, const BrowserNode& target) {
  // Onto an operation: into its place (in its setup); onto a setup: last
  // in it.
  qDebug().noquote() << QStringLiteral("Browser CAM drop: %1 onto %2").arg(source.name, target.name);
  if (target.type == BrowserNode::Type::CamOperation) {
    moveCamOperation(source, target.camSetup.toInt(), std::max(0, camIndex(target)));
    return;
  }
  const int setup = target.uid.toInt();
  int count = static_cast<int>(m_snapshot.camSetup(setup).value(QStringLiteral("operations")).toArray().size());
  if (target.uid == source.camSetup) {
    --count; // it is one of them
  }
  moveCamOperation(source, setup, std::max(0, count));
}

// ---------------------------------------------------------------------------
// Folders in the Browser (mitcad#2103)

QStringList BrowserController::menuOccurrences(const BrowserNode& node) const {
  const QString parent = browser_order::parentPath(node.occurrence);
  QStringList paths;
  for (const SelectionItem& item : m_shownItems) {
    if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() &&
        browser_order::parentPath(item.occurrence) == parent && !paths.contains(item.occurrence)) {
      paths << item.occurrence;
    }
  }
  return paths.contains(node.occurrence) ? paths : QStringList{node.occurrence};
}

void BrowserController::removeComponents(const BrowserNode& node) {
  if (!canChange()) {
    return;
  }
  // The rows selected with it, wherever they are placed; what is in one of
  // them goes with it.
  QStringList selected;
  for (const SelectionItem& item : m_shownItems) {
    if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() && !selected.contains(item.occurrence)) {
      selected << item.occurrence;
    }
  }
  if (!selected.contains(node.occurrence)) {
    selected = {node.occurrence};
  }
  QJsonArray commands;
  for (const QString& path : std::as_const(selected)) {
    const bool inside = std::any_of(selected.cbegin(), selected.cend(), [&path](const QString& other) {
      return path.startsWith(other + QLatin1Char('/'));
    });
    if (!inside) {
      commands.append(browserCommand("remove_component", {{QStringLiteral("occurrence"), path}}));
    }
  }
  const int count = static_cast<int>(commands.size());
  const bool done = count == 1 ? m_host.runModelCommand(commands.first().toObject())
                               : m_host.runModelCommands(commands, tr("Remove %n Component(s)", nullptr, count));
  const QString what = count == 1 ? node.name : QStringLiteral("%1 components").arg(count);
  if (!done) {
    qDebug().noquote() << QStringLiteral("Remove Component of %1 refused: %2")
                              .arg(what, logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  qDebug().noquote() << QStringLiteral("Remove Component of %1: done").arg(what);
}

QStringList BrowserController::folderOccurrences(const BrowserNode& folder) const {
  return browser_order::groupOf(browser_order::siblingsIn(m_snapshot, folder.occurrence), folder.uid);
}

QHash<QString, QString> BrowserController::bodyFoldersOf(const QString& component) const {
  QHash<QString, QString> folders;
  const DocumentSnapshot::Component* def = m_snapshot.component(component);
  for (const QString& uid : def != nullptr ? def->bodies : QStringList()) {
    folders.insert(uid, m_snapshot.bodies.value(uid).folder);
  }
  return folders;
}

QHash<QString, QString> BrowserController::featureFoldersOf(bool sketches, const QString& component) const {
  QHash<QString, QString> folders;
  for (const DocumentSnapshot::Feature& feature : m_snapshot.features) {
    if (feature.component == component && (sketches ? feature.isAnySketch() : feature.isConstruction())) {
      folders.insert(feature.uid, feature.folder);
    }
  }
  return folders;
}

QStringList BrowserController::featureFolderNames(bool sketches, const QString& component) const {
  QStringList names;
  for (const DocumentSnapshot::Feature& feature : m_snapshot.features) {
    if (feature.component == component && !feature.folder.isEmpty() && !names.contains(feature.folder) &&
        (sketches ? feature.isAnySketch() : feature.isConstruction())) {
      names << feature.folder;
    }
  }
  return browser_order::orderedFolders(
      names, m_snapshot.folderOrderOf(component, sketches ? QStringLiteral("sketches") : QStringLiteral("construction")));
}

QStringList BrowserController::featureFolderRows(const BrowserNode& folder) const {
  BrowserNode holder = folder;
  holder.type = folder.type == BrowserNode::Type::SketchFolder ? BrowserNode::Type::Sketches
                                                               : BrowserNode::Type::Construction;
  QStringList uids;
  for (const QString& uid : folderFeatures(holder)) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (feature != nullptr && feature->folder == folder.uid &&
        m_snapshot.constructionSetOf(folder.component, uid).isEmpty()) {
      uids << uid;
    }
  }
  return uids;
}

QStringList BrowserController::menuFolderFeatures(const BrowserNode& node) const {
  const auto takes = [&node](const BrowserNode& row) {
    return row.type == node.type && row.component == node.component && BrowserPanel::movesToComponent(row) &&
           row.constructionSet.isEmpty() && row.feature.isEmpty();
  };
  if (!takes(node)) {
    return {};
  }
  QStringList uids;
  for (const BrowserNode& selected : m_browser->selectedNodes()) {
    if (takes(selected) && !uids.contains(selected.uid)) {
      uids << selected.uid;
    }
  }
  return uids.contains(node.uid) ? uids : QStringList{node.uid};
}

void BrowserController::moveFeaturesToFolder(bool sketches, const QString& component, const QString& at,
                                             const QStringList& features, const QString& folder, bool renameNext) {
  if (features.isEmpty() || !canChange()) {
    return;
  }
  const QJsonArray commands =
      browser_order::featureFolderCommands(sketches, featureFoldersOf(sketches, component), features, folder);
  if (commands.isEmpty()) {
    return;
  }
  if (!folder.isEmpty()) {
    pickRows(Selection(), QStringList()); // as for occurrences
  }
  const int count = static_cast<int>(commands.size());
  QString label;
  if (sketches) {
    label = folder.isEmpty() ? tr("Take %n Sketch(es) out of their Folder", nullptr, count)
                             : tr("Move %n Sketch(es) to %1", nullptr, count).arg(folder);
  } else {
    label = folder.isEmpty() ? tr("Take %n Construction Item(s) out of their Folder", nullptr, count)
                             : tr("Move %n Construction Item(s) to %1", nullptr, count).arg(folder);
  }
  if (!m_host.runModelCommands(commands, label)) {
    return;
  }
  const QString one = sketches ? QStringLiteral("1 sketch") : QStringLiteral("1 construction item");
  const QString many = sketches ? QStringLiteral("%1 sketches") : QStringLiteral("%1 construction items");
  const QString what = count == 1 ? one : many.arg(count);
  qDebug().noquote() << (folder.isEmpty() ? QStringLiteral("Took %1 out of their folder").arg(what)
                                          : QStringLiteral("Moved %1 to %2").arg(what, folder));
  if (renameNext) {
    BrowserNode row;
    row.type = sketches ? BrowserNode::Type::SketchFolder : BrowserNode::Type::ConstructionFolder;
    row.uid = folder;
    row.name = folder;
    row.occurrence = at;
    m_browser->startRename(row);
  }
}

void BrowserController::moveOccurrencesToFolder(const QStringList& paths, const QString& folder, bool renameNext) {
  if (paths.isEmpty() || !canChange()) {
    return;
  }
  const QString parent = browser_order::parentPath(paths.first());
  const QJsonArray commands =
      browser_order::occurrenceFolderCommands(browser_order::siblingsIn(m_snapshot, parent), paths, folder);
  if (commands.isEmpty()) {
    return;
  }
  if (!folder.isEmpty()) {
    // Into a folder that stays as it is, closed at first: the rows moved
    // are no longer selected, so that nothing opens it to show them.
    pickRows(Selection(), QStringList());
  }
  const int count = static_cast<int>(commands.size());
  const QString label = folder.isEmpty() ? tr("Take %n Component(s) out of their Folder", nullptr, count)
                                         : tr("Move %n Component(s) to %1", nullptr, count).arg(folder);
  if (!m_host.runModelCommands(commands, label)) {
    return;
  }
  const QString what = count == 1 ? QStringLiteral("1 component") : QStringLiteral("%1 components").arg(count);
  qDebug().noquote() << (folder.isEmpty() ? QStringLiteral("Took %1 out of their folder").arg(what)
                                          : QStringLiteral("Moved %1 to %2").arg(what, folder));
  if (renameNext) {
    BrowserNode row;
    row.type = BrowserNode::Type::ComponentFolder;
    row.uid = folder;
    row.name = folder;
    row.occurrence = parent;
    m_browser->startRename(row);
  }
}

void BrowserController::moveBodiesToFolder(const QString& component, const QString& at, const QStringList& bodies,
                                           const QString& folder, bool renameNext) {
  if (bodies.isEmpty() || !canChange()) {
    return;
  }
  const QJsonArray commands = browser_order::bodyFolderCommands(bodyFoldersOf(component), bodies, folder);
  if (commands.isEmpty()) {
    return;
  }
  if (!folder.isEmpty()) {
    pickRows(Selection(), QStringList()); // as for occurrences
  }
  const int count = static_cast<int>(commands.size());
  const QString label = folder.isEmpty() ? tr("Take %n Body(ies) out of their Folder", nullptr, count)
                                         : tr("Move %n Body(ies) to %1", nullptr, count).arg(folder);
  if (!m_host.runModelCommands(commands, label)) {
    return;
  }
  const QString what = count == 1 ? QStringLiteral("1 body") : QStringLiteral("%1 bodies").arg(count);
  qDebug().noquote() << (folder.isEmpty() ? QStringLiteral("Took %1 out of their folder").arg(what)
                                          : QStringLiteral("Moved %1 to %2").arg(what, folder));
  if (renameNext) {
    BrowserNode row;
    row.type = BrowserNode::Type::BodyFolder;
    row.uid = folder;
    row.name = folder;
    row.occurrence = at;
    m_browser->startRename(row);
  }
}

void BrowserController::dissolveFolder(const BrowserNode& folder) {
  if (!canChange()) {
    return;
  }
  QJsonArray commands;
  if (folder.type == BrowserNode::Type::ComponentFolder) {
    commands = browser_order::occurrenceFolderCommands(browser_order::siblingsIn(m_snapshot, folder.occurrence),
                                                       folderOccurrences(folder), QString());
  } else if (folder.type == BrowserNode::Type::SketchFolder || folder.type == BrowserNode::Type::ConstructionFolder) {
    // Everything in it (mitcad#7754), in timeline order: also what is after
    // the timeline marker or in a construction set, which would bring the
    // folder back.
    const bool sketches = folder.type == BrowserNode::Type::SketchFolder;
    const QHash<QString, QString> folders = featureFoldersOf(sketches, folder.component);
    QStringList features;
    for (const DocumentSnapshot::Feature& feature : m_snapshot.features) {
      if (folders.value(feature.uid) == folder.uid) {
        features << feature.uid;
      }
    }
    commands = browser_order::featureFolderCommands(sketches, folders, features, QString());
  } else {
    const QHash<QString, QString> folders = bodyFoldersOf(folder.component);
    QStringList bodies;
    for (auto it = folders.cbegin(); it != folders.cend(); ++it) {
      if (it.value() == folder.uid) {
        bodies << it.key();
      }
    }
    commands = browser_order::bodyFolderCommands(folders, bodies, QString());
  }
  if (!commands.isEmpty() && m_host.runNamedModelCommands(commands, tr("Dissolve Folder %1").arg(folder.name))) {
    qDebug().noquote() << QStringLiteral("Dissolved folder %1").arg(folder.name);
  }
}

// ---------------------------------------------------------------------------
// Selection sets (mitcad#2192)

QJsonArray BrowserController::selectionSetMembers(const Selection& items) const {
  // The Browser's selected rows show the selection: a feature's row there
  // stands for the feature, which the items give as its body.
  QJsonArray members = setMembersOf(m_browser->selectedNodes());
  if (members.isEmpty()) {
    members = setMembersOf(items);
  }
  return members;
}

QJsonArray BrowserController::menuSetMembers(const BrowserNode& node) const {
  const QVector<BrowserNode> selected = m_browser->selectedNodes();
  const QJsonObject own = setMemberOf(node);
  const QJsonArray members = setMembersOf(selected);
  return members.contains(own) ? members : QJsonArray{own};
}

void BrowserController::createSelectionSet(const QJsonArray& members) {
  if (members.isEmpty() || !canChange()) {
    return;
  }
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("add_selection_set", {{QStringLiteral("members"), members}}), &result)) {
    return;
  }
  const QString name = result.value(QStringLiteral("name")).toString();
  QStringList texts;
  for (const QJsonValue& member : members) {
    texts << setMemberText(member.toObject());
  }
  qDebug().noquote() << QStringLiteral("Created selection set %1: %2").arg(name, texts.join(QStringLiteral(", ")));
  // Its row, its name selected for typing in place.
  BrowserNode row;
  row.type = BrowserNode::Type::SelectionSet;
  row.uid = name;
  row.name = name;
  m_browser->startRename(row);
}

namespace {

// The path of the first occurrence of `component` among `occurrences` and
// those in them; empty when none places it (the root's rows have none).
QString firstPathOf(const QVector<DocumentSnapshot::Occurrence>& occurrences, const QString& component) {
  for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
    if (occurrence.component == component) {
      return occurrence.path;
    }
    const QString inside = firstPathOf(occurrence.children, component);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return QString();
}

} // namespace

void BrowserController::createConstructionSet(const QString& component, const QString& occurrence) {
  if (!canChange()) {
    return;
  }
  const QString target = component.isEmpty() ? m_snapshot.activeComponent : component;
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("add_construction_set", {{QStringLiteral("component"), target}}), &result)) {
    return;
  }
  const QString name = result.value(QStringLiteral("name")).toString();
  const DocumentSnapshot::Component* def = m_snapshot.component(target);
  qDebug().noquote() << QStringLiteral("Created construction set %1 in %2")
                            .arg(name, def != nullptr && !def->name.isEmpty() ? def->name : target);
  // Its row, its name selected for typing in place.
  BrowserNode row;
  row.type = BrowserNode::Type::ConstructionSet;
  row.uid = name;
  row.name = name;
  row.component = target;
  row.occurrence = !occurrence.isEmpty() || target == QStringLiteral("C0")
                       ? occurrence
                       : firstPathOf(m_snapshot.occurrences, target);
  m_browser->startRename(row);
}

void BrowserController::activateConstructionSet(const QString& name) {
  if (canChange() && m_host.runModelCommand(browserCommand("activate_construction_set", {{QStringLiteral("name"), name}}))) {
    qDebug().noquote() << QStringLiteral("Activated construction set %1").arg(name);
  }
}

void BrowserController::deactivateConstructionSet() {
  const QString active = m_snapshot.activeConstructionSet();
  if (active.isEmpty() || !canChange()) {
    return;
  }
  if (m_host.runModelCommand(browserCommand("deactivate_construction_set"))) {
    qDebug().noquote() << QStringLiteral("Deactivated construction set %1").arg(active);
  }
}

namespace {

// A construction set's member for a row: a body's, a sketch's or a
// construction feature's; empty for any other row (a joint origin is no
// construction geometry).
QJsonObject constructionMemberOf(const BrowserNode& node) {
  if (node.isSetMember()) {
    return QJsonObject();
  }
  if (node.type == BrowserNode::Type::Body) {
    return QJsonObject{{QStringLiteral("body"), node.uid}};
  }
  if (node.type == BrowserNode::Type::Sketch ||
      (node.type == BrowserNode::Type::Datum && node.featureType != QStringLiteral("joint_origin"))) {
    return QJsonObject{{QStringLiteral("feature"), node.uid}};
  }
  return QJsonObject();
}

} // namespace

void BrowserController::moveToConstructionSet(const QString& set, const BrowserNode& node) {
  if (!canChange()) {
    return;
  }
  // The row and the rows of the same component selected with it.
  QJsonArray members{constructionMemberOf(node)};
  for (const BrowserNode& selected : m_browser->selectedNodes()) {
    const QJsonObject member = constructionMemberOf(selected);
    if (selected.component == node.component && !member.isEmpty() && !members.contains(member)) {
      members.append(member);
    }
  }
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("set_construction_set_members",
                                 {{QStringLiteral("name"), set}, {QStringLiteral("add"), members}}),
                             &result)) {
    qDebug().noquote() << QStringLiteral("Construction set %1: %2 members")
                              .arg(set)
                              .arg(result.value(QStringLiteral("members")).toInt());
  }
}

void BrowserController::removeFromConstructionSets(const BrowserNode& node) {
  if (!canChange()) {
    return;
  }
  // The row and the rows of the same component selected with it, each
  // out of its own set.
  QHash<QString, QJsonArray> bySet;
  QStringList order;
  QVector<BrowserNode> rows{node};
  for (const BrowserNode& selected : m_browser->selectedNodes()) {
    if (selected.component == node.component) {
      rows.append(selected);
    }
  }
  for (const BrowserNode& row : std::as_const(rows)) {
    const QJsonObject member = constructionMemberOf(row);
    if (row.constructionSet.isEmpty() || member.isEmpty() || bySet.value(row.constructionSet).contains(member)) {
      continue;
    }
    if (!bySet.contains(row.constructionSet)) {
      order << row.constructionSet;
    }
    bySet[row.constructionSet].append(member);
  }
  for (const QString& set : std::as_const(order)) {
    QJsonObject result;
    if (m_host.runModelCommand(browserCommand("set_construction_set_members",
                                   {{QStringLiteral("name"), set}, {QStringLiteral("remove"), bySet.value(set)}}),
                               &result)) {
      qDebug().noquote() << QStringLiteral("Construction set %1: %2 members")
                                .arg(set)
                                .arg(result.value(QStringLiteral("members")).toInt());
    }
  }
}

void BrowserController::selectSet(const QString& name) {
  Selection items;
  QStringList features;
  for (const BrowserNode& node : m_browser->setMemberNodes(name)) {
    if (node.type == BrowserNode::Type::Feature) {
      if (!features.contains(node.uid)) {
        features << node.uid;
      }
    } else if (const SelectionItem item = node.item(); item.isValid() && !items.contains(item)) {
      items << item;
    }
  }
  pickRows(items, features);
  qDebug().noquote() << QStringLiteral("Selected selection set %1: %2 item(s)").arg(name).arg(items.size() + features.size());
}

void BrowserController::changeSetMembers(const QString& name, bool replace) {
  if (!canChange()) {
    return;
  }
  const QJsonArray members = selectionSetMembers(m_shownItems);
  if (members.isEmpty()) {
    m_host.showStatus(tr("Select bodies, components, sketches or features to put in %1.").arg(name),
                      NoticeLevel::Information);
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("set_selection_set_members",
                                 {{QStringLiteral("name"), name},
                                  {replace ? QStringLiteral("members") : QStringLiteral("add"), members}}),
                             &result)) {
    qDebug().noquote() << QStringLiteral("Selection set %1: %2 members")
                              .arg(name)
                              .arg(result.value(QStringLiteral("members")).toInt());
  }
}

void BrowserController::addDroppedToSet(const QVector<BrowserNode>& sources, const QString& set) {
  // The rows' items linked (mitcad#3261): the model adds those the set has
  // not yet, after its members, in one undo step; nothing moves.
  const QJsonArray members = setDropMembers(sources, m_browser->setMemberNodes(set));
  if (members.isEmpty() || !canChange()) {
    return;
  }
  QStringList texts;
  for (const QJsonValue& member : members) {
    texts << setMemberText(member.toObject());
  }
  qDebug().noquote() << QStringLiteral("Dropped on selection set %1: %2").arg(set, texts.join(QStringLiteral(", ")));
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("set_selection_set_members",
                                 {{QStringLiteral("name"), set}, {QStringLiteral("add"), members}}),
                             &result)) {
    qDebug().noquote() << QStringLiteral("Selection set %1: %2 members")
                              .arg(set)
                              .arg(result.value(QStringLiteral("members")).toInt());
  }
}

void BrowserController::removeFromSet(const BrowserNode& member) { removeSetMembers({member}); }

int BrowserController::setMemberCount(const QString& name) const {
  for (const QJsonValue& value : m_snapshot.selectionSets) {
    const QJsonObject set = value.toObject();
    if (set.value(QStringLiteral("name")).toString() == name) {
      return static_cast<int>(set.value(QStringLiteral("members")).toArray().size());
    }
  }
  return 0;
}

void BrowserController::clearSet(const QString& name) {
  if (setMemberCount(name) == 0 || !canChange()) {
    return;
  }
  if (m_host.runModelCommand(browserCommand("set_selection_set_members",
                                 {{QStringLiteral("name"), name}, {QStringLiteral("members"), QJsonArray()}}))) {
    qDebug().noquote() << QStringLiteral("Cleared selection set %1").arg(name);
  }
}

void BrowserController::removeSet(const BrowserNode& set) {
  if (!canChange()) {
    return;
  }
  // An empty set goes at once; one with items asks, as removing it is
  // easily taken for deleting them (mitcad#3268). Either way one undo step.
  const int members = setMemberCount(set.uid);
  if (members > 0) {
    qDebug().noquote() << QStringLiteral("Remove Set %1: %2 items stay?").arg(set.uid).arg(members);
    QMessageBox box(QMessageBox::Question, tr("Remove Set"), tr("Remove the selection set %1?").arg(set.name),
                    QMessageBox::Cancel, m_window);
    box.setInformativeText(tr("Its %n item(s) will stay in the design.", nullptr, members));
    QPushButton* remove = box.addButton(tr("Remove Set"), QMessageBox::AcceptRole);
    box.setDefaultButton(remove);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() != remove) {
      qDebug().noquote() << QStringLiteral("Remove Set %1 cancelled").arg(set.uid);
      return;
    }
  }
  deleteNodes({set});
}

void BrowserController::findSetInBrowser(const QString& name) {
  const qsizetype members = m_browser->setMemberNodes(name).size();
  if (m_browser->revealSetMembers(name)) {
    qDebug().noquote() << QStringLiteral("Found the %1 members of %2 in the browser").arg(members).arg(name);
  } else {
    m_host.showStatus(tr("The items of this set have nothing in the browser."), NoticeLevel::Information);
  }
}

void BrowserController::removeSetMembers(const QVector<BrowserNode>& members) {
  const QJsonArray commands = setMemberRemovals(members);
  if (commands.isEmpty() || !canChange()) {
    return;
  }
  // Each set's row names, for the log ("Removed Block, Sketch1 from
  // selection set Favourites").
  QStringList sets;
  QVector<QStringList> names;
  for (const BrowserNode& member : members) {
    if (!member.isSetMember() || setMemberOf(member).isEmpty()) {
      continue;
    }
    qsizetype at = sets.indexOf(member.selectionSet);
    if (at < 0) {
      at = sets.size();
      sets << member.selectionSet;
      names.append(QStringList());
    }
    if (!names[at].contains(member.name)) {
      names[at] << member.name;
    }
  }
  // One undo step, also for links in several sets.
  const bool done = commands.size() == 1
                        ? m_host.runModelCommand(commands.first().toObject())
                        : m_host.runModelCommands(commands, tr("Change Selection Sets"));
  if (done) {
    for (qsizetype i = 0; i < sets.size(); ++i) {
      qDebug().noquote() << QStringLiteral("Removed %1 from selection set %2")
                                .arg(names.at(i).join(QStringLiteral(", ")), sets.at(i));
    }
  }
}

void BrowserController::reorderOccurrences(const QStringList& paths, const QString& folder, const QString& anchor,
                                           bool after) {
  if (paths.isEmpty() || !canChange()) {
    return;
  }
  const QVector<browser_order::Sibling> siblings =
      browser_order::siblingsIn(m_snapshot, browser_order::parentPath(paths.first()));
  const QJsonArray commands = browser_order::moveCommands(siblings, paths, folder, anchor, after);
  if (commands.isEmpty()) {
    return;
  }
  QStringList names;
  bool refiled = false;
  for (const browser_order::Sibling& sibling : siblings) {
    if (paths.contains(sibling.path)) {
      names << sibling.name;
      refiled = refiled || sibling.folder != folder;
    }
  }
  QString anchorName;
  for (const browser_order::Sibling& sibling : siblings) {
    if (sibling.path == anchor) {
      anchorName = sibling.name;
    }
  }
  const int count = static_cast<int>(names.size());
  QString label;
  if (refiled) {
    label = count == 1 ? (folder.isEmpty() ? tr("Take %1 out of its Folder").arg(names.first())
                                           : tr("Move %1 to %2").arg(names.first(), folder))
                       : (folder.isEmpty() ? tr("Take %n Component(s) out of their Folder", nullptr, count)
                                           : tr("Move %n Component(s) to %1", nullptr, count).arg(folder));
  } else {
    label = count == 1 ? tr("Reorder %1").arg(names.first()) : tr("Reorder %n Component(s)", nullptr, count);
  }
  if (m_host.runNamedModelCommands(commands, label)) {
    qDebug().noquote() << QStringLiteral("Reordered %1 %2 %3")
                              .arg(names.join(QStringLiteral(", ")),
                                   anchor.isEmpty() ? QStringLiteral("to the end of")
                                   : after          ? QStringLiteral("after")
                                                    : QStringLiteral("before"),
                                   anchor.isEmpty() ? (folder.isEmpty() ? QStringLiteral("the components") : folder)
                                                    : anchorName);
  }
}

void BrowserController::reorderFolders(const QVector<BrowserNode>& folders, const BrowserNode& anchor, bool after) {
  if (folders.isEmpty() || !canChange()) {
    return;
  }
  QStringList names;
  for (const BrowserNode& folder : folders) {
    names << folder.uid;
  }
  const QString list = BrowserPanel::folderList(anchor);
  const QJsonObject command = browser_order::folderReorderCommand(
      anchor.component, list, m_browser->foldersBeside(anchor), m_snapshot.folderOrderOf(anchor.component, list), names,
      anchor.uid, after);
  if (command.isEmpty()) {
    return;
  }
  QJsonArray commands;
  commands.append(command);
  const int count = static_cast<int>(names.size());
  if (m_host.runNamedModelCommands(commands, count == 1 ? tr("Reorder %1").arg(names.first())
                                                        : tr("Reorder %n Folder(s)", nullptr, count))) {
    qDebug().noquote() << QStringLiteral("Reordered %1 %2 %3")
                              .arg(names.join(QStringLiteral(", ")),
                                   after ? QStringLiteral("after") : QStringLiteral("before"), anchor.uid);
  }
}

void BrowserController::rowsDropped(const QVector<BrowserNode>& sources, const BrowserNode& target,
                                    BrowserDrop place) {
  if (sources.isEmpty()) {
    return;
  }
  if (sources.first().type == BrowserNode::Type::CamManualCode) {
    // A block of manual G-code within its setup (mitcad#2532).
    moveCamManualCode(sources.first(), target, place);
    return;
  }
  if (!BrowserPanel::folderList(sources.first()).isEmpty()) {
    reorderFolders(sources, target, place == BrowserDrop::After); // mitcad#8211
    return;
  }
  if (place == BrowserDrop::Into && BrowserPanel::movesToComponent(sources.first())) {
    // Body, sketch and construction rows into a component (mitcad#3413).
    moveDropped(sources, target);
    return;
  }
  if (place == BrowserDrop::Into) {
    // Into another parent (mitcad#3194).
    reparentDropped(sources, target);
    return;
  }
  if (place != BrowserDrop::Onto) {
    // Before or after a sibling's row (mitcad#2104), in its group.
    QStringList paths;
    for (const BrowserNode& source : sources) {
      paths << source.occurrence;
    }
    reorderOccurrences(paths, target.folder, target.occurrence, place == BrowserDrop::After);
    return;
  }
  if (sources.first().type == BrowserNode::Type::Component) {
    QStringList paths;
    for (const BrowserNode& source : sources) {
      paths << source.occurrence;
    }
    // Onto a folder's row: into it; onto the parent's row: out of their
    // folders.
    moveOccurrencesToFolder(paths, target.type == BrowserNode::Type::ComponentFolder ? target.uid : QString());
    return;
  }
  QStringList bodies;
  for (const BrowserNode& source : sources) {
    if (!bodies.contains(source.uid)) {
      bodies << source.uid;
    }
  }
  if (sources.first().type == BrowserNode::Type::Sketch || sources.first().type == BrowserNode::Type::Datum) {
    // Onto a folder's row of their own Sketches or Construction folder:
    // into it; onto that folder: out of their folders (mitcad#7754).
    const bool into =
        target.type == BrowserNode::Type::SketchFolder || target.type == BrowserNode::Type::ConstructionFolder;
    moveFeaturesToFolder(sources.first().type == BrowserNode::Type::Sketch, sources.first().component,
                         sources.first().occurrence, bodies, into ? target.uid : QString());
    return;
  }
  moveBodiesToFolder(sources.first().component, sources.first().occurrence, bodies,
                     target.type == BrowserNode::Type::BodyFolder ? target.uid : QString());
}

browser_order::ParentVerdicts BrowserController::parentVerdicts(const QStringList& occurrences) {
  browser_order::ParentVerdicts verdicts;
  if (!m_host.canChangeModel()) {
    const QString readOnly = m_host.readOnlyReason();
    verdicts.problems << (readOnly.isEmpty() ? m_host.changeBlockedReason() : readOnly);
    return verdicts;
  }
  try {
    QJsonObject answer = m_host.model().queryObject(browser_order::reparentQuery(occurrences));
    // With the rest of their rigid group, as Move to Component offers it
    // first (the drop asks).
    if (const QStringList group = browser_order::rigidGroup(answer); !group.isEmpty()) {
      answer = m_host.model().queryObject(browser_order::reparentQuery(occurrences + group));
    }
    verdicts = browser_order::parentVerdicts(answer);
  } catch (const std::exception& e) {
    verdicts.problems = QStringList{QString::fromUtf8(e.what())};
  }
  // In the interface language, as Move to Component shows them.
  verdicts.problems = modelMessages(verdicts.problems);
  for (auto it = verdicts.parents.begin(); it != verdicts.parents.end(); ++it) {
    it->reasons = modelMessages(it->reasons);
  }
  return verdicts;
}

void BrowserController::reparentDropped(const QVector<BrowserNode>& sources, const BrowserNode& target) {
  if (sources.isEmpty() || !canChange()) {
    return;
  }
  QStringList occurrences;
  QStringList names;
  for (const BrowserNode& source : sources) {
    occurrences << source.occurrence;
    names << source.name;
  }
  const QString moved = names.join(QStringLiteral(", "));
  // A refusal changes nothing; the status line says why.
  const auto refuse = [this, &target](const QStringList& problems) {
    const QString why = problems.isEmpty() ? tr("This parent is unavailable.")
                                           : modelMessages(problems).join(QStringLiteral("; "));
    m_host.showStatus(tr("Cannot move there: %1").arg(why), NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Browser drop into %1 refused by the model: %2")
                              .arg(target.path, logname::text(problems.join(QStringLiteral("; "))));
  };
  QStringList moving = occurrences;
  try {
    const QJsonObject answer = m_host.model().queryObject(browser_order::reparentQuery(occurrences));
    // The rest of a rigid group goes along unless the user says otherwise,
    // as Move to Component's check box offers it (mitcad#1847).
    QStringList group = browser_order::rigidGroup(answer);
    if (!group.isEmpty()) {
      QStringList groupNames;
      for (const QJsonValue& value : answer.value(QStringLiteral("rigid_group")).toArray()) {
        groupNames << value.toObject().value(QStringLiteral("name")).toString();
      }
      qDebug().noquote() << QStringLiteral("Browser drop rigid group offered: %1")
                                .arg(groupNames.join(QStringLiteral(", ")));
      QMessageBox box(QMessageBox::Question, tr("Move to Component"),
                      tr("What is dragged is in a rigid group with other components."), QMessageBox::Cancel,
                      m_window);
      box.setInformativeText(tr("Move the rest of the rigid group with it (%1), or move only what is dragged.")
                                 .arg(groupNames.join(QStringLiteral(", "))));
      QPushButton* together = box.addButton(tr("Move Together"), QMessageBox::AcceptRole);
      QPushButton* alone = box.addButton(tr("Move Alone"), QMessageBox::AcceptRole);
      box.setDefaultButton(together);
      prepareModal(&box);
      execDialog(&box);
      if (box.clickedButton() == together) {
        moving << group;
        qDebug().noquote() << QStringLiteral("Browser drop rigid group: with it");
      } else if (box.clickedButton() == alone) {
        qDebug().noquote() << QStringLiteral("Browser drop rigid group: left out");
      } else {
        qDebug().noquote() << QStringLiteral("Browser drop into %1 cancelled").arg(target.path);
        return;
      }
    }
    // Checked again, as Move to Component checks before its command.
    QStringList problems;
    if (!browser_order::planAllows(
            m_host.model().queryObject(browser_order::reparentQuery(moving, target.occurrence)), &problems)) {
      refuse(problems);
      return;
    }
  } catch (const std::exception& e) {
    refuse(QStringList{QString::fromUtf8(e.what())});
    return;
  }
  QJsonObject result;
  if (!m_host.runModelCommand(browser_order::reparentCommand(moving, target.occurrence), &result)) {
    qDebug().noquote() << QStringLiteral("Browser drop into %1 refused: %2")
                              .arg(target.path, logname::text(m_host.lastError()));
    return;
  }
  qDebug().noquote() << QStringLiteral("Moved %1 to %2").arg(moved, target.path);
  // Its row selected at its new place, as after Move to Component.
  SelectionItem item;
  item.kind = SelectKind::Component;
  item.occurrence = result.value(QStringLiteral("path")).toString();
  item.owner = sources.first().uid;
  pick({item}, QStringList());
}

namespace {

// The `move_to_component` selection of dragged body, sketch or
// construction rows of one occurrence (mitcad#3413): their component, the
// occurrence and the bodies or the features, each once.
QJsonObject movedSelection(const QVector<BrowserNode>& sources) {
  const BrowserNode& first = sources.first();
  QJsonArray uids;
  for (const BrowserNode& source : sources) {
    if (!uids.contains(source.uid)) {
      uids.append(source.uid);
    }
  }
  return {{QStringLiteral("component"), first.component},
          {QStringLiteral("source_occurrence"), first.occurrence},
          {first.type == BrowserNode::Type::Body ? QStringLiteral("bodies") : QStringLiteral("features"), uids}};
}

// The uids of what a `move_to_component` plan moves of `key` (`features`,
// `bodies`): its groups', or the kept-together ones'.
QSet<QString> plannedUids(const QJsonObject& plan, const QString& key, bool together) {
  QSet<QString> uids;
  const QJsonValue groups = plan.value(together ? QStringLiteral("together") : QStringLiteral("groups"));
  for (const QJsonValue& group : groups.toArray()) {
    for (const QJsonValue& value : group.toObject().value(key).toArray()) {
      uids.insert(value.toObject().value(QStringLiteral("uid")).toString());
    }
  }
  return uids;
}

} // namespace

browser_order::ParentVerdicts BrowserController::moveVerdicts(const QVector<BrowserNode>& sources) {
  browser_order::ParentVerdicts verdicts;
  if (sources.isEmpty()) {
    return verdicts;
  }
  if (!m_host.canChangeModel()) {
    const QString readOnly = m_host.readOnlyReason();
    verdicts.problems << (readOnly.isEmpty() ? m_host.changeBlockedReason() : readOnly);
    return verdicts;
  }
  try {
    QJsonObject query = movedSelection(sources);
    query.insert(QStringLiteral("query"), QStringLiteral("move_to_component"));
    verdicts = browser_order::parentVerdicts(m_host.model().queryObject(query));
  } catch (const std::exception& e) {
    verdicts.problems = QStringList{QString::fromUtf8(e.what())};
  }
  // In the interface language, as Move to Component shows them.
  verdicts.problems = modelMessages(verdicts.problems);
  for (auto it = verdicts.parents.begin(); it != verdicts.parents.end(); ++it) {
    it->reasons = modelMessages(it->reasons);
  }
  return verdicts;
}

void BrowserController::moveDropped(const QVector<BrowserNode>& sources, const BrowserNode& target) {
  if (sources.isEmpty() || !canChange()) {
    return;
  }
  QStringList names;
  for (const BrowserNode& source : sources) {
    if (!names.contains(source.name)) {
      names << source.name;
    }
  }
  const QString moved = names.join(QStringLiteral(", "));
  const QJsonObject selection = movedSelection(sources);
  const QJsonObject destination{{QStringLiteral("component"), target.uid},
                                {QStringLiteral("occurrence"), target.occurrence}};
  // A refusal changes nothing; the status line says why.
  const auto refuse = [this, &target](const QStringList& problems) {
    const QString why = problems.isEmpty() ? tr("This destination is unavailable.")
                                           : modelMessages(problems).join(QStringLiteral("; "));
    m_host.showStatus(tr("Cannot move there: %1").arg(why), NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Browser drop into %1 refused by the model: %2")
                              .arg(target.path, logname::text(problems.join(QStringLiteral("; "))));
  };
  // Checked again at the release, as Move to Component checks before its
  // command: the design may have changed since the drag began.
  QJsonObject plan;
  try {
    QJsonObject query = selection;
    query.insert(QStringLiteral("query"), QStringLiteral("move_to_component"));
    QJsonObject existing = destination;
    existing.insert(QStringLiteral("kind"), QStringLiteral("existing"));
    query.insert(QStringLiteral("destination"), existing);
    plan = m_host.model().queryObject(query);
  } catch (const std::exception& e) {
    refuse(QStringList{QString::fromUtf8(e.what())});
    return;
  }
  QStringList problems;
  for (const QJsonValue& problem : plan.value(QStringLiteral("problems")).toArray()) {
    problems << problem.toString();
  }
  if (!problems.isEmpty()) {
    refuse(problems);
    return;
  }
  // More goes than was dragged, or bodies a feature ties need a choice:
  // the dialog lists it on this destination, for the user to confirm.
  const bool bodies = sources.first().type == BrowserNode::Type::Body;
  QSet<QString> dragged;
  for (const BrowserNode& source : sources) {
    dragged.insert(source.uid);
  }
  const QSet<QString> goingBodies = plannedUids(plan, QStringLiteral("bodies"), false);
  const QSet<QString> goingFeatures = plannedUids(plan, QStringLiteral("features"), false);
  const bool more = !plan.value(QStringLiteral("conflicts")).toArray().isEmpty() ||
                    (bodies ? !dragged.contains(goingBodies)
                            : !goingBodies.isEmpty() || !dragged.contains(goingFeatures));
  if (more) {
    qDebug().noquote() << QStringLiteral("Browser drop into %1 asks: more goes with %2").arg(target.path, moved);
    if (mitcad::moveToComponent(m_window, hybridModel(), selection, destination)) {
      qDebug().noquote() << QStringLiteral("Moved %1 to %2").arg(moved, target.path);
    } else {
      qDebug().noquote() << QStringLiteral("Browser drop into %1 cancelled").arg(target.path);
    }
    return;
  }
  QJsonObject command = selection;
  command.insert(QStringLiteral("cmd"), QStringLiteral("move_to_component"));
  QJsonObject existing = destination;
  existing.insert(QStringLiteral("kind"), QStringLiteral("existing"));
  command.insert(QStringLiteral("destination"), existing);
  QJsonObject result;
  if (!m_host.runModelCommand(command, &result)) {
    qDebug().noquote() << QStringLiteral("Browser drop into %1 refused: %2")
                              .arg(target.path, logname::text(m_host.lastError()));
    return;
  }
  qDebug().noquote() << QStringLiteral("Moved %1 to %2").arg(moved, target.path);
}

void BrowserController::newComponent(const BrowserNode& node) {
  if (!canChange()) {
    return;
  }
  // Made in the root with modelled bodies: a hybrid assembly (mitcad#171).
  ComponentRequest request;
  request.kind = ComponentRequest::Kind::NewComponent;
  request.parent = node.uid;
  if (askHybridAssembly(m_window, hybridModel(), request).outcome == ComponentAnswer::Outcome::Cancel) {
    return;
  }
  QJsonArray commands;
  if (node.uid != m_snapshot.activeComponent) {
    // It is made in the component the menu was opened on.
    commands.append(browserCommand("activate_component", {{QStringLiteral("component"), node.uid}}));
  }
  // With the general defaults, everything allowed (mitcad#421).
  commands.append(browserCommand("create_component"));
  QJsonObject created;
  if (!m_host.runModelCommandsAnswered(commands, tr("New Component"), created)) {
    return; // the keyboard's row stays what it was
  }
  qDebug().noquote() << QStringLiteral("New component in %1").arg(node.name);
  // Its row takes the keyboard, so that F2 names it (mitcad#7598): under the
  // row the menu was opened on, or beside it when that takes no components.
  const QString path =
      m_snapshot.occurrencePathNear(created.value(QStringLiteral("occurrence")).toString(), node.occurrence);
  if (!path.isEmpty()) {
    m_browser->focusComponentRow(created.value(QStringLiteral("component")).toString(), path);
  }
}

HybridModel BrowserController::hybridModel() {
  HybridModel model;
  model.query = [this](const QJsonObject& query) { return m_host.model().queryObject(query); };
  model.run = [this](const QJsonObject& command, QJsonObject* result) {
    return m_host.runModelCommand(command, result);
  };
  return model;
}

// Create Components from Bodies on a body: for every selected body when
// the row is one of them, else the row's alone (mitcad#3824), a component
// each, in one step, as New Component's From Bodies makes them. Asked
// first when one of them is the root's (mitcad#171); moved, each takes the
// features that made it along.
void BrowserController::componentsFromBodies(const BrowserNode& node) {
  if (!canChange()) {
    return;
  }
  const QStringList uids = menuBodies(node);
  const QJsonArray bodies = QJsonArray::fromStringList(uids);
  ComponentRequest request;
  request.kind = ComponentRequest::Kind::FromBodies;
  request.bodies = bodies;
  const ComponentAnswer answer = askHybridAssembly(m_window, hybridModel(), request);
  if (answer.outcome != ComponentAnswer::Outcome::Proceed) {
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("components_from_bodies", {{QStringLiteral("bodies"), bodies}}), &result)) {
    if (uids.size() == 1) {
      qDebug().noquote() << QStringLiteral("Component from %1").arg(node.name);
      return;
    }
    QStringList names;
    for (const QString& uid : uids) {
      const auto body = m_snapshot.bodies.constFind(uid);
      names << (body != m_snapshot.bodies.constEnd() ? body->name : uid);
    }
    qDebug().noquote() << QStringLiteral("Components from %1").arg(names.join(QStringLiteral(", ")));
  }
}

// Find Repeated Parts on a body's base feature (mitcad#1277): the copies
// among its bodies become occurrences of one component each, one undo
// step; the status says how many.
void BrowserController::findRepeatedParts(const QString& feature) {
  if (!canChange()) {
    return;
  }
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("find_repeated_parts", {{QStringLiteral("feature"), feature}}), &result)) {
    return;
  }
  const QJsonArray components = result.value(QStringLiteral("components")).toArray();
  int copies = 0;
  for (const QJsonValue& component : components) {
    copies += static_cast<int>(component.toObject().value(QStringLiteral("copies")).toArray().size());
  }
  qInfo().noquote() << QStringLiteral("Find Repeated Parts in %1: %2 components, %3 copies")
                           .arg(feature)
                           .arg(components.size())
                           .arg(copies);
  m_host.showStatus(components.isEmpty()
                        ? tr("No repeated parts found.")
                        : tr("%n component(s) made of repeated parts", nullptr, static_cast<int>(components.size())),
                    NoticeLevel::Information);
}

void BrowserController::moveToComponent(const QJsonObject& selection) {
  if (canChange()) {
    mitcad::moveToComponent(m_window, hybridModel(), selection);
  }
}

// Move to Component… on an occurrence (mitcad#219): the occurrence with
// everything in it under another parent, where it stays in the design; its
// row is selected again at its new path. The occurrence rows selected with
// it go along in the same step (mitcad#1847), the clicked one first.
void BrowserController::moveOccurrence(const BrowserNode& node) {
  if (node.occurrence.isEmpty() || !canChange()) {
    return;
  }
  QStringList occurrences{node.occurrence};
  for (const SelectionItem& item : menuMoveItems(node)) {
    if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() && !occurrences.contains(item.occurrence)) {
      occurrences << item.occurrence;
    }
  }
  if (occurrences.size() > 1) {
    qDebug().noquote() << QStringLiteral("Move to Component on %1 selected occurrences").arg(occurrences.size());
  }
  const QString moved = mitcad::moveOccurrence(m_window, hybridModel(), occurrences);
  if (moved.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Move of %1 cancelled").arg(node.name);
    return;
  }
  SelectionItem item;
  item.kind = SelectKind::Component;
  item.occurrence = moved;
  item.owner = node.uid;
  pick({item}, QStringList());
}

// The features that made a component-from-bodies' bodies go into its
// component, and the step goes (mitcad#171).
void BrowserController::moveHistory(const QString& uid) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr || !canChange()) {
    return;
  }
  const QString name = feature->name;
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("move_history_into_component", {{QStringLiteral("feature"), uid}}), &result)) {
    QStringList names;
    for (const QJsonValue& f : result.value(QStringLiteral("features")).toArray()) {
      const DocumentSnapshot::Feature* moved = m_snapshot.feature(f.toString());
      names << (moved != nullptr ? moved->name : f.toString());
    }
    qDebug().noquote() << QStringLiteral("Moved %1 into %2 instead of %3")
                              .arg(names.join(QStringLiteral(", ")),
                                   result.value(QStringLiteral("name")).toString(), name);
  }
}

// Paste and Paste New: the copy is placed where the original is
// and Move/Copy opens on it (P9). OK leaves it where it was moved to, as
// its own placement (no Move in the timeline): paste and placement are one
// undo step. Cancel takes the paste back.
//
// The copy goes into the active component (the model's rule for
// `copy_occurrence` and `paste_new`, reference/assemblies.md), whichever row was
// right-clicked.
// A row that is not the active component is refused here, before anything
// is made and before Move/Copy opens, with what to do (mitcad#3658, GitHub
// mitcad/Mitcad#1257): Paste there never went into the row chosen. On the
// active component's row the model decides; a read-only active component
// or a copy that would contain itself is its refusal, which
// runModelCommand shows.
void BrowserController::paste(bool asNew, const QString& target, const QString& targetName) {
  if (m_clipboardOccurrences.isEmpty() || !canChange()) {
    return;
  }
  if (target != m_snapshot.activeComponent) {
    const QString shown = targetName.isEmpty() ? m_snapshot.componentName(target) : targetName;
    m_host.showStatus(asNew ? tr("Could not paste a new component into %1: it is not the active component. Choose "
                                 "Activate Component on its row first, then Paste New again.")
                                  .arg(shown)
                            : tr("Could not paste into %1: it is not the active component. Choose Activate "
                                 "Component on its row first, then Paste again.")
                                  .arg(shown),
                      NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("%1 of %2 into %3 refused: not the active component")
                              .arg(asNew ? QStringLiteral("Paste New") : QStringLiteral("Paste"), m_clipboardName,
                                   shown);
    return;
  }
  // Several copied components (mitcad#4355): each placed again.
  if (m_clipboardOccurrences.size() > 1) {
    pasteOccurrences(asNew);
    return;
  }
  const auto undoDepth = [this] {
    return m_host.model()
        .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt();
  };
  m_host.beforeCountedSteps();
  const int depth = undoDepth();
  // The copy's rows open and fold as the copied component's do
  // (mitcad#3665): their states are taken now, before the paste's rebuild
  // makes the copy's rows.
  m_browser->carryFoldFrom(m_clipboard);
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand(asNew ? "paste_new" : "copy_occurrence",
                                  {{QStringLiteral("occurrence"), m_clipboard}}),
                              &result)) {
    m_browser->carryFoldTo(QString());
    qDebug().noquote() << QStringLiteral("%1 of %2 refused: %3")
                              .arg(asNew ? QStringLiteral("Paste New") : QStringLiteral("Paste"), m_clipboardName,
                                   logname::text(m_host.lastError()));
    return;
  }
  const QString uid = result.value(QStringLiteral("occurrence")).toString();
  const QString name = result.value(QStringLiteral("name")).toString();
  const QString label = asNew ? tr("Paste New %1").arg(name) : tr("Paste %1").arg(name);
  qDebug().noquote() << QStringLiteral("Pasted %1%2 as %3")
                            .arg(m_clipboardName, asNew ? QStringLiteral(" (new component)") : QString(), name);
  // The occurrence in the browser's form: its path and its component.
  std::function<const DocumentSnapshot::Occurrence*(const QVector<DocumentSnapshot::Occurrence>&)> find =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) -> const DocumentSnapshot::Occurrence* {
    for (const DocumentSnapshot::Occurrence& placed : level) {
      if (placed.uid == uid) {
        return &placed;
      }
      if (const DocumentSnapshot::Occurrence* inside = find(placed.children)) {
        return inside;
      }
    }
    return nullptr;
  };
  const DocumentSnapshot::Occurrence* pasted = find(m_snapshot.occurrences);
  m_browser->carryFoldTo(pasted != nullptr ? pasted->path : QString());
  if (pasted == nullptr) {
    return;
  }
  SelectionItem item;
  item.kind = SelectKind::Component;
  item.occurrence = pasted->path;
  item.owner = pasted->component;
  m_host.startCommand(QStringLiteral("solid.move"), {item}, [this, depth, uid, name, label, undoDepth](bool committed) {
    if (!committed) {
      undoSteps(depth).rollBack();
      qDebug().noquote() << QStringLiteral("Paste of %1 cancelled").arg(name);
      return;
    }
    // Where Move/Copy put it, then the move feature taken back and the
    // placement set instead.
    QJsonArray transform;
    std::function<void(const QJsonArray&)> look = [&](const QJsonArray& level) {
      for (const QJsonValue& value : level) {
        const QJsonObject placed = value.toObject();
        if (placed.value(QStringLiteral("uid")).toString() == uid) {
          transform = placed.value(QStringLiteral("transform")).toArray();
        }
        look(placed.value(QStringLiteral("children")).toArray());
      }
    };
    look(m_host.model()
             .queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
             .value(QStringLiteral("occurrences"))
             .toArray());
    if (undoDepth() > depth + 1 && !transform.isEmpty() && m_host.runModelCommand(browserCommand("undo"))) {
      m_host.runModelCommand(browserCommand("set_occurrence_transform", {{QStringLiteral("occurrence"), uid},
                                                              {QStringLiteral("transform"), transform}}));
    }
    m_host.runModelCommand(browserCommand("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}));
    QStringList at;
    for (const QJsonValue& row : transform) {
      at << QString::number(row.toArray().at(3).toDouble(), 'g', 6);
    }
    qDebug().noquote() << QStringLiteral("Placed %1 at (%2)").arg(name, at.join(QStringLiteral(", ")));
  });
}

// Paste and Paste New of several copied components (mitcad#4355, GitHub
// mitcad/Mitcad#1419): as one of them is pasted (paste above), each is
// placed again in the active component (`copy_occurrence`), or as a new
// component (`paste_new`), where its original is, so they keep their
// places relative to one another; Move/Copy then opens on all of them. OK
// leaves each where it was moved to, as its own placement; the pastes and
// the placements are one undo step. Cancel, or a paste the model refuses,
// takes back what was made.
void BrowserController::pasteOccurrences(bool asNew) {
  const auto undoDepth = [this] {
    return m_host.model()
        .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt();
  };
  m_host.beforeCountedSteps();
  const int depth = undoDepth();
  const QString what = asNew ? QStringLiteral("Paste New") : QStringLiteral("Paste");
  QStringList uids;
  QStringList names;
  for (const QString& source : std::as_const(m_clipboardOccurrences)) {
    QJsonObject result;
    if (!m_host.runModelCommand(browserCommand(asNew ? "paste_new" : "copy_occurrence", {{QStringLiteral("occurrence"), source}}),
                                &result)) {
      const QString error = m_host.lastError();
      undoSteps(depth).rollBack();
      qDebug().noquote() << QStringLiteral("%1 of %2 refused: %3").arg(what, m_clipboardName, logname::text(error));
      return;
    }
    uids << result.value(QStringLiteral("occurrence")).toString();
    names << result.value(QStringLiteral("name")).toString();
  }
  const auto count = static_cast<int>(uids.size());
  const QString label = asNew ? tr("Paste New %n Component(s)", nullptr, count)
                              : tr("Paste %n Component(s)", nullptr, count);
  qDebug().noquote() << QStringLiteral("Pasted %1%2 as %3")
                            .arg(m_clipboardName, asNew ? QStringLiteral(" (new components)") : QString(),
                                 names.join(QStringLiteral(", ")));
  placePasted(depth, count, uids, names, label);
}

// Pasted components placed with Move/Copy: OK leaves each where it was moved
// to, as its own placement, with the paste one undo step `label`; Cancel
// takes the paste back. `depth`: the undo depth before the paste; `steps`:
// the undo steps it made.
void BrowserController::placePasted(int depth, int steps, const QStringList& uids, const QStringList& names,
                                    const QString& label) {
  const auto undoDepth = [this] {
    return m_host.model()
        .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt();
  };
  const auto count = static_cast<int>(uids.size());
  // The occurrences in the browser's form: their paths and components.
  Selection items;
  const std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> collect =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) {
        for (const DocumentSnapshot::Occurrence& placed : level) {
          if (uids.contains(placed.uid)) {
            SelectionItem item;
            item.kind = SelectKind::Component;
            item.occurrence = placed.path;
            item.owner = placed.component;
            items.append(item);
          }
          collect(placed.children);
        }
      };
  collect(m_snapshot.occurrences);
  if (items.isEmpty()) {
    m_host.runModelCommand(browserCommand("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}));
    return;
  }
  const QString shown = names.join(QStringLiteral(", "));
  m_host.startCommand(QStringLiteral("solid.move"), items,
                      [this, depth, steps, uids, names, shown, label, count, undoDepth](bool committed) {
                        if (!committed) {
                          undoSteps(depth).rollBack();
                          qDebug().noquote() << QStringLiteral("Paste of %1 cancelled").arg(shown);
                          return;
                        }
                        // Where Move/Copy put each, then the move feature
                        // taken back and the placements set instead.
                        QHash<QString, QJsonArray> transforms;
                        const std::function<void(const QJsonArray&)> look = [&](const QJsonArray& level) {
                          for (const QJsonValue& value : level) {
                            const QJsonObject placed = value.toObject();
                            const QString uid = placed.value(QStringLiteral("uid")).toString();
                            if (uids.contains(uid)) {
                              transforms.insert(uid, placed.value(QStringLiteral("transform")).toArray());
                            }
                            look(placed.value(QStringLiteral("children")).toArray());
                          }
                        };
                        look(m_host.model()
                                 .queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                 .value(QStringLiteral("occurrences"))
                                 .toArray());
                        const bool found = std::all_of(uids.begin(), uids.end(), [&transforms](const QString& uid) {
                          return !transforms.value(uid).isEmpty();
                        });
                        if (undoDepth() > depth + steps && found && m_host.runModelCommand(browserCommand("undo"))) {
                          for (const QString& uid : uids) {
                            m_host.runModelCommand(browserCommand("set_occurrence_transform",
                                                       {{QStringLiteral("occurrence"), uid},
                                                        {QStringLiteral("transform"), transforms.value(uid)}}));
                          }
                        }
                        m_host.runModelCommand(
                            browserCommand("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}));
                        for (qsizetype i = 0; i < uids.size(); ++i) {
                          QStringList at;
                          for (const QJsonValue& row : transforms.value(uids.at(i))) {
                            at << QString::number(row.toArray().at(3).toDouble(), 'g', 6);
                          }
                          qDebug().noquote() << QStringLiteral("Placed %1 at (%2)")
                                                    .arg(names.value(i), at.join(QStringLiteral(", ")));
                        }
                        qDebug().noquote() << QStringLiteral("Pasted %1 components as one step: %2")
                                                  .arg(count)
                                                  .arg(label);
                      });
}

// Copy and Paste of a planar sketch (mitcad#2904, reference/sketch-geometry.md "Paste a
// sketch as a new sketch"): Copy keeps the sketch, and replaces a copied
// occurrence (one thing copied at a time); Paste adds a sketch of its own
// at the marker, on the source's plane with its geometry, constraints and
// dimensions, in one undo step. Geometry copied inside an open sketch
// (the system clipboard) is not touched.
void BrowserController::copySketch(const QString& uid) {
  const DocumentSnapshot::Feature* sketch = m_snapshot.feature(uid);
  if (sketch == nullptr || !sketch->isSketch()) {
    return;
  }
  m_sketchClipboard = uid;
  m_sketchClipboardName = sketch->name;
  m_clipboard.clear();
  m_clipboardOccurrences.clear();
  m_clipboardName.clear();
  // Nor bodies this window copied before (mitcad#4094).
  if (!m_ownCopy.isEmpty() && bodyClip().value(QStringLiteral("copy")).toString() == m_ownCopy) {
    QGuiApplication::clipboard()->clear();
  }
  m_ownCopy.clear();
  // Another window's bodies still there are older than this copy; bodies
  // copied after it have another id (sketchToPaste).
  m_sketchClipboardOver = bodyClip().value(QStringLiteral("copy")).toString();
  qDebug().noquote() << QStringLiteral("Copied %1").arg(sketch->name);
  m_host.showStatus(tr("Copied %1: choose Paste on a sketch, on its component's row or over empty space, or press %2, "
                       "to add a copy at the timeline marker.")
                        .arg(sketch->shownName(), QKeySequence(QKeySequence::Paste).toString(QKeySequence::NativeText)),
                    NoticeLevel::Information);
}

bool BrowserController::sketchToPaste() const {
  if (m_sketchClipboard.isEmpty()) {
    return false;
  }
  // Gone (deleted, undone) or turned into a 3D sketch: nothing to paste.
  const DocumentSnapshot::Feature* sketch = m_snapshot.feature(m_sketchClipboard);
  if (sketch == nullptr || !sketch->isSketch()) {
    return false;
  }
  // Bodies copied in another window since: the last copy is pasted.
  const QJsonObject clip = bodyClip();
  return clip.isEmpty() || clip.value(QStringLiteral("copy")).toString() == m_sketchClipboardOver;
}

QString BrowserController::sketchToCopy(const Selection& items) const {
  QString uid;
  for (const SelectionItem& item : items) {
    // One sketch may be several items: its component placed more than once.
    if ((item.kind != SelectKind::Sketch && item.kind != SelectKind::Feature) ||
        (!uid.isEmpty() && item.owner != uid)) {
      return QString();
    }
    uid = item.owner;
  }
  const DocumentSnapshot::Feature* sketch = m_snapshot.feature(uid);
  return sketch != nullptr && sketch->isSketch() ? uid : QString();
}

void BrowserController::pasteSketch() {
  if (!sketchToPaste() || !canChange()) {
    return;
  }
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("paste_sketch", {{QStringLiteral("sketch"), m_sketchClipboard}}), &result)) {
    qDebug().noquote() << QStringLiteral("Paste of %1 refused: %2")
                              .arg(m_sketchClipboardName, logname::text(m_host.lastError()));
    return;
  }
  const QString uid = result.value(QStringLiteral("uid")).toString();
  const QString name = result.value(QStringLiteral("name")).toString();
  qDebug().noquote() << QStringLiteral("Pasted %1 as %2 (%3)")
                            .arg(m_sketchClipboardName, name, result.value(QStringLiteral("status")).toString());
  // Selected in the timeline and the Browser; a reference of the source
  // that does not resolve at the marker shows on the status line too.
  if (!reveal(uid)) {
    m_host.whenIdle(this, [this, uid] { reveal(uid); });
  }
}

// Copy and Paste of bodies between designs (mitcad#4094: a hardware
// library's screw and nut pasted into another design). Copy puts the bodies, placed as they are now, on the
// system clipboard (`copy_bodies`); any design window of the application
// pastes them into its active component (`paste_bodies`) and opens
// Move/Copy on them, as Paste of an occurrence does.
bool BrowserController::offersCopy(const Selection& items) {
  return std::any_of(items.begin(), items.end(), [](const SelectionItem& item) {
    return (item.kind == SelectKind::Body && !item.owner.isEmpty()) ||
           (item.kind == SelectKind::Component && !item.occurrence.isEmpty());
  });
}

void BrowserController::copyItems(const Selection& items) {
  QJsonArray bodies;
  QJsonArray occurrences;
  QStringList shown;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Body && !item.owner.isEmpty()) {
      const QJsonObject body{{QStringLiteral("body"), item.owner}, {QStringLiteral("occurrence"), item.occurrence}};
      if (!bodies.contains(body)) {
        bodies.append(body);
      }
    } else if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() &&
               !occurrences.contains(item.occurrence)) {
      occurrences.append(item.occurrence);
    }
  }
  if (bodies.isEmpty() && occurrences.isEmpty()) {
    return;
  }
  // An occurrence inside another one copied goes with that one
  // (mitcad#4355): pasted once, not twice.
  QStringList paths;
  for (const QJsonValue& value : std::as_const(occurrences)) {
    paths << value.toString();
  }
  QStringList outer;
  for (const QString& path : std::as_const(paths)) {
    const bool inside = std::any_of(paths.begin(), paths.end(), [&path](const QString& other) {
      return path.startsWith(other + QLatin1Char('/'));
    });
    if (!inside) {
      outer << path;
    }
  }
  // Only occurrences: Paste and Paste New in this design place them again
  // (one as before, mitcad#3658; several each, mitcad#4355), also ones that
  // show no bodies (nothing for another design then); one thing copied at
  // a time, so a sketch copied before is not pasted any more (mitcad#2904).
  const bool onlyOccurrences = bodies.isEmpty();
  const bool single = onlyOccurrences && outer.size() == 1;
  QJsonObject copied;
  try {
    copied = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("copy_bodies")},
                                         {QStringLiteral("bodies"), bodies},
                                         {QStringLiteral("occurrences"), occurrences}});
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Copy of bodies refused: %1").arg(logname::text(QString::fromUtf8(e.what())));
    if (!onlyOccurrences) {
      m_host.showStatus(tr("Could not copy: %1").arg(modelMessage(QString::fromUtf8(e.what()))),
                        NoticeLevel::Error);
      return;
    }
  }
  m_clipboard = single ? outer.first() : QString();
  m_clipboardOccurrences = onlyOccurrences ? outer : QStringList();
  m_clipboardName.clear();
  if (onlyOccurrences) {
    const std::function<QString(const QString&, const QVector<DocumentSnapshot::Occurrence>&)> nameOf =
        [&](const QString& path, const QVector<DocumentSnapshot::Occurrence>& level) -> QString {
      for (const DocumentSnapshot::Occurrence& placed : level) {
        if (placed.path == path) {
          return placed.name;
        }
        if (const QString inside = nameOf(path, placed.children); !inside.isEmpty()) {
          return inside;
        }
      }
      return QString();
    };
    QStringList names;
    for (const QString& path : std::as_const(m_clipboardOccurrences)) {
      names << nameOf(path, m_snapshot.occurrences);
    }
    m_clipboardName = names.join(QStringLiteral(", "));
  }
  m_sketchClipboard.clear();
  m_sketchClipboardName.clear();
  m_ownCopy = QUuid::createUuid().toString(QUuid::WithoutBraces);
  QJsonObject clip = copied;
  clip.insert(QStringLiteral("copy"), m_ownCopy);
  clip.insert(QStringLiteral("design"), m_host.designId());
  clip.insert(QStringLiteral("occurrence"), m_clipboard);
  clip.insert(QStringLiteral("occurrences"), QJsonArray::fromStringList(m_clipboardOccurrences));
  auto* data = new QMimeData;
  data->setData(bodiesMime(), QJsonDocument(clip).toJson(QJsonDocument::Compact));
  // Components alone also with what is in them and their features, for
  // Paste New in another design (mitcad#8101).
  if (onlyOccurrences) {
    QJsonObject components;
    try {
      components.insert(QStringLiteral("copied"),
                        m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("copy_components")},
                                                    {QStringLiteral("occurrences"), occurrences}}));
    } catch (const std::exception& e) {
      const QString refused = QString::fromUtf8(e.what());
      components.insert(QStringLiteral("refused"), refused);
      qDebug().noquote() << QStringLiteral("Copy of components with their features refused: %1")
                                .arg(logname::text(refused));
    }
    data->setData(componentsMime(), QJsonDocument(components).toJson(QJsonDocument::Compact));
  }
  QGuiApplication::clipboard()->setMimeData(data);
  for (const QJsonValue& name : copied.value(QStringLiteral("names")).toArray()) {
    shown << name.toString();
  }
  const int count = copied.value(QStringLiteral("count")).toInt();
  if (single) {
    qDebug().noquote() << QStringLiteral("Copied %1").arg(m_clipboardName);
  } else if (onlyOccurrences) {
    qDebug().noquote() << QStringLiteral("Copied components: %1").arg(m_clipboardName);
  }
  qDebug().noquote() << QStringLiteral("Copied bodies for a paste: %1 (%2)")
                            .arg(count)
                            .arg(shown.join(QStringLiteral(", ")));
  if (onlyOccurrences && !single) {
    // Several components (mitcad#4355): placed again here, their bodies
    // in another design.
    m_host.showStatus(tr("Copied %n component(s): Paste places them again in this design, or puts their bodies "
                         "into another open design. Paste New there keeps their components and features.",
                         nullptr, static_cast<int>(m_clipboardOccurrences.size())),
                      NoticeLevel::Information);
    return;
  }
  if (count == 0) {
    return;
  }
  if (single) {
    // Paste in this design places the component again, linked: not the
    // independent bodies that the texts below promise.
    m_host.showStatus(count == 1 ? tr("Copied 1 body: Paste puts it into this design or another open design. Paste New "
                                                 "there keeps the component and its features.")
                                 : tr("Copied %1 bodies: Paste puts them into this design or another open design. "
                                      "Paste New there keeps the component and its features.")
                                       .arg(count),
                      NoticeLevel::Information);
    return;
  }
  m_host.showStatus(count == 1
                        ? tr("Copied 1 body: Paste puts it into this design or another open design as an independent "
                             "body, with no link to the original. For a copy that follows the original, use Clone Body.")
                        : tr("Copied %1 bodies: Paste puts them into this design or another open design as independent "
                             "bodies, with no link to the originals. For copies that follow the originals, use Clone "
                             "Body.")
                              .arg(count),
                    NoticeLevel::Information);
}

QJsonObject BrowserController::bodyClip() {
  const QMimeData* data = QGuiApplication::clipboard()->mimeData();
  if (data == nullptr || !data->hasFormat(bodiesMime())) {
    return {};
  }
  return QJsonDocument::fromJson(data->data(bodiesMime())).object();
}

BrowserController::PasteKind BrowserController::pasteKind() const {
  if (sketchToPaste()) {
    return PasteKind::Sketch;
  }
  const QJsonObject clip = bodyClip();
  if (clip.isEmpty()) {
    // Nothing of ours there (text copied since): the occurrences copied
    // here, as before.
    return m_clipboardOccurrences.isEmpty() ? PasteKind::None : PasteKind::Occurrence;
  }
  // This window's own copy of one occurrence: placed again as before; of
  // several occurrences only, each placed again (mitcad#4355).
  if (!m_clipboardOccurrences.isEmpty() && clip.value(QStringLiteral("copy")).toString() == m_ownCopy &&
      clip.value(QStringLiteral("occurrence")).toString() == m_clipboard &&
      (m_clipboardOccurrences.size() == 1 ||
       clip.value(QStringLiteral("occurrences")).toArray() == QJsonArray::fromStringList(m_clipboardOccurrences))) {
    return PasteKind::Occurrence;
  }
  return clip.value(QStringLiteral("bodies")).toArray().isEmpty() ? PasteKind::None : PasteKind::Bodies;
}

void BrowserController::pasteHere() {
  const QString active = m_snapshot.activeComponent;
  const QString name = m_snapshot.componentName(active);
  switch (pasteKind()) {
  case PasteKind::Occurrence:
    paste(false, active, name);
    break;
  case PasteKind::Bodies:
    pasteBodies(active, name);
    break;
  case PasteKind::Sketch:
    // Into the source's component, whichever is active (paste_sketch).
    pasteSketch();
    break;
  case PasteKind::None:
    break;
  }
}

QString BrowserController::activeOccurrencePath() const {
  const QString active = m_snapshot.activeComponent;
  if (m_snapshot.components.isEmpty() || active == m_snapshot.components.first().uid) {
    return QString();
  }
  // The row it was activated on, else its first placement.
  const QString& row = m_activationFollow.activeOccurrence();
  if (!row.isEmpty() && m_snapshot.occurrenceComponent(row) == active) {
    return row;
  }
  return m_snapshot.firstOccurrence(active);
}

void BrowserController::pasteBodies(const QString& target, const QString& targetName) {
  const QJsonObject clip = bodyClip();
  const QJsonArray copied = clip.value(QStringLiteral("bodies")).toArray();
  if (copied.isEmpty() || !canChange()) {
    return;
  }
  // Into the active component, as Paste of an occurrence (mitcad#3658).
  if (!target.isEmpty() && target != m_snapshot.activeComponent) {
    const QString shown = targetName.isEmpty() ? m_snapshot.componentName(target) : targetName;
    m_host.showStatus(tr("Could not paste into %1: it is not the active component. Choose Activate "
                         "Component on its row first, then Paste again.")
                          .arg(shown),
                      NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Paste of copied bodies into %1 refused: not the active component").arg(shown);
    return;
  }
  const auto undoDepth = [this] {
    return m_host.model()
        .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt();
  };
  m_host.beforeCountedSteps();
  const int depth = undoDepth();
  const bool otherDesign = clip.value(QStringLiteral("design")).toString() != m_host.designId();
  const QString source = clip.value(QStringLiteral("source")).toString();
  QJsonObject result;
  if (!m_host.runModelCommand(
          browserCommand("paste_bodies", {{QStringLiteral("bodies"), copied}, {QStringLiteral("source"), source}}), &result)) {
    qDebug().noquote() << QStringLiteral("Paste of copied bodies refused: %1").arg(logname::text(m_host.lastError()));
    return;
  }
  const QJsonArray pasted = result.value(QStringLiteral("bodies")).toArray();
  QStringList names;
  for (const QJsonValue& name : result.value(QStringLiteral("names")).toArray()) {
    names << name.toString();
  }
  const auto count = static_cast<int>(pasted.size());
  const QString label = count == 1 ? tr("Paste %1").arg(names.value(0)) : tr("Paste %1 Bodies").arg(count);
  qDebug().noquote() << QStringLiteral("Pasted %1 bodies %2 from %3 (%4) as %5")
                            .arg(count)
                            .arg(names.join(QStringLiteral(", ")),
                                 source.isEmpty() ? QStringLiteral("a design") : logname::design(source),
                                 otherDesign ? QStringLiteral("another design") : QStringLiteral("this design"),
                                 result.value(QStringLiteral("feature_name")).toString());
  // Move/Copy on them where the active component is shown (P9): OK keeps
  // where they were moved to, Cancel takes the paste back; one undo step.
  const QString path = activeOccurrencePath();
  Selection items;
  for (const QJsonValue& uid : pasted) {
    SelectionItem item;
    item.kind = SelectKind::Body;
    item.owner = uid.toString();
    item.occurrence = path;
    items.append(item);
  }
  m_host.startCommand(QStringLiteral("solid.move"), items, [this, depth, label, count](bool committed) {
    if (!committed) {
      undoSteps(depth).rollBack();
      qDebug().noquote() << QStringLiteral("Paste of %1 copied bodies cancelled").arg(count);
      return;
    }
    m_host.runModelCommand(browserCommand("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}));
    qDebug().noquote() << QStringLiteral("Placed %1 pasted bodies (%2)").arg(count).arg(label);
  });
}

bool BrowserController::offersPasteComponents() const {
  const QMimeData* data = QGuiApplication::clipboard()->mimeData();
  // A sketch copied here since is what was copied last.
  return data != nullptr && data->hasFormat(componentsMime()) && !sketchToPaste() &&
         bodyClip().value(QStringLiteral("design")).toString() != m_host.designId();
}

QJsonObject BrowserController::componentClip() const {
  if (!offersPasteComponents()) {
    return {};
  }
  return QJsonDocument::fromJson(QGuiApplication::clipboard()->mimeData()->data(componentsMime())).object();
}

// Paste New of components copied in another design (mitcad#8101): new
// components with what is in them and their features (`paste_components`) in
// the active component, placed as they were there; then as Paste New of
// this design's.
void BrowserController::pasteComponents(const QString& target, const QString& targetName) {
  const QJsonObject clip = componentClip();
  if (clip.isEmpty() || !canChange()) {
    return;
  }
  if (target != m_snapshot.activeComponent) {
    const QString shown = targetName.isEmpty() ? m_snapshot.componentName(target) : targetName;
    m_host.showStatus(tr("Could not paste a new component into %1: it is not the active component. Choose "
                         "Activate Component on its row first, then Paste New again.")
                          .arg(shown),
                      NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Paste New of another design's components into %1 refused: not the active "
                                         "component")
                              .arg(shown);
    return;
  }
  // Copy could not take them with their features: said here, where they are
  // asked for. Paste still has their bodies.
  if (const QString refused = clip.value(QStringLiteral("refused")).toString(); !refused.isEmpty()) {
    m_host.showStatus(tr("Could not paste a new component: %1").arg(modelMessage(refused)), NoticeLevel::Error);
    return;
  }
  m_host.beforeCountedSteps();
  const int depth = m_host.model()
                        .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                        .value(QStringLiteral("undo_depth"))
                        .toInt();
  QJsonObject result;
  if (!m_host.runModelCommand(
          browserCommand("paste_components", {{QStringLiteral("copied"), clip.value(QStringLiteral("copied"))}}),
          &result)) {
    qDebug().noquote() << QStringLiteral("Paste New of another design's components refused: %1")
                              .arg(logname::text(m_host.lastError()));
    return;
  }
  QStringList uids;
  QStringList names;
  for (const QJsonValue& value : result.value(QStringLiteral("components")).toArray()) {
    const QJsonObject pasted = value.toObject();
    uids << pasted.value(QStringLiteral("occurrence")).toString();
    names << pasted.value(QStringLiteral("name")).toString();
  }
  const auto count = static_cast<int>(uids.size());
  const QString label =
      count == 1 ? tr("Paste New %1").arg(names.first()) : tr("Paste New %n Component(s)", nullptr, count);
  qDebug().noquote() << QStringLiteral("Pasted new components %1 from another design")
                            .arg(names.join(QStringLiteral(", ")));
  placePasted(depth, 1, uids, names, label);
}

void BrowserController::changeUnits() {
  if (!canChange()) {
    return;
  }
  // The design's length unit, which typed bare numbers are read in, its
  // Sketch length decimal places for each unit (mitcad#3401), and apart
  // from them how lengths are shown (mitcad#3252): decimals, or fractional
  // inches in sketch dimensions and Measure.
  const QStringList displays{lengthDisplayName(LengthDisplay::Decimal),
                             lengthDisplayName(LengthDisplay::FractionalInches),
                             lengthDisplayName(LengthDisplay::FeetInches)};
  // Each unit's places and the display as the model has them now, not as
  // the Browser's snapshot last took them (mitcad#3401).
  QString before = m_snapshot.lengthUnit;
  QString display = lengthDisplayName(m_snapshot.lengthDisplay);
  QHash<QString, int> saved = m_snapshot.sketchLengthDecimalsByUnit;
  // The trailing zeros of lengths, the angles' places and their trailing
  // zeros (mitcad#3618).
  sketch::SketchNumberStyles numbers = m_snapshot.sketchNumbers;
  try {
    const QJsonObject units = m_host.model()
                                  .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                                  .value(QStringLiteral("units"))
                                  .toObject();
    before = units.value(QStringLiteral("length")).toString(before);
    display = lengthDisplayName(lengthDisplayFromName(units.value(QStringLiteral("length_display")).toString(display)));
    const QJsonObject byUnit = units.value(QStringLiteral("sketch_length_decimals_by_unit")).toObject();
    for (auto it = byUnit.begin(); it != byUnit.end(); ++it) {
      saved.insert(it.key(), it.value().toInt(UnitsDialog::kDefaultDecimals));
    }
    numbers = sketch::SketchNumberStyles::fromUnits(units);
  } catch (const std::exception&) {
    // The model busy: the snapshot's, which the window read last.
  }
  qDebug().noquote() << QStringLiteral("Units dialog opened: %1 (%2)")
                            .arg(before, kLengthUnits.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Units dialog display: %1 (%2)")
                            .arg(display, displays.join(QStringLiteral(" | ")));
  // Nothing changes before OK; then one set_units for the unit and the
  // places, one undo step, and set_length_display for another display.
  UnitsDialog dialog(m_window, kLengthUnits, before, saved, display, numbers.length.trim, numbers.angle.places,
                     numbers.angle.trim);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QString unit = dialog.unit();
  const QHash<QString, int> changed = dialog.changedDecimals();
  const QString chosen = dialog.display();
  const bool lengthTrim = dialog.lengthTrim();
  const int angleDecimals = dialog.angleDecimals();
  const bool angleTrim = dialog.angleTrim();
  const bool numbersChange = lengthTrim != numbers.length.trim || angleDecimals != numbers.angle.places ||
                             angleTrim != numbers.angle.trim;
  if (unit != before || !changed.isEmpty() || numbersChange) {
    QJsonObject command = browserCommand("set_units", {{QStringLiteral("length"), unit}});
    QJsonObject places;
    QStringList logged;
    for (const QString& each : kLengthUnits) {
      if (changed.contains(each)) {
        places.insert(each, changed.value(each));
        logged << QStringLiteral("%1 %2").arg(changed.value(each)).arg(each);
      }
    }
    if (!places.isEmpty()) {
      command.insert(QStringLiteral("sketch_length_decimals"), places);
    }
    // Only what changed (mitcad#3618), in the same undo step.
    QStringList numbersLogged;
    const auto onOff = [](bool on) { return on ? QStringLiteral("on") : QStringLiteral("off"); };
    if (lengthTrim != numbers.length.trim) {
      command.insert(QStringLiteral("sketch_length_trim"), lengthTrim);
      numbersLogged << QStringLiteral("trim lengths %1").arg(onOff(lengthTrim));
    }
    if (angleDecimals != numbers.angle.places) {
      command.insert(QStringLiteral("sketch_angle_decimals"), angleDecimals);
      numbersLogged << QStringLiteral("sketch angle decimal places %1").arg(angleDecimals);
    }
    if (angleTrim != numbers.angle.trim) {
      command.insert(QStringLiteral("sketch_angle_trim"), angleTrim);
      numbersLogged << QStringLiteral("trim angles %1").arg(onOff(angleTrim));
    }
    if (!m_host.runModelCommand(command)) {
      return;
    }
    if (unit != before) {
      qDebug().noquote() << QStringLiteral("Units: %1").arg(unit);
    }
    if (!logged.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Units: sketch length decimal places %1").arg(logged.join(QStringLiteral(", ")));
    }
    if (!numbersLogged.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Units: %1").arg(numbersLogged.join(QStringLiteral(", ")));
    }
  }
  if (chosen != display &&
      m_host.runModelCommand(browserCommand("set_length_display", {{QStringLiteral("display"), chosen}}))) {
    qDebug().noquote() << QStringLiteral("Units display: %1").arg(chosen);
  }
}

QStringList BrowserController::menuBodies(const BrowserNode& node) const {
  // The selection shown in the browser: a right click on a row that was not
  // selected has selected it alone before the menu opens.
  QStringList bodies;
  for (const SelectionItem& item : m_shownItems) {
    if (item.kind == SelectKind::Body && !item.owner.isEmpty() && !bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  return bodies.contains(node.uid) ? bodies : QStringList{node.uid};
}

Selection BrowserController::menuMoveItems(const BrowserNode& node) const {
  const SelectionItem row = node.item();
  if (!row.isValid()) {
    return {};
  }
  const auto sameRow = [&row](const SelectionItem& shown) {
    return shown.kind == row.kind && shown.owner == row.owner && shown.occurrence == row.occurrence;
  };
  if (std::none_of(m_shownItems.begin(), m_shownItems.end(), sameRow)) {
    return {row};
  }
  Selection items;
  for (const SelectionItem& shown : m_shownItems) {
    if (shown.kind == row.kind) {
      items.append(shown);
    }
  }
  return items;
}

QStringList BrowserController::menuMoveBodies(const BrowserNode& node) const {
  // As a drag takes them (BrowserPanel::dropFor): bodies of one component
  // in one occurrence; selected bodies elsewhere stay out.
  const DocumentSnapshot::Component* def = m_snapshot.component(node.component);
  QStringList bodies{node.uid};
  for (const SelectionItem& item : menuMoveItems(node)) {
    if (item.kind == SelectKind::Body && item.occurrence == node.occurrence && def != nullptr &&
        def->bodies.contains(item.owner) && !bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  return bodies;
}

void BrowserController::drawingMenu(const QString& drawing, const QString& component, const QString& name,
                                    const QPoint& at, const std::function<void()>& startRename) {
  BrowserNode node;
  node.type = BrowserNode::Type::Drawing;
  node.uid = drawing;
  node.component = component;
  node.name = name;
  Menu menu(m_host, this, m_window);
  menu.add(QStringLiteral("drawing"), tr("Open"), [this, drawing] { m_host.openDrawing(drawing); });
  menu.separator();
  menu.add(QStringLiteral("edit"), tr("Rename"), [this, startRename] {
    if (canChange() && startRename) {
      startRename();
    }
  });
  menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNodes({node}); });
  menu.separator();
  menu.add(QStringLiteral("drawing"), tr("Create Drawing…"), [this, component] { m_host.createDrawing(component); });
  addWarningHistory(menu, m_host, at, m_browser, tr("Show Warning History")); // mitcad#4510
  menu.exec(at);
}

void BrowserController::renameDrawing(const QString& drawing, const QString& name) {
  BrowserNode node;
  node.type = BrowserNode::Type::Drawing;
  node.uid = drawing;
  // As the snapshot names it, for the log's "Renamed <old> to <new>".
  for (const QJsonValue& value : m_snapshot.drawings) {
    if (value.toObject().value(QStringLiteral("drawing")).toString() == drawing) {
      node.name = value.toObject().value(QStringLiteral("name")).toString();
    }
  }
  rename(node, name);
}

// The context menu of a Browser row: made from the row, the snapshot and a few
// reads of the model, each answered once while the entries are made
// (DocumentHost::shareReads, mitcad#8052) and dropped before it shows, also
// where featureMenu shows a feature row's menu in its place. An entry's action
// runs after the menu closed and reads the model as it then is. A component's
// row keeps to 36 rows at the top level (docs/ui-reference/menus.md): its rarer
// entries are in submenus by kind (Menu::addGroup), Delete and Remove Component
// beside each other at the top.
void BrowserController::browserMenu(const BrowserNode& node, const QPoint& at) {
  Menu menu(m_host, this, m_window, QStringLiteral("browser menu"));
  std::shared_ptr<void> reads = m_host.shareReads(QStringLiteral("browser menu")); // until it shows
  // A selection set's member row (mitcad#2219): its Remove from Set is the
  // link's Delete, as the Delete key there; the item's own Delete, Delete
  // Body, is on the item's own row.
  if (node.isSetMember()) {
    menu.leaveOut(QStringLiteral("delete"));
  }
  const SelectionItem item = node.item();
  const bool isolated = !m_host.isolation().isEmpty();
  const auto visibilityAs = [&](const QString& show, const QString& hide) {
    if (node.hasEye) {
      // As the eye shows it: a row Isolate leaves out is hidden (mitcad#1700).
      // Hidden with an occurrence above it too (mitcad#1995).
      const bool eyeOn = node.visible && !node.isolatedOut && node.hiddenParents.isEmpty();
      // Hide/Show (view.toggle_visibility, mitcad#2356): on the rows selected
      // with it, one undo step; the row alone as its eye.
      menu.add(eyeOn ? QStringLiteral("eye-off") : QStringLiteral("eye"), eyeOn ? hide : show,
               [this, node] { rowVisibility(node); });
    }
  };
  const auto visibility = [&] { visibilityAs(tr("Show"), tr("Hide")); };
  // Transparent (mitcad#1093) on a body's or a component's row: for the
  // body and component rows selected with it (the row alone when it is not
  // selected), checked while all of them are transparent.
  const auto rowTargets = [&] { return menuRowItems(m_shownItems, item); };
  const auto transparentChoice = [&] {
    const Selection items = rowTargets();
    const bool all = allTransparent(items);
    return Menu::GroupEntry(QString(), tr("Transparent"), [this, items, all] { setTransparent(items, !all); }, true,
                            all);
  };
  const auto transparentEntry = [&] {
    if (item.isValid()) {
      const Menu::GroupEntry entry = transparentChoice();
      menu.addCheckable(entry.text, entry.checked, entry.call);
    }
  };
  // Set All to Transparent (mitcad#3286, GitHub mitcad/Mitcad#901) on the
  // root's row, a placed component's and a body's, where the row's group has
  // more than one thing in it: the group drawn see-through for the view
  // alone, unchecked at first and checked while it is so; unchecked again,
  // every body as its own Transparent has it. The design's Transparent
  // settings and Undo are left as they are (DocumentHost::setGroupSeeThrough).
  const auto seeThroughChoice = [&](const SeeThroughGroup& group) {
    const bool on = m_host.isGroupSeeThrough(group);
    return Menu::GroupEntry(QString(), tr("Set All to Transparent"),
                            [this, group, on] { m_host.setGroupSeeThrough(group, !on); }, true, on);
  };
  const auto seeThroughEntry = [&](const SeeThroughGroup& group) {
    const Menu::GroupEntry entry = seeThroughChoice(group);
    menu.addCheckable(entry.text, entry.checked, entry.call);
  };
  // How many bodies the component has at the marker.
  const auto bodiesOf = [&](const QString& component) {
    const DocumentSnapshot::Component* found = m_snapshot.component(component);
    return found != nullptr ? found->bodies.size() : 0;
  };
  const auto isolate = [&] {
    if (item.isValid()) {
      // The body and component rows selected with the row, or the row
      // alone when it is not selected (mitcad#4572, as Hide/Show and
      // Transparent), a set's member rows too; the command Isolate
      // (view.isolate, mitcad#2482) runs the same on the selection.
      const Selection items = rowTargets();
      menu.add(QStringLiteral("isolate"), tr("Isolate"), [this, items] { isolateItems(items); });
    }
    if (isolated) {
      menu.add(QString(), tr("Unisolate"), [this] { unisolate(); });
    }
  };
  const auto renameEntry = [&] {
    menu.add(QStringLiteral("edit"), tr("Rename"), [this, node] {
      if (canChange()) {
        m_browser->startRename(node);
      }
    });
  };
  // Selectable on a body's or a sketch's row (mitcad#3244, GitHub
  // mitcad/Mitcad#830): checked while the view picks its geometry in the
  // row's occurrence; off, the item stays shown and the view skips it. On a
  // placed component's row (mitcad#3292) for its whole occurrence.
  const auto selectableChoice = [&] {
    const bool selectable = !node.unselectable;
    return Menu::GroupEntry(QString(), tr("Selectable"),
                            [this, node, selectable] { setSelectable(node, !selectable); }, true, selectable);
  };
  const auto selectableEntry = [&] {
    const Menu::GroupEntry entry = selectableChoice();
    menu.addCheckable(entry.text, entry.checked, entry.call);
  };
  const auto timelineEntry = [&](const QString& feature) {
    menu.add(QStringLiteral("timeline"), tr("Find in Timeline"), [this, feature] { findInTimeline(feature); });
  };
  // Move/Copy on a body's or an occurrence's row (mitcad#735), for the
  // rows selected with it; left out where the command cannot start.
  const auto moveEntry = [&] {
    const Selection moved = menuMoveItems(node);
    if (m_host.offersCommand(QStringLiteral("solid.move"), moved)) {
      menu.add(QStringLiteral("move"), tr("Move/Copy"),
               [this, moved] { m_host.startCommand(QStringLiteral("solid.move"), moved, nullptr); });
    }
  };
  // Move to Folder ▸ and Remove from Folder (mitcad#2103): New Folder (its
  // proposed name, Folder1, …, renamed in place next) and the parent's
  // folders, but the one every row is in already; with none of those, Move
  // to New Folder in the menu itself (mitcad#7262). Remove from Folder while
  // a row is in one. `folders`: the parent's folders in the Browser's order;
  // `current`: each row's folder (empty: none); `move` takes a folder (empty:
  // out of their folders) and whether to rename it next.
  const auto folderEntries = [&](const QStringList& folders, const QStringList& current,
                                 const std::function<void(const QString&, bool)>& move) {
    const QString proposed = browser_order::newFolderName(folders);
    QStringList others;
    for (const QString& folder : folders) {
      if (current.count(folder) != current.size()) { // else every row is in it
        others << folder;
      }
    }
    if (others.isEmpty()) {
      menu.add(QStringLiteral("folder"), tr("Move to New Folder"), [move, proposed] { move(proposed, true); });
    } else {
      auto* submenu = new QMenu(tr("Move to Folder"), menu.widget());
      QObject::connect(submenu->addAction(themeIcon(QStringLiteral("folder")), tr("New Folder")), &QAction::triggered,
                       submenu, [move, proposed] { move(proposed, true); });
      submenu->addSeparator();
      for (const QString& folder : std::as_const(others)) {
        QObject::connect(submenu->addAction(themeIcon(QStringLiteral("folder")), folder), &QAction::triggered, submenu,
                         [move, folder] { move(folder, false); });
      }
      menu.addSubmenu(submenu, tr("Move to Folder"));
    }
    if (std::any_of(current.begin(), current.end(), [](const QString& folder) { return !folder.isEmpty(); })) {
      menu.add(QStringLiteral("folder"), tr("Remove from Folder"), [move] { move(QString(), false); });
    }
  };
  // The same on a sketch's or construction geometry's row (mitcad#7754):
  // the folders of its component's Sketches or Construction folder.
  const auto featureFolderEntries = [&] {
    const QStringList features = menuFolderFeatures(node);
    if (features.isEmpty()) {
      return;
    }
    const bool sketches = node.type == BrowserNode::Type::Sketch;
    const QString component = node.component;
    const QString at = node.occurrence;
    const QHash<QString, QString> all = featureFoldersOf(sketches, component);
    QStringList current;
    for (const QString& uid : features) {
      current << all.value(uid);
    }
    folderEntries(featureFolderNames(sketches, component), current,
                  [this, sketches, component, at, features](const QString& folder, bool renameNext) {
                    moveFeaturesToFolder(sketches, component, at, features, folder, renameNext);
                  });
  };
  const bool plane = item.kind == SelectKind::Plane;
  // Selection sets (mitcad#2192), after the row's own entries and before
  // Save as Mesh…: a set's member row adds Find in Browser (its item's own
  // row) and Remove from Set to its item's entries; the row of anything a
  // set takes offers Create Selection Set, for the rows selected with it.
  bool setEntriesAdded = false;
  const auto setEntries = [&] {
    if (setEntriesAdded) {
      return;
    }
    setEntriesAdded = true;
    if (node.isSetMember()) {
      menu.separator();
      menu.add(QStringLiteral("browser"), tr("Find in Browser"), [this, node] {
        BrowserNode own = node;
        own.selectionSet.clear();
        if (own.type == BrowserNode::Type::Feature ? m_browser->reveal(own.uid) : m_browser->revealItem(own.item())) {
          qDebug().noquote() << QStringLiteral("Found %1 in the browser").arg(own.name);
        } else {
          m_host.showStatus(tr("%1 has nothing in the browser.").arg(own.shownName()), NoticeLevel::Information);
        }
      });
      menu.add(QStringLiteral("selection-set"), tr("Remove from Set"), [this, node] { removeFromSet(node); });
    } else if (!setMemberOf(node).isEmpty()) {
      const QJsonArray members = menuSetMembers(node);
      menu.add(QStringLiteral("selection-set"), tr("Create Selection Set"),
               [this, members] { createSelectionSet(members); });
    }
    // Construction sets (mitcad#2514): the row of a body, a sketch or
    // construction geometry (with the rows of its component selected with
    // it) into another set of its component, or out of the one it is in.
    if (!constructionMemberOf(node).isEmpty()) {
      QStringList targets;
      for (const QJsonValue& value : m_snapshot.constructionSetsOf(node.component)) {
        const QString name = value.toObject().value(QStringLiteral("name")).toString();
        if (name != node.constructionSet) {
          targets << name;
        }
      }
      if (targets.size() == 1) {
        // The one other set, no submenu of one entry (mitcad#7262).
        const QString name = targets.constFirst();
        //: A menu entry; %1 is the name of a construction set: Move to Guides
        menu.add(QStringLiteral("construction-set"),
                 tr("Move to %1").arg(QString(name).replace(QLatin1Char('&'), QStringLiteral("&&"))),
                 [this, name, node] { moveToConstructionSet(name, node); });
      } else if (!targets.isEmpty()) {
        auto* submenu = new QMenu(tr("Move to Construction Set"), menu.widget());
        for (const QString& name : std::as_const(targets)) {
          QObject::connect(submenu->addAction(themeIcon(QStringLiteral("construction-set")), name),
                           &QAction::triggered, submenu, [this, name, node] { moveToConstructionSet(name, node); });
        }
        menu.addSubmenu(submenu, tr("Move to Construction Set"));
      }
      if (!node.constructionSet.isEmpty()) {
        menu.add(QStringLiteral("construction-set"), tr("Remove from Construction Set"),
                 [this, node] { removeFromConstructionSets(node); });
      }
    }
  };
  // Dependencies… (mitcad#5752) on the row of a body, a sketch,
  // construction geometry, an origin plane, a joint, a setup, an operation
  // (mitcad#7223) or a component: the root's row the root component's
  // definition, a placed component's row that placement. After the row's own entries and before the selection
  // sets' and Save as Mesh…, which stays the last entry before Collapse All.
  bool dependenciesAdded = false;
  const auto dependenciesEntry = [&] {
    if (dependenciesAdded) {
      return;
    }
    dependenciesAdded = true;
    QJsonObject of;
    switch (node.type) {
    case BrowserNode::Type::Body:
      of = {{QStringLiteral("body"), node.uid}};
      break;
    case BrowserNode::Type::Sketch:
    case BrowserNode::Type::Datum:
    case BrowserNode::Type::Joint:
      of = {{QStringLiteral("feature"), node.uid}};
      break;
    case BrowserNode::Type::OriginDatum:
      of = dependencyTarget(item, node.component);
      break;
    case BrowserNode::Type::Component:
      of = node.occurrence.isEmpty()
               ? QJsonObject{{QStringLiteral("component"), node.component.isEmpty() ? node.uid : node.component}}
               : QJsonObject{{QStringLiteral("occurrence"), node.occurrence}};
      break;
    case BrowserNode::Type::CamSetup:
    case BrowserNode::Type::CamOperation:
      of = camTargetOf(node);
      break;
    default:
      break;
    }
    if (!of.isEmpty() && !node.isSetMember()) {
      menu.add(QStringLiteral("link"), tr("Dependencies…"), [this, of] { showDependencies(of); });
    }
  };
  // Add Comment… on a setup, an operation or a toolpath pattern
  // (mitcad#7223), after its Delete, as on a body's and a sketch's row.
  const auto camCommentEntry = [&] {
    if (const QJsonObject target = camTargetOf(node); !target.isEmpty()) {
      menu.add(QStringLiteral("comment"), tr("Add To-do…"),
               [this, target, name = node.name] { m_host.addCommentOn(target, name); });
    }
  };
  // The row's bodies and components that Save as Fixture…, Export… and Save
  // as Mesh… take: those of the body and component rows selected with it, or
  // the row alone when it is not selected.
  const SelectionItem savedRow =
      item.isValid() ? item : SelectionItem{SelectKind::Component, node.uid, QString(), QString()}; // the root
  const auto savedItems = [&] {
    Selection items;
    bool listed = false;
    for (const SelectionItem& shown : m_shownItems) {
      if (shown.kind == SelectKind::Body || shown.kind == SelectKind::Component) {
        items << shown;
        listed = listed || (shown.kind == savedRow.kind && shown.owner == savedRow.owner &&
                            shown.occurrence == savedRow.occurrence);
      }
    }
    if (!listed) {
      items = {savedRow};
    }
    return items;
  };
  // Save as Fixture… (FX2): the rows' bodies and placed components (not the
  // root) into the user's fixture library; on a component's row in Save As ▸.
  const auto savesAsFixture = [](const Selection& items) {
    return std::all_of(items.begin(), items.end(), [](const SelectionItem& shown) {
      return shown.kind == SelectKind::Body ? !shown.owner.isEmpty() : !shown.occurrence.isEmpty();
    });
  };
  const auto fixtureChoice = [&](const Selection& items) {
    return Menu::GroupEntry(QStringLiteral("save-fixture"), tr("Save as Fixture…"),
                            [this, items] { m_host.saveAsFixture(items); });
  };
  // Save As Mesh (mitcad#734): the row's bodies, or those of the body and
  // component rows selected with it, to mesh files; disabled with the
  // reason when none is a solid or mesh body; Export… (mitcad#2298) before
  // it for the same rows. Last before Collapse All, which
  // ends every row's menu, so that the entries above keep their places.
  const auto saveAsMeshEntry = [&] {
    dependenciesEntry();
    setEntries();
    const Selection meshItems = savedItems();
    const QString blocked = m_host.saveAsMeshBlocked(meshItems);
    if (!blocked.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Save As Mesh disabled: %1").arg(logname::text(blocked));
    }
    // Export… (mitcad#2298) beside it, for the same items: File › Export's
    // dialog with their bodies as its selected bodies; disabled with the
    // reason when they stand for no body.
    const QString exportReason = m_host.exportBlocked(meshItems);
    if (!exportReason.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Export disabled: %1").arg(exportReason);
    }
    menu.separator();
    // Save as Holder… (TL6b): a body's row alone, modelled as a tool holder
    // sits in the spindle, into the user's CAM library; before Export… so
    // that Save as Mesh… stays the last entry before Collapse All.
    if (savedRow.kind == SelectKind::Body && meshItems.size() == 1 && !savedRow.owner.isEmpty()) {
      const QString body = savedRow.owner;
      menu.add(QStringLiteral("save-holder"), tr("Save as Holder…"), [this, body] { m_host.saveBodyAsHolder(body); });
    }
    if (node.type != BrowserNode::Type::Component && savesAsFixture(meshItems)) {
      const Menu::GroupEntry fixture = fixtureChoice(meshItems);
      menu.add(fixture.icon, fixture.text, fixture.call);
    }
    menu.add(QStringLiteral("export"), tr("Export…"), [this, meshItems] { m_host.exportItems(meshItems); },
             exportReason);
    menu.add(QStringLiteral("save-mesh"), tr("Save as Mesh…"), [this, meshItems] { m_host.saveAsMesh(meshItems); },
             blocked);
  };

  switch (node.type) {
  case BrowserNode::Type::Component: {
    const bool root = node.occurrence.isEmpty();
    // A linked component (mitcad#3617): its source commands where Activate
    // Component is, which it never is here: Edit in Place, then Open Linked
    // Design (each once in the menu; not offered where unavailable).
    // A component inside a design linked with its components (mitcad#3657,
    // mitcad#3894): Edit in Place edits that design with this component
    // active, Open Linked Design opens that design; for a component that
    // design links in turn, both take the design it is linked from
    // (mitcad#7205).
    if (const QString owner = linkedOwnerOf(node); !owner.isEmpty()) {
      const QString component = node.component.isEmpty() ? node.uid : node.component;
      if (linkedCommandsOf(owner).editInPlace) {
        menu.add(QStringLiteral("edit"), tr("Edit in Place"),
                 [this, component] { editLinkedInPlace(component, QStringLiteral("menu")); });
      }
      // As the command Open Linked Design decides it (mitcad#6574), and
      // again when it is chosen.
      const auto toOpen = [this, component] {
        return linkedDesignToOpen(m_snapshot, component,
                                  [this](const QString& link) { return m_host.linkWithoutAccess(link); });
      };
      if (!toOpen().isEmpty()) {
        menu.add(QStringLiteral("open"), tr("Open Linked Design"), [this, toOpen, component] {
          if (!toOpen().isEmpty()) {
            m_host.openLinkedDesign(component);
          }
        });
      }
    } else if (m_snapshot.activeComponent != node.uid) {
      menu.add(QStringLiteral("radio-on"), tr("Activate Component"), [this, node] { activate(node); });
    }
    menu.add(QStringLiteral("new-component"), tr("New Component"), [this, node] { newComponent(node); });
    // A construction set of the component, made the active one: the new
    // sketches, construction geometry and surface bodies of the component
    // go into it (mitcad#2514).
    menu.add(QStringLiteral("construction-set"), tr("New Construction Set"),
             [this, node] { createConstructionSet(node.uid, node.occurrence); });
    // The first page of its Notebook, or another one (mitcad#8137); a linked
    // design's own pages to read, which are changed in that design: in Link ▸
    // below, where the component has it.
    const auto readNotebook = [this, node] {
      m_host.runNotebookAction(QStringLiteral("read_linked"), QString(), node.uid);
    };
    {
      const DocumentSnapshot::Component* owner = m_snapshot.component(node.uid);
      const bool linked = owner != nullptr && owner->linked;
      if (linked && (root || owner->library)) {
        menu.add(QStringLiteral("notebook"), tr("Read Notebook…"), readNotebook);
      } else if (!linked) {
        menu.add(QStringLiteral("notebook-page"), tr("New Page"),
                 [this, node] { m_host.runNotebookAction(QStringLiteral("new_page"), QString(), node.uid); });
      }
    }
    // A drawing of the component, kept in its Drawings folder (mitcad#707).
    menu.add(QStringLiteral("drawing"), tr("Create Drawing…"), [this, node] { m_host.createDrawing(node.uid); });
    // What it is written to a file of its own as, in Save As ▸ (W-864), so
    // that the menu keeps to its 36 rows (docs/ui-reference/menus.md,
    // "Context menus"). The root has Save as Single Body… alone, which then
    // stands in the menu itself.
    std::vector<Menu::GroupEntry> saves;
    // The component as a design file of its own (mitcad#1057): not the
    // root (the design itself: Save As), not a linked or library component
    // (a design of its own already).
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (!root && c.uid == node.uid && !c.linked && !c.library) {
        const QString component = c.uid;
        const QString name = c.name.isEmpty() ? node.name : c.name;
        saves.emplace_back(QStringLiteral("save-component-design"), tr("Save Component as Design…"),
                           [this, component, name] { m_host.saveComponentAsDesign(component, name); });
      }
    }
    // The solids it shows, placed as they are now, as one body of a design
    // file of its own (mitcad#3421): the root and every occurrence, linked
    // and library ones too.
    {
      const QString occurrence = node.occurrence;
      const QString name = node.name;
      saves.emplace_back(QStringLiteral("save-single-body"), tr("Save as Single Body…"),
                         [this, occurrence, name] { m_host.saveAsSingleBody(occurrence, name); });
    }
    if (const Selection items = savedItems(); savesAsFixture(items)) {
      saves.push_back(fixtureChoice(items));
    }
    menu.addGroup(tr("Save As", "a component's context menu: what it is written to a file of its own as"), saves);
    // Its modelled bodies with their features into a component of their
    // own (mitcad#171).
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (c.uid == node.uid && !c.linked && !c.bodies.isEmpty()) {
        menu.add(QStringLiteral("move-features-to-component"), tr("Move Features into a Component"), [this, node] {
          moveToComponent({{QStringLiteral("component"), node.uid},
                           {QStringLiteral("source_occurrence"), node.occurrence}});
        });
      }
    }
    if (!root) {
      // The occurrence, with the bodies and components selected with it
      // when its row is one of them (mitcad#4094): onto the clipboard, for
      // a Paste here or in another design. One occurrence alone is also
      // this design's Paste and Paste New as before.
      const Selection copied = rowTargets();
      menu.add(QStringLiteral("copy"), tr("Copy"), [this, copied] { copyItems(copied); });
      menu.keysOfLast(QKeySequence(QKeySequence::Copy));
    }
    // Offered on every component row; the row's component is checked
    // against the active one when chosen (mitcad#3658).
    const QString target = node.uid;
    const QString targetName = node.name;
    switch (pasteKind()) {
    case PasteKind::Occurrence:
      menu.add(QStringLiteral("paste"), tr("Paste"),
               [this, target, targetName] { paste(false, target, targetName); });
      menu.keysOfLast(QKeySequence(QKeySequence::Paste)); // Paste New has none (mitcad#6585)
      menu.add(QStringLiteral("paste"), tr("Paste New"),
               [this, target, targetName] { paste(true, target, targetName); });
      break;
    case PasteKind::Bodies:
      // Copied bodies, of this design or another (mitcad#4094).
      menu.add(QStringLiteral("paste"), tr("Paste"),
               [this, target, targetName] { pasteBodies(target, targetName); });
      menu.keysOfLast(QKeySequence(QKeySequence::Paste));
      break;
    case PasteKind::Sketch:
      // A copied sketch goes into its source's component, so only that
      // component's row has it.
      if (const DocumentSnapshot::Feature* sketch = m_snapshot.feature(m_sketchClipboard);
          sketch != nullptr && sketch->component == target) {
        menu.add(QStringLiteral("paste"), tr("Paste"), [this] { pasteSketch(); });
        menu.keysOfLast(QKeySequence(QKeySequence::Paste));
      }
      break;
    case PasteKind::None:
      break;
    }
    // Components copied in another design, as components (mitcad#8101).
    if (offersPasteComponents()) {
      menu.add(QStringLiteral("paste"), tr("Paste New"),
               [this, target, targetName] { pasteComponents(target, targetName); });
    }
    // Another parent for the occurrence, with what is in it (mitcad#219),
    // named as the body's structure move so that it is not taken for
    // Move/Copy (mitcad#735).
    if (!root) {
      menu.add(QStringLiteral("move-to-component"), tr("Move to Component…"), [this, node] { moveOccurrence(node); });
      // Organization only (mitcad#2103): the selected component rows of
      // the same parent into one of its folders, or out of them.
      const QVector<browser_order::Sibling> siblings =
          browser_order::siblingsIn(m_snapshot, browser_order::parentPath(node.occurrence));
      const QStringList paths = menuOccurrences(node);
      QStringList current;
      for (const browser_order::Sibling& sibling : siblings) {
        if (paths.contains(sibling.path)) {
          current << sibling.folder;
        }
      }
      const QStringList folders = browser_order::foldersIn(m_snapshot, browser_order::parentPath(node.occurrence));
      folderEntries(folders, current, [this, paths](const QString& folder, bool renameNext) {
        moveOccurrencesToFolder(paths, folder, renameNext);
      });
      // Its place among its siblings (mitcad#2104), in its group (its
      // folder, or the rows in no folder), as a CAM setup's; in Order ▸
      // (mitcad#7392), as In the View ▸ below.
      menu.separator();
      const QString above = browser_order::neighbor(siblings, node.occurrence, -1);
      const QString below = browser_order::neighbor(siblings, node.occurrence, 1);
      const bool inFolder = !node.folder.isEmpty();
      const QString path = node.occurrence;
      const QString group = node.folder;
      Menu::GroupEntry up(QStringLiteral("view-arrow-up"), tr("Move Up"),
                          [this, path, group, above] { reorderOccurrences({path}, group, above, false); });
      if (above.isEmpty()) {
        up.blocked = inFolder ? tr("It is the first component in its folder") : tr("It is the first component");
      }
      Menu::GroupEntry down(QStringLiteral("view-arrow-down"), tr("Move Down"),
                            [this, path, group, below] { reorderOccurrences({path}, group, below, true); });
      if (below.isEmpty()) {
        down.blocked = inFolder ? tr("It is the last component in its folder") : tr("It is the last component");
      }
      menu.addGroup(tr("Order", "a component's context menu: its place among the components beside it"), {up, down});
    }
    menu.separator();
    if (!root) {
      moveEntry();
      const DocumentSnapshot::Occurrence* placed = occurrence(node.occurrence);
      const bool grounded = placed != nullptr && placed->grounded;
      // "Ground" told apart from the render environment's ground (mitcad#1475).
      const QString groundText = grounded ? tr("Unground") : tr("Ground", "assembly: fix an occurrence in place");
      menu.add(QStringLiteral("ground"), groundText, [this, node, grounded] {
        if (canChange() &&
            m_host.runModelCommand(browserCommand("ground_occurrence", {{QStringLiteral("occurrence"), node.occurrence},
                                                             {QStringLiteral("grounded"), !grounded}}))) {
          qDebug().noquote() << QStringLiteral("%1 %2").arg(grounded ? QStringLiteral("Unground")
                                                                     : QStringLiteral("Ground"),
                                                            node.name);
        }
      });
      // A copy a pattern of components made (mitcad#3657): an ordinary
      // occurrence where it is, which the pattern no longer makes.
      if (placed != nullptr && !placed->pattern.isEmpty()) {
        menu.add(QStringLiteral("rectangular-pattern"), tr("Release from Pattern"), [this, node] {
          if (!canChange()) {
            return;
          }
          if (!m_host.runModelCommand(browserCommand("release_pattern_copy", {{QStringLiteral("occurrence"), node.occurrence}}))) {
            qDebug().noquote() << QStringLiteral("Release from Pattern of %1 refused: %2")
                                      .arg(node.name, logname::text(m_host.lastError()));
            m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
            return;
          }
          qDebug().noquote() << QStringLiteral("Release from Pattern of %1: done").arg(node.name);
        });
      }
      // A mounted component whose holes a later step left behind
      // (mitcad#4374): one click moves its linked points and holes after
      // that step, so that they are cut where it is now.
      if (placed != nullptr && m_snapshot.staleMounts.contains(placed->component)) {
        const QString component = placed->component;
        menu.add(QStringLiteral("build-mount"), tr("Bring the Holes Along"),
                 [this, node, component] { bringHolesAlong(component, node.name); });
      }
      // A mounted component (mitcad#7328): its mount taken out of those it
      // was made with, or taken apart into features.
      if (placed != nullptr && isMounted(placed->component)) {
        const QString component = placed->component;
        if (isMountedInSet(component)) {
          menu.add(QStringLiteral("build-mount"), takeMountOutText(), [this, component] { takeMountOut(component); });
        }
        menu.addWithTip(QStringLiteral("build-mount"), separateMountsText(),
                        [this, component] { separateMounts(component, false); }, separateMountsTip());
      }
      visibility();
      // How the view draws and picks it, in In the View ▸ (mitcad#7392), so
      // that the menu keeps to its 36 rows (docs/ui-reference/menus.md,
      // "Context menus").
      std::vector<Menu::GroupEntry> inView;
      // Shown while a condition holds (mitcad#809).
      inView.emplace_back(QStringLiteral("eye"), tr("Show When…"),
                          [this, node] { showOccurrenceWhen(node.occurrence); });
      if (item.isValid()) {
        inView.push_back(transparentChoice());
      }
      // Its bodies and the components nested in it, in this placement alone
      // (mitcad#3286): with more than one body or a component in it.
      if (bodiesOf(node.uid) > 1 || (placed != nullptr && !placed->children.isEmpty())) {
        inView.push_back(seeThroughChoice(SeeThroughGroup::inOccurrence(node.occurrence)));
      }
      // How opaque it is while inactive, in all its places (mitcad#8085).
      inView.emplace_back(QString(), tr("Individual Opacity…"),
                          [this, component = node.uid] { editIndividualOpacity(component); });
      inView.push_back(selectableChoice());
      // Its origins (mitcad#3997): the component's origin and joint origins
      // (a library component's mount frames), hidden or shown for it
      // alone, in every occurrence; one undo step.
      const bool originsShown = m_snapshot.folderShown(node.uid, DocumentSnapshot::Folder::Origins);
      inView.emplace_back(
          QStringLiteral("origin"), originsShown ? tr("Hide Origins") : tr("Show Origins"), [this, node, originsShown] {
            setOriginsShown(node.uid, !originsShown);
          });
      menu.addGroup(tr("In the View", "a component's context menu: how the view draws and picks it"), inView);
      // Flexible (mitcad#1793): an occurrence of a component with joints
      // of its own moves them in its parent, for it alone; one of a
      // component with components in it, joints of its own or not, lets
      // the parent's joints place its free parts alone (mitcad#2016).
      if (placed != nullptr &&
          (placed->flexible || !placed->children.isEmpty() || hasOwnJoints(placed->component))) {
        const bool flexible = placed->flexible;
        menu.addCheckable(tr("Flexible", "assembly: an occurrence whose own joints move in its parent"), flexible,
                          [this, node, flexible] {
                            if (canChange() &&
                                m_host.runModelCommand(browserCommand("set_occurrence_flexible",
                                                           {{QStringLiteral("occurrence"), node.occurrence},
                                                            {QStringLiteral("flexible"), !flexible}}))) {
                              qDebug().noquote() << QStringLiteral("%1 %2").arg(
                                  flexible ? QStringLiteral("Rigid") : QStringLiteral("Flexible"), node.name);
                            }
                          });
        // Its component's joints animated inside it, for it alone, and
        // those of the flexible occurrences nested in it: the joints the
        // `joints` query's `flexible` entry of it has values of
        // (mitcad#1805; the model finds the chain they move through).
        QJsonObject inside;
        const QString last = node.occurrence.section(QLatin1Char('/'), -1);
        for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("flexible")).toArray()) {
          if (value.toObject().value(QStringLiteral("occurrence")).toString() == last) {
            inside = value.toObject().value(QStringLiteral("values")).toObject();
          }
        }
        for (const QJsonValue& value : flexible ? m_snapshot.joints.value(QStringLiteral("joints")).toArray()
                                                : QJsonArray()) {
          const QJsonObject joint = value.toObject();
          if ((joint.value(QStringLiteral("component")).toString() != placed->component &&
               !inside.contains(joint.value(QStringLiteral("uid")).toString())) ||
              joint.value(QStringLiteral("motions")).toArray().isEmpty()) {
            continue;
          }
          const QString uid = joint.value(QStringLiteral("uid")).toString();
          menu.add(QStringLiteral("drive-joint"), tr("Animate %1").arg(joint.value(QStringLiteral("name")).toString()),
                   [this, uid, node] {
                     if (canChange()) {
                       m_host.animateJoint(uid, node.occurrence);
                     }
                   });
        }
      }
    }
    isolate();
    // Every sketch's light bulb in the design or the component (mitcad#1931,
    // GitHub mitcad/Mitcad#355), one undo step each; in Sketches ▸
    // (mitcad#5601), so that the menu fits on a 1080 px screen.
    menu.addGroup(tr("Sketches", "a component's context menu: its sketches shown or hidden"),
                  {{QStringLiteral("eye"), tr("Show All Sketches"),
                    [this, node] { setAllSketches(node.occurrence, true); }},
                   {QStringLiteral("eye-off"), tr("Hide All Sketches"),
                    [this, node] { setAllSketches(node.occurrence, false); }}});
    // Every body and component inside it, however deep, with itself and the
    // hidden ones above it (mitcad#7392, GitHub mitcad/Mitcad#1999).
    if (!root) {
      menu.add(QStringLiteral("eye"), tr("Show All, Including Nested"), [this, node] { showAllNested(node.occurrence); });
    }
    // The root's top level: its bodies and the occurrences placed in it
    // (mitcad#3090, GitHub mitcad/Mitcad#1063), one undo step each; the
    // root row has no light bulb of its own.
    if (root) {
      menu.add(QStringLiteral("eye"), tr("Show All"), [this] { setRootContents(true); });
      menu.add(QStringLiteral("eye-off"), tr("Hide All"), [this] { setRootContents(false); });
      // The whole design's, however deep (mitcad#7392).
      menu.add(QStringLiteral("eye"), tr("Show All, Including Nested"), [this] { showAllNested(QString()); });
      // The whole design (mitcad#3286): with more than one body in the root
      // or a component placed in it.
      if (bodiesOf(node.uid) > 1 || !m_snapshot.occurrences.isEmpty()) {
        seeThroughEntry(SeeThroughGroup::design());
      }
    }
    // The timeline's filter (mitcad#98), this window's view.
    menu.add(QStringLiteral("filter"), tr("Show in Timeline Only"), [this, node] {
      m_timeline->setFilter(node.uid, m_timeline->filterSubcomponents());
    });
    // Offered while the filter hides features (mitcad#1662: Active
    // Component, the default, may hide none).
    if (m_timeline->hidesFeatures()) {
      menu.add(QString(), tr("Show All in Timeline"),
               [this] { m_timeline->setFilter(QString(), m_timeline->filterSubcomponents()); });
    }
    menu.separator();
    renameEntry();
    if (!root) {
      menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
      // Out of the design from here on in the timeline, its history kept
      // (mitcad#8216).
      menu.add(QStringLiteral("delete"), tr("Remove Component"), [this, node] { removeComponents(node); });
    }
    // Last, so that the entries above keep their places (mitcad#220).
    menu.separator();
    menu.add(QStringLiteral("design-policy"), tr("Design Policy…"), [this, node] { openPolicy(node.uid); });
    // The default material of its bodies (mitcad#640, mitcad#655), picked
    // in Material ▸ or in the window by More… (mitcad#1046).
    menu.addSubmenu(materialMenu(menu.widget(), {}, node.uid), tr("Material"));
    // The component's and the occurrence's properties (mitcad#496).
    std::vector<Menu::GroupEntry> properties;
    properties.emplace_back(QStringLiteral("property-sets"), tr("Property Sets…"), [this, node] {
      openPropertySets({QString(), node.occurrence, node.occurrence.isEmpty() ? node.uid : QString()});
    });
    // What a component is in a loudspeaker (mitcad#7998), beside them in
    // Properties ▸, so that the menu keeps to its 36 rows. Alone, Property
    // Sets… stands in the menu itself.
    if (!root && !unfinished::commandHidden(QStringLiteral("simulate.driver_data"))) {
      const QString uid = node.uid;
      const QString path = node.occurrence;
      properties.emplace_back(QStringLiteral("simulate-driver-data"), tr("Driver Data…"), [this, uid, path] {
        if (canChange()) {
          m_host.startCommand(QStringLiteral("simulate.driver_data"),
                              {SelectionItem{SelectKind::Component, uid, QString(), QString(), path}}, nullptr);
        }
      });
    }
    menu.addGroup(tr("Properties", "a component's context menu: what is known of it"), properties);
    // The options of a library part or a linked design (mitcad#810): its
    // own, shared by its occurrences, so named by the component (Shelf
    // board), not by the occurrence's row (Shelf board:1).
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (!root && c.uid == node.uid && (c.library || c.linked)) {
        const QString component = c.uid;
        const QString name = c.name.isEmpty() ? node.name : c.name;
        const QString occurrence = node.occurrence;
        if (c.library && m_host.editsPiping(occurrence)) { // mitcad#7161
          menu.add(QStringLiteral("edit"), tr("Edit Piping…"), [this, occurrence] { m_host.editPiping(occurrence); });
        }
        menu.add(QStringLiteral("parameters"), tr("Edit Options…"),
                 [this, component, name, occurrence] { editOptions(component, name, occurrence); });
      }
    }
    // A linked design's own entries in Link ▸ (mitcad#5640), so that its
    // menu, with up to 9 of them, fits on a 1080 px screen as a plain
    // component's does (docs/ui-conventions.md, "Context menus").
    // Edit in Place and Open Linked Design (mitcad#1416, mitcad#2321) are at the menu's top, where Activate
    // Component is on other rows (mitcad#3617); a component inside a design
    // linked with its components, a sub-assembly of it (mitcad#3657), has
    // its Edit in Place there too, once (mitcad#3894).
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (root || c.uid != node.uid || !c.linked || c.library) {
        continue;
      }
      std::vector<Menu::GroupEntry> link;
      // Shown by its envelope (mitcad#1271): one light body instead of the
      // design's, in this occurrence (mitcad#1276) or, by Show All as
      // Envelope…, in every occurrence of the component. Both draw the
      // Envelope's light skin (`envelope`), Show in Full beside them the
      // component's box, so that the two read apart (mitcad#5620).
      const QString path = node.occurrence;
      const QString name = node.name;
      const DocumentSnapshot::Occurrence* placed = occurrence(path);
      const double detail = c.linkTree && placed != nullptr ? placed->envelope : c.envelope;
      link.push_back({QStringLiteral("envelope"), tr("Show as Envelope…"),
                      [this, path, name, detail] { showAsEnvelope(path, name, detail, false); }});
      if (occurrencesOf(m_snapshot.occurrences, c.uid) > 1) {
        link.push_back({QStringLiteral("envelope"), tr("Show All as Envelope…"),
                        [this, path, name, detail] { showAsEnvelope(path, name, detail, true); }});
      }
      if (detail > 0) {
        link.push_back({QStringLiteral("component"), tr("Show in Full"), [this, path, name] { showInFull(path, name); }});
      }
      // Its Notebook's pages (mitcad#8137), read from its file when chosen; of
      // a file that cannot be read, a message then says so.
      link.push_back({QStringLiteral("notebook"), tr("Read Notebook…"), readNotebook});
      // Its file read again now, this one's or every linked design's
      // (mitcad#1416); not for a MitCad Cloud file the user cannot read:
      // shown as saved, not opened or updated (mitcad#1957).
      if (!m_host.linkWithoutAccess(c.link)) {
        const QString component = c.uid;
        link.push_back({QStringLiteral("update"), tr("Update Link"), [this, component] {
                          if (canChange()) {
                            m_host.updateLink(component);
                          }
                        }});
        link.push_back({QStringLiteral("update"), tr("Update All Links"), [this] {
                          if (canChange()) {
                            m_host.updateLink(QString());
                          }
                        }});
        // Named after its design again (mitcad#7917): for a name given in
        // this design, and one whose origin an older design does not say.
        if (c.nameFrom == QStringLiteral("own") || c.nameFrom == QStringLiteral("unknown")) {
          link.push_back({QStringLiteral("link"), tr("Use Source Name"), [this, component] {
                            if (canChange()) {
                              m_host.useSourceName(component);
                            }
                          }});
        }
        // The parts of the linked design (mitcad#2130, mitcad#2252).
        link.push_back({QStringLiteral("choose-linked-parts"), tr("Choose Linked Parts…"), [this, component] {
                          if (canChange()) {
                            m_host.chooseLinkedParts(component);
                          }
                        }});
        // A circuit board linked from its .kicad_pcb file (mitcad#2847):
        // the options it is read with.
        if (c.board) {
          const QString boardName = c.name.isEmpty() ? node.name : c.name;
          link.push_back({QStringLiteral("parameters"), tr("Board Options…"), [this, component, boardName] {
                            if (canChange()) {
                              m_host.editBoardOptions(component, boardName);
                            }
                          }});
        }
      }
      menu.addGroup(tr("Link", "a linked design's context menu: its file, its parts and its envelope"), link);
    }
    // Locate Missing File… (mitcad#2658): the empty component an .iam
    // import made for a file it did not find, filled from a file chosen now;
    // a linked design whose file is not there gets its file again
    // (mitcad#7826).
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (!root && c.uid == node.uid && !(c.missingFile.isEmpty() && c.missingLinkFile.isEmpty())) {
        const QString component = c.uid;
        menu.add(QStringLiteral("open"), tr("Locate Missing File…"), [this, component] {
          if (canChange()) {
            m_host.locateMissingFile(component);
          }
        });
      }
    }
    // Replace Component (mitcad#2640): this component swapped for another
    // design or component, here or in all its places.
    if (!root) {
      const QString path = node.occurrence;
      menu.add(QStringLiteral("component"), tr("Replace Component…"), [this, path] { openReplaceComponent(path); });
    }
    // A design edited in place (mitcad#2321): the root row finishes it.
    if (root && m_host.editingInPlace()) {
      menu.add(QStringLiteral("finish-sketch"), tr("Finish Edit in Place"), [this] { m_host.finishEditInPlace(); });
    }
    // Every linked design whose file is not there (mitcad#7826), while
    // there is one.
    if (root && std::any_of(m_snapshot.components.cbegin(), m_snapshot.components.cend(),
                            [](const DocumentSnapshot::Component& c) { return !c.missingLinkFile.isEmpty(); })) {
      menu.add(QStringLiteral("open"), tr("Resolve Missing Links…"), [this] {
        if (canChange()) {
          m_host.resolveMissingLinks();
        }
      });
    }
    // Every linked design read again (mitcad#8096), while the file of one
    // changed, also of one that only a linked design links (mitcad#8165).
    if (root && std::any_of(m_snapshot.components.cbegin(), m_snapshot.components.cend(),
                            [](const DocumentSnapshot::Component& c) { return !c.changedLinkFile.isEmpty(); })) {
      menu.add(QStringLiteral("update"), tr("Update All Links"), [this] {
        if (canChange()) {
          m_host.updateLink(QString());
        }
      });
    }
    // The whole design turned by quarter turns (mitcad#502).
    if (root) {
      menu.add(QStringLiteral("reorient-design"), tr("Reorient Design…"), [this] { openReorient(); });
      // A comment for an AI agent on the whole design (mitcad#2010), also
      // in an empty one.
      menu.add(QStringLiteral("comment"), tr("Add To-do…"), [this] {
        m_host.addCommentOn({{QStringLiteral("design"), true}}, tr("Whole design"));
      });
    }
    // Its colour of the component palette, or the automatic one again
    // (mitcad#3134, GitHub mitcad/Mitcad#1072): after the entries above,
    // which keep their places, and before Export… and Save as Mesh…, which
    // stay the last entries before Collapse All (mitcad#312, mitcad#3114,
    // mitcad#3241).
    if (!root) {
      menu.addSubmenu(colorMenu(menu.widget(), node.uid), tr("Color"));
    }
    // Assembly Pose (mitcad#3494), for this session: turned on or off;
    // Pose Component… (Move/Copy's handles, no timeline feature) for one
    // that joints do not hold; Reset Pose while it is posed. After the
    // entries above, which keep their places. In Pose ▸ (mitcad#5601), so
    // that the menu fits on a 1080 px screen.
    if (const DocumentSnapshot::Occurrence* placed = root ? nullptr : occurrence(node.occurrence)) {
      std::vector<Menu::GroupEntry> pose;
      pose.emplace_back(QString(),
                        tr("Assembly Pose", "assembly: a component shown where it is posed or joined, or as built"),
                        [this, node] { toggleAssemblyPose(node); }, true, placed->assemblyPoseOn);
      const Selection posed{node.item()};
      if (!placed->joined && !placed->grounded && m_host.offersCommand(QStringLiteral("assemble.pose"), posed)) {
        pose.push_back({QStringLiteral("pose-component"), tr("Pose Component…"),
                        [this, posed] { m_host.startCommand(QStringLiteral("assemble.pose"), posed, nullptr); }});
      }
      // In a read-only window and in Play too (mitcad#5279): a pose keeps
      // nothing. Play's components shown moved along their joints go back
      // with it as well.
      const bool playMoved = m_host.playMotionShown();
      if (placed->posed || playMoved) {
        const QString path = node.occurrence;
        const QString name = placed->name;
        const bool posedNow = placed->posed;
        pose.push_back({QString(), tr("Reset Pose"), [this, path, name, posedNow, playMoved] {
                          if (playMoved) {
                            m_host.resetPlayMotion();
                          }
                          if (posedNow && canChange(true) &&
                              m_host.runModelCommand(
                                  browserCommand("reset_assembly_pose", {{QStringLiteral("occurrence"), path}}))) {
                            qDebug().noquote() << QStringLiteral("Reset pose of %1").arg(name);
                          }
                        }});
      }
      menu.addGroup(tr("Pose", "a component's context menu: its assembly pose"), pose);
    }
    // A placed library part to its library design's own features
    // (mitcad#1815), before Export… and Save as Mesh… too (mitcad#3373).
    if (!root && isDerivedPartComponent(m_snapshot, node.uid)) {
      const QString component = node.uid;
      const QString name = node.name;
      menu.add(QStringLiteral("convert-mesh"), convertToFeaturesText(),
               [this, component, name] { convertToFeatures(m_host, m_window, component, name); });
    }
    // Discard History (mitcad#3720): the root's and every component's of
    // its own (a linked or library component keeps its file's history).
    {
      bool own = root;
      for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
        if (c.uid == node.uid) {
          own = !c.linked && !c.library && c.linkedIn.isEmpty();
        }
      }
      if (own) {
        const QString component = root ? QString() : node.uid;
        menu.add(QStringLiteral("base-feature"), discardHistoryText(),
                 [this, component] { discardHistory(m_host, m_window, component); });
      }
    }
    // View › Show's kinds in this occurrence and below it, or the whole
    // design's on the root (mitcad#5530); the root saves the display as a
    // Display State. After the entries above, which keep their places.
    if (root || occurrence(node.occurrence) != nullptr) {
      menu.addSubmenu(viewKindsMenu(menu.widget(), node.occurrence),
                      root ? tr("Show in Whole Design") : tr("Show in Subassembly"));
    }
    if (root) {
      menu.add(QStringLiteral("eye-half"), tr("Save Display State"), [this] { saveDisplayState(QString(), false); });
    }
    saveAsMeshEntry();
    break;
  }
  case BrowserNode::Type::Body: {
    const QString feature = node.uid.section(QLatin1Char('.'), 0, 0);
    const DocumentSnapshot::Feature* made = m_snapshot.feature(feature);
    menu.add(QStringLiteral("edit"), tr("Edit %1").arg(made != nullptr ? made->name : feature),
             [this, feature] { m_host.editFeature(feature); });
    // An imported Form body's kept cage as an editable Form (mitcad#1757).
    if (m_host.hasKeptCage(node.uid)) {
      const QString body = node.uid;
      menu.add(QStringLiteral("form"), tr("Open Cage as Form"), [this, body] { m_host.openKeptCage(body); });
    }
    moveEntry();
    // A mesh body made a solid (mitcad#1082).
    if (node.mesh) {
      Selection meshItems;
      meshItems.append(item);
      if (m_host.offersCommand(QStringLiteral("solid.convert_mesh"), meshItems)) {
        menu.add(QStringLiteral("convert-mesh"), tr("Convert Mesh"), [this, meshItems] {
          m_host.startCommand(QStringLiteral("solid.convert_mesh"), meshItems, nullptr);
        });
      }
    }
    // A bent board's other shape: Flatten Board or Bend Again, for one
    // board at a time as the commands are.
    if (const QString shape = m_snapshot.boardShape(node.uid); !shape.isEmpty()) {
      const QString to = otherBoardShape(shape);
      const QString blocked = menuBodies(node).size() > 1 ? oneBoardOnlyReason() : QString();
      menu.add(
          boardSwitchIcon(to), boardSwitchName(to),
          [this, node, to] {
            if (canChange()) {
              switchBoard(m_host, node.uid, to);
            }
          },
          blocked);
    }
    menu.separator();
    visibility();
    // Shown while a condition holds (mitcad#809).
    menu.add(QStringLiteral("eye"), tr("Show When…"), [this, node] { showBodyWhen(node.uid); });
    transparentEntry();
    // The other bodies directly under the same placed parent, this body
    // left as it is for inspection (mitcad#3286): with a sibling.
    if (bodiesOf(node.component) > 1) {
      seeThroughEntry(SeeThroughGroup::siblingsOf(node.uid, node.occurrence));
    }
    isolate();
    selectableEntry();
    // The body, with the bodies and components selected with it when its
    // row is one of them, onto the clipboard for a Paste in this design or
    // another (mitcad#4094).
    {
      const Selection copied = rowTargets();
      menu.add(QStringLiteral("copy"), tr("Copy"), [this, copied] { copyItems(copied); });
      menu.keysOfLast(QKeySequence(QKeySequence::Copy));
    }
    menu.add(QStringLiteral("components-from-bodies"), tr("Create Components from Bodies"),
             [this, node] { componentsFromBodies(node); });
    // The copies among an imported base feature's bodies as occurrences of
    // one component each (mitcad#1277).
    if (made != nullptr && made->type == QStringLiteral("base")) {
      menu.add(QStringLiteral("find-repeated-parts"), tr("Find Repeated Parts"),
               [this, feature] { findRepeatedParts(feature); });
      // Its threads modelled as grooves, as cosmetic threads (mitcad#5749).
      if (!node.mesh) {
        const QString body = node.uid;
        const QString name = node.name;
        menu.add(QStringLiteral("thread"), recognizeThreadsText(),
                 [this, body, name] { recognizeThreads(m_host, m_window, body, name); });
      }
    }
    // The body with the features that made it (mitcad#171); with the
    // selected bodies of its component in its occurrence when the row is
    // one of them, all into one destination (mitcad#3824).
    menu.add(QStringLiteral("move-to-component"), tr("Move to Component…"), [this, node] {
      const QStringList moved = menuMoveBodies(node);
      if (moved.size() > 1) {
        qDebug().noquote() << QStringLiteral("Move to Component on %1 selected bodies").arg(moved.size());
      }
      moveToComponent({{QStringLiteral("component"), node.component},
                       {QStringLiteral("source_occurrence"), node.occurrence},
                       {QStringLiteral("bodies"), QJsonArray::fromStringList(moved)}});
    });
    // Organization only (mitcad#2103): the selected bodies of its
    // component into a folder of its Bodies folder, or out of them.
    {
      const QHash<QString, QString> bodyFolders = bodyFoldersOf(node.component);
      QStringList inComponent;
      QStringList current;
      for (const QString& uid : menuBodies(node)) {
        if (bodyFolders.contains(uid)) {
          inComponent << uid;
          current << bodyFolders.value(uid);
        }
      }
      QStringList folders;
      const DocumentSnapshot::Component* def = m_snapshot.component(node.component);
      for (const QString& uid : def != nullptr ? def->bodies : QStringList()) {
        const QString folder = bodyFolders.value(uid);
        if (!folder.isEmpty() && !folders.contains(folder)) {
          folders << folder;
        }
      }
      const QString component = node.component;
      folders = browser_order::orderedFolders(folders,
                                              m_snapshot.folderOrderOf(component, QStringLiteral("bodies")));
      const QString bodiesAt = node.occurrence;
      folderEntries(folders, current, [this, component, bodiesAt, inComponent](const QString& folder, bool renameNext) {
        moveBodiesToFolder(component, bodiesAt, inComponent, folder, renameNext);
      });
    }
    // For the selected bodies when the row is one of them (mitcad#703).
    const QStringList bodies = menuBodies(node);
    // An fx mark while one of them follows an expression (mitcad#861): the
    // tools' fx shows and edits it (mitcad#1059).
    bool appearanceBound = false;
    bool materialBound = false;
    for (const QString& uid : bodies) {
      const DocumentSnapshot::Body bodyState = m_snapshot.bodies.value(uid);
      appearanceBound = appearanceBound || !bodyState.appearanceExpr.isEmpty();
      materialBound = materialBound || !bodyState.materialExpr.isEmpty();
    }
    // Appearance ▸ (mitcad#4924): the design's, the recent and the
    // library's appearances, picked at once; More… starts the Appearance
    // tool with the bodies.
    Selection appearanceTargets;
    for (const QString& uid : bodies) {
      appearanceTargets.append(SelectionItem{SelectKind::Body, uid, QString(), QString()});
    }
    menu.addSubmenu(appearanceMenu(menu.widget(), appearanceTargets, appearanceBound), tr("Appearance"),
                    appearanceBound);
    // Their material: density, appearance and filament (mitcad#640),
    // picked in Material ▸ or in the Material tool by More… (mitcad#1046,
    // mitcad#1059).
    menu.addSubmenu(materialMenu(menu.widget(), bodies, QString(), materialBound), tr("Material"), materialBound);
    // Its properties, its occurrence's and its component's (mitcad#496).
    menu.add(QStringLiteral("property-sets"), tr("Property Sets…"),
             [this, node] { openPropertySets({node.uid, node.occurrence, QString()}); });
    // A sheet-metal body (mitcad#210): its rules and Flat Pattern.
    if (const QJsonObject sheet = m_snapshot.sheet(node.uid); !sheet.isEmpty()) {
      const QString rules = sheet.value(QStringLiteral("rules")).toString();
      menu.add(QStringLiteral("sheet-rules"), tr("Edit Sheet Rules"), [this, rules] { m_host.editFeature(rules); });
      if (sheet.value(QStringLiteral("flat_pattern")).isObject()) {
        menu.add(QStringLiteral("export-dxf"), tr("Export Flat Pattern…"),
                 [this, node] { m_host.exportFlatPattern(node.uid); });
        // mitcad#2446.
        menu.add(QStringLiteral("drawing"), tr("Create Drawing of Flat Pattern…"),
                 [this, node] { m_host.createFlatPatternDrawing(node.uid); });
      } else {
        menu.add(QStringLiteral("flat-pattern"), tr("Create Flat Pattern"), [this, node] { editFlatPattern(node.uid); });
      }
    }
    menu.separator();
    renameEntry();
    // Only the body (or the selected bodies) goes (mitcad#1287); its
    // feature is deleted from its own row or the timeline.
    menu.add(QStringLiteral("delete"), bodies.size() > 1 ? tr("Delete Bodies") : tr("Delete Body"),
             [this, node] { deleteNode(node); });
    timelineEntry(feature);
    // The timeline's filter on the body's own steps (mitcad#3834): this
    // window's view, the strip's and the History list's; Show All in
    // Timeline clears it, as a component's.
    menu.add(QStringLiteral("filter"), tr("Show in Timeline Only"), [this, node] {
      m_timeline->setFilter(TimelineWidget::bodyFilter(node.uid), m_timeline->filterSubcomponents());
    });
    if (m_timeline->hidesFeatures()) {
      menu.add(QString(), tr("Show All in Timeline"),
               [this] { m_timeline->setFilter(QString(), m_timeline->filterSubcomponents()); });
    }
    // A comment for an AI agent on the body (mitcad#1119), before Save as
    // Mesh…, which stays the last entry before Collapse All.
    menu.add(QStringLiteral("comment"), tr("Add To-do…"), [this, node] {
      QJsonObject target{{QStringLiteral("body"), node.uid}};
      if (!node.occurrence.isEmpty()) {
        target.insert(QStringLiteral("occurrence"), node.occurrence);
      }
      m_host.addCommentOn(target, node.name);
    });
    saveAsMeshEntry();
    break;
  }
  case BrowserNode::Type::Sketch:
    menu.add(QStringLiteral("sketch"), tr("Edit Sketch"), [this, node] { m_host.editFeature(node.uid); });
    // Another plane or face, an offset and a rotation on it (mitcad#787);
    // a 3D sketch's support is not redefined (mitcad#1524).
    if (node.featureType != QStringLiteral("spatial_sketch")) {
      menu.add(QStringLiteral("offset-plane"), tr("Redefine Sketch Plane"), [this, node] {
        m_host.startCommand(QStringLiteral("sketch.redefine_plane"),
                            {SelectionItem{SelectKind::Sketch, node.uid, QString(), QString()}}, nullptr);
      });
      // Opened and turned into a 3D sketch in place (mitcad#1544).
      menu.add(QStringLiteral("sketch"), tr("Convert to 3D Sketch"),
               [this, node] { m_host.convertSketchTo3d(node.uid); });
    } else {
      // Opened and turned back into 2D in place (mitcad#1550).
      menu.add(QStringLiteral("sketch"), tr("Convert to 2D Sketch"),
               [this, node] { m_host.convertSketchTo2d(node.uid); });
    }
    // Its linked projections that no longer follow (mitcad#1303).
    if (const DocumentSnapshot::Feature* sketch = m_snapshot.feature(node.uid);
        sketch != nullptr && sketch->projectAgain > 0) {
      menu.add(QString::fromLatin1(projectionicons::kProjectAgain), tr("Project Again"),
               [this, node] { projectAgain(node.uid); });
    }
    // A whole earlier sketch projected into it (mitcad#4678).
    if (const DocumentSnapshot::Feature* sketch = m_snapshot.feature(node.uid);
        sketch != nullptr && sketch->isSketch() && sketch->sketchProjections > 0) {
      menu.add(QString::fromLatin1(projectionicons::kProjectAgain), tr("Project Sketch Again"),
               [this, node] { projectSketchAgain(node.uid); });
    }
    menu.add(QStringLiteral("look-at"), tr("Look At"), [this, item] { m_host.lookAt(item); });
    menu.add(QStringLiteral("export"), tr("Export DXF…"), [this, node] { m_host.exportSketch(node.uid); });
    // Copy and Paste (mitcad#2904): a planar sketch pasted as a sketch of
    // its own at the marker, on the same plane, for Redefine Sketch Plane
    // to move.
    if (node.featureType != QStringLiteral("spatial_sketch")) {
      menu.add(QStringLiteral("copy"), tr("Copy"), [this, node] { copySketch(node.uid); });
      menu.keysOfLast(QKeySequence(QKeySequence::Copy));
    }
    if (sketchToPaste()) {
      menu.add(QStringLiteral("paste"), tr("Paste"), [this] { pasteSketch(); });
      menu.keysOfLast(QKeySequence(QKeySequence::Paste));
    }
    // The timeline's Move to Component (mitcad#218): the sketch from the
    // occurrence of the row, with what goes with it.
    menu.add(QStringLiteral("move-to-component"), tr("Move to Component…"), [this, node] {
      moveToComponent({{QStringLiteral("component"), node.component},
                       {QStringLiteral("features"), QJsonArray{node.uid}},
                       {QStringLiteral("source_occurrence"), node.occurrence}});
    });
    featureFolderEntries();
    menu.separator();
    visibility();
    // Its dimensions drawn in the view outside sketch mode (mitcad#1772);
    // a 3D sketch's are not.
    if (node.featureType != QStringLiteral("spatial_sketch")) {
      const bool on = m_snapshot.sketchDimensionsShown(node.uid);
      menu.addCheckable(tr("Show Dimensions"), on, [this, node, on] { setSketchDimensionsShown(node.uid, !on); });
    }
    selectableEntry();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    timelineEntry(node.uid);
    // A comment for an AI agent on the sketch (mitcad#1119).
    menu.add(QStringLiteral("comment"), tr("Add To-do…"), [this, node] {
      m_host.addCommentOn({{QStringLiteral("feature"), node.uid}}, node.name);
    });
    break;
  case BrowserNode::Type::Datum:
    menu.add(QStringLiteral("edit"), tr("Edit %1").arg(node.shownName()), [this, node] { m_host.editFeature(node.uid); });
    if (plane) {
      menu.add(QStringLiteral("sketch"), tr("Create Sketch"), [this, item] { m_host.createSketchOn(item); });
      menu.add(QStringLiteral("look-at"), tr("Look At"), [this, item] { m_host.lookAt(item); });
    }
    // The timeline's Move to Component on construction geometry
    // (mitcad#3413, GitHub mitcad/Mitcad#1141): the feature from the
    // occurrence of the row, with what goes with it, as a sketch's row.
    if (node.featureType != QStringLiteral("joint_origin")) {
      menu.add(QStringLiteral("move-to-component"), tr("Move to Component…"), [this, node] {
        moveToComponent({{QStringLiteral("component"), node.component},
                         {QStringLiteral("features"), QJsonArray{node.uid}},
                         {QStringLiteral("source_occurrence"), node.occurrence}});
      });
    }
    featureFolderEntries();
    // Move/Copy on a curve feature's row (mitcad#4332: a Helix Curve), as
    // on a body's.
    if (isFeatureCurve(item)) {
      moveEntry();
    }
    menu.separator();
    visibility();
    // Keep Screen Size (mitcad#4634): a construction plane or axis drawn at
    // a size on the screen whatever the zoom, checked while it is.
    if (offersScreenSize(node.uid)) {
      const bool on = datumScreenSized(node.uid);
      menu.addCheckable(tr("Keep Screen Size"), on, [this, node, on] { setDatumScreenSize(node.uid, !on); });
      // Its size and its place in the view fitted again (mitcad#8084).
      menu.add(QString(), tr("Reset Size and Position"), [this, node] { resetDatumDrawing(node.uid); },
               datumResetBlocked(node.uid));
    }
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    timelineEntry(node.uid);
    break;
  case BrowserNode::Type::OriginDatum:
    // The root's planes while another component, placed elsewhere, is
    // active take no picks (mitcad#3322): the model would read them as the
    // active component's.
    if (plane && !(node.occurrence.isEmpty() && component_origin::rootOriginAside(m_snapshot))) {
      menu.add(QStringLiteral("sketch"), tr("Create Sketch"), [this, item] { m_host.createSketchOn(item); });
      menu.add(QStringLiteral("look-at"), tr("Look At"), [this, item] { m_host.lookAt(item); });
    }
    break;
  case BrowserNode::Type::Origin: {
    // A component's Origin folder (mitcad#3322): its own eye's Show or
    // Hide (mitcad#6001).
    if (!node.occurrence.isEmpty()) {
      visibility();
      break;
    }
    // As toggleVisibility decides: the origin is drawn only while its light
    // bulb and View › Show › Origins are both on (mitcad#1642, #1844).
    const bool drawn = node.visible && m_snapshot.showOrigins;
    const QString entry = drawn ? tr("Hide All") : tr("Show All");
    const QString icon = drawn ? QStringLiteral("eye-off") : QStringLiteral("eye");
    menu.addWithTip(icon, entry, [this, node] { toggleVisibility(node); }, QString());
    break;
  }
  case BrowserNode::Type::Bodies:
  case BrowserNode::Type::Sketches:
  case BrowserNode::Type::Construction: {
    // Show All / Hide All set the light bulbs in the folder (the folder's
    // eye only hides or shows the folder, mitcad#1771); Show All shows a
    // hidden folder too. A Bodies folder's bodies that follow Show When are
    // left as they are (mitcad#863): the entry's tooltip names them; with
    // nothing else to change it is disabled, the tooltip saying why.
    const bool hide = folderContentsShown(node);
    QString blocked;
    QString tip;
    if (node.type == BrowserNode::Type::Bodies) {
      const QStringList kept = conditionedBodies(node.component);
      const DocumentSnapshot::Component* def = m_snapshot.component(node.component);
      if (!kept.isEmpty() && def != nullptr && kept.size() == def->bodies.size() && node.visible) {
        blocked = bodiesFollowConditions(kept);
      } else if (!kept.isEmpty()) {
        tip = leftToConditions(kept);
      }
    }
    const QString entry = hide ? tr("Hide All") : tr("Show All");
    const QString icon = hide ? QStringLiteral("eye-off") : QStringLiteral("eye");
    if (!blocked.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 disabled: %2").arg(entry, logname::text(blocked));
      menu.add(icon, entry, [this, node, hide] { setFolderContents(node, !hide); }, blocked);
    } else {
      if (!tip.isEmpty()) {
        qDebug().noquote() << QStringLiteral("%1 tooltip: %2").arg(entry, tip);
      }
      menu.addWithTip(icon, entry, [this, node, hide] { setFolderContents(node, !hide); }, tip);
    }
    break;
  }
  case BrowserNode::Type::Units:
  case BrowserNode::Type::Settings:
    menu.add(QStringLiteral("units"), tr("Change Active Units"), [this] { changeUnits(); });
    if (node.type == BrowserNode::Type::Settings) {
      menu.add(QStringLiteral("export-on-save"), tr("Export on Save…"), [this] { m_host.editExportOnSave(); });
    }
    break;
  case BrowserNode::Type::ExportOnSave:
    menu.add(QStringLiteral("export-on-save"), tr("Export on Save…"), [this] { m_host.editExportOnSave(); });
    break;
  case BrowserNode::Type::NamedViews:
    menu.add(QStringLiteral("named-view"), tr("New Named View"), [this] {
      if (canChange()) {
        m_host.saveNamedView(QString(), false);
      }
    });
    break;
  case BrowserNode::Type::NamedView:
    menu.add(QStringLiteral("named-view"), tr("Show View"), [this, node] { m_host.showNamedView(node.uid); });
    if (node.uid == QStringLiteral("home")) {
      menu.add(QStringLiteral("home"), tr("Set Current View as Home"), [this] {
        if (canChange()) {
          m_host.saveNamedView(QStringLiteral("Home"), true);
        }
      });
    } else if (node.uid.startsWith(QStringLiteral("named:"))) {
      menu.add(QStringLiteral("named-view"), tr("Update with Current View"), [this, node] {
        if (canChange()) {
          m_host.saveNamedView(node.uid.mid(6), true);
        }
      });
      // Pitch, Yaw and Roll as numbers (mitcad#5476).
      menu.add(QStringLiteral("named-view"), tr("Edit Named View…"), [this, node] {
        if (canChange()) {
          m_host.editNamedView(node.uid.mid(6));
        }
      });
      // The Display State it brings with its camera (mitcad#5530), while
      // the design has any.
      if (!m_snapshot.displayStates.isEmpty()) {
        menu.addSubmenu(namedViewStateMenu(menu.widget(), node.uid.mid(6)), tr("Display State"));
      }
      menu.separator();
      renameEntry();
      menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    }
    break;
  case BrowserNode::Type::Analyses:
    menu.add(QStringLiteral("section-analysis"), tr("New Section Analysis"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.section"), {}, nullptr);
      }
    });
    // mitcad#620
    menu.add(QStringLiteral("print-analysis"), tr("New Print Analysis"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.print_analysis"), {}, nullptr);
      }
    });
    // mitcad#2166
    menu.add(QStringLiteral("draft-analysis"), tr("New Draft Analysis"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.draft_analysis"), {}, nullptr);
      }
    });
    // mitcad#2240
    menu.add(QStringLiteral("point-cloud-deviation"), tr("New Point Cloud Deviation"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.point_cloud_deviation"), {}, nullptr);
      }
    });
    // mitcad#2518
    menu.add(QStringLiteral("min-radius"), tr("New Minimum Radius"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.min_radius"), {}, nullptr);
      }
    });
    // mitcad#2519
    menu.add(QStringLiteral("minimum-distance"), tr("New Minimum Distance"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.minimum_distance"), {}, nullptr);
      }
    });
    // mitcad#2638
    menu.add(QStringLiteral("accessibility-analysis"), tr("New Accessibility Analysis"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.accessibility_analysis"), {}, nullptr);
      }
    });
    // The surface quality analyses (mitcad#2517).
    for (const QString& type : surfaceAnalysisTypes()) {
      const QString text = type == QStringLiteral("zebra")       ? tr("New Zebra")
                           : type == QStringLiteral("curvature") ? tr("New Curvature Map")
                           : type == QStringLiteral("isocurve")  ? tr("New Isocurve Analysis")
                                                                 : tr("New Environment Map");
      menu.add(surfaceAnalysisIcon(type), text, [this, type] {
        if (canChange()) {
          m_host.startCommand(surfaceAnalysisCommand(type), {}, nullptr);
        }
      });
    }
    // mitcad#2664
    menu.add(QStringLiteral("interference"), tr("New Interference"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.interference"), {}, nullptr);
      }
    });
    // mitcad#7292
    menu.add(QStringLiteral("manufacturing-check"), tr("New Manufacturing Check"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.manufacturing_check"), {}, nullptr);
      }
    });
    // mitcad#2639
    menu.add(QStringLiteral("thickness-analysis"), tr("New Thickness Analysis"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.thickness_analysis"), {}, nullptr);
      }
    });
    // mitcad#3636: opens Inspect › Curvature Comb, whose OK keeps it here.
    menu.add(QStringLiteral("curvature-comb"), tr("New Curvature Comb…"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.curvature_comb"), {}, nullptr);
      }
    });
    // mitcad#3867
    menu.add(QStringLiteral("symmetry-check"), tr("New Symmetry Check"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.symmetry_check"), {}, nullptr);
      }
    });
    // mitcad#5960
    menu.add(QStringLiteral("surface-type-analysis"), tr("New Surface Type Analysis"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.surface_type_analysis"), {}, nullptr);
      }
    });
    // mitcad#7237
    menu.add(QStringLiteral("tolerance-stack"), tr("New Tolerance Stack"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.tolerance_stack"), {}, nullptr);
      }
    });
    break;
  case BrowserNode::Type::Joints:
    // Joints (mitcad#55): in the component the folder is in, when active.
    for (const auto& [id, icon, text] : {std::tuple{"assemble.joint", "joint", tr("New Joint")},
                                         std::tuple{"assemble.as_built_joint", "as-built-joint", tr("New As-Built Joint")},
                                         std::tuple{"assemble.rigid_group", "rigid-group", tr("New Rigid Group")},
                                         std::tuple{"assemble.constraint_one", "constraint-one", tr("New Constraint")},
                                         std::tuple{"assemble.constraint", "constraint", tr("New Constraint Set")}}) {
      const QString command = QString::fromLatin1(id);
      menu.add(QString::fromLatin1(icon), text, [this, command] {
        if (canChange()) {
          m_host.startCommand(command, {}, nullptr);
        }
      });
    }
    break;
  case BrowserNode::Type::Joint: {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(node.uid);
    menu.add(QStringLiteral("edit"), tr("Edit %1").arg(node.name), [this, node] { m_host.editFeature(node.uid); });
    if (!m_snapshot.joint(node.uid).value(QStringLiteral("motions")).toArray().isEmpty()) {
      menu.add(QStringLiteral("drive-joint"), tr("Drive %1").arg(node.name), [this, item] {
        if (canChange()) {
          m_host.startCommand(QStringLiteral("assemble.drive_joint"), {item}, nullptr);
        }
      });
      menu.add(QStringLiteral("drive-joint"), tr("Animate %1").arg(node.name), [this, node] {
        if (canChange()) {
          m_host.animateJoint(node.uid, QString());
        }
      });
    }
    // As a feature row's Suppress Features (mitcad#2376): the selected
    // feature and joint rows when this row is among them, else the joint;
    // suppressing asks about the features that use them.
    const bool suppressed = feature != nullptr && feature->suppressed;
    menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress") : tr("Suppress"), [this, node, suppressed] {
      setFeaturesSuppressed(featuresToSuppress(node.uid, node), !suppressed);
    });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    timelineEntry(node.uid);
    break;
  }
  case BrowserNode::Type::Analysis:
    menu.add(QStringLiteral("edit"),
             node.featureType == QStringLiteral("zebra")       ? tr("Edit Zebra")
             : node.featureType == QStringLiteral("curvature") ? tr("Edit Curvature Map")
             : node.featureType == QStringLiteral("isocurve")  ? tr("Edit Isocurve Analysis")
             : node.featureType == QStringLiteral("environment") ? tr("Edit Environment Map") // mitcad#2517
             : node.featureType == QStringLiteral("print") ? tr("Edit Print Analysis")
             : node.featureType == QStringLiteral("draft") ? tr("Edit Draft Analysis")
             : node.featureType == QStringLiteral("point_cloud_deviation") ? tr("Edit Point Cloud Deviation")
             : node.featureType == QStringLiteral("min_radius")            ? tr("Edit Minimum Radius") // mitcad#2518
             : node.featureType == QStringLiteral("minimum_distance")      ? tr("Edit Minimum Distance") // mitcad#2519
             : node.featureType == QStringLiteral("accessibility") ? tr("Edit Accessibility Analysis") // mitcad#2638
             // A kept check runs again in its panel (mitcad#2664).
             : node.featureType == QStringLiteral("interference")          ? tr("Run Interference")
             : node.featureType == QStringLiteral("manufacturing") ? tr("Run Manufacturing Check") // mitcad#7292
             : node.featureType == QStringLiteral("thickness")             ? tr("Edit Thickness Analysis") // mitcad#2639
             : node.featureType == QStringLiteral("curvature_comb")        ? tr("Edit Curvature Comb") // mitcad#3636
             : node.featureType == QStringLiteral("symmetry")              ? tr("Edit Symmetry Check") // mitcad#3867
             : node.featureType == QStringLiteral("surface_type") ? tr("Edit Surface Type Analysis") // mitcad#5960
             // Calculated again in its panel (mitcad#7237).
             : node.featureType == QStringLiteral("tolerance_stack") ? tr("Edit Tolerance Stack")
                                                                           : tr("Edit Section Analysis"),
             [this, node] { m_host.editAnalysis(node.uid); });
    // A section's other side (mitcad#1975: here, no longer in the
    // toolbar's Inspect menu; its Hide is Remove Section Analysis).
    if (node.featureType == QStringLiteral("section")) {
      menu.add(QStringLiteral("flip"), tr("Flip Section Analysis"), [this, node] {
        QJsonObject def = m_snapshot.analysis(node.uid);
        if (def.isEmpty() || !canChange()) {
          return;
        }
        for (const char* key : {"name", "visible", "section", "error"}) {
          def.remove(QLatin1String(key));
        }
        def.insert(QStringLiteral("flip"), !def.value(QStringLiteral("flip")).toBool());
        m_host.runModelCommand(browserCommand("edit_analysis", {{QStringLiteral("name"), node.uid}, {QStringLiteral("def"), def}}));
      });
    }
    // A copy right after it, to compare another tolerance (mitcad#7237).
    if (node.featureType == QStringLiteral("tolerance_stack")) {
      menu.add(QStringLiteral("copy"), tr("Duplicate"), [this, node] {
        if (canChange()) {
          m_host.runModelCommand(browserCommand("duplicate_analysis", {{QStringLiteral("name"), node.uid}}));
        }
      });
    }
    menu.separator();
    // No Show or Hide for an interference check, which has no light bulb
    // (mitcad#2664), nor for a tolerance stack (mitcad#7237).
    visibility();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Motion links (mitcad#466): in the component the folder is in.
  case BrowserNode::Type::MotionLinks:
    menu.add(QStringLiteral("motion-link"), tr("New Motion Link"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("assemble.motion_link"), {}, nullptr);
      }
    });
    break;
  // Simulation studies (mitcad#1335).
  case BrowserNode::Type::SimulationStudies:
    menu.add(QStringLiteral("simulate-study"), tr("New Study"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("simulate.new_study"), {}, nullptr);
      }
    });
    break;
  case BrowserNode::Type::SimulationStudy: {
    // One that cannot be opened here (mitcad#7998): it can only be deleted.
    if (node.unavailable) {
      menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
      break;
    }
    menu.add(QStringLiteral("edit"), tr("Edit Study"),
             [this, node] { m_host.runSimulationAction(QStringLiteral("edit"), node.uid); });
    menu.add(QStringLiteral("simulate-check"), tr("Check"),
             [this, node] { m_host.runSimulationAction(QStringLiteral("check"), node.uid); });
    // Cancel Solve in place of Solve while it is solved (mitcad#6426).
    if (const QString cancel = m_host.simulationCancelName(node.uid); !cancel.isEmpty()) {
      menu.add(QStringLiteral("cancel"), cancel,
               [this, node] { m_host.runSimulationAction(QStringLiteral("cancel"), node.uid); });
    } else {
      menu.add(QStringLiteral("simulate-solve"), tr("Solve"),
               [this, node] { m_host.runSimulationAction(QStringLiteral("solve"), node.uid); });
    }
    // Its eye (Show Results / Hide Results, mitcad#8158), then the panel.
    visibilityAs(tr("Show Results"), tr("Hide Results"));
    menu.add(QStringLiteral("simulate-results"), tr("Results"),
             [this, node] { m_host.runSimulationAction(QStringLiteral("results"), node.uid); });
    // A flow study has no contacts (mitcad#6074).
    const QString kind = m_snapshot.simulationStudy(node.uid).value(QStringLiteral("kind")).toString();
    // Nor has a fatigue study any of its own (mitcad#6150).
    // Nor has a loudspeaker study (mitcad#7998): its walls are as if glued.
    if (!simulate::isFlowKind(kind) && kind != QStringLiteral("fatigue") && kind != QStringLiteral("loudspeaker")) {
      // Bonded contacts between its bodies found again (mitcad#3283).
      menu.add(QStringLiteral("contact-set"), tr("Find Contacts"),
               [this, node] { m_host.runSimulationAction(QStringLiteral("find_contacts"), node.uid); });
      // Library fasteners and modeled threads proposed as bolts (mitcad#3355).
      menu.add(QStringLiteral("build-fasteners"), tr("Find Bolts"),
               [this, node] { m_host.runSimulationAction(QStringLiteral("find_bolts"), node.uid); });
    }
    menu.separator();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  }
  case BrowserNode::Type::SimulationItem:
    if (node.featureType == QStringLiteral("material")) {
      // A body's material row (mitcad#5925): Study Material on the body,
      // or the study's override removed (the body itself keeps its own).
      menu.add(QStringLiteral("edit"), tr("Edit"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
      });
      menu.add(QStringLiteral("material"), tr("Use Body's Own Material"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("delete"), node.feature, node.featureType, node.uid);
      });
      break;
    }
    if (node.featureType == QStringLiteral("kept_result")) {
      // A flow study's kept result (mitcad#6123): beside the others, or its
      // parameters' values into the design.
      menu.add(QStringLiteral("simulate-compare"), tr("Compare Results"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
      });
      menu.add(QStringLiteral("parameters"), tr("Use These Values"), [this, node] {
        if (canChange()) {
          m_host.runSimulationAction(QStringLiteral("use"), node.feature, node.featureType, node.uid);
        }
      });
      menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
      break;
    }
    if (node.featureType == QStringLiteral("plastic")) {
      // A plastic body's row (mitcad#3354): Plasticity on it, or the body
      // elastic again (the body itself stays).
      menu.add(QStringLiteral("edit"), tr("Edit"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
      });
      menu.add(QStringLiteral("delete"), tr("Make Elastic"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("delete"), node.feature, node.featureType, node.uid);
      });
      break;
    }
    if (node.featureType == QStringLiteral("member")) {
      // A beam's or a shell's row (mitcad#4809): Beam or Shell on it, or
      // the body a solid again (the body itself stays).
      menu.add(QStringLiteral("edit"), tr("Edit"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
      });
      menu.add(QStringLiteral("delete"), tr("Make Solid"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("delete"), node.feature, node.featureType, node.uid);
      });
      break;
    }
    if (node.featureType == QStringLiteral("contact") || node.featureType == QStringLiteral("bolt")) {
      // A contact row (mitcad#3283) or a bolt row (mitcad#3278): its panel
      // (Contact, Bolt Preload), kept but left out of the solve.
      const QString list = node.featureType == QStringLiteral("bolt") ? QStringLiteral("bolts") : QStringLiteral("contacts");
      bool suppressed = false;
      for (const QJsonValue& value : m_snapshot.simulationStudy(node.feature).value(list).toArray()) {
        if (value.toObject().value(QStringLiteral("name")).toString() == node.uid) {
          suppressed = value.toObject().value(QStringLiteral("suppressed")).toBool();
        }
      }
      menu.add(QStringLiteral("edit"), tr("Edit"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
      });
      menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress") : tr("Suppress"), [this, node] {
        m_host.runSimulationAction(QStringLiteral("suppress"), node.feature, node.featureType, node.uid);
      });
      menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
      break;
    }
    menu.add(QStringLiteral("edit"), tr("Edit"), [this, node] {
      m_host.runSimulationAction(QStringLiteral("edit"), node.feature, node.featureType, node.uid);
    });
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Motion studies and contact sets (mitcad#454).
  case BrowserNode::Type::MotionStudies:
    menu.add(QStringLiteral("motion-study"), tr("New Motion Study"), [this] {
      if (canChange()) {
        m_host.openMotionStudy(QString());
      }
    });
    break;
  case BrowserNode::Type::MotionStudy:
    menu.add(QStringLiteral("motion-study"), tr("Play %1").arg(node.name),
             [this, node] { m_host.openMotionStudy(node.uid); });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  case BrowserNode::Type::ContactSets:
    menu.add(QStringLiteral("contact-set"), tr("New Contact Set"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("assemble.contact_set"), {}, nullptr);
      }
    });
    break;
  case BrowserNode::Type::ContactSet: {
    menu.add(QStringLiteral("edit"), tr("Edit %1").arg(node.name), [this, node] { m_host.editContactSet(node.uid); });
    const bool suppressed = m_snapshot.contactSet(node.uid).value(QStringLiteral("suppressed")).toBool();
    menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress") : tr("Suppress"), [this, node, suppressed] {
      if (canChange() &&
          m_host.runModelCommand(browserCommand("edit_contact_set", {{QStringLiteral("name"), node.uid},
                                                          {QStringLiteral("suppressed"), !suppressed}}))) {
        qDebug().noquote() << QStringLiteral("%1 %2").arg(suppressed ? QStringLiteral("Unsuppressed")
                                                                     : QStringLiteral("Suppressed"),
                                                          node.name);
      }
    });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  }
  // Saved Positions of the assembly (mitcad#3705).
  case BrowserNode::Type::Positions:
    menu.add(QStringLiteral("position"), tr("Capture Position"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("assemble.capture_position"), {}, nullptr);
      }
    });
    break;
  case BrowserNode::Type::Position:
    menu.add(QStringLiteral("position"), tr("Show %1").arg(node.name), [this, node] { showPosition(node); });
    menu.add(QStringLiteral("position"), tr("Capture Again"), [this, node] { capturePositionAgain(node); });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Display States (mitcad#5530).
  case BrowserNode::Type::DisplayStates:
    menu.add(QStringLiteral("eye-half"), tr("Save Display State"), [this] { saveDisplayState(QString(), false); });
    break;
  case BrowserNode::Type::DisplayState: {
    const QString state = node.uid;
    menu.add(QStringLiteral("eye-half"), tr("Apply Display State"), [this, state] { applyDisplayState(state); });
    menu.add(QStringLiteral("eye-half"), tr("Update with Current Display"),
             [this, state] { saveDisplayState(state, true); });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  }
  // The design's purchased items (mitcad#5005).
  case BrowserNode::Type::PurchasedItems:
    menu.add(QStringLiteral("parts-list"), tr("Add Purchased Item…"),
             [this] { build::addPurchasedItem(m_host, m_window); });
    break;
  case BrowserNode::Type::PurchasedItem: {
    const QString designation = node.uid;
    menu.add(QStringLiteral("edit"), tr("Edit Purchased Item…"),
             [this, designation] { build::editPurchasedItem(m_host, m_window, designation); });
    menu.add(QStringLiteral("parts-list"), tr("Add Purchased Item…"),
             [this] { build::addPurchasedItem(m_host, m_window); });
    menu.separator();
    menu.add(QStringLiteral("delete"), tr("Remove Purchased Item"), [this, node] { deleteNode(node); });
    break;
  }
  case BrowserNode::Type::Feature:
    // The timeline's menu of the feature (mitcad#177).
    // (its own menu ends with Collapse All). That menu runs its action before
    // it returns: the reads kept for this one end first, or the action would
    // read the model as it was before its own changes.
    reads.reset();
    featureMenu(node.uid, at, node);
    return;
  case BrowserNode::Type::SheetRules:
    menu.add(QStringLiteral("sheet-rules"), tr("Edit Sheet Rules"), [this, node] { m_host.editFeature(node.uid); });
    // Their values into a library, and the link to one given up
    // (mitcad#6984); a standard box's rules are the box's own.
    if (const QJsonObject rules = sheetRulesDefinition(m_host.model(), node.uid);
        !rules.isEmpty() && !rules.contains(QStringLiteral("standard_box"))) {
      const auto copyTo = [this, node](const QString& library) {
        return [this, node, library] {
          if (!canChange()) {
            return;
          }
          const bool done = copySheetRulesToLibrary(m_host, node.uid, library);
          if (done) {
            m_host.showStatus(tr("The sheet rules were copied to %1.").arg(sheetRulesPlaceName(library)),
                              NoticeLevel::Success);
          }
        };
      };
      const QString user = QStringLiteral("user");
      if (m_host.projectFolder().isEmpty()) {
        menu.add(QStringLiteral("library"), tr("Copy to My Library"), copyTo(user));
      } else {
        const QString project = QStringLiteral("project");
        menu.addGroup(tr("Copy to"),
                      {{QStringLiteral("library"), sheetRulesPlaceName(user), copyTo(user)},
                       {QStringLiteral("library"), sheetRulesPlaceName(project), copyTo(project)}});
      }
      if (rules.value(QStringLiteral("origin")).isObject()) {
        menu.add(QStringLiteral("sheet-rules"), tr("Detach from Library"), [this, node] {
          if (canChange()) {
            m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.detach")},
                                    {QStringLiteral("feature"), node.uid}});
          }
        });
      }
    }
    timelineEntry(node.uid);
    break;
  case BrowserNode::Type::FlatPattern:
    menu.add(QStringLiteral("flat-pattern"), tr("Edit Flat Pattern"), [this, node] { editFlatPattern(node.uid); });
    menu.add(node.visible ? QStringLiteral("eye-off") : QStringLiteral("eye"),
             node.visible ? tr("Show Folded") : tr("Show Flat"), [this, node] { toggleVisibility(node); });
    menu.add(QStringLiteral("export-dxf"), tr("Export DXF…"), [this, node] { m_host.exportFlatPattern(node.uid); });
    // A drawing with this Flat Pattern placed on it (mitcad#2446).
    menu.add(QStringLiteral("drawing"), tr("Create Drawing of Flat Pattern…"),
             [this, node] { m_host.createFlatPatternDrawing(node.uid); });
    menu.separator();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Annotations (mitcad#702): the window where they are listed and
  // edited, and Measure, which keeps new ones; Hide or Show as its eye
  // (mitcad#2041).
  case BrowserNode::Type::Measurements:
    menu.add(QStringLiteral("annotations"), tr("Annotations…"), [this] { m_host.openAnnotations(); });
    menu.add(QStringLiteral("measure"), tr("Measure"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.measure"), {}, nullptr);
      }
    });
    menu.separator();
    visibility();
    break;
  // One annotation, the Notebook, its pages and Named Places (mitcad#8137):
  // their entries are BrowserNotebook's.
  case BrowserNode::Type::Annotation:
  case BrowserNode::Type::Notebook:
  case BrowserNode::Type::OpenTodos:
  case BrowserNode::Type::InstructionsPage:
  case BrowserNode::Type::PageFolder:
  case BrowserNode::Type::Page:
  case BrowserNode::Type::NamedPlaces:
  case BrowserNode::Type::NamedPlace: {
    const std::vector<NotebookEntry> entries = notebookEntries(node, m_snapshot.notebook, m_snapshot.measurements);
    std::vector<Menu::GroupEntry> group;
    for (std::size_t i = 0; i < entries.size(); ++i) {
      const NotebookEntry& entry = entries[i];
      const auto call = [this, node, action = entry.action] {
        m_host.runNotebookAction(action, node.uid, node.component);
      };
      if (entry.separatorBefore) {
        menu.separator();
      }
      if (entry.group.isEmpty()) {
        menu.add(entry.icon, entry.text, call);
        continue;
      }
      group.emplace_back(entry.icon, entry.text, call, entry.checkable, entry.checked);
      if (i + 1 == entries.size() || entries[i + 1].group != entry.group) {
        menu.addGroup(entry.group, group);
        group.clear();
      }
    }
    if (node.hasEye && node.type != BrowserNode::Type::Annotation) {
      menu.separator();
      visibility();
    }
    if (node.type == BrowserNode::Type::Annotation || node.type == BrowserNode::Type::PageFolder ||
        node.type == BrowserNode::Type::Page || node.type == BrowserNode::Type::NamedPlace) {
      menu.separator();
      renameEntry();
      menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    }
    break;
  }
  // Drawings kept in the design (mitcad#707): a new one in the folder's
  // component; a drawing opened over the view.
  case BrowserNode::Type::Drawings:
    menu.add(QStringLiteral("drawing"), tr("Create Drawing…"), [this, node] { m_host.createDrawing(node.component); });
    break;
  case BrowserNode::Type::Drawing:
    menu.add(QStringLiteral("drawing"), tr("Open"), [this, node] { m_host.openDrawing(node.uid); });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Image references (mitcad#782): a new one; one edited in its panel or
  // calibrated by two points.
  case BrowserNode::Type::ImageReferences:
    menu.add(QStringLiteral("image-reference"), tr("Insert Image Reference"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("insert.image_reference"), {}, nullptr);
      }
    });
    break;
  // Point clouds (mitcad#2240): a new one; one moved, measured against a
  // body, shown or hidden, renamed, deleted.
  case BrowserNode::Type::PointClouds:
    menu.add(QStringLiteral("point-cloud"), tr("Insert Point Cloud"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("insert.point_cloud"), {}, nullptr);
      }
    });
    break;
  case BrowserNode::Type::PointCloud:
    menu.add(QStringLiteral("point-cloud"), tr("Move Point Cloud"), [this, node] {
      if (canChange()) {
        m_host.movePointCloud(node.uid);
      }
    });
    menu.add(QStringLiteral("point-cloud-deviation"), tr("New Point Cloud Deviation"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("inspect.point_cloud_deviation"), {}, nullptr);
      }
    });
    // The point cloud tools on this cloud (mitcad#2516).
    menu.add(QStringLiteral("point-cloud-align"), tr("Align Point Cloud"), [this, node] {
      if (canChange()) {
        m_host.startPointCloudTool(QStringLiteral("insert.align_point_cloud"), node.uid);
      }
    });
    menu.add(QStringLiteral("point-cloud-filter"), tr("Filter Point Cloud"), [this, node] {
      if (canChange()) {
        m_host.startPointCloudTool(QStringLiteral("insert.filter_point_cloud"), node.uid);
      }
    });
    menu.add(QStringLiteral("point-cloud-mesh"), tr("Reconstruct Mesh"), [this, node] {
      if (canChange()) {
        m_host.startPointCloudTool(QStringLiteral("insert.reconstruct_point_cloud"), node.uid);
      }
    });
    // A survey's ground (mitcad#3363).
    menu.add(QStringLiteral("point-cloud"), tr("Extract Contours"), [this, node] {
      if (canChange()) {
        m_host.startPointCloudTool(QStringLiteral("insert.extract_contours"), node.uid);
      }
    });
    menu.add(QStringLiteral("point-cloud"), tr("Terrain Volume"), [this, node] {
      if (canChange()) {
        m_host.startPointCloudTool(QStringLiteral("inspect.terrain_volume"), node.uid);
      }
    });
    // How the view draws it for the session (mitcad#3533), also in a 2D
    // sketch: nothing in the design changes, so no canChange(). Its clip
    // turned off and on again, once one is given.
    menu.add(QStringLiteral("point-cloud-display"), tr("Point Cloud Display"),
             [this, node] { m_host.editPointCloudDisplay(node.uid); });
    if (const std::optional<bool> clipping = m_host.pointCloudClipping(node.uid)) {
      const bool on = *clipping;
      menu.add(QStringLiteral("point-cloud-display"), on ? tr("Show All Points") : tr("Clip Points"),
               [this, node, on] { m_host.setPointCloudClipping(node.uid, !on); });
    }
    menu.separator();
    visibility();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  case BrowserNode::Type::ImageReference:
    menu.add(QStringLiteral("edit"), tr("Edit Image Reference"), [this, node] { m_host.editImageReference(node.uid); });
    menu.add(QStringLiteral("image-calibrate"), tr("Calibrate Image Reference"), [this, node] {
      if (canChange()) {
        m_host.calibrateImageReference(node.uid);
      }
    });
    menu.separator();
    visibility();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Decals (mitcad#2244): the folder inserts one; a decal is edited in its
  // panel, shown or hidden, renamed and deleted.
  case BrowserNode::Type::Decals:
    menu.add(QStringLiteral("decal"), tr("Insert Decal"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("insert.decal"), {}, nullptr);
      }
    });
    break;
  case BrowserNode::Type::Decal:
    menu.add(QStringLiteral("edit"), tr("Edit Decal"), [this, node] { m_host.editDecal(node.uid); });
    menu.separator();
    visibility();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // Exploded views (mitcad#2113): the folder makes a new one, by hand or
  // by Auto Explode; a view is shown exploded or assembled, edited and
  // played in the Explode panel, renamed and deleted.
  case BrowserNode::Type::ExplodeViews:
    menu.add(QStringLiteral("explode-view"), tr("New Exploded View"), [this] {
      if (canChange()) {
        m_host.openExplodeView(QString());
      }
    });
    break;
  case BrowserNode::Type::ExplodeView: {
    const bool shown = m_host.shownExplodeView() == node.uid;
    menu.add(QStringLiteral("explode-view"), shown ? tr("Show Assembled") : tr("Show Exploded"),
             [this, node, shown] { m_host.showExplodeView(shown ? QString() : node.uid); });
    menu.add(QStringLiteral("edit"), tr("Edit Exploded View"), [this, node] {
      if (canChange()) {
        m_host.openExplodeView(node.uid);
      }
    });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  }
  // Sketch blocks (mitcad#2110): a block edited in a sketch of its own,
  // renamed, deleted (not while it has instances).
  case BrowserNode::Type::SketchBlock: {
    menu.add(QStringLiteral("edit-block"), tr("Edit Block"), [this, node] {
      if (canChange()) {
        m_host.editSketchBlock(node.uid);
      }
    });
    menu.separator();
    renameEntry();
    const int instances = node.featureType.toInt();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); },
             instances > 0 ? tr("The block has %n instance(s): explode or delete them first", nullptr, instances)
                           : QString());
    break;
  }
  // The Center of Mass marker (mitcad#1094): shown or hidden, deleted.
  case BrowserNode::Type::CenterOfMass:
    visibility();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  // CAM (mitcad#1013): a new setup, every setup's toolpaths; a setup's
  // panel, toolpaths, playback and program, its place among the setups;
  // an operation's panel, toolpath, suppression and place.
  case BrowserNode::Type::CamFolder:
    menu.add(QStringLiteral("cnc-setup"), tr("New Setup"), [this] {
      if (canChange()) {
        m_host.startCommand(QStringLiteral("make.cam_setup"), {}, nullptr);
      }
    });
    // A copied setup pasted as a new one (C2b).
    menu.add(QStringLiteral("paste"), tr("Paste Setup"),
             [this] {
               if (canChange()) {
                 m_host.pasteCamSetup();
               }
             },
             m_host.hasCamSetupCopied() ? QString() : tr("Copy a setup first"));
    menu.keysOfLast(QKeySequence(QKeySequence::Paste));
    // A setup's template of the user's library made a new setup (idea C1).
    menu.add(QStringLiteral("cnc-setup"), tr("Insert Setup Template…"), [this] {
      if (canChange()) {
        m_host.insertCamTemplate(0, std::numeric_limits<int>::max());
      }
    });
    menu.add(QStringLiteral("cnc-generate"), tr("Generate"), [this] { m_host.runCamAction(QStringLiteral("generate"), 0); });
    // The whole job's sheet (setup sheets SS5): a summary, then each setup.
    menu.add(QStringLiteral("cnc-post"), tr("Setup Sheet (All Setups)…"),
             [this] { m_host.runCamAction(QStringLiteral("setup_sheet"), 0); },
             m_snapshot.camSetups.isEmpty() ? tr("Add a setup first") : QString());
    break;
  case BrowserNode::Type::CamSetup: {
    const int id = node.uid.toInt();
    menu.add(QStringLiteral("edit"), tr("Edit"), [this, id] { m_host.editCamSetup(id); });
    menu.add(QStringLiteral("cnc-generate"), tr("Generate"),
             [this, id] { m_host.runCamAction(QStringLiteral("generate"), id); });
    menu.add(QStringLiteral("cnc-simulate"), tr("Simulate"),
             [this, id] { m_host.runCamAction(QStringLiteral("simulate"), id); });
    menu.add(QStringLiteral("cnc-post"), tr("Post Process…"), [this, id] { m_host.runCamAction(QStringLiteral("post"), id); });
    // Setup Sheet… (A9): the operator's page, saved and opened to print.
    menu.add(QStringLiteral("cnc-post"), tr("Setup Sheet…"),
             [this, id] { m_host.runCamAction(QStringLiteral("setup_sheet"), id); });
    // Sanity Check (mitcad#8011): its report, and the file posted since
    // against the program it reviewed.
    menu.add(QStringLiteral("manufacturing-check"), tr("Sanity Check"),
             [this, id] { m_host.runCamAction(QStringLiteral("sanity_check"), id); });
    // Sort by Tool (PT3): its operations grouped by tool, never one ahead
    // of what it depends on; one undo step; the status line says what moved
    // and what could not.
    const bool turning = m_snapshot.camSetup(id).value(QStringLiteral("turning")).toBool();
    menu.add(
        QStringLiteral("cnc-tool-library"), tr("Sort by Tool"),
        [this, id, name = node.name] {
          QJsonObject result;
          if (canChange() &&
              m_host.runModelCommand(browserCommand("cam_setup_sort_by_tool", {{QStringLiteral("setup"), id}}), &result)) {
            const QString words = cam::sortByToolWords(result, m_snapshot.camSetup(id));
            qDebug().noquote() << QStringLiteral("CAM setup %1 sorted by tool: %2 %3")
                                      .arg(name, words,
                                           QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact)));
            m_host.showStatus(words, NoticeLevel::Information);
          }
        },
        turning ? tr("A lathe setup keeps its order") : QString());
    // A vise or a plate of the user's library put under its stock (FX2).
    menu.add(QStringLiteral("cnc-tool-library"), tr("Insert Fixture…"),
             [this, id] {
               if (canChange()) {
                 m_host.runCamAction(QStringLiteral("insert_fixture"), id);
               }
             },
             turning ? tr("Fixtures are for mill setups") : QString());
    // Its machine's tools against their crib (Tool Library…): the changes
    // shown, the design's tools updated when agreed.
    menu.add(QStringLiteral("cnc-tool-library"), tr("Update Tools from Crib…"),
             [this, id] { m_host.runCamAction(QStringLiteral("update_tools"), id); });
    // A nest's sheet (mitcad#7222): the nest's parts and lengths, and its
    // parts laid out again with them as they are now.
    if (m_snapshot.camSetup(id).value(QStringLiteral("nest")).isObject()) {
      menu.add(QStringLiteral("cell-grid"), tr("Edit Nest…"),
               [this, id] { m_host.runCamAction(QStringLiteral("edit_nest"), id); });
      menu.add(QStringLiteral("cell-grid"), tr("Nest Again"),
               [this, id] { m_host.runCamAction(QStringLiteral("nest_again"), id); });
    }
    // New Operation (HR0, user 2026-12-14): the ribbon's operations, the
    // new one going into this setup, last, whichever setup is current.
    {
      auto* submenu = new QMenu(tr("New Operation"), menu.widget());
      for (const DocumentHost::CamCommandEntry& entry : m_host.camNewOperationCommands(turning)) {
        const QString command = entry.id;
        QObject::connect(submenu->addAction(themeIcon(entry.icon), entry.name), &QAction::triggered, submenu,
                         [this, id, command] {
                           if (canChange()) {
                             m_host.newCamOperationIn(id, command);
                           }
                         });
      }
      if (!submenu->isEmpty()) {
        menu.addSubmenu(submenu, tr("New Operation"));
      } else {
        delete submenu;
      }
    }
    // Make Hole Operations… (HR2): a Spot and a Drill a group of its holes.
    if (!turning) {
      menu.add(QStringLiteral("cnc-drill"), tr("Make Hole Operations…"), [this, id] {
        if (canChange()) {
          m_host.runCamAction(QStringLiteral("make_hole_operations"), id);
        }
      });
    }
    // The whole setup copied (C2b), to paste as a new setup here or in
    // another open design.
    menu.add(QStringLiteral("copy"), tr("Copy"), [this, id] {
      m_host.copyCamSetup(id);
      qInfo().noquote() << QStringLiteral("CAM setup copied: %1").arg(id);
    });
    menu.keysOfLast(QKeySequence(QKeySequence::Copy));
    // The operations copied, pasted last in this setup (idea C2).
    menu.add(QStringLiteral("paste"), tr("Paste Operations"),
             [this, id] { pasteCamOperations(id, std::numeric_limits<int>::max()); },
             m_host.hasCamOperationsCopied() ? QString() : tr("Copy operations first"));
    if (!m_host.hasCamSetupCopied()) {
      menu.keysOfLast(QKeySequence(QKeySequence::Paste));
    }
    menu.add(QStringLiteral("paste"), tr("Paste Setup"),
             [this] {
               if (canChange()) {
                 m_host.pasteCamSetup();
               }
             },
             m_host.hasCamSetupCopied() ? QString() : tr("Copy a setup first"));
    if (m_host.hasCamSetupCopied()) {
      menu.keysOfLast(QKeySequence(QKeySequence::Paste));
    }
    // Templates (idea C1): this setup with everything in it saved in the
    // user's library; a template's operations put last into it.
    menu.add(QStringLiteral("export"), tr("Save Setup as Template…"), [this, id] { m_host.saveCamTemplate(id, {}); },
             turning ? tr("Templates are for mill setups") : QString());
    menu.add(QStringLiteral("paste"), tr("Insert Template…"),
             [this, id] {
               if (canChange()) {
                 m_host.insertCamTemplate(id, std::numeric_limits<int>::max());
               }
             },
             turning ? tr("Templates are for mill setups") : QString());
    menu.separator();
    const int index = camIndex(node);
    const int count = static_cast<int>(m_snapshot.camSetups.size());
    menu.add(QStringLiteral("view-arrow-up"), tr("Move Up"), [this, node, index] { moveCamSetup(node, index - 1); },
             index > 0 ? QString() : tr("It is the first setup"));
    menu.add(QStringLiteral("view-arrow-down"), tr("Move Down"), [this, node, index] { moveCamSetup(node, index + 1); },
             index + 1 < count ? QString() : tr("It is the last setup"));
    menu.separator();
    visibility();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    camCommentEntry();
    break;
  }
  // A lathe setup's block of manual G-code (mitcad#2506): Edit opens the
  // setup's panel with its blocks; Delete takes the block out of the setup
  // (with the other selected rows, as the Delete key: mitcad#2532).
  case BrowserNode::Type::CamManualCode: {
    const int setup = node.camSetup.toInt();
    menu.add(QStringLiteral("edit"), tr("Edit"), [this, setup] { m_host.editCamSetup(setup); });
    menu.separator();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  }
  // A mill setup's toolpath pattern (PT2): Edit opens Pattern on it;
  // Simulate and Post Process… take its operations (with every copy);
  // Suppress cuts them once, where they are; Rename; Delete takes the
  // pattern away, its operations stay.
  case BrowserNode::Type::CamPattern: {
    const int setup = node.camSetup.toInt();
    const int index = node.uid.section(QLatin1Char(':'), 1).toInt();
    const QJsonObject about = m_snapshot.camSetup(setup).value(QStringLiteral("patterns")).toArray().at(index).toObject();
    const bool suppressed = about.value(QStringLiteral("suppressed")).toBool();
    const QList<int> members = cam::patternOperations(m_snapshot.camSetup(setup), index);
    menu.add(QStringLiteral("edit"), tr("Edit"), [this, setup, index] { m_host.editCamPattern(setup, index); });
    menu.add(QStringLiteral("cnc-simulate"), tr("Simulate"),
             [this, setup, members] { m_host.simulateCamOperations(setup, members, false); });
    menu.add(QStringLiteral("cnc-simulate"), tr("Simulate from Raw Stock"),
             [this, setup, members] { m_host.simulateCamOperations(setup, members, true); });
    menu.add(QStringLiteral("cnc-post"), tr("Post Process…"),
             [this, setup, members] { m_host.postCamOperations(setup, members); });
    menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress") : tr("Suppress"),
             [this, node, setup, index, suppressed] {
               if (canChange() &&
                   m_host.runModelCommand(browserCommand(
                       "cam_setup_edit",
                       {{QStringLiteral("setup"), setup},
                        {QStringLiteral("changes"),
                         QJsonObject{{QStringLiteral("patterns"),
                                      cam::patternsSuppressed(m_snapshot.camSetup(setup), index, !suppressed)}}}}))) {
                 qDebug().noquote() << QStringLiteral("CAM pattern %1 %2").arg(
                     node.name, suppressed ? QStringLiteral("unsuppressed") : QStringLiteral("suppressed"));
               }
             });
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    camCommentEntry();
    break;
  }
  // A lathe setup's points profile (mitcad#2767): Edit opens Points
  // Profile on it (Save as a New Profile there copies it); its eye's Show
  // or Hide; Delete takes it out of the setup with the other selected
  // rows, as the Delete key (mitcad#2817), refused in words while an
  // operation follows it.
  case BrowserNode::Type::CamPointsProfile: {
    const int setup = node.camSetup.toInt();
    const int id = node.uid.section(QLatin1Char(':'), 1).toInt();
    menu.add(QStringLiteral("edit"), tr("Edit"), [this, setup, id] { m_host.editCamPointsProfile(setup, id); });
    menu.separator();
    visibility();
    menu.separator();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    break;
  }
  // A folder of bodies or of components (mitcad#2103), of sketches or of
  // construction geometry (mitcad#7754): its eye's Show or
  // Hide, Rename and Dissolve Folder (everything out of it, nothing
  // deleted; Ungroup is the timeline groups' word, mitcad#6606).
  case BrowserNode::Type::BodyFolder:
  case BrowserNode::Type::ComponentFolder:
  case BrowserNode::Type::SketchFolder:
  case BrowserNode::Type::ConstructionFolder: {
    visibility();
    menu.separator();
    renameEntry();
    const QString tip = tr("Removes the folder only; everything in it stays in the design");
    menu.addWithTip(QStringLiteral("folder"), tr("Dissolve Folder"), [this, node] { dissolveFolder(node); }, tip);
    qDebug().noquote() << QStringLiteral("Dissolve Folder tooltip: %1").arg(tip);
    // Its place among the folders of its list (mitcad#8211), as a
    // component's among those beside it.
    menu.separator();
    const QStringList beside = m_browser->foldersBeside(node);
    const qsizetype at = beside.indexOf(node.uid);
    BrowserNode above = node;
    above.uid = beside.value(at - 1);
    BrowserNode below = node;
    below.uid = beside.value(at + 1);
    Menu::GroupEntry up(QStringLiteral("view-arrow-up"), tr("Move Up"),
                        [this, node, above] { reorderFolders({node}, above, false); });
    if (above.uid.isEmpty()) {
      up.blocked = tr("It is the first folder");
    }
    Menu::GroupEntry down(QStringLiteral("view-arrow-down"), tr("Move Down"),
                          [this, node, below] { reorderFolders({node}, below, true); });
    if (below.uid.isEmpty()) {
      down.blocked = tr("It is the last folder");
    }
    menu.addGroup(tr("Order", "a component's context menu: its place among the components beside it"), {up, down});
    break;
  }
  case BrowserNode::Type::CamOperation: {
    const int id = node.uid.toInt();
    const bool suppressed = node.camState == QStringLiteral("suppressed");
    menu.add(QStringLiteral("edit"), tr("Edit"), [this, id] { m_host.editCamOperation(id); });
    // The operations of its setup selected with it, else it alone.
    const auto chosen = [this, node] { return camChosenOperations(node); };
    // Generate of them only (idea C3), with the earlier operations they may
    // follow; the setup's row generates the whole setup.
    menu.add(QStringLiteral("cnc-generate"), tr("Generate"), [this, node, chosen] {
      m_host.generateCamOperations(node.camSetup.toInt(), chosen());
    });
    // Simulate of them in the player: from the stock the operations left
    // out before them leave (as Post takes it), or from the raw stock.
    menu.add(QStringLiteral("cnc-simulate"), tr("Simulate"), [this, node, chosen] {
      m_host.simulateCamOperations(node.camSetup.toInt(), chosen(), false);
    });
    menu.add(QStringLiteral("cnc-simulate"), tr("Simulate from Raw Stock"), [this, node, chosen] {
      m_host.simulateCamOperations(node.camSetup.toInt(), chosen(), true);
    });
    // A program of its own (mitcad#2806).
    menu.add(QStringLiteral("cnc-post"), tr("Post Process…"),
             [this, node, chosen] { m_host.postCamOperations(node.camSetup.toInt(), chosen()); });
    // Toolpath patterns (PT2): Add to New Pattern on the
    // chosen operations (in the
    // setup's order), a new pattern of them; on one in a pattern, Edit
    // Pattern… and Remove from Pattern (its first or last operation only:
    // one in between would split it).
    {
      const QJsonObject setup = m_snapshot.camSetup(node.camSetup.toInt());
      const int inPattern = cam::patternOfOperation(setup, id);
      if (inPattern >= 0) {
        const int setupId = node.camSetup.toInt();
        menu.add(QStringLiteral("rectangular-pattern"), tr("Edit Pattern…"),
                 [this, setupId, inPattern] { m_host.editCamPattern(setupId, inPattern); });
        const QString stays = cam::canLeavePattern(setup, id)
                                  ? QString()
                                  : cam::patternOperations(setup, inPattern).size() == 1
                                        ? tr("It is the pattern's only operation: Delete the pattern instead")
                                        : tr("Only the pattern's first or last operation can leave it");
        menu.add(QStringLiteral("rectangular-pattern"), tr("Remove from Pattern"),
                 [this, node, id] {
                   const QJsonObject current = m_snapshot.camSetup(node.camSetup.toInt());
                   if (canChange() &&
                       m_host.runModelCommand(browserCommand(
                           "cam_setup_edit",
                           {{QStringLiteral("setup"), node.camSetup.toInt()},
                            {QStringLiteral("changes"),
                             QJsonObject{{QStringLiteral("patterns"), cam::patternsWithoutOperation(current, id)}}}}))) {
                     qDebug().noquote() << QStringLiteral("CAM operation %1 out of its pattern").arg(node.name);
                   }
                 },
                 stays);
      } else {
        const bool turning = setup.value(QStringLiteral("turning")).toBool();
        menu.add(QStringLiteral("rectangular-pattern"), tr("Add to New Pattern"),
                 [this, node, chosen] {
                   // In the setup's order, as the pattern cuts them.
                   const QList<int> picked = chosen();
                   QList<int> ordered;
                   for (const QJsonValue& op :
                        m_snapshot.camSetup(node.camSetup.toInt()).value(QStringLiteral("operations")).toArray()) {
                     const int opId = op.toObject().value(QStringLiteral("id")).toInt();
                     if (picked.contains(opId)) {
                       ordered.append(opId);
                     }
                   }
                   m_host.patternCamOperations(node.camSetup.toInt(), ordered);
                 },
                 turning ? tr("A lathe setup has no patterns") : QString());
      }
    }
    menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress") : tr("Suppress"), [this, node, suppressed] {
      if (canChange() &&
          m_host.runModelCommand(browserCommand("cam_operation_edit",
                                     {{QStringLiteral("operation"), node.uid.toInt()},
                                      {QStringLiteral("changes"), QJsonObject{{QStringLiteral("suppressed"), !suppressed}}}}))) {
        qDebug().noquote() << QStringLiteral("CAM operation %1 %2")
                                  .arg(node.name, suppressed ? QStringLiteral("unsuppressed") : QStringLiteral("suppressed"));
      }
    });
    menu.separator();
    const int index = camIndex(node);
    const int count = static_cast<int>(
        m_snapshot.camSetup(node.camSetup.toInt()).value(QStringLiteral("operations")).toArray().size());
    menu.add(QStringLiteral("view-arrow-up"), tr("Move Up"),
             [this, node, index] { moveCamOperation(node, node.camSetup.toInt(), index - 1); },
             index > 0 ? QString() : tr("It is the setup's first operation"));
    menu.add(QStringLiteral("view-arrow-down"), tr("Move Down"),
             [this, node, index] { moveCamOperation(node, node.camSetup.toInt(), index + 1); },
             index + 1 < count ? QString() : tr("It is the setup's last operation"));
    menu.separator();
    // Its eye's Show or Hide (S4b).
    visibility();
    // A copy right below it, to change and use again (mitcad#3019).
    menu.add(QStringLiteral("copy"), tr("Duplicate"), [this, node] {
      if (canChange() &&
          m_host.runModelCommand(browserCommand("cam_operation_duplicate", {{QStringLiteral("operation"), node.uid.toInt()}}))) {
        qDebug().noquote() << QStringLiteral("CAM operation %1 duplicated").arg(node.name);
      }
    });
    // Copy and Paste (idea C2): the operations chosen (selected with it in
    // its setup, else it alone) kept to paste as copies into any setup of
    // this design; Paste After puts them right after this one.
    menu.add(QStringLiteral("copy"), tr("Copy"), [this, chosen] {
      m_camCopied = chosen();
      m_host.copyCamOperations(m_camCopied);
      qInfo().noquote() << QStringLiteral("CAM operations copied: %1").arg(m_camCopied.size());
    });
    menu.keysOfLast(QKeySequence(QKeySequence::Copy));
    menu.add(QStringLiteral("paste"), tr("Paste After"),
             [this, node, index] { pasteCamOperations(node.camSetup.toInt(), index + 1); },
             m_host.hasCamOperationsCopied() ? QString() : tr("Copy operations first"));
    menu.keysOfLast(QKeySequence(QKeySequence::Paste));
    // Templates (idea C1): the operations chosen saved in the user's
    // library; a template's operations put right after this one.
    {
      const bool lathe = m_snapshot.camSetup(node.camSetup.toInt()).value(QStringLiteral("turning")).toBool();
      menu.add(QStringLiteral("export"), tr("Save as Template…"),
               [this, node, chosen] { m_host.saveCamTemplate(node.camSetup.toInt(), chosen()); },
               lathe ? tr("Templates are for mill setups") : QString());
      menu.add(QStringLiteral("paste"), tr("Insert Template After…"),
               [this, node, index] {
                 if (canChange()) {
                   m_host.insertCamTemplate(node.camSetup.toInt(), index + 1);
                 }
               },
               lathe ? tr("Templates are for mill setups") : QString());
    }
    // New Operation After (idea C9): a kind's panel with this one's setup,
    // tool and picks, the new one right after it. A milling setup's.
    {
      const QString kind =
          m_snapshot.camOperation(id).value(QStringLiteral("kind")).toObject().value(QStringLiteral("type")).toString();
      if (!kind.startsWith(QStringLiteral("turn"))) {
        auto* submenu = new QMenu(tr("New Operation After"), menu.widget());
        // The ribbon's milling operations (HR0), but Router Edge: its own
        // panel takes no place in the order.
        for (const DocumentHost::CamCommandEntry& entry : m_host.camNewOperationCommands(false)) {
          const QString t = entry.id.mid(QStringLiteral("make.cam_").size());
          if (t == QStringLiteral("router_edge")) {
            continue;
          }
          QObject::connect(submenu->addAction(themeIcon(entry.icon), entry.name), &QAction::triggered, submenu,
                           [this, id, t] {
                             if (canChange()) {
                               m_host.newCamOperationAfter(id, t);
                             }
                           });
        }
        menu.addSubmenu(submenu, tr("New Operation After"));
      }
    }
    menu.separator();
    renameEntry();
    menu.add(QStringLiteral("delete"), tr("Delete"), [this, node] { deleteNode(node); });
    camCommentEntry();
    break;
  }
  // Selection sets (mitcad#2192): the root's folder; a set's row selects
  // its members, adds the selection to them or puts it in their place, and
  // is renamed and deleted (the set alone, never its items).
  case BrowserNode::Type::SelectionSets:
    break;
  case BrowserNode::Type::SelectionSet: {
    const QString name = node.uid;
    // mitcad#3102: Select picks the members without opening folded rows;
    // Find All in Browser opens to their own rows and selects them, as a
    // member's Find in Browser does for one. Clear Selection Set empties
    // the set and keeps it; the set's own entries name the set (Rename
    // Selection Set, Remove Set), not a member.
    // The tooltips and the reason are logged as the folders' Hide All
    // ("Add Selection tooltip: …", "Clear Selection Set disabled: …").
    const QString empty = setMemberCount(name) == 0 ? tr("The set is empty") : QString();
    const QString addTip = tr("Adds the rows selected in the Browser to the set");
    const QString replaceTip = tr("Puts the rows selected in the Browser in place of the set's items");
    const QString find = tr("Find All in Browser");
    const QString clear = tr("Clear Selection Set");
    menu.add(QStringLiteral("select"), tr("Select"), [this, name] { selectSet(name); });
    // Isolate (mitcad#4572, cloud report #1722): the set's bodies and
    // placed components, as the rows' Isolate, one undo step; the selection
    // stays. Disabled with the reason when the set has none of them.
    // Unisolate while anything is isolated, as on the other rows.
    const Selection setItems = setMemberItems(m_browser->setMemberNodes(name));
    const QString isolateText = tr("Isolate");
    QString noIsolate = empty;
    if (noIsolate.isEmpty() && isolationTargets(setItems).isEmpty()) {
      noIsolate = tr("The set has no bodies or components");
    }
    menu.add(QStringLiteral("isolate"), isolateText, [this, setItems] { isolateItems(setItems); }, noIsolate);
    if (isolated) {
      menu.add(QString(), tr("Unisolate"), [this] { unisolate(); });
    }
    menu.add(QStringLiteral("browser"), find, [this, name] { findSetInBrowser(name); }, empty);
    menu.addWithTip(QStringLiteral("add"), tr("Add Selection"), [this, name] { changeSetMembers(name, false); },
                    addTip);
    menu.addWithTip(QStringLiteral("selection-set"), tr("Replace with Selection"),
                    [this, name] { changeSetMembers(name, true); }, replaceTip);
    menu.add(QStringLiteral("cancel"), clear, [this, name] { clearSet(name); }, empty);
    qDebug().noquote() << QStringLiteral("Add Selection tooltip: %1").arg(addTip);
    qDebug().noquote() << QStringLiteral("Replace with Selection tooltip: %1").arg(replaceTip);
    if (!noIsolate.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 disabled: %2").arg(isolateText, noIsolate);
    }
    if (!empty.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 disabled: %2").arg(find, empty);
      qDebug().noquote() << QStringLiteral("%1 disabled: %2").arg(clear, empty);
    }
    menu.separator();
    menu.add(QStringLiteral("edit"), tr("Rename Selection Set"), [this, node] {
      if (canChange()) {
        m_browser->startRename(node);
      }
    });
    // Remove Set (mitcad#3268): this set alone, by its name (mitcad#3030),
    // also when its row is selected: a click on the row selected its
    // members' own rows, which stay. A set with items asks first.
    menu.add(QStringLiteral("delete"), tr("Remove Set"), [this, node] { removeSet(node); });
    break;
  }
  // A construction set (mitcad#2514): Activate or Deactivate, Rename and
  // Dissolve Construction Set (the set alone: its items go back to their
  // usual folders; mitcad#6606).
  case BrowserNode::Type::ConstructionSet: {
    const QString name = node.uid;
    if (node.active) {
      menu.add(QStringLiteral("radio-off"), tr("Deactivate"), [this] { deactivateConstructionSet(); });
    } else {
      menu.add(QStringLiteral("radio-on"), tr("Activate"), [this, name] { activateConstructionSet(name); });
    }
    menu.separator();
    renameEntry();
    const QString tip = tr("Removes the set only; everything in it stays in the design");
    const auto dissolve = [this, name] {
      if (canChange() && m_host.runModelCommand(browserCommand("delete_construction_set", {{QStringLiteral("name"), name}}))) {
        qDebug().noquote() << QStringLiteral("Dissolved construction set %1").arg(name);
      }
    };
    menu.addWithTip(QStringLiteral("folder"), tr("Dissolve Construction Set"), dissolve, tip);
    qDebug().noquote() << QStringLiteral("Dissolve Construction Set tooltip: %1").arg(tip);
    break;
  }
  default:
    break;
  }
  // Rows without Save as Mesh… (mitcad#5752): Dependencies… after their own entries.
  dependenciesEntry();
  setEntries();
  // Every row's menu ends with this presentation action (mitcad#312).
  if (!menu.isEmpty()) {
    menu.separator();
  }
  // The row's own branch before it (mitcad#3257): Expand while it is
  // folded, Collapse while it is open, for this row alone (not the rows
  // selected with it); a row without children has neither.
  if (const BrowserPanel::Branch branch = m_browser->branchOf(node); branch != BrowserPanel::Branch::None) {
    const bool open = branch == BrowserPanel::Branch::Open;
    menu.add(QStringLiteral("folder"), open ? tr("Collapse") : tr("Expand"),
             [this, node, open] { m_browser->setBranchOpen(node, !open); });
  }
  menu.add(QStringLiteral("folder"), tr("Collapse All"), [this] { m_browser->collapseAll(); });
  addWarningHistory(menu, m_host, at, m_browser, tr("Show Warning History")); // mitcad#4510
  // The row the menu is for highlighted while it is open (mitcad#3262): a
  // selection set's row, which a right click does not select (its entries
  // take the selection as it is), shows as a selected row does; dismissed
  // or with an entry chosen, the highlight goes before the entry runs.
  m_browser->setMenuRow(node);
  menu.onHide([this] { m_browser->setMenuRow(BrowserNode()); });
  reads.reset();
  if (menu.exec(at)) {
    m_browser->setMenuRow(BrowserNode());
  }
}

// ---------------------------------------------------------------------------
// The timeline

void BrowserController::featuresClicked(const QStringList& uids) {
  // The entry of a made or copied component (mitcad#6671): the occurrence
  // it placed, as its Browser row picks it.
  if (const DocumentSnapshot::TimelineEntry* entry = uids.size() == 1 ? m_snapshot.timelineEntry(uids.first()) : nullptr) {
    const QString path = m_snapshot.occurrencePath(entry->occurrence);
    if (!path.isEmpty()) {
      pick({SelectionItem{SelectKind::Component, entry->component, QString(), QString(), path}}, QStringList());
    }
    return;
  }
  // The browser shows the features' rows under their sketches too
  // (mitcad#177); a command that takes features takes them instead.
  pick(featureItems(uids), notTakenAsFeatures(uids));
}

SelectionItem BrowserController::featureItem(const QString& uid) const {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature != nullptr && feature->makesCurve()) {
    // Where its component's first occurrence shows it, as its sketches are
    // (a projection of another component's curve goes through that link).
    return featureCurveItem(uid, m_snapshot.firstOccurrence(feature->component));
  }
  return {SelectKind::Feature, uid, QString(), QString()};
}

SelectionItem BrowserController::mountCellComponent(const QString& joint) const {
  for (const QJsonValue& value : m_snapshot.buildMounts) {
    const QJsonObject mount = value.toObject();
    if (mount.value(QStringLiteral("joint")).toString() != joint) {
      continue;
    }
    const bool piping = isPipingCell(mount);
    const QString component = mount.value(piping ? QStringLiteral("placed") : QStringLiteral("component")).toString();
    const QString occurrence = piping ? pipingCellPath(mount) : m_snapshot.firstOccurrence(component);
    if (component.isEmpty() || occurrence.isEmpty()) {
      return SelectionItem();
    }
    SelectionItem item;
    item.kind = SelectKind::Component;
    item.owner = component;
    item.occurrence = occurrence;
    return item;
  }
  return SelectionItem();
}

bool BrowserController::takenAsFeature(const QString& uid) const {
  return m_host.takesFeatures() && m_host.takesFeature(featureItem(uid));
}

QStringList BrowserController::notTakenAsFeatures(const QStringList& uids) const {
  QStringList shown;
  for (const QString& uid : uids) {
    if (!takenAsFeature(uid)) {
      shown << uid;
    }
  }
  return shown;
}

Selection BrowserController::featureItems(const QStringList& uids) const {
  Selection items;
  const auto add = [&items](const SelectionItem& item) {
    if (item.isValid() && !items.contains(item)) {
      items.append(item);
    }
  };
  // Each feature's sketch, datum or bodies are selected, or the feature
  // itself where the running command's input takes it (only Intersection
  // Curves for the sketch's Project and Intersect, mitcad#1417: a sketch
  // clicked on the timeline goes in whole, as before they took any). A
  // feature that made no body of its own (a fillet, a chamfer, a hole, a
  // join) is selected as the faces it made on the bodies at the marker
  // (mitcad#28), placed by its component's first occurrence as its
  // sketches are; the main window keeps it only where it finds such faces.
  for (const QString& uid : uids) {
    // A Build mount's cell (mitcad#4606) where the running command's input
    // takes components (a pattern or a mirror of components): the mounted
    // component, which the pattern then mounts where each copy lands.
    if (m_timeline->isMountCell(uid)) {
      // Build's Delete takes the mount, not its component (mitcad#7845): the
      // one the cell stands for alone, or its whole operation.
      const SelectionItem mounted = mountCellComponent(uid);
      if (mounted.isValid() && takenAsFeature(uid) && m_host.takesFeature(mounted)) {
        SelectionItem mount = featureItem(uid);
        mount.geometry = m_timeline->isOneMountCell(uid) ? QStringLiteral("mount") : QStringLiteral("mounts");
        add(mount);
        continue;
      }
      if (mounted.isValid() && m_host.takesFeature(mounted)) {
        qDebug().noquote() << QStringLiteral("Timeline mount cell picked as its component %1").arg(mounted.occurrence);
        add(mounted);
        continue;
      }
    }
    if (takenAsFeature(uid)) {
      add(featureItem(uid));
      continue;
    }
    bool body = false;
    for (const BrowserNode& node : m_browser->nodesOfFeature(uid)) {
      body = body || node.type == BrowserNode::Type::Body;
      add(node.item());
    }
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (!body && feature != nullptr) {
      add({SelectKind::Feature, uid, QString(), QString(), m_snapshot.firstOccurrence(feature->component)});
    }
  }
  return items;
}

void BrowserController::pick(const Selection& items, const QStringList& features) {
  // The main window shows the selection here at once (showSelection).
  m_picking = true;
  m_pickedFeatures = features;
  m_host.pickItems(items);
  m_picking = false;
  m_pickedFeatures.clear();
}

void BrowserController::deleteFeature(const QString& uid) {
  deleteFeatures({uid});
}

void BrowserController::deleteSelection(const Selection& items) {
  if (!keyDeletesModel()) return;
  QStringList features = m_shownFeatures;
  QStringList skipped;
  // A modifier feature may be represented by an earlier feature's body.
  // Keep that explicit context, while including independently picked rows.
  const Selection represented = featureItems(features);
  for (const SelectionItem& item : items) {
    if (represented.contains(item)) continue;
    const QString uid = item.kind == SelectKind::Feature ? item.owner : item.creatingFeature();
    if (m_snapshot.feature(uid)) features.append(uid);
    else skipped.append(item.logDescription());
  }
  deleteTargets(features, {}, {}, skipped);
}

void BrowserController::deleteFeatures(const QStringList& uids, bool cells) {
  // A Build mount's timeline cell (mitcad#4578) stands for the whole mount:
  // Delete removes the mount (build_mount_remove: its joint, points, holes
  // and hardware), never its joint alone; the component stays, unmounted.
  // Of an operation's mounts (mitcad#7328) that one alone, or all of them:
  // with `cells` (asked for in the timeline) when its folded cell is among
  // them, and when each of its mounts is.
  QStringList rest;
  QStringList mounts; // the mounted components
  QStringList wholes; // operations, by their first mounts' components
  // What the removed mounts' cells hold besides the mounts' own features:
  // the components' setup frames and a copy's features, which stay
  // (loose in the timeline again), also when a run selected them.
  QSet<QString> held;
  // Piping cells (build_piping_remove): the placed component goes with all
  // its cell holds.
  QStringList piping;
  for (const QString& uid : uids) {
    const QJsonObject mount = mountOfJoint(m_snapshot, uid);
    if (mount.isEmpty()) {
      rest << uid;
      continue;
    }
    if (isPipingCell(mount)) {
      // The joint's own row in the browser is that joint alone.
      if (!cells) {
        rest << uid;
        continue;
      }
      const QString occurrence = mount.value(QStringLiteral("component")).toString();
      if (!piping.contains(occurrence)) {
        piping << occurrence;
        const QStringList members = mountFeatures(mount);
        held.unite(QSet<QString>(members.begin(), members.end()));
      }
      continue;
    }
    const QString component = mount.value(QStringLiteral("component")).toString();
    if (cells && m_timeline->mountCellMounts(uid).size() > 1) {
      const MountOperation operation = mountOperation(m_snapshot, component);
      for (const QString& member : operation.mounts) {
        if (!mounts.contains(member)) {
          mounts << member;
        }
      }
    } else if (!mounts.contains(component)) {
      mounts << component;
    }
  }
  for (const QString& component : std::as_const(mounts)) {
    const QJsonObject entry = mountOfComponent(m_snapshot, component);
    for (const char* key : {"setup", "component_features"}) {
      for (const QJsonValue& feature : entry.value(QLatin1String(key)).toArray()) {
        held.insert(feature.toString());
      }
    }
    const MountOperation operation = mountOperation(m_snapshot, component);
    if (operation.isValid() && !wholes.contains(operation.key) &&
        std::all_of(operation.mounts.begin(), operation.mounts.end(),
                    [&mounts](const QString& member) { return mounts.contains(member); })) {
      wholes << operation.key;
    }
  }
  rest.removeIf([&held](const QString& uid) { return held.contains(uid); });
  if (mounts.isEmpty() && piping.isEmpty()) {
    deleteTargets(uids, {}, {}, {});
    return;
  }
  if (!canChange()) {
    return;
  }
  m_host.beforeCountedSteps();
  const int depth = undoDepth();
  // Told apart before the first is removed: the snapshot changes with it.
  QStringList single;
  for (const QString& component : std::as_const(mounts)) {
    if (!wholes.contains(mountOperation(m_snapshot, component).key)) {
      single << component;
    }
  }
  for (const QString& key : std::as_const(wholes)) {
    removeMounts(key, true);
  }
  for (const QString& component : std::as_const(single)) {
    removeMounts(component, false);
  }
  for (const QString& occurrence : std::as_const(piping)) {
    if (m_host.runModelCommand(
            browserCommand("build_piping_remove", {{QStringLiteral("occurrence"), occurrence}}))) {
      qDebug().noquote() << QStringLiteral("Removed the piping component %1").arg(occurrence);
    }
  }
  // The other features selected with it, those still there (one may have
  // gone with a mount), in the same undo step.
  QStringList left;
  for (const QString& uid : std::as_const(rest)) {
    try {
      m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
      left << uid;
    } catch (const std::exception&) {
      continue; // gone with the mount
    }
  }
  if (!left.isEmpty()) {
    deleteTargets(left, {}, {}, {}, {}, undoDepth() > depth);
  }
  if (undoDepth() > depth + 1) {
    m_host.runModelCommand(
        browserCommand("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), QStringLiteral("Delete")}}));
  }
}

namespace {

// Names in one line of a message, after the first few how many more.
QString namesInLine(const QStringList& names) {
  constexpr int kMost = 6;
  if (names.size() <= kMost) {
    return names.join(QStringLiteral(", "));
  }
  return BrowserController::tr("%1 and %2 more")
      .arg(names.mid(0, kMost).join(QStringLiteral(", ")), QString::number(names.size() - kMost));
}

} // namespace

QStringList BrowserController::keptReasons(const QJsonArray& kept, const ShownFeatureName& shown) {
  // `delete_set_plan` names a feature that stays by `feature`, and has
  // components and bodies too (mitcad#7845).
  const auto uidOf = [](const QJsonObject& thing) {
    return thing.value(thing.contains(QStringLiteral("feature")) ? QStringLiteral("feature") : QStringLiteral("uid"))
        .toString();
  };
  const auto shownName = [&](const QJsonObject& feature) {
    return shown(uidOf(feature), feature.value(QStringLiteral("name")).toString());
  };
  // One in a protected component stays for that component, another for the
  // feature that uses it.
  struct Cause {
    QString key;
    QJsonObject kept;
    bool own = false;
    QStringList names;
  };
  QVector<Cause> causes;
  QStringList reasons;
  for (const QJsonValue& value : kept) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("reason")) == QStringLiteral("pattern")) {
      reasons.append(BrowserController::tr("%1 is a copy that %2 makes: edit or delete the pattern")
                         .arg(shownName(entry), shownName(entry.value(QStringLiteral("blocked_by")).toObject())));
      continue;
    }
    const QString blocker =
        entry.value(QStringLiteral("blocked_by")).toObject().value(QStringLiteral("uid")).toString();
    const bool own = blocker == uidOf(entry);
    const QString key = own ? entry.value(QStringLiteral("component")).toString() : blocker;
    auto cause = std::find_if(causes.begin(), causes.end(), [&key](const Cause& c) { return c.key == key; });
    if (cause == causes.end()) {
      causes.append(Cause{key, entry, own, {}});
      cause = causes.end() - 1;
    }
    cause->names.append(shownName(entry));
  }
  for (const Cause& cause : std::as_const(causes)) {
    const QString reason = cause.kept.value(QStringLiteral("reason")).toString();
    const QString component = cause.kept.value(QStringLiteral("component_name")).toString();
    const QString owner = cause.kept.value(QStringLiteral("owner_name")).toString();
    const QString file = QFileInfo(cause.kept.value(QStringLiteral("link")).toString()).fileName();
    const auto belongs = [&](const QStringList& names) {
      const QString who = namesInLine(names);
      const bool one = names.size() == 1;
      if (reason == QStringLiteral("in_place")) {
        return (one ? BrowserController::tr("%1 belongs to %2, the assembly around the design edited in place")
                    : BrowserController::tr("%1 belong to %2, the assembly around the design edited in place"))
            .arg(who, component);
      }
      if (reason == QStringLiteral("part_of_linked")) {
        return (one ? BrowserController::tr("%1 belongs to %2 in %3, which is linked from %4")
                    : BrowserController::tr("%1 belong to %2 in %3, which is linked from %4"))
            .arg(who, component, owner, file);
      }
      return (one ? BrowserController::tr("%1 belongs to %2, which is linked from %3")
                  : BrowserController::tr("%1 belong to %2, which is linked from %3"))
          .arg(who, component, file);
    };
    if (cause.own) {
      reasons.append(belongs(cause.names));
      continue;
    }
    const QString user = shownName(cause.kept.value(QStringLiteral("blocked_by")).toObject());
    reasons.append((cause.names.size() == 1 ? BrowserController::tr("%1 is used by %2. %3")
                                            : BrowserController::tr("%1 are used by %2. %3"))
                       .arg(namesInLine(cause.names), user, belongs(QStringList{user})));
  }
  return reasons;
}

namespace {

// A feature's name as the Browser shows it, else as the model has it.
BrowserController::ShownFeatureName shownIn(const DocumentSnapshot& snapshot) {
  return [&snapshot](const QString& uid, const QString& name) {
    const DocumentSnapshot::Feature* known = snapshot.feature(uid);
    return known != nullptr ? known->shownName() : name;
  };
}

// The names of `kept` as they are stored, for the log.
QString keptNames(const QJsonArray& kept) {
  QStringList names;
  for (const QJsonValue& value : kept) {
    names.append(value.toObject().value(QStringLiteral("name")).toString());
  }
  return names.join(QStringLiteral(", "));
}

// The `delete_set` command or its plan's query of these.
QJsonObject deleteSet(const char* key, const char* name, const QStringList& features, const QStringList& components,
                      const QStringList& bodies) {
  return QJsonObject{{QLatin1String(key), QLatin1String(name)},
                     {QStringLiteral("features"), QJsonArray::fromStringList(features)},
                     {QStringLiteral("components"), QJsonArray::fromStringList(components)},
                     {QStringLiteral("bodies"), QJsonArray::fromStringList(bodies)}};
}

// Which of a plan's things go as Build members and as whole frames, for the
// log.
void logDeletedMembers(const QJsonObject& plan) {
  int members = 0;
  for (const QJsonValue& value : plan.value(QStringLiteral("delete")).toArray()) {
    const QJsonObject item = value.toObject();
    if (item.contains(QStringLiteral("with"))) {
      continue;
    }
    if (item.contains(QStringLiteral("profiles"))) {
      qDebug().noquote() << QStringLiteral("Delete frame %1 whole: %2 profile(s)")
                                .arg(item.value(QStringLiteral("name")).toString())
                                .arg(item.value(QStringLiteral("profiles")).toInt());
    }
    members += item.value(QStringLiteral("kind")) == QStringLiteral("member") ? 1 : 0;
  }
  if (members > 0) {
    qDebug().noquote() << QStringLiteral("Delete as members: %1").arg(members);
  }
}

} // namespace

void BrowserController::showNothingDeleted(const QJsonArray& kept, bool othersGone) {
  qDebug().noquote() << QStringLiteral("Delete refused, all stay: %1").arg(keptNames(kept));
  QStringList reasons = keptReasons(kept, shownIn(m_snapshot));
  constexpr int kMost = 3; // the message band's room
  if (reasons.size() > kMost) {
    reasons = reasons.mid(0, kMost);
    reasons.append(tr("Others stay too"));
  }
  const QString message = (othersGone ? tr("The other items were not deleted.") : tr("Nothing was deleted.")) +
                          QLatin1Char(' ') + reasons.join(QStringLiteral(". "));
  // The linked design they all belong to, and the component in it when it is
  // the same one: what its actions open.
  QSet<QString> designs;
  QSet<QString> components;
  for (const QJsonValue& value : kept) {
    const QJsonObject entry = value.toObject();
    const QString component = entry.value(QStringLiteral("component")).toString();
    const QString owner = entry.value(QStringLiteral("owner")).toString();
    components.insert(component);
    designs.insert(entry.value(QStringLiteral("reason")).toString() == QStringLiteral("in_place")
                       ? QString()
                       : (owner.isEmpty() ? component : owner));
  }
  if (designs.size() != 1 || designs.contains(QString())) {
    m_host.showStatus(message, NoticeLevel::Warning);
    return;
  }
  m_host.showLinkedStatus(message, components.size() == 1 ? *components.cbegin() : *designs.cbegin());
}

void BrowserController::deleteTargets(const QStringList& features, const QJsonArray& otherCommands,
                                      const QStringList& otherNames, const QStringList& skipped,
                                      const QStringList& bodies, bool othersGone) {
  const bool markerOnly = features.isEmpty() && otherCommands.size() == 1 &&
      otherCommands.first().toObject().value(QStringLiteral("cmd")) == QStringLiteral("delete_center_of_mass");
  if (!canChange(markerOnly)) return;
  QSet<QString> requested;
  QStringList omitted = skipped;
  for (const QString& uid : features) {
    if (m_snapshot.feature(uid)) requested.insert(uid);
    else if (!uid.isEmpty()) omitted.append(uid);
  }
  omitted.removeDuplicates();
  if (!omitted.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Delete skipped: %1").arg(omitted.join(QStringLiteral(", ")));
    m_host.showStatus(tr("Cannot delete: %1").arg(omitted.join(QStringLiteral(", "))), NoticeLevel::Warning);
  }
  // The things of the design in one delete_set (mitcad#7845), in which the
  // model decides what goes with what: a Build part as a member
  // (mitcad#1811), a frame along sketch lines whole (mitcad#5893), a feature
  // with those that use it. The special objects (a named view, a drawing, a
  // CAM operation) by their own commands.
  QStringList ordered; // in the timeline's order
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (requested.contains(feature.uid)) {
      ordered.append(feature.uid);
    }
  }
  QJsonArray others;
  QStringList components;
  for (const QJsonValue& value : otherCommands) {
    const QJsonObject command = value.toObject();
    if (command.value(QStringLiteral("cmd")) == QStringLiteral("delete_occurrence")) {
      components.append(command.value(QStringLiteral("occurrence")).toString());
    } else {
      others.append(command);
    }
  }
  QStringList bodiesLeft = bodies;
  QStringList othersLeft = otherNames;
  // What goes and what stays, asked before anything changes: what this
  // design cannot change stays (mitcad#7409).
  QJsonObject plan;
  QJsonArray kept;
  if (!ordered.isEmpty() || !components.isEmpty() || !bodies.isEmpty()) {
    try {
      plan = m_host.model().queryObject(deleteSet("query", "delete_set_plan", ordered, components, bodies));
    } catch (const std::exception& e) {
      m_host.showStatus(mitcad::modelMessage(e.what()), NoticeLevel::Error);
      return;
    }
    kept = plan.value(QStringLiteral("keep")).toArray();
  }
  const auto last = [](const QString& path) { return path.section(QLatin1Char('/'), -1); };
  for (const QJsonValue& value : std::as_const(kept)) {
    const QJsonObject entry = value.toObject();
    ordered.removeAll(entry.value(QStringLiteral("feature")).toString());
    bodiesLeft.removeAll(entry.value(QStringLiteral("body")).toString());
    const QString occurrence = last(entry.value(QStringLiteral("occurrence")).toString());
    if (!occurrence.isEmpty()) {
      othersLeft.removeOne(entry.value(QStringLiteral("name")).toString());
      components.removeIf([&](const QString& path) { return last(path) == occurrence; });
    }
  }
  const bool set = !ordered.isEmpty() || !components.isEmpty() || !bodiesLeft.isEmpty();
  if (!set && others.isEmpty()) {
    if (!kept.isEmpty()) {
      showNothingDeleted(kept, othersGone);
    }
    return;
  }
  logDeletedMembers(plan);
  // What the question and the undo step name: the features as they are
  // stored in the logs and the undo step, as they are shown in the question
  // (mitcad#7050), then the members and the frames.
  const QJsonArray going = plan.value(QStringLiteral("delete")).toArray();
  QSet<QString> picked;  // the features that go as features
  QSet<QString> with;    // those that go because they use one of them
  QStringList memberNames, bodyNames;
  for (const QJsonValue& value : going) {
    const QJsonObject item = value.toObject();
    const QString kind = item.value(QStringLiteral("kind")).toString();
    if (kind == QStringLiteral("feature")) {
      picked.insert(item.value(QStringLiteral("feature")).toString());
    } else if (kind == QStringLiteral("member") && item.contains(QStringLiteral("feature"))) {
      memberNames.append(item.value(QStringLiteral("name")).toString()); // an occurrence is in othersLeft
    } else if (kind == QStringLiteral("body") && !item.contains(QStringLiteral("with"))) {
      bodyNames.append(m_host.model().bodyName(item.value(QStringLiteral("body")).toString()));
    }
  }
  for (const QJsonValue& value : plan.value(QStringLiteral("along")).toArray()) {
    const QJsonObject item = value.toObject();
    const QJsonObject by = going.at(item.value(QStringLiteral("with")).toInt()).toObject();
    if (item.contains(QStringLiteral("feature")) && by.value(QStringLiteral("kind")) == QStringLiteral("feature")) {
      with.insert(item.value(QStringLiteral("feature")).toString());
    }
  }
  QStringList names, dependents, allNames;
  QStringList shownNames, shownDependents;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (picked.contains(feature.uid)) {
      names.append(feature.name);
      shownNames.append(feature.shownName());
      allNames.append(feature.name);
    } else if (with.contains(feature.uid)) {
      dependents.append(feature.name);
      shownDependents.append(feature.shownName());
      allNames.append(feature.name);
    }
  }
  for (const QStringList& more : {memberNames, othersLeft, bodyNames}) {
    names.append(more);
    shownNames.append(more);
    allNames.append(more);
  }
  const QString name = names.join(QStringLiteral(", "));
  // The setups and operations that stay, without what they picked
  // (mitcad#7223).
  const QStringList camNames =
      picked.isEmpty() ? QStringList() : camUserNames(plan.value(QStringLiteral("cam")).toArray(), others);
  if (!dependents.isEmpty() || !camNames.isEmpty() || !kept.isEmpty()) {
    // One union of dependents, never a second question for another root.
    if (!kept.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Delete %1: %2 stay?").arg(name, keptNames(kept));
    }
    if (!dependents.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Delete %1: also %2?").arg(name, dependents.join(QStringLiteral(", ")));
    }
    if (!camNames.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Delete %1: used by %2?").arg(name, camNames.join(QStringLiteral(", ")));
    }
    QMessageBox box(QMessageBox::Warning, tr("Delete"),
                    names.size() == 1 ? tr("Delete %1?").arg(shownNames.first())
                                      : tr("Delete %1 features?").arg(names.size()),
                    QMessageBox::Cancel, m_window);
    QStringList told;
    if (!kept.isEmpty()) {
      told << tr("These will be deleted:\n%1").arg(shownNames.join(QLatin1Char('\n')));
    }
    if (!shownDependents.isEmpty()) {
      told << (names.size() == 1 ? tr("These features use it and will be deleted too:\n%1")
                                 : tr("These features use them and will be deleted too:\n%1"))
                  .arg(shownDependents.join(QLatin1Char('\n')));
    }
    if (!camNames.isEmpty()) {
      told << (names.size() == 1 ? tr("These use it in CAM and stay, without what they picked:\n%1")
                                 : tr("These use them in CAM and stay, without what they picked:\n%1"))
                  .arg(camNames.join(QLatin1Char('\n')));
    }
    if (!kept.isEmpty()) {
      told << tr("These will stay:\n%1").arg(keptReasons(kept, shownIn(m_snapshot)).join(QLatin1Char('\n')));
    }
    box.setInformativeText(told.join(QStringLiteral("\n\n")));
    QPushButton* all = box.addButton(dependents.isEmpty() || !kept.isEmpty() ? tr("&Delete") : tr("Delete &All"),
                                     QMessageBox::AcceptRole);
    // Less than was selected goes: only when the user says so (mitcad#7409).
    if (kept.isEmpty()) {
      box.setDefaultButton(all);
    } else {
      box.setDefaultButton(QMessageBox::Cancel);
    }
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() != all) {
      qDebug().noquote() << QStringLiteral("Delete %1 cancelled").arg(name);
      return;
    }
  }
  // The special objects first: a selected flat pattern or drawing may refer
  // to a feature or a body that the set removes. The host rolls the entire
  // array back on any failure.
  QJsonArray commands = others;
  if (set) {
    commands.append(deleteSet("cmd", "delete_set", ordered, components, bodiesLeft));
  }
  // An open drawing's title block being edited goes into the drawing first,
  // a step of its own (mitcad#6420), also when its component goes.
  QJsonArray gone = others;
  if (!plan.value(QStringLiteral("components")).toArray().isEmpty()) {
    gone.append(browserCommand("delete_occurrence"));
  }
  if (!m_host.keepBeforeDelete(gone)) {
    qDebug().noquote() << QStringLiteral("Delete %1 stopped: the title block is not kept").arg(name);
    return;
  }
  const QString label = tr("Delete %1").arg(allNames.join(QStringLiteral(", ")));
  // Refused all the same: the whole batch is taken back, and the message
  // says so first (mitcad#7409).
  const auto lead = [othersGone](int) -> QString {
    return othersGone ? tr("The other items were not deleted.") : tr("Nothing was deleted.");
  };
  // One step by this name, also when it is the set alone.
  if (m_host.runModelCommandsTelling(commands, label, set, lead)) {
    qDebug().noquote() << QStringLiteral("Deleted %1").arg(allNames.join(QStringLiteral(", ")));
  }
}

void BrowserController::reorder(const QString& uid, int index) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr || m_snapshot.timelineIndex(uid) == index || !canChange()) {
    return;
  }
  const QString name = feature->name;
  // Among the entries of made and copied components (mitcad#6671) it goes
  // where it was dropped.
  const DocumentSnapshot::TimelinePlace place = m_snapshot.reorderPlace(uid, index);
  QJsonObject command = browserCommand("reorder_feature", {{QStringLiteral("uid"), uid}, {QStringLiteral("index"), place.position}});
  if (place.there > 0) {
    command.insert(QStringLiteral("entries"), place.entries);
  }
  if (m_host.runModelCommand(command)) {
    qDebug().noquote() << QStringLiteral("Moved %1 to %2 in the timeline").arg(name).arg(place.position);
  } else {
    qDebug().noquote() << QStringLiteral("Move of %1 refused: %2").arg(name, logname::text(m_host.lastError()));
  }
}

void BrowserController::pickItems(const Selection& items) { pickRows(items, QStringList()); }

void BrowserController::pickRows(const Selection& items, const QStringList& features) {
  // Picked in the tree itself: showSelection does not scroll it (mitcad#318).
  const bool fromTree = m_fromTree;
  m_fromTree = true;
  pickRowsOfTree(items, features);
  m_fromTree = fromTree;
}

void BrowserController::pickRowsOfTree(const Selection& items, const QStringList& features) {
  // The features of the rows are selected in the timeline (mitcad#177),
  // without its signal: sketches, datums, joints, the features under
  // sketches, and each body's creating feature (mitcad#1139).
  QStringList uids = features;
  QSet<QString> listed(features.cbegin(), features.cend()); // by a set (mitcad#1631)
  for (const SelectionItem& item : items) {
    const QString uid = item.kind == SelectKind::Body ? item.creatingFeature() : item.owner;
    if (item.kind != SelectKind::Component && !listed.contains(uid) && m_snapshot.feature(uid) != nullptr) {
      listed.insert(uid);
      uids.append(uid);
    }
  }
  std::sort(uids.begin(), uids.end(), [this](const QString& a, const QString& b) {
    const DocumentSnapshot::Feature* first = m_snapshot.feature(a);
    const DocumentSnapshot::Feature* second = m_snapshot.feature(b);
    return (first != nullptr ? first->index : -1) < (second != nullptr ? second->index : -1);
  });
  m_timeline->setSelectedFeatures(uids);
  // An occurrence's row alone: the entry of when it was made or copied
  // (mitcad#6671), also of an empty component, which the view cannot pick.
  if (uids.isEmpty() && items.size() == 1 && items.first().kind == SelectKind::Component) {
    m_timeline->selectEntry(QStringLiteral("entry:") + items.first().occurrence.section(QLatin1Char('/'), -1));
  }
  if (features.isEmpty()) {
    pick(items, QStringList());
    return;
  }
  // A feature row selects what the feature's cell in the timeline does.
  Selection all = items;
  QSet<SelectionItem> taken(items.cbegin(), items.cend());
  for (const SelectionItem& item : featureItems(features)) {
    if (!taken.contains(item)) {
      taken.insert(item);
      all.append(item);
    }
  }
  pick(all, features);
}

void BrowserController::renameClicked(const BrowserNode& node) {
  if (m_host.canChangeModel(false)) {
    m_browser->startRename(node);
    return;
  }
  // While the model cannot change (a command, a sketch, a design open
  // read-only, Create Sketch's plane pick) the refusal the menu's Rename
  // shows, by the same path (mitcad#5426, GitHub mitcad/Mitcad#1741), when
  // the click is still a rename attempt: a click that changed a command's
  // input selection stays silent.
  const QString logged = node.path.isEmpty() ? node.name : node.path;
  if (!m_browser->isSlowRenameTarget(node)) {
    qDebug().noquote() << QStringLiteral("Browser slow click rename of %1 not started").arg(logged);
    return;
  }
  qDebug().noquote() << QStringLiteral("Browser slow click rename of %1 refused: %2")
                            .arg(logged, logname::text(changeRefusal()));
  canChange();
}

void BrowserController::timelineRenameClicked(const QString& uid) {
  // Nothing for a feature the timeline no longer has selected alone; while
  // the model cannot change, the refusal the menu's Rename shows, as on a
  // Browser row (mitcad#5426).
  if (m_timeline->selectedFeatures() != QStringList{uid}) {
    qDebug().noquote() << QStringLiteral("Timeline slow click rename of %1 not started").arg(uid);
    return;
  }
  if (m_host.canChangeModel(false)) {
    m_timeline->startRename(uid);
    return;
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  qDebug().noquote() << QStringLiteral("Timeline slow click rename of %1 refused: %2")
                            .arg(feature != nullptr ? feature->name : uid, logname::text(changeRefusal()));
  canChange();
}

QString BrowserController::changeRefusal() const {
  const QString readOnly = m_host.readOnlyReason();
  return readOnly.isEmpty() ? m_host.changeBlockedReason() : readOnly;
}

void BrowserController::restoreSearchSelection() {
  // Outside commands and sketches only: a command's inputs keep what the
  // steps gave them.
  if (!m_host.canChangeModel()) {
    return;
  }
  pick(m_searchItems, m_searchFeatures);
  qDebug().noquote() << QStringLiteral("Selection restored after the timeline search: %1 item(s)")
                            .arg(m_searchItems.size());
}

void BrowserController::findInTimeline(const QString& uid) {
  m_timeline->selectFeature(uid);
  qDebug().noquote() << QStringLiteral("Found %1 in the timeline").arg(uid);
}

void BrowserController::editFeature(const QString& uid) {
  // The cell of a placed piping component, and the component's joint: the
  // Piping panel with it.
  if (const QJsonObject cell = mountOfJoint(m_snapshot, uid); isPipingCell(cell) && editPipingCell(cell)) {
    return;
  }
  m_host.editFeature(uid);
}

bool BrowserController::editPipingCell(const QJsonObject& cell) {
  const QString path = pipingCellPath(cell);
  if (!m_host.editsPiping(path)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Edit the piping of %1").arg(cell.value(QStringLiteral("name")).toString());
  m_host.editPiping(path);
  return true;
}

// The marker goes to a place among the timeline's items: the features
// before it and, where entries of made and copied components lie there
// (mitcad#6671), how many of those.
bool BrowserController::runSetMarker(int place) {
  const DocumentSnapshot::TimelinePlace at = m_snapshot.timelinePlace(place);
  QJsonObject command = browserCommand("set_marker", {{QStringLiteral("position"), at.position}});
  if (at.there > 0) {
    command.insert(QStringLiteral("entries"), at.entries);
  }
  return m_host.runModelCommand(command);
}

void BrowserController::logMarker(int place) const {
  const DocumentSnapshot::TimelinePlace at = m_snapshot.timelinePlace(place);
  QString line = QStringLiteral("Marker at %1 of %2").arg(at.position).arg(m_snapshot.features.size());
  if (at.there > 0) {
    line += QStringLiteral(", after %1 of %2 entries there").arg(at.entries).arg(at.there);
  }
  qDebug().noquote() << line;
}

void BrowserController::markerDragged(int position) {
  if (m_markerDepth >= 0) {
    runSetMarker(position);
  }
}

void BrowserController::setMarker(int position) {
  if (position == m_snapshot.markerPlace() || !canChange()) {
    return;
  }
  if (runSetMarker(position)) {
    logMarker(position);
  }
}

void BrowserController::playMarker(int position) {
  if (position == m_snapshot.markerPlace()) {
    // There already: it comes into view now, and nothing waits for a move.
    m_timeline->followMarker(QStringLiteral("playback"));
    return;
  }
  // As Undo and Redo (mitcad#4538): the refresh that brings the moved marker
  // follows it, however long the move took (mitcad#6609). A refused or
  // cancelled move brings none, and leaves no cause for a later refresh.
  m_timeline->setMarkerMoveCause(QStringLiteral("playback"));
  const auto moved = qScopeGuard([this] { m_timeline->setMarkerMoveCause(QString()); });
  setMarker(position);
}

void BrowserController::markerDragFinished(int position) {
  const int depth = m_markerDepth;
  m_markerDepth = -1;
  if (depth < 0) {
    return;
  }
  if (position == m_markerStart) {
    // Back where it was: no undo step.
    undoSteps(depth).rollBack();
    return;
  }
  if (m_snapshot.markerPlace() != position) {
    runSetMarker(position);
  }
  undoSteps(depth).merge(QStringLiteral("Move Timeline Marker"));
  logMarker(position);
}

void BrowserController::timelineMenu(const QString& uid, const QPoint& at) {
  if (m_snapshot.timelineEntry(uid) != nullptr) {
    entryMenu(uid, at);
    return;
  }
  featureMenu(uid, at, BrowserNode());
}

void BrowserController::entryMenu(const QString& uid, const QPoint& at) {
  const DocumentSnapshot::TimelineEntry* entry = m_snapshot.timelineEntry(uid);
  if (entry == nullptr) {
    return;
  }
  // What a feature's menu has that fits a place in the timeline; the rest
  // is the occurrence's own row's.
  Menu menu(m_host, this, m_window, QStringLiteral("timeline menu"));
  const int index = m_snapshot.timelineIndex(uid);
  menu.add(QStringLiteral("marker"), tr("Roll Timeline Marker Here"), [this, index] { setMarker(index + 1); });
  const SelectionItem placed{SelectKind::Component, entry->component, QString(), QString(),
                             m_snapshot.occurrencePath(entry->occurrence)};
  const QString name = entry->name;
  menu.add(QStringLiteral("browser"), tr("Find in Browser"), [this, placed, name] {
    if (!placed.occurrence.isEmpty() && m_browser->revealItem(placed)) {
      qDebug().noquote() << QStringLiteral("Found %1 in the browser").arg(name);
    } else {
      m_host.showStatus(tr("%1 has nothing in the browser.").arg(name), NoticeLevel::Information);
    }
  });
  menu.exec(at);
}

namespace {

// The place in the timeline of what a cell stands for: the feature's, a
// folded operation's the last of its mounts' (mitcad#7328). Roll Timeline
// Marker Here goes after it.
int cellPlace(const DocumentSnapshot& snapshot, const QString& uid, const MountOperation& operation) {
  int place = snapshot.timelineIndex(uid); // among the timeline's items (mitcad#6671)
  if (operation.isValid()) {
    for (const QString& component : operation.mounts) {
      const QStringList made = mountRow(snapshot, mountOfComponent(snapshot, component), QString()).features;
      for (const QString& member : made) {
        place = std::max(place, snapshot.timelineIndex(member));
      }
    }
  }
  return place;
}

} // namespace

void BrowserController::featureMenu(const QString& uid, const QPoint& at, const BrowserNode& row,
                                    const QString& mount) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr) {
    return;
  }
  // On one of several features selected in the timeline: no entry for it
  // alone (mitcad#7409). A mount's row in the list on hover is that mount's.
  if (!row.isValid() && mount.isEmpty()) {
    const QStringList selected = m_timeline->selectedFeatures();
    if (selected.size() > 1 && selected.contains(uid)) {
      selectedFeaturesMenu(uid, at, selected);
      return;
    }
  }
  // The timeline's menu, or a browser row's (sorted under its name while
  // Sort menus is on, mitcad#3498).
  Menu menu(m_host, this, m_window, row.type == BrowserNode::Type::None ? QStringLiteral("timeline menu")
                                                                        : QStringLiteral("browser menu"));
  // A selection set's member row (mitcad#2219): no Delete of the feature.
  if (row.isSetMember()) {
    menu.leaveOut(QStringLiteral("delete"));
  }
  const bool suppressed = feature->suppressed;
  // The mounted components of a Build mount's cell; a folded operation's
  // stands for several (mitcad#7328): it is edited as one only when it is a
  // Count set, and the marker goes after the last of them.
  const QStringList cellMounts = !mount.isEmpty()  ? QStringList{mount}
                                 : row.isValid() ? QStringList()
                                                 : m_timeline->mountCellMounts(uid);
  const MountOperation operation =
      cellMounts.size() > 1 ? mountOperation(m_snapshot, cellMounts.first()) : MountOperation();
  const int place = cellPlace(m_snapshot, uid, operation);
  if (!operation.isValid() || operation.edited()) {
    menu.add(feature->isAnySketch() ? QStringLiteral("sketch") : QStringLiteral("edit"),
             feature->isAnySketch() ? tr("Edit Sketch") : tr("Edit Feature"),
             [this, uid] { editFeature(uid); });
  }
  if (operation.isValid()) {
    menu.add(QStringLiteral("folder"), tr("Show Each Mount"),
             [this, key = operation.key] { m_timeline->setMountSetOpen(key, true); });
  }
  // A hole placed by a sketch's points (mitcad#4777): that sketch, whose
  // points move, add and take away its holes (as holePositionsSketch in
  // commands/HoleChoices.hpp, whose namespace `cmd` this file's own
  // browserCommand() would hide).
  if (feature->type == QStringLiteral("hole")) {
    QString positions;
    try {
      const QJsonObject placement =
          m_host.model()
              .queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
              .value(QStringLiteral("def"))
              .toObject()
              .value(QStringLiteral("placement"))
              .toObject();
      if (placement.value(QStringLiteral("type")).toString() == QStringLiteral("sketch_points")) {
        positions = placement.value(QStringLiteral("sketch")).toString();
      }
    } catch (const std::exception&) {
      positions.clear();
    }
    if (!positions.isEmpty()) {
      menu.add(QStringLiteral("sketch"), tr("Edit Hole Positions"),
               [this, positions] { m_host.editFeature(positions); });
    }
  }
  // Re-attach… (mitcad#3643): a failing feature that uses geometry a
  // linked design no longer has (a joint's origin after Update Link).
  if (feature->level == QStringLiteral("error") && !feature->isAnySketch()) {
    bool gone = false;
    try {
      const QJsonObject answer = m_host.model().queryObject(
          {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
      gone = QString::fromUtf8(QJsonDocument(answer.value(QStringLiteral("def")).toObject()).toJson())
                 .contains(QStringLiteral(":replaced("));
    } catch (const std::exception&) {
      gone = false;
    }
    if (gone) {
      menu.add(QStringLiteral("edit"), tr("Re-attach…"), [this, uid] { m_host.reattachFeature(uid); });
    }
  }
  // Another plane or face, an offset and a rotation on it (mitcad#787).
  if (feature->isSketch()) {
    menu.add(QStringLiteral("offset-plane"), tr("Redefine Sketch Plane"), [this, uid] {
      m_host.startCommand(QStringLiteral("sketch.redefine_plane"),
                          {SelectionItem{SelectKind::Sketch, uid, QString(), QString()}}, nullptr);
    });
    // Opened and turned into a 3D sketch in place (mitcad#1544).
    menu.add(QStringLiteral("sketch"), tr("Convert to 3D Sketch"), [this, uid] { m_host.convertSketchTo3d(uid); });
    // Copy and Paste (mitcad#2904), as on the sketch's Browser row.
    menu.add(QStringLiteral("copy"), tr("Copy"), [this, uid] { copySketch(uid); });
    menu.keysOfLast(QKeySequence(QKeySequence::Copy));
  }
  if (feature->isAnySketch() && sketchToPaste()) {
    menu.add(QStringLiteral("paste"), tr("Paste"), [this] { pasteSketch(); });
    menu.keysOfLast(QKeySequence(QKeySequence::Paste));
  }
  // A 3D sketch opened and turned back into 2D in place (mitcad#1550).
  if (feature->isSpatialSketch()) {
    menu.add(QStringLiteral("sketch"), tr("Convert to 2D Sketch"), [this, uid] { m_host.convertSketchTo2d(uid); });
  }
  // Auto Fix (mitcad#1223): the timeline's selection when the feature is in
  // it, else the feature; offered only when one of them has a warning the
  // model can write into its definition.
  {
    QStringList fixing = row.isValid() ? QStringList() : m_timeline->selectedFeatures();
    if (!fixing.contains(uid)) {
      fixing = QStringList{uid};
    }
    if (autoFixable(fixing)) {
      menu.add(QStringLiteral("ok"), tr("Auto Fix"), [this, fixing] { autoFix(fixing); });
    }
  }
  // A linked point or hole of a mount out of date (mitcad#4374): the
  // timeline marks it, its menu brings the mount's holes along.
  // A Build mount's timeline cell (mitcad#4578) holds them: its menu offers
  // it when any of the features it stands for is out of date.
  // On a folded operation's cell (mitcad#7328) when any of its mounts is,
  // for every one of them that is.
  QString staleComponent = feature->staleMountComponent;
  for (const QString& component : cellMounts) {
    if (staleComponent.isEmpty() && m_snapshot.staleMounts.contains(component)) {
      staleComponent = component;
    }
  }
  if (!staleComponent.isEmpty()) {
    const QString component = staleComponent;
    const QString name = m_snapshot.componentName(component);
    menu.add(QStringLiteral("build-mount"), tr("Bring the Holes Along"),
             [this, component, name, whole = cellMounts.size() > 1] { bringHolesAlong(component, name, whole); });
  }
  // A mount of its operation's (mitcad#7328): taken out of it, and the
  // mount, or a folded cell's all, as separate features.
  if (!cellMounts.isEmpty() && !isPipingCell(mountOfComponent(m_snapshot, cellMounts.first()))) {
    const QString component = cellMounts.first();
    const bool whole = cellMounts.size() > 1;
    if (!whole && isMountedInSet(component)) {
      menu.add(QStringLiteral("build-mount"), takeMountOutText(), [this, component] { takeMountOut(component); });
    }
    menu.addWithTip(QStringLiteral("build-mount"), separateMountsText(),
                    [this, component, whole] { separateMounts(component, whole); }, separateMountsTip());
  }
  // Project Again (mitcad#1303): a sketch's linked projections that no
  // longer follow their sources, made anew with their constraints.
  if (feature->isSketch() && feature->projectAgain > 0) {
    menu.add(QString::fromLatin1(projectionicons::kProjectAgain), tr("Project Again"),
             [this, uid] { projectAgain(uid); });
  }
  // A whole earlier sketch projected into it (mitcad#4678).
  if (feature->isSketch() && feature->sketchProjections > 0) {
    menu.add(QString::fromLatin1(projectionicons::kProjectAgain), tr("Project Sketch Again"),
             [this, uid] { projectSketchAgain(uid); });
  }
  // A reference's link to its sources (mitcad#3200): it keeps its shape, or
  // follows its sources again.
  if (feature->sourceLink == QStringLiteral("linked")) {
    menu.add(QStringLiteral("link"), tr("Detach from Source"), [this, uid] { setReferenceLinked(uid, false); });
  } else if (feature->sourceLink == QStringLiteral("detached")) {
    menu.add(QStringLiteral("link"), tr("Link to Source"), [this, uid] { setReferenceLinked(uid, true); });
  }
  // Freeze in Place (mitcad#3657): a construction plane, axis or point on
  // other components' geometry fixed where it is, so that it stays when
  // they are deleted.
  if ((feature->type == QStringLiteral("construction_plane") || feature->type == QStringLiteral("construction_axis") ||
       feature->type == QStringLiteral("construction_point")) &&
      !feature->geometryLinks.isEmpty()) {
    const QString name = feature->name;
    menu.add(QStringLiteral("link"), tr("Freeze in Place"), [this, uid, name] {
      if (!canChange()) {
        return;
      }
      if (!m_host.runModelCommand(browserCommand("freeze_datum", {{QStringLiteral("feature"), uid}}))) {
        qDebug().noquote() << QStringLiteral("Freeze in Place of %1 refused: %2")
                                  .arg(name, logname::text(m_host.lastError()));
        m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
        return;
      }
      qDebug().noquote() << QStringLiteral("Freeze in Place of %1: done").arg(name);
    });
  }
  // Show Dimensions (mitcad#1772): as the sketch's row in the browser has it.
  if (feature->isSketch()) {
    const bool on = m_snapshot.sketchDimensionsShown(uid);
    menu.addCheckable(tr("Show Dimensions"), on, [this, uid, on] { setSketchDimensionsShown(uid, !on); });
  }
  // Renamed in place where the menu was opened; not a cell that stands for
  // several mounts, each with its own name (mitcad#7328), nor a row of the
  // list on hover, which has no field to rename in.
  if (!operation.isValid() && mount.isEmpty()) {
    menu.add(QStringLiteral("edit"), tr("Rename"), [this, uid, row] {
      if (!canChange()) {
        return;
      }
      if (row.isValid()) {
        m_browser->startRename(row);
      } else {
        m_timeline->startRename(uid);
      }
    });
  }
  // The selection when the menu's feature is in it, as Delete takes it
  // (GitHub mitcad/Mitcad#600): the timeline's, or the browser's feature
  // rows (mitcad#2376); else the feature. The feature sets the direction.
  menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress Features") : tr("Suppress Features"),
           [this, uid, row, suppressed, mount] {
             setFeaturesSuppressed(mount.isEmpty() ? featuresToSuppress(uid, row) : QStringList{uid}, !suppressed);
           });
  // Suppressed while a condition holds (mitcad#809): one feature's, not a
  // cell's of several mounts (mitcad#7328).
  if (!operation.isValid()) {
    menu.add(QStringLiteral("suppress"), tr("Suppress When…"), [this, uid] { suppressWhen(uid); });
  }
  menu.add(QStringLiteral("delete"), tr("Delete"), [this, uid, row, mount] {
    if (row.isValid()) {
      deleteNode(row);
    } else if (!mount.isEmpty()) {
      // That mount alone, not its folded cell's.
      deleteFeatures(QStringList{uid}, isPipingCell(mountOfComponent(m_snapshot, mount)));
    } else {
      const QStringList selected = m_timeline->selectedFeatures();
      deleteFeatures(selected.contains(uid) ? selected : QStringList{uid}, true);
    }
  });
  // Moving features into components (mitcad#171): a modelled feature with
  // what goes with it, or the history of a component made from bodies.
  if (feature->type == QStringLiteral("component_from_bodies")) {
    menu.add(QStringLiteral("move-features-to-component"), tr("Move the Features That Made It into the Component"),
             [this, uid] { moveHistory(uid); });
  } else if (!feature->isJoint() && feature->type != QStringLiteral("move_occurrence") &&
             feature->type != QStringLiteral("capture_position") &&
             feature->type != QStringLiteral("constraint_set")) {
    const QString component = feature->component;
    menu.add(QStringLiteral("move-to-component"), tr("Move to Component…"), [this, uid, component, row] {
      QJsonObject selection{{QStringLiteral("component"), component},
                            {QStringLiteral("features"), QJsonArray{uid}}};
      // A browser row identifies an occurrence. A timeline-only selection
      // has none; the model must establish that its source is unambiguous.
      if (row.isValid()) { selection.insert(QStringLiteral("source_occurrence"), row.occurrence); }
      moveToComponent(selection);
    });
  }
  // A placed library part to its library design's own features
  // (mitcad#1815).
  if (feature->type == QStringLiteral("derived_part")) {
    const QString component = feature->component;
    QString name = feature->name;
    for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
      if (c.uid == component && !c.name.isEmpty()) {
        name = c.name;
      }
    }
    menu.add(QStringLiteral("convert-mesh"), convertToFeaturesText(),
             [this, component, name] { convertToFeatures(m_host, m_window, component, name); });
  }
  // Keep as Placement (mitcad#6688): a Move of components leaves the
  // timeline, the place it gives them kept as their own. Not for one that
  // places nothing now (suppressed, after the marker). The model's refusal
  // says which feature holds it.
  if (feature->type == QStringLiteral("move_occurrence") && feature->isActive()) {
    const QString name = feature->name;
    menu.add(QStringLiteral("position"), tr("Keep as Placement"), [this, uid, name] {
      if (!canChange()) {
        return;
      }
      if (!m_host.runModelCommand(browserCommand("fold_occurrence_move", {{QStringLiteral("feature"), uid}}))) {
        qDebug().noquote() << QStringLiteral("Keep as Placement of %1 refused: %2")
                                  .arg(name, logname::text(m_host.lastError()));
        m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Error);
        return;
      }
      qDebug().noquote() << QStringLiteral("Keep as Placement of %1: done").arg(name);
    });
  }
  // Discard History (mitcad#3720) of the feature's component, in the
  // timeline's menu.
  if (row.type == BrowserNode::Type::None) {
    const QString component = feature->component;
    menu.add(QStringLiteral("base-feature"), discardHistoryText(),
             [this, component] { discardHistory(m_host, m_window, component); });
  }
  // Acknowledged warnings (mitcad#1935): the timeline's selection when the
  // feature is in it, else the feature; its warned features acknowledged,
  // or its acknowledged ones shown again. An error is never acknowledged.
  {
    QStringList chosen = row.isValid() ? QStringList() : m_timeline->selectedFeatures();
    if (!chosen.contains(uid)) {
      chosen = QStringList{uid};
    }
    QStringList warned;
    QStringList seen;
    for (const QString& member : std::as_const(chosen)) {
      if (const DocumentSnapshot::Feature* f = m_snapshot.feature(member)) {
        if (f->warned()) {
          warned << member;
        } else if (f->warningAcknowledged()) {
          seen << member;
        }
      }
    }
    if (feature->warned()) {
      menu.add(QStringLiteral("ok"), tr("Acknowledge Warning"), [this, warned] { acknowledgeWarnings(warned, true); });
    } else if (feature->warningAcknowledged()) {
      menu.add(QStringLiteral("warning"), tr("Show Warning Again"), [this, seen] { acknowledgeWarnings(seen, false); });
    }
  }
  menu.separator();
  // Timeline groups (P9): the selected run (Shift+click), or this feature.
  QStringList run = m_timeline->selectedFeatures();
  if (!run.contains(uid)) {
    run = QStringList{uid};
  }
  QString group;
  for (const DocumentSnapshot::Group& g : std::as_const(m_snapshot.groups)) {
    if (g.features.contains(uid)) {
      group = g.name;
    }
  }
  if (group.isEmpty()) {
    // (Not of the first mount of a folded operation alone, mitcad#7328.)
    if (!operation.isValid() || run.size() > 1) {
      menu.add(QStringLiteral("folder"), tr("Create Group"), [this, run] { groupFeatures(run); });
    }
  } else {
    menu.add(QStringLiteral("folder"), tr("Collapse Group"),
             [this, group] { m_timeline->setGroupCollapsed(group, true); });
    menu.add(QString(), tr("Ungroup"), [this, group] { ungroupFeatures(group); });
  }
  menu.add(QStringLiteral("marker"), tr("Roll Timeline Marker Here"),
           [this, place] { setMarker(place + 1); });
  // A comment for an AI agent on the feature (mitcad#1119), after Find in
  // Timeline or Find in Browser; Collapse All still ends a row's menu.
  const QString featureName = feature->name;
  const QString shownFeature = feature->shownName(); // mitcad#7050
  const auto commentEntry = [this, &menu, &uid, &featureName, &shownFeature] {
    menu.add(QStringLiteral("comment"), tr("Add To-do…"), [this, uid, featureName, shownFeature] {
      m_host.addCommentOn({{QStringLiteral("feature"), uid}}, shownFeature, featureName);
    });
  };
  // Dependencies… (mitcad#5752): what the feature is made from and what is
  // made from it, on its Timeline cell and its Browser rows, after Add
  // Comment… (Collapse All still ends a row's menu).
  const auto dependenciesEntry = [this, &menu, &uid] {
    menu.add(QStringLiteral("link"), tr("Dependencies…"),
             [this, uid] { showDependencies({{QStringLiteral("feature"), uid}}); });
  };
  // Found in the other place.
  if (row.isValid()) {
    menu.add(QStringLiteral("timeline"), tr("Find in Timeline"), [this, uid] { findInTimeline(uid); });
    commentEntry();
    dependenciesEntry();
    // Selection sets (mitcad#2192): a set's member row finds the feature's
    // own rows and leaves the set; its own row makes a set.
    if (row.isSetMember()) {
      menu.add(QStringLiteral("browser"), tr("Find in Browser"), [this, uid] {
        const DocumentSnapshot::Feature* f = m_snapshot.feature(uid);
        if (m_browser->reveal(uid)) {
          qDebug().noquote() << QStringLiteral("Found %1 in the browser").arg(f != nullptr ? f->name : uid);
        } else {
          m_host.showStatus(tr("%1 has nothing in the browser.").arg(f != nullptr ? f->shownName() : uid),
                            NoticeLevel::Information);
        }
      });
      menu.add(QStringLiteral("selection-set"), tr("Remove from Set"), [this, row] { removeFromSet(row); });
    } else {
      const QJsonArray members = menuSetMembers(row);
      menu.add(QStringLiteral("selection-set"), tr("Create Selection Set"),
               [this, members] { createSelectionSet(members); });
    }
    menu.add(QStringLiteral("folder"), tr("Collapse All"), [this] { m_browser->collapseAll(); });
  } else {
    menu.add(QStringLiteral("browser"), tr("Find in Browser"), [this, uid] {
      const DocumentSnapshot::Feature* f = m_snapshot.feature(uid);
      if (m_browser->reveal(uid)) {
        qDebug().noquote() << QStringLiteral("Found %1 in the browser").arg(f != nullptr ? f->name : uid);
      } else {
        m_host.showStatus(tr("%1 has nothing in the browser.").arg(f != nullptr ? f->shownName() : uid),
                          NoticeLevel::Information);
      }
    });
    commentEntry();
    dependenciesEntry();
  }
  // In the window of the Timeline or the Browser row it is for (mitcad#4510).
  addWarningHistory(menu, m_host, at,
                    row.type == BrowserNode::Type::None ? static_cast<QWidget*>(m_timeline) : m_browser,
                    tr("Show Warning History"));
  menu.exec(at);
}

void BrowserController::selectedFeaturesMenu(const QString& uid, const QPoint& at, const QStringList& selected) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr) {
    return;
  }
  // The entries are featureMenu's own, in its order, without those that work
  // on the feature under the pointer alone (its edits, Rename, Suppress When,
  // Move to Component, Find in Browser), so that none is taken for one of the
  // selection. What is not one feature's stays: Paste, the component's or the
  // group's entries when all are in that one, and the marker's place.
  const auto allSelected = [this, &selected](const auto& holds) {
    return std::all_of(selected.cbegin(), selected.cend(), [this, &holds](const QString& member) {
      const DocumentSnapshot::Feature* f = m_snapshot.feature(member);
      return f != nullptr && holds(*f);
    });
  };
  Menu menu(m_host, this, m_window, QStringLiteral("timeline menu"));
  if (feature->isAnySketch() && sketchToPaste()) {
    menu.add(QStringLiteral("paste"), tr("Paste"), [this] { pasteSketch(); });
    menu.keysOfLast(QKeySequence(QKeySequence::Paste));
  }
  if (autoFixable(selected)) {
    menu.add(QStringLiteral("ok"), tr("Auto Fix"), [this, selected] { autoFix(selected); });
  }
  // The feature under the pointer sets the direction, as in its own menu.
  const bool suppressed = feature->suppressed;
  menu.add(QStringLiteral("suppress"), suppressed ? tr("Unsuppress Features") : tr("Suppress Features"),
           [this, selected, suppressed] { setFeaturesSuppressed(selected, !suppressed); });
  menu.add(QStringLiteral("delete"), tr("Delete"), [this, selected] { deleteFeatures(selected, true); });
  const QString component = feature->component;
  if (allSelected([&component](const DocumentSnapshot::Feature& f) { return f.component == component; })) {
    menu.add(QStringLiteral("base-feature"), discardHistoryText(),
             [this, component] { discardHistory(m_host, m_window, component); });
  }
  QStringList warned;
  QStringList seen;
  // Create Group takes features next to each other, none of them in a group.
  QVector<int> places;
  bool grouped = false;
  for (const QString& member : selected) {
    const DocumentSnapshot::Feature* f = m_snapshot.feature(member);
    if (f == nullptr) {
      continue;
    }
    if (f->warned()) {
      warned << member;
    } else if (f->warningAcknowledged()) {
      seen << member;
    }
    places << f->index;
    grouped = grouped || std::any_of(m_snapshot.groups.cbegin(), m_snapshot.groups.cend(),
                                     [&member](const DocumentSnapshot::Group& g) { return g.features.contains(member); });
  }
  if (feature->warned()) {
    menu.add(QStringLiteral("ok"), tr("Acknowledge Warning"), [this, warned] { acknowledgeWarnings(warned, true); });
  } else if (feature->warningAcknowledged()) {
    menu.add(QStringLiteral("warning"), tr("Show Warning Again"), [this, seen] { acknowledgeWarnings(seen, false); });
  }
  menu.separator();
  std::sort(places.begin(), places.end());
  if (!grouped && places.size() == selected.size() && places.last() - places.first() == places.size() - 1) {
    menu.add(QStringLiteral("folder"), tr("Create Group"), [this, selected] { groupFeatures(selected); });
  }
  for (const DocumentSnapshot::Group& g : std::as_const(m_snapshot.groups)) {
    if (allSelected([&g](const DocumentSnapshot::Feature& f) { return g.features.contains(f.uid); })) {
      const QString group = g.name;
      menu.add(QStringLiteral("folder"), tr("Collapse Group"),
               [this, group] { m_timeline->setGroupCollapsed(group, true); });
      menu.add(QString(), tr("Ungroup"), [this, group] { ungroupFeatures(group); });
      break;
    }
  }
  const QStringList cellMounts = m_timeline->mountCellMounts(uid);
  const int place = cellPlace(
      m_snapshot, uid, cellMounts.size() > 1 ? mountOperation(m_snapshot, cellMounts.first()) : MountOperation());
  menu.add(QStringLiteral("marker"), tr("Roll Timeline Marker Here"), [this, place] { setMarker(place + 1); });
  addWarningHistory(menu, m_host, at, m_timeline, tr("Show Warning History")); // mitcad#4510
  menu.exec(at);
}

void BrowserController::groupFeatures(const QStringList& uids) {
  if (!canChange()) {
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("group_features", {{QStringLiteral("features"), QJsonArray::fromStringList(uids)}}),
                             &result)) {
    QStringList names;
    for (const QString& uid : uids) {
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
      names << (feature != nullptr ? feature->name : uid);
    }
    qDebug().noquote() << QStringLiteral("Grouped %1 as %2")
                              .arg(names.join(QStringLiteral(", ")), result.value(QStringLiteral("name")).toString());
  }
}

void BrowserController::ungroupFeatures(const QString& group) {
  if (canChange() && m_host.runModelCommand(browserCommand("ungroup", {{QStringLiteral("name"), group}}))) {
    qDebug().noquote() << QStringLiteral("Ungrouped %1").arg(group);
  }
}

void BrowserController::groupMenu(const QString& name, const QPoint& at) {
  Menu menu(m_host, this, m_window, QStringLiteral("timeline menu"));
  const bool collapsed = m_timeline->isGroupCollapsed(name);
  menu.add(QStringLiteral("folder"), collapsed ? tr("Expand Group") : tr("Collapse Group"),
           [this, name, collapsed] { m_timeline->setGroupCollapsed(name, !collapsed); });
  menu.add(QStringLiteral("edit"), tr("Rename Group"), [this, name] {
    if (!canChange()) {
      return;
    }
    bool ok = false;
    const QString renamed = dialogText(m_window, tr("Rename Group"), tr("Group name:"), name, &ok)
                                .trimmed();
    if (ok && !renamed.isEmpty() && renamed != name &&
        m_host.runModelCommand(browserCommand("rename_group", {{QStringLiteral("name"), name},
                                                    {QStringLiteral("new_name"), renamed}}))) {
      m_timeline->groupRenamed(name, renamed);
      qDebug().noquote() << QStringLiteral("Renamed group %1 to %2").arg(name, renamed);
    }
  });
  menu.add(QString(), tr("Ungroup"), [this, name] { ungroupFeatures(name); });
  // A frame along sketch lines' group (mitcad#5579: folded by the model):
  // Edit Frame opens Profile Frame on its first profile.
  for (const DocumentSnapshot::Group& group : std::as_const(m_snapshot.groups)) {
    if (group.name != name || !group.folded) {
      continue;
    }
    for (const QString& uid : group.features) {
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
      if (feature == nullptr || feature->type != QStringLiteral("derived_part")) {
        continue;
      }
      const QString path = m_snapshot.firstOccurrence(feature->component);
      if (path.isEmpty()) {
        continue;
      }
      const SelectionItem profile{SelectKind::Body, uid + QStringLiteral(".b0"), QString(), QString(), path};
      menu.add(QStringLiteral("edit"), tr("Edit Frame"), [this, profile, name] {
        if (canChange()) {
          qDebug().noquote() << QStringLiteral("Edit Frame of group %1").arg(name);
          m_host.startCommand(QStringLiteral("build.line_frame"), {profile}, nullptr);
        }
      });
      // Delete Frame (mitcad#5893): the whole frame in one undo step, its
      // profiles, joints, features, this group and its own component, as
      // the group's features deleted together (build_remove with `set`).
      const QStringList features = group.features;
      menu.add(QStringLiteral("delete"), tr("Delete Frame"), [this, features, name] {
        qDebug().noquote() << QStringLiteral("Delete Frame of group %1").arg(name);
        deleteFeatures(features);
      });
      break;
    }
  }
  // Auto Fix of the group's features (mitcad#1223): one undo step named
  // after the group.
  for (const DocumentSnapshot::Group& group : std::as_const(m_snapshot.groups)) {
    if (group.name == name && autoFixable(group.features)) {
      const QStringList members = group.features;
      menu.add(QStringLiteral("ok"), tr("Auto Fix"), [this, members] { autoFix(members); });
    }
  }
  addWarningHistory(menu, m_host, at, m_timeline, tr("Show Warning History")); // mitcad#4510
  menu.exec(at);
}

bool BrowserController::autoFixable(const QStringList& uids) const {
  for (const QString& uid : uids) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (feature != nullptr && feature->autoFix > 0) {
      return true;
    }
  }
  return false;
}

void BrowserController::bringHolesAlong(const QString& component, const QString& name, bool whole) {
  if (!canChange()) {
    return;
  }
  QJsonObject fields{{QStringLiteral("component"), component}};
  if (whole) {
    fields.insert(QStringLiteral("set"), true); // all its operation's that are out of date (mitcad#7328)
  }
  if (!m_host.runModelCommand(browserCommand("build_mount_refresh", fields))) {
    qDebug().noquote() << QStringLiteral("Bring the Holes Along of %1 refused: %2")
                              .arg(name, logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  qDebug().noquote() << QStringLiteral("Bring the Holes Along of %1: done").arg(name);
}

void BrowserController::autoFix(const QStringList& uids) {
  if (!canChange()) {
    return;
  }
  QJsonObject command{{QStringLiteral("features"), QJsonArray::fromStringList(uids)}};
  // A thread's fit that would change a named parameter other places use
  // (mitcad#1632): change it everywhere, or give the dimension its own
  // value; asked before, never done silently.
  QJsonObject choice;
  for (const QString& uid : uids) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (feature != nullptr && !feature->autoFixChoices.isEmpty()) {
      choice = feature->autoFixChoices.first().toObject();
      break;
    }
  }
  if (!choice.isEmpty()) {
    const QString parameter = choice.value(QStringLiteral("parameter")).toString();
    const int others = choice.value(QStringLiteral("others")).toInt();
    qDebug().noquote() << QStringLiteral("Auto Fix: the parameter %1 is used in %2 other places").arg(parameter).arg(others);
    QMessageBox box(QMessageBox::Question, tr("Auto Fix"),
                    tr("The fit changes the parameter %1, which other places use too.").arg(parameter),
                    QMessageBox::Cancel, m_window);
    box.setInformativeText(tr("Change the parameter everywhere, or give the dimension its own value."));
    QPushButton* own = box.addButton(tr("Own Value"), QMessageBox::AcceptRole);
    QPushButton* everywhere = box.addButton(tr("Change the Parameter"), QMessageBox::AcceptRole);
    box.setDefaultButton(own);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() == own) {
      command.insert(QStringLiteral("shared"), QStringLiteral("own"));
    } else if (box.clickedButton() == everywhere) {
      command.insert(QStringLiteral("shared"), QStringLiteral("parameter"));
    } else {
      qDebug().noquote() << QStringLiteral("Auto Fix cancelled");
      return;
    }
  }
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("auto_fix", command), &result)) {
    qDebug().noquote() << QStringLiteral("Auto Fix refused: %1").arg(logname::text(m_host.lastError()));
    return;
  }
  // The model's summary ("Auto Fix: 2 of 3 warnings fixed; Hole1: …, pick
  // it again"): a warning while something is left.
  const QString message = result.value(QStringLiteral("message")).toString();
  const bool left = !result.value(QStringLiteral("left")).toArray().isEmpty();
  qDebug().noquote() << logname::text(message);
  m_host.showStatus(message, left ? NoticeLevel::Warning : NoticeLevel::Success);
}

void BrowserController::acknowledgeWarnings(const QStringList& uids, bool acknowledged) {
  if (uids.isEmpty() || !canChange()) {
    return;
  }
  QStringList names;
  for (const QString& uid : uids) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    names << (feature != nullptr ? feature->name : uid);
  }
  if (!m_host.runModelCommand(browserCommand("acknowledge_warnings", {{QStringLiteral("uids"), QJsonArray::fromStringList(uids)},
                                                           {QStringLiteral("acknowledged"), acknowledged}}))) {
    qDebug().noquote() << QStringLiteral("Acknowledge refused: %1").arg(logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  qDebug().noquote() << QStringLiteral("%1 %2")
                            .arg(acknowledged ? QStringLiteral("Acknowledged warning of")
                                              : QStringLiteral("Showing warning again of"),
                                 names.join(QStringLiteral(", ")));
}

void BrowserController::setReferenceLinked(const QString& uid, bool linked) {
  if (!canChange()) {
    return;
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  const QString name = feature != nullptr ? feature->name : uid;
  const QString what = linked ? QStringLiteral("Link to Source") : QStringLiteral("Detach from Source");
  if (!m_host.runModelCommand(
          browserCommand(linked ? "link_reference" : "detach_reference", {{QStringLiteral("feature"), uid}}))) {
    qDebug().noquote() << QStringLiteral("%1 of %2 refused: %3").arg(what, name, logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  qDebug().noquote() << QStringLiteral("%1 of %2: done").arg(what, name);
}

void BrowserController::projectAgain(const QString& sketch) {
  if (!canChange()) {
    return;
  }
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("sketch.project_again", {{QStringLiteral("sketch"), sketch}}), &result)) {
    qDebug().noquote() << QStringLiteral("Project Again refused: %1").arg(logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  // "Project Again in Sketch2: done" or with what stays on the old curves
  // (the model's warnings), for the status line and UI tests.
  // The status says the warnings in words (`warning_messages`,
  // mitcad#1741); the log keeps the agents' texts with the region keys.
  QStringList warnings;
  QStringList logged;
  for (const QJsonValue& warning : result.value(QStringLiteral("warnings")).toArray()) {
    logged << warning.toString();
  }
  for (const QString& shown : shownTexts(result, QStringLiteral("warnings"), QStringLiteral("warning_messages"))) {
    warnings << mitcad::modelMessage(shown);
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
  const QString name = feature != nullptr ? feature->name : sketch;
  const QString message = warnings.isEmpty()
                              ? tr("Project Again in %1: done").arg(name)
                              : tr("Project Again in %1: %2").arg(name, warnings.join(QStringLiteral("; ")));
  qDebug().noquote() << (logged.isEmpty() ? logname::text(message)
                                          : QStringLiteral("Project Again in %1: %2")
                                                .arg(name, logged.join(QStringLiteral("; "))));
  m_host.showStatus(message, warnings.isEmpty() ? NoticeLevel::Success : NoticeLevel::Warning);
}

void BrowserController::projectSketchAgain(const QString& sketch) {
  if (!canChange()) {
    return;
  }
  // Sketch mode first: the command is the sketch's, previewed in its panel.
  // Started by the host once the sketch is open (mitcad#4799: startCommand
  // after editFeature found sketch mode open and started nothing).
  m_host.startSketchCommand(sketch, QStringLiteral("sketch.project_sketch_again"));
}

void BrowserController::setSketchDimensionsShown(const QString& sketch, bool shown) {
  const QJsonObject command = browserCommand("set_sketch_dimensions_shown",
                                  {{QStringLiteral("sketch"), sketch}, {QStringLiteral("shown"), shown}});
  if (!m_host.runVisibilityCommands(QJsonArray{command}, QString())) {
    return;
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
  qDebug().noquote() << QStringLiteral("Show Dimensions of %1: %2")
                            .arg(feature != nullptr ? feature->name : sketch,
                                 shown ? QStringLiteral("on") : QStringLiteral("off"));
}

void BrowserController::setSelectable(const BrowserNode& node, bool selectable) {
  const bool body = node.type == BrowserNode::Type::Body;
  // A placed component's row (mitcad#3292): its whole occurrence.
  const bool occurrence = node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty();
  if (!body && !occurrence && node.type != BrowserNode::Type::Sketch) {
    return;
  }
  QJsonObject fields{{QStringLiteral("occurrence"), node.occurrence}, {QStringLiteral("selectable"), selectable}};
  if (!occurrence) {
    fields.insert(body ? QStringLiteral("body") : QStringLiteral("sketch"), node.uid);
  }
  const QJsonObject command = browserCommand("set_selectable", fields);
  if (!m_host.runVisibilityCommands(QJsonArray{command}, QString())) {
    return;
  }
  // For the UI tests: "Selectable Root/Bodies/Body1: off".
  qDebug().noquote() << QStringLiteral("Selectable %1: %2")
                            .arg(node.path.isEmpty() ? node.name : node.path,
                                 selectable ? QStringLiteral("on") : QStringLiteral("off"));
}

void BrowserController::findInBrowser(const SelectionItem& item) {
  if (m_browser->revealItem(item)) {
    qDebug().noquote() << QStringLiteral("Found %1 in the browser").arg(item.logDescription());
  } else {
    m_host.showStatus(tr("Nothing in the browser stands for it."), NoticeLevel::Information);
  }
}

bool BrowserController::showDependencies(const QJsonObject& of) {
  if (of.isEmpty()) {
    return false;
  }
  // One window (mitcad#6964): the open one shows the object.
  if (m_dependencies) {
    qDebug().noquote() << QStringLiteral("Dependencies shown in the open window");
    m_dependencies->showOf(of);
    if (!m_dependencies->testAttribute(Qt::WA_DontShowOnScreen)) {
      m_dependencies->raise();
      m_dependencies->activateWindow();
    }
    return true;
  }
  DependencySource source;
  source.query = [this](const QJsonObject& query) { return m_host.model().queryObject(query); };
  // What the chosen row's dependency uses (mitcad#7005), and where it names
  // no geometry the row's object: a feature's result as its Timeline cell's
  // hover shows it, an occurrence's bodies as its Browser row's hover; a row
  // with an empty key ends them all.
  source.highlight = [this](const DependencyRow& row) {
    const bool whole = !row.key.isEmpty() && row.geometry.isEmpty();
    m_dependencyNode = whole ? row.node : QJsonObject();
    showDependencyHighlight();
    const ShownGeometry used = m_host.showUsedGeometry(row.usedBy, row.geometry);
    if (!row.geometry.isEmpty()) {
      return used;
    }
    SelectionItem item;
    const QString kind = m_dependencyNode.value(QStringLiteral("kind")).toString();
    const QString component = m_dependencyNode.value(QStringLiteral("component")).toString();
    if (kind == QStringLiteral("feature")) {
      item = SelectionItem{SelectKind::Feature, m_dependencyNode.value(QStringLiteral("uid")).toString(), QString(),
                           QString(), m_snapshot.firstOccurrence(component)};
    } else if (const QString path = m_dependencyNode.value(QStringLiteral("path")).toString();
               kind == QStringLiteral("occurrence") && !path.isEmpty()) {
      item = SelectionItem{SelectKind::Component, component, QString(), QString(), path};
    }
    return m_host.shownResult(item);
  };
  source.frame = [this] { return m_host.frameShownGeometry(); };
  // Fit (mitcad#6964). While a job computes the model, whose shapes are not
  // read then, by the node's kind, and framed once the job has ended.
  source.canFit = [this](const QString&, const QJsonObject& node) {
    const Selection items = dependencyItems(node);
    return !items.isEmpty() && (m_host.modelBusy() || m_host.canFrameItems(items));
  };
  source.fit = [this](const QString&, const QJsonObject& node) {
    const Selection items = dependencyItems(node);
    if (items.isEmpty()) {
      return false;
    }
    if (m_host.modelBusy()) {
      m_host.whenIdle(this, [this, items] { m_host.frameItems(items); });
      return true;
    }
    return m_host.frameItems(items);
  };
  source.fitKeys = [this] { return m_host.commandKeys(QStringLiteral("view.fit")); };
  source.drawingOpen = [this] { return m_host.isDrawingOpen(); };
  source.icon = [this](const QJsonObject& node) { return dependencyIcon(node); };
  source.findInBrowser = [this](const QString&, const QJsonObject& node) {
    const QString kind = node.value(QStringLiteral("kind")).toString();
    const QString uid = node.value(QStringLiteral("uid")).toString();
    if (kind == QStringLiteral("feature")) {
      return m_browser->reveal(uid);
    }
    if (kind == QStringLiteral("occurrence")) {
      return m_browser->revealItem(SelectionItem{SelectKind::Component,
                                                 node.value(QStringLiteral("component")).toString(), QString(),
                                                 QString(), node.value(QStringLiteral("path")).toString()});
    }
    if (kind == QStringLiteral("component")) {
      return m_browser->revealItem(SelectionItem{SelectKind::Component, uid, QString(), QString()});
    }
    return revealCam(camDependencyTarget(node));
  };
  source.findInTimeline = [this](const QString&, const QJsonObject& node) {
    const QString uid = node.value(QStringLiteral("uid")).toString();
    if (node.value(QStringLiteral("kind")).toString() != QStringLiteral("feature") || m_snapshot.feature(uid) == nullptr) {
      return false;
    }
    findInTimeline(uid);
    return true;
  };
  source.edit = [this](const QString&, const QJsonObject& node) {
    if (editCamDependency(node)) {
      return;
    }
    if (node.value(QStringLiteral("kind")).toString() != QStringLiteral("feature")) {
      return;
    }
    // Once the window's click has returned; the editor's panel then has
    // the keyboard.
    TestSync::singleShot(0, this, [this, uid = node.value(QStringLiteral("uid")).toString()] {
      m_window->activateWindow();
      m_host.editFeature(uid);
    });
  };
  m_dependencies = openDependencies(m_window, source, of);
  if (!m_dependencies) {
    return false;
  }
  markDesignWindow(m_dependencies, QStringLiteral("dependencies"));
  // Closed, it is deleted a little later: the next one is a new window.
  connect(m_dependencies.data(), &QDialog::finished, this, [this] { m_dependencies.clear(); });
  return true;
}

void BrowserController::closeDependencies() {
  if (m_dependencies) {
    m_dependencies->reject(); // also while it is hidden with its design's tab
  }
}

bool BrowserController::dependenciesActive() const { return m_dependencies && m_dependencies->isActiveWindow(); }

void BrowserController::showDependencyHighlight() {
  const bool feature = m_dependencyNode.value(QStringLiteral("kind")).toString() == QStringLiteral("feature");
  m_timeline->previewFeatures(feature ? QStringList{m_dependencyNode.value(QStringLiteral("uid")).toString()}
                                      : QStringList());
  showDependencyBodies();
}

void BrowserController::showDependencyBodies() {
  const bool occurrence = m_dependencyNode.value(QStringLiteral("kind")).toString() == QStringLiteral("occurrence");
  const QString path = occurrence ? m_dependencyNode.value(QStringLiteral("path")).toString() : QString();
  m_host.previewBodies(path, QString(), path);
}

Selection BrowserController::dependencyItems(const QJsonObject& node) const {
  const QString kind = node.value(QStringLiteral("kind")).toString();
  const QString uid = node.value(QStringLiteral("uid")).toString();
  const QString root = m_snapshot.occurrenceComponent(QString());
  const auto placed = [this](const QString& path) {
    return SelectionItem{SelectKind::Component, m_snapshot.occurrenceComponent(path), QString(), QString(), path};
  };
  if (kind == QStringLiteral("occurrence")) {
    const QString path = node.value(QStringLiteral("path")).toString();
    return path.isEmpty() ? Selection() : Selection{placed(path)};
  }
  if (kind == QStringLiteral("component") || kind == QStringLiteral("origin")) {
    const QString component =
        kind == QStringLiteral("component") ? uid : node.value(QStringLiteral("component")).toString(root);
    const QString path = m_snapshot.firstOccurrence(component);
    if (path.isEmpty() && component != root) {
      return {}; // placed nowhere
    }
    if (kind == QStringLiteral("component")) {
      return {placed(path)};
    }
    return {SelectionItem{SelectKind::Plane, node.value(QStringLiteral("plane")).toString(), QString(), QString(), path}};
  }
  const DocumentSnapshot::Feature* feature = kind == QStringLiteral("feature") ? m_snapshot.feature(uid) : nullptr;
  if (feature == nullptr || feature->index >= m_snapshot.marker || !feature->succeeded() || feature->suppressed) {
    return {};
  }
  // Where the view shows it, as its highlight.
  const QString occurrence = m_host.model().profileOccurrence(uid);
  if (feature->isAnySketch()) {
    return {SelectionItem{SelectKind::Sketch, uid, QString(), QString(), occurrence}};
  }
  if (feature->isConstruction() || feature->isJoint()) {
    for (const BrowserNode& row : m_browser->nodesOfFeature(uid)) {
      if (row.type == BrowserNode::Type::Datum) {
        SelectionItem item = row.item();
        item.occurrence = occurrence;
        return {item};
      }
    }
  }
  // A joint has no shape of its own: the occurrences it joins.
  QStringList joined;
  for (const char* list : {"joints", "constraints", "rigid_groups"}) {
    for (const QJsonValue& value : m_snapshot.joints.value(QLatin1String(list)).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.value(QStringLiteral("uid")).toString() != uid) {
        continue;
      }
      joined << jointHighlightOf(entry, occurrence).occurrences;
      for (const QJsonValue& member : entry.value(QStringLiteral("paths")).toArray()) {
        QStringList path;
        for (const QJsonValue& step : member.toArray()) {
          path << step.toString();
        }
        joined << joinedPath(occurrence, path);
      }
    }
  }
  if (!joined.isEmpty()) {
    Selection items;
    for (const QString& path : std::as_const(joined)) {
      items.append(placed(path));
    }
    return items;
  }
  return {SelectionItem{SelectKind::Feature, uid, QString(), QString(), occurrence}};
}

QStringList BrowserController::hideableBodies(const Selection& items) {
  QStringList bodies;
  for (const SelectionItem& item : items) {
    const bool onBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                        item.kind == SelectKind::Vertex || item.kind == SelectKind::Body;
    if (onBody && !item.owner.isEmpty() && !bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  return bodies;
}

QStringList BrowserController::hideableOccurrences(const Selection& items) {
  QStringList occurrences;
  for (const SelectionItem& item : items) {
    const bool onBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                        item.kind == SelectKind::Vertex || item.kind == SelectKind::Body;
    if (onBody && !item.occurrence.isEmpty() && !occurrences.contains(item.occurrence)) {
      occurrences << item.occurrence;
    }
  }
  return occurrences;
}

void BrowserController::hideBodies(const Selection& items) {
  const QStringList bodies = hideableBodies(items);
  if (bodies.isEmpty()) {
    return;
  }
  // Hide/Show's light bulbs (mitcad#2356), hidden: one body loses its Show
  // When condition, several leave those with one to it (mitcad#863).
  QVector<VisibilityTarget> targets;
  for (const QString& uid : bodies) {
    targets.append(bodyTarget(uid));
  }
  QStringList names;
  if (setTargetsVisible(targets, false, tr("Hide Bodies"), &names)) {
    qDebug().noquote() << QStringLiteral("Hid body %1").arg(names.join(QStringLiteral(", ")));
  }
}

void BrowserController::hideOccurrences(const Selection& items) {
  const QStringList occurrences = hideableOccurrences(items);
  if (occurrences.isEmpty()) {
    return;
  }
  // As hideBodies (mitcad#863): one occurrence loses its condition, several
  // leave those with one to it.
  QVector<VisibilityTarget> targets;
  for (const QString& path : occurrences) {
    targets.append(occurrenceTarget(path));
  }
  QStringList names;
  if (setTargetsVisible(targets, false, tr("Hide Components"), &names)) {
    qDebug().noquote() << QStringLiteral("Hid component %1").arg(names.join(QStringLiteral(", ")));
  }
}

BrowserController::VisibilityTarget BrowserController::bodyTarget(const QString& uid) const {
  const DocumentSnapshot::Body body = m_snapshot.bodies.value(uid);
  VisibilityTarget target;
  target.kind = VisibilityTarget::Kind::Body;
  target.id = uid;
  target.name = m_host.model().bodyName(uid);
  target.visible = body.visible;
  target.condition = body.visibleWhen;
  target.item.kind = SelectKind::Body;
  target.item.owner = uid;
  return target;
}

BrowserController::VisibilityTarget BrowserController::occurrenceTarget(const QString& path) const {
  const DocumentSnapshot::Occurrence* found = occurrence(path);
  VisibilityTarget target;
  target.kind = VisibilityTarget::Kind::Occurrence;
  target.id = path;
  target.name = found != nullptr ? found->name : path;
  target.visible = found == nullptr || found->visible;
  target.condition = found != nullptr ? found->visibleWhen : QString();
  target.item.kind = SelectKind::Component;
  target.item.owner = found != nullptr ? found->component : QString();
  target.item.occurrence = path;
  return target;
}

BrowserController::VisibilityTarget BrowserController::featureTarget(const QString& uid) const {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  VisibilityTarget target;
  target.kind = VisibilityTarget::Kind::Feature;
  target.id = uid;
  target.name = feature != nullptr ? feature->name : uid;
  target.visible = m_snapshot.isShown(uid);
  target.item.owner = uid;
  // A joint origin of a component whose origins are hidden for it alone
  // (mitcad#3997): hidden, as its row's eye shows it.
  if (feature != nullptr && feature->type == QStringLiteral("joint_origin") &&
      !m_snapshot.folderShown(feature->component, DocumentSnapshot::Folder::Origins)) {
    target.hiddenOriginsOf = feature->component;
    target.visible = false;
  }
  return target;
}

QVector<BrowserController::VisibilityTarget> BrowserController::visibilityTargets(const Selection& items) const {
  QVector<VisibilityTarget> targets;
  QSet<QString> seen;
  const auto add = [&targets, &seen](VisibilityTarget target) {
    const QString key = QStringLiteral("%1|%2").arg(static_cast<int>(target.kind)).arg(target.id);
    if (!target.id.isEmpty() && !seen.contains(key)) {
      seen.insert(key);
      targets.append(std::move(target));
    }
  };
  for (const SelectionItem& item : items) {
    const SelectKind kind = item.kind;
    if (kind == SelectKind::Face || kind == SelectKind::Edge || kind == SelectKind::Vertex ||
        kind == SelectKind::Body) {
      // The body, in the occurrence picked (its row there); its light bulb
      // is the body's in every occurrence.
      if (m_snapshot.bodies.contains(item.owner)) {
        VisibilityTarget target = bodyTarget(item.owner);
        target.item.occurrence = item.occurrence;
        add(std::move(target));
      }
    } else if (kind == SelectKind::Component) {
      // An occurrence; the root (no path) is everything and has no light bulb.
      if (!item.occurrence.isEmpty() && occurrence(item.occurrence) != nullptr) {
        add(occurrenceTarget(item.occurrence));
      }
    } else if (kind == SelectKind::Sketch || kind == SelectKind::Profile || kind == SelectKind::SketchCurve ||
               kind == SelectKind::SketchPoint) {
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
      if (feature != nullptr && feature->isAnySketch()) {
        VisibilityTarget target = featureTarget(item.owner);
        target.item.kind = SelectKind::Sketch;
        target.item.occurrence = item.occurrence;
        add(std::move(target));
      }
    } else if (kConstructionGeometry.testFlag(kind)) {
      // A construction plane, axis or point, or a joint origin; the
      // origin's (xy, x, origin) are no features and follow the Origin
      // folder's light bulb.
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
      // A joint origin (a mount frame) is picked as a plane (mitcad#7679).
      if (feature != nullptr && (feature->isConstruction() || feature->type == QStringLiteral("joint_origin"))) {
        VisibilityTarget target = featureTarget(item.owner);
        target.item.kind = kind;
        target.item.occurrence = item.occurrence;
        add(std::move(target));
      }
    } else if (kind == SelectKind::Feature) {
      // The history's entry of one that is drawn by itself (mitcad#8158).
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
      if (feature != nullptr && (feature->isAnySketch() || feature->isConstruction() ||
                                 feature->type == QStringLiteral("joint_origin"))) {
        VisibilityTarget target = featureTarget(item.owner);
        target.item.kind = feature->isAnySketch() ? SelectKind::Sketch : kind;
        target.item.occurrence = item.occurrence;
        add(std::move(target));
      }
    }
  }
  return targets;
}

bool BrowserController::setTargetsVisible(const QVector<VisibilityTarget>& targets, bool show, const QString& label,
                                          QStringList* changed) {
  const bool one = targets.size() == 1;
  QJsonArray commands;
  QStringList names;
  QStringList kept;
  for (const VisibilityTarget& target : targets) {
    if (!one && !target.condition.isEmpty()) {
      kept << target.name;
      continue;
    }
    if (!one && target.visible == show) {
      continue; // already so
    }
    appendTargetCommands(target, show, commands);
    names << target.name;
  }
  if (!kept.isEmpty()) {
    keptByConditions(label, QString(), kept);
  }
  if (commands.isEmpty()) {
    return false;
  }
  if (!m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : label)) {
    return false;
  }
  if (one && !targets.first().condition.isEmpty()) {
    conditionRemoved(targets.first().name);
  }
  if (changed != nullptr) {
    *changed = names;
  }
  return true;
}

QJsonObject BrowserController::targetCommand(const VisibilityTarget& target, bool show) {
  switch (target.kind) {
  case VisibilityTarget::Kind::Body:
    return browserCommand("set_body_visible", {{QStringLiteral("uid"), target.id}, {QStringLiteral("visible"), show}});
  case VisibilityTarget::Kind::Occurrence:
    return browserCommand("set_occurrence_visible", {{QStringLiteral("occurrence"), target.id}, {QStringLiteral("visible"), show}});
  case VisibilityTarget::Kind::Feature:
    break;
  }
  return browserCommand("set_feature_visible", {{QStringLiteral("uid"), target.id}, {QStringLiteral("visible"), show}});
}

void BrowserController::appendTargetCommands(const VisibilityTarget& target, bool show, QJsonArray& commands) const {
  if (show && !target.hiddenOriginsOf.isEmpty()) {
    // Its component's origins, once for all the joint origins of it.
    const QJsonObject origins = originsCommand(target.hiddenOriginsOf, true);
    if (!commands.contains(origins)) {
      commands.append(origins);
    }
    if (m_snapshot.isShown(target.id)) {
      return; // its own light bulb is on
    }
  }
  commands.append(targetCommand(target, show));
}

QJsonObject BrowserController::originsCommand(const QString& component, bool show) {
  return browserCommand("set_folder_visible", {{QStringLiteral("component"), component},
                                               {QStringLiteral("folder"), QStringLiteral("origins")},
                                               {QStringLiteral("visible"), show}});
}

void BrowserController::setOriginsShown(const QString& component, bool show) {
  if (canChange(true) && m_host.runVisibilityCommands(QJsonArray{originsCommand(component, show)}, QString())) {
    qDebug().noquote() << QStringLiteral("%1 Origins of %2")
                              .arg(show ? QStringLiteral("Show") : QStringLiteral("Hide"),
                                   m_snapshot.componentName(component));
  }
}

QStringList BrowserController::hideableJointOrigins(const Selection& items) const {
  QStringList origins;
  for (const VisibilityTarget& target : visibilityTargets(items)) {
    const DocumentSnapshot::Feature* feature =
        target.kind == VisibilityTarget::Kind::Feature ? m_snapshot.feature(target.id) : nullptr;
    if (target.visible && feature != nullptr && feature->type == QStringLiteral("joint_origin")) {
      origins << target.id;
    }
  }
  return origins;
}

QString BrowserController::originsComponent(const Selection& items) const {
  QString component;
  for (const QString& uid : hideableJointOrigins(items)) {
    const QString& of = m_snapshot.feature(uid)->component;
    if (!component.isEmpty() && component != of) {
      return QString();
    }
    component = of;
  }
  return component;
}

void BrowserController::hideJointOrigins(const Selection& items) {
  QVector<VisibilityTarget> targets;
  for (const QString& uid : hideableJointOrigins(items)) {
    targets.append(featureTarget(uid));
  }
  QStringList names;
  if (!targets.isEmpty() && setTargetsVisible(targets, false, tr("Hide Joint Origins"), &names)) {
    qDebug().noquote() << QStringLiteral("Hid joint origin %1").arg(names.join(QStringLiteral(", ")));
  }
}

void BrowserController::toggleSetVisibility(const BrowserNode& set) {
  const QVector<BrowserNode> rows = m_browser->setEyeRows(set.uid);
  if (rows.isEmpty()) {
    return; // no eye: nothing of the set has a light bulb
  }
  if (rows.size() == 1) {
    // As its own row's eye: Isolate, the hidden occurrences above it, its
    // Show When condition.
    toggleVisibility(rows.first());
    return;
  }
  // The set's eye is on while every row's is (BrowserPanel::applySetEyes).
  const bool show = !std::all_of(rows.begin(), rows.end(), &BrowserPanel::eyeShown);
  QJsonArray commands;
  QStringList names;
  QStringList kept;
  setEyeCommands(rows, show, commands, names, kept);
  const QString label = (show ? tr("Show %1") : tr("Hide %1")).arg(set.name);
  if (!kept.isEmpty()) {
    keptByConditions(label, QString(), kept);
  }
  if (commands.isEmpty()) {
    return;
  }
  // One undo step for them all (a single change is the model's own step).
  if (!m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : label)) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Visibility %1: %2 %3")
                            .arg(set.path, show ? QStringLiteral("shown") : QStringLiteral("hidden"),
                                 names.join(QStringLiteral(", ")));
}

void BrowserController::setEyeCommands(const QVector<BrowserNode>& rows, bool show, QJsonArray& commands,
                                       QStringList& names, QStringList& kept, Selection* joining) const {
  QSet<QString> occurrencesShown; // each occurrence's command once
  Selection isolation = joining != nullptr ? *joining : m_snapshot.isolation;
  bool joins = false;
  for (const BrowserNode& row : rows) {
    if (BrowserPanel::eyeShown(row) == show) {
      continue; // already so
    }
    const VisibilityTarget target = row.type == BrowserNode::Type::Body        ? bodyTarget(row.uid)
                                    : row.type == BrowserNode::Type::Component ? occurrenceTarget(row.occurrence)
                                                                               : featureTarget(row.uid);
    if (target.visible != show) {
      // Its light bulb; of several, one that follows Show When is left
      // to it (mitcad#863).
      if (!target.condition.isEmpty()) {
        kept << target.name;
        continue;
      }
      if (target.kind != VisibilityTarget::Kind::Occurrence || !occurrencesShown.contains(target.id)) {
        appendTargetCommands(target, show, commands);
        if (target.kind == VisibilityTarget::Kind::Occurrence) {
          occurrencesShown.insert(target.id);
        }
      }
    }
    names << target.name;
    if (!show) {
      continue;
    }
    // Shown by its light bulb and hidden with an occurrence above it
    // (mitcad#1995): those occurrences are shown, as its eye does.
    if (target.visible) {
      for (const QString& path : row.hiddenParents) {
        if (!occurrencesShown.contains(path)) {
          occurrencesShown.insert(path);
          commands.append(
              browserCommand("set_occurrence_visible", {{QStringLiteral("occurrence"), path}, {QStringLiteral("visible"), true}}));
        }
      }
    }
    // Left out by Isolate (mitcad#1700): it joins the isolation.
    if (row.isolatedOut && !m_snapshot.isolation.isEmpty()) {
      for (const SelectionItem& item : isolationWith(row)) {
        if (!isolation.contains(item)) {
          isolation << item;
          joins = true;
        }
      }
    }
  }
  if (joins && joining != nullptr) {
    *joining = isolation;
  } else if (joins) {
    commands.append(isolationCommand(isolation));
  }
}

bool BrowserController::swipeRowCommands(const BrowserNode& node, bool show, QJsonArray& commands, QString& label,
                                         Selection* joining) {
  // A selection set's eye (mitcad#3263): its rows' light bulbs.
  if (node.type == BrowserNode::Type::SelectionSet) {
    QStringList names;
    QStringList kept;
    setEyeCommands(m_browser->setEyeRows(node.uid), show, commands, names, kept, joining);
    label = (show ? tr("Show %1") : tr("Hide %1")).arg(node.name);
    return !commands.isEmpty() || (joining != nullptr && *joining != m_snapshot.isolation);
  }
  // A joint origin of a component whose origins are hidden for it alone
  // (mitcad#3997): shown with them, as its eye does.
  if (show && node.type == BrowserNode::Type::Datum && node.featureType == QStringLiteral("joint_origin") &&
      !m_snapshot.folderShown(node.component, DocumentSnapshot::Folder::Origins)) {
    commands.append(originsCommand(node.component, true));
    return true;
  }
  if (!eyeCommands(node, show, commands, label)) {
    return false;
  }
  // Hidden by its light bulb and left out by Isolate (mitcad#1700): shown
  // and added to the isolation, as its eye does.
  if (show && node.isolatedOut && !m_snapshot.isolation.isEmpty() && !commands.isEmpty()) {
    if (joining != nullptr) {
      for (const SelectionItem& item : isolationWith(node)) {
        if (!joining->contains(item)) {
          joining->append(item);
        }
      }
    } else {
      commands.append(isolationCommand(isolationWith(node)));
    }
  }
  return !commands.isEmpty();
}

QJsonObject BrowserController::swipeIsolationCommand(const Selection& items) { return isolationCommand(items); }

// The rows with an eye among what is selected that no VisibilityTarget stands
// for (mitcad#8158): a joint, an analysis, an image reference, a folder, a
// simulation study, each once.
QVector<BrowserNode> BrowserController::selectedEyeRows(const Selection& items) const {
  QVector<BrowserNode> rows;
  QSet<QString> seen;
  const auto add = [&](const BrowserNode& row) {
    if (!row.isValid() || !row.hasEye || row.unavailable || row.isSetMember()) {
      return;
    }
    const SelectionItem item = row.item();
    if (item.isValid() && !visibilityTargets({item}).isEmpty()) {
      return;
    }
    const QString key = QStringLiteral("%1|%2").arg(static_cast<int>(row.type)).arg(row.path);
    if (!seen.contains(key)) {
      seen.insert(key);
      rows << row;
    }
  };
  for (const SelectionItem& item : items) {
    if (visibilityTargets({item}).isEmpty()) {
      add(m_browser->nodeOfItem(item));
    }
  }
  for (const BrowserNode& row : m_browser->selectedNodes()) {
    add(row);
  }
  return rows;
}

// Hide/Show with rows of selectedEyeRows among the selection: the commands of
// each one's own eye, one undo step for them all.
void BrowserController::toggleEyeRows(const QVector<VisibilityTarget>& targets, const QVector<BrowserNode>& rows) {
  if (targets.isEmpty() && rows.size() == 1) {
    toggleVisibility(rows.first());
    return;
  }
  const bool show = targets.isEmpty() ? !BrowserPanel::eyeShown(rows.first()) : !targets.first().visible;
  const QString label = show ? tr("Show Selection") : tr("Hide Selection");
  QJsonArray commands;
  QStringList names;
  QStringList kept;
  QSet<QString> lathes;
  for (const VisibilityTarget& target : targets) {
    if (!target.condition.isEmpty()) {
      kept << target.name;
    } else if (target.visible != show) {
      appendTargetCommands(target, show, commands);
      names << target.name;
    }
  }
  for (const BrowserNode& row : rows) {
    // A study's results are view state and one study's at a time, and a set's
    // eye is its members': each goes alone.
    if (row.type == BrowserNode::Type::SimulationStudy || row.type == BrowserNode::Type::SelectionSet ||
        BrowserPanel::eyeShown(row) == show || (!visibilityInEveryMode(row) && !canChange(true))) {
      continue;
    }
    // A lathe's points profiles are one value of their setup: its first one.
    if (row.type == BrowserNode::Type::CamPointsProfile) {
      if (lathes.contains(row.camSetup)) {
        continue;
      }
      lathes.insert(row.camSetup);
    }
    QString own;
    if (eyeCommands(row, show, commands, own)) {
      names << row.name;
    }
  }
  if (!kept.isEmpty()) {
    keptByConditions(label, QString(), kept);
  }
  if (!commands.isEmpty() && m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : label)) {
    qDebug().noquote() << QStringLiteral("Hide/Show %1: %2")
                              .arg(show ? QStringLiteral("shown") : QStringLiteral("hidden"),
                                   names.join(QStringLiteral(", ")));
  }
}

bool BrowserController::toggleItemsVisibility(const Selection& items) {
  const QVector<VisibilityTarget> targets = visibilityTargets(items);
  if (const QVector<BrowserNode> rows = selectedEyeRows(items); !rows.isEmpty()) {
    toggleEyeRows(targets, rows);
    m_browser->selectAgain(rows);
    return true;
  }
  if (targets.isEmpty()) {
    return false;
  }
  if (targets.size() == 1) {
    // As its row's eye: Isolate, the hidden occurrences above it, Show When.
    const BrowserNode row = m_browser->nodeOfItem(targets.first().item);
    if (row.isValid() && row.hasEye) {
      toggleVisibility(row);
      return true;
    }
  }
  // A mixed selection follows the first item.
  const bool show = !targets.first().visible;
  const auto all = [&targets](VisibilityTarget::Kind kind) {
    return std::all_of(targets.begin(), targets.end(),
                       [kind](const VisibilityTarget& target) { return target.kind == kind; });
  };
  QString label;
  if (all(VisibilityTarget::Kind::Body)) {
    label = show ? tr("Show Bodies") : tr("Hide Bodies");
  } else if (all(VisibilityTarget::Kind::Occurrence)) {
    label = show ? tr("Show Components") : tr("Hide Components");
  } else {
    label = show ? tr("Show Selection") : tr("Hide Selection");
  }
  QStringList names;
  if (setTargetsVisible(targets, show, label, &names)) {
    qDebug().noquote() << QStringLiteral("Hide/Show %1: %2")
                              .arg(show ? QStringLiteral("shown") : QStringLiteral("hidden"),
                                   names.join(QStringLiteral(", ")));
  }
  return true;
}

void BrowserController::rowVisibility(const BrowserNode& node) {
  // One of several rows selected: Hide/Show on the items of all of them,
  // this row's first (mitcad#2356); else this row's eye, as before.
  const QVector<BrowserNode> selected = m_browser->selectedNodes();
  const SelectionItem own = node.item();
  if (own.isValid() && selected.size() > 1 && rowSelected(selected, node) && !visibilityTargets({own}).isEmpty()) {
    Selection items{own};
    for (const BrowserNode& row : selected) {
      const SelectionItem item = row.item();
      if (item.isValid()) {
        items << item;
      }
    }
    if (visibilityTargets(items).size() > 1) {
      toggleItemsVisibility(items);
      return;
    }
  }
  toggleVisibility(node);
}

bool BrowserController::offersTransparent(const Selection& items) {
  return !transparentTargets(items).isEmpty();
}

bool BrowserController::allTransparent(const Selection& items) const {
  const TransparentTargets targets = transparentTargets(items);
  if (targets.isEmpty()) {
    return false;
  }
  for (const QString& uid : targets.bodies) {
    if (!m_snapshot.bodies.value(uid).transparent) {
      return false;
    }
  }
  for (const QString& path : targets.occurrences) {
    const DocumentSnapshot::Occurrence* found = occurrence(path);
    if (found == nullptr || !found->transparent) {
      return false;
    }
  }
  return true;
}

void BrowserController::setTransparent(const Selection& items, bool transparent) {
  const TransparentTargets targets = transparentTargets(items);
  // Those already so are left out: one undo step for what changes.
  QJsonArray commands;
  QStringList names;
  for (const QString& uid : targets.bodies) {
    if (m_snapshot.bodies.value(uid).transparent == transparent) {
      continue;
    }
    commands.append(
        browserCommand("set_body_transparent", {{QStringLiteral("uid"), uid}, {QStringLiteral("transparent"), transparent}}));
    names << m_host.model().bodyName(uid);
  }
  for (const QString& path : targets.occurrences) {
    const DocumentSnapshot::Occurrence* found = occurrence(path);
    if (found != nullptr && found->transparent == transparent) {
      continue;
    }
    commands.append(browserCommand("set_occurrence_transparent",
                        {{QStringLiteral("occurrence"), path}, {QStringLiteral("transparent"), transparent}}));
    names << (found != nullptr ? found->name : path);
  }
  if (commands.isEmpty()) {
    return;
  }
  const QString label = transparent ? tr("Make Transparent") : tr("Make Opaque");
  if (m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : label)) {
    qDebug().noquote() << QStringLiteral("%1: %2")
                              .arg(transparent ? QStringLiteral("Transparent") : QStringLiteral("Opaque"),
                                   names.join(QStringLiteral(", ")));
  }
}

bool BrowserController::toggleTransparent(const Selection& items) {
  // As Hide/Show, only the bodies and occurrences the design has now.
  Selection present;
  for (const SelectionItem& item : items) {
    const bool there = item.kind == SelectKind::Component ? occurrence(item.occurrence) != nullptr
                                                          : m_snapshot.bodies.contains(item.owner);
    if (there) {
      present << item;
    }
  }
  if (!offersTransparent(present)) {
    return false;
  }
  setTransparent(present, !allTransparent(present));
  return true;
}

bool BrowserController::offersScreenSize(const QString& uid) const {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  return feature != nullptr && !m_host.designReadOnly() &&
         (feature->type == QStringLiteral("construction_plane") || feature->type == QStringLiteral("construction_axis"));
}

bool BrowserController::datumScreenSized(const QString& uid) const {
  try {
    return m_host.model()
        .queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
        .value(QStringLiteral("screen_size"))
        .toBool();
  } catch (const std::exception&) {
    return false; // gone from the model
  }
}

void BrowserController::setDatumScreenSize(const QString& uid, bool on) {
  // One undo step ("Keep Screen Size Plane1", "Model Size Plane1"); the
  // view draws it anew from the model's answer.
  if (!m_host.runModelCommand(
          browserCommand("set_datum_screen_size", {{QStringLiteral("uid"), uid}, {QStringLiteral("on"), on}}))) {
    return;
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  qDebug().noquote() << QStringLiteral("Keep Screen Size of %1: %2")
                            .arg(feature != nullptr ? feature->name : uid, on ? QStringLiteral("on") : QStringLiteral("off"));
}

QString BrowserController::datumResetBlocked(const QString& uid) const {
  try {
    const QJsonObject feature = m_host.model().queryObject(
        {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
    if (feature.contains(QStringLiteral("display_size")) || feature.contains(QStringLiteral("display_offset"))) {
      return QString();
    }
  } catch (const std::exception&) {
    // Gone from the model: nothing to reset.
  }
  return tr("It is drawn at its automatic size and position already.");
}

void BrowserController::resetDatumDrawing(const QString& uid) {
  // One undo step ("Reset Size and Position Plane1"); the view draws it
  // fitted to what it is made from again.
  if (!m_host.runModelCommand(browserCommand("set_datum_display_size", {{QStringLiteral("uid"), uid},
                                                                       {QStringLiteral("size"), QJsonValue::Null},
                                                                       {QStringLiteral("offset"), QJsonValue::Null}}))) {
    return;
  }
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  qDebug().noquote() << QStringLiteral("Size and position of %1 reset").arg(feature != nullptr ? feature->name : uid);
}

bool BrowserController::allSelectable(const Selection& items) const {
  const SelectableTargets targets = selectableTargets(items);
  if (targets.isEmpty()) {
    return false;
  }
  for (const auto& [uid, path] : targets.bodies) {
    if (DocumentSnapshot::unselectableHas(m_snapshot.unselectable, uid, path)) {
      return false;
    }
  }
  // A component's: anything inside its occurrence left out unchecks it
  // (mitcad#5140), not only its own entry.
  for (const QString& path : targets.occurrences) {
    if (DocumentSnapshot::unselectableInside(m_snapshot.unselectable, path)) {
      return false;
    }
  }
  return true;
}

void BrowserController::setSelectable(const Selection& items, bool selectable) {
  const SelectableTargets targets = selectableTargets(items);
  // Those already so are left out: one undo step for what changes. Each is
  // the model's set_selectable of a body row or a component row.
  QJsonArray commands;
  QStringList names;
  // A body inside an occurrence that is turned on as well (mitcad#5140) is
  // cleared by that occurrence's command.
  const auto insideTarget = [&targets](const QString& path) {
    return !path.isEmpty() &&
           std::any_of(targets.occurrences.begin(), targets.occurrences.end(), [&path](const QString& outer) {
             return path == outer || path.startsWith(outer + QLatin1Char('/'));
           });
  };
  for (const auto& [uid, path] : targets.bodies) {
    if (DocumentSnapshot::unselectableHas(m_snapshot.unselectable, uid, path) != selectable) {
      continue;
    }
    if (selectable && insideTarget(path)) {
      continue;
    }
    commands.append(browserCommand("set_selectable", {{QStringLiteral("body"), uid},
                                           {QStringLiteral("occurrence"), path},
                                           {QStringLiteral("selectable"), selectable}}));
    names << m_host.model().bodyName(uid);
  }
  // A component on (mitcad#5140): the model clears its own entry and every
  // one inside it, so it runs while anything inside is out, and not for an
  // occurrence inside another one of the targets, which clears it already.
  // Off adds its own entry alone.
  for (const QString& path : targets.occurrences) {
    if (selectable) {
      const bool nested = std::any_of(targets.occurrences.begin(), targets.occurrences.end(),
                                      [&path](const QString& outer) {
                                        return path.startsWith(outer + QLatin1Char('/'));
                                      });
      if (nested || !DocumentSnapshot::unselectableInside(m_snapshot.unselectable, path)) {
        continue;
      }
    } else if (DocumentSnapshot::unselectableOccurrence(m_snapshot.unselectable, path)) {
      continue;
    }
    commands.append(browserCommand("set_selectable", {{QStringLiteral("occurrence"), path},
                                           {QStringLiteral("selectable"), selectable}}));
    const DocumentSnapshot::Occurrence* found = occurrence(path);
    names << (found != nullptr ? found->name : path);
  }
  if (commands.isEmpty()) {
    return;
  }
  const QString label = selectable ? tr("Make Selectable") : tr("Make Unselectable");
  if (m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : label)) {
    qDebug().noquote() << QStringLiteral("%1: %2")
                              .arg(selectable ? QStringLiteral("Selectable") : QStringLiteral("Unselectable"),
                                   names.join(QStringLiteral(", ")));
  }
}

// The selection card's Component row (mitcad#4355): the placed components
// of a selection, each once, in its order.
namespace {
QStringList selectedOccurrences(const Selection& items) {
  QStringList paths;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Component && !item.occurrence.isEmpty() && !paths.contains(item.occurrence)) {
      paths << item.occurrence;
    }
  }
  return paths;
}
} // namespace

bool BrowserController::allGrounded(const Selection& items) const {
  const QStringList paths = selectedOccurrences(items);
  return !paths.isEmpty() && std::all_of(paths.begin(), paths.end(), [this](const QString& path) {
    const DocumentSnapshot::Occurrence* placed = occurrence(path);
    return placed != nullptr && placed->grounded;
  });
}

void BrowserController::groundOccurrences(const Selection& items, bool grounded) {
  if (!canChange()) {
    return;
  }
  // Those already so are left out: one undo step for what changes, each
  // the row's ground_occurrence.
  QJsonArray commands;
  QStringList names;
  for (const QString& path : selectedOccurrences(items)) {
    const DocumentSnapshot::Occurrence* placed = occurrence(path);
    if (placed == nullptr || placed->grounded == grounded) {
      continue;
    }
    commands.append(browserCommand("ground_occurrence",
                        {{QStringLiteral("occurrence"), path}, {QStringLiteral("grounded"), grounded}}));
    names << placed->name;
  }
  if (commands.isEmpty()) {
    return;
  }
  const auto count = static_cast<int>(commands.size());
  const bool done =
      count == 1 ? m_host.runModelCommand(commands.first().toObject())
                 : m_host.runModelCommands(commands, grounded ? tr("Ground %n Component(s)", nullptr, count)
                                                              : tr("Unground %n Component(s)", nullptr, count));
  if (done) {
    // "Ground Base:1, Lid:1", as a row's "Ground Base:1".
    qDebug().noquote() << QStringLiteral("%1 %2").arg(grounded ? QStringLiteral("Ground") : QStringLiteral("Unground"),
                                                      names.join(QStringLiteral(", ")));
  }
}

QMenu* BrowserController::componentMaterialMenu(QWidget* owner, const Selection& items) {
  QStringList components;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Component && !item.owner.isEmpty() && !components.contains(item.owner)) {
      components << item.owner;
    }
  }
  // One component, placed once or more: its row's Material ▸.
  if (components.size() == 1) {
    // The card shows it with popup and deletes it as it hides: its picks
    // run after it has closed (mitcad#4398).
    QMenu* menu = materialMenu(owner, {}, components.first());
    queueMaterialPicks(menu);
    return menu;
  }
  // Several: the bodies each owns, as each row's Material ▸ assigns them
  // (asked about once for all of them, mitcad#4398). A linked one whose
  // material the Assembly policy sets in its linked design (mitcad#3365)
  // is left out, as its own Material ▸ changes nothing here.
  QStringList bodies;
  ComponentsMaterial several;
  for (const QString& component : std::as_const(components)) {
    const MaterialTargets targets = materialTargetsOf({}, component);
    if (targets.routesToSource()) {
      several.linked << component;
      continue;
    }
    several.components << component;
    for (const QString& uid : targets.uids()) {
      if (!bodies.contains(uid)) {
        bodies << uid;
      }
    }
  }
  qDebug().noquote() << QStringLiteral("Material for %1 components: bodies %2")
                            .arg(components.size())
                            .arg(bodies.join(QStringLiteral(", ")));
  if (!several.linked.isEmpty()) {
    QStringList names;
    for (const QString& uid : std::as_const(several.linked)) {
      names << m_snapshot.componentName(uid);
    }
    qDebug().noquote() << QStringLiteral("Material for %1 components: set in the linked design: %2")
                              .arg(components.size())
                              .arg(names.join(QStringLiteral(", ")));
  }
  QMenu* menu = materialMenu(owner, bodies, QString(), false, several);
  queueMaterialPicks(menu);
  return menu;
}

void BrowserController::deleteBodies(const Selection& items) {
  const QStringList bodies = hideableBodies(items);
  if (bodies.isEmpty() || !canChange()) {
    return;
  }
  QStringList names;
  for (const QString& body : bodies) {
    names << m_host.model().bodyName(body);
  }
  // Named so also as one step (mitcad#1287): "Delete Body2", not the model's "Add RemoveBody1".
  if (m_host.runNamedModelCommands(QJsonArray{deleteSet("cmd", "delete_set", {}, {}, bodies)},
                                   bodies.size() == 1 ? tr("Delete %1").arg(names.first()) : tr("Delete Bodies"))) {
    qDebug().noquote() << QStringLiteral("Deleted body %1").arg(names.join(QStringLiteral(", ")));
  }
}

void BrowserController::deleteOccurrences(const Selection& items) {
  const QStringList occurrences = hideableOccurrences(items);
  if (occurrences.isEmpty() || !canChange()) {
    return;
  }
  // What goes with each the model decides (mitcad#7845): a Build part goes
  // as a member (mitcad#1820), the own component of a frame along sketch
  // lines as the whole frame (mitcad#5893), one inside another selected with
  // that one.
  QStringList names;
  for (const QString& path : occurrences) {
    const DocumentSnapshot::Occurrence* found = occurrence(path);
    names << (found != nullptr ? found->name : path);
  }
  try {
    const QJsonObject plan = m_host.model().queryObject(deleteSet("query", "delete_set_plan", {}, occurrences, {}));
    const QJsonArray kept = plan.value(QStringLiteral("keep")).toArray();
    if (!kept.isEmpty() && plan.value(QStringLiteral("delete")).toArray().isEmpty()) {
      showNothingDeleted(kept, false);
      return;
    }
    logDeletedMembers(plan);
  } catch (const std::exception& e) {
    m_host.showStatus(mitcad::modelMessage(e.what()), NoticeLevel::Error);
    return;
  }
  if (m_host.runNamedModelCommands(QJsonArray{deleteSet("cmd", "delete_set", {}, occurrences, {})},
                                   occurrences.size() == 1 ? tr("Delete %1").arg(names.first())
                                                           : tr("Delete Components"))) {
    qDebug().noquote() << QStringLiteral("Deleted component %1").arg(names.join(QStringLiteral(", ")));
  }
}

bool BrowserController::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_findButton &&
      (event->type() == QEvent::Show || event->type() == QEvent::Resize || event->type() == QEvent::Move)) {
    TestSync::singleShot(0, this, [this] { logFindButton(); });
  }
  return QObject::eventFilter(watched, event);
}

void BrowserController::logFindButton() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_findButton == nullptr || !m_findButton->isVisible() || m_window == nullptr) {
    return;
  }
  const QPoint origin = m_window->window()->mapToGlobal(QPoint(0, 0));
  const QPoint global = m_findButton->mapToGlobal(m_findButton->rect().center()) - origin;
  const QString line = QStringLiteral("Find in Design button at %1,%2").arg(global.x()).arg(global.y());
  if (line != m_loggedFindButton) {
    m_loggedFindButton = line;
    qDebug().noquote() << line;
  }
}

void BrowserController::openFind() {
  if (!m_find) {
    m_find = new FindDialog(m_window);
    markDesignWindow(m_find, QStringLiteral("find"));
    // The window's buttons act on the model, which rebuilds the rows: queued,
    // and after a job that computes the model.
    const auto later = [this](void (BrowserController::*action)()) {
      return [this, action] {
        if (!m_host.modelBusy()) {
          (this->*action)();
        } else {
          m_host.whenIdle(this, [this, action] { (this->*action)(); });
        }
      };
    };
    connect(m_find, &FindDialog::showRequested, this, later(&BrowserController::findShow), Qt::QueuedConnection);
    connect(m_find, &FindDialog::hideRequested, this, later(&BrowserController::findHide), Qt::QueuedConnection);
    connect(m_find, &FindDialog::appearanceRequested, this, later(&BrowserController::findAppearance),
            Qt::QueuedConnection);
    connect(m_find, &FindDialog::selectRequested, this, later(&BrowserController::findSelect), Qt::QueuedConnection);
    connect(m_find, &FindDialog::selectionPicked, this, later(&BrowserController::findPicked), Qt::QueuedConnection);
    connect(m_find, &FindDialog::revealRequested, this, later(&BrowserController::findReveal), Qt::QueuedConnection);
    // Property values (mitcad#496): the model's search.
    m_find->setPropertySearch([this](const QString& text, QString* error) -> std::optional<QSet<QString>> {
      try {
        const QJsonObject answer =
            m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_search")},
                                        {QStringLiteral("text"), text}});
        QSet<QString> owners;
        for (const QJsonValue& match : answer.value(QStringLiteral("matches")).toArray()) {
          owners.insert(match.toObject().value(QStringLiteral("owner")).toString());
        }
        return owners;
      } catch (const std::exception& e) {
        *error = mitcad::modelMessage(e.what());
        return std::nullopt;
      }
    });
  }
  m_find->setSnapshot(m_snapshot);
  showDialog(m_find);
  if (!m_find->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_find->raise();
    m_find->activateWindow();
  }
  m_find->focusSearch();
  qDebug().noquote() << "Find in Design opened";
}

Selection BrowserController::findItems(const QVector<FindResult>& results) {
  Selection items;
  for (const FindResult& result : results) {
    SelectionItem item;
    item.kind = result.kind == FindResult::Kind::Body ? SelectKind::Body : SelectKind::Component;
    item.owner = result.uid;
    item.occurrence = result.occurrence;
    items.append(item);
  }
  return items;
}

namespace {
QString countedKinds(int bodies, int components) {
  QStringList parts;
  if (bodies > 0) {
    parts << (bodies == 1 ? QStringLiteral("1 body") : QStringLiteral("%1 bodies").arg(bodies));
  }
  if (components > 0) {
    parts << (components == 1 ? QStringLiteral("1 component") : QStringLiteral("%1 components").arg(components));
  }
  return parts.join(QStringLiteral(", "));
}
} // namespace

void BrowserController::findVisibility(bool show) {
  if (!m_find) {
    return;
  }
  // The bodies by uid and the components by occurrence, each once: the same
  // commands as the light bulbs, in one undo step. Those with a Show When
  // condition follow it (mitcad#863): Show and Hide of the found items are
  // a bulk change.
  QStringList bodies;
  QStringList occurrences;
  QStringList seen;
  QStringList kept;
  QJsonArray commands;
  for (const FindResult& result : m_find->targets()) {
    if (result.kind == FindResult::Kind::Body) {
      if (!seen.contains(result.uid)) {
        seen << result.uid;
        const DocumentSnapshot::Body body = m_snapshot.bodies.value(result.uid);
        if (!body.visibleWhen.isEmpty()) {
          kept << (body.name.isEmpty() ? result.uid : body.name);
          continue;
        }
        bodies << result.uid;
        commands.append(
            browserCommand("set_body_visible", {{QStringLiteral("uid"), result.uid}, {QStringLiteral("visible"), show}}));
      }
    } else if (!seen.contains(result.occurrence)) {
      seen << result.occurrence;
      const DocumentSnapshot::Occurrence* found = occurrence(result.occurrence);
      if (found != nullptr && !found->visibleWhen.isEmpty()) {
        kept << found->name;
        continue;
      }
      occurrences << result.occurrence;
      commands.append(browserCommand("set_occurrence_visible",
                          {{QStringLiteral("occurrence"), result.occurrence}, {QStringLiteral("visible"), show}}));
    }
  }
  if ((commands.isEmpty() && kept.isEmpty()) || !canChange(true)) {
    return;
  }
  if (!kept.isEmpty()) {
    keptByConditions(show ? tr("Show Found Items") : tr("Hide Found Items"), QString(), kept);
  }
  if (commands.isEmpty()) {
    return;
  }
  const QString counts = countedKinds(static_cast<int>(bodies.size()), static_cast<int>(occurrences.size()));
  if (m_host.runVisibilityCommands(commands, show ? tr("Show Found Items") : tr("Hide Found Items"))) {
    qDebug().noquote() << QStringLiteral("Find in Design: %1 %2").arg(show ? QStringLiteral("showed") : QStringLiteral("hid"), counts);
  }
}

void BrowserController::findShow() { findVisibility(true); }

void BrowserController::findHide() { findVisibility(false); }

void BrowserController::findAppearance() {
  if (!m_find) {
    return;
  }
  // The bodies of the results; of a component, the bodies of its definition.
  Selection targets;
  QStringList uids;
  const auto add = [&targets, &uids](const QString& uid) {
    if (!uids.contains(uid)) {
      uids << uid;
      targets.append(SelectionItem{SelectKind::Body, uid, QString(), QString()});
    }
  };
  for (const FindResult& result : m_find->targets()) {
    if (result.kind == FindResult::Kind::Body) {
      add(result.uid);
    } else if (const DocumentSnapshot::Component* component = m_snapshot.component(result.component)) {
      for (const QString& uid : component->bodies) {
        add(uid);
      }
    }
  }
  if (targets.isEmpty()) {
    m_host.showStatus(tr("The results have no bodies to give an appearance."), NoticeLevel::Information);
    return;
  }
  qDebug().noquote() << QStringLiteral("Find in Design: appearance for %1").arg(countedKinds(static_cast<int>(uids.size()), 0));
  openAppearances(targets);
}

void BrowserController::findSelect() {
  if (!m_find || !m_host.canChangeModel()) {
    return;
  }
  const QVector<FindResult> targets = m_find->targets();
  int bodies = 0;
  for (const FindResult& result : targets) {
    bodies += result.kind == FindResult::Kind::Body ? 1 : 0;
  }
  pick(findItems(targets), QStringList());
  qDebug().noquote() << QStringLiteral("Find in Design: selected %1")
                            .arg(countedKinds(bodies, static_cast<int>(targets.size()) - bodies));
}

void BrowserController::findPicked() {
  // Selecting rows selects them in the view and the browser; not while a
  // command or a sketch takes the picks.
  if (!m_find || !m_host.canChangeModel()) {
    return;
  }
  pick(findItems(m_find->selected()), QStringList());
}

void BrowserController::findReveal() {
  FindResult result;
  if (m_find && m_find->current(&result)) {
    findInBrowser(findItems({result}).first());
  }
}

void BrowserController::openParameters(bool activate) {
  if (!m_parameters) {
    m_parameters = new ParametersDialog(m_host, m_window);
    markDesignWindow(m_parameters, QStringLiteral("parameters"));
    m_parameters->setDesignCue(m_designName, m_designTag, m_designTagOverride);
    setParameterNavigation();
  }
  if (!activate) {
    showWithoutActivating(m_parameters, showDialog);
  } else {
    showDialog(m_parameters);
    if (!m_parameters->testAttribute(Qt::WA_DontShowOnScreen)) {
      m_parameters->raise();
      m_parameters->activateWindow();
    }
  }
  qDebug().noquote() << "Parameters dialog opened";
  m_parameters->refresh();
}

ParametersDialog* BrowserController::parametersDialog() const { return m_parameters.data(); }

bool BrowserController::parametersOpen() const { return m_parameters && m_parameters->isVisible(); }

void BrowserController::setDesignCue(const QString& design, int tag, const QColor& override) {
  m_designName = design;
  m_designTag = tag;
  m_designTagOverride = override;
  if (m_parameters) {
    m_parameters->setDesignCue(design, tag, override);
  }
}

void BrowserController::setParameterNavigation() {
  if (!m_parameters) {
    return;
  }
  // A body's or an occurrence's own row: the item placed by the path.
  const auto itemOf = [](const ModelPlace& place) {
    SelectionItem item{place.kind == ModelPlace::Kind::Body ? SelectKind::Body : SelectKind::Component, place.uid,
                       QString(), QString()};
    item.occurrence = place.occurrence;
    return item;
  };
  ParametersDialog::Navigation navigation;
  navigation.inBrowser = [this, itemOf](const ModelPlace& place) {
    switch (place.kind) {
    case ModelPlace::Kind::Sketch:
    case ModelPlace::Kind::Feature:
      return m_browser->hasFeatureRows(place.uid, place.occurrence);
    case ModelPlace::Kind::Component:
      if (place.occurrence.isEmpty()) {
        return false; // placed nowhere: no row
      }
      return m_browser->nodeOfItem(itemOf(place)).isValid();
    case ModelPlace::Kind::Body:
      break;
    }
    return m_browser->nodeOfItem(itemOf(place)).isValid();
  };
  navigation.findInBrowser = [this, itemOf](const ModelPlace& place) {
    const bool found = place.kind == ModelPlace::Kind::Sketch || place.kind == ModelPlace::Kind::Feature
                           ? m_browser->revealFeatureAt(place.uid, place.occurrence)
                           : m_browser->revealItem(itemOf(place));
    if (found) {
      qDebug().noquote() << QStringLiteral("Found %1 in the browser from the parameters (%2)")
                                .arg(place.name, place.occurrence.isEmpty() ? QStringLiteral("root") : place.occurrence);
    } else {
      m_host.showStatus(tr("%1 has nothing in the browser.").arg(place.name), NoticeLevel::Information);
    }
  };
  navigation.inTimeline = [this](const ModelPlace& place) {
    if (place.kind == ModelPlace::Kind::Component) {
      return !place.uid.isEmpty();
    }
    return !place.feature.isEmpty() && m_snapshot.feature(place.feature) != nullptr;
  };
  navigation.findInTimeline = [this](const ModelPlace& place) {
    if (place.kind == ModelPlace::Kind::Component) {
      // Its features, by the timeline's filter (Show in Timeline Only).
      m_timeline->setFilter(place.uid, m_timeline->filterSubcomponents());
      qDebug().noquote() << QStringLiteral("Timeline filtered to %1 from the parameters").arg(place.name);
      return;
    }
    findInTimeline(place.feature);
  };
  m_parameters->setNavigation(std::move(navigation));
}

void BrowserController::openConfigurations() {
  if (!m_configurations) {
    m_configurations = new ConfigurationsDialog(m_host, m_window);
    markDesignWindow(m_configurations, QStringLiteral("configurations"));
    // The Bindings tab's Edit… and Select in Browser (mitcad#862).
    BindingActions actions;
    actions.edit = [this](const BindingEntry& entry) { editBinding(entry); };
    actions.select = [this](const BindingEntry& entry) { selectBinding(entry); };
    m_configurations->setBindingActions(actions);
  }
  showDialog(m_configurations);
  if (!m_configurations->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_configurations->raise();
    m_configurations->activateWindow();
  }
  qDebug().noquote() << "Configurations window opened";
  m_configurations->refresh();
}

ConfigurationsDialog* BrowserController::configurationsDialog() const { return m_configurations.data(); }

// Bindings at a glance (mitcad#862).

void BrowserController::browserBindings(const BrowserNode& node, const QRect& anchor, bool pinned) {
  BindingItem item;
  switch (node.type) {
  case BrowserNode::Type::Body:
    item.kind = BindingItem::Kind::Body;
    item.uid = node.uid;
    break;
  case BrowserNode::Type::Feature:
  case BrowserNode::Type::Sketch:
  case BrowserNode::Type::Datum:
    item.kind = BindingItem::Kind::Feature;
    item.uid = node.uid;
    break;
  case BrowserNode::Type::Component:
    if (!node.occurrence.isEmpty()) {
      item.kind = BindingItem::Kind::Occurrence;
      item.uid = node.occurrence.section(QLatin1Char('/'), -1);
      item.path = node.occurrence;
    }
    break;
  default:
    break;
  }
  showBindingsCard(item, anchor, pinned);
}

void BrowserController::timelineBindings(const QString& uid, const QRect& anchor, bool pinned) {
  showBindingsCard({BindingItem::Kind::Feature, uid, QString()}, anchor, pinned);
}

void BrowserController::showBindingsCard(const BindingItem& item, const QRect& anchor, bool pinned) {
  if (!item.isValid()) {
    return;
  }
  if (!m_bindingsCard) {
    BindingsCard::Actions actions;
    actions.edit = [this](const BindingEntry& entry) { editBinding(entry); };
    actions.showAll = [this] { showAllBindings(); };
    m_bindingsCard = new BindingsCard(m_host.model(), actions, m_window);
  }
  m_bindingsCard->showFor(item, anchor, pinned);
}

// ---------------------------------------------------------------------------
// A Build mount's timeline cell (mitcad#4578)

void BrowserController::showMountList(const QString& joint, const QRect& anchor) {
  QJsonObject mount;
  for (const QJsonValue& value : m_snapshot.buildMounts) {
    if (value.toObject().value(QStringLiteral("joint")).toString() == joint) {
      mount = value.toObject();
    }
  }
  if (mount.isEmpty()) {
    return;
  }
  if (!m_mountCard) {
    MountCard::Actions actions;
    actions.hover = [this](const MountCard::Row* row) { hoverMountRow(row); };
    actions.edit = [this](const MountCard::Row& row) { editMountItem(row); };
    actions.items = [this](const MountCard::Row& row) {
      return mountItems(m_snapshot, mountOfComponent(m_snapshot, row.mount), true);
    };
    actions.menu = [this](const MountCard::Row& row, const QPoint& at) {
      featureMenu(row.mountJoint, at, BrowserNode(), row.mount);
    };
    m_mountCard = new MountCard(actions, m_window);
  }
  // A folded operation's cell (mitcad#7328): a tree of its mounts.
  if (const QStringList mounts = m_timeline->mountCellMounts(joint); mounts.size() > 1) {
    const MountOperation operation = mountOperation(m_snapshot, mounts.first());
    const QHash<QString, QString> names = firstOccurrenceNames(m_snapshot);
    const int count = static_cast<int>(mounts.size());
    QVector<MountCard::Row> rows;
    for (const QString& component : mounts) {
      rows.append(mountRow(m_snapshot, mountOfComponent(m_snapshot, component), names.value(component)));
    }
    m_mountCard->showTree(joint, mountCellText(operation.name, count),
                          QStringLiteral("Mount %1").arg(mountCellLogName(operation.name, count)), rows, anchor);
    return;
  }
  const QString name = mount.value(QStringLiteral("name")).toString();
  m_mountCard->showFor(joint, isPipingCell(mount) ? pipingCellText(name) : mountCellText(name, 1),
                       mountItems(m_snapshot, mount, false), anchor);
}

void BrowserController::hoverMounts(const QStringList& components) {
  QStringList paths;
  for (const QString& component : components) {
    if (const QString path = m_snapshot.firstOccurrence(component); !path.isEmpty()) {
      paths << path;
    }
  }
  if (paths.isEmpty()) {
    showDependencyBodies(); // the Dependencies window's, else none
    return;
  }
  m_host.previewOccurrences(paths);
}

void BrowserController::hoverMountItem(const QString& component, int item) {
  const QVector<MountItem> items = mountItems(m_snapshot, mountOfComponent(m_snapshot, component), true);
  hoverMountRow(item >= 0 && item < items.size() ? &items[item] : nullptr);
}

void BrowserController::clickMountItem(const QString& component, int item) {
  const QVector<MountItem> items = mountItems(m_snapshot, mountOfComponent(m_snapshot, component), true);
  if (item < 0 || item >= items.size()) {
    return;
  }
  // After the click has returned: the edit may ask in a dialog.
  const MountItem chosen = items[item];
  qDebug().noquote() << QStringLiteral("History mount item %1 clicked").arg(chosen.logText());
  TestSync::singleShot(0, this, [this, chosen] { editMountItem(chosen); });
}

void BrowserController::openMountSetMenu(const QString& key, const QPoint& at) {
  const MountOperation operation = mountOperation(m_snapshot, key);
  if (!operation.isValid()) {
    return;
  }
  Menu menu(m_host, this, m_window, QStringLiteral("timeline menu"));
  // A Count set is edited as one; the others' mounts each on its own.
  if (operation.edited()) {
    const QString joint = mountOfComponent(m_snapshot, key).value(QStringLiteral("joint")).toString();
    menu.add(QStringLiteral("edit"), tr("Edit Feature"), [this, joint] { m_host.editFeature(joint); });
  }
  const bool open = m_timeline->isMountSetOpen(key);
  menu.add(QStringLiteral("folder"), open ? tr("Fold the Mounts") : tr("Show Each Mount"),
           [this, key, open] { m_timeline->setMountSetOpen(key, !open); });
  const bool stale = std::any_of(operation.mounts.begin(), operation.mounts.end(),
                                 [this](const QString& mount) { return m_snapshot.staleMounts.contains(mount); });
  if (stale) {
    menu.add(QStringLiteral("build-mount"), tr("Bring the Holes Along"),
             [this, key, name = operation.name] { bringHolesAlong(key, name, true); });
  }
  menu.addWithTip(QStringLiteral("build-mount"), separateMountsText(), [this, key] { separateMounts(key, true); },
                  separateMountsTip());
  menu.add(QStringLiteral("delete"), tr("Delete"), [this, key] { removeMounts(key, true); });
  menu.exec(at);
}

QString BrowserController::takeMountOutText() { return tr("Take Out of Set"); }

QString BrowserController::separateMountsText() { return tr("Separate into Features"); }

QString BrowserController::separateMountsTip() {
  return tr("The joint, points, holes and fasteners become features, each edited on its own");
}

bool BrowserController::isMounted(const QString& component) const {
  return !mountOfComponent(m_snapshot, component).isEmpty();
}

bool BrowserController::isMountedInSet(const QString& component) const {
  return mountOperation(m_snapshot, component).isValid();
}

// What a mount taken out of its set, or separated from it, leaves of a
// Count set whose spacing is no longer even without it; empty when the set
// stays as it is.
QString BrowserController::brokenSpacingText(const QString& component) const {
  const QJsonObject mount = mountOfComponent(m_snapshot, component);
  if (!mount.value(QStringLiteral("breaks_spacing")).toBool()) {
    return QString();
  }
  return tr("%1 is between the first and the last of an evenly spaced set. Without it the others keep their "
            "places and stay together, but they are no longer edited as one with Count and Spacing: each has its "
            "own place.")
      .arg(mount.value(QStringLiteral("name")).toString());
}

bool BrowserController::askAboutMounts(const QString& title, const QString& question, const QString& details) {
  QMessageBox box(QMessageBox::Warning, title, question, QMessageBox::Cancel, m_window);
  box.setInformativeText(details);
  QPushButton* go = box.addButton(tr("Continue"), QMessageBox::AcceptRole);
  box.setDefaultButton(go);
  prepareModal(&box);
  execDialog(&box);
  return box.clickedButton() == go;
}

void BrowserController::takeMountOut(const QString& component) {
  if (!canChange()) {
    return;
  }
  const QString name = m_snapshot.componentName(component);
  // Only where the others lose their even spacing is there something to
  // tell before (mitcad#7328).
  if (const QString broken = brokenSpacingText(component); !broken.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Take %1 out of its set: the spacing breaks?").arg(name);
    if (!askAboutMounts(tr("Take Out of Set"), tr("Take %1 out of its set?").arg(name),
                        broken + QStringLiteral("\n\n") + tr("Undo puts it back."))) {
      qDebug().noquote() << QStringLiteral("Take %1 out of its set cancelled").arg(name);
      return;
    }
  }
  if (!m_host.runModelCommand(browserCommand("build_mount_take_out", {{QStringLiteral("component"), component}}))) {
    qDebug().noquote() << QStringLiteral("Take %1 out of its set refused: %2").arg(name, logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  qDebug().noquote() << QStringLiteral("Took %1 out of its set").arg(name);
}

void BrowserController::separateMounts(const QString& component, bool whole) {
  if (!canChange()) {
    return;
  }
  const MountOperation operation = mountOperation(m_snapshot, component);
  const bool all = whole && operation.isValid();
  const int count = all ? static_cast<int>(operation.mounts.size()) : 1;
  const QString name = all ? operation.name : m_snapshot.componentName(component);
  const QString logName = mountCellLogName(name, count);
  QString details =
      all ? tr("The mounts become separate features: their joints, points, holes and fasteners stay as they are, but "
               "Mount Component no longer edits them, and a change is then made to each of them on its own.")
          : tr("The mount becomes separate features: its joint, points, holes and fasteners stay as they are, but "
               "Mount Component no longer edits them, and a change is then made to each of them on its own.");
  if (const QString broken = all ? QString() : brokenSpacingText(component); !broken.isEmpty()) {
    details += QStringLiteral("\n\n") + broken;
  }
  details += QStringLiteral("\n\n") + tr("They cannot be put together again but by Undo.");
  qDebug().noquote() << QStringLiteral("Separate the mount of %1 into features?").arg(logName);
  if (!askAboutMounts(tr("Separate into Features"),
                      all ? tr("Separate the %n mount(s) of %1 into features?", nullptr, count).arg(name)
                          : tr("Separate the mount of %1 into features?").arg(name),
                      details)) {
    qDebug().noquote() << QStringLiteral("Separate the mount of %1 cancelled").arg(logName);
    return;
  }
  if (!m_host.runModelCommand(browserCommand("build_mount_dissolve", {{QStringLiteral("component"), component},
                                                                      {QStringLiteral("set"), all}}))) {
    qDebug().noquote() << QStringLiteral("Separate the mount of %1 refused: %2")
                              .arg(logName, logname::text(m_host.lastError()));
    m_host.showStatus(mitcad::modelMessage(m_host.lastError()), NoticeLevel::Warning);
    return;
  }
  qDebug().noquote() << QStringLiteral("Separated the mount of %1 into features").arg(logName);
}

bool BrowserController::removeMounts(const QString& component, bool whole) {
  if (!canChange()) {
    return false;
  }
  const MountOperation operation = mountOperation(m_snapshot, component);
  const bool all = whole && operation.isValid();
  const QString name = all ? mountCellLogName(operation.name, static_cast<int>(operation.mounts.size()))
                           : m_snapshot.componentName(component);
  if (!m_host.runModelCommand(browserCommand(
          "build_mount_remove", {{QStringLiteral("component"), component}, {QStringLiteral("set"), all}}))) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Removed the mount of %1").arg(name);
  return true;
}

void BrowserController::mountHoverLeft() {
  if (m_mountCard) {
    m_mountCard->cellLeft();
  }
}

void BrowserController::hoverMountRow(const MountCard::Row* row) {
  if (row == nullptr) {
    showDependencyHighlight(); // the Dependencies window's, else none
    return;
  }
  m_timeline->previewFeatures(row->features);
  if (!row->occurrence.isEmpty()) {
    m_host.previewBodies(row->occurrence, QString(), row->occurrence);
  } else {
    m_host.previewBodies(QString(), QString(), QString());
  }
}

void BrowserController::editMountItem(const MountCard::Row& row) {
  hoverMountRow(nullptr);
  // Every row of a piping component's: the component in the Piping panel.
  if (isPipingCell(mountOfComponent(m_snapshot, row.mount))) {
    editFeature(row.mountJoint);
    return;
  }
  // The component's row, and a mount's in an operation's tree
  // (mitcad#7328): the mount, as the cell's click.
  if (row.kind == MountCard::Row::Kind::Component || row.kind == MountCard::Row::Kind::Mount) {
    qDebug().noquote() << QStringLiteral("Mount list: edit the mount of %1").arg(row.mountName);
    m_host.editFeature(row.mountJoint);
    return;
  }
  // A setup frame or a copy's feature (mitcad#4578) is not the mount's
  // own: a mount edit does not write over it, so it is edited directly,
  // the mount kept.
  if (row.kind == MountCard::Row::Kind::Setup || row.kind == MountCard::Row::Kind::ComponentFeature) {
    if (!canChange()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Mount list: edit %1 of %2, the mount kept").arg(row.logText(), row.mountName);
    m_host.editFeature(row.uid);
    return;
  }
  if (!canChange()) {
    return;
  }
  // The item's name, after the row's word for what it is ("Hole: Hole 2").
  const QString named = row.text.section(QStringLiteral(": "), 1);
  const QString item = named.isEmpty() ? row.text : named;
  // Every time (mitcad#4578): editing one item on its own ends the mount
  // as Mount Component's.
  qDebug().noquote() << QStringLiteral("Edit %1 on its own: dissolve the mount of %2?").arg(item, row.mountName);
  QString details =
      tr("%1 is part of the mount of %2. Editing it on its own turns the mount into separate features: the joint, "
         "the points, the holes and the fasteners stay as they are, but Mount Component no longer edits them, "
         "and a change to the mount is then made to each of them on its own.\n\n"
         "Undo takes back the edit and the separation together.")
          .arg(item, row.mountName);
  // Of an operation's mounts only this one (mitcad#7328).
  if (const QString broken = brokenSpacingText(row.mount); !broken.isEmpty()) {
    details += QStringLiteral("\n\n") + broken;
  } else if (isMountedInSet(row.mount)) {
    details += QStringLiteral("\n\n") + tr("The other mounts of its set stay as they are.");
  }
  if (!askAboutMounts(tr("Edit on Its Own"), tr("Edit %1 on its own?").arg(item), details)) {
    qDebug().noquote() << QStringLiteral("Edit %1 on its own cancelled").arg(item);
    return;
  }
  m_host.beforeCountedSteps();
  const int depth = undoDepth();
  QJsonObject result;
  if (!m_host.runModelCommand(browserCommand("build_mount_dissolve", {{QStringLiteral("component"), row.mount},
                                                                      {QStringLiteral("set"), false}}),
                              &result)) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Mount of %1 dissolved; editing %2").arg(row.mountName, item);
  const QString uid = row.uid;
  const QString mountName = row.mountName;
  m_host.editFeatureThen(uid, [this, depth, item, mountName](bool committed) {
    if (committed && undoDepth() > depth + 1) {
      // One undo step for both, named as the edit's own.
      QString label;
      try {
        label = m_host.model()
                    .queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                    .value(QStringLiteral("undo"))
                    .toString();
      } catch (const std::exception&) {
        label.clear();
      }
      if (label.isEmpty()) {
        label = QStringLiteral("Edit %1").arg(item);
      }
      m_host.runModelCommand(browserCommand("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}));
      qDebug().noquote() << QStringLiteral("Edited %1 on its own: one undo step with the dissolve").arg(item);
      return;
    }
    if (!committed && undoDepth() == depth + 1) {
      // Nothing edited: the mount comes back as it was.
      undoSteps(depth).rollBack();
      qDebug().noquote() << QStringLiteral("Edit of %1 cancelled: the mount of %2 is back").arg(item, mountName);
      return;
    }
    // The edit changed nothing to merge with: the dissolve is an undo
    // step of its own, said so.
    if (committed) {
      m_host.showStatus(tr("The mount of %1 is now separate features: Undo takes that back as a step of its own.")
                            .arg(mountName),
                        NoticeLevel::Information);
    }
    qDebug().noquote() << QStringLiteral("Edited %1 on its own").arg(item);
  });
}

void BrowserController::editBinding(const BindingEntry& entry) {
  switch (entry.kind) {
  case BindingEntry::Kind::Appearance:
    openAppearances({SelectionItem{SelectKind::Body, entry.uid, QString(), QString()}});
    break;
  case BindingEntry::Kind::FaceAppearance:
    openAppearances({SelectionItem{SelectKind::Face, entry.uid, entry.face, QString()}});
    break;
  case BindingEntry::Kind::Material:
    openMaterial({entry.uid});
    break;
  case BindingEntry::Kind::Shown:
    showBodyWhen(entry.uid);
    break;
  case BindingEntry::Kind::Suppressed:
    suppressWhen(entry.uid);
    break;
  case BindingEntry::Kind::OccurrenceShown:
    showOccurrenceWhen(entry.path);
    break;
  }
}

void BrowserController::selectBinding(const BindingEntry& entry) {
  switch (entry.kind) {
  case BindingEntry::Kind::Suppressed:
    reveal(entry.uid);
    return;
  case BindingEntry::Kind::OccurrenceShown: {
    const DocumentSnapshot::Occurrence* placed = occurrence(entry.path);
    if (placed != nullptr) {
      SelectionItem item{SelectKind::Component, placed->component, QString(), QString()};
      item.occurrence = entry.path;
      findInBrowser(item);
    }
    return;
  }
  case BindingEntry::Kind::Appearance:
  case BindingEntry::Kind::Material:
  case BindingEntry::Kind::Shown:
  case BindingEntry::Kind::FaceAppearance: {
    // A body of a component: its first placement's row.
    SelectionItem item{SelectKind::Body, entry.uid, QString(), QString()};
    item.occurrence = m_snapshot.firstOccurrence(m_snapshot.bodies.value(entry.uid).component);
    findInBrowser(item);
    return;
  }
  }
}

void BrowserController::showAllBindings() {
  openConfigurations();
  if (m_configurations) {
    m_configurations->showBindings();
  }
}

void BrowserController::openAppearances(const Selection& targets) {
  if (!targets.isEmpty()) {
    // Assigning is the Appearance tool's (mitcad#1059): it starts with the
    // targets picked.
    QStringList named;
    for (const SelectionItem& item : targets) {
      named << (item.kind == SelectKind::Face ? QStringLiteral("%1 %2").arg(item.owner, item.name) : item.owner);
    }
    qDebug().noquote() << QStringLiteral("Appearance tool for %1").arg(named.join(QStringLiteral(", ")));
    m_host.startCommand(QStringLiteral("solid.appearance"), targets, nullptr);
    return;
  }
  if (!m_appearances) {
    m_appearances = new AppearanceDialog(m_host, m_window);
    markDesignWindow(m_appearances, QStringLiteral("appearances"));
  }
  showDialog(m_appearances);
  if (!m_appearances->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_appearances->raise();
    m_appearances->activateWindow();
  }
  qDebug().noquote() << "Appearances dialog opened";
  m_appearances->refresh();
}

void BrowserController::openPropertySets(const PropertyTarget& target) {
  if (!m_propertySets) {
    m_propertySets = new PropertySetsDialog(m_host, m_window);
    markDesignWindow(m_propertySets, QStringLiteral("property sets"));
    // Material… of the print settings' Filament row (mitcad#655): the
    // Materials window on the target's material, to edit it; assigning
    // another is the Material tool's (mitcad#1059).
    m_propertySets->openMaterial = [this](const QStringList& bodies, const QString& component) {
      openMaterialsOf(bodies, component);
    };
    // Edit… beside a Printer or Process profile.
    m_propertySets->openProfile = [this](const QString& kind, const QString& key) { openProfiles(kind, key); };
    m_propertySets->openOwnSettings = [this](const QString& owner, const QString& name, const QString& occurrence) {
      openOwnSettings(owner, name, occurrence);
    };
  }
  showDialog(m_propertySets);
  if (!m_propertySets->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_propertySets->raise();
    m_propertySets->activateWindow();
  }
  QStringList what;
  for (const QString& part : {target.body, target.occurrence, target.component}) {
    if (!part.isEmpty()) {
      what << part;
    }
  }
  qDebug().noquote() << QStringLiteral("Property Sets opened for %1").arg(what.join(QStringLiteral(", ")));
  m_propertySets->setTarget(target);
}

void BrowserController::openProfiles(const QString& kind, const QString& key) {
  QElapsedTimer timer;
  timer.start();
  // One manager per kind (mitcad#1135): the Printers manager for none.
  const bool processes = kind == QStringLiteral("process");
  bool first = false;
  ProfilesDialog* const manager = showProfilesManager(processes, &first);
  manager->open(key);
  const QString title = processes ? QStringLiteral("Processes") : QStringLiteral("Printers");
  qDebug().noquote() << QStringLiteral("%1 opened%2").arg(title, manager->onDesign() ? QString()
                                                                                      : QStringLiteral(" without a design"));
  qDebug().noquote() << QStringLiteral("%1 timing: total %2 ms%3")
                            .arg(title)
                            .arg(timer.elapsed())
                            .arg(first ? QStringLiteral(", first opening") : QString());
}

void BrowserController::librariesChanged() {
  // The managers read the libraries again; a changed item the design
  // uses is asked about there, as another design's change. Those hidden
  // with the design's tab when they are back (mitcad#6691).
  m_refreshMissed = m_refreshMissed || m_windowsHidden;
  if (m_materials && m_materials->isVisible()) {
    m_materials->refresh();
  }
  ProfilesDialog* const managers[] = {m_printers.data(), m_processes.data()};
  for (ProfilesDialog* manager : managers) {
    if (manager != nullptr && manager->isVisible()) {
      manager->refresh();
    }
  }
  m_host.commandInputsChanged();
}

void BrowserController::openOwnSettings(const QString& owner, const QString& name, const QString& occurrence) {
  if (!m_ownSettings) {
    m_ownSettings = new OwnSettingsDialog(m_host, m_window);
    markDesignWindow(m_ownSettings, QStringLiteral("own settings"));
  }
  showDialog(m_ownSettings);
  if (!m_ownSettings->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_ownSettings->raise();
    m_ownSettings->activateWindow();
  }
  m_ownSettings->setOwner(owner, name, occurrence);
}

void BrowserController::openPlateSettings(const QString& plate, const QString& name) {
  if (!m_ownSettings) {
    m_ownSettings = new OwnSettingsDialog(m_host, m_window);
    markDesignWindow(m_ownSettings, QStringLiteral("own settings"));
  }
  showDialog(m_ownSettings);
  if (!m_ownSettings->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_ownSettings->raise();
    m_ownSettings->activateWindow();
  }
  m_ownSettings->setPlate(plate, name);
}

void BrowserController::openPurgeVolumes(const QStringList& bodies) {
  if (!m_purgeVolumes) {
    m_purgeVolumes = new PurgeVolumesDialog(m_host, m_window);
    markDesignWindow(m_purgeVolumes, QStringLiteral("purge volumes"));
  }
  showDialog(m_purgeVolumes);
  if (!m_purgeVolumes->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_purgeVolumes->raise();
    m_purgeVolumes->activateWindow();
  }
  m_purgeVolumes->setBodies(bodies);
}

void BrowserController::openPolicy(const QString& component, bool presetChecks) {
  if (!canChange()) {
    return;
  }
  PolicyDialog dialog([this](const QJsonObject& query) { return m_host.model().queryObject(query); }, component,
                      m_window, presetChecks);
  prepareModal(&dialog);
  qDebug().noquote() << QStringLiteral("Design Policy dialog opened for %1%2")
                            .arg(m_snapshot.componentName(component),
                                 presetChecks ? QStringLiteral(" from the preset icon") : QString());
  if (execDialog(&dialog) != QDialog::Accepted || !dialog.changed()) {
    qDebug() << "Design Policy dialog closed without a change";
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("set_policy", {{QStringLiteral("component"), component},
                                                {QStringLiteral("policy"), dialog.policy()}}),
                             &result)) {
    const QJsonObject policy = result.value(QStringLiteral("policy")).toObject();
    const QString preset = policy.value(QStringLiteral("preset")).toString();
    qDebug().noquote() << QStringLiteral("Policy of %1 set: %2")
                              .arg(m_snapshot.componentName(component),
                                   preset.isEmpty() ? QStringLiteral("custom") : preset);
  }
}

void BrowserController::openDesignProperties() {
  // Opened in any window (mitcad#1149): the statistics read in a read-only
  // one or while a command is open too; only a change of the summary needs
  // a model that can change.
  const bool editable = m_host.canChangeModel(false);
  DesignPropertiesDialog dialog([this](const QJsonObject& query) { return m_host.model().queryObject(query); },
                                m_host.designTimes(), editable, m_window);
  prepareModal(&dialog);
  qDebug().noquote() << QStringLiteral("Design Properties opened%1: %2")
                            .arg(editable ? QString() : QStringLiteral(" read-only"), dialog.statisticsText());
  qDebug().noquote() << QStringLiteral("Design Properties times: %1").arg(dialog.timesText());
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug() << (editable ? "Design Properties canceled" : "Design Properties closed");
    return;
  }
  const QJsonObject changes = dialog.changes();
  if (changes.isEmpty()) {
    qDebug() << "Design Properties closed without a change";
    return;
  }
  // The window may have turned read-only while the dialog was open.
  if (!canChange()) {
    return;
  }
  QJsonObject request = changes;
  request.insert(QStringLiteral("cmd"), QStringLiteral("set_design_summary"));
  QJsonObject result;
  if (m_host.runModelCommand(request, &result)) {
    // In the dialog's order: "Design Properties set: Title, Author".
    QStringList names;
    if (changes.contains(QStringLiteral("component_name"))) {
      names << QStringLiteral("Component name");
    }
    for (const char* key : {"title", "subject", "author", "keywords", "comments"}) {
      const QString name = QString::fromLatin1(key);
      if (changes.contains(name)) {
        names << name.left(1).toUpper() + name.mid(1);
      }
    }
    qDebug().noquote() << QStringLiteral("Design Properties set: %1").arg(names.join(QStringLiteral(", ")));
  }
}

void BrowserController::openOptimizeDesign() {
  // Its Remove changes the design: only where the model can change.
  if (!canChange()) {
    return;
  }
  OptimizeDesignDialog dialog([this](const QJsonObject& query) { return m_host.model().queryObject(query); },
                              m_window);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || !dialog.anythingUnused()) {
    qDebug() << "Optimize Design canceled";
    return;
  }
  const QJsonArray items = dialog.chosenItems();
  // The window may have turned read-only while the dialog was open.
  if (items.isEmpty() || !canChange()) {
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("remove_unused_resources")},
                              {QStringLiteral("items"), items}},
                             &result)) {
    const int count = static_cast<int>(result.value(QStringLiteral("removed")).toArray().size());
    const QString freed =
        OptimizeDesignDialog::sizeText(static_cast<qint64>(result.value(QStringLiteral("bytes")).toDouble()));
    qInfo().noquote() << QStringLiteral("Optimize Design removed: %1 items, %2").arg(count).arg(freed);
    m_host.showStatus(tr("Removed %n unused item(s), %1 in all.", nullptr, count).arg(freed),
                      NoticeLevel::Information);
  } else {
    qDebug().noquote() << QStringLiteral("Optimize Design refused: %1").arg(logname::text(m_host.lastError()));
  }
}

namespace {

// The occurrences of a component anywhere in the tree, each once
// (mitcad#2691: Edit Options' scope).
void occurrencesOf(const QVector<DocumentSnapshot::Occurrence>& occurrences, const QString& component,
                   QSet<QString>& found) {
  for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
    if (occurrence.component == component) {
      found.insert(occurrence.uid);
    }
    occurrencesOf(occurrence.children, component, found);
  }
}

} // namespace

void BrowserController::editOptions(const QString& component, const QString& name, const QString& occurrence) {
  if (!canChange()) {
    return;
  }
  // A library part's table at its version (mitcad#949): its rows'
  // standards and suppliers' articles for the filters above the choosers,
  // with the suppliers ({id, name, url}) and the component's
  // `supplier_url` for the table of the row's articles (mitcad#979).
  QJsonObject libraryTable;
  try {
    const QJsonArray parts =
        m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("library_parts")}}).value(
            QStringLiteral("parts")).toArray();
    for (const QJsonValue& value : parts) {
      const QJsonObject part = value.toObject();
      const QJsonObject library = part.value(QStringLiteral("library")).toObject();
      if (part.value(QStringLiteral("component")).toString() != component || library.isEmpty()) {
        continue;
      }
      const QJsonObject shown = libraryCommand(componentQuestion(
          library.value(QStringLiteral("url")).toString(), library.value(QStringLiteral("library")).toString(),
          library.value(QStringLiteral("rev")).toString(), library.value(QStringLiteral("component")).toString()));
      for (const QJsonValue& shownComponent : shown.value(QStringLiteral("components")).toArray()) {
        const QJsonObject entry = shownComponent.toObject();
        if (entry.value(QStringLiteral("id")).toString() == library.value(QStringLiteral("component")).toString()) {
          libraryTable = entry.value(QStringLiteral("configurations")).toObject();
          libraryTable.insert(QStringLiteral("standards"), entry.value(QStringLiteral("standards")));
          // The suppliers' sites and the component's product page for the
          // table of the row's articles (mitcad#979).
          QJsonArray suppliers = shown.value(QStringLiteral("manifest"))
                                     .toObject()
                                     .value(QStringLiteral("suppliers"))
                                     .toArray();
          if (suppliers.isEmpty()) {
            suppliers = entry.value(QStringLiteral("suppliers")).toArray();
          }
          libraryTable.insert(QStringLiteral("suppliers"), suppliers);
          const QString page = entry.value(QStringLiteral("supplier_url")).toString();
          libraryTable.insert(QStringLiteral("supplier_url"),
                              page.isEmpty() ? library.value(QStringLiteral("supplier_url")).toString() : page);
        }
      }
    }
  } catch (const std::exception&) {
    // Without the library: no filters.
  }
  // The card (mitcad#2778): its content and preview are the main window's
  // (MainWindowComponentOptions.cpp). A design linked with its components
  // changes its configuration row there (mitcad#2695); a derived part in
  // its edit panel.
  const DocumentSnapshot::Component* def = m_snapshot.component(component);
  // The occurrence it was asked on (its own uid, the path's last, and its
  // name as its Browser row shows it) and how many the component has
  // (mitcad#2691): the scope, and the options kept per occurrence.
  const QString path = occurrence.isEmpty() ? m_snapshot.firstOccurrence(component) : occurrence;
  QSet<QString> occurrences;
  occurrencesOf(m_snapshot.occurrences, component, occurrences);
  m_host.editComponentOptions({{QStringLiteral("component"), component},
                               {QStringLiteral("name"), name},
                               {QStringLiteral("occurrence"), path.section(QLatin1Char('/'), -1)},
                               {QStringLiteral("occurrences"), static_cast<int>(occurrences.size())},
                               {QStringLiteral("shown_name"), browser_variants::shownName(m_snapshot, path)},
                               {QStringLiteral("library_table"), libraryTable},
                               {QStringLiteral("offer_rows"), def != nullptr && def->linkTree}});
}

void BrowserController::openMaterial(const QStringList& bodies, const QString& component) {
  if (!bodies.isEmpty() || !component.isEmpty()) {
    // Assigning is the Material tool's (mitcad#1059): it starts with the
    // bodies, or the component whose default material it sets, picked.
    Selection targets;
    for (const QString& uid : bodies) {
      targets.append(SelectionItem{SelectKind::Body, uid, QString(), QString()});
    }
    if (!component.isEmpty()) {
      SelectionItem item{SelectKind::Component, component, QString(), QString()};
      item.occurrence = m_snapshot.firstOccurrence(component);
      targets.append(item);
    }
    qDebug().noquote() << (component.isEmpty() ? QStringLiteral("Material tool for bodies %1")
                                                     .arg(bodies.join(QStringLiteral(", ")))
                                               : QStringLiteral("Material tool for component %1").arg(component));
    m_host.startCommand(QStringLiteral("solid.material"), targets, nullptr);
    return;
  }
  QElapsedTimer timer;
  timer.start();
  bool first = false;
  MaterialsDialog* const manager = showMaterialsManager(&first);
  manager->open();
  qDebug().noquote() << QStringLiteral("Materials opened%1").arg(manager->onDesign() ? QString()
                                                                                     : QStringLiteral(" without a design"));
  qDebug().noquote() << QStringLiteral("Materials timing: total %1 ms%2")
                            .arg(timer.elapsed())
                            .arg(first ? QStringLiteral(", first opening") : QString());
}

MaterialsDialog* BrowserController::showMaterialsManager(bool* first) {
  *first = !m_materials;
  if (!m_materials) {
    m_materials = new MaterialsDialog(m_host, m_window);
    markDesignWindow(m_materials, QStringLiteral("materials"));
    m_materials->editAppearances = [this] { openAppearances({}); };
    connect(m_materials, &MaterialsDialog::libraryChanged, this, &BrowserController::librariesChanged);
  }
  showDialog(m_materials);
  if (!m_materials->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_materials->raise();
    m_materials->activateWindow();
  }
  return m_materials.data();
}

ProfilesDialog* BrowserController::showProfilesManager(bool processes, bool* first) {
  QPointer<ProfilesDialog>& manager = processes ? m_processes : m_printers;
  *first = !manager;
  if (!manager) {
    manager = new ProfilesDialog(m_host, processes ? QStringLiteral("process") : QStringLiteral("printer"), m_window);
    markDesignWindow(manager, processes ? QStringLiteral("processes") : QStringLiteral("printers"));
    connect(manager, &ProfilesDialog::libraryChanged, this, &BrowserController::librariesChanged);
  }
  showDialog(manager);
  if (!manager->testAttribute(Qt::WA_DontShowOnScreen)) {
    manager->raise();
    manager->activateWindow();
  }
  return manager.data();
}

void BrowserController::openLibrary(const QString& kind, std::function<void()> closed) {
  // My library's group in sight, New and Import into My library first
  // (mitcad#1250); without a design the managers work on the libraries
  // alone (ManagerHosts, mitcad#1135), so no design is needed and none is
  // changed.
  const QString place = QStringLiteral("user");
  bool first = false;
  QString title;
  bool onDesign = true;
  if (kind == QStringLiteral("material")) {
    MaterialsDialog* const manager = showMaterialsManager(&first);
    manager->whenClosed = std::move(closed);
    manager->openPlace(place);
    title = QStringLiteral("Materials");
    onDesign = manager->onDesign();
  } else {
    const bool processes = kind == QStringLiteral("process");
    ProfilesDialog* const manager = showProfilesManager(processes, &first);
    manager->openPlace(place);
    title = processes ? QStringLiteral("Processes") : QStringLiteral("Printers");
    onDesign = manager->onDesign();
  }
  qDebug().noquote() << QStringLiteral("%1 opened%2").arg(title, onDesign ? QString() : QStringLiteral(" without a design"));
  qDebug().noquote() << QStringLiteral("%1 library opened%2").arg(title, first ? QStringLiteral(", first opening")
                                                                               : QString());
}

void BrowserController::editMaterialsOn(const QString& key, std::function<void()> closed) {
  bool first = false;
  MaterialsDialog* const manager = showMaterialsManager(&first);
  manager->whenClosed = std::move(closed);
  manager->open(key);
  qDebug().noquote() << QStringLiteral("Materials opened%1").arg(manager->onDesign() ? QString()
                                                                                     : QStringLiteral(" without a design"));
}

void BrowserController::editAppearancesOn(const QString& id, std::function<void()> closed) {
  openAppearances({});
  if (m_appearances) {
    m_appearances->whenClosed = std::move(closed);
    m_appearances->showAppearance(id);
  }
}

void BrowserController::openMaterialsOf(const QStringList& bodies, const QString& component) {
  openMaterial({});
  if (!component.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Materials opened for component %1").arg(component);
    // The component's own default material, when it has one.
    const QVector<LibraryItem> items =
        queryPlaceItems(m_host.model(), QStringLiteral("material"), m_host.projectFolder());
    for (const LibraryItem& item : items) {
      if (m_materials && item.row.value(QStringLiteral("components")).toArray().contains(component)) {
        m_materials->showItem(item.key());
        return;
      }
    }
    return;
  }
  qDebug().noquote() << QStringLiteral("Materials opened for bodies %1").arg(bodies.join(QStringLiteral(", ")));
  // What each body is made of (its own, else its component's default).
  QStringList ids;
  for (const QString& body : bodies) {
    QString id;
    try {
      id = m_host.model()
               .queryObject({{QStringLiteral("query"), QStringLiteral("body_material")}, {QStringLiteral("body"), body}})
               .value(QStringLiteral("id"))
               .toString();
    } catch (const std::exception&) {
      // Made of nothing known: nothing selected.
    }
    if (!ids.contains(id)) {
      ids << id;
    }
  }
  if (ids.size() != 1 || ids.first().isEmpty() || !m_materials) {
    return;
  }
  // Its row where it lives (mitcad#1135): the design's, else built in.
  const QVector<LibraryItem> items =
      queryPlaceItems(m_host.model(), QStringLiteral("material"), m_host.projectFolder());
  if (const LibraryItem* item = findDesignCopy(items, ids.first())) {
    m_materials->showItem(item->key());
  }
}

void BrowserController::openReorient() {
  if (!canChange()) {
    return;
  }
  // Its previews (mitcad#3715): a refused turn is said in the dialog's
  // details, not left in the message band for a turn never applied; OK puts
  // right an earlier refusal of Reorient Design, as its success would.
  ReorientDialog dialog([this](const QJsonObject& command,
                               QJsonObject* result) { return m_host.runPreviewCommand(command, result); },
                        [this] { return mitcad::modelMessage(m_host.lastError()); }, m_window);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  m_host.commandApplied(dialog.command());
  const QJsonObject result = dialog.result();
  qDebug().noquote() << QStringLiteral("Reorient Design: %1").arg(result.value(QStringLiteral("turn")).toString());
  // Where each body is now, for the log (UI tests read it).
  const auto number = [](double v) {
    const double rounded = std::round(v * 1e6) / 1e6;
    return QString::number(rounded == 0.0 ? 0.0 : rounded, 'g', 12);
  };
  const auto point = [&number](const QJsonValue& value) {
    const QJsonArray p = value.toArray();
    return QStringLiteral("(%1, %2, %3)").arg(number(p.at(0).toDouble()), number(p.at(1).toDouble()),
                                              number(p.at(2).toDouble()));
  };
  QJsonArray instances;
  try {
    instances = m_host.model()
                    .query({{QStringLiteral("query"), QStringLiteral("instances")},
                            {QStringLiteral("properties"), true}})
                    .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Reorient Design: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  for (const QJsonValue& value : instances) {
    const QJsonObject instance = value.toObject();
    const QJsonObject box = instance.value(QStringLiteral("bbox")).toObject();
    if (box.isEmpty()) {
      continue;
    }
    qDebug().noquote() << QStringLiteral("Reorient Design body %1: box %2 - %3")
                              .arg(instance.value(QStringLiteral("name")).toString(),
                                   point(box.value(QStringLiteral("min"))), point(box.value(QStringLiteral("max"))));
  }
}

// Replace Component (mitcad#2640).

void BrowserController::openReplaceComponent(const QString& path) {
  if (!canChange()) {
    return;
  }
  const DocumentSnapshot::Occurrence* placed = path.isEmpty() ? nullptr : occurrence(path);
  if (placed == nullptr) {
    m_host.showStatus(tr("Select the component to replace, in the Browser or the view."), NoticeLevel::Information);
    return;
  }
  // Copied: the snapshot changes while the dialog previews.
  ReplaceComponentSetup setup;
  setup.occurrence = path;
  setup.occurrenceName = placed->name;
  setup.component = placed->name;
  const QString replaced = placed->component;
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid == replaced) {
      setup.component = c.name;
    } else if (!c.uid.isEmpty() && c.uid != QStringLiteral("C0")) {
      setup.components.append({c.uid, c.name});
    }
  }
  setup.occurrences = std::max(1, occurrencesOf(m_snapshot.occurrences, replaced));
  setup.base = m_host.documentFolder();
  const QString start = m_host.projectFolder().isEmpty() ? m_host.documentFolder() : m_host.projectFolder();
  // A design, a STEP or IGES file or a circuit board (mitcad#4113).
  setup.chooseFile = [this, start] {
    return dialogOpenFileName(m_window, tr("Replacement File"), start, ReplaceComponentDialog::fileFilter());
  };
  // A STEP assembly comes in as Import asks (mitcad#4113), without Find
  // Repeated Parts.
  setup.chooseStructure = [this, folder = setup.base](const QString& file) -> std::optional<QString> {
    const QString path = folder.isEmpty() ? QFileInfo(file).absoluteFilePath() : QDir(folder).absoluteFilePath(file);
    bool assembly = false;
    try {
      assembly = m_host.model()
                     .queryObject({{QStringLiteral("query"), QStringLiteral("file_structure")},
                                   {QStringLiteral("path"), path}})
                     .value(QStringLiteral("assembly"))
                     .toBool();
    } catch (const std::exception& e) {
      // The replacement's preview says what is wrong with the file.
      qDebug().noquote() << QStringLiteral("file_structure of %1: %2")
                                .arg(path, logname::text(QString::fromUtf8(e.what())));
    }
    if (!assembly) {
      return QString();
    }
    return askStepStructure(m_window, path, nullptr);
  };
  // A library part from the component browser of Insert from Library, with
  // its size and options chosen there: no card follows (mitcad#6923).
  setup.chooseLibrary = [this] {
    LibraryBrowser browser(LibrarySizes::InWindow, m_window, nullptr, [this](const QJsonObject& query) {
      try {
        return m_host.model().queryObject(query);
      } catch (const std::exception& error) {
        return QJsonObject{{QStringLiteral("error"),
                            QJsonObject{{QStringLiteral("message"), mitcad::modelMessage(error.what())}}}};
      }
    });
    browser.setThreadsPreview(m_host.modeledThreadsPreview()); // mitcad#7715
    prepareModal(&browser);
    if (execDialog(&browser) != QDialog::Accepted || !browser.choice()) {
      return QJsonObject();
    }
    const LibraryChoice choice = *browser.choice();
    QJsonObject library{{QStringLiteral("id"), choice.library},
                        {QStringLiteral("url"), choice.url},
                        {QStringLiteral("rev"), choice.rev},
                        {QStringLiteral("component"), choice.component}};
    if (!choice.config.isEmpty()) {
      library.insert(QStringLiteral("config"), choice.config);
    }
    if (!choice.standard.isEmpty()) {
      library.insert(QStringLiteral("standard"), choice.standard);
    }
    // One part of a design of several parts (mitcad#2947), as Insert from
    // Library passes it.
    if (!choice.part.isEmpty()) {
      library.insert(QStringLiteral("part"), choice.part);
    }
    qDebug().noquote() << QStringLiteral("Replace Component: library part %1/%2 chosen")
                              .arg(choice.library, choice.component);
    QJsonObject chosen{{QStringLiteral("library"), library},
                       {QStringLiteral("link"), choice.link},
                       {QStringLiteral("name"), choice.name.isEmpty() ? choice.component : choice.name}};
    // An open table's options, as Insert from Library passes them
    // (mitcad#2677).
    if (!choice.parameters.isEmpty()) {
      chosen.insert(QStringLiteral("parameters"), choice.parameters);
    }
    if (choice.modeledThreads) {
      chosen.insert(QStringLiteral("modeled_threads"), true); // mitcad#6716
    }
    return chosen;
  };
  const QString before = setup.component;
  const QString replacedAt = setup.occurrence;
  ReplaceComponentDialog dialog([this](const QJsonObject& command,
                                       QJsonObject* result) { return m_host.runModelCommand(command, result); },
                                [this] { return mitcad::modelMessage(m_host.lastError()); }, std::move(setup),
                                m_window);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QJsonObject result = dialog.result();
  // A mounted component's replacement without a mount setup (mitcad#4374):
  // the preview stays while Mount Setup asks for its face and holes, then
  // replaces again with them; its Cancel keeps the old component.
  if (!dialog.pendingToken().isEmpty()) {
    PendingMountReplace pending;
    pending.token = dialog.pendingToken();
    pending.command = dialog.command();
    pending.component = result.value(QStringLiteral("component")).toString();
    pending.name = result.value(QStringLiteral("name")).toString();
    pending.occurrence = replacedAt; // the replacement stands in its place (mitcad#7326)
    setPendingMountReplace(pending);
    qDebug().noquote() << QStringLiteral("Replace Component: %1 needs its mount setup").arg(pending.name);
    m_host.startCommand(QStringLiteral("build.mount_setup"), Selection(), nullptr);
    return;
  }
  const int occurrences = static_cast<int>(result.value(QStringLiteral("occurrences")).toArray().size());
  const int unmatched = result.value(QStringLiteral("unmatched")).toInt();
  qDebug().noquote() << QStringLiteral("Replace Component: %1 replaced by %2 in %3 occurrences, %4 unmatched")
                            .arg(before, result.value(QStringLiteral("name")).toString())
                            .arg(occurrences)
                            .arg(unmatched);
  // The replacement's threads that stay cosmetic too (mitcad#7715).
  const QString kept = keptThreadsText(result);
  QStringList said;
  if (unmatched > 0) {
    said << tr("%n reference(s) on %1 found no match on the replacement: their features are marked "
               "broken until they are given new geometry.",
               "", unmatched)
                .arg(before);
  }
  // A Build profile's replacement (mitcad#7465): another profile stays in
  // the cut list, with what does not fit it any more; anything else leaves
  // it.
  const QJsonValue buildPart = result.value(QStringLiteral("build_part"));
  if (buildPart.isBool() && !buildPart.toBool()) {
    said << tr("%1 is no Build part: it is not in the cut list any more.")
                .arg(result.value(QStringLiteral("name")).toString());
  } else if (buildPart.isBool()) {
    // (The words of the kept threads stand once, after the rest.)
    const QJsonObject others = withoutKeptThreads(result);
    for (const QJsonValue& warning : others.value(QStringLiteral("warnings")).toArray()) {
      said << mitcad::modelMessage(warning.toString()) + QLatin1Char('.');
    }
  }
  if (said.isEmpty() && !kept.isEmpty()) {
    said << tr("Replaced %1 with %2.").arg(before, result.value(QStringLiteral("name")).toString());
  }
  if (!said.isEmpty()) {
    m_host.showStatus(withKeptThreads(said.join(QLatin1Char(' ')), kept), NoticeLevel::Warning);
  }
  if (buildPart.isBool()) {
    qDebug().noquote() << QStringLiteral("Replace Component: %1 %2 the cut list")
                              .arg(result.value(QStringLiteral("name")).toString(),
                                   buildPart.toBool() ? QStringLiteral("stays in") : QStringLiteral("leaves"));
  }
}

// Bindings (mitcad#809).

void BrowserController::setFeaturesSuppressed(const QStringList& uids, bool suppress) {
  if (!canChange()) {
    return;
  }
  // In timeline order, the features whose suppression changes; one whose
  // suppression follows a condition and is as asked keeps its condition.
  const QSet<QString> requested(uids.cbegin(), uids.cend());
  QStringList targets;
  QStringList names;
  QStringList shownNames; // the question's (mitcad#7050)
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (requested.contains(feature.uid) && feature.suppressed != suppress) {
      targets.append(feature.uid);
      names.append(feature.name);
      shownNames.append(feature.shownName());
    }
  }
  if (targets.isEmpty()) {
    return;
  }
  const QString name = names.join(QStringLiteral(", "));
  // Suppressing asks once about the union of the active features that use
  // them (mitcad#2314), as Delete does. One whose suppression follows a
  // condition is left to it, as the model's `dependents` leaves it.
  // Unsuppressing asks nothing: nothing records which dependents a
  // Suppress All took, and Undo takes it back.
  bool withDependents = false;
  QStringList changed = names;
  if (suppress) {
    QSet<QString> users;
    try {
      for (const QString& uid : std::as_const(targets)) {
        const QJsonArray dependents = m_host.model()
                                         .queryObject({{QStringLiteral("query"), QStringLiteral("dependents")},
                                                       {QStringLiteral("uid"), uid}})
                                         .value(QStringLiteral("dependents"))
                                         .toArray();
        for (const QJsonValue& value : dependents) {
          users.insert(value.toObject().value(QStringLiteral("uid")).toString());
        }
      }
    } catch (const std::exception& e) {
      m_host.showStatus(mitcad::modelMessage(e.what()), NoticeLevel::Error);
      return;
    }
    const QSet<QString> targetSet(targets.cbegin(), targets.cend());
    QStringList dependents;
    QStringList shownDependents;
    QStringList all;
    for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
      const bool target = targetSet.contains(feature.uid);
      const bool dependent = !target && users.contains(feature.uid) && !feature.suppressed &&
                             feature.suppressedWhen.isEmpty();
      if (dependent) {
        dependents.append(feature.name);
        shownDependents.append(feature.shownName());
      }
      if (target || dependent) {
        all.append(feature.name);
      }
    }
    if (!dependents.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Suppress %1: also %2?").arg(name, dependents.join(QStringLiteral(", ")));
      QMessageBox box(QMessageBox::Question, tr("Suppress"),
                      names.size() == 1 ? tr("Suppress %1?").arg(shownNames.first())
                                        : tr("Suppress %1 features?").arg(names.size()),
                      QMessageBox::Cancel, m_window);
      box.setInformativeText(
          (names.size() == 1 ? tr("These features use it:\n%1") : tr("These features use them:\n%1"))
              .arg(shownDependents.join(QLatin1Char('\n'))));
      QPushButton* everything = box.addButton(tr("Suppress &All"), QMessageBox::AcceptRole);
      QPushButton* only = box.addButton(names.size() == 1 ? tr("Suppress &Only This") : tr("Suppress &Only These"),
                                        QMessageBox::AcceptRole);
      box.setDefaultButton(everything);
      prepareModal(&box);
      execDialog(&box);
      if (box.clickedButton() == everything) {
        withDependents = true;
        changed = all;
      } else if (box.clickedButton() != only) {
        qDebug().noquote() << QStringLiteral("Suppress %1 cancelled").arg(name);
        return;
      }
    }
  }
  // Suppressed from the last one back, so that no selected feature fails
  // for a moment because one it uses went first (each command recomputes);
  // unsuppressed in timeline order, each after what it uses.
  QStringList ordered = targets;
  if (suppress) {
    std::reverse(ordered.begin(), ordered.end());
  }
  QJsonArray commands;
  for (const QString& uid : std::as_const(ordered)) {
    QJsonObject command = browserCommand("suppress_feature", {{QStringLiteral("uid"), uid}, {QStringLiteral("suppressed"), suppress}});
    if (withDependents) {
      command.insert(QStringLiteral("dependents"), true);
    }
    commands.append(command);
  }
  // One feature's command is its own undo step, by the model's name.
  const QString changedNames = changed.join(QStringLiteral(", "));
  const bool done = commands.size() == 1
                        ? m_host.runModelCommand(commands.first().toObject())
                        : m_host.runModelCommands(commands, (suppress ? tr("Suppress %1") : tr("Unsuppress %1"))
                                                                .arg(changedNames));
  if (done) {
    qDebug().noquote() << QStringLiteral("%1 %2").arg(
        suppress ? QStringLiteral("Suppressed") : QStringLiteral("Unsuppressed"), changedNames);
  }
}

namespace {

// Asks for a condition until the model takes it (mitcad#7370): one it
// refuses is asked again with its text kept and the reason under the field,
// not in the message band. The condition taken (empty: removed); nothing
// after Cancel, without a change or when the computation was canceled.
std::optional<QString> askCondition(DocumentHost& host, ConditionDialog& dialog, const QString& current,
                                    const char* verb, const QString& name,
                                    const std::function<QJsonObject(const QString&)>& commandFor) {
  while (execDialog(&dialog) == QDialog::Accepted) {
    const QString condition = dialog.condition();
    if (condition == current) {
      return std::nullopt;
    }
    const QJsonObject command = commandFor(condition);
    if (host.runPreviewCommand(command)) {
      host.commandApplied(command);
      return condition;
    }
    if (host.lastCancelled()) {
      return std::nullopt;
    }
    qDebug().noquote() << QStringLiteral("%1 When of %2 refused: %3")
                              .arg(QString::fromLatin1(verb), name, logname::text(host.lastError()));
    dialog.setRefusal(modelMessage(host.lastError()));
  }
  return std::nullopt;
}

} // namespace

void BrowserController::suppressWhen(const QString& feature) {
  const DocumentSnapshot::Feature* f = m_snapshot.feature(feature);
  if (f == nullptr || !canChange()) {
    return;
  }
  const QString name = f->name;
  const QString shown = f->shownName(); // mitcad#7050
  const QString current = f->suppressedWhen;
  ConditionDialog dialog(tr("Suppress %1 When").arg(shown),
                         tr("%1 is suppressed while the condition holds (gives a number that is not 0), "
                            "as Color == 'Black' or Length > 1 m. The features after it recompute when it "
                            "changes.")
                             .arg(shown),
                         current, m_window);
  const std::optional<QString> condition =
      askCondition(m_host, dialog, current, "Suppress", name, [feature](const QString& text) {
        return browserCommand("suppress_feature",
                              {{QStringLiteral("uid"), feature}, {QStringLiteral("expression"), text}});
      });
  if (condition) {
    qDebug().noquote() << (condition->isEmpty() ? QStringLiteral("Suppress When of %1 removed").arg(name)
                                                : QStringLiteral("Suppress %1 when %2").arg(name, *condition));
  }
}

void BrowserController::showBodyWhen(const QString& body) {
  if (!canChange()) {
    return;
  }
  const DocumentSnapshot::Body found = m_snapshot.bodies.value(body);
  const QString name = found.name.isEmpty() ? body : found.name;
  const QString current = found.visibleWhen;
  ConditionDialog dialog(tr("Show %1 When").arg(name),
                         tr("%1 is shown while the condition holds (gives a number that is not 0), "
                            "as Color == 'Black' or Length > 1 m.")
                             .arg(name),
                         current, m_window);
  const std::optional<QString> condition =
      askCondition(m_host, dialog, current, "Show", name, [body](const QString& text) {
        return browserCommand("set_body_visible",
                              {{QStringLiteral("uid"), body}, {QStringLiteral("expression"), text}});
      });
  if (condition) {
    qDebug().noquote() << (condition->isEmpty() ? QStringLiteral("Show When of %1 removed").arg(name)
                                                : QStringLiteral("Show %1 when %2").arg(name, *condition));
  }
}

void BrowserController::showOccurrenceWhen(const QString& path) {
  const DocumentSnapshot::Occurrence* found = occurrence(path);
  if (found == nullptr || !canChange()) {
    return;
  }
  const QString uid = found->uid;
  const QString name = found->name;
  const QString current = found->visibleWhen;
  ConditionDialog dialog(tr("Show %1 When").arg(name),
                         tr("%1 and what it contains are shown while the condition holds (gives a number "
                            "that is not 0), as Color == 'Black' or Length > 1 m.")
                             .arg(name),
                         current, m_window);
  const std::optional<QString> condition =
      askCondition(m_host, dialog, current, "Show", name, [uid](const QString& text) {
        return browserCommand("set_occurrence_visible",
                              {{QStringLiteral("occurrence"), uid}, {QStringLiteral("expression"), text}});
      });
  if (condition) {
    qDebug().noquote() << (condition->isEmpty() ? QStringLiteral("Show When of %1 removed").arg(name)
                                                : QStringLiteral("Show %1 when %2").arg(name, *condition));
  }
}

void BrowserController::showAsEnvelope(const QString& occurrence, const QString& name, double current,
                                       bool all) {
  if (!canChange()) {
    return;
  }
  bool accepted = false;
  const QString text = dialogText(m_window, tr("Show as Envelope"), tr("Detail size in mm (empty: automatic):"),
                                  current > 0 ? QString::number(current) : QString(), &accepted)
                           .trimmed();
  if (!accepted) {
    return;
  }
  QJsonObject command = browserCommand("set_link_envelope", {{QStringLiteral("occurrence"), occurrence}});
  if (all) {
    command.insert(QStringLiteral("all"), true);
  }
  if (!text.isEmpty()) {
    bool number = false;
    const double detail = QString(text).replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&number);
    if (!number || !(detail > 0.0)) {
      sheetWarning(m_window, tr("Show as Envelope"), tr("The detail size must be a number of millimeters above 0."));
      return;
    }
    command.insert(QStringLiteral("detail"), detail);
  }
  QJsonObject result;
  if (m_host.runModelCommand(command, &result)) {
    qDebug().noquote() << QStringLiteral("Shown %1%2 as its envelope: detail size %3 mm, %4 body(ies)")
                              .arg(name, all ? QStringLiteral(" and every occurrence of it") : QString())
                              .arg(result.value(QStringLiteral("detail")).toDouble())
                              .arg(result.value(QStringLiteral("bodies")).toArray().size());
  } else {
    qDebug().noquote() << QStringLiteral("Show as Envelope of %1 refused: %2")
                              .arg(name, logname::text(m_host.lastError()));
  }
}

void BrowserController::showInFull(const QString& occurrence, const QString& name) {
  if (!canChange()) {
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(browserCommand("set_link_envelope", {{QStringLiteral("occurrence"), occurrence},
                                                       {QStringLiteral("envelope"), false}}),
                             &result)) {
    qDebug().noquote() << QStringLiteral("Shown %1 in full: %2 body(ies)")
                              .arg(name)
                              .arg(result.value(QStringLiteral("bodies")).toArray().size());
  } else {
    qDebug().noquote() << QStringLiteral("Show in Full of %1 refused: %2").arg(name, logname::text(m_host.lastError()));
  }
}

void BrowserController::timelineEye(const QString& uid) {
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr) {
    return;
  }
  if (feature->isAnySketch() || feature->isConstruction()) {
    // Its own light bulb, as its Browser row's.
    BrowserNode node;
    node.type = feature->isAnySketch() ? BrowserNode::Type::Sketch : BrowserNode::Type::Datum;
    node.uid = uid;
    node.component = feature->component;
    node.featureType = feature->type;
    node.name = feature->name;
    node.path = QStringLiteral("History/%1").arg(feature->name);
    node.visible = m_snapshot.isShown(uid);
    node.hasEye = true;
    toggleVisibility(node);
    return;
  }
  // The bodies it made or last changed: hidden while any is shown.
  const QStringList bodies = m_snapshot.bodiesByFeature().value(uid);
  bool shown = false;
  for (const QString& body : bodies) {
    shown = shown || m_snapshot.bodies.value(body).visible;
  }
  const bool show = !shown;
  QJsonArray commands;
  for (const QString& body : bodies) {
    const DocumentSnapshot::Body state = m_snapshot.bodies.value(body);
    // One that follows Show When is left as it is (mitcad#863).
    if (state.visible != show && state.visibleWhen.isEmpty()) {
      commands.append(browserCommand("set_body_visible", {{QStringLiteral("uid"), body}, {QStringLiteral("visible"), show}}));
    }
  }
  if (commands.isEmpty()) {
    return;
  }
  // Its name kept: the commands' refresh replaces the snapshot `feature`
  // points into (read after it, the freed name crashed
  // ui-timeline-history-list, mitcad#2630, the log named the feature from
  // freed memory, "History/F2", 0.89.0-rc1; on Windows the freed text's length
  // made QString::arg throw std::bad_alloc, mitcad#4110, GitHub
  // mitcad/Mitcad#1430).
  const QString name = feature->name;
  const QString label = (show ? tr("Show %1") : tr("Hide %1")).arg(name);
  if (m_host.runVisibilityCommands(commands, label)) {
    qDebug().noquote() << QStringLiteral("Visibility History/%1: %2")
                              .arg(name, show ? QStringLiteral("shown") : QStringLiteral("hidden"));
  }
}

// ---------------------------------------------------------------------------
// Invert Visibility (mitcad#3857)

QVector<BrowserController::VisibilityTarget> BrowserController::inversionTargets() const {
  QVector<VisibilityTarget> targets;
  const QString active = m_snapshot.activeComponent;
  if (const DocumentSnapshot::Component* component = m_snapshot.component(active)) {
    for (const QString& uid : component->bodies) {
      if (m_snapshot.bodies.contains(uid)) {
        targets.append(bodyTarget(uid));
      }
    }
  }
  // The occurrences placed in the active component: the root's top level,
  // or the children of every occurrence that places it.
  const bool root = m_snapshot.components.isEmpty() || m_snapshot.components.first().uid == active;
  QSet<QString> seen;
  const auto add = [this, &targets, &seen](const DocumentSnapshot::Occurrence& o) {
    if (!o.path.isEmpty() && !seen.contains(o.path)) {
      seen.insert(o.path);
      targets.append(occurrenceTarget(o.path));
    }
  };
  if (root) {
    for (const DocumentSnapshot::Occurrence& o : m_snapshot.occurrences) {
      add(o);
    }
    return targets;
  }
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> visit =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) {
        for (const DocumentSnapshot::Occurrence& o : level) {
          if (o.component == active) {
            for (const DocumentSnapshot::Occurrence& child : o.children) {
              add(child);
            }
          }
          visit(o.children);
        }
      };
  visit(m_snapshot.occurrences);
  return targets;
}

bool BrowserController::inversionStillApplied() const {
  for (const VisibilityTarget& before : m_invertedBefore) {
    bool visible = before.visible;
    if (before.kind == VisibilityTarget::Kind::Body) {
      if (!m_snapshot.bodies.contains(before.id)) {
        continue;
      }
      visible = m_snapshot.bodies.value(before.id).visible;
    } else if (const DocumentSnapshot::Occurrence* found = occurrence(before.id)) {
      visible = found->visible;
    }
    if (visible != before.visible) {
      return true;
    }
  }
  return false;
}

BrowserController::Inversion BrowserController::invertVisibility() {
  const QString during = m_host.activeCommandName();
  const auto logged = [&during](const QString& what, const QStringList& shown, const QStringList& hidden) {
    QStringList parts;
    if (!shown.isEmpty()) {
      parts << QStringLiteral("shown %1").arg(shown.join(QStringLiteral(", ")));
    }
    if (!hidden.isEmpty()) {
      parts << QStringLiteral("hidden %1").arg(hidden.join(QStringLiteral(", ")));
    }
    QString line = QStringLiteral("Visibility %1: %2").arg(what, parts.join(QStringLiteral("; ")));
    if (!during.isEmpty()) {
      line += QStringLiteral(" (during %1)").arg(during);
    }
    qDebug().noquote() << line;
  };
  // The second use: every remembered light bulb back as it was, and the
  // isolation too.
  if (!m_invertedBefore.isEmpty() && inversionStillApplied()) {
    QJsonArray commands;
    QStringList shown;
    QStringList hidden;
    for (const VisibilityTarget& before : m_invertedBefore) {
      VisibilityTarget now;
      if (before.kind == VisibilityTarget::Kind::Body) {
        if (!m_snapshot.bodies.contains(before.id)) {
          continue; // gone meanwhile
        }
        now = bodyTarget(before.id);
      } else {
        if (occurrence(before.id) == nullptr) {
          continue;
        }
        now = occurrenceTarget(before.id);
      }
      if (now.visible == before.visible) {
        continue;
      }
      commands.append(targetCommand(before, before.visible));
      (before.visible ? shown : hidden) << now.name;
    }
    if (!m_invertedIsolation.isEmpty() && m_host.isolation() != m_invertedIsolation) {
      commands.append(isolationCommand(m_invertedIsolation));
    }
    if (!m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : tr("Restore Visibility"))) {
      qDebug().noquote() << "Restore Visibility refused";
      return Inversion::Refused;
    }
    forgetVisibilityInversion();
    logged(QStringLiteral("restored"), shown, hidden);
    return Inversion::Restored;
  }
  // Undone or set back by hand meanwhile: a new inversion.
  forgetVisibilityInversion();
  const QVector<VisibilityTarget> targets = inversionTargets();
  QJsonArray commands;
  QVector<VisibilityTarget> before;
  QStringList shown;
  QStringList hidden;
  QStringList kept;
  for (const VisibilityTarget& target : targets) {
    if (!target.condition.isEmpty()) {
      kept << target.name;
      continue;
    }
    commands.append(targetCommand(target, !target.visible));
    (target.visible ? hidden : shown) << target.name;
    before.append(target);
  }
  const QString label = tr("Invert Visibility");
  if (!kept.isEmpty()) {
    keptByConditions(label, QString(), kept);
  }
  if (commands.isEmpty()) {
    return Inversion::Nothing;
  }
  // What it shows is seen: an isolation ends with it, and comes back with
  // the second use.
  const Selection isolation = m_host.isolation();
  if (!isolation.isEmpty()) {
    commands.append(isolationCommand({}));
  }
  if (!m_host.runVisibilityCommands(commands, commands.size() == 1 ? QString() : label)) {
    qDebug().noquote() << "Invert Visibility refused";
    return Inversion::Refused;
  }
  m_invertedBefore = before;
  m_invertedIsolation = isolation;
  logged(QStringLiteral("inverted"), shown, hidden);
  return Inversion::Inverted;
}

// The operations of its setup selected with an operation's row, else it
// alone (Copy, Generate, Simulate, Post Process on its right-click).
QList<int> BrowserController::camChosenOperations(const BrowserNode& node) const {
  QList<int> operations;
  bool withIt = false;
  for (const BrowserNode& selected : m_browser->selectedNodes()) {
    if (selected.type == BrowserNode::Type::CamOperation && selected.camSetup == node.camSetup) {
      operations.append(selected.uid.toInt());
      withIt = withIt || selected.uid == node.uid;
    }
  }
  return withIt ? operations : QList<int>{node.uid.toInt()};
}

// Ctrl+C and Ctrl+V on a CAM row (C2, user 2026-12-14), as its
// right-click: an operation copies the operations chosen and pastes after
// itself; a setup copies itself and pastes a copied setup as a new one,
// else the copied operations last in it; the CAM folder pastes a setup.
void BrowserController::camClipboardKeyed(const BrowserNode& node, bool paste) {
  switch (node.type) {
  case BrowserNode::Type::CamOperation:
    if (!paste) {
      m_camCopied = camChosenOperations(node);
      m_host.copyCamOperations(m_camCopied);
      qInfo().noquote() << QStringLiteral("CAM operations copied: %1").arg(m_camCopied.size());
    } else if (m_host.hasCamOperationsCopied()) {
      const int index = camIndex(node);
      pasteCamOperations(node.camSetup.toInt(), index + 1);
    }
    break;
  case BrowserNode::Type::CamSetup:
    if (!paste) {
      m_host.copyCamSetup(node.uid.toInt());
      qInfo().noquote() << QStringLiteral("CAM setup copied: %1").arg(node.uid);
    } else if (m_host.hasCamSetupCopied()) {
      if (canChange()) {
        m_host.pasteCamSetup();
      }
    } else if (m_host.hasCamOperationsCopied()) {
      pasteCamOperations(node.uid.toInt(), std::numeric_limits<int>::max());
    }
    break;
  case BrowserNode::Type::CamFolder:
    if (paste && m_host.hasCamSetupCopied() && canChange()) {
      m_host.pasteCamSetup();
    }
    break;
  default:
    break;
  }
}

void BrowserController::pasteCamOperations(int setup, int index) {
  // The host pastes: copies here, or from another open design (C2).
  if (canChange()) {
    m_host.pasteCamOperations(setup, index);
  }
}

} // namespace mitcad
