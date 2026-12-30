// SPDX-License-Identifier: MIT
#pragma once

#include <memory>
#include <optional>
#include <vector>

#include <QColor>
#include <QHash>
#include <QPair>
#include <QPoint>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "CommandPresenter.hpp"
#include "InputPicks.hpp"

class QAbstractButton;
class QAction;
class QComboBox;
class QEvent;
class QFormLayout;
class QHBoxLayout;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QListWidget;
class QMenu;
class QPushButton;
class QSlider;
class QTimer;
class QToolButton;
class QTreeWidget;
class QVBoxLayout;

namespace mitcad {

class BusyMark;
class WrappingButtonBox;
class CommandMessage;
class CutTargetsPanel;
class FeatureNameField;
class ListLineLayout;
class NoteRow;
class PickHoverWatch;
class FieldHoverWatch;
class ResultRows;
class TitleRowField;

// A window action's property (mitcad#3236): its keys run it also while a
// value field the panel gave the keyboard by itself has it, until the field
// is typed into, clicked or left (Hide/Show Bodies' V over a sketch
// command's panel). Other fields take the keys as letters.
inline constexpr char kPassesUntouchedFields[] = "mitcadPassesUntouchedFields";

// The panel of a feature command, generated from its inputs: a title, one
// row per input, a message line and OK and Cancel. It shows the state;
// CommandSession changes it.
//
// Inputs are named by their keys in the command state: an input's id, or
// "<list>.<row>.<id>" for the inputs of a list's rows (fillet sets, hole
// positions), whose rows the panel adds and removes as the state's count
// of rows changes.
class CommandPanel : public QWidget, public CommandPresenter {
  Q_OBJECT

public:
  CommandPanel(const CommandDef& def, const CommandState& state, bool editing,
               QWidget* parent = nullptr);
  ~CommandPanel() override;

  // The design's length unit ("mm", "in"): Make Default keeps a length
  // typed without a unit with it (mitcad#7325).
  void setLengthUnit(const QString& unit) { m_lengthUnit = unit; }

  // Counts, checks, choices, list rows and which rows are shown.
  void refresh(const CommandState& state) override;
  void setPreviewReport(const QJsonObject& report) override;
  void setPreviewComputing(bool computing) override;
  void setActiveSelection(const QString& key) override;
  // A problem with one input, under it; empty clears it.
  void setInputError(const QString& key, const QString& message) override;
  // The value an expression evaluates to, under its field.
  void setValueHint(const QString& key, const QString& hint) override;
  void setNoteTip(const QString& key, const QString& tip) override;
  void setPlaceholder(const QString& key, const QString& text) override;
  // The line after a folded section's heading (InputDef::headingSummary,
  // mitcad#2691); logged "Panel <command> section <heading> summary: <text>".
  void setHeadingSummary(const QString& key, const QString& text) override;
  // The panel's tabs (CommandDef::tabs; CommandPanelTabs.cpp). `tabbed`:
  // it has tabs and they are on (setTabsOn, kept for all panels under the
  // setting panelTabs/on). The tabs with an input shown now, the one shown,
  // and those with an error under one of their inputs. setTab shows one;
  // `byUser` keeps it for the next edit. Logged "Panel <command> tab <id>",
  // "Panel <command> tabs on" and "… off".
  const CommandDef& definition() const { return m_def; }
  bool hasTabs() const { return !m_def.tabs.isEmpty(); }
  bool tabbed() const { return m_tabsOn && hasTabs(); }
  void setTabsOn(bool on);
  QVector<PanelTab> shownTabs() const;
  QString currentTab() const { return m_tab; }
  bool tabHasError(const QString& id) const;
  // The height its card keeps room for when the rows shown ask for
  // `height` at `width`: the tallest tab's, so that OK and Cancel stay
  // where they are from tab to tab.
  int steadyHeight(int height, int width);
  // The height of the tabs beside the card (PanelTabRail), 0 without any:
  // the card is no lower than they are.
  int tabsHeight() const { return tabbed() ? m_tabsHeight : 0; }
  void setTabsHeight(int height) { m_tabsHeight = height; }
  void setTab(const QString& id, bool byUser = false);
  // The tab shown as the keyboard reaches it (PanelTabRail): a stop of the
  // panel's Tab order before the first input on a tab.
  void setTabStop(QWidget* tab) { m_tabStop = tab; }
  // The values under every tab (CommandDef::tabStrip).
  void setTabStrip(const QStringList& values) override;
  void showTabOf(const QString& key) override;
  QStringList tabStrip() const { return m_tabStrip; }
  // Where an empty field's Auto value comes from, as its tooltip
  // (mitcad#2813).
  void setAutoSource(const QString& key, const QString& source) override;
  // The command's status line: an error, or a hint when `error` is false.
  void setMessage(const QString& message, NoticeLevel level) override;
  // The button under the message (mitcad#1634: Activate <component>);
  // logged "Panel <command> message action <text> at x,y" with the places.
  void setMessageAction(const QString& text, const QString& tooltip) override;
  // The prompt under the title (CommandDef::pickPromptAbove, mitcad#3467):
  // logged "Panel <command> prompt: <text>" and "Panel <command> prompt
  // cleared", its place "Panel <command> prompt at x,y" with the inputs'.
  bool setPickPrompt(const QString& prompt) override;
  // The busy mark beside OK and Cancel while a preview computes
  // (mitcad#1907): shown after BusyMark::kDelayMs, taking no room of its
  // own; logged "Panel <command> busy: <text>, panel WxH", then "Panel
  // <command> busy mark shown after <ms> ms: <text>, panel WxH" and "…
  // busy mark hidden after <ms> ms, panel WxH" (or "… busy ended after <ms>
  // ms, mark not shown, panel WxH").
  void setBusy(const QString& text) override;
  // An inspection's answer (Measure, Interference): its text, or its rows
  // of names and values where it has them (Measure, mitcad#1010:
  // ResultRows, right under the inputs).
  void setResult(const QString& text) override;
  void setInspection(const Inspection& result) override;
  void setResultHighlighted(const QString& key) override;
  void setResultsChosen(const QStringList& keys) override;
  // The row of the input whose arrow the pointer is on in the view
  // (mitcad#3833): a HoverFill band under its label and field while the
  // row shows, logged "Panel <command> input <key> highlighted" (with ",
  // its row not shown" for a hidden, folded one) and "Panel <command>
  // input highlight none".
  void setInputHighlighted(const QString& key) override;
  // OK's; a panel with only Close (CommandDef::closeOnly) keeps Close
  // enabled.
  void setOkEnabled(bool enabled) override;
  // OK and Cancel, for a page that keeps them in view under the inputs it
  // scrolls (mitcad#655: 3D Print's Send and Cancel in the Floating card);
  // the caller lays them out. Null after the first call.
  QWidget* takeButtons();
  // The third button's own keys (CommandDef::okThen, mitcad#7113), for the
  // window to have while the panel is open: on when the button is, gone
  // with the panel. Null without such keys.
  QAction* okThenKeys() const { return m_okThenKeys; }
  // Puts the keyboard into the first value field shown; false if none.
  bool focusFirstValue() override;
  // Puts the keyboard into a value field by its key, its text selected
  // whole, opening a folded section it is in; false if not shown or
  // disabled.
  bool focusValue(const QString& key) override;
  // As focusValue, marked as given (mitcad#4142): its first key that types
  // goes to givenValueTyped, as the first value field's does.
  bool focusValueGiven(const QString& key) override;
  // The field's kAutoFocused property (mitcad#6689).
  bool keyboardGiven(const QString& key) const override;
  // The fields of stepFocus, hidden and disabled ones marked (mitcad#5623);
  // not the title row's settings button.
  std::vector<TabStop> tabStops() const override;
  // One of them given the keyboard as stepFocus gives it, a value field
  // marked as given; logged "Panel <command> <Tab|Shift+Tab> from the 3D
  // View: <key>".
  bool focusTabStop(const TabStop& stop, bool back) override;
  // The keyboard to the first stop of an answer with row commands
  // (ResultRows::tabStops, mitcad#7579), as Tab from the 3D view brings it;
  // logged "Panel <command> Tab from the 3D View: <stop>" ("header <title>",
  // "result <key>"). False, and the keyboard stays, without such an answer.
  bool focusResultRows();
  // The label of a value edited over the 3D view (mitcad#3828): in the
  // accent and underlined while `on`, its width unchanged; logged as
  // "Panel <command> label <key> highlighted: <label>" and "… unhighlighted".
  void setInputEditedInView(const QString& key, bool on) override;
  // A parameter's name picked in the view, at the field's cursor (mitcad#250).
  bool insertIntoValue(const QString& key, const QString& text) override;
  // The message, the result, OK and the notes as shown (live MCP, mitcad#265;
  // CommandPanelState.cpp).
  QJsonObject shownState() const override;
  // Logs where the inputs are, for UI tests.
  void logLayout() const override;
  // Where logLayout logs an input ("key", or "key=value" for a choice's
  // icon button), for live MCP's ui_click (mitcad#1735).
  std::optional<QPoint> inputPlace(const QString& key) const override;
  // What the page shows of an input's control, and the page scrolled to
  // show it (mitcad#3801: a tutorial step's target; ShownPart.hpp).
  QRect inputShownRect(const QString& key) const override;
  bool revealInputInView(const QString& key) override;
  // Its OK (Close) and the whole panel as the screen shows them
  // (mitcad#3862).
  QRect okShownRect() const override;
  QRect shownRect() const override;
  // A button for `action` at the end of the title row, its place logged as
  // "Panel <command> <id> at x,y" with the action's command id's last part
  // (mitcad#564: Change Parameters while the panel stays open;
  // CommandPanelHeader.cpp).
  void addHeaderAction(QAction* action);
  // A button of its own at the end of the title row, named and logged as
  // addHeaderAction's by `id`, that the keyboard reaches: a stop of the
  // panel's Tab after every field, in the order added (stepFocus;
  // mitcad#6317: the card's settings button; PanelTabsButton before it).
  // The panel takes it over. Its focus policy and keys are its own.
  void addHeaderStop(QToolButton* button, const QString& id);
  // The feature's name after the command's name in the title row, on a line
  // of its own under it while the row has no room (mitcad#6699;
  // CommandPanelHeader.cpp). The first stop of the panel's Tab, logged as
  // "name"; its place is logged as "Panel <command> name at x,y" and what
  // it shows untouched as "Panel <command> name: Extrude3".
  void setFeatureName(const FeatureName& name) override;
  void editBecameNew() override;
  // Logs the title row's buttons in their order, left to right, by the ids
  // addHeaderAction names them by ("Panel Extrude title row: parameters,
  // settings, help"; mitcad#5827: Help last, the settings button before it).
  void logTitleRow() const;
  // A section of the command's own under the result and the message,
  // above the buttons (Measure's actions and history, mitcad#648,
  // mitcad#1010; CommandPanelHeader.cpp): `places` gives the lines
  // logLayout adds for it ("<what> at x,y").
  void addSection(QWidget* section, std::function<QStringList()> places = {});
  // The panel's rows and a section's own rows in one label column and one
  // control column (mitcad#5567: Place Component's inputs above its options
  // form; CommandPanelHeader.cpp). inputControlsNeed is where the panel's
  // fields need to start, from its rows' left: the widest label of its
  // rows beside their fields (hidden ones too) and the spacing after it.
  // alignInputs takes the section's columns back, in `reference`'s
  // coordinates: its controls start at `controlsStart` and end at
  // `controlsEnd`; the panel's labels then reach to where its fields start
  // at that x and its rows end at `controlsEnd`, once the panel is laid
  // out (a negative start puts them back). Logged "Panel <command> input
  // columns from <x> to <x>" (in the panel's coordinates) when they change.
  // mitcad#5731: inputFieldsNeed is the least width the widest of those
  // fields needs beside its label (the rows shown now); `inLine` false puts
  // every such row's label above its field (the section's rows are stacked,
  // or the panel's do not fit its column), the fields then ending at
  // `controlsEnd`, logged "Panel <command> inputs under their labels,
  // ending at <x>". inputNeedsChanged says when inputControlsNeed or
  // inputFieldsNeed changed (a row shown or hidden).
  int inputControlsNeed();
  int inputFieldsNeed();
  void alignInputs(const QWidget* reference, int controlsStart, int controlsEnd, bool inLine = true);

signals:
  // The tabs shown, the one chosen, their errors or the strip changed.
  void tabsChanged();
  // inputControlsNeed or inputFieldsNeed changed (mitcad#5731).
  void inputNeedsChanged();
  void textEdited(const QString& key, const QString& text);
  // Enter or the focus left a value field.
  void valueCommitted(const QString& key);
  void choiceChanged(const QString& key, const QString& value);
  void checkChanged(const QString& key, bool checked);
  void selectionActivated(const QString& key);
  void selectionCleared(const QString& key);
  // An ordered selection's item moved or was taken out.
  void itemMoved(const QString& key, int from, int to);
  void itemRemoved(const QString& key, int index);
  void rowAdded(const QString& list);
  void rowRemoved(const QString& list, int index);
  // A row moved up or down (InputDef::orderedRows, mitcad#2506).
  void rowMoved(const QString& list, int from, int to);
  // The button beside a choice (InputDef::onButton).
  void buttonClicked(const QString& key);
  // A note row's button (InputDef::onNoteAction, mitcad#655).
  void noteActionClicked(const QString& key, int index);
  void accepted();
  // Shift + click on OK (CommandDef::okAgain, mitcad#2670).
  void acceptedAgain();
  // The third button (CommandDef::okThen, mitcad#7113).
  void acceptedThen();
  void rejected();

protected:
  // The accent-coloured controls follow the palette.
  void changeEvent(QEvent* event) override;
  // A value field taking the keyboard or losing it (mitcad#250); the
  // panel, its fields or a widget it is in moving (mitcad#528); Tab and
  // Shift+Tab in a field (stepFocus, mitcad#1181).
  bool eventFilter(QObject* watched, QEvent* event) override;
  void showEvent(QShowEvent* event) override;

private:
  void applyControlStyles();

  struct Row {
    const InputDef* input = nullptr;
    QString key;
    QString list; // the list whose row it is in, if any
    int index = -1;
    QFormLayout* form = nullptr; // the form it is a row of; none in a table's line
    QLabel* label = nullptr;
    QWidget* field = nullptr;    // what the form shows on the right
    QWidget* title = nullptr;    // a list's name above its rows
    // The section heading above the row (InputDef::heading): its line, the
    // button with the folding arrow and the heading's text, and the line
    // after it while the section is folded (headingSummary, its text as
    // given), mitcad#2691.
    QWidget* heading = nullptr;
    QToolButton* headingButton = nullptr;
    QLabel* headingSummary = nullptr;
    QString summaryText;
    bool folded = false;
    // The key of the input whose heading's section the row is in; empty
    // for none.
    QString section;
    // Whether its input is shown at the last refresh (folded or not): a
    // heading shows while any row of its section does.
    bool shownNow = false;
    QLabel* note = nullptr;      // error or value under the field
    QPushButton* select = nullptr;
    QToolButton* clear = nullptr;
    QListWidget* order = nullptr; // an ordered selection's items, or any of several while one is gone
    QWidget* picks = nullptr;     // `order` with its buttons (mitcad#1780)
    // The button that opens and closes the list of picks of an input of
    // several picks that is not ordered, and the row of the list under
    // the pointer (mitcad#2064).
    QToolButton* picksToggle = nullptr;
    PickHoverWatch* pickHover = nullptr;
    // The ✕ beside the list that removes its chosen pick (mitcad#5437:
    // enabled only while one is chosen, updateRemovePick).
    QToolButton* removePick = nullptr;
    // The pointer over the selection button (mitcad#4636): the field's
    // picks drawn in its colour meanwhile.
    FieldHoverWatch* fieldHover = nullptr;
    bool missingShown = false;    // the chip shows gone (or noticed) picks, its list open by itself
    // The colour the chip shows its marked picks in (mitcad#5895): "error"
    // for gone picks or picks an error is about, "warning" for picks a
    // warning is about; empty for none.
    QString markShown;
    // The selection button's own caption while it does not take the picks
    // (its count, its picks by name, what an empty input stands for), and
    // whether it is that of an empty input or lists the picks; while the
    // input takes the picks the button says Selecting… with it
    // (showSelectCaption, mitcad#3541).
    QString selectCaption;
    bool selectEmpty = true;
    bool selectHasEmptyCaption = false; // emptyShows gives the empty row a meaning
    bool selectListed = false;
    int selectCount = 0;        // its picks
    bool selectMissing = false; // some of them gone
    QStringList selectTexts;    // what the button was given: its texts longest first, then its own
    QString spokenLabel;        // what the names of a selection's button and a tile start with (mitcad#7923)
    QLineEdit* edit = nullptr;
    bool parameterShown = false; // its label and tooltip name the parameter it edits
    QPlainTextEdit* lines = nullptr; // a text of several lines (InputDef::multiLine)
    QSlider* slider = nullptr; // beside a value field (InputDef::withSlider)
    InputDef::SliderSpan sliderSpan; // its ends and marks as shown (InputDef::sliderSpanFor, mitcad#7238)
    int leftAt = -1; // the cursor as the field lost the keyboard
    // A value field's mark (InputDef::markFor, mitcad#980), in the field;
    // the mark it shows.
    QAction* mark = nullptr;
    FieldMark shownMark;
    QComboBox* combo = nullptr;
    // The combo stands in for icon buttons by the preference
    // (ChoiceDropDowns.hpp, mitcad#5705, mitcad#7660), and is a tab stop.
    bool keyboardChoice = false;
    // An icon choice's field, its button beside it included: the widget
    // followChoiceDropDowns makes again; null for the other rows.
    QWidget* choiceField = nullptr;
    QToolButton* button = nullptr; // beside the combo (InputDef::onButton)
    QToolButton* tile = nullptr;   // a choice shown as a tile (InputDef::choiceTile)
    QTreeWidget* table = nullptr;  // a choice shown as rows of columns (InputDef::choiceColumns)
    NoteRow* noteRow = nullptr;   // a note row (InputDef::Type::Note)
    bool saidError = false;       // and whether it said an error
    // A choice shown as icon buttons (InputDef::choiceIcons), by option.
    QHash<QString, QToolButton*> choiceButtons;
    // Of such a row whose options follow other inputs (InputDef::choicesFor,
    // mitcad#4784): the labels of the buttons shown, as last logged.
    QStringList choiceShown;
    QAbstractButton* check = nullptr;
    // A check box that shows its label's text beside it, the label hidden,
    // while the panel's rows are under their labels (applyInputColumns,
    // mitcad#6893).
    bool labelBeside = false;
    CutTargetsPanel* targets = nullptr;
    // A list: its rows' frames and the button that adds one.
    QVBoxLayout* rowsLayout = nullptr;
    QPushButton* add = nullptr;
    std::vector<QWidget*> frames;
    std::vector<QToolButton*> removes;
    // A list of values only: each row's line (ListLineLayout, mitcad#2421).
    std::vector<ListLineLayout*> valueLines;
    int built = -1;
  };

  Row* createRow(const InputDef& input, const QString& key, QFormLayout* form,
                 const CommandState& state, const QString& list, int index);
  // A choice's field with the button beside it (InputDef::onButton): a row
  // of icon buttons (InputDef::choiceIcons), a drop-down, or by the
  // preference the drop-down instead of the icon buttons
  // (ChoiceDropDowns.hpp); it sets the row's widgets. `form`: the form the
  // row is in, none in a table's line.
  QWidget* createChoiceField(Row& row, QFormLayout* form);
  QWidget* createChoiceIcons(Row& row, QFormLayout* form);
  QWidget* createChoiceDropDown(Row& row, QFormLayout* form);
  // The options and the chosen one of a drop-down shown instead of icon
  // buttons (choiceListEntries); the ones that cannot be chosen now
  // disabled, logged as dimmed tiles are; hidden while there are none.
  void refreshChoiceList(Row& row, const CommandState& scope);
  // The preference changed while the panel is open (mitcad#7660): its icon
  // rows made again as lists, or back, with the values they have; the
  // keyboard stays in its row, or goes to the next field from a list that
  // became icon buttons (to none where the panel has no field, never to the
  // settings button: Return stays OK). Logged "Panel <command> input <key>:
  // drop-down (preference)" or "… icon buttons (preference)".
  void followChoiceDropDowns();
  void refreshRows(const CommandState& state);
  // A selection row's button text: its own caption, or while it is the
  // active input Selecting… with its count, picks or empty caption
  // (mitcad#3541, mitcad#4892).
  void showSelectCaption(Row& row);
  void scheduleLogLayout();
  // "panel WxH, needs H": the panel's size and the height its rows ask
  // for, in the busy lines (setBusy, mitcad#1907).
  QString busySize() const;
  // The lines logLayout logs: every input's place, OK's, the panel's width
  // and what its page shows of it.
  QStringList layoutLines() const;
  // Logs the places again, a moment after the panel or what it is in moved,
  // when they are not those logged last (mitcad#528).
  void scheduleMovedCheck();
  // The band of setInputHighlighted where its row is now.
  void placeInputBand();
  // Logs the message's size and the panel's width once laid out, after the
  // message or a note changed, for UI tests (mitcad#198).
  void scheduleLogFit();
  void logFit() const;
  // A new error or warning scrolled into the page's view (mitcad#1884), the
  // field that has the keyboard kept in view; what that leaves out is shown
  // once the field loses the keyboard.
  void revealMessage();
  // Lays out what changed and shows or hides the page's scroll bar now, so
  // that the places and widths logged are the settled ones (mitcad#1456).
  void settleLayout() const;
  void rebuildList(Row& list, const CommandState& state);
  // The heading's line of a section (InputDef::heading, mitcad#2691): a flat
  // folding heading in the section headings' style (docs/ui-conventions.md,
  // Typography), folded at the start where InputDef::headingFolded says so.
  QWidget* makeHeading(Row& row, const InputDef& input, const CommandState& state);
  // Opens or folds the section of the heading of input `key`; the rows
  // shown again. Logged "Panel <command> section <heading> shown|folded".
  // `byUser`: a click on the heading, which a remembered section keeps
  // (InputDef::headingRemember); an error opening it or a script does not.
  void setSectionOpen(const QString& key, bool open, bool byUser = false);
  // The heading's line after it shown while folded and not empty.
  void updateHeadingSummary(Row& row);
  // Whether the row is in a folded section (a list's row: its list).
  bool inFoldedSection(const Row& row) const;
  // The tab a row is on (a list's row: its list's), whether another tab is
  // shown, whether a section's heading shows (not where the tab's own name
  // says the same), and the headings as fixed titles while the tabs are on.
  QString tabOf(const Row& row) const;
  bool inOtherTab(const Row& row) const;
  bool headingShown(const Row& head, bool any) const;
  void styleHeadings();
  // The tab shown when the panel opens, and another one where it has no
  // input left; true when it changed.
  void startTabs();
  bool keepTabShown();
  // The message without its lines that a folded section's line says
  // (InputDef::headingSays, mitcad#2691) or a note row shown
  // (InputDef::noteSaysMessage).
  QString saidLinesLeftOut(const QString& message) const;
  // The note row whose notice has `line` (InputDef::noteSaysMessage),
  // shown or not; null for none.
  const Row* rowSaying(const QString& line) const;
  // Whether the row can be seen: shown, not in a folded section and not on
  // another tab.
  bool rowOpen(const Row& row) const { return row.shownNow && !inFoldedSection(row) && !inOtherTab(row); }
  // After the rows changed: the message's lines they say left out or shown
  // again; one that a row said and no longer says goes, as the inputs it
  // was about changed.
  void followSayingRows();
  // Opens the folded section that holds input `key` (an error under it, the
  // keyboard put into it).
  void revealInput(const QString& key);
  // A value field too narrow for its text (an expression's long name) has
  // the whole text in its tooltip, before what the field is (mitcad#2691).
  void updateCutTip(Row& row);
  // Gives a row's text field `tip` as its own tooltip; false when it has it.
  bool setFieldTip(Row& row, const QString& tip);
  // The field's text ends in "…" (mitcad#2691): the panel draws the
  // field while so (paintElidedField, from the field's Paint in
  // eventFilter), its frame as the style draws it and its text elided
  // after a whole glyph; the field keeps its text. The property
  // mitcadElided says so. True when it changed.
  static bool setFieldElided(QLineEdit* edit, bool on);
  static void paintElidedField(QLineEdit* edit);
  // The width the field shows its text in.
  static int fieldTextRoom(const QLineEdit* edit);
  // A grid's rows (InputDef::gridRows): the headings, then a line per row.
  void rebuildGrid(Row& list, const CommandState& state, int count);
  // A grid's field: no fx, as narrow as a short number.
  static void compactGridCell(QLineEdit* edit);
  void refreshRow(Row& row, const CommandState& scope, const CommandState& state);
  // A value's slider over a span (InputDef::sliderSpanFor, mitcad#7238): its
  // ends, its marks and its handle at `value`, or where the span rests
  // while the field is empty.
  void showSliderSpan(Row& row, const InputDef::SliderSpan& span, double value, int steps);
  void updateNote(Row& row);
  // Shows or hides the list of picks of an input that is not ordered
  // (mitcad#2064): shown while it has picks and this panel's lists are open
  // (m_picksState) or a pick is gone (mitcad#1780); logged "Panel
  // <command> picks <key> shown: 1. <words>; 2. …" (again when its rows
  // change) and "… hidden". `changed`: its rows were filled again.
  void updatePicksShown(Row& row, bool changed);
  // The list's ✕ (Row::removePick, mitcad#5437) enabled while a pick's row
  // is chosen in it, disabled otherwise (none chosen, or a target row's
  // automatic scope); each change logged "Panel <command> pick <key>
  // remove enabled" or "… disabled".
  void updateRemovePick(Row& row);
  // The rows in the order the panel shows them.
  std::vector<const Row*> orderedRows() const;
  // The widget whose place is a row's (logLayout, inputPlace), and that
  // place in the host window's coordinates: a value field's middle where
  // the text is typed (mitcad#1735 shares it with ui_click).
  static const QWidget* placedWidget(const Row& row);
  static QPoint placeOf(const QWidget* widget);
  // The part of `widget` whose middle placeOf gives, in its own
  // coordinates.
  static QRect placeArea(const QWidget* widget);
  // The widget input `key` ("key", or "key=value" for a choice's icon
  // button) is placed on while the panel shows it; null when it does not.
  const QWidget* shownInput(const QString& key) const;
  // The widget of a row that Tab moves the keyboard to: a value or text
  // field, a tile or a choice's rows; none for the rest.
  static QWidget* tabStop(const Row& row);
  // Tab and Shift+Tab in one of the panel's fields (mitcad#1181): the
  // keyboard to the next or the previous field the panel shows, in the
  // panel's own order, from the last back to the first, by way of the
  // rows, headers and buttons of an answer with row commands
  // (ResultRows::tabStops, mitcad#7579), the title row's buttons
  // (addHeaderStop, logged by their id, "settings"), its name field
  // (setFeatureName, logged as "name") and the tab shown (setTabStop,
  // logged as "tab <id>") before the first input on a tab; hidden and
  // disabled fields are skipped. False when `from` is not one of them or
  // the panel has no other.
  bool stepFocus(QWidget* from, bool back);
  // The keyboard to `widget` from another window of the design, which the
  // panel's own window (a floating card, a torn-off dock) then takes it from.
  void giveKeyboard(QWidget* widget, Qt::FocusReason reason);
  // `button` named, placed at the title row's end, its place logged.
  void addHeaderButton(QToolButton* button, const QString& id);

  // Make Default (D16): the right-click actions of input `key`.
  void addDefaultActions(QMenu* menu, const QString& key);
  void showDefaultMenu(const QString& key, const QPoint& global);
  const CommandDef& m_def;
  // It edits a feature: an input that takes several items for a new one
  // may take one (InputDef::editMax, mitcad#2670).
  bool m_editing = false;
  // OK's tooltip outside an edit that offers a copy; `okAgain`: a Shift +
  // click on it starts the next one.
  QString okToolTip(bool okAgain) const;
  // Whether this panel's lists of picks are open (mitcad#4783): closed
  // when the panel is made, not remembered, not shared with other panels.
  PanelPicksState m_picksState;
  QFormLayout* m_form = nullptr;
  bool m_tabsOn = false;
  QString m_tab;
  QLabel* m_tabTitle = nullptr; // the tab's name above its rows
  QPointer<QWidget> m_tabStop;  // setTabStop
  // The row with the keyboard; null for none.
  const Row* keyboardRow() const;
  QStringList m_tabStrip;
  // About the height of a tab's rows, shown or not.
  int tabRowsHeight(const QString& id, int width) const;
  int m_tallestTab = 0;
  int m_tabsHeight = 0;
  CommandMessage* m_message = nullptr;
  // The message as given and its level (mitcad#1040): the box shows it
  // with the level's icon and word.
  QString m_messageText;
  // The message as the session gave it, before the lines a folded
  // section's line or a note row already says were left out
  // (saidLinesLeftOut), and its level: shown again when a section folds
  // or opens.
  QString m_givenMessage;
  // The message a note row says in the box's place (rowSaying); empty
  // while the box says it or there is none.
  QString m_saidByRow;
  NoticeLevel m_givenLevel = NoticeLevel::Hint;
  NoticeLevel m_messageLevel = NoticeLevel::Hint;
  // The button under the message (setMessageAction), hidden while it has
  // no text; the text as given.
  QPushButton* m_messageAction = nullptr;
  QString m_messageActionText;
  // The prompt for an input still to be picked under the title
  // (setPickPrompt, mitcad#3467); null unless the command asks for it.
  QLabel* m_pickPrompt = nullptr;
  // The title row (the icon, the name and the buttons addHeaderAction
  // adds after it, mitcad#4943), also when the prompt is under it.
  QHBoxLayout* m_titleRow = nullptr;
  // The title row's buttons that Tab reaches (addHeaderStop).
  std::vector<QPointer<QToolButton>> m_headerStops;
  // The title in that row, the feature's name field after it and what
  // places it (setFeatureName); no field in a panel that names nothing.
  QLabel* m_title = nullptr;
  QVBoxLayout* m_titleColumn = nullptr; // the layout the row is in
  FeatureNameField* m_nameField = nullptr;
  TitleRowField* m_namePlace = nullptr;
  QString m_loggedName;
  // A new error or warning not yet scrolled into view (revealMessage).
  bool m_revealMessage = false;
  // Where in the panel the message box was when it was last brought into
  // view (its top; -1 for none): the same error again after the rows above
  // it moved it is brought into view again (mitcad#2118).
  int m_revealedMessageTop = -1;
  // Whether the latest change of the inputs was typed in a field (not a
  // choice, a check or a pick): only then does the field with the keyboard
  // hold the page for a new message (revealMessage, mitcad#2118).
  bool m_typed = false;
  QLabel* m_result = nullptr;
  // The answer as rows, when the inspection gives them (mitcad#1010); the
  // label above keeps its text, hidden then.
  ResultRows* m_resultRows = nullptr;
  QPushButton* m_ok = nullptr;
  // Shift was held with the left button's release on OK (mitcad#2670).
  bool m_okShift = false;
  // Cancel (Close in a command that repeats); null in a panel with Close
  // only. Its place is logged with OK's (mitcad#2895).
  QPushButton* m_cancel = nullptr;
  // The third button (CommandDef::okThen, mitcad#7113), null without one,
  // and the box it wraps in.
  QPushButton* m_okThen = nullptr;
  QAction* m_okThenKeys = nullptr;
  WrappingButtonBox* m_wrapping = nullptr;
  QWidget* m_buttonBox = nullptr; // OK and Cancel (and the busy mark) until takeButtons
  // Beside OK and Cancel while a preview computes (mitcad#1907).
  BusyMark* m_busy = nullptr;
  std::vector<std::unique_ptr<Row>> m_rows;
  QHash<QString, Row*> m_byKey;
  QHash<QString, QPair<QString, QString>> m_notes; // key: error, hint
  QHash<QString, QString> m_noteTips;              // the hint's tooltip (mitcad#7662)
  QString m_active;
  QString m_shownRows; // the rows shown at the last refresh
  // The state the rows were last shown for: a section opened or folded
  // shows them again (setSectionOpen).
  std::optional<CommandState> m_lastState;
  QString m_lengthUnit = QStringLiteral("mm");
  QTimer* m_logTimer = nullptr;
  QTimer* m_fitTimer = nullptr;
  // The message's height when the rows' places were last logged: a message
  // that grows or shrinks moves them (UI tests click where they are logged).
  mutable int m_loggedMessageHeight = -1;
  // The places logged last (mitcad#528) and the check after a move.
  mutable QStringList m_loggedLines;
  QTimer* m_movedTimer = nullptr;
  // The places of the sections added (addSection, mitcad#648).
  std::vector<std::function<QStringList()>> m_sectionPlaces;
  // setInputHighlighted (mitcad#3833): the row's key, its band and the line
  // last logged.
  QString m_highlightedInput;
  QPointer<QWidget> m_inputBand;
  QString m_loggedInputBand;
  bool m_inputBandQueued = false;
  // alignInputs (mitcad#5567): the section's columns given, applied once
  // the event loop turns (applyInputColumns), tried again while the panel
  // has no place yet; the line logged last.
  void applyInputColumns();
  int labelSpacing();
  QPointer<const QWidget> m_columnsReference;
  int m_columnsStart = -1;
  int m_columnsEnd = -1;
  bool m_columnsQueued = false;
  int m_columnsTries = 0;
  QString m_loggedColumns;
  // mitcad#5731: the panel's rows on their lines in the section's columns
  // (alignInputs' `inLine`), and the needs last said (inputNeedsChanged).
  bool m_columnsInLine = true;
  int m_saidControlsNeed = -1;
  int m_saidFieldsNeed = -1;
  void sayInputNeeds();
};

} // namespace mitcad
