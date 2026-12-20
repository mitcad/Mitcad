// SPDX-License-Identifier: MIT
#pragma once

#include <QMainWindow>
#include <QPointer>
#include <QString>
#include <QList>
#include <QStringList>

class QKeyEvent;
class QStackedWidget;
class QTabBar;
class QTimer;
class QToolButton;
class QVBoxLayout;

namespace mitcad {
class MainWindow;
class OpenDesignsPopup;
class WindowManager;
struct OpenDesignEntry;

// A presentation container only: each page retains its document, controllers,
// selection and undo history when it moves to another frame.
class DocumentFrame final : public QMainWindow {
  Q_OBJECT
public:
  explicit DocumentFrame(WindowManager& manager);
  ~DocumentFrame() override;
  static void install(WindowManager& manager);
  static DocumentFrame* containing(MainWindow* document);
  void addDocument(MainWindow* document, int index = -1);
  void removeDocument(MainWindow* document);
  void activateDocument(MainWindow* document);
  MainWindow* activeDocument() const;
  QList<MainWindow*> documents() const;
  void moveDocument(MainWindow* document, DocumentFrame* destination = nullptr, int index = -1);
  // Whether a frame holding this many documents shows its document tab bar
  // (mitcad#1172). Only while two or more documents share the frame: with
  // one design the frame shows that design's own menu bar and no tab bar, so
  // the window is laid out exactly as a single document window. Returning
  // true here for one document shows the tabs always.
  static bool showsDocumentTabs(int documentCount);
  // Whether the shown design's top bar title row holds the tab bar
  // (mitcad#1990, Windows and Linux, both layouts since mitcad#2082): then
  // the tabs show for one design too, and the frame's own menu bar and tab
  // row stay hidden (each design keeps its own menu bar, so the window is
  // laid out as a single document window). Elsewhere (macOS) the tabs are
  // the frame's row under its menu bar, as showsDocumentTabs says.
  bool tabsInTitleRow() const;
  // Whether this frame shows its tab bar now: never while its only document
  // has no design open (the last one closed to the Start page, mitcad#2142).
  bool showsTabs() const;
  // `document` closed its last design to the Start page or shows a design
  // again (MainWindow::closeToStartPage, mitcad#2142): its tab and the
  // frame's title follow.
  void documentShownChanged(MainWindow* document);
  // `document`'s design tag or name changed (MainWindow::updateDesignCue,
  // mitcad#3634): its tab's dot follows. Logs "Document tab colors:
  // 'Bracket' teal | 'Untitled' orange" when the frame's tabs' colors
  // changed.
  void documentCueChanged(MainWindow* document);
  // macOS: the system menu bar already shows the frame's menus, so the
  // window's own copy of them is hidden unless Preferences › Display asks
  // for it (off by default). Elsewhere the window's menu bar is the only
  // one and is always shown.
  static bool windowMenuBarShown();
  // Saves the choice and applies it to every open frame; false if unchanged.
  static bool setWindowMenuBarShown(bool shown);
  // Whether the design tab `index` shows its name whole, as wide as it
  // asks for (mitcad#5570, the UI tests' expect-document-frame-tab-name-whole);
  // `detail` says what it shows ("tab 104 of 115 px in a bar 104 px wide,
  // its name elided").
  bool documentTabNameWhole(int index, QString* detail) const;
protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void closeEvent(QCloseEvent* event) override;
private:
  void updateDocument(MainWindow* document);
  void updateActiveDocument();
  // The frame's title and modified mark as the active design's, set only
  // where they differ (mitcad#4322).
  void followDocumentTitle(MainWindow* document);
  void updateChrome();
  // The tab bar into `host`'s Floating title row, or back into the frame's
  // own row above the designs (null).
  void placeTabs(MainWindow* host);
  void showTabMenu(int index, const QPoint& globalPosition);
  // "Document tab shown at x,y" (the shown design's tab in its window) when
  // it changed.
  void logShownTab();
  // Closes them one after another as the window's close button does (Close
  // All and Close Others too: the last one closed ends MitCad).
  void closeDocuments(const QList<MainWindow*>& documents);
  void continueClosing();
  void scheduleClosing();
  QPointer<WindowManager> m_manager;
  // The frame's own, lent to the shown design's title row (placeTabs;
  // TitleBar::hostDocumentTabs gives it back when that row goes). Guarded
  // like the ˅ (m_listButton): the frame's end, which the window manager's
  // end can run after every design window went (mitcad#4584), never
  // touches a lent widget its borrower deleted.
  QPointer<QTabBar> m_tabs;
  QStackedWidget* m_stack;
  QWidget* m_root = nullptr;           // the central widget: the tabs' own row
  QVBoxLayout* m_rootLayout = nullptr; // and the designs under it
  QPointer<MainWindow> m_active;
  QList<QPointer<MainWindow>> m_pendingClose;
  bool m_continuingClose = false;
  bool m_closePosted = false;
  QString m_loggedTab; // logShownTab's last line
  QString m_loggedWidths; // and its last line of the title row's tabs
  QStringList m_loggedTabPlaces; // and every tab's place (mitcad#3411)
  QString m_loggedTabColors; // the tabs' colors last logged (mitcad#3634)
  void logTabColors();

public:
  // A frame for a new document window (mitcad#4344): where the run keeps
  // its document windows (keptDocumentWindows, native Wayland with NVIDIA's
  // EGL, framework/DisplayPlatform.hpp) a kept hidden one of `manager`'s,
  // at the size a new frame starts with; else a new one.
  static DocumentFrame* make(WindowManager& manager);
  // The frames kept hidden now, for the log.
  static int keptCount();
  // The end of an emptied frame (its last design closed or moved out, a
  // tab dragged out of it) and of every frame once the window manager went:
  // deleted later, or where the run keeps its document windows, hidden and
  // kept for make() with its native window (mitcad#4344).
  void retire();

public:
  // Every open design within reach (mitcad#4515, GitHub mitcad/Mitcad#1557):
  // the open designs' list and the switch between designs.
  //
  // Open Designs… (window.open_designs, Ctrl+Shift+A; the ˅ after the
  // design tabs): the list of `from`'s window's designs in tab order, then
  // the other windows' under each window's name (OpenDesignsPopup), with a
  // search. A design chosen of this window is shown as a click on its tab
  // shows it (showAsTabClick: its whole tab in sight in the row), one of
  // another window is presented with its window (WindowManager::present).
  static void openDesignsList(MainWindow* from);
  // Next Design (+1, window.next_design, Ctrl+Tab) and Previous Design (-1,
  // window.previous_design, Ctrl+Shift+Tab), `modifiers` those of the key
  // that ran it (none from a menu). In recently used order (Preferences ›
  // General › Ctrl+Tab switches, framework/DesignSwitch.hpp) a key with
  // Ctrl (else Alt) holds the switch: the window's designs in the order
  // they were shown last, taken when it starts, the current one first and
  // the previous one (Previous Design: the least recent one) selected; the
  // key again, Tab, Shift+Tab and the arrow keys move the selection,
  // wrapping; the modifier's release shows the selected design, Esc, a
  // click elsewhere or another window activated ends it without a change;
  // the list shows once the key is held a moment (MITCAD_TEST_DESIGN_
  // SWITCH_LIST_MS for the UI tests). A key with neither switches at once.
  // In tab order one tab right or left, wrapping, as before. Nothing with
  // one design. Logs "Design switch started: 'Lid' 'Bracket' 'Plate';
  // selected 'Bracket'", "Design switch selected: 'Plate'", "Design switch
  // committed: 'Plate'", "Design switch canceled", "Design switch at
  // once: 'Bracket'".
  static void switchDesign(MainWindow* from, int direction, Qt::KeyboardModifiers modifiers);
  // Next Tab (+1, window.next_tab, Ctrl+PgDown) and Previous Tab (-1,
  // window.previous_tab, Ctrl+PgUp): one tab right or left, wrapping, in
  // either order. Logs "Document tab stepped to 'Lid'".
  static void stepTab(MainWindow* from, int direction);
  // The window's designs, the one shown last first (each design moved here
  // from another window comes first; logged "Recently shown designs:
  // 'Lid' 'Bracket'" as it changes).
  QList<MainWindow*> recentDocuments() const;
  // `document` shown as a click on its tab shows it: its tab current (and
  // in sight), its Start page left (mitcad#3041). The list's choice and a
  // committed switch.
  void showAsTabClick(MainWindow* document);

private:
  // The five commands' keys of the shown design (MainWindow::
  // installedCommandKeys),
  // matched to a key event: the command's id, empty for none. Matched
  // here, not by the actions' shortcuts, so that they work from text
  // fields and in a design lent to Edit in Place.
  QString switchCommandFor(const QKeyEvent& key) const;
  // Ctrl and Alt as the keys the application saw hold them.
  static void noteModifierKey(const QKeyEvent& key);
  void runSwitchCommand(const QString& id, Qt::KeyboardModifiers modifiers, bool spontaneous);
  // A key while a switch runs, wherever it goes in the application; true
  // when it was the switch's.
  bool switchKey(QEvent* event);
  void startSwitch(int direction, Qt::Key hold);
  void moveSwitch(int step);
  void endSwitch(bool commit);
  void showSwitchList();
  QList<OpenDesignEntry> switchEntries() const;
  void stepTabs(int direction);
  void showOpenDesignsList();
  void chooseFromList(MainWindow* design);
  void logRecent();
  QList<QPointer<MainWindow>> m_recent;
  // Lent to the shown design's title row (TitleBar::hostDocumentTabs gives
  // it back when that row goes); guarded all the same.
  QPointer<QToolButton> m_listButton;
  QPointer<OpenDesignsPopup> m_openList;
  bool m_switching = false;
  QList<QPointer<MainWindow>> m_switchOrder;
  int m_switchSelected = -1;
  Qt::Key m_switchHold = Qt::Key_unknown;
  QPointer<QWidget> m_switchFocus;
  QPointer<OpenDesignsPopup> m_switchList;
  QTimer* m_switchListTimer = nullptr;
  QString m_loggedRecent;
  QString m_loggedInSight;
};
} // namespace mitcad
