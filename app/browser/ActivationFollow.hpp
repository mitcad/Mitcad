// SPDX-License-Identifier: MIT
#pragma once

// When the Browser applies the component activation action (mitcad#3417,
// GitHub mitcad/Mitcad#1151, Preferences > Assembly): only on a switch of
// the active component that was asked for and is shown now. An activation
// from a Browser row (its Activate radio button, Activate Component), from
// a pick in the view, or Undo and Redo arm it just before their command
// runs; a refused command disarms it. The refresh that shows the active
// component changed to the armed one (any one for Undo and Redo) applies
// the action once. A change nobody armed (New Component, a deletion, a
// design opened, switched or read again) applies nothing, and the row of
// the active component is not known after it. BrowserController keeps one
// for its window; header-only for the unit tests.

#include <QString>

namespace mitcad {

class ActivationFollow {
public:
  // An activation of `component` from the row or pick in `occurrence` (its
  // occurrence path; "" for the root or when none is known) is about to
  // run; an empty `component` takes any change (Undo, Redo).
  void expect(const QString& component, const QString& occurrence) {
    m_armed = true;
    m_component = component;
    m_occurrence = occurrence;
  }
  // The command was refused, or its refresh is over.
  void drop() {
    m_armed = false;
    m_component.clear();
    m_occurrence.clear();
  }
  // A design was opened: nothing armed, no row known.
  void designOpened() {
    drop();
    m_activeOccurrence.clear();
  }
  bool armed() const { return m_armed; }

  // What a shown switch does: whether the action applies, and the
  // occurrences of Previous's row (the one the last applied switch went
  // to) and Target's (the clicked or picked one), "" when not known.
  struct Switch {
    bool apply = false;
    QString previousOccurrence;
    QString targetOccurrence;
  };
  // A refresh of the same design shows `active` as the active component in
  // place of another one. Applies, and disarms, when armed for it.
  Switch switched(const QString& active) {
    Switch made;
    if (!m_armed || (!m_component.isEmpty() && m_component != active)) {
      m_activeOccurrence.clear(); // a change of its own: no row known
      return made;
    }
    made.apply = true;
    made.previousOccurrence = m_activeOccurrence;
    made.targetOccurrence = m_occurrence;
    drop();
    return made;
  }
  // The occurrence of Target's row the action resolved, Previous's at the
  // next switch.
  void shown(const QString& occurrence) { m_activeOccurrence = occurrence; }
  const QString& activeOccurrence() const { return m_activeOccurrence; }

private:
  bool m_armed = false;
  QString m_component;
  QString m_occurrence;
  QString m_activeOccurrence;
};

} // namespace mitcad
