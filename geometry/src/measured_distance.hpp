// SPDX-License-Identifier: MIT
#pragma once

// The geometry kernel's distance from many points, edges or faces to one
// shape that stays the same (mitcad#7190). BRepExtrema_DistShapeShape works
// out the box of every vertex, edge and face of both its shapes before it
// measures; one made anew for each point of a loop does so for the whole
// shape each time. Here the shape is loaded once and its boxes are kept; the
// distances are those a new one gives. Internal to the geometry library.

#include <memory>
#include <optional>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <Extrema_ExtFlag.hxx>
#include <Message_ProgressRange.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::geometry::detail {

class DistanceTo {
public:
  explicit DistanceTo(const TopoDS_Shape& shape, Extrema_ExtFlag flag = Extrema_ExtFlag_MINMAX)
      : m_shape(shape), m_flag(flag) {}
  DistanceTo(const DistanceTo&) = delete;
  DistanceTo& operator=(const DistanceTo&) = delete;

  // Measured from `what`, its first shape; the second is the shape. Good
  // until the next measure. An error the kernel raises goes on.
  const BRepExtrema_DistShapeShape& measure(const TopoDS_Shape& what,
                                            const Message_ProgressRange& range = Message_ProgressRange()) {
    if (m_measuring || !m_kernel) {
      // (The first, or the one before raised an error or crashed: what it
      // left half done is not used again.)
      m_kernel = std::make_unique<BRepExtrema_DistShapeShape>();
      m_kernel->SetFlag(m_flag);
      m_kernel->LoadS2(m_shape);
    }
    m_measuring = true;
    m_kernel->LoadS1(what);
    m_kernel->Perform(range);
    m_measuring = false;
    return *m_kernel;
  }

  const BRepExtrema_DistShapeShape& measure(const gp_Pnt& point,
                                            const Message_ProgressRange& range = Message_ProgressRange()) {
    const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
    return measure(vertex, range);
  }

  // The distance; none where the kernel finds none.
  template <class What>
  std::optional<double> distance(const What& what) {
    const BRepExtrema_DistShapeShape& measured = measure(what);
    if (!measured.IsDone() || measured.NbSolution() == 0) {
      return std::nullopt;
    }
    return measured.Value();
  }

private:
  TopoDS_Shape m_shape;
  Extrema_ExtFlag m_flag;
  std::unique_ptr<BRepExtrema_DistShapeShape> m_kernel;
  bool m_measuring = false;
};

} // namespace mitcad::geometry::detail
