// SPDX-License-Identifier: MIT
#pragma once

// Physical properties: volume, area, mass, centre of mass and inertia.

#include <array>
#include <memory>
#include <vector>

#include <gp_Trsf.hxx>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis {

namespace detail {
struct BodySums; // (src/body_faces.hpp)
} // namespace detail

// Physical properties of one or several bodies.
//
// Densities are g/cm^3 (water 1.0, aluminium 2.70, steel 7.85), masses kg
// and moments of inertia kg mm^2, as the properties dialog shows them.
struct PhysicalProperties {
  double volume = 0.0; // mm^3, closed solids only
  double area = 0.0;   // mm^2, all faces
  double mass = 0.0;   // kg
  // Of the volume; of the surface for bodies without volume. mm.
  Vec3 center_of_mass;
  // Inertia tensor about the centre of mass, in world-parallel axes:
  // diagonal Ixx = integral of (y^2 + z^2) dm, ...; off-diagonal
  // Ixy = -integral of x y dm, ... (the tensor, not the products).
  std::array<std::array<double, 3>, 3> inertia{};
  // Principal moments, ascending, and their axes (unit vectors; any
  // perpendicular axes when moments are equal).
  std::array<double, 3> principal_moments{};
  std::array<Vec3, 3> principal_axes{};
  Bounds bounds;
};

// Properties of a body (any shape; its solids give volume and mass).
// Mesh bodies are measured from their triangulation; a closed mesh (every
// triangle edge shared by two triangles) counts as a solid.
PhysicalProperties physical_properties(const TopoDS_Shape& shape, double density = 1.0);

// Combined properties of several bodies with their own densities
// (`densities` empty: all 1.0; otherwise one per body).
PhysicalProperties physical_properties(const std::vector<TopoDS_Shape>& bodies,
                                       const std::vector<double>& densities = {});

// A body's integrals kept from one measurement to the next (mitcad#7910:
// each menu opened while a body was measured stopped the measuring, which
// then began from the first face again). They are made face by face when
// first asked for; a measurement that is stopped keeps the faces it
// finished, and the next one goes on with the others. Kept with the body by
// its owner (geometry::Shape::keep_integrals), of whose shape it holds a
// handle. For one thread at a time.
class BodyIntegrals {
public:
  explicit BodyIntegrals(const TopoDS_Shape& shape);
  // Those of `shape`, a copy moved by the rigid `motion` of the body whose
  // sums `source` are: moved along with it, none of its faces integrated
  // (mitcad#8051).
  BodyIntegrals(const TopoDS_Shape& shape, const std::shared_ptr<const detail::BodySums>& source,
                const gp_Trsf& motion);
  ~BodyIntegrals();
  BodyIntegrals(const BodyIntegrals&) = delete;
  BodyIntegrals& operator=(const BodyIntegrals&) = delete;

  // Whether they are this shape's.
  bool of(const TopoDS_Shape& shape) const;

  // Their sums, for the body's rigid copies; null until every face is
  // integrated.
  std::shared_ptr<const detail::BodySums> sums() const;

  // physical_properties of the body, the same to the last bit however often
  // it was stopped on the way, but without its bounds, which are left empty:
  // the exact box of curved faces takes long, and whoever measures a body's
  // volume and area does not ask for it. Throws Stopped when `stop` asks,
  // within a few milliseconds also inside a face.
  PhysicalProperties properties(double density, const StopAsked& stop = {});

private:
  struct State;
  std::unique_ptr<State> m_state;
};

} // namespace mitcad::analysis
