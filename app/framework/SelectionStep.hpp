// SPDX-License-Identifier: MIT
#pragma once
// Select Parent and Select Child (mitcad#5212; app/COMMANDS.md "Select
// Parent and Select Child"): the rule that steps a selected item up to what
// holds it, the stack that steps back down, and the wheel's notches of the
// Ctrl+Shift+wheel gesture; and what a click with Alt or Alt+Shift takes by
// the same rule (mitcad#8142). Header-only, Qt Core: MainWindowSelectionStep.cpp
// and OcctViewer use it, the app.unit test selection_step checks it.

#include <functional>
#include <optional>

#include <QPoint>
#include <QSet>
#include <QString>
#include <QVector>
#include <Qt>

#include "Selection.hpp"

namespace mitcad {

// What the step reads of the design: the component an occurrence places
// ("C2" of "O1/O4"), and whether a body is a mesh (its body item is named
// "mesh", as the view's pick of it is).
struct SelectionStepLookup {
  std::function<QString(const QString& occurrence)> component;
  std::function<bool(const QString& body)> meshBody;
};

// The occurrence an occurrence is placed in ("O1" of "O1/O4"); empty for a
// top-level one, which the root places.
inline QString selectionStepParentOccurrence(const QString& path) {
  const int slash = path.lastIndexOf(QLatin1Char('/'));
  return slash < 0 ? QString() : path.left(slash);
}

// The item one level up (mitcad#5212), none at the top:
//   - a face, an edge or a vertex: its body, in the occurrence it was picked
//     in;
//   - a profile, a sketch curve, a sketch point, a constraint or a
//     dimension: its sketch;
//   - a body, a sketch, a construction plane, axis or point: the component
//     occurrence that places it; none in the root component (the root is
//     the whole design, no item);
//   - a component occurrence: the occurrence it is placed in; none for a
//     top-level one;
//   - a feature and anything else: none.
inline std::optional<SelectionItem> selectionParent(const SelectionItem& item, const SelectionStepLookup& lookup) {
  const auto component = [&lookup](const QString& occurrence) -> std::optional<SelectionItem> {
    if (occurrence.isEmpty()) {
      return std::nullopt;
    }
    return SelectionItem{SelectKind::Component, lookup.component ? lookup.component(occurrence) : QString(), QString(),
                         QString(), occurrence};
  };
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex: {
    if (item.owner.isEmpty()) {
      return std::nullopt;
    }
    SelectionItem body{SelectKind::Body, item.owner, QString(), QString(), item.occurrence};
    if (lookup.meshBody && lookup.meshBody(item.owner)) {
      body.geometry = QStringLiteral("mesh");
    }
    return body;
  }
  case SelectKind::Profile:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::SketchConstraint:
  case SelectKind::SketchDimension:
    if (item.owner.isEmpty()) {
      return std::nullopt;
    }
    return SelectionItem{SelectKind::Sketch, item.owner, QString(), QString(), item.occurrence};
  case SelectKind::Body:
  case SelectKind::Sketch:
  case SelectKind::Plane:
  case SelectKind::Axis:
  case SelectKind::Point:
    // A definition's fixed plane and a mount frame are no items of the
    // design's own (never in the window's selection).
    if (item.owner == QLatin1String("fixed") || item.owner == QLatin1String("mount")) {
      return std::nullopt;
    }
    return component(item.occurrence);
  case SelectKind::Component:
    if (item.occurrence.isEmpty()) {
      return std::nullopt;
    }
    return component(selectionStepParentOccurrence(item.occurrence));
  default:
    return std::nullopt;
  }
}

// The selection one level up: each item replaced by its parent, an item at
// the top kept as it is, each item once in the order of its first place.
// None when no item has a parent (the selection is at the top).
inline std::optional<Selection> parentSelection(const Selection& items, const SelectionStepLookup& lookup) {
  Selection result;
  QSet<SelectionItem> seen;
  bool changed = false;
  for (const SelectionItem& item : items) {
    const std::optional<SelectionItem> parent = selectionParent(item, lookup);
    const SelectionItem& next = parent ? *parent : item;
    changed = changed || parent.has_value();
    if (!seen.contains(next)) {
      seen.insert(next);
      result.append(next);
    }
  }
  if (!changed) {
    return std::nullopt;
  }
  return result;
}

// The selections Select Parent replaced, the last on top, and the selection
// the last step made. Select Child gives back the top one while the
// selection is still the one the last step made (as a set: the same items
// in any order); any other selection drops them all.
class SelectionStepStack {
public:
  // Select Parent replaced `before` with `after`.
  void steppedUp(const Selection& before, const Selection& after) {
    if (!isCurrent(before)) {
      m_below.clear();
    }
    m_below.append(before);
    m_at = after;
  }
  // Whether Select Child can step back from `now`.
  bool canStepDown(const Selection& now) const { return !m_below.isEmpty() && isCurrent(now); }
  // The selection to step back to; it becomes the current one.
  Selection stepDown() {
    if (m_below.isEmpty()) {
      return {};
    }
    m_at = m_below.takeLast();
    return m_at;
  }
  // The window's selection changed to `now`: a selection other than the one
  // the last step made drops the stack.
  void selectionChanged(const Selection& now) {
    if (!m_below.isEmpty() && !isCurrent(now)) {
      clear();
    }
  }
  void clear() {
    m_below.clear();
    m_at.clear();
  }
  int depth() const { return int(m_below.size()); }

private:
  bool isCurrent(const Selection& now) const {
    if (m_below.isEmpty()) {
      return false;
    }
    return QSet<SelectionItem>(now.cbegin(), now.cend()) == QSet<SelectionItem>(m_at.cbegin(), m_at.cend());
  }

  QVector<Selection> m_below;
  Selection m_at;
};

// The Ctrl+Shift+wheel gesture (mitcad#5212). The keys are Ctrl and Shift
// alone (Command and Shift on macOS, where Qt names Command Ctrl).
inline bool selectionStepKeys(Qt::KeyboardModifiers keys) {
  const Qt::KeyboardModifiers held =
      keys & (Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier);
  return held == (Qt::ShiftModifier | Qt::ControlModifier);
}

// A wheel message's turn in eighths of a degree, positive when the wheel's
// top turns away from the hand: the vertical delta, else the sideways one
// (macOS turns the wheel sideways while Shift is held), as the hand turned
// it whatever the system's scroll direction (`inverted`).
inline int selectionStepDelta(const QPoint& angleDelta, bool inverted) {
  const int delta = angleDelta.y() != 0 ? angleDelta.y() : angleDelta.x();
  return inverted ? -delta : delta;
}

// The notches of a burst of wheel messages: a high-resolution wheel sends
// a notch as several smaller messages, and one notch is one step. A pause
// longer than kPauseMs, or a turn the other way, starts a new count.
class SelectionStepNotches {
public:
  static constexpr int kNotch = 120;
  static constexpr qint64 kPauseMs = 400;

  // Adds a message's delta at `ms` (the event's time stamp); the whole
  // notches it completes (positive: up).
  int add(int delta, qint64 ms) {
    if (delta == 0) {
      return 0; // a phase's message without a turn
    }
    if (m_last < 0 || ms - m_last > kPauseMs || ms < m_last || (delta > 0) != (m_pending > 0)) {
      m_pending = 0;
    }
    m_last = ms;
    m_pending += delta;
    const int notches = m_pending / kNotch; // toward zero
    m_pending -= notches * kNotch;
    return notches;
  }
  void reset() {
    m_pending = 0;
    m_last = -1;
  }

private:
  int m_pending = 0;
  qint64 m_last = -1;
};

// What a click in the 3D view takes while Alt is held (mitcad#8142,
// app/command-notes/whole-picks.md): the whole body under the pointer, with
// Shift too the component occurrence that holds it. Ctrl (Command on macOS)
// adds or removes as with any click and changes nothing here.
enum class WholePick { None, Body, Component };

inline WholePick wholePickOf(Qt::KeyboardModifiers keys) {
  if (!keys.testFlag(Qt::AltModifier) || keys.testFlag(Qt::MetaModifier)) {
    return WholePick::None;
  }
  return keys.testFlag(Qt::ShiftModifier) ? WholePick::Component : WholePick::Body;
}

// The keys of a click as the selection reads them: with Alt held Shift names
// the component, so it neither adds nor means "at once".
inline Qt::KeyboardModifiers wholePickSelectionKeys(Qt::KeyboardModifiers keys) {
  return keys.testFlag(Qt::AltModifier) ? keys & ~Qt::KeyboardModifiers(Qt::ShiftModifier) : keys;
}

// What such a click takes of a picked body, face, edge or vertex, by Select
// Parent's rule: its body, or the innermost occurrence that places the body;
// a body in no component is taken itself. It keeps where the click hit
// (SelectionItem::at: in that same component's coordinates). None for an
// item that is no body's.
inline std::optional<SelectionItem> wholePickItem(const SelectionItem& item, WholePick whole,
                                                  const SelectionStepLookup& lookup) {
  if (whole == WholePick::None) {
    return item;
  }
  std::optional<SelectionItem> taken;
  if (item.kind == SelectKind::Body) {
    taken = item;
  } else if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
    taken = selectionParent(item, lookup);
  }
  if (taken && whole == WholePick::Component) {
    taken = selectionParent(*taken, lookup).value_or(*taken);
  }
  if (taken) {
    taken->at = item.at;
  }
  return taken;
}

} // namespace mitcad
