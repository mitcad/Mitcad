// SPDX-License-Identifier: MIT
#pragma once

// The constraints and dimensions a sketch curve or point shows while the
// pointer rests on it (mitcad#3205, GitHub mitcad/Mitcad#782), and the
// Sketch shortcut that shows or hides the constraints and dimensions
// together. Only the sketch model's data: the app's unit tests take this
// file alone (sketch_hover_reveal).

#include <QSet>
#include <QString>
#include <QStringList>

namespace mitcad::sketch {

class SketchModel;

// How long the pointer rests on the same curve or point before its
// constraints and dimensions show (ms), and how long they stay after the
// pointer has left both the curve or point and them (ms), so that the
// pointer can go from the curve to a symbol or a value across the gap.
constexpr int kRevealDelayMs = 500;
constexpr int kRevealLingerMs = 800;

// The constraints and dimensions that refer to the point or curve `entity`
// (their ids), for a curve also those that refer to its own start, end,
// center or apex point (mitcad#4297; not the sketch's origin, and not a
// spline's other control or fit points), and `entity` itself when it is
// fixed (its Fix symbol, which the overlay picks by the entity's id): what
// the overlay highlights and draws while the pointer rests on it. Empty for
// an id the sketch has no point or curve of.
QSet<QString> relatedAnnotations(const SketchModel& model, const QString& entity);

// Of `related`, the constraints' ids (with "fix" for the entity's Fix
// symbol) and the dimensions' ids, each in the model's order: the log
// line's lists.
QStringList relatedConstraintIds(const SketchModel& model, const QString& entity, const QSet<QString>& related);
QStringList relatedDimensionIds(const SketchModel& model, const QSet<QString>& related);

// Show dimensions and Show constraints as the shortcut leaves them, one
// step on from `now` (mitcad#6970, GitHub mitcad/Mitcad#1978): both off,
// dimensions only, constraints only, both on, and both off again.
struct AnnotationDisplay {
  bool dimensions = true;
  bool constraints = true;
};
AnnotationDisplay toggledAnnotations(const AnnotationDisplay& now);

// The step list's reveal of a hidden constraint (mitcad#3647, GitHub
// mitcad/Mitcad#1241): the constraint whose step or row the pointer is on
// in sketch mode's list of work steps (`hovered`, kept for a linger after
// the pointer left so that it can go on to the symbol), and those selected
// while they were so revealed (`selected`, kept until they leave the
// selection). While Show constraints hides the constraints, their symbols
// are drawn and picked as if shown.
struct StepReveal {
  QString hovered;
  QStringList selected;

  bool shows(const QString& id) const { return !id.isEmpty() && (id == hovered || selected.contains(id)); }
  bool empty() const { return hovered.isEmpty() && selected.isEmpty(); }
  // The selection's constraints now: the hovered one among them joins
  // `selected`; one of `selected` no longer among them leaves it (a
  // deselection, a deletion). True when it changed.
  bool followSelection(const QStringList& selectedConstraints);
  // The constraints the sketch has now: any other one leaves both (a
  // deletion, an undo, a reload without it). True when it changed.
  bool keepOnly(const QSet<QString>& constraints);
  // For the log: "k9 (hover, selection)", "k9 (hover), k4 (selection)",
  // "none"; the hovered one first, the selected in the order selected.
  QString describe() const;
};

// What the step list reveals: the constraint of the hover list's row under
// the pointer (`row`; a row of a point, curve, dimension or text reveals
// nothing), else, while the pointer is on a step's cell or its hover list
// (`overStep`), the step's constraint when it is the step's only item
// (`stepItems`). Empty otherwise: a step of several items is never
// revealed as a whole, only through the row of one of its constraints.
QString stepRevealTarget(const SketchModel& model, const QString& row, const QStringList& stepItems, bool overStep);

} // namespace mitcad::sketch
