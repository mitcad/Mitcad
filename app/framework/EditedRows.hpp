// SPDX-License-Identifier: MIT
#pragma once

// A list whose rows are edited one at a time (mitcad#7196: a wing's
// sections, its spars and rib groups), for rows with too many inputs to
// show them all at once as a List input does: a table with one line per
// row, the current row highlighted, and that row's inputs below it.
//
// The current row's inputs are ordinary inputs of the panel (their ids,
// headings, handles, visibility and callbacks as those of any other), so
// that a list of one row looks like no list at all. The other rows wait in
// the command's state under "<list>.<row>.<input>", as a List input's rows
// are kept, with everything the user gave them: texts, expressions, the
// parameters' names, choices, checks and picks, and what is kept with a row
// without being an input (`more`: its id). CommandState::rows and
// currentRow count the rows and tell the current one.
//
// The command puts the same EditedRows in CommandDef::editedRows; the
// session then evaluates the rows not shown, renames parameters in them,
// checks their values before a preview and shows the panel again when the
// current row changes. app/COMMANDS-3.md, "Rows edited one at a time".

#include <functional>
#include <optional>
#include <vector>

#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "Command.hpp"

namespace mitcad {

class EditedRows {
public:
  // A row the panel does not show, with a value that is none.
  struct Invalid {
    int row = 0;
    QString label; // the input's, as the row shows it
  };

  // `list`: the id of the list and of its table; `rowName`: what a row is
  // called ("Section"), translated; `inputs`: the inputs of a row, those the
  // panel shows for the current one (a List input among them keeps its rows
  // with the row: a rib group's panels); `more`: other keys of the state kept
  // with a row (its id, a choice's stored object), one ending in "*" for all
  // keys starting so.
  //   `names`: what one row is called wherever a message is about it, as its
  // line of the table says it ("Panel 3"), from a row's state (at()); unset:
  // `rowName` and its number from 1.
  using Names = std::function<QString(const CommandState& row)>;
  EditedRows(const QString& list, const QString& rowName, const QVector<InputDef>& inputs,
             const QStringList& more = {}, Names names = {});

  const QString& list() const { return m_list; }
  const QString& rowName() const { return m_rowName; }
  int count(const CommandState& state) const { return state.rows(m_list); }
  // -1 without rows.
  int current(const CommandState& state) const { return count(state) > 0 ? state.currentRow(m_list) : -1; }
  // The row's own name (`names`); empty: none, so its number tells it.
  QString nameOf(const CommandState& state, int row) const;
  // Whether a key of the state is kept with a row.
  bool takes(const QString& key) const;

  // The command's state with this row's inputs in place of the current
  // one's: what the definition is built from and the table's cells read.
  CommandState at(const CommandState& state, int row) const;

  // Makes a row the current one; the one before keeps its inputs.
  void choose(CommandState& state, int row) const;
  // A new row at `place` (0 to count) with the panel's defaults, or with the
  // inputs of `values`, a state that has them under their own ids (a stored
  // definition loaded into it; may be `state` itself). It becomes the
  // current row; the rows from `place` on shift.
  void add(CommandState& state, int place) const;
  void insert(CommandState& state, int place, const CommandState& values) const;
  // A copy of a row after it, made the current one. Its values are
  // parameters of its own: none has the name of the first row's.
  void duplicate(CommandState& state, int row) const;
  // Takes a row out; the row after it, or the last one, becomes current
  // when it was.
  void remove(CommandState& state, int row) const;
  // A row moved to another place, the rows between shifted; the current row
  // stays the same row.
  void move(CommandState& state, int from, int to) const;
  // No rows; the inputs get the panel's defaults.
  void clear(CommandState& state) const;

  // Keeps the inputs as they are as a new row's defaults (add, clear). The
  // session calls it once it has set the inputs' defaults. Without it add
  // and clear leave the inputs as they are.
  void start(CommandState& state) const;

  // The table: a choice of the row (its value the row's number from 1) whose
  // cells `cells` gives from a row's state (at()) and its place from 0. A
  // row not shown that has an invalid value has the warning icon. Choosing
  // a line calls choose(). Add withVisible, withHeading and withRowKeys, and
  // withFittedRows with the column of the row's name.
  InputDef table(const QString& label, const QStringList& headings,
                 std::function<QStringList(const CommandState& row, int index)> cells) const;

  // Where a row is in the view: a mark a click selects the row by.
  struct Place {
    int row = 0; // from 0
    gp_Pnt at;   // in the design's coordinates
    QString text{}; // in the mark; empty: the row's number from 1
    // The way off the model from `at`: the mark stands a little that way on
    // the screen, a thin line from `at` to it, clear of the handles there.
    // Unset: on `at`.
    std::optional<gp_Dir> away{};
    // With `away`: 0 for the shortest line, each number more a dot longer, so
    // that dots off places close together do not lie on each other however
    // far the view is zoomed out.
    int line = 0;
  };
  using Places = std::function<std::vector<Place>(const CommandState&, const CommandContext&)>;
  // The table with its rows' marks in the view: a numbered dot at each
  // place, the current row's filled, the others hollow; a click on one
  // chooses its row as a click on its line does. They are the toggles of
  // the table's input (InputDef::toggles, as Bend Order's numbered dots):
  // the overlay takes a press on a dot before the view does, so that the
  // selection input taking the picks gets nothing of it and stays the
  // active one; a press beside the dots goes to the view as ever. They show
  // while the table does, whatever the preview says. `places` is asked with
  // each change of the inputs, while the model is idle; a place of no row is
  // left out, one that throws leaves all out.
  //   A row may have several places, each with a dot (a rib group: one at
  // each rib), and two lists of one panel (spars and rib groups) each their
  // own dots, told apart by `text` ("S1", "R1"). Logged: `Manipulator
  // <command> <list>.<row from 1>[ (off)] "<text>" at x,y`.
  InputDef inView(InputDef table, Places places) const;

  // The first row not shown with a value the model cannot read.
  std::optional<Invalid> invalid(const CommandState& state) const;
  // Evaluates the values of the rows not shown: those without a value, or
  // `all` of them.
  void evaluate(CommandState& state, const CommandContext& context, bool all) const;
  // A parameter renamed: in the texts of the rows not shown.
  void renameParameter(CommandState& state, const QString& from, const QString& to) const;

private:
  // One value input of a row: of the row itself, or of a row of a List
  // input in it.
  struct Value {
    const InputDef* input = nullptr;
    const InputDef* list = nullptr; // null: the row's own
    int index = -1;                 // the list's row
    QString key;                    // without the row's prefix
  };
  // Those of the row whose inputs `state` has under `prefix`.
  QVector<Value> valuesOf(const CommandState& state, const QString& prefix) const;
  void store(CommandState& state) const;
  void show(CommandState& state, int row) const;
  void reset(CommandState& state) const;
  bool isInvalid(const CommandState& row, QString* label) const;
  QString prefix(int row) const { return CommandState::rowKey(m_list, row, QString()); }

  QString m_list;
  QString m_rowName;
  Names m_names;
  QVector<InputDef> m_inputs;
  QSet<QString> m_keys;
  QSet<QString> m_lists; // the List inputs among them
  QStringList m_prefixes;
};

} // namespace mitcad
