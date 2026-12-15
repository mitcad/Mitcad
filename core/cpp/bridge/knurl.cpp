// SPDX-License-Identifier: MIT
#include "bridge/knurl.hpp"

#include <cstddef>
#include <stdexcept>
#include <string>

#include "mitcad/geometry/knurl.hpp"
#include "mitcad_bridge/kernel/knurl.h"

namespace mitcad::bridge {

std::shared_ptr<KnurlResult> knurl(rust::Str feature, const geometry::Shape& body, std::uint8_t form, double angle,
                                   rust::Slice<const rust::String> faces, rust::Slice<const std::uint32_t> teeth,
                                   rust::Slice<const double> depths, bool full_length, double length, double offset,
                                   bool high_end) {
  if (teeth.size() != faces.size() || depths.size() != faces.size()) {
    throw std::invalid_argument("knurl: teeth and a depth for each face");
  }
  geometry::KnurlSpec spec;
  spec.feature = std::string(feature);
  switch (form) {
  case 0:
    spec.form = geometry::KnurlForm::Straight;
    break;
  case 1:
    spec.form = geometry::KnurlForm::DiagonalLeft;
    break;
  case 2:
    spec.form = geometry::KnurlForm::DiagonalRight;
    break;
  case 3:
    spec.form = geometry::KnurlForm::CrossedRaised;
    break;
  case 4:
    spec.form = geometry::KnurlForm::CrossedSunken;
    break;
  default:
    throw std::invalid_argument("knurl: unknown form");
  }
  spec.angle = angle;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    geometry::KnurlFace face;
    face.face = std::string(faces[i]);
    face.teeth = static_cast<int>(teeth[i]);
    face.depth = depths[i];
    spec.faces.push_back(face);
  }
  spec.full_length = full_length;
  spec.length = length;
  spec.offset = offset;
  spec.high_end = high_end;
  const geometry::Knurled knurled = geometry::knurl(body, spec);
  auto result = std::make_shared<KnurlResult>();
  result->body = knurled.body;
  result->band = knurled.band;
  return result;
}

std::shared_ptr<geometry::Shape> knurled_body(const KnurlResult& result) { return result.body; }

std::shared_ptr<geometry::Shape> knurled_band(const KnurlResult& result) { return result.band; }

} // namespace mitcad::bridge
