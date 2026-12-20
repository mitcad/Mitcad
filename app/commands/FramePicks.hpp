// SPDX-License-Identifier: MIT
// Straight curve features as lines, points and sketch circles for frames
// (mitcad#5478, MitCad Cloud report #2114): what the Construct group's Line
// inputs, Coordinate System's Origin and axes and Move/Copy's frame axes
// take of a pick, as the model's references take it
// (core/model-api/src/reference/core.md "References to geometry"). Plain
// Qt Core, read by the unit test frame_picks.
#pragma once

#include <optional>

#include <QJsonValue>
#include <QString>

#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// What a Line input takes: an axis, a straight edge, a sketch line, or a
// curve feature's curve (the model takes it where it is one straight
// piece, and says so in words where it is not).
constexpr SelectFilter kLineInputKinds =
    SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Feature;
bool isLineInputItem(const SelectionItem& item);

// What gives a frame axis's direction (Coordinate System's Z, X and Y
// Axis, Move/Copy's frame axes): an axis, a straight or circular edge, a
// sketch line, circle or arc (2D or 3D), a cylinder, cone or torus face, a
// plane or planar face, a curve feature's curve, or a point (the direction
// from the frame's origin to it).
constexpr SelectFilter kFrameDirectionKinds = SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve |
                                              SelectKind::Face | SelectKind::Plane | SelectKind::Point |
                                              SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Feature;
bool isFrameDirection(const SelectionItem& item);

// A frame's origin (Coordinate System's Origin): a point, a vertex, a
// sketch point, or the center of a circular edge or a sketch circle or arc.
constexpr SelectFilter kFrameOriginKinds =
    SelectKind::Point | SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Edge | SelectKind::SketchCurve;
bool isFrameOrigin(const SelectionItem& item);

// Why a feature clicked on the timeline is no pick of these inputs: it
// makes no curve (empty for any other pick).
QString notACurveFeature(const SelectionItem& item);

// The pick a stored `{"feature": "F4"}` reference stands for (a curve
// feature's curve, as the view and the Browser pick it), for an edit
// panel's load (itemOf); none for any other reference.
std::optional<SelectionItem> curveFeatureItemOf(const QJsonValue& reference);

} // namespace mitcad::cmd
