// SPDX-License-Identifier: MIT
// A material's rubber as the Materials window's Rubber group edits it
// (mitcad#6862; the model's `rubber` of a material and its `rubber_fit`
// query, core/model-api/src/reference/simulation.md "Rubber in nonlinear
// studies"): the values typed so far, what is still missing before the model
// can take them, and the query's answer in words and as a chart. Plain Qt
// Core, so that a unit test reads it.
#pragma once

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/NoteChart.hpp"

namespace mitcad {

// What is typed of a rubber, in the model's units (MPa). A value stays while
// the law or where the constants come from is another, so that choosing back
// brings it back; only those the choice takes go to the model.
struct RubberDraft {
  // neo_hookean, mooney_rivlin or yeoh; empty: the material is no rubber.
  QString law;
  // Where the constants come from: constants, curve or shore_a.
  QString source = QStringLiteral("constants");
  // The numbers by their keys: c10, c01, c20, c30, shore_a, max_stretch,
  // bulk_modulus.
  QHash<QString, double> values;
  // The measured [stretch, nominal stress] points.
  QJsonArray curve;

  // The draft of a material's `rubber`; none for an empty object.
  static RubberDraft of(const QJsonObject& rubber);

  bool isRubber() const { return !law.isEmpty(); }
  // The number fields the choice shows, in their order; none for no rubber.
  QStringList fields() const;
  // What is to be given before the model can take it, as the next step for
  // the person; empty when nothing is missing.
  QString missing() const;
  // The model's `rubber`: the law and what the choice takes of the values.
  QJsonObject rubber() const;
};

// The constants a law takes: c10; c10 and c01; c10, c20 and c30.
QStringList rubberConstants(const QString& law);
// A constant as it is written, C10; other keys as they are.
QString rubberConstantName(const QString& key);
// A law's name: neo-Hookean, Mooney–Rivlin, Yeoh.
QString rubberLawName(const QString& law);

// The `rubber_fit` answer in words, one thing a line: the constants found
// with their unit, how far they lie from the points and how far each law
// does, up to which stretch they hold and the stiffness at a small stretch.
QStringList rubberFitLines(const QJsonObject& fit);
// A Shore A estimate's warning with the relation's source, `source` as a
// person reads it; empty for a fit that is no estimate.
QString rubberEstimateWarning(const QJsonObject& fit, const QString& source);
// The fitted law drawn over the measured points, the stretch along and the
// nominal stress up in the answer's unit; empty without a curve.
NoteChart rubberFitChart(const QJsonObject& fit);

} // namespace mitcad
