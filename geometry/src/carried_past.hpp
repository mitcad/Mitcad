// SPDX-License-Identifier: MIT
#pragma once

// Moved and offset faces whose neighbour would run on past the edge where
// it blends smoothly into the next face (mitcad#5838, GitHub
// mitcad/Mitcad#1832). Internal to the geometry library.

#include <exception>
#include <stdexcept>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The refusal of require_not_carried_past, as a person reads it. Move Face
// and Offset Face pass it on unchanged, listed whole as a template of the
// model's messages in GEOMETRY_REFUSALS (core/model/src/features/
// offset_face.rs, mitcad#6048), whose test reads its words in this header.
constexpr const char* kCarriedPast =
    "the moved faces would carry a face around them past the edge where it runs smoothly into the next face, "
    "instead of meeting that face";

// Thrown by require_not_carried_past: the ways that move or offset faces
// try the next way; where every way is refused so, the feature the faces
// end is trimmed by the body (replace.hpp's feature_trimmed_by_body,
// mitcad#5843), and this is said where that cannot be built either.
class CarriedPast : public std::runtime_error {
public:
  using std::runtime_error::runtime_error;
};

// Throws CarriedPast where `result`, the body `body` after its faces
// `chosen` were moved or offset, carries a face around them (a neighbour
// that stays) on along its own surface past an edge where it runs smoothly
// into another face that stays: a block standing on a curved face, its end
// moved past the tangent edge where the curved face runs into a flat one
// beside it. The rebuild that keeps the body's topology extends each
// neighbour along its surface, so the block's foot would follow the curved
// face's surface on past that edge (rising off the flat face, or sinking
// into it) instead of meeting the flat face; the ways that change the
// topology extend it the same way (each wall continued along its surface).
//
// Told by the result's edges that are no edges of `body`: a point of one
// that lies on the neighbour's surface, off the body as it was, whose
// nearest point on the neighbour is on that smooth edge, and which lies over
// the face beyond (its foot on that face's surface inside the face, the
// point itself off it). A neighbour that grows along the smooth edge (its
// end moved with the moved faces) lies over no part of the face beyond and
// passes. Nothing is done where no neighbour has such an edge.
//
// The refusal is kCarriedPast as placed_error() gives it (mitcad#6048): the
// neighbour carried on and the smooth edge it would run past as its places,
// their names and the face beyond in its detail.
void require_not_carried_past(const Shape& body, const std::vector<int>& chosen, const TopoDS_Shape& result);

// While one lives (on this thread), require_not_carried_past checks
// nothing: the offset of a tangent chain whose roundings beside it are
// taken away and made again (offset_faces_carrying_tangent) offsets the
// chain on a body without those roundings, its faces beside them extended
// to sharp edges, and makes the roundings again on the result; the faces
// around the chain run past those roundings' places in that body by
// design (the .f3d import's plate feet, cli.f3d_plate_feet_rounding).
class CarriedPastUnchecked {
public:
  CarriedPastUnchecked();
  ~CarriedPastUnchecked();
  CarriedPastUnchecked(const CarriedPastUnchecked&) = delete;
  CarriedPastUnchecked& operator=(const CarriedPastUnchecked&) = delete;

private:
  bool m_was;
};

// Whether `failure` is a CarriedPast refusal: where every way fails, that
// reason is said before the others' own (a way that built the body but
// carried a face past the smooth edge says more than one that built none).
inline bool is_carried_past(const std::exception_ptr& failure) {
  if (!failure) {
    return false;
  }
  try {
    std::rethrow_exception(failure);
  } catch (const CarriedPast&) {
    return true;
  } catch (...) {
    return false;
  }
}

} // namespace mitcad::geometry::detail
