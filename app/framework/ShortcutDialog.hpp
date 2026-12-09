// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QHash>
#include <QPointer>
#include <QStringList>

#include "ShortcutBindings.hpp"

class QCheckBox;
class QComboBox;
class QLabel;
class QKeySequenceEdit;
class QLineEdit;
class QTimer;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

class CommandRegistry;

// Lists every command with its context and shortcut; the shortcuts can be
// changed, cleared or set back to the defaults, and are saved in the
// settings. A command of several contexts (Command Search: Model, Sketch
// and Command Panel) is a row that expands into a row per context
// (mitcad#720): its key on the row is the key of every context ("Varies"
// when they differ), a context's row has that context's own key. With the
// context filter on one context, every command of it is one row of that
// context alone, and the Context column is hidden (mitcad#730). The
// reserved keys (fixedShortcutBindings: Ctrl+F for Search Timeline, Enter
// for OK) are read-only rows marked "(reserved)": under the command of the
// same id (Search Timeline), else after the commands. Conflicting keys are
// marked on their rows and found with Only conflicting shortcuts
// (mitcad#3804, updateConflicts).
class ShortcutDialog : public QDialog {
  Q_OBJECT

public:
  explicit ShortcutDialog(CommandRegistry& registry, QWidget* parent = nullptr);
  ~ShortcutDialog() override;

  // Opens at a command (a group menu row's Change Keyboard Shortcut…,
  // mitcad#1001): its row selected and in sight, the search cleared, the
  // keyboard on the rows (Enter records its key); logged as "Keyboard
  // Shortcuts at Sweep".
  void showCommand(const QString& id);

  // Opens on the conflicts of a key (mitcad#3804: a disabled shortcut
  // pressed, the message band's Open Keyboard Shortcuts): Only
  // conflicting shortcuts on, the context filter at `context`
  // (EveryShortcutContext: All Contexts), the search the key, which then
  // finds the rows whose conflicts are of that key alone; the first row
  // found selected. Logged "Keyboard Shortcuts showing conflicts of A in
  // Sketch: Hide/Show Constraints and Dimensions, Origins".
  void showConflicts(const QKeySequence& key, unsigned context);

  void accept() override;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  // Every command's keys: saved, or the defaults; then the rows.
  void fill(bool defaults);
  // The rows for the context filter, from the keys; the selected command
  // stays selected if it is still shown.
  void build();
  // The reserved keys' read-only rows of the context filter's contexts.
  void addReservedRows(unsigned wanted);
  // The Context column as wide as the longest context the rows show, and
  // the list no narrower than the Command column's longest name needs
  // beside it and the Shortcut column (mitcad#2096).
  void fitColumns();
  // "Keyboard Shortcuts columns: Command 318 (needs 236), Context 124,
  // Shortcut 170, dialog 600 x 520", once a resize has settled.
  void logColumns() const;
  // The row the user selected last, kept over the rows made anew
  // (mitcad#730; not replaced by the row restoreSelection() picks), and
  // selected again when its command (or reserved key) is shown.
  void rememberSelection(const QTreeWidgetItem* item);
  void restoreSelection();
  bool isReserved(const QTreeWidgetItem* item) const;
  // The keys of a row's contexts.
  ContextShortcuts keysOf(const QTreeWidgetItem* item) const;
  // The keys shown on a command's rows.
  void showKeys(const QString& id);
  void filter();
  void contextFilterChanged();
  // A row's key, in the row's contexts only: a command's row all of them,
  // a context's row its own.
  void setKey(QTreeWidgetItem* item, const QKeySequence& key);
  // Records the next key pressed for the row in its Shortcut cell.
  void record(QTreeWidgetItem* item);
  void finishRecording(const QKeySequence& key, bool keep, bool refocus);
  bool inRecorder(QObject* object) const;
  // The row of a command in one context (its own row for one context).
  QTreeWidgetItem* itemFor(const QString& id, unsigned context) const;
  QString idOf(const QTreeWidgetItem* item) const;
  unsigned contextOf(const QTreeWidgetItem* item) const;
  // The row's key for the log: the key, "Varies" or "(none)".
  QString loggedKey(const QTreeWidgetItem* item) const;
  void logRow(const QTreeWidgetItem* item) const;
  void showConflict(const ShortcutConflict& conflict);
  // The conflicts of the keys as edited (mitcad#3804): each row of a
  // command in a context where its key clashes is marked (the error
  // colour and icon on its key, the conflicts' words as its tooltip and
  // accessible description), the message above the rows lists them, and
  // Only conflicting shortcuts shows these rows. Made again with the rows
  // and after every key changed, so a conflict put right loses its marks.
  // Logged "Keyboard Shortcuts marked conflicts: none" or
  // "Keyboard Shortcuts marked conflicts: 1: <words>" when they change.
  void updateConflicts();
  // The rows the filters show, by name, for the log.
  QString shownRows() const;

  CommandRegistry& m_registry;
  QLineEdit* m_search = nullptr;
  QComboBox* m_contextFilter = nullptr;
  QTreeWidget* m_tree = nullptr;
  QHash<QString, ContextShortcuts> m_keys;    // by command, as edited
  QHash<QString, QTreeWidgetItem*> m_items;   // a command's row
  QStringList m_edited;                       // commands changed here, the latest last
  QPointer<QKeySequenceEdit> m_recorder;
  QTreeWidgetItem* m_recording = nullptr;
  QString m_selectedId;               // the row selected last: its command
  unsigned m_selectedContexts = 0;    // and the row's contexts
  bool m_selectedReserved = false;    // a reserved key's row
  bool m_restoring = false;           // restoreSelection() selecting
  int m_commandNeeds = 0;             // the Command column's room for its longest name
  QTimer* m_columnsLog = nullptr;     // logColumns() after a resize
  QLabel* m_warning = nullptr;          // the conflicts in words, hidden without any
  QCheckBox* m_conflictFilter = nullptr; // Only conflicting shortcuts (mitcad#3804)
  QList<ShortcutConflict> m_conflicts;   // of the keys as edited
  QString m_loggedConflicts;
};

} // namespace mitcad
