// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QPoint>
#include <QRect>
#include <QString>

#include "Command.hpp"
#include "FeatureName.hpp"
#include "InputPicks.hpp"
#include "NoticeLevel.hpp"
#include "Theme.hpp"

namespace mitcad {

// A command's controls show the state and send actions; neither the session
// nor the declarative command definitions need to know their UI toolkit.
class CommandPresenter {
public:
  struct Actions {
    std::function<void(const QString&, const QString&)> textEdited;
    std::function<void(const QString&)> valueCommitted;
    std::function<void(const QString&, const QString&)> choiceChanged;
    std::function<void(const QString&, bool)> checkChanged;
    std::function<void(const QString&, const QJsonObject&)> objectChanged;
    std::function<void(const Selection&)> highlightRequested;
    std::function<void(const QString&)> selectionActivated;
    std::function<void(const QString&)> selectionCleared;
    std::function<void(const QString&, int, int)> itemMoved;
    std::function<void(const QString&, int)> itemRemoved;
    std::function<void(const QString&)> rowAdded;
    std::function<void(const QString&, int)> rowRemoved;
    // A list's row moved up or down (InputDef::orderedRows, mitcad#2506).
    std::function<void(const QString&, int, int)> rowMoved;
    std::function<void()> accepted;
    // Shift + click on OK (CommandDef::okAgain, mitcad#2670): OK, and once
    // it is done the same command opens again for the next one.
    std::function<void()> acceptedAgain;
    // The third button (CommandDef::okThen, mitcad#7113): OK, and what the
    // button adds to it once the model took it.
    std::function<void()> acceptedThen;
    std::function<void()> rejected;
    std::function<void()> detached;
    // A value field took the keyboard or lost it (mitcad#250: the view's
    // labels then put parameter names into it).
    std::function<void(const QString&, bool)> valueFocused;
    // The button beside a choice was clicked (InputDef::onButton).
    std::function<void(const QString&)> buttonClicked;
    // A note row's button was clicked: the row's key and the button's index
    // (InputDef::onNoteAction, mitcad#655).
    std::function<void(const QString&, int)> noteAction;
    // A value field's mark was clicked: the input's key (InputDef::onMark,
    // mitcad#980: Reset to size).
    std::function<void(const QString&)> markClicked;
    // A link in an inspection's result was clicked ("point:x,y,z": Print
    // Analysis' thinnest wall, mitcad#620).
    std::function<void(const QString&)> resultLinkActivated;
    // The pointer came over the panel's message (true) or left it
    // (mitcad#1327): the places its notices name are painted meanwhile.
    // The Qt panel's CommandMessage and the AppKit form's message
    // (mitcad#1333) call it; a frontend that cannot tell leaves it
    // uncalled.
    std::function<void(bool)> messageHovered;
    // The pointer came over a note row (true) or left it: the row's key
    // (InputNote::places and hover painted meanwhile, mitcad#1643). The Qt
    // panel's NoteRow calls it.
    std::function<void(const QString&, bool)> noteHovered;
    // The pointer came over a line of a note row's table: the row's key and
    // the line, -1 when it left the lines (InputNote::lineHover highlighted
    // meanwhile, mitcad#6149). The Qt panel's NoteRow calls it.
    std::function<void(const QString&, int)> noteLineHovered;
    // The pointer came over a row of a choice shown as rows of columns:
    // the input's key and the row's option (empty: it left the list), its
    // InputDef::choicePlaces painted meanwhile (mitcad#1794). The Qt
    // panel's list calls it.
    std::function<void(const QString&, const QString&)> choiceHovered;
    // The pointer came over a row of an inspection's answer (true) or left
    // it: the row's key ("Minimum distance", "1 Radius"), its
    // Inspection::Value::places painted meanwhile (mitcad#1979). The Qt
    // panel's ResultRows calls it for the rows that have places.
    std::function<void(const QString&, bool)> resultHovered;
    // Make Parameter… was chosen in the context menu of an inspection's row
    // that has a parameter (Inspection::Value::parameter, mitcad#4708): the
    // row's key. The Qt panel's ResultRows calls it.
    std::function<void(const QString&)> resultMakeParameter;
    // The pointer came over a row of a selection input's list of picks:
    // the input's key and the pick's index (-1: it left the list), that
    // pick highlighted in the view meanwhile (mitcad#2064). The Qt panel's
    // list calls it.
    std::function<void(const QString&, int)> pickHovered;
    // The button beside the message was clicked (setMessageAction,
    // mitcad#1634).
    std::function<void()> messageAction;
    // The first key typed into a value field that the panel or the session
    // gave the keyboard (focusFirstValue, focusValueGiven) and nobody has
    // typed into or chosen since (mitcad#4142): the input's key and the
    // typed text. True when the session opened the value editor at the
    // input's arrow or ring in the 3D View with the text in it, and the
    // key is then not the field's; false: the field types it as before.
    std::function<bool(const QString&, const QString&)> givenValueTyped;
    // The pointer came over a selection field's button (true) or left it:
    // the input's key, its picks (InputDef::hoverPicks) drawn in its
    // colour over the other inputs' meanwhile (mitcad#4636). The Qt
    // panel's FieldHoverWatch and the native form call it.
    std::function<void(const QString&, bool)> fieldHovered;
    // A row of an inspection's answer that has an emphasis or marks
    // (Inspection::Value, mitcad#5423: Interference's pair) was clicked:
    // the row's key, and whether it is chosen beside the rows chosen before
    // (Ctrl or Shift held, mitcad#7242). The Qt panel's ResultRows calls it.
    std::function<void(const QString&, bool)> resultChosen;
    // A command of the rows (Inspection::rowCommands, mitcad#7242) was
    // chosen in a row's context menu or by its button: its id and the rows'
    // keys. The Qt panel's ResultRows calls it.
    std::function<void(const QString&, const QStringList&)> resultRowCommand;
    // A button under an inspection's rows was clicked (Inspection::actions,
    // mitcad#5423: Interference's Isolate): its index. The Qt panel's
    // ResultRows calls it.
    std::function<void(int)> resultAction;
    // The pointer over a row of the Affected components list whose reason
    // names places (mitcad#5895: where the cut's boolean failed): those
    // places, painted meanwhile as a notice's; empty when it left. The Qt
    // panel's CutTargetsPanel calls it.
    std::function<void(const QJsonArray&)> cutTargetPlacesHovered;
    // Text typed into the title row's name field (setFeatureName,
    // mitcad#6699).
    std::function<void(const QString&)> nameTyped;
  };

  virtual ~CommandPresenter() {
    if (m_actions.detached) {
      m_actions.detached();
    }
  }
  void setActions(Actions actions) { m_actions = std::move(actions); }
  const Actions& actions() const { return m_actions; }

  virtual void refresh(const CommandState& state) = 0;
  // Latest accepted feature preview, including recoverable error metadata;
  // empty means previous candidates are stale while inputs change.
  virtual void setPreviewReport(const QJsonObject&) {}
  // Whether a preview of the inputs is being computed now (mitcad#2118):
  // the Affected components list says it is updating only then, not while
  // the inputs are incomplete or a preview failed.
  virtual void setPreviewComputing(bool /*computing*/) {}
  // A structural input action has applied, including a rejected no-op.
  // Frontends may hold the affected controls until this acknowledgement.
  virtual void inputActionApplied(const QString&) {}
  virtual bool inputEnabled(const QString&) const { return true; }
  virtual void setActiveSelection(const QString& key) = 0;
  virtual void setInputError(const QString& key, const QString& message) = 0;
  virtual void setValueHint(const QString& key, const QString& hint) = 0;
  // The tooltip of that line while it is a row note (InputDef::rowNoteTip,
  // mitcad#7662); empty: none.
  virtual void setNoteTip(const QString& /*key*/, const QString& /*tip*/) {}
  // What an empty value field shows (InputDef::autoText, mitcad#656).
  virtual void setPlaceholder(const QString& /*key*/, const QString& /*text*/) {}
  // The line a folded section's heading shows (InputDef::headingSummary,
  // mitcad#2691), by its heading input's key; empty: none. A frontend
  // without folding sections shows none.
  virtual void setHeadingSummary(const QString& /*key*/, const QString& /*text*/) {}
  // The values shown under every tab (CommandDef::tabStrip). A frontend
  // without tabs shows none.
  virtual void setTabStrip(const QStringList& /*values*/) {}
  // Shows the tab input `key` is on (InputDef::tab): what was picked in the
  // view goes to an input on another tab than the one shown.
  virtual void showTabOf(const QString& /*key*/) {}
  // Where that value comes from (InputDef::autoSource, mitcad#2813): the
  // field's tooltip; empty: the input's own tooltip again.
  virtual void setAutoSource(const QString& /*key*/, const QString& /*source*/) {}
  // The panel's message at its level (mitcad#1040): an error or a warning
  // in its highlight box with the level's icon and word, kept until the
  // next message replaces it; hints, progress and information plain.
  virtual void setMessage(const QString& message, NoticeLevel level) = 0;
  // A button under the message that does what the panel offers beside it
  // (mitcad#1634: Activate <component> beside the model's refusal of
  // another component's body), with its text and tooltip; an empty text
  // hides it. A click calls Actions::messageAction. A frontend without it
  // shows none (an agent reads the offer from the script state).
  virtual void setMessageAction(const QString& /*text*/, const QString& /*tooltip*/) {}
  // The prompt for a selection input still to be picked under the panel's
  // title (CommandDef::pickPromptAbove, mitcad#3467); empty: none. True
  // when the frontend shows it there; a frontend without the place returns
  // false and the prompt stays with the messages (setMessage).
  virtual bool setPickPrompt(const QString& /*prompt*/) { return false; }
  // Work under way for the panel, its text the description ("Computing
  // preview…"); empty: none (mitcad#1907, GitHub mitcad/Mitcad#361). Shown
  // without changing the panel's size: the Qt panel's busy mark beside OK
  // and Cancel, once the work has lasted a moment (BusyMark), with the text
  // as its accessible name and tooltip; the message stays for problems and
  // hints. A frontend without it shows nothing (OK stays disabled meanwhile
  // either way). Also while the panel's preview waits for the model to
  // finish another job ("Waiting for the design to finish computing…",
  // mitcad#2118).
  virtual void setBusy(const QString& /*text*/) {}
  virtual void setResult(const QString& text) = 0;
  // An inspection's answer as a whole: its rows of names and values where
  // it has them (Inspection::values and groups, mitcad#1010), else its
  // text. A frontend without rows shows the text.
  virtual void setInspection(const Inspection& result) { setResult(result.text); }
  // The result row the pointer is over in the 3D view (mitcad#3551: a line
  // or a callout row of Measure's readout, by the key the rows hover by),
  // drawn as hovered; empty: none. A frontend without rows ignores it.
  virtual void setResultHighlighted(const QString& /*key*/) {}
  // The result rows chosen by clicks (mitcad#7242), by their keys: what
  // the rows' commands are done to, all drawn as hovered when they are
  // several. A frontend without rows ignores it.
  virtual void setResultsChosen(const QStringList& /*keys*/) {}
  // The input whose arrow the pointer is on in the 3D view (mitcad#3833),
  // by its scoped key ("distance", "<list>.<row>.<id>"): its row drawn as
  // hovered (docs/ui-conventions.md, "17. States": HoverFill) while the
  // row shows; empty: none. Changes neither the keyboard focus, a
  // field's text or selection, a folded section, the scroll position nor
  // the panel's size. A frontend without it ignores it.
  virtual void setInputHighlighted(const QString& /*key*/) {}
  virtual void setOkEnabled(bool enabled) = 0;
  // What the panel shows of its OK button (Close in a panel that only
  // shows something), and of the whole panel, now, in global (screen)
  // coordinates (mitcad#3862: a tutorial step's OK target, its callout kept
  // clear of the panel). Null when not shown or the frontend cannot tell.
  virtual QRect okShownRect() const { return QRect(); }
  virtual QRect shownRect() const { return QRect(); }
  QColor colorOf(const QString& key) const { return m_inputColors.value(key, commandInputColor(0)); }
  void setInputBackgroundDark(bool dark) { m_inputBackgroundDark = dark; }
  quint64 inputColorRevision() const { return m_inputColorRevision; }
  virtual bool focusFirstValue() = 0;
  virtual bool focusValue(const QString& key) = 0;
  // As focusValue, the keyboard given by the session rather than chosen by
  // the user (a drag's handoff, mitcad#3828): the field's first typed key
  // may open the value editor in the view (givenValueTyped, mitcad#4142).
  virtual bool focusValueGiven(const QString& key) { return focusValue(key); }
  // Whether a value field has the keyboard only because focusFirstValue gave
  // it (mitcad#6689): nobody has typed into the field, clicked it or reached
  // it with Tab since. Still so when the keyboard arrives later, with the
  // panel's own window that the platform activates after the call, or comes
  // back from a popup or another window. False when the frontend cannot
  // tell.
  virtual bool keyboardGiven(const QString& /*key*/) const { return false; }
  // A stop of the panel's Tab (mitcad#1181): an input's field (a value or
  // text field, a tile, a choice's rows), by the input's scoped key
  // ("distance", "<list>.<row>.<id>"). A card's settings button in its
  // title row is not one of them: Tab in the panel's own fields reaches it
  // (CommandPanel::addHeaderStop, mitcad#6317), Tab in the 3D View's value
  // editor goes from field to field.
  struct TabStop {
    QString key;
    // Shown and enabled now: the panel's own Tab reaches it.
    bool shown = false;
  };
  // Every Tab stop of the panel in the order its own Tab and Shift+Tab
  // follow, list rows included; hidden and disabled ones too, marked so
  // (mitcad#5623: Tab in the 3D View's value editor goes on from its
  // input in this order, also from a field folded away). Never OK or
  // Cancel. Empty when the frontend has no such order.
  virtual std::vector<TabStop> tabStops() const { return {}; }
  // Gives the keyboard to a stop of tabStops as the panel's Tab reaches it
  // (`back`: Shift+Tab's), a field's text selected whole; a value field is
  // marked as given (focusValueGiven, mitcad#4142), so that its first
  // typed key may open the value editor at its arrow or ring. False, and
  // the keyboard stays, when the stop is not shown or disabled.
  virtual bool focusTabStop(const TabStop& /*stop*/, bool /*back*/) { return false; }
  // Inserts text (a parameter's name) at a value field's cursor, gives the
  // field the keyboard again and reports the edit as typed text
  // (textEdited); false when the field is not shown (mitcad#250).
  virtual bool insertIntoValue(const QString& /*key*/, const QString& /*text*/) { return false; }
  // What the controls show, for live MCP (mitcad#265): `message` (the status
  // line), `result` (an inspection's answer), `ok_enabled`, `notes` (by
  // input key: `error` or `hint`) and `busy` (setBusy's text while work is
  // under way, mitcad#1907). Empty when the frontend cannot tell.
  virtual QJsonObject shownState() const { return {}; }
  virtual void logLayout() const = 0;
  // Where a click on an input lands, as logLayout logs it, in the host
  // window's coordinates (live MCP's ui_click, mitcad#1735): "key", or
  // "key=value" for a choice's button. None when the input is not shown or
  // the frontend cannot tell.
  virtual std::optional<QPoint> inputPlace(const QString& /*key*/) const { return std::nullopt; }
  // What the panel shows of input `key`'s control ("key", or "key=value"
  // for a choice's button) now, in global (screen) coordinates: the control
  // clipped by the panel's page and whatever it lies in (mitcad#3801, a
  // tutorial step's target). Null when the input is not shown, lies in a
  // folded section, is scrolled out of the page's view, or the frontend
  // cannot tell.
  virtual QRect inputShownRect(const QString& /*key*/) const { return QRect(); }
  // Scrolls the panel's page as little as it takes to show input `key`
  // whole (mitcad#3801: once as a tutorial step on it starts). True when
  // the panel shows the input (in view already or scrolled into it now);
  // false when it does not (no such input, hidden, in a folded section) or
  // the frontend cannot tell, and then nothing scrolls.
  virtual bool revealInputInView(const QString& /*key*/) { return false; }
  // Value input `key` is being edited in a value editor over the 3D view
  // (mitcad#3828): its label (with its parameter's name, "Distance (d4)")
  // shows so while `on`; false clears it. One input at a time. A frontend
  // without labels ignores it. Not setInputHighlighted (mitcad#3833), the
  // row of the arrow the pointer is on.
  virtual void setInputEditedInView(const QString& /*key*/, bool /*on*/) {}
  // The name of the feature the panel makes or edits, in an editable field
  // of the title row after the command's name (mitcad#6699); no field while
  // it is not `shown`. Typing calls Actions::nameTyped.
  virtual void setFeatureName(const FeatureName& /*name*/) {}
  // The edit the panel was made for goes on as a new one (mitcad#7314,
  // CommandDef::editCopy): what the panel says of an edit goes.
  virtual void editBecameNew() {}

protected:
  void refreshInputColors(const CommandDef& def, const CommandState& state) {
    auto colors = commandInputColors(def.inputs, state, m_inputBackgroundDark);
    if (m_inputColors != colors) {
      m_inputColors = std::move(colors);
      ++m_inputColorRevision;
    }
  }

private:
  Actions m_actions;
  bool m_inputBackgroundDark = false;
  QHash<QString, QColor> m_inputColors;
  quint64 m_inputColorRevision = 0;
};

} // namespace mitcad
