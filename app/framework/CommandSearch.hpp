// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <vector>

#include <QFont>
#include <QFrame>
#include <QHash>
#include <QString>

#include "CommandIconGrid.hpp"
#include "RecentCommandGrid.hpp"

class QAbstractButton;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QToolButton;
class QTreeWidget;

namespace mitcad {

class CommandRegistry;
struct CommandDef;
namespace search {
struct PlaceCaptions;
}

// The text the command `commandId` was just chosen with in the command
// search, once: empty for another command, a command run another way or a
// second call (mitcad#2074: a Preferences page's command passes the words
// on to Preferences' search).
QString takeCommandSearchText(const QString& commandId);

// The command search (S): type a few letters of a
// command, Enter runs the first match or the chosen one. The ranking is
// CommandSearchRank's. Each result says where the command sits: its
// toolbar tab and group, or the menu bar, from the layout held in memory
// (mitcad#1983).
class CommandSearch : public QFrame {
  Q_OBJECT
  // Recent Commands' grids (mitcad#3803), the command ids joined by commas
  // in their order: for the UI tests' expect-widget-property.
  Q_PROPERTY(QString pinnedCommands READ pinnedCommands)
  Q_PROPERTY(QString recentGridCommands READ recentGridCommands)
  // Recent Commands shows the sketch's list (mitcad#4127).
  Q_PROPERTY(bool sketchList READ sketchList)

public:
  explicit CommandSearch(CommandRegistry& registry, QWidget* parent = nullptr);

  // Opens centred on `globalCenter` with an empty search.
  void popup(const QPoint& globalCenter);
  // Recent Commands (R, mitcad#3492): the same dialog, opened with the
  // commands the user started last, the newest first
  // (search::recentCommandList); a text typed lists the recent commands
  // that match first, in their order of use, and the search's other
  // matches under them (search::listRecent). With none recorded a line of
  // plain text says so and the field searches as Command Search does.
  // Logged "Recent commands opened".
  //
  // Above the field (mitcad#3803) the Pinned grid, the commands the user
  // pinned (RecentCommandPins), and the Recent grid, the recent commands
  // not pinned (search::recentGrid), the newest first or Most used; five
  // icons to a row, more scrolled to. A grid's icon or a typed row's
  // right-click pins or unpins the command without running it; an icon's
  // click or Enter runs it as a row does. The popup stays in the screen's
  // work area.
  //
  // Its size (mitcad#4104) does not change with what it shows: each grid
  // keeps the room of two rows (empty, its placeholder line), the list is
  // always under the field (the recent rows with nothing typed), and the
  // field with the list is as high as Pinned and Recent together. The
  // window is exactly as high as its sections (a fixed size), so that no
  // heading takes extra height and a text typed and cleared leaves no
  // empty band.
  void popupRecent(const QPoint& globalCenter);

  // For a command that cannot run only because of the mode it waits for
  // (a sketch tool outside a sketch), the row that says how to get there;
  // empty otherwise (mitcad#1681). The list shows it above such commands
  // when they match better than any that can run, and selects nothing.
  void setModeHint(std::function<QString(const CommandDef&)> hint) { m_modeHint = std::move(hint); }
  // A menu bar menu's title by its layout key ("TOOLS" -> "&Tools"), for
  // each result's place line (mitcad#1983); without it the key is shown.
  void setMenuCaption(std::function<QString(const QString&)> caption) { m_menuCaption = std::move(caption); }
  // A result's right-click (mitcad#1990): Add to Quick Access, or Remove
  // from Quick Access while the quick-access group has the command
  // (QuickAccessSettings::choose); logged as "Command search menu
  // view.look_at: Add to Quick Access". Off (no Qt quick-access group), a
  // right-click does nothing.
  void setQuickAccessEntries(bool on) { m_quickAccessEntries = on; }
  // A result's or a Recent Commands icon's right-click (mitcad#3858): Pin
  // to Navigation Bar, or Unpin from Navigation Bar while `pinned` says the
  // bar has the command; the choice is navigationBarPinRequested. Logged as
  // "Command search menu view.turntable: Pin to Navigation Bar". Unset (no
  // Qt navigation bar), the menu has no such entry.
  void setNavigationBarPins(std::function<bool(const QString&)> pinned) {
    m_navigationBarPinned = std::move(pinned);
  }
  // Why a command cannot run now, in words ("finish the sketch first"), for
  // a grayed icon's tooltip in Recent Commands (mitcad#3803); its mode hint
  // comes first when it has one.
  void setUnavailableReason(std::function<QString(const CommandDef&)> reason) {
    m_unavailableReason = std::move(reason);
  }

  QString pinnedCommands() const;
  QString recentGridCommands() const;

  // Recent Commands in a sketch (mitcad#4127): while `inSketch` says so (a
  // 2D or 3D sketch edited, also over a sketch command's panel), the Recent
  // grid, Most used and the typed list's head are the sketch's own starts
  // (search::recentSketchCommandList, recentSketchCommandCounts) instead of
  // the model's; the Pinned grid is the same everywhere, a pin that cannot
  // run in the sketch grayed with its reason. Unset: the model's list.
  void setSketchList(std::function<bool()> inSketch) { m_inSketch = std::move(inSketch); }
  bool sketchList() const { return m_sketchList; }
  // Kept visible (mitcad#3849) while a sketch is entered or left: its
  // grids and list filled again from the list of where the user is now,
  // where it is. Nothing for a closed window or the same list.
  void followSketchList();
  // The menu of a command of Recent Commands, as its icon's or row's
  // right-click opens it (the UI tests' invoke-widget): its icon in the
  // Pinned or the Recent grid, else its row of the list. Opened after the
  // call returns. openResultMenu: its row of the typed results only.
  Q_INVOKABLE void openCommandMenu(const QString& id);
  Q_INVOKABLE void openResultMenu(const QString& id);

  // Recent Commands' header (mitcad#3849, app/COMMANDS.md "Recent
  // Commands: Keep visible and its place"), a panel's title row since
  // mitcad#4104: the handle, the title Recent Commands (a drag on it moves
  // the window as the handle's does), Keep visible and Close. Its handle
  // moves the window anywhere on the connected screens, and Keep visible
  // keeps it open while the user works in the design. Off (the default) it is the command
  // search's popup: a command run from it, a click outside or Esc closes it.
  // On it is a window of its own over its design window (Qt::Tool, without
  // a frame, modeless): a command run from it starts in the design, which
  // takes the keyboard back, and the window stays; a click in the design
  // leaves it; Esc gives the keyboard back to the design; it closes with
  // its design window. The typed text and the selected row stay across the
  // switch and a move. Logged "Recent commands keep visible: on" (or off).
  bool keptVisible() const { return m_keepVisible; }
  // Moved by its handle since its design window opened: it then opens where
  // it was dropped, not centred over the view.
  bool placeMoved() const { return m_moved; }
  // Its whole frame lies within one connected screen's available area.
  bool wholeOnScreen() const;
  // For the UI tests (mitcad#4104): "ok" while Recent Commands is exactly
  // as high as its sections, each heading as high as its text and the list
  // (or the note in its place) as high as computed; else what differs.
  // Always "ok" for Command Search.
  QString sizeCheck() const;
  // A move by the handle as a mouse drags it, for the UI tests ("dx,dy" in
  // pixels): a press on the handle, a move by that much and the release, as
  // real input delivers them.
  Q_INVOKABLE void dragHandleBy(const QString& offset);

  // The popup's width (mitcad#4112, GitHub mitcad/Mitcad#1433): its right
  // edge drags it wider or narrower, within the screen and never below
  // kCommandSearchMinWidth; the width is kept in the settings
  // (kCommandSearchWidthKey) for the next opening of Command Search and
  // Recent Commands; 520 px by default. A double-click on the edge gives
  // the default back. Logged "Command search width: 620 px".
  // dragRightEdgeBy: a drag of the edge by "dx" pixels as a mouse makes
  // it, for the UI tests.
  Q_INVOKABLE void dragRightEdgeBy(const QString& offset);
  // The result list's columns (mitcad#4112): every listed name is shown
  // whole (namesWhole), the place column has room for every place line
  // (placesWhole; false when a long one is elided). For the UI tests'
  // expect-widget-property.
  bool namesWhole() const;
  bool placesWhole() const;

signals:
  void chosen(const QString& commandId);
  // Pin to (`wanted`) or Unpin from Navigation Bar chosen in a command's
  // menu (mitcad#3858).
  void navigationBarPinRequested(const QString& commandId, bool wanted);

protected:
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void hideEvent(QHideEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  Q_PROPERTY(bool keptVisible READ keptVisible)
  Q_PROPERTY(bool placeMoved READ placeMoved)
  Q_PROPERTY(bool wholeOnScreen READ wholeOnScreen)
  Q_PROPERTY(bool namesWhole READ namesWhole)
  Q_PROPERTY(bool placesWhole READ placesWhole)
  Q_PROPERTY(QString sizeCheck READ sizeCheck)

  void open(const QPoint& globalCenter, bool recent);
  // Recent Commands: a fixed size (mitcad#4104); Command Search: resized
  // freely as before.
  void setPopupSize(const QSize& size);
  void fill(const QString& text);
  void choose();
  void openRowMenu(const QPoint& at);
  // A command's menu at `globalPos`: Pin to or Unpin from Recent Commands
  // in Recent Commands, Add to or Remove from Quick Access, Pin to or Unpin
  // from Navigation Bar.
  void openMenuOf(const QString& id, const QPoint& globalPos, QWidget* over);
  void openMenuForTest(const QString& id, bool icons);
  search::PlaceCaptions placeCaptions() const;
  // A command's place line (search::placeLine), from the lines of all the
  // commands, made once for a layout and a language (mitcad#6577).
  QString placeOf(const QString& id) const;
  // The widest cell of a column over the listed rows, as the view sizes a
  // column to its contents: only the widest texts' cells are asked of the
  // view, not every row's (mitcad#6577).
  int widestListed(int column);
  // Recent Commands' grids from the pins and the history (mitcad#3803).
  void fillGrids();
  // Recent Commands' history shown: the sketch's or the model's
  // (m_sketchList, mitcad#4127).
  QStringList recentUsed() const;
  std::vector<CommandIconGrid::Entry> gridEntries(const QStringList& ids) const;
  // The sections, the note and the list shown or not, and the popup's size
  // and place in the screen's work area; `center`: centred there (on
  // opening), else its top kept.
  void layoutPopup(const QPoint* center);
  void runFromGrid(const QString& id);
  // Recent Commands' Keep visible (mitcad#3849): the window turned into a
  // window of its own or back into a popup, where it is, with its text and
  // its selected row.
  void setKeepVisible(bool keep);
  // The design window takes the keyboard back; the kept window stays.
  void returnToDesign();
  // The list filled again for the same text, its selected command kept.
  void refreshKept();
  // The handle's drag, keys and double-click.
  bool handleEvent(QEvent* event);
  // A window of its own (Keep visible), not a popup.
  bool ownWindow() const;
  // The application places the window itself (mitcad#3921,
  // commandSearchPlacesItself): not a window of its own on Wayland.
  bool placesItself() const;
  // The window dropped at `frame`: fitted to the connected screens and kept
  // as its place for this design window's session; logged.
  void placeAt(const QRect& frame, const char* how);
  // Back at the centred place over the view.
  void resetPlace();
  // A screen gone or changed: the shown window and its kept place back on
  // the connected screens.
  void refitToScreens();
  QPoint ownerCenter() const;
  // The result list's column widths (mitcad#4112, commandSearchColumns):
  // the name first, the shortcut whole, the place elided in what is left.
  void fitColumns();
  // The right edge's drag, double-click and cursor (mitcad#4112).
  bool edgeEvent(QEvent* event);
  // The popup `width` wide (fitted to its screen), its sections laid out
  // again, its top left kept.
  void applyWidth(int width);

  CommandRegistry& m_registry;
  // placeOf's lines, empty until asked and after the layout or the language
  // changed.
  mutable QHash<QString, QString> m_placeLines;
  // widestListed's texts' widths in the list's font.
  QHash<QString, qreal> m_textWidths;
  QFont m_textFont;
  // The field cleared by open(), which fills the list itself.
  bool m_opening = false;
  std::function<QString(const CommandDef&)> m_modeHint;
  std::function<QString(const CommandDef&)> m_unavailableReason;
  std::function<QString(const QString&)> m_menuCaption;
  std::function<bool(const QString&)> m_navigationBarPinned;
  QLineEdit* m_edit = nullptr;
  QTreeWidget* m_list = nullptr;
  // Recent Commands' line for an empty list (mitcad#3492).
  QLabel* m_note = nullptr;
  // Recent Commands' grids (mitcad#3803) and their headings.
  QLabel* m_pinnedLabel = nullptr;
  CommandIconGrid* m_pinned = nullptr;
  QWidget* m_recentHeader = nullptr;
  QComboBox* m_order = nullptr;
  CommandIconGrid* m_recentGrid = nullptr;
  RecentCommandPins m_pins;
  bool m_quickAccessEntries = false;
  bool m_recent = false; // opened as Recent Commands
  // The sketch's list wanted now, and shown (mitcad#4127).
  std::function<bool()> m_inSketch;
  bool m_sketchList = false;
  // Recent Commands' header (mitcad#3849): the handle and Keep visible; the
  // title and Close (mitcad#4104).
  QWidget* m_header = nullptr;
  QToolButton* m_handle = nullptr;
  QWidget* m_title = nullptr;
  QCheckBox* m_keep = nullptr;
  QAbstractButton* m_close = nullptr;
  // The heights layoutPopup gave Recent Commands (mitcad#4104): the whole
  // window and the list or the note under the field.
  int m_sectionsHeight = 0;
  int m_listHeight = 0;
  bool m_keepVisible = false;
  // Hidden and shown again by setKeepVisible (a window's flags changed):
  // not a close.
  bool m_switching = false;
  // Hidden because its design window was hidden; shown with it again.
  bool m_hiddenWithOwner = false;
  // The view's middle it last opened over, for its centred place.
  QPoint m_center;
  // Its place once moved by the handle (top left, global pixels).
  bool m_moved = false;
  QPoint m_place;
  // A drag of the handle: the pointer's offset from the window's top left,
  // and where the window was when it started (Esc puts it back).
  bool m_dragging = false;
  QPoint m_grab;
  QPoint m_dragStart;
  // The popup's width (mitcad#4112), read from the settings on opening;
  // the strip along its right edge that drags it, and a drag's state: the
  // pointer's x less the width, and the width it started with.
  int m_width = 520;
  QWidget* m_edge = nullptr;
  bool m_resizing = false;
  int m_resizeGrab = 0;
  int m_resizeStart = 0;
};

} // namespace mitcad
