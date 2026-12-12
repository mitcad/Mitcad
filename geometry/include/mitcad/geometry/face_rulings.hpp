// SPDX-License-Identifier: MIT
#pragma once

// Sketches on general cones and cylinders (mitcad#4290; the model's
// core/model-base/src/developed/ruled.rs): how a face is made of straight
// lines, regions drawn on such a face raised or sunk along its normals,
// and bands between pairs of curves for Split Face.

#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// How a face is made of straight lines (the model's FaceRulings).
struct FaceRulings {
  enum class Kind { Plane, Cone, Cylinder, Tangent, Twisted, Bent };
  Kind kind = Kind::Bent;
  gp_Pnt apex;         // Cone
  gp_Dir direction;    // Cylinder
  // Cone and Cylinder: the curve across the lines through `point` over the
  // face's whole range of them, a B-spline (flat knots, no weights when
  // not rational).
  int degree = 0;
  std::vector<gp_Pnt> poles;
  std::vector<double> weights;
  std::vector<double> knots;
  // The face's point at the middle of its parameters and its unit normal
  // there out of the material (a surface body's as its face is oriented).
  gp_Pnt point;
  gp_Dir normal;
};

// The face `face` (its first piece) of `shape`: its lines (the curves
// along one of its parameters, each straight within 1e-5 of the face's
// size), whether its normal stays the same along them (within 1e-4 rad,
// else Twisted) and whether they meet in one point (Cone, within 1e-5 of
// the size) or run side by side (Cylinder); a plane is Plane, a face with
// no straight lines Bent. A name of no face is an error.
FaceRulings face_rulings(const Shape& shape, const std::string& face);

// A region on a face: its loops (the outer one first), each its curves on
// the face end to end round it, named after their profile segments. A
// tapered region (mitcad#4312) has `tops`: for each loop, as many curves on
// the face end to end in the same order, whose images moved along the
// face's normals bound the top; empty, the loops' own images bound it.
struct FaceRegion {
  std::string key;
  std::vector<Path> loops;
  std::vector<Path> tops;
};

struct FaceEmbossSpec {
  std::string feature;
  std::string face;
  std::vector<FaceRegion> regions;
  // Along the face's normals: out of the material when positive.
  double offset = 0.0;
};

// The regions raised (or sunk) on the face of `body` (its first piece): each
// region's foot the face's own surface bounded by its loops, its top that
// surface moved `offset` along its normals bounded by the same loops'
// images (a tapered region's by its tops' images), the walls ruled between
// them; faces <feature>:side(<curve>),
// start(<region>) and end(<region>), touching regions fused. The body is
// read only.
ShapePtr face_emboss(const Shape& body, const FaceEmbossSpec& spec);

// A band between two curves of the same parameter range: points of the
// same parameter joined by straight lines.
struct RuledBand {
  std::string name;
  ModelCurve from;
  ModelCurve to;
};

// A surface body of one face <feature>:band(<name>) per band.
ShapePtr ruled_bands(const std::string& feature, const std::vector<RuledBand>& bands);

} // namespace mitcad::geometry
