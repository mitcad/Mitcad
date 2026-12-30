// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QHash>
#include <QList>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>

#include "ShortcutBindings.hpp"
#include "ShortcutGroups.hpp"
#include "ShortcutSets.hpp"

class QCheckBox;
class QComboBox;
class QLabel;
class QKeySequenceEdit;
class QLineEdit;
class QPushButton;
class QTimer;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

class CommandRegistry;
struct CommandDef;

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
//
// Finding commands (mitcad#7315): a click on the Command header, or Space
// while it has the keyboard (SortHeader, mitcad#7394), sorts by name, A to
// Z, then Z to A, then not at all (sortBy); Group by toolbar puts the rows
// under foldable headings, the toolbar's tabs and their groups, and
// General for the commands on no tab (shortcutSections); the list beside the
// contexts shows all commands, those with or those without a shortcut
// (hasShortcut). The three are kept in the settings (keyboardShortcuts/…)
// and hold at the next opening. With Remember expanded rows (mitcad#7916) so
// does the folding of the headings and of the commands' rows, as the user
// left it: never what a search, a command shown or a conflict opened.
//
// The rows are those of the shortcut set chosen above them (mitcad#7316,
// ShortcutSets): MitCad Default, which has the built-in keys and is never
// changed, or one of the user's. What is changed in a set stays with it
// while another is looked at; Apply saves the changed sets and uses the one
// shown, OK the same and closes, Cancel discards what was changed since the
// last save. Save As… makes a set of the keys shown, and so does a change of
// MitCad Default, which asks for the name first.
//
// The window is modeless (mitcad#7828, app/command-notes/
// keyboard-shortcuts-open.md; MainWindow::shortcutEditor has one of each
// design window): the toolbar and the design can be used beside it, and
// nothing there changes what it shows but showCommand() and showConflicts().
// Keys saved meanwhile in another window come into it (takeSavedChanges).
class ShortcutDialog : public QDialog {
  Q_OBJECT

public:
  // `toolbarName`: a toolbar tab's or group's key as the toolbar shows it
  // (displayName), for the headings.
  ShortcutDialog(CommandRegistry& registry, std::function<QString(const QString& key)> toolbarName,
                 QWidget* parent = nullptr);
  ~ShortcutDialog() override;

  // A plain opening (mitcad#7315: the Tools menu, the command search, a
  // pinned button): the context list at `context`, so that the keys shown
  // are those that work where the user is, and grouped, the toolbar tab
  // `tab` (its key) open and in sight.
  void openAt(unsigned context, const QString& tab);

  // Goes to a command (a group menu row's Change Keyboard Shortcut…,
  // mitcad#1001; Ctrl-click, mitcad#7828), at the opening or later: its row
  // selected and in sight, the search and Only conflicting shortcuts
  // cleared, the headings over it open, the keyboard on the rows (Enter
  // records its key); logged as "Keyboard Shortcuts at Sweep". With or
  // without a shortcut: a saved With or Without Shortcuts gives way for this
  // opening. The edits stay.
  void showCommand(const QString& id);

  // Opens on the conflicts of a key (mitcad#3804: a disabled shortcut
  // pressed, the message band's Open Keyboard Shortcuts): Only
  // conflicting shortcuts on, the context filter at `context`
  // (EveryShortcutContext: All Contexts), the search the key, which then
  // finds the rows whose conflicts are of that key alone; the first row
  // found selected. Logged "Keyboard Shortcuts showing conflicts of A in
  // Sketch: Hide/Show Constraints and Dimensions, Origins".
  void showConflicts(const QKeySequence& key, unsigned context);

  // Whether something here is not saved: a key changed, a set made by Save
  // As…, or another set chosen than the one in use.
  bool hasPendingEdits() const;
  // Saves and stays open (Apply); false when a conflict or the user's answer
  // kept it from it, with nothing saved.
  bool apply();
  // Saves and closes (OK), or stays as apply() does.
  void accept() override;

signals:
  // Saved, by Apply or OK: the registry has the keys.
  void keysSaved();

protected:
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  // A set as edited here.
  struct EditedSet {
    QString name;           // empty: MitCad Default
    ShortcutOverrides from; // its keys as saved, or those of the set it was copied from
    QHash<QString, ContextShortcuts> saved; // each command's, from `from`
    QHash<QString, ContextShortcuts> keys;  // as edited
    QStringList edited;                     // commands changed here, the latest last
    QSet<QString> elsewhere;                // of those, the ones another window saved another key for
    bool read = false;                      // `saved` and `keys` made: once it is shown
    bool added = false;                     // made here by Save As…, not saved yet
    bool changed() const { return added || (read && keys != saved); }
  };
  // Apply and OK: checks the changed sets, saves them and uses the one shown.
  // The rows then show what was saved, where they are. False: nothing saved.
  bool save();
  // The keys were read from the settings again (CommandRegistry::
  // shortcutsRefreshed), saved by another window: what is not changed here
  // follows, what is changed here stays and is asked about when it is saved
  // over another key. With nothing changed here the set in use follows too.
  // Logged "Keyboard Shortcuts changed in another window: 2 shown".
  void takeSavedChanges();
  // The set's saved keys read again; the commands whose keys changed.
  QSet<QString> takeSavedKeys(EditedSet& set) const;
  // The rows of these commands with their keys, conflicts and filters, not
  // made anew: the selection, the folds and the place in the list stay.
  void refreshRows(const QSet<QString>& ids);
  // The set's keys in the rows; the edits of the one shown before stay with
  // it. Logged "Keyboard Shortcuts set: Travel".
  void showSet(int index);
  // The edits of the rows into the set shown.
  void keepEdits();
  // Save As…: a new set of the keys shown, then shown itself. `reason`: why
  // the name is asked for. False when it was cancelled.
  bool saveAs(const QString& reason);
  // Each command's default key in the set shown.
  void restoreDefaults();
  // The rows for the context filter, from the keys, sorted and grouped as
  // chosen; the selected command stays selected if it is still shown.
  void build();
  // A command's row, with its rows per context, under `heading` (none: at
  // the top).
  void addCommandRow(QTreeWidgetItem* heading, const CommandDef& def, unsigned wanted);
  // A heading with its commands and its groups' headings, under `parent`.
  void addSection(QTreeWidgetItem* parent, const ShortcutSection& section, unsigned wanted);
  // The reserved keys' read-only rows of the context filter's contexts.
  void addReservedRows(unsigned wanted);
  // The header's click or key (mitcad#7315, mitcad#7394): the Command
  // column's next order; the other columns sort nothing.
  void sortBy(int section, Qt::SortOrder order);
  void showSortIndicator();
  void showFilterChanged();
  void groupingChanged(bool on);
  // With Shortcuts and Without Shortcuts give way to All Commands for this
  // opening, the saved choice kept: a command or a conflict is shown that
  // they may hide.
  void showAllCommands();
  // The rows of the commands and of the reserved keys not under one, from
  // the top down, whatever headings they are under.
  QList<QTreeWidgetItem*> commandRows() const;
  // The first of them shown and under open headings; else the first heading
  // shown.
  QTreeWidgetItem* firstRow() const;
  // Whether a row has a key: in one of the contexts it shows, or a reserved
  // one of its own.
  bool hasShortcut(const QTreeWidgetItem* row) const;
  bool rowMatches(const QTreeWidgetItem* top, const QString& needle, bool conflictsOnly,
                  const QString& conflictKey) const;
  // While the search or Only conflicting shortcuts looks for rows, the
  // headings with one are open, the user's folding kept for after.
  bool searching() const;
  void foldHeadings();
  // How a heading is until the user folds or opens it here: as remembered,
  // else open in the toolbar's tab of the opening.
  bool openAtFirst(const QString& heading) const;
  // Whether a command's row with rows under it is open: by the user here, as
  // remembered, else `byDefault`.
  bool commandOpen(const QTreeWidgetItem* command, bool byDefault) const;
  // The user opened or folded a row: held here and, with Remember expanded
  // rows, saved.
  void foldedByUser(const QString& key, bool open);
  // Saves the folding of every row listed, as it is without a search.
  void rememberFoldsNow();
  void rememberFoldsChanged(bool on);
  // The headings and the command over a row opened.
  void reveal(QTreeWidgetItem* item);
  void showTab();
  // "Keyboard Shortcuts headings: Solid (Create, Modify); General", those
  // shown; nothing without them.
  void logHeadings() const;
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
  // A command with a key that the organization's profile locks: its rows
  // are read-only in every set.
  bool isLocked(const QTreeWidgetItem* item) const;
  // The keys of a row's contexts.
  ContextShortcuts keysOf(const QTreeWidgetItem* item) const;
  // The keys shown on a command's rows.
  void showKeys(const QString& id);
  void filter();
  void contextFilterChanged();
  // A row's key changed by the user: in MitCad Default once a copy of it is
  // saved, which then has the change.
  void changeKey(QTreeWidgetItem* item, const QKeySequence& key);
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
  // The rows the filters show, by name, for the log; at most `most` of them
  // and "…" (0: all).
  QString shownRows(qsizetype most = 0) const;

  CommandRegistry& m_registry;
  std::function<QString(const QString& key)> m_toolbarName;
  ShortcutSets m_savedSets;    // as last read from the settings
  QList<EditedSet> m_sets;     // MitCad Default, then the user's
  int m_shownSet = -1;         // of m_sets: its keys are m_keys and m_edited
  QSet<QString> m_locked;      // the commands the organization locks
  QComboBox* m_setChooser = nullptr;
  QPushButton* m_restoreDefaults = nullptr;
  QPushButton* m_apply = nullptr;     // on while hasPendingEdits()
  bool m_saving = false;              // save() writes the settings itself
  bool m_recolouring = false;         // the rows made anew for a changed theme soon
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
  QComboBox* m_showFilter = nullptr;    // All Commands, With, Without Shortcuts (mitcad#7315)
  QCheckBox* m_groupFilter = nullptr;   // Group by toolbar
  QCheckBox* m_rememberFolds = nullptr; // Remember expanded rows (mitcad#7916)
  ShortcutSort m_sort = ShortcutSort::None;
  QString m_tab;                              // the toolbar's tab at the opening: its headings open
  QHash<QString, QTreeWidgetItem*> m_headings; // by ShortcutSection::key
  QHash<QString, bool> m_folds;       // what the user opened (true) or folded, by foldKey
  // The folding remembered (Remember expanded rows), by foldKey: how the rows
  // start. Unlike m_folds it gives way to the selected row.
  QHash<QString, bool> m_remembered;
  bool m_folding = false;             // the dialog opens and folds rows itself
  QString m_selectedHeading;          // the row selected last when it is a heading
};

} // namespace mitcad
