// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <utility>

namespace mitcad {
class MainWindow;

// One process, one DocumentSession per MainWindow. Frontends may present
// the windows separately or embed them in document frames (mitcad#1172).
class WindowManager final : public QObject {
  Q_OBJECT
public:
  explicit WindowManager(bool nativeUi = false, QObject* parent = nullptr);
  ~WindowManager() override;
  static WindowManager* instance();
  QList<MainWindow*> windows() const;
  MainWindow* activeWindow() const;
  void setActiveWindow(MainWindow* window);
  // The active window's floating docks weighed again over the other design
  // windows' (setActiveWindow's cover, mitcad#3634), without activating a
  // window: a dock kept covered as its setting showed it again
  // (MainWindow::showDocksAgain) is shown if nothing lies over its place
  // any more (mitcad#4544).
  void coverFloatingPanelsAgain();
  MainWindow* createWindow(bool demo = false, MainWindow* source = nullptr, bool separate = false);
  MainWindow* newWindow(MainWindow* source = nullptr);
  // `made`: MainWindow::newDocument.
  MainWindow* newDocument(MainWindow* source, const QString& preset,
                          const std::function<void(MainWindow*)>& made = {});
  // replaceAsked: the source asked its save question already, to replace
  // its design (Open in the current window); its own file is then read
  // again instead of only being brought forward. A design open already is
  // brought forward with its Start page left (mitcad#3821); one being
  // opened is not opened again; a source with no design or an empty
  // untitled one that is busy is reused once free (null meanwhile, error
  // empty). A failed or cancelled open in a new window closes that window
  // and presents the source again.
  MainWindow* openFile(MainWindow* source, const QString& path, QString& error, bool replaceAsked = false);
  // A design that has no file of its own (a version, mitcad#8207) opened by
  // `open` where openFile puts a design: in `source` while that is reusable
  // or designs open in the current window (`open` asks about its changes),
  // else in a new window beside it. A failed or cancelled open closes the
  // window made for it and presents the source again.
  MainWindow* openUnsaved(MainWindow* source, const QString& name,
                          const std::function<bool(MainWindow& target, QString& error)>& open, QString& error);
  MainWindow* findByPath(const QString& path) const;
  // Opens `path` in a window of its own beside `source` (a new tab), or
  // brings forward the window that has it open already; never replaces
  // `source`'s design (Open Linked Design, mitcad#1416). `askChoices`: an
  // import asks its choices, as File › Open's (Import as a new design,
  // mitcad#1894).
  MainWindow* openFileBeside(MainWindow* source, const QString& path, QString& error, bool askChoices = false);
  // A file or a link from outside must wait (mitcad#6763): a window opens
  // or imports a design, or the active window computes with no command to
  // cancel (one with a command cancels it for the open,
  // MainWindow::deferForNativeCommand).
  bool openMustWait() const;
  // `source` saved its design to `path` (mitcad#1416): the other windows
  // whose designs link that file offer to take it.
  void designSaved(MainWindow* source, const QString& path);
  MainWindow* findByHandle(const QString& handle) const;
  MainWindow* windowForDocument(const QString& id) const;
  QString handle(MainWindow* window) const;
  void present(MainWindow* window);
  void activateWindow(MainWindow* window) { present(window); }
  bool closeWindow(MainWindow* window);
  // Closes every design's window for an update to install (mitcad#1890),
  // each asking to save; true when they all closed. As Quit does, the active
  // window's place and docks are kept first, not those of the window that
  // happens to close last (mitcad#6947).
  bool closeAllWindows();
  // Closes the design, not its window (mitcad#2142): its tab's ×, the tab's
  // Close, File › Close and Ctrl+W. While another window holds
  // a design this is closeWindow, and so it is while another window shows
  // the Start page with no design (mitcad#3821: no second Start page in a
  // tab its × cannot close). The last design closes to the Start page
  // (MainWindow::closeToStartPage), the window staying open, or with
  // Preferences › General › Quit MitCad when the last design is closed
  // (quitsOnLastClose) quits MitCad as its window's close button does, with
  // the same questions. False when a question was cancelled or the close
  // waits for a command or job.
  bool closeDesign(MainWindow* window);
  // Preferences › General › Quit MitCad when the last design is closed
  // (`documents/quitOnLastClose`, off by default; read when a design closes).
  static bool quitsOnLastClose();
  void quit();
  // A deferred close reached a save/lock question that was cancelled.
  void cancelQuit(MainWindow* window = nullptr) {
    m_quitting = false;
    if (window != nullptr) emit closeCancelled(window);
  }
  // Called by MainWindow only after its normal save/lock close guards.
  void windowClosed(MainWindow* window);
  void setPresenter(std::function<void(MainWindow*)> presenter);
  // An untitled design nothing is made in yet, not modified and not busy,
  // and not one opened under a name of its own (an empty version,
  // mitcad#2455), nor one the user made with New Design (mitcad#6295): the
  // design MitCad starts with, or keeps under the Start page after the last
  // one closed. New, an open, a project or a link takes its window.
  bool reusable(MainWindow* window) const;
  // `hidden` went with its Parameters window open as another design took its
  // place in the window (mitcad#6691): that design's own Parameters window
  // opens there, so that an open table shows the design in sight; once the
  // design is open, when it is being opened. Not when `hidden` closed or
  // moved to another window, nor when it is shown again meanwhile.
  void parametersLeft(MainWindow* hidden);
  // The design shown in the window where `hidden` is a hidden tab, or null.
  MainWindow* shownInPlaceOf(MainWindow* hidden) const;
  // Restore Default Layout (mitcad#2070): the Docked layout's kept dock
  // arrangement forgotten and every window's docks back in their default
  // arrangement at once; the Timeline shown and at the bottom of every
  // window in either layout (mitcad#3663).
  void restoreDefaultDocks();

signals:
  void windowAdded(MainWindow* window, MainWindow* source, bool separate);
  void windowRemoved(MainWindow* window);
  void closeCancelled(MainWindow* window);
  void windowsChanged();
  void activeWindowChanged(MainWindow* window);

protected:
  bool eventFilter(QObject* object, QEvent* event) override;

private:
  void installWindowMenu(MainWindow* window);
  // `window`'s floating docks over the other design windows' (mitcad#3634):
  // those under them hidden, those no longer under them shown.
  void coverFloatingPanelsBy(MainWindow* window);
  // A new window's size and place before it shows (mitcad#1710,
  // framework/WindowPlace.hpp): the kept place for the first window, the
  // last size cascaded from a shown one for another.
  void placeNewWindow(MainWindow* window, MainWindow* source);
  // The active window's place, and its docks' arrangement (mitcad#2070),
  // kept for the next start.
  void saveActiveWindowPlace() const;
  // A design asked for while it is open (openFile, openFileBeside): its
  // window presented and its Start page left (mitcad#3821).
  void showOpenDesign(MainWindow* existing);
  // The designs being opened and the windows that open them (mitcad#3821):
  // the same design asked for again meanwhile is not opened a second time
  // (openingAlready, logged), and an open that waits for such a window runs
  // once that open is over (whenFree; else once its job is done).
  bool openingAlready(const QString& path) const;
  void whenFree(MainWindow* target, std::function<void()> call);
  // parametersLeft, once the tab is chosen.
  void showParametersFor(MainWindow* hidden);
  void beginOpening(const QString& path, MainWindow* target);
  void endOpening(const QString& path, const QPointer<MainWindow>& target);
  // An open stopped by a model error (mitcad#4335, framework/OpenSteps.hpp):
  // the windows made since `before` closed, `source` in front again.
  void closeWindowsMadeSince(const QList<MainWindow*>& before, const QPointer<MainWindow>& source);
  // An opened design's window presented; a model error meanwhile is said in
  // its message band, the design kept (mitcad#4335).
  void presentOpened(MainWindow* window);
  QSet<QString> m_openingPaths;
  QList<QPointer<MainWindow>> m_openingWindows;
  QList<std::pair<QPointer<MainWindow>, std::function<void()>>> m_afterOpening;
  QList<QPointer<MainWindow>> m_windows;
  QPointer<MainWindow> m_active;
  std::function<void(MainWindow*)> m_presenter;
  bool m_nativeUi = false;
  bool m_quitting = false;
  bool m_quitRunning = false;
  // closeAllWindows kept the active window's place: a closing window's is
  // not kept over it.
  bool m_closingAll = false;
  quint64 m_nextHandle = 1;
};
} // namespace mitcad
