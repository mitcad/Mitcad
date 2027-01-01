// SPDX-License-Identifier: MIT
#pragma once

// Where a circle or an arc being drawn or dragged touches another circle or
// arc of the sketch (mitcad#8098, GitHub mitcad/Mitcad#2111): one test for
// the drawing tools' preview and commit and for the drag of a single curve.
// Plain plane geometry; the model has the last word when the Tangent is added
// (SketchOp::addAuto).

#include <functional>
#include <optional>
#include <vector>

#include <QJsonObject>
#include <QSet>
#include <QString>

#include "SketchGeometry.hpp"
#include "SketchModel.hpp"

namespace mitcad::sketch {

// How far off touching a curve may be to be taken there, in pixels: the
// snaps' distance to a curve (SketchSnap.cpp).
constexpr double kContactPixels = 6.0;

struct CurveContact {
  QString curve;       // the sketch's circle or arc that is touched
  V2 at;               // where
  Curve2 made;         // the drawn or dragged curve as it touches there
  double offset = 0.0; // how far (mm) the curve was off that
};

// What the drawn or dragged circle can still change.
enum class ContactFamily {
  Radius, // its radius, about the center `a`
  Ray,    // its radius, through `a` with the center along the direction `b`
  Chord,  // its center, through the points `a` and `b`
  Move,   // its place, at the radius of `drawn`
};

struct ContactSearch {
  const SketchModel* model = nullptr;
  ContactFamily family = ContactFamily::Radius;
  V2 a;
  V2 b;
  Curve2 drawn;              // the circle or arc as the pointer puts it
  std::optional<V2> pointer; // the place that the circle goes through, if any
  // Where the pointer itself was, when the grid rounded `pointer`: the drawn
  // curve then stays, unless this is nearer to the touching one.
  std::optional<V2> unrounded;
  double tolerance = 0.0;    // mm
  // Ray: where `a` lies on the other curve, the direction may turn to that
  // curve's normal there (a 2-Point Circle).
  bool turns = false;
  // A place the user picked, which the touching circle must still go
  // through; not asked of the curve `picked`, on which the place lies.
  std::optional<V2> keep;
  QString picked;
  QSet<QString> skip; // curves left out
  // The curve drawn on the circle of that center and radius, which touches
  // at the given place: an arc with its ends. None: nothing can be drawn.
  // Not set: the full circle, and an arc of Move with its angles.
  std::function<std::optional<Curve2>(const V2& center, double radius, const V2& at)> shape;
};

// The one circle or arc of the sketch that the curve clearly comes to touch
// within the tolerance, inside or outside, on the visible part of both. None
// when no curve or several do; the curve the pointer is on goes first, then
// one that is touched exactly. Never a concentric one.
std::optional<CurveContact> tangentContact(const ContactSearch& search);

// The circles and arcs of the sketch that `made` touches as it is, on the
// visible part of both.
std::vector<CurveContact> curveContacts(const SketchModel& model, const Curve2& made,
                                        const QSet<QString>& skip = QSet<QString>());

// `curve` and the curves a Tangent or a Concentric relates to it already.
QSet<QString> contactsHeld(const SketchModel& model, const QString& curve);

// The Tangent of the curve `made` to `other`, as tangentCandidates gives it.
QJsonObject contactTangent(const QString& other, const QString& made);

} // namespace mitcad::sketch
