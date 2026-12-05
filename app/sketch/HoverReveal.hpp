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
// (their ids), and `entity` itself when it is fixed (its Fix symbol, which
// the overlay picks by the entity's id): what the overlay highlights and
// draws while the pointer rests on it. Empty for an id the sketch has no
// point or curve of.
QSet<QString> relatedAnnotations(const SketchModel& model, const QString& entity);

// Of `related`, the constraints' ids (with "fix" for the entity's Fix
// symbol) and the dimensions' ids, each in the model's order: the log
// line's lists.
QStringList relatedConstraintIds(const SketchModel& model, const QString& entity, const QSet<QString>& related);
QStringList relatedDimensionIds(const SketchModel& model, const QSet<QString>& related);

// Show dimensions and Show constraints as the shortcut leaves them: both
// on when either is off, both off when both are on.
struct AnnotationDisplay {
  bool dimensions = true;
  bool constraints = true;
};
AnnotationDisplay toggledAnnotations(const AnnotationDisplay& now);

} // namespace mitcad::sketch
