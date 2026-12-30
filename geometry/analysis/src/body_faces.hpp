// SPDX-License-Identifier: MIT
#pragma once

// Internal: a body's volume and surface integrals, made face by face
// (mitcad#7910).

#include <memory>
#include <vector>

#include <GProp_GProps.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis::detail {

// The integrals physical_properties adds up: each solid's volume integral
// (a closed mesh body's as one) as volume_properties gives it, the right way
// round and only where it is more than nothing, and the surface integral as
// surface_properties gives it, each the same to the last bit. Every face is
// integrated once for both. Stopped part way, it keeps the faces done, and
// making it again takes the others only. For one thread at a time.
class BodyFaces {
public:
  explicit BodyFaces(const TopoDS_Shape& shape);
  ~BodyFaces();
  BodyFaces(const BodyFaces&) = delete;
  BodyFaces& operator=(const BodyFaces&) = delete;

  const TopoDS_Shape& shape() const;

  // Makes what is not made yet; throws Stopped when `stop` asks.
  void make(const StopAsked& stop = {});

  // Once made.
  const std::vector<GProp_GProps>& volumes() const;
  const GProp_GProps& surface() const;

private:
  struct State;
  std::unique_ptr<State> m_state;
};

} // namespace mitcad::analysis::detail
