// SPDX-License-Identifier: MIT
#pragma once

// Internal: a body's volume and surface integrals, made face by face
// (mitcad#7910).

#include <memory>
#include <vector>

#include <GProp_GProps.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis::detail {

// What physical_properties adds up of a body: each enclosing part's volume
// integral and the surface integral.
struct BodySums {
  std::vector<GProp_GProps> volumes;
  GProp_GProps surface;
};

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
  // The two together, null until made. They never change, so that the
  // body's rigid copies can take them.
  std::shared_ptr<const BodySums> sums() const;

  // Takes the sums of a body that this one is a copy of, moved by the rigid
  // `motion`, in place of integrating its own faces (mitcad#8051).
  void take_moved(const BodySums& source, const gp_Trsf& motion);

private:
  struct State;
  std::unique_ptr<State> m_state;
};

} // namespace mitcad::analysis::detail
