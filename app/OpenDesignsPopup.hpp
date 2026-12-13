// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QFrame>
#include <QList>
#include <QPointer>
#include <QString>

class QLineEdit;
class QListWidget;
class QListWidgetItem;

namespace mitcad {
class MainWindow;

// A line of the open designs' list (mitcad#4515).
struct OpenDesignEntry {
  enum class Kind {
    Design,    // a design: its tag dot, name, • while edited, a mark when shown
    Separator, // before the designs of the other windows
    Window,    // another window's name, over its designs
  };
  Kind kind = Kind::Design;
  QPointer<MainWindow> design;
  QString name;   // as its tab shows it, without the •
  bool modified = false;
  bool shown = false; // the design its window shows: marked
  QString folder;     // for one of two designs of the same name
  QColor dot;
};

// The open designs' list (mitcad#4515, GitHub mitcad/Mitcad#1557), a pop-up
// over the window:
// - List (Open Designs…, the ˅ after the design tabs): a search field that
//   takes the keyboard, the window's designs in tab order, then those of the
//   other MitCad windows under each window's name. Typing filters by name,
//   ignoring case; the arrow keys move; Enter or a click chooses (nothing
//   with no match); Esc closes it at once.
// - Switch (Next Design and Previous Design held, in recently used order):
//   the window's designs in that order, no search field; its keys are the
//   document frame's (DocumentFrame::switchKey), a click chooses.
// A long list scrolls and keeps the selected line in view. Logs
// "Open designs list: 'Bracket' 'Lid •' (shown) | window 'Plate': 'Plate'"
// as it shows or filters (the shown lines) and "Open designs list
// selected: 'Lid'". Its list is "openDesignsListView", its lines' texts
// the designs' names (the UI tests' document-tab-list-click).
class OpenDesignsPopup final : public QFrame {
  Q_OBJECT
public:
  enum class Mode { List, Switch };
  OpenDesignsPopup(Mode mode, QWidget* parent);
  Mode mode() const { return m_mode; }
  // The lines and the selected one (an index into `entries`, of a design;
  // -1: the shown design, else the first).
  void setEntries(const QList<OpenDesignEntry>& entries, int selected = -1);
  // The selection on the design line `entry` (an index into the entries),
  // in view; logged.
  void selectEntry(int entry);
  // A closed design's line out of the list at once.
  void removeDesign(const MainWindow* design);
  // Shown under `anchor` (its global rectangle; null: centered on
  // `over`'s top part), within the screen; Switch: centered on `over`.
  void popUp(QWidget* over, const QRect& anchor);
  // The design whose line is selected; null for none (no match).
  MainWindow* selectedDesign() const;
  // The entries' names in their order, for the log and the tests.
  QString describe() const;

signals:
  // Enter or a click on a design's line; the pop-up is closed.
  void chosen(MainWindow* design);
  // Closed without a choice (Esc, a click elsewhere, another window
  // activated).
  void dismissed();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void hideEvent(QHideEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;

private:
  void filter(const QString& search);
  // The next shown design line from the selection, `step` lines on,
  // wrapping in Switch, stopping at the ends in List.
  void moveSelection(int step);
  void choose(QListWidgetItem* item);
  void fitSize(QWidget* over);
  void logList();
  void logSelection();
  int entryOf(const QListWidgetItem* item) const;
  Mode m_mode;
  QLineEdit* m_search = nullptr;
  QListWidget* m_list = nullptr;
  QList<OpenDesignEntry> m_entries;
  bool m_done = false; // chosen or dismissed told
  QString m_loggedList;
  QString m_loggedSelection;
};

} // namespace mitcad
