// SPDX-License-Identifier: MIT
#include "mitcad/analysis/properties.hpp"

#include <algorithm>
#include <cmath>
#include <numeric>
#include <string>
#include <vector>

#include <GProp_GProps.hxx>
#include <GProp_PrincipalProps.hxx>
#include <gp_Mat.hxx>

#include "body_faces.hpp"
#include "convert.hpp"

namespace mitcad::analysis {

namespace {

// kg per mm^3 for a density in g/cm^3.
constexpr double kKgPerMm3 = 1e-6;

struct Accumulated {
  GProp_GProps mass;    // weighted by density, kg and kg mm^2
  bool has_mass = false;
  GProp_GProps volumes; // unweighted, for the centre when nothing has mass
  GProp_GProps surface; // unweighted, for bodies without volume
  double volume = 0.0;
  double area = 0.0;
  Bounds bounds;
};

void add_bounds(Bounds& total, const Bounds& part) {
  if (part.empty) {
    return;
  }
  if (total.empty) {
    total = part;
    return;
  }
  total.min = {std::min(total.min.x, part.min.x), std::min(total.min.y, part.min.y),
               std::min(total.min.z, part.min.z)};
  total.max = {std::max(total.max.x, part.max.x), std::max(total.max.y, part.max.y),
               std::max(total.max.z, part.max.z)};
}

void check_input(const TopoDS_Shape& shape, double density) {
  if (shape.IsNull()) {
    throw Error("cannot measure a null shape");
  }
  if (!(density >= 0.0)) {
    throw Error("density must not be negative");
  }
}

// Adds the body's integrals, once made.
void add_integrals(Accumulated& total, const detail::BodyFaces& body, double density) {
  for (const GProp_GProps& volume : body.volumes()) {
    total.volume += volume.Mass();
    total.volumes.Add(volume);
    // OCCT refuses zero weights.
    if (density > 0.0) {
      total.mass.Add(volume, density * kKgPerMm3);
      total.has_mass = true;
    }
  }
  total.area += body.surface().Mass();
  total.surface.Add(body.surface());
}

void add_body(Accumulated& total, const TopoDS_Shape& shape, double density) {
  check_input(shape, density);
  detail::BodyFaces body(shape);
  body.make();
  add_integrals(total, body, density);
  add_bounds(total.bounds, bounds(shape));
}

PhysicalProperties finish(const Accumulated& total) {
  PhysicalProperties result;
  result.volume = total.volume;
  result.area = total.area;
  result.bounds = total.bounds;
  if (total.volume <= 0.0) {
    if (total.area > 0.0) {
      result.center_of_mass = detail::vec(total.surface.CentreOfMass());
    }
    return result;
  }
  // Zero density everywhere: the centre of the volume, no inertia.
  if (!total.has_mass) {
    result.center_of_mass = detail::vec(total.volumes.CentreOfMass());
    return result;
  }
  result.mass = total.mass.Mass();
  result.center_of_mass = detail::vec(total.mass.CentreOfMass());
  const gp_Mat inertia = total.mass.MatrixOfInertia();
  for (int i = 0; i < 3; ++i) {
    for (int j = 0; j < 3; ++j) {
      result.inertia[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)] =
          inertia.Value(i + 1, j + 1);
    }
  }
  const GProp_PrincipalProps principal = total.mass.PrincipalProperties();
  double moments[3] = {0.0, 0.0, 0.0};
  principal.Moments(moments[0], moments[1], moments[2]);
  const gp_Vec axes[3] = {principal.FirstAxisOfInertia(), principal.SecondAxisOfInertia(),
                          principal.ThirdAxisOfInertia()};
  std::array<int, 3> order{0, 1, 2};
  std::sort(order.begin(), order.end(), [&](int a, int b) { return moments[a] < moments[b]; });
  for (std::size_t k = 0; k < 3; ++k) {
    const int i = order[k];
    result.principal_moments[k] = moments[i];
    const double length = axes[i].Magnitude();
    result.principal_axes[k] = length > 0.0 ? detail::vec(axes[i].XYZ() / length) : Vec3{};
  }
  return result;
}

} // namespace

PhysicalProperties physical_properties(const TopoDS_Shape& shape, double density) {
  Accumulated total;
  add_body(total, shape, density);
  return finish(total);
}

PhysicalProperties physical_properties(const std::vector<TopoDS_Shape>& bodies,
                                       const std::vector<double>& densities) {
  if (!densities.empty() && densities.size() != bodies.size()) {
    throw Error("expected one density per body, got " + std::to_string(densities.size()) +
                " for " + std::to_string(bodies.size()) + " bodies");
  }
  Accumulated total;
  for (std::size_t i = 0; i < bodies.size(); ++i) {
    add_body(total, bodies[i], densities.empty() ? 1.0 : densities[i]);
  }
  return finish(total);
}

struct BodyIntegrals::State {
  explicit State(const TopoDS_Shape& shape) : body(shape) {}
  detail::BodyFaces body;
};

BodyIntegrals::BodyIntegrals(const TopoDS_Shape& shape) : m_state(std::make_unique<State>(shape)) {}

BodyIntegrals::BodyIntegrals(const TopoDS_Shape& shape, const std::shared_ptr<const detail::BodySums>& source,
                             const gp_Trsf& motion)
    : BodyIntegrals(shape) {
  if (source) {
    m_state->body.take_moved(*source, motion);
  }
}

std::shared_ptr<const detail::BodySums> BodyIntegrals::sums() const { return m_state->body.sums(); }

BodyIntegrals::~BodyIntegrals() = default;

bool BodyIntegrals::of(const TopoDS_Shape& shape) const { return m_state->body.shape().IsEqual(shape); }

PhysicalProperties BodyIntegrals::properties(double density, const StopAsked& stop) {
  check_input(m_state->body.shape(), density);
  m_state->body.make(stop);
  Accumulated total;
  add_integrals(total, m_state->body, density);
  return finish(total);
}

} // namespace mitcad::analysis
