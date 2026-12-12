// SPDX-License-Identifier: MIT
#include "bridge/face_rulings.hpp"

#include <array>
#include <cstddef>
#include <stdexcept>
#include <string>
#include <vector>

#include "bridge/sweeps.hpp"
#include "mitcad/geometry/face_rulings.hpp"
#include "mitcad_bridge/kernel/face_rulings.h"

namespace mitcad::bridge {
namespace {

std::array<double, 3> xyz(const gp_XYZ& p) { return {p.X(), p.Y(), p.Z()}; }

} // namespace

FaceRulingsOutput face_rulings(const geometry::Shape& shape, rust::Str face) {
  const geometry::FaceRulings rulings = geometry::face_rulings(shape, std::string(face));
  FaceRulingsOutput out{};
  switch (rulings.kind) {
  case geometry::FaceRulings::Kind::Plane:
    out.kind = 0;
    break;
  case geometry::FaceRulings::Kind::Cone:
    out.kind = 1;
    break;
  case geometry::FaceRulings::Kind::Cylinder:
    out.kind = 2;
    break;
  case geometry::FaceRulings::Kind::Tangent:
    out.kind = 3;
    break;
  case geometry::FaceRulings::Kind::Twisted:
    out.kind = 4;
    break;
  case geometry::FaceRulings::Kind::Bent:
    out.kind = 5;
    break;
  }
  out.apex = xyz(rulings.apex.XYZ());
  out.direction = xyz(rulings.direction.XYZ());
  out.degree = static_cast<std::uint32_t>(rulings.degree);
  for (const gp_Pnt& p : rulings.poles) {
    out.poles.push_back(p.X());
    out.poles.push_back(p.Y());
    out.poles.push_back(p.Z());
  }
  for (const double w : rulings.weights) {
    out.weights.push_back(w);
  }
  for (const double k : rulings.knots) {
    out.knots.push_back(k);
  }
  out.point = xyz(rulings.point.XYZ());
  out.normal = xyz(rulings.normal.XYZ());
  return out;
}

std::shared_ptr<geometry::Shape> face_emboss(rust::Str feature, const geometry::Shape& body, rust::Str face,
                                             rust::Slice<const rust::String> keys,
                                             rust::Slice<const std::uint32_t> loops,
                                             rust::Slice<const std::uint32_t> sizes,
                                             rust::Slice<const SweepCurve> curves,
                                             rust::Slice<const SweepCurve> tops, double offset) {
  geometry::FaceEmbossSpec spec;
  spec.feature = std::string(feature);
  spec.face = std::string(face);
  spec.offset = offset;
  if (loops.size() != keys.size()) {
    throw std::invalid_argument("face emboss: a count of loops for each region");
  }
  if (!tops.empty() && tops.size() != curves.size()) {
    throw std::invalid_argument("face emboss: a top curve for each curve, or none");
  }
  std::size_t loop = 0;
  std::size_t curve = 0;
  for (std::size_t r = 0; r < keys.size(); ++r) {
    geometry::FaceRegion region;
    region.key = std::string(keys[r]);
    for (std::uint32_t j = 0; j < loops[r]; ++j, ++loop) {
      if (loop >= sizes.size()) {
        throw std::invalid_argument("face emboss: fewer loop sizes than loops");
      }
      geometry::Path path;
      geometry::Path top;
      for (std::uint32_t k = 0; k < sizes[loop]; ++k, ++curve) {
        if (curve >= curves.size()) {
          throw std::invalid_argument("face emboss: fewer curves than the loops hold");
        }
        path.push_back(path_curve_of(curves[curve]));
        if (!tops.empty()) {
          top.push_back(path_curve_of(tops[curve]));
        }
      }
      region.loops.push_back(path);
      if (!tops.empty()) {
        region.tops.push_back(top);
      }
    }
    spec.regions.push_back(region);
  }
  return geometry::face_emboss(body, spec);
}

std::shared_ptr<geometry::Shape> ruled_bands(rust::Str feature, rust::Slice<const rust::String> names,
                                             rust::Slice<const SweepCurve> from, rust::Slice<const SweepCurve> to) {
  if (names.size() != from.size() || names.size() != to.size()) {
    throw std::invalid_argument("ruled bands: two curves for each band");
  }
  std::vector<geometry::RuledBand> bands;
  for (std::size_t i = 0; i < names.size(); ++i) {
    geometry::RuledBand band;
    band.name = std::string(names[i]);
    band.from = path_curve_of(from[i]).curve;
    band.to = path_curve_of(to[i]).curve;
    bands.push_back(band);
  }
  return geometry::ruled_bands(std::string(feature), bands);
}

} // namespace mitcad::bridge
