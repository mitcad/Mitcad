// SPDX-License-Identifier: MIT
#include "WindowManager.hpp"
#include "DocumentFrame.hpp"
#include "MainWindow.hpp"
#include "files/RemoteTask.hpp"
#include "framework/AppSettings.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DesignTags.hpp"
#include "framework/Dialogs.hpp"
#include "framework/DockState.hpp"
#include "framework/InterfaceSize.hpp"
#include "framework/MenuBarReveal.hpp"
#include "framework/MenuSort.hpp"
#include "framework/OpenSteps.hpp"
#include "framework/OpeningDesign.hpp"
#include "framework/SessionEnd.hpp"
#include "framework/ShutdownSteps.hpp"
#include "framework/WaitCursor.hpp"
#include "framework/WindowPlace.hpp"
#include "platform/MacChrome.hpp"
#include "report/ReportCenter.hpp"

#include <QAction>
#include <QApplication>
#include <QEvent>
#include <QFileInfo>
#include <QKeySequence>
#include <QMenu>
#include <QMenuBar>
#include <QScopeGuard>
#include <QScopedValueRollback>
#include <QSettings>
#include <QTimer>
#include <QtLogging>
#include <utility>

namespace mitcad {
namespace {
// What the closed windows left to MitCad Cloud (the edit locks' releases,
// mitcad#6469, the uploads, mitcad#6484, the reports, mitcad#6498) has this
// long to end as MitCad ends, all of it together, the secrets it brings for
// the keychain included (mitcad#6839).
constexpr int kLeftTasksMs = 2000;
QPointer<WindowManager> manager;
QString fileKey(const QString& path) {
  if (path.isEmpty()) return {};
  const QFileInfo info(path);
  QString key = info.canonicalFilePath();
  if (key.isEmpty()) key = info.absoluteFilePath();
#ifdef Q_OS_WIN
  key = key.toCaseFolded();
#endif
  return key;
}
} // namespace

WindowManager::WindowManager(bool nativeUi, QObject* parent) : QObject(parent), m_nativeUi(nativeUi) {
  Q_ASSERT(manager == nullptr);
  manager = this;
  // The application ends with windows open (the system's quit, a test's
  // end): the active window's place is kept for the next start (mitcad#1710).
  if (QCoreApplication::instance() != nullptr) {
    connect(QCoreApplication::instance(), &QCoreApplication::aboutToQuit, this, [this] {
      const shutdown::Step step(QStringLiteral("window manager: the active window's place kept"));
      if (!m_quitting) saveActiveWindowPlace();
      // The saved designs still open keep their own panel arrangements and
      // tab colors as they would closing (mitcad#3634).
      if (!m_nativeUi) {
        for (MainWindow* window : windows()) {
          if (window != nullptr && !window->usesNativeUi()) window->rememberDesignPanelLayout();
        }
      }
      // And their Browser and timeline folds (mitcad#6572).
      for (MainWindow* window : windows()) {
        if (window != nullptr) window->rememberDesignFolds();
      }
    });
  }
}

WindowManager::~WindowManager() {
  // At process shutdown, finish every session before QApplication's teardown.
  // Each window's destruction is a shutdown step (mitcad#2275).
  const auto kept = m_windows;
  const shutdown::Step step(QStringLiteral("window manager: %1 window(s) close").arg(kept.size()));
  m_windows.clear();
  for (const auto& window : kept) {
    if (!window) continue;
    const shutdown::Step windowStep(QStringLiteral("window manager: %1 destroyed").arg(handle(window.data())));
    disconnect(window, nullptr, this, nullptr);
    disconnect(this, nullptr, window, nullptr);
    delete window.data();
  }
  // The designs closed without saving leave no point data (mitcad#3434):
  // at once, as the process ends.
  if (!kept.isEmpty()) {
    const shutdown::Step sweepStep(QStringLiteral("window manager: point data swept"));
    MainWindow::sweepPointData(true);
  }
  // The windows are gone: only now is the network waited for, and not at
  // all while the user's session ends.
  if (const int left = RemoteTask::ownRunning() + RemoteTask::endsHeld(); left > 0) {
    const shutdown::Step tasksStep(QStringLiteral("window manager: %1 remote task(s) end").arg(left));
    RemoteTask::finishOwn(session_end::ending() ? 0 : kLeftTasksMs);
  }
  if (manager == this) manager.clear();
}

WindowManager* WindowManager::instance() { return manager; }

QList<MainWindow*> WindowManager::windows() const {
  QList<MainWindow*> result;
  for (const auto& window : m_windows) if (window) result.append(window.data());
  return result;
}

MainWindow* WindowManager::activeWindow() const {
  return m_active ? m_active.data() : (windows().isEmpty() ? nullptr : windows().last());
}

void WindowManager::setActiveWindow(MainWindow* window) {
  if (window == nullptr || !windows().contains(window)) return;
  // Its floating docks over another design window's in the same place
  // (mitcad#3634): those of the others under them hidden, the rest left.
  // Again when it is activated again: a new window is made active before it
  // shows its floating docks. The designs of other tabs of its window hide
  // theirs with their tabs (MainWindow::setPagePanelsShown).
  if (!m_nativeUi) coverFloatingPanelsBy(window);
  if (m_active == window) return;
  // Only the design in the active window is worked on (mitcad#6378), from
  // the moment its window or tab is chosen.
  if (m_active) m_active->pauseWorkTime();
  m_active = window;
  window->noteWork();
  emit activeWindowChanged(window);
  emit windowsChanged();
}

void WindowManager::coverFloatingPanelsBy(MainWindow* window) {
  window->uncoverFloatingPanels();
  const QList<QRect> frames = window->shownFloatingPanelFrames();
  for (MainWindow* other : windows()) {
    if (other != window && other->window() != window->window()) other->coverFloatingPanels(frames);
  }
}

void WindowManager::coverFloatingPanelsAgain() {
  // As the active window has its floating docks now: a covering one moved
  // away while the covered dock was off leaves its place free (mitcad#4544).
  MainWindow* active = activeWindow();
  if (m_nativeUi || active == nullptr) return;
  coverFloatingPanelsBy(active);
}

MainWindow* WindowManager::createWindow(bool demo, MainWindow* source, bool separate) {
  QPointer<MainWindow> sourceGuard = source;
  auto* window = new MainWindow(demo, nullptr, m_nativeUi);
  if (!m_nativeUi) {
    // Floating chrome has a small layout minimum. Every new document needs
    // the same usable viewport as its source, not that minimum-sized shell.
    // Within the screen at a larger Interface size (mitcad#1495).
    window->resize(sourceGuard ? sourceGuard->window()->size() : startWindowSize());
  }
  window->m_windowManager = this;
  window->setProperty("documentWindowHandle", QStringLiteral("window-%1").arg(m_nextHandle++));
  m_windows.append(window);
  window->installEventFilter(this);
  connect(window, &QWidget::windowTitleChanged, this, &WindowManager::windowsChanged);
  connect(window, &QObject::destroyed, this, [this] {
    m_windows.removeIf([](const auto& entry) { return entry.isNull(); });
    emit windowsChanged();
    // Its design and its autosave are gone: point data of a full import
    // closed without saving goes too (mitcad#3434).
    MainWindow::sweepPointData(false);
  });
  installWindowMenu(window);
  // Its tag color, one no other open design has (mitcad#3634,
  // framework/DesignTags.hpp), before its tab is made.
  if (!m_nativeUi) {
    QList<int> taken;
    for (MainWindow* other : windows()) {
      if (other != window) taken << other->designTag();
    }
    window->setDesignTag(nextDesignTag(taken));
  }
  emit windowAdded(window, sourceGuard, separate);
  // Its size and place (mitcad#1710), once its top-level window is known
  // (a document frame or the window itself).
  if (!m_nativeUi) placeNewWindow(window, sourceGuard);
  // The Docked layout's docks (mitcad#2070), once they all exist and before
  // the Start page hides them: the first window as they were kept at the
  // last quit; another as in the window it opens from, its floating docks
  // floating at their places and those that window's tab hid shown
  // (mitcad#3900).
  // Where a default panel layout is chosen (mitcad#3634), every new window
  // takes it instead, its floating docks floating.
  if (!m_nativeUi && !window->applyDefaultPanelLayout(m_windows.size() == 1)) {
    MainWindow* from = sourceGuard ? sourceGuard.data() : m_active.data();
    window->restoreDockArrangement(m_windows.size() == 1, from);
  }
  if (!demo) window->beginNewDesign(); // until a file, an import or a version opens in it
  emit windowsChanged();
  qInfo().noquote() << QStringLiteral("Document window created: %1 (%2 open)").arg(handle(window)).arg(m_windows.size());
  return window;
}

void WindowManager::placeNewWindow(MainWindow* window, MainWindow* source) {
  QWidget* top = window->window();
  // A tab of a frame already shown keeps that frame's place.
  if (top->isVisible()) return;
  const auto shown = [top](MainWindow* other) -> const QWidget* {
    if (other == nullptr) return nullptr;
    const QWidget* candidate = other->window();
    return candidate != top && candidate->isVisible() ? candidate : nullptr;
  };
  const QWidget* from = shown(source);
  if (from == nullptr) from = shown(m_active.data());
  for (MainWindow* other : windows()) {
    if (from != nullptr) break;
    from = shown(other);
  }
  // The first window: where it was when MitCad last closed. Another: the
  // last size, cascaded from the window it opens from.
  if (from != nullptr) cascadeWindowPlace(top, from);
  else restoreWindowPlace(top);
}

void WindowManager::saveActiveWindowPlace() const {
  MainWindow* active = activeWindow();
  if (active != nullptr && !active->usesNativeUi()) {
    saveWindowPlace(active->window());
    // Its docks beside it (mitcad#2070).
    active->saveDockArrangement();
  }
}

void WindowManager::restoreDefaultDocks() {
  // The kept arrangement forgotten, every window's docks as it made them
  // (Restore Default Layout, mitcad#2070).
  QSettings settings;
  forgetDockState(settings);
  // The Timeline shown and at the bottom (mitcad#3663).
  MainWindow::forgetTimelinePanelSettings();
  for (MainWindow* window : windows()) {
    window->restoreDefaultDocks();
    window->restoreDefaultTimeline();
  }
}

void WindowManager::setPresenter(std::function<void(MainWindow*)> presenter) { m_presenter = std::move(presenter); }

void WindowManager::present(MainWindow* window) {
  if (window == nullptr || !windows().contains(window)) return;
  setActiveWindow(window);
  if (m_presenter) m_presenter(window);
  else {
    if (!window->usesNativeUi() && window->isMinimized()) window->showNormal();
    window->present();
    if (!window->usesNativeUi()) { window->raise(); window->activateWindow(); }
  }
  qInfo().noquote() << QStringLiteral("Document window active: %1").arg(handle(window));
  // A design new to the window: its Parameters window, if it was open last
  // (mitcad#6701).
  window->queueParameterTableReopen();
}

bool WindowManager::reusable(MainWindow* window) const {
  return window != nullptr && !window->m_madeWithNewDesign && window->emptyUntitledDesign();
}

MainWindow* WindowManager::newWindow(MainWindow* source) {
  MainWindow* window = createWindow(false, source, true);
  present(window);
  return window;
}

MainWindow* WindowManager::newDocument(MainWindow* source, const QString& preset,
                                       const std::function<void(MainWindow*)>& made) {
  // A window with no design open (mitcad#2142) is reusable: its empty
  // untitled design waits under the Start page. One made with New Design
  // is not (mitcad#6295): another New Design adds a document.
  const bool current = QSettings().value(QStringLiteral("documents/openInCurrentWindow"), false).toBool();
  if (source != nullptr && (reusable(source) || current)) {
    if (source->deferForNativeCommand([this, source, preset, made] { newDocument(source, preset, made); })) return nullptr;
    if (source->modelBusy()) {
      QPointer<MainWindow> waiting = source;
      source->whenIdle(this, [this, waiting, preset, made] { if (waiting) newDocument(waiting, preset, made); });
      return nullptr;
    }
    QPointer<MainWindow> guarded = source;
    if (!source->maybeSave() || !guarded || !guarded->installEmptyDocument(QString(), nullptr, preset) || !guarded) return nullptr;
    guarded->m_madeWithNewDesign = true;
    present(guarded);
    qInfo() << "New document";
    // The new design's own hint, as New gave it before several documents
    // (a new window shows its start hint itself).
    guarded->showSketchHint(tr("Create a sketch to start modeling. S searches for commands."));
    if (made) made(guarded);
    return guarded;
  }
  MainWindow* window = createWindow(false, source, false);
  if (preset != QStringLiteral("hybrid") && !window->installEmptyDocument(QString(), nullptr, preset)) {
    window->deleteLater();
    return nullptr;
  }
  window->m_madeWithNewDesign = true;
  // The new window's untitled design is in the default units for new
  // designs (mitcad#1036), as a reused window's (installEmptyDocument).
  qInfo().noquote() << QStringLiteral("New design in %1").arg(GeneralSettings::load().newDesignUnits);
  present(window);
  qInfo() << "New document";
  if (made) made(window);
  return window;
}

MainWindow* WindowManager::findByPath(const QString& path) const {
  const QString key = fileKey(path);
  if (key.isEmpty()) return nullptr;
  for (MainWindow* window : windows()) if (fileKey(window->documentFilePath()) == key) return window;
  return nullptr;
}

MainWindow* WindowManager::findByHandle(const QString& wanted) const {
  for (MainWindow* window : windows()) if (handle(window) == wanted) return window;
  return nullptr;
}

MainWindow* WindowManager::windowForDocument(const QString& id) const {
  for (MainWindow* window : windows()) if (window->mcpDocumentId() == id) return window;
  return nullptr;
}

QString WindowManager::handle(MainWindow* window) const {
  return window != nullptr ? window->property("documentWindowHandle").toString() : QString();
}

void WindowManager::showOpenDesign(MainWindow* existing) {
  const QPointer<MainWindow> guard = existing;
  // A model error while it is shown (mitcad#4335) is said in its message
  // band; the design stays open as it was.
  const QString failure = runOpenStep(QStringLiteral("showing the open design %1").arg(handle(existing)), [&] {
    present(existing);
    // Asked for while it is open: shown, also when its window was left on
    // the Start page (Home) meanwhile, which would otherwise cover it, its
    // Browser hidden, as though the open did nothing (mitcad#3821).
    if (guard) existing->leaveStartPageForDesign(QStringLiteral("an open of the design"));
    // Opened again while open: its linked files that changed since are
    // offered with Update (mitcad#1416); the design is not read again.
    if (guard) existing->checkLinkedFiles();
  });
  if (!failure.isEmpty() && guard) guard->showError(failure);
}

bool WindowManager::openingAlready(const QString& path) const {
  const QString key = fileKey(path);
  if (key.isEmpty() || !m_openingPaths.contains(key)) return false;
  // The same design asked for again while it opens (a Recent designs card
  // double-clicked, mitcad#3821): it shows once open, in one tab.
  qInfo().noquote() << QStringLiteral("Open asked again while the design opens: it shows when open");
  return true;
}

bool WindowManager::openMustWait() const {
  for (const auto& window : m_openingWindows) {
    if (window) return true;
  }
  for (const MainWindow* window : windows()) {
    if (!window->m_import.isNull()) return true;
  }
  const MainWindow* active = activeWindow();
  return active != nullptr && active->m_session == nullptr && active->modelBusy();
}

void WindowManager::whenFree(MainWindow* target, std::function<void()> call) {
  // A window that opens a design is free once that open is over (its job
  // ends before the design is installed), else when its job is done.
  if (m_openingWindows.contains(target)) {
    m_afterOpening.append({QPointer<MainWindow>(target), std::move(call)});
    return;
  }
  target->whenIdle(this, std::move(call));
}

MainWindow* WindowManager::shownInPlaceOf(MainWindow* hidden) const {
  if (hidden == nullptr || !windows().contains(hidden) || hidden->m_pageWindowsShown) return nullptr;
  if (const DocumentFrame* frame = DocumentFrame::containing(hidden)) {
    // A page taken out of the frame keeps it as its parent for a moment.
    return frame->documents().contains(hidden) ? frame->activeDocument() : nullptr;
  }
  // The system's window tabs, one window for each design.
  MainWindow* active = activeWindow();
  return active != hidden && mac::documentWindowTabCount(active) > 1 && mac::documentWindowTabSelected(active)
             ? active
             : nullptr;
}

void WindowManager::parametersLeft(MainWindow* hidden) {
  // Once the tab is chosen and, for a design being opened, its open has
  // begun: its window comes before it (openFile).
  const QPointer<MainWindow> guard = hidden;
  QTimer::singleShot(0, this, [this, guard] { showParametersFor(guard.data()); });
}

void WindowManager::showParametersFor(MainWindow* hidden) {
  MainWindow* target = shownInPlaceOf(hidden);
  if (target == nullptr || !windows().contains(target)) return;
  const QPointer<MainWindow> guard = hidden;
  const QPointer<MainWindow> shown = target;
  whenFree(target, [this, guard, shown] {
    // Another tab was chosen, or the design closed, meanwhile.
    if (!shown || shownInPlaceOf(guard.data()) != shown.data()) return;
    if (m_openingWindows.contains(shown)) {
      showParametersFor(guard.data()); // its open began after the call was asked for
      return;
    }
    shown->showParametersInPlace();
  });
}

void WindowManager::beginOpening(const QString& path, MainWindow* target) {
  m_openingPaths.insert(fileKey(path));
  m_openingWindows.append(QPointer<MainWindow>(target));
}

void WindowManager::endOpening(const QString& path, const QPointer<MainWindow>& target) {
  m_openingPaths.remove(fileKey(path));
  m_openingWindows.removeOne(target);
  m_openingWindows.removeIf([](const auto& window) { return window.isNull(); });
  // What waited for the window runs after this open returns.
  for (auto it = m_afterOpening.begin(); it != m_afterOpening.end();) {
    if (it->first == target || it->first.isNull()) {
      QTimer::singleShot(0, this, std::move(it->second));
      it = m_afterOpening.erase(it);
    } else ++it;
  }
}

MainWindow* WindowManager::openFile(MainWindow* source, const QString& path, QString& error, bool replaceAsked) {
  error.clear();
  if (MainWindow* existing = findByPath(path); existing != nullptr && !(replaceAsked && existing == source)) {
    showOpenDesign(existing);
    return existing;
  }
  if (openingAlready(path)) return nullptr;
  const bool current =
      replaceAsked || QSettings().value(QStringLiteral("documents/openInCurrentWindow"), false).toBool();
  const bool readOnlyRequest = source != nullptr && source->m_openingReadOnly;
  const bool newDesignRequest = source != nullptr && source->m_openingNewDesign;
  const QPointer<MainWindow> sourceGuard = source;
  QPointer<MainWindow> target = source;
  // A window that waits for a design (none, or its empty untitled one under
  // the Start page) and computes for a moment or opens another design right
  // now is reused, or not, once it is free: not left behind as an empty tab
  // beside a new one for this design (mitcad#3821). A design made with New
  // Design stays, so nothing waits for it (mitcad#6295). Open in the current
  // window always waits for its window.
  if (target != nullptr && (current || (!target->m_madeWithNewDesign && target->untitledAndUnchanged())) &&
      (target->modelBusy() || m_openingWindows.contains(target))) {
    QPointer<MainWindow> waiting = target;
    qInfo().noquote() << QStringLiteral("Open waits for %1 to be free").arg(handle(target));
    whenFree(target, [this, waiting, path, readOnlyRequest, newDesignRequest, replaceAsked] {
      if (!waiting) return;
      waiting->m_openingReadOnly = readOnlyRequest;
      waiting->m_openingNewDesign = newDesignRequest;
      QString failure;
      if (!openFile(waiting, path, failure, replaceAsked) && waiting && !failure.isEmpty()) waiting->showError(failure);
      if (waiting) { waiting->m_openingReadOnly = false; waiting->m_openingNewDesign = false; }
    });
    return nullptr;
  }
  // A model error on the way (mitcad#4335: the memory guard of model
  // commands refused a command of the new window's untitled design, or of
  // the Save the open asked for) stops the open, said as a failed open is
  // (`error`); a window made for it goes, the others stay as they were.
  const QString name = QFileInfo(path).fileName();
  // Busy from here until the design is shown in its window (mitcad#5211),
  // the window made for it and the UI-thread part after the open's job
  // included; joined to Open…'s guard (WaitCursor.hpp).
  const WaitCursor busy(QStringLiteral("open %1").arg(name), WaitCursor::Nesting::Join);
  const QList<MainWindow*> before = windows();
  bool created = false;
  bool goOn = true;
  bool ready = false; // false: an error stopped the step, or it was dropped
  if (const QString failure = runOpenStep(QStringLiteral("the window for %1").arg(name), [&] {
        created = target == nullptr || (!reusable(target) && !current);
        if (created) {
          const OpeningDesign ofOpen; // the memory guard's words (mitcad#7468)
          target = createWindow(false, source, false);
        } else if (!replaceAsked) goOn = target->maybeSave();
        ready = true;
      });
      !ready) {
    error = failure;
    closeWindowsMadeSince(before, sourceGuard);
    return nullptr;
  }
  if (!goOn || !target) return nullptr;
  beginOpening(path, target);
  const auto opening = qScopeGuard([this, path, target] { endOpening(path, target); });
  target->m_askImportChoices = true;
  target->m_openingNewDesign = newDesignRequest;
  target->m_openingReadOnly = readOnlyRequest;
  bool opened = false;
  if (const QString failure =
          runOpenStep(QStringLiteral("opening %1").arg(name), [&] { opened = target->openFile(path, error); });
      !failure.isEmpty()) {
    error = failure;
    opened = false;
  }
  if (!target) return nullptr;
  target->m_askImportChoices = false;
  target->m_openingNewDesign = false;
  target->m_openingReadOnly = false;
  if (!opened) {
    if (created) {
      windowClosed(target);
      // The window the open was asked in stays in front, as it was: not
      // another design's tab that happens to be next (mitcad#3821).
      if (sourceGuard && sourceGuard != target) present(sourceGuard);
    }
    return nullptr;
  }
  presentOpened(target);
  return target;
}

void WindowManager::closeWindowsMadeSince(const QList<MainWindow*>& before, const QPointer<MainWindow>& source) {
  // A window an open made and left without its design (mitcad#4335): closed
  // as a failed open closes it, the window the open was asked in in front.
  const QList<MainWindow*> now = windows();
  for (MainWindow* window : now) {
    if (!before.contains(window)) windowClosed(window);
  }
  if (source && windows().contains(source.data())) present(source);
}

void WindowManager::presentOpened(MainWindow* window) {
  // The design is open: a model error while its window is shown
  // (mitcad#4335) is said in that window's message band, the design kept.
  const QPointer<MainWindow> guard = window;
  if (const QString failure = runOpenStep(QStringLiteral("showing %1").arg(handle(window)), [&] { present(window); });
      !failure.isEmpty() && guard) {
    guard->showError(failure);
  }
}

MainWindow* WindowManager::openFileBeside(MainWindow* source, const QString& path, QString& error, bool askChoices) {
  error.clear();
  if (MainWindow* existing = findByPath(path)) {
    showOpenDesign(existing);
    return existing;
  }
  if (openingAlready(path)) return nullptr;
  const QPointer<MainWindow> sourceGuard = source;
  const QString name = QFileInfo(path).fileName();
  // Busy until the design is shown (mitcad#5211), as openFile.
  const WaitCursor busy(QStringLiteral("open %1").arg(name), WaitCursor::Nesting::Join);
  const QList<MainWindow*> before = windows();
  QPointer<MainWindow> target;
  // A model error of the new window's design stops the open (mitcad#4335).
  if (const QString failure = runOpenStep(QStringLiteral("the window for %1").arg(name),
                                          [&] {
                                            const OpeningDesign ofOpen; // (mitcad#7468)
                                            target = createWindow(false, source, false);
                                          });
      !failure.isEmpty() || !target) {
    error = failure;
    closeWindowsMadeSince(before, sourceGuard);
    return nullptr;
  }
  beginOpening(path, target);
  const auto opening = qScopeGuard([this, path, target] { endOpening(path, target); });
  target->m_askImportChoices = askChoices;
  bool opened = false;
  if (const QString failure =
          runOpenStep(QStringLiteral("opening %1").arg(name), [&] { opened = target->openFile(path, error); });
      !failure.isEmpty()) {
    error = failure;
    opened = false;
  }
  if (!target) return nullptr;
  target->m_askImportChoices = false;
  if (!opened) {
    windowClosed(target);
    if (sourceGuard) present(sourceGuard);
    return nullptr;
  }
  presentOpened(target);
  return target;
}

MainWindow* WindowManager::openUnsaved(MainWindow* source, const QString& name,
                                       const std::function<bool(MainWindow& target, QString& error)>& open,
                                       QString& error) {
  error.clear();
  const bool current = QSettings().value(QStringLiteral("documents/openInCurrentWindow"), false).toBool();
  const QPointer<MainWindow> sourceGuard = source;
  QPointer<MainWindow> target = source;
  // Busy until the design is shown (mitcad#5211), as openFile.
  const WaitCursor busy(QStringLiteral("open %1").arg(name), WaitCursor::Nesting::Join);
  const QList<MainWindow*> before = windows();
  const bool created = target == nullptr || (!reusable(target) && !current);
  if (created) {
    // A model error of the new window's design stops the open (mitcad#4335).
    target = nullptr;
    if (const QString failure = runOpenStep(QStringLiteral("the window for %1").arg(name),
                                            [&] {
                                              const OpeningDesign ofOpen; // (mitcad#7468)
                                              target = createWindow(false, source, false);
                                            });
        !failure.isEmpty() || !target) {
      error = failure;
      closeWindowsMadeSince(before, sourceGuard);
      return nullptr;
    }
  }
  // It has no path that another open could ask for, only its window.
  beginOpening(QString(), target);
  const auto opening = qScopeGuard([this, target] { endOpening(QString(), target); });
  bool opened = false;
  if (const QString failure =
          runOpenStep(QStringLiteral("opening %1").arg(name), [&] { opened = open(*target, error); });
      !failure.isEmpty()) {
    error = failure;
    opened = false;
  }
  if (!target) return nullptr;
  if (!opened) {
    if (created) {
      windowClosed(target);
      if (sourceGuard) present(sourceGuard);
    }
    return nullptr;
  }
  presentOpened(target);
  return target;
}

void WindowManager::designSaved(MainWindow* source, const QString& path) {
  for (MainWindow* window : windows()) {
    if (window != source) window->linkedDesignSaved(path);
  }
}

bool WindowManager::closeWindow(MainWindow* window) {
  if (window == nullptr || !windows().contains(window)) return true;
  QPointer<MainWindow> guarded = window;
  if (window->m_session) {
    connect(window->m_session, &CommandSession::cancelFinished, this, [this, guarded](bool succeeded) {
      if (!succeeded) cancelQuit(guarded);
    }, Qt::SingleShotConnection);
  }
  if (window->deferForNativeCommand([guarded] { if (guarded) guarded->closeDocumentWindow(); })) return false;
  return guarded && guarded->closeDocumentWindow();
}

bool WindowManager::closeAllWindows() {
  saveActiveWindowPlace();
  const QScopedValueRollback<bool> closing(m_closingAll, true);
  QList<QPointer<MainWindow>> open;
  for (MainWindow* window : windows()) open.append(window);
  for (const auto& window : open) {
    if (window && !closeWindow(window)) return false;
  }
  return true;
}

bool WindowManager::quitsOnLastClose() { return GeneralSettings::load().quitOnLastClose; }

bool WindowManager::closeDesign(MainWindow* window) {
  if (window == nullptr || !windows().contains(window)) return true;
  // Another window with a design: this one goes, as before (a window that
  // shows the Start page with no design open is no design).
  bool otherDesign = false;
  bool otherStartPage = false; // another window with no design, on its Start page
  for (MainWindow* other : windows()) {
    if (other == window) continue;
    if (other->hasDesign()) otherDesign = true;
    else otherStartPage = true;
  }
  if (otherDesign) return closeWindow(window);
  if (otherStartPage && !quitsOnLastClose()) {
    // Another window shows the Start page with no design already: this one
    // goes, not a second Start page in a tab that could not be closed, its
    // design closed already and its Browser hidden (mitcad#3821).
    qInfo().noquote() << QStringLiteral("Last design closed: another window has the Start page");
    return closeWindow(window);
  }
  if (!quitsOnLastClose()) return window->closeToStartPage();
  qInfo().noquote() << QStringLiteral("Last design closed: quitting");
  if (windows().size() == 1) return closeWindow(window);
  // Windows left on the Start page go with it, each with its questions.
  quit();
  return !windows().contains(window);
}

void WindowManager::windowClosed(MainWindow* window) {
  bool found = false;
  for (auto it = m_windows.begin(); it != m_windows.end();) {
    if (it->isNull() || it->data() == window) { it = m_windows.erase(it); found = true; }
    else ++it;
  }
  if (!found) return;
  // Its open menu (the 3D View's, a sketch tool's) closes with it, and the
  // window, whose destruction may run in that menu's own event loop, no
  // longer owns it (mitcad#3341).
  releaseMenusOf(window, QStringLiteral("its design closed"), true);
  const bool wasActive = m_active == window;
  if (wasActive) m_active.clear();
  // The window that closes has the last place (mitcad#1710); Quit and an
  // update (closeAllWindows) kept the active window's before they closed
  // them all.
  // A saved design keeps its own panel arrangement and tab color as it
  // closes (mitcad#3634), its floating docks still shown.
  if (window != nullptr && !window->usesNativeUi()) window->rememberDesignPanelLayout();
  if (window != nullptr) window->rememberDesignFolds(); // mitcad#6572
  if (!m_quitting && !m_closingAll && window != nullptr && !window->usesNativeUi()) {
    saveWindowPlace(window->window());
    // The last window's docks too (mitcad#2070): MitCad ends with it, and
    // no window is left for the quit to keep them from. Before it hides,
    // so that its floating docks are kept as shown.
    if (windows().isEmpty()) window->saveDockArrangement();
  }
  emit windowRemoved(window);
  emit windowsChanged();
  if (window != nullptr) {
    // A report being sent from it waits in an event loop of its own, whose
    // dialogs belong to the window (mitcad#6498): that ends first.
    const QPointer<MainWindow> closed = window;
    const auto destroy = [closed] {
      // Never in the event loop of a menu of its own, whose callers still
      // run (mitcad#6568).
      deleteAfterMenus(closed.data());
    };
    if (window->m_reports == nullptr || !window->m_reports->leaveWaiting(destroy)) {
      destroy();
    } else if (window->window() != window && !window->window()->isVisible()) {
      // Its emptied frame goes on its own: not with this page in it.
      window->setParent(nullptr);
    }
  }
  if (windows().isEmpty()) {
    qInfo() << "Document windows closed: empty process registry";
    // MitCad quits: from here on the shutdown's steps are logged
    // (mitcad#2275), the closed window's destruction too.
    shutdown::begin(QStringLiteral("the last document window closed"));
    QTimer::singleShot(0, qApp, &QCoreApplication::quit);
  } else if (m_quitting) {
    if (!m_quitRunning) QTimer::singleShot(0, this, [this] { if (m_quitting) quit(); });
  } else if (wasActive) present(activeWindow());
}

void WindowManager::quit() {
  // A window-modal save/lock question runs a nested event loop. Closing
  // another document there must not start a second close of the document
  // whose question is still open. Pending asynchronous closes resume only
  // after this invocation has returned.
  if (m_quitRunning) return;
  const QScopedValueRollback<bool> running(m_quitRunning, true);
  // The window worked in has the place kept for the next start
  // (mitcad#1710), not the one that happens to close last.
  if (!m_quitting) saveActiveWindowPlace();
  m_quitting = true;
  QList<QPointer<MainWindow>> guarded;
  for (MainWindow* window : windows()) guarded.append(window);
  for (const auto& window : guarded) {
    // Another document's question can cancel Quit in that nested loop.
    if (!m_quitting) return;
    if (!window || !windows().contains(window)) continue;
    if (!closeWindow(window)) {
      const bool pending = window && (window->modelBusy() || window->m_closePending ||
                                      bool(window->m_nativeCommandContinuation));
      if (!pending) m_quitting = false; // a save or lock question was cancelled
      return;
    }
  }
  m_quitting = false;
}

bool WindowManager::eventFilter(QObject* object, QEvent* event) {
  if (auto* window = qobject_cast<MainWindow*>(object)) {
    if (event->type() == QEvent::WindowActivate && window->isWindow()) setActiveWindow(window);
    if (event->type() == QEvent::ModifiedChange) emit windowsChanged();
  }
  return QObject::eventFilter(object, event);
}

void WindowManager::installWindowMenu(MainWindow* window) {
  QMenu* menu = window->menuBar()->findChild<QMenu*>(QStringLiteral("windowMenu"));
  if (menu == nullptr) {
    menu = new QMenu(tr("&Window"), window->menuBar());
    const auto menus = window->menuBar()->actions();
    if (menus.isEmpty()) window->menuBar()->addMenu(menu);
    else window->menuBar()->insertMenu(menus.last(), menu);
    menu->setObjectName(QStringLiteral("windowMenu"));
  }
  menu->clear();
  // One Minimize for the window's life, the window's own rather than the
  // menu's (mitcad#6771): with the menu bar hidden the window has it too
  // (MenuBarReveal::keepShortcuts), and QMenu::clear deletes no action
  // another widget has. One made anew at each filling left the old one on
  // the window, and once both were there Ctrl+M was ambiguous and ran none.
  auto* minimize = new QAction(tr("Minimize"), window);
  minimize->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_M));
  connect(minimize, &QAction::triggered, window, [window] { window->minimizeDocumentWindow(); });
  const auto rebuild = [this, window, menu, minimize] {
    menu->clear();
    menu->addAction(window->m_registry->action(QStringLiteral("window.new")));
    menu->addAction(minimize);
    menu->addSeparator();
    // Open Designs… above the designs (mitcad#4515): the list with a
    // search.
    if (QAction* list = window->m_registry->action(QStringLiteral("window.open_designs"))) {
      menu->addAction(list);
      menu->addSeparator();
    }
    for (MainWindow* document : windows()) {
      // A window on the Start page with no design open names none
      // (mitcad#2142).
      if (!document->hasDesign()) continue;
      QAction* action = menu->addAction(document->documentName());
      listMenuEntry(action); // the designs keep their order below the commands
      action->setCheckable(true);
      action->setChecked(document == activeWindow());
      action->setProperty("mitcadNativeActionId", QStringLiteral("window.activate.") + handle(document));
      connect(action, &QAction::triggered, this, [this, document] { present(document); });
    }
#ifdef MITCAD_MAC_UI
    if (!window->usesNativeUi()) mac::addDocumentWindowTabActions(menu, window);
#endif
#ifdef MITCAD_MACOS_NATIVE_UI
    if (window->usesNativeUi()) window->refreshNativeWindow();
#endif
  };
  connect(menu, &QMenu::aboutToShow, window, rebuild);
  // Sort menus alphabetically (mitcad#7914): its commands from A to Z, after
  // it was filled. On macOS it is the system menu bar's.
  if (MenuBarSettings::offered()) orderMenuWhenShown(menu);
  connect(this, &WindowManager::windowsChanged, window, [window, rebuild] {
    // Activation may come from one of the menu's own actions. Replace its
    // list after that QAction has finished dispatching, not underneath it.
    QTimer::singleShot(0, window, rebuild);
  });
  rebuild();
}
} // namespace mitcad
