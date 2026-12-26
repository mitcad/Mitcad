// SPDX-License-Identifier: MIT
#pragma once

// Occurrence paths of the `components` query's tree for the assembly cut
// scopes of Extrude, Revolve, Hole and Combine (mitcad#200, mitcad#2160,
// mitcad#5413), and where a component is seen (mitcad#6471): plain Qt
// Core, read by the unit test cut_context.

#include <QJsonObject>
#include <QString>

namespace mitcad::cmd {

// The first occurrence path where `component` is placed, from the
// `components` query (empty for the root, or when it is placed nowhere),
// shown or hidden: the place the model takes for a component that a
// definition names no occurrence of. For where the user sees the
// component, seenOccurrencePath().
QString firstOccurrencePath(const QJsonObject& components, const QString& component);

// Where the view shows `component` (mitcad#6471), from the `components`
// query, by the rule of DocumentSnapshot::firstOccurrence (mitcad#1194):
// its first occurrence shown with every occurrence above it, else (none is
// shown) its first one; empty for the root, or when it is placed nowhere.
// A new feature's links lead there.
QString seenOccurrencePath(const QJsonObject& components, const QString& component);

// The `context` a new feature of `component` is written with when its
// definition names the occurrence it is seen at (a pattern of components, a
// Move, a Move Face; mitcad#6481), from the `components` query: where the
// component is seen, when that is not its first occurrence, which the model
// takes for a definition without one; else empty (nothing to write).
QString contextPathToWrite(const QJsonObject& components, const QString& component);

// The occurrence path a cut of `component` is seen through when its
// profile is seen at `seen` (mitcad#5413): `seen` itself when it places
// the component (a profile of the cut's own component, or of a
// sub-component edited in place), else the longest start of `seen` that
// does (the occurrence of the component the profile's sub-component lies
// in), else the component's own path: empty for the root (a root feature
// on a linked design's sketch), otherwise `home`, where the feature's
// links lead, when it places the component, else where the component is
// seen (seenOccurrencePath). The paths come from the `components` query.
QString cutContextPath(const QJsonObject& components, const QString& component, const QString& seen,
                       const QString& home = QString());

// A stored cut scope whose context names an occurrence that places
// another component (as Extrude and Revolve saved it before mitcad#5413:
// the profile's occurrence beside the feature's component) repaired with
// cutContextPath, and the explicit targets that named the own component
// at that occurrence with it. True when the scope changed; a path the
// `components` query does not list is left as it is.
bool repairCutContext(QJsonObject& scope, const QJsonObject& components);

} // namespace mitcad::cmd
