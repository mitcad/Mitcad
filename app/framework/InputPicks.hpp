// SPDX-License-Identifier: MIT
#pragma once

// A selection input's picks listed by name under its chip on demand
// (mitcad#2064, GitHub mitcad/Mitcad#473), apart from CommandPanel.cpp so
// that the unit tests link them alone:
//   - each panel's own open or closed state of its lists of picks
//     (PanelPicksState, mitcad#4783): every panel opens with its lists
//     closed, the ▾ opens or closes the lists of that panel only, and
//     nothing is remembered in the settings;
//   - the lists of an operation's target bodies, with an open state of
//     their own and the automatic scope in words (mitcad#3545);
//   - the picks in words, each pick's owner asked once (pickWords);
//   - the chip's tooltip that lists them (inputPicksTooltip);
//   - the row of a list under the pointer (PickHoverWatch), whose pick the
//     view highlights meanwhile;
//   - the pointer over a selection field's button (FieldHoverWatch,
//     mitcad#4636), whose picks the view draws in the field's colour, and
//     the whole chain a chain's field stands for (chainPicks).

#include <functional>

#include <QColor>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "Selection.hpp"

class QEvent;
class QListWidget;
class QWidget;

namespace mitcad {

class CommandState;
struct InputDef;

// The selection swatches by input key, shared by the Qt and AppKit panels.
QHash<QString, QColor> commandInputColors(const QVector<InputDef>& inputs, const CommandState& state,
                                          bool darkBackground);

// Whether one panel's lists of picks are open (mitcad#4783): each panel
// (and each native form) has one of its own, closed when the panel is
// made and never remembered, so a panel opened again (a feature edited
// again, the next command, after a restart) shows its lists closed, and
// opening a list in one panel leaves every other panel's as it was. Two
// states: the lists of the inputs of several picks (mitcad#2064), and the
// lists of an operation's target bodies (InputDef::targetScope,
// mitcad#3545), so that the ▸ of a Join's Local Bodies opens the list
// under that row and leaves the Profiles list as it was. A gone pick
// opens its list by itself apart from this state (mitcad#1780).
// A panel whose picks are what it is about opens with them listed
// (InputDef::picksListed, mitcad#7845).
class PanelPicksState {
public:
  explicit PanelPicksState(bool listed = false) : m_shown(listed) {}
  // Whether the lists of that kind are open; `target`: the lists of target
  // bodies.
  bool shown(bool target) const { return target ? m_targetShown : m_shown; }
  // Opens the lists of that kind when they are closed, else closes them;
  // the new state.
  bool toggle(bool target) {
    bool& shown = target ? m_targetShown : m_shown;
    shown = !shown;
    return shown;
  }

private:
  bool m_shown;
  bool m_targetShown = false;
};

// What a target row's chip says for `count` picks (mitcad#3545): "All
// eligible bodies" for none (the automatic scope), "All shown bodies" with
// `shownOnly` (hidden ones left out, mitcad#8054), else "N selected".
QString targetScopeText(int count, bool shownOnly = false);

// The rows of a target row's list: the automatic scope alone while none is
// picked (its words as targetScopeText's), else the picks' words numbered
// ("1. Body1").
QStringList targetPickRows(const QStringList& words, bool shownOnly = false);

// The picks in words, one for each pick in order, through `text`
// (CommandContext::itemText): picks of one kind on one owner (a Fillet's
// edges of one body) have the same words, so `text` is asked once for
// them; construction planes, axes and points are asked one by one (a
// mount frame's words come from its name).
QStringList pickWords(const Selection& items, const std::function<QString(const SelectionItem&)>& text);

// The words a panel shows for each pick (its list's rows and its chip's
// tooltip, mitcad#3823): the session's words (pickWords) as they are, so a
// body named "master" in the Browser is "master" here too, and the pick's
// kind with a capital ("Body") only for a pick the session has not named
// yet. One for each pick, in order.
QStringList pickRowWords(const Selection& items, const QStringList& words);

// How many picks the chip's tooltip names before "and N more".
constexpr int kInputPicksTipItems = 10;

// The chip's tooltip: the picks in words, one a line (the first
// kInputPicksTipItems, then "and N more"), above `hint`; `hint` alone
// without words.
QString inputPicksTooltip(const QStringList& words, const QString& hint);

// The row of a list of picks under the pointer, watched on the list's
// viewport: each move over another row calls `hovered` with its index,
// leaving the list (or its rows) with -1. Read from the moves themselves,
// as RowHoverWatch does, so that posted moves (the UI tests' driver, a
// session without a desktop) count as the pointer's do.
class PickHoverWatch : public QObject {
public:
  PickHoverWatch(QListWidget* list, std::function<void(int)> hovered);
  // The row hovered now; -1: none.
  int row() const { return m_row; }
  // No row hovered any more (the list hidden or filled again): calls
  // `hovered` with -1 when one was.
  void reset() { update(-1); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void update(int row);

  QListWidget* m_list;
  std::function<void(int)> m_hovered;
  int m_row = -1;
};

// The pointer over a selection field's button (mitcad#4636, GitHub
// mitcad/Mitcad#1520), watched on the button: coming in (an enter, or a
// move over it, so that posted moves count as the pointer's do) calls
// `hovered` with true, leaving it or its hiding with false; each change
// once. The view draws the field's picks in its colour meanwhile.
class FieldHoverWatch : public QObject {
public:
  FieldHoverWatch(QWidget* field, std::function<void(bool)> hovered);
  bool hovered() const { return m_on; }
  // Not hovered any more: calls `hovered` with false when it was.
  void reset() { update(false); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void update(bool on);

  QWidget* m_field;
  std::function<void(bool)> m_hovered;
  bool m_on = false;
};

// What the pointer over a chain's field draws (mitcad#4636: Boundary
// Surface's Own Continuity row): the field's own picks, then every pick of
// `chains` on the owner (the body) of its first pick, in order, each once;
// the own picks alone while they have no owner. Empty without own picks.
Selection chainPicks(const Selection& own, const Selection& chains);

// Whether a place of a notice (core/model-api/src/reference/core.md,
// "Notices") is the pick: a face, edge or vertex by its name on its body, a
// profile by its region in its sketch (a place that names no body or
// sketch: by the name alone). Gone picks (mitcad#1780) and noticed ones
// (mitcad#5895) are matched by it.
bool placeNamesPick(const QJsonObject& place, const SelectionItem& item);

// The picks of `items` the errors and warnings of `notices` (a preview's
// `notices`) are about (mitcad#5895, GitHub mitcad/Mitcad#1842): a notice
// that names the references it is about (its `picks`: a reference a
// sketch change renamed, as the feature stores it) by those alone, any
// other error or warning by the places it names. Each pick once, in the
// order of the picks, with the worst level that names it and that notice's
// message; an information notice marks none.
QList<PickNotice> noticedPicks(const QJsonArray& notices, const Selection& items);

} // namespace mitcad
