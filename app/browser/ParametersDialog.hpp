// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QPointer>
#include <QRect>
#include <QString>

#include "../forms/HeldEdits.hpp"
#include "../framework/ParameterEdits.hpp"
#include "ConfigurationsData.hpp"
#include "EditSight.hpp"
#include "ParameterLocations.hpp"

class QCheckBox;
class QComboBox;
class QEvent;
class QKeyEvent;
class QLabel;
class QLineEdit;
class QMenu;
class QPushButton;
class QTabWidget;
class QTimer;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

class DecimalAlignDelegate;
class DesignCueRow;
class DocumentHost;
class FormPage;
class ParameterForm;
class TablesPage;

// Change Parameters: the user parameters and the model's (the
// dimensions of each feature) with their name, unit, expression, value and
// comment. Each change is a model command and an undo step at once; names,
// expressions, units and comments are edited in place (double-click or
// F2), and what the model refuses (a cycle, a unit that does not fit, an
// unknown name) stays in the cell in red with the reason. The star column
// publishes a parameter on the design's form (P9's favourites until
// mitcad#2691), and the published parameters are also listed in a
// Published group at the top; the Form tab shows that form (below). Limits (mitcad#665): Min, Max and Step are expressions edited in
// place, Strict refuses a result outside them instead of clamping it, a
// limited value is marked in its cell (`372 mm → 300 mm ▲max`, the tooltip
// says why), a parameter with a minimum and a maximum gets a slider, and
// "Only limited" shows only the parameters a limit changed. The Tables tab
// (mitcad#667) edits the design's tables that formulas look up. A column's
// header sorts the rows within their groups (mitcad#1866).
class ParametersDialog : public QDialog {
  Q_OBJECT

public:
  ParametersDialog(DocumentHost& host, QWidget* parent = nullptr);
  ~ParametersDialog() override;

  // Shows the parameters as the model has them now.
  void refresh();

  // Find in Browser and Find in Timeline on a name of a model path in the
  // grouped views (mitcad#3255), given by the browser's controller: whether
  // a place has a destination there, and going to it (a body's creating
  // feature in the timeline, a component's timeline filter). Without
  // them, no name offers either.
  struct Navigation {
    std::function<bool(const ModelPlace&)> inBrowser;
    std::function<void(const ModelPlace&)> findInBrowser;
    std::function<bool(const ModelPlace&)> inTimeline;
    std::function<void(const ModelPlace&)> findInTimeline;
  };
  void setNavigation(Navigation navigation) { m_navigation = std::move(navigation); }

  // The design whose parameters these are (mitcad#5185, mitcad#6769), given
  // by its window as its name, its tag or its Tab Color override (invalid
  // for none) changes: a row under the title bar shows its dot and name, as
  // a floated Browser's does (DesignCueRow); no row without a name. The
  // window's title is "Parameters" alone.
  void setDesignCue(const QString& design, int tag, const QColor& override);

  // Keeps the window's place, size and dragged widths as the last used ones
  // (mitcad#6043) without closing it: when another window takes the keyboard
  // and before the next design's window opens (mitcad#6701). False when
  // nothing is kept.
  bool keepWindowPlace();

  // The Form tab's edits not applied yet (mitcad#6708, GitHub
  // mitcad/Mitcad#1934; Update on each change off): "Apply the changes to N
  // parameters?" with Apply, Discard and Cancel, before what needs the
  // design or leaves the tab. None when there were none; Kept when they
  // stay held (Cancel, or the design refused them, which the form's notice
  // says): what was asked for then does not go on.
  enum class HeldAnswer { None, Applied, Discarded, Kept };
  [[nodiscard]] HeldAnswer settleHeldEdits();

  // OK, Esc and the window's close, after settleHeldEdits. Keep visible is
  // off again for the next opening.
  void done(int result) override;

signals:
  // Keep visible in the design's row (mitcad#8100): the window stays while
  // another design's tab is chosen (keepDesignWindow), or goes with its own.
  void keepVisibleChanged(bool keep);

private:
  // Limits' columns come after the first six (whose numbers test scripts
  // use); a user parameter's delete button last (mitcad#2202).
  enum Column { kName, kUnit, kExpression, kValue, kComment, kFavorite, kMin, kMax, kStep, kStrict, kSlider, kDelete };

  QTreeWidgetItem* addRow(QTreeWidgetItem* parent, const QJsonObject& parameter);
  void edit(QTreeWidgetItem* item, int column);
  void cellEdited(QTreeWidgetItem* item, int column);
  void editFormula();
  // Edit Formula for a parameter with a text (mitcad#2179): from the
  // button with the saved expression, from a cell's fx with what is typed
  // in the cell (whose editing ends first, without applying it). OK sets
  // the formula and its limits as one undo step.
  void formulaFromCell(QLineEdit* editor, const QString& name, const QString& unit, const QString& text);
  void runFormulaEditor(const QString& name, const QString& unit, const QString& text);
  void updateButtons();
  void applyFilter();
  void logLayout();
  // Narrows the wide columns towards their minimums when the window is
  // narrower than the columns want (a small screen clamps it), so that the
  // rows' delete buttons at their ends stay in view; widths the user set
  // by dragging a header's edge are kept. Every column keeps its header's
  // room and Comment takes the free width (mitcad#5572, ParameterColumns).
  void fitColumns();
  bool m_fittingColumns = false;
  bool m_columnsByUser = false;

  // The window's place, size and dragged column widths kept across
  // closes, designs and restarts (mitcad#6043, GitHub mitcad/Mitcad#1867),
  // as the Configurations window keeps its place: one place for every
  // design's Parameters window (parameters/geometry), saved when it is
  // closed and when its design window closes with it open, restored when
  // it is made and at each opening again (where any Parameters window was
  // last closed; Qt would otherwise center it over its design's window
  // again), then kept on a connected screen and within it. The widths of
  // the columns the user dragged (parameters/columnWidths, by the columns'
  // log names) come back as the widths those columns want: Comment still
  // takes the free width and a window too narrow for them narrows them as
  // any column (fitParameterColumns). A natively presented window saves
  // nothing. The first opening ever keeps the default size and the fitted
  // columns.
  void hideEvent(QHideEvent* event) override;
  void saveWindowPlace();
  // The dragged widths from the settings, unless dragged in this window.
  void readColumnWidths();
  // The window's place, size and dragged widths for the log (UI tests).
  QString placeText() const;
  QString draggedWidthsText() const;
  bool m_placed = false;        // shown on the screen once
  bool m_placeKept = false;     // its place and size came from the settings
  std::vector<int> m_keptWidths; // by parameter_columns; 0 for not dragged

  DocumentHost& m_host;
  DesignCueRow* m_designRow = nullptr; // under the title bar (mitcad#6769)
  QCheckBox* m_keepVisible = nullptr;  // at that row's end (mitcad#8100)
  // The host with its design in sight, for what changes the design or goes
  // to something in it at once: this window may be beside another design's.
  // What runs later (afterEventWhenIdle) takes m_sight.onEdit() with it.
  DocumentHost& designInSight();
  EditSight m_sight;
  // Moved off the Parameters windows kept visible, whose frames these are,
  // before it is on the screen (placeBeside); one that comes back to its own
  // place only when a title bar would lie on another.
  void placeBesideKept(const QList<QRect>& kept, bool returning);
  QTreeWidget* m_table = nullptr;
  QLineEdit* m_filter = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_formula = nullptr;
  QPushButton* m_ok = nullptr;
  bool m_building = false;
  // Edits the model refused, by "name|column": the typed text and why.
  QHash<QString, QPair<QString, QString>> m_refused;
  QString m_logged;     // the cells' places
  QString m_loggedRows; // the parameters as shown
  QString m_loggedFavorites;

  // While a sketch or a feature is edited (mitcad#564): what stays open
  // (a line above the rows), the open panel's own parameters left to it,
  // and the table read again when it is activated in another edit.
  void updateScope();
  bool event(QEvent* event) override;
  // Logs the tab the window opens on: the window is kept, and so is its
  // tab (mitcad#4492).
  void showEvent(QShowEvent* event) override;
  ParameterEditScope m_scope;
  QLabel* m_scopeNote = nullptr;
  QString m_loggedScope;
  // Expression's and Value's numbers on one decimal axis each (mitcad#566).
  DecimalAlignDelegate* m_align = nullptr;

  // Limits (mitcad#665): a model command for a cell, the slider or the
  // strict box, run after the table finished its own handling; the
  // slider of a row; what typing an expression would do; the filter.
  void submit(const QString& name, int column, const QString& text, const QString& what,
              const QJsonObject& command);
  void addSlider(QTreeWidgetItem* row, const QJsonObject& parameter);
  void previewExpression(const QString& name, const QString& text);
  QCheckBox* m_limitedOnly = nullptr;
  QString m_loggedPreview;
  QString m_loggedLimited;

  // The parameters as CSV (mitcad#666): Export's menu writes Mitcad's table
  // to a file, of the user parameters alone, for another design, or of all
  // (mitcad#6294); Import reads Mitcad's table or the .f3d application's
  // parameter table, shows what it would add, change, rename, refuse and
  // skip, and imports it as one undo step. Not while a sketch or a panel is
  // open.
  void exportParameters(bool userOnly);
  void fillExportMenu(QMenu* menu);
  void importParameters();
  QPushButton* m_import = nullptr;
  QPushButton* m_export = nullptr;

  // Configurations (mitcad#807): the options' reports (the `configure`
  // query), for an option's mark on its name and the rules' restrictions
  // shown as the limits are (in grey in Min, Max and Step, the rules in the
  // tooltip).
  void markOption(QTreeWidgetItem* row, const QJsonObject& parameter);
  configurations::Report m_options;
  QStringList m_optionRows; // for the log
  QString m_loggedOptions;
  // The tabs (mitcad#667, mitcad#4492): User Parameters and Model
  // Parameters (the table above, below), Form and Tables, the design's
  // tables of data that formulas look up (TablesPage).
  QTabWidget* m_tabs = nullptr;
  TablesPage* m_tablesPage = nullptr;

  // Sorting (mitcad#1866, GitHub mitcad/Mitcad#338): a click on a column's
  // header sorts the rows by it, again in the reverse order, a third time
  // back to the creation order. Rows sort within their group; the groups
  // and Model Parameters' features keep their order. The column and order
  // are kept in the settings (parameters/sort) for the next opening. A row
  // renamed or added is selected where the sort puts it.
  void sortBy(int column, Qt::SortOrder order);
  void logOrder();
  int m_sortColumn = -1; // creation order
  Qt::SortOrder m_sortOrder = Qt::AscendingOrder;
  QString m_select;      // the row to select at the next refresh
  QString m_loggedOrder; // the rows' order as shown, told on each opening

  // Groups of user parameters (mitcad#2180): under User Parameters each
  // group is a collapsible row with its parameters and subgroups (the
  // sort orders them within it); ungrouped parameters stay directly under
  // User Parameters, and Favorites stays a view across the groups. New
  // Group… makes one (in the selected group); a group row is renamed in
  // place (double-click or F2) and deleted with Delete (asked only when
  // it holds parameters, which move up a level). Parameters move by drag
  // onto a group row or onto User Parameters, and by the context menu's
  // Move to Group ▸. The filter matches group names too; the collapsed
  // groups are kept per design for the session.
  void newGroup();
  void renameGroup(const QString& path, const QString& name);
  void deleteGroup(const QString& path);
  void moveToGroup(const QStringList& names, const QString& group, ShowDesign show = {});
  void showContextMenu(const QPoint& at);
  void groupExpansionChanged(QTreeWidgetItem* item, bool expanded);
  // The user parameters selected (each once, Favorites' rows too).
  QStringList selectedUserParameters() const;
  // Move to User Parameters of model parameters, a feature's or a sketch
  // dimension's (mitcad#4788): `move_to_user_parameters`, one undo step;
  // the model's refusal in the message line.
  void moveToUserParameters(const QStringList& names);
  // The model parameters selected (each once; a driven dimension's
  // measured value is none).
  QStringList selectedModelParameters() const;
  // The group a new parameter or group goes in: the selected group row's,
  // or the group of the selected user parameter; empty for none.
  QString selectedGroup(bool ofParameter) const;
  // A name for a new group in `parent` from the user; empty when cancelled.
  QString askGroupName(const QString& title, const QString& parent,
                       const std::function<QString(const QString&)>& make);
  QPushButton* m_newGroup = nullptr;
  QStringList m_groupPaths; // every group, a parent before its subgroups

  // Adding and deleting in the table (mitcad#2202, GitHub
  // mitcad/Mitcad#512). User Parameters ends in one empty row ("New
  // parameter"), last whatever the sort and hidden while the search or
  // Only limited filters the rows. Its Name, Unit (the design's length
  // unit first), Expression and Comment are typed in place; Tab goes Name,
  // Expression, Comment, Unit and round (Shift+Tab back). Enter, or leaving
  // the row with a name and an expression, makes it a user parameter (one
  // undo step) and a new empty row takes the keyboard; what the model
  // refuses stays typed in the row, with the reason in the message line.
  // Each user parameter's row ends in a delete button, disabled with what
  // uses the parameter in its tooltip; deleting is undone as any change.
  //
  // A group's Add User Parameter (mitcad#4495, GitHub mitcad/Mitcad#1575):
  // each draft has its destination, `group`: empty for the row at the end
  // of User Parameters, a group's full path for a row at the top of that
  // group (after its subgroups), whose parameter `add_parameter` makes in
  // the group. One draft is typed in at a time (m_new); the others keep
  // what was typed in them, each in its own row (m_drafts), and a group's
  // draft with nothing typed is dropped when another one takes over.
  struct NewRow {
    QString group;
    QString name;
    QString unit; // the model's unit: empty for Number
    bool unitChosen = false; // else the design's length unit
    QString expression;
    QString comment;
    QString refusal; // the model's reason, in words
    // The message line its last refusal or cancel put there, cleared from
    // the line when the row is typed in again while the line still says it
    // (mitcad#3049).
    QString message;
    // Whether anything was typed in it that a takeover must keep.
    bool typed() const { return !name.isEmpty() || !expression.isEmpty() || !comment.isEmpty(); }
  };
  // The new row's refusal or cancel said in the message line, and that line
  // taken away again when the row changes while the line still says it
  // (mitcad#3049).
  void setNewRowMessage(const QString& text);
  void clearNewRowMessage();
  // The row of the draft typed in now (m_new), wherever it is.
  QTreeWidgetItem* newRow() const;
  QSet<QString> takenNames() const;
  void addNewRow(QTreeWidgetItem* users, const QString& after);
  // A draft's row, not yet in the table (mitcad#4495).
  QTreeWidgetItem* makeDraftRow(NewRow& draft);
  // The draft for `group` made the one typed in (mitcad#4495): the one
  // typed in before is kept with its destination when anything was typed
  // in it (User Parameters' always). False when it already was.
  bool activateDraft(const QString& group);
  // The draft for `group`: m_new's or a kept one's; null for none.
  NewRow* draftOf(const QString& group);
  void newRowEdited(QTreeWidgetItem* item, int column);
  void newRowEditorClosed(int column, int hint);
  void createFromNewRow(bool asked, ShowDesign show = {});
  // The draft for `group` made a parameter in that group (mitcad#4495),
  // also when another draft is typed in meanwhile. `show`: from the edit
  // that led to it, when that was before; else from now.
  void createFromDraft(bool asked, const QString& group, ShowDesign show = {});
  QHash<QString, NewRow> m_drafts;          // the drafts not typed in now, by destination
  QHash<QString, QString> m_loggedDraftRows; // the groups' drafts as last told
  // Edit Formula for the empty row (mitcad#2290), from its Expression
  // cell's fx (whose editing ends first, without applying it) or the
  // Edit Formula… button, with `text`: OK makes the row a parameter with
  // the window's formula as Enter would (one undo step; without a name the
  // row keeps the formula and the message line asks for one), Cancel makes
  // nothing. While the window is open, the cell's editor closing makes no
  // parameter of the row (m_newRowFormula).
  void formulaForNewRow(QLineEdit* editor, const QString& text);
  void runNewRowFormula(const QString& text);
  bool m_newRowFormula = false;
  void addDeleteButton(QTreeWidgetItem* row, const QJsonObject& parameter);
  void deleteParameter(const QString& name);
  // The message line under the table, which takes no room while empty.
  void setMessage(const QString& text);
  NewRow m_new;
  // The new empty row's cell edited at the next refresh: Name after a
  // parameter was made, Expression after Enter on a name without one
  // (mitcad#3458); -1 for none.
  int m_editNewRow = -1;
  int m_loggedNewHidden = -1;
  QString m_loggedNewRow;
  QString m_loggedInUse;
  QString m_loggedHeld; // the slider value last told during a drag

  // Parameter forms (mitcad#2691, docs/parameter-forms.md): the Form tab
  // shows the design's own form as its user sees it (the `form` query in
  // a ParameterForm, whose edits run `configure` here, one undo step each),
  // and Form Properties… (a parameter's or a group's row, a field's or a
  // section's context menu) edits how a parameter or a group shows on it.
  // The ★ column publishes a parameter (`published`, which replaces
  // `favorite`); its section at the top is Published.
  QString refreshForm();
  void formEdited(const QJsonObject& command);
  bool runFormCommand(const QJsonObject& command, const ShowDesign& show);
  void openFormProperties(const QString& name);
  void openGroupFormProperties(const QString& group);
  void runFormPropertiesCommands(const QString& subject, const QJsonArray& commands);
  void showFormMenu(const QString& name, const QString& group, const QPoint& global);
  void logFormScrollBar();
  FormPage* m_formPage = nullptr;
  std::optional<bool> m_loggedFormBar; // the Form tab's scroll bar shown, as last told
  ParameterForm* m_form = nullptr;

  // Several edits applied together (mitcad#6708, GitHub mitcad/Mitcad#1934).
  // The bottom row's Update on each change on the Form tab (the setting
  // parameters/updateAtOnce, on by default): on, each edit of the form is a
  // command and an undo step of its own. Off, the edits are held
  // (forms/HeldEdits): the form is asked with their values, so that what it
  // shows and allows and the rules' warnings and refusals follow them
  // without computing the design, and each field that shows another value
  // than the design's is marked. Apply
  // Changes sends one `configure` with all of them: one computation, one
  // undo step; a refusal keeps them. Revert Changes drops them. Leaving the
  // tab, closing the window or a command that needs the design asks first
  // (settleHeldEdits); a preset, which sets its values in one update, too.
  // A change of the design made meanwhile elsewhere keeps them, tried on
  // the design as it is then.
  void tryHeldEdits();
  void updateHeldRow();
  void setUpdateAtOnce(bool on);
  bool applyHeldEdits(ShowDesign show = {});
  void revertHeldEdits();
  forms::HeldEdits m_held;
  QJsonObject m_heldAnswer; // the form query's answer for them, empty without any
  bool m_heldUntried = false; // an edit held since the form was last asked
  bool m_updateAtOnce = true;
  bool m_askingHeld = false;
  QCheckBox* m_updateAtOnceBox = nullptr;
  QLabel* m_unapplied = nullptr;
  QPushButton* m_revertChanges = nullptr;
  QPushButton* m_applyChanges = nullptr;
  QWidget* m_shownTab = nullptr; // the tab shown, before a change of it
  QString m_loggedHeldEdits = QStringLiteral("none");

  // Undo, Redo and Delete in the window (mitcad#3177, GitHub
  // mitcad/Mitcad#1106 and #1107). While the table has the keyboard and no
  // cell is edited, the main window's Undo and Redo keys (as configured)
  // undo and redo the design's steps there, as in the main window (an open
  // panel's own steps first); a cell's editor keeps them for its text. A
  // user parameter's row has Delete on its context menu and the Delete key
  // (also Backspace on macOS) deletes the selected rows, as their delete
  // buttons do: one undo step, refused with the buttons' reason while one
  // of them is in use or held by the open panel (the menu's Delete then
  // disabled with that reason as its tooltip). On a group's row the key is
  // its menu's Delete.
  enum class TableKey { None, Undo, Redo, Delete };
  TableKey tableKey(const QKeyEvent* key) const;
  void pressTableKey(TableKey key);
  void deleteSelectedRows();
  // Why the parameters cannot be deleted now (their delete buttons'
  // tooltip), empty when they can.
  QString deleteRefusal(const QStringList& names) const;
  // Deletes the user parameters, one undo step; `by` says how, for the log.
  void deleteParameters(const QStringList& names, const QString& by);

  // Add User Parameter beside New Group… (mitcad#3269, GitHub
  // mitcad/Mitcad#1053): the empty row brought into view and its Name
  // edited, however long the list. User Parameters is opened when it was
  // closed; a search or Only limited, which hide the row, is cleared first
  // (the button's tooltip says so while they do) and the message line says
  // what was cleared. What the row holds stays typed.
  void addUserParameter();
  // A group's Add User Parameter (mitcad#4495, GitHub mitcad/Mitcad#1575):
  // as the button, with the draft at the top of the group given by its
  // full path; the group and the groups around it opened when closed.
  // `group` empty: the button's row at the end of User Parameters.
  void addUserParameterIn(const QString& group);
  void updateAddParameterTip(bool rowHidden);
  QPushButton* m_addParameter = nullptr;

  // Grouping by model location or by parameter name (mitcad#3255, GitHub
  // mitcad/Mitcad#957; ParameterLocations.hpp). Two lists above the table:
  // Standard view (the default, No grouping until mitcad#4492: the table
  // as without it, with the user's own groups), Group by model location or Group by parameter name, and
  // the scope, User parameters or All parameters (disabled while not
  // grouped). Both views come from the model's `parameter_locations`
  // answer and are read again at each refresh, so they follow a sketch
  // edited meanwhile. By model location a heading row stands for each
  // place (a model path from child to parent, another parameter's
  // formula, another stored use) with the parameters it uses under it,
  // the unused ones under Not Used at the end; by name each parameter's
  // row is the heading of its uses' rows (No uses for none). The headings
  // and the uses sort by their labels in the sort's direction, the
  // parameters by the table's sort. Every parameter's row is the editable
  // row of the table, wherever it is. With User parameters the model
  // parameters stay under their features in Model Parameters; with All
  // parameters each parameter tab groups its own kind (mitcad#4492). The choice is kept per
  // design (ParameterGroupingChoice::load), and the heading rows opened or
  // closed are kept per design for the session. A right-click on a name of
  // a model path offers Find in Browser and Find in Timeline when it has
  // them (elsewhere on the row: each name's, ParameterPathMenu.hpp); a row
  // without a model place offers none.
  void followDesign();
  void chooseGrouping(const ParameterGroupingChoice& choice, const QString& by);
  void updateGroupingControls();
  // The grouped rows of one kind (`models`: the model parameters, else
  // the user parameters) in `section`, their headings' log parts added to
  // `logged`; the first row of `current`, if any.
  QTreeWidgetItem* addGroupedRows(QTreeWidgetItem* section, const QJsonArray& parameters,
                                  const std::vector<int>& order, bool models,
                                  const QHash<QString, QVector<ParameterReference>>& locations,
                                  const QString& current, QStringList& logged);
  QTreeWidgetItem* addHeadingRow(QTreeWidgetItem* parent, ParameterHeading::Kind kind, const QString& key,
                                 const QString& label, const ModelPath& path, const QString& detail);
  bool showPathMenu(QTreeWidgetItem* item, const QPoint& at);
  QComboBox* m_groupBy = nullptr;
  QComboBox* m_groupScope = nullptr;
  ParameterGroupingChoice m_grouping;
  bool m_groupingRead = false;   // read for a design yet
  QString m_groupingDesign;      // the design whose choice m_grouping is
  QString m_groupingFile;        // and its file then
  QHash<QString, ModelPath> m_paths; // the heading rows' paths by their keys
  Navigation m_navigation;
  QString m_loggedGrouped;       // the grouped view as shown

  // User Parameters and Model Parameters (mitcad#4492, GitHub
  // mitcad/Mitcad#1572): two tabs for the one table, each showing its kind
  // of parameter. The table's pane (its row of buttons and lists, the rows
  // and the message line) moves to the parameter tab shown; the other
  // tab's sections are hidden (applyFilter): User Parameters shows
  // Published, User Parameters with its groups and the empty row, Model
  // Parameters the model's parameters under their owners. Grouped with
  // All parameters, each tab's section holds its own kind's grouped rows.
  // Add User Parameter and New Group… are User Parameters' only.
  enum class ParameterPage { User, Model };
  void showParameterPage(QWidget* page);
  // Whether a row's section is on the parameter tab shown.
  bool onPage(const QTreeWidgetItem* item) const;
  ParameterPage m_page = ParameterPage::User;
  QWidget* m_userPage = nullptr;
  QWidget* m_modelPage = nullptr;
  QWidget* m_tablePane = nullptr;

  // The tabs dragged into another order (mitcad#4492): kept as a user's
  // setting (parameters/tabOrder) by the pages' own names (user, model,
  // form, tables), restored when the window opens.
  static QString pageId(const QWidget* page);
  QString tabLabel(const QWidget* page) const;
  void saveTabOrder();
  void tabShown(int index);

  // Search across the tabs (mitcad#4492; the interaction of Preferences'
  // search): above every tab, it filters both parameter tables as before
  // (names, comments, groups, uses; Only limited still applies) and finds
  // the Form's shown labels, help and values and the Tables' names,
  // comments, column labels and cells (ParametersSearch). Every matching
  // tab's title takes the search's colour; the tab shown stays when it
  // matches, else the first matching tab in the tabs' order opens, and its
  // first hit is brought into view. The keyboard stays in Search.
  // Cleared, the marks go and each page is as without a search.
  void searchTabs(bool open);
  void revealHit(QWidget* page);
  bool m_searching = false; // a tab opened by the search keeps the keyboard in Search
  QString m_loggedSearch;

  // A parameter's row into the sketch's value field (mitcad#4577, GitHub
  // mitcad/Mitcad#1593). While a sketch drawing tool's value field or a
  // dimension's value editor of this window's design has the keyboard of
  // the design's window (ParameterFieldOptions::rowInsert), a single
  // click on a parameter's row (any group, User or Model Parameters, the
  // grouped views' too; not on its ★, Strict, slider or delete button, nor
  // with Ctrl or Shift) also puts the parameter's name into that field,
  // once the time for a double-click has passed without a second click: a
  // double-click edits the cell as before and inserts nothing. The field
  // checks it (ParameterField::insertFromParameterRow) and gets the
  // keyboard back, staying open for more; what it refuses is said in the
  // message line, the field left as it was. Group, section, heading and
  // new rows insert nothing, and nor does a click while no such field has
  // the keyboard (the row is only selected, as before). The field is
  // looked up at the click and again when the time is up: a field closed
  // meanwhile (its tool or editor ended, another design shown) gets
  // nothing. A slow second click renames no row while such a field waits.
  QLineEdit* rowInsertTarget() const;
  void rowClicked(QTreeWidgetItem* item, int column);
  void insertClickedRow();
  QTimer* m_rowInsert = nullptr;
  QString m_rowInsertName;
  QPointer<QLineEdit> m_rowInsertField;
  qint64 m_lastDoubleClick = -1; // ms since the epoch, for the release after it
  QString m_rowInsertMessage; // the refusal the message line shows
};

} // namespace mitcad
