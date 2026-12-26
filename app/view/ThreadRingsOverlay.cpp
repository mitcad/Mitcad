// SPDX-License-Identifier: MIT
// Cosmetic threads in the 3D view: the rings of every thread shown
// (ThreadRings.hpp), drawn over the bodies as one object of one array of
// lines, so that a design of many screws turns as one of few (mitcad#6716);
// never picked.
#include <algorithm>
#include <cstddef>
#include <memory>
#include <utility>
#include <vector>

#include <QColor>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "ThreadRings.hpp"

namespace mitcad {
namespace {

class ThreadLines : public AIS_InteractiveObject {
public:
  explicit ThreadLines(std::vector<PlacedThreadRings> threads) : m_threads(std::move(threads)) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    std::size_t corners = 0;
    for (const PlacedThreadRings& thread : m_threads) {
      corners += thread.rings->points.size();
    }
    if (mode != 0 || corners == 0) {
      return;
    }
    // Each corner once, joined to the next one of its ring.
    const occ::handle<Graphic3d_ArrayOfSegments> lines =
        new Graphic3d_ArrayOfSegments(static_cast<int>(corners), static_cast<int>(corners * 2));
    int first = 1;
    for (const PlacedThreadRings& thread : m_threads) {
      const gp_Trsf place = thread.placement.Transformation();
      for (const gp_Pnt& point : thread.rings->points) {
        lines->AddVertex(point.Transformed(place));
      }
      for (const int count : thread.rings->corners) {
        for (int i = 0; i < count; ++i) {
          lines->AddEdge(first + i);
          lines->AddEdge(first + (i + 1) % count);
        }
        first += count;
      }
    }
    const QColor color = viewColor(ColorRole::Thread, false);
    const Quantity_Color shown(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(shown, Aspect_TOL_SOLID, 1.0));
    group->AddPrimitiveArray(lines);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<PlacedThreadRings> m_threads;
};

} // namespace

void OcctViewer::setThreads(const std::vector<PlacedThreadRings>& threads) {
  // Nothing drawn, nothing to draw: the scene stays.
  if (threads.empty() && m_threads.IsNull()) {
    return;
  }
  if (!m_threads.IsNull()) {
    m_context->Remove(m_threads, false);
    m_threads.Nullify();
  }
  const bool any = std::any_of(threads.begin(), threads.end(), [](const PlacedThreadRings& thread) {
    return thread.rings && !thread.rings->points.empty();
  });
  if (any) {
    m_threads = new ThreadLines(threads);
    m_context->Display(m_threads, 0, -1, false);
  }
  sceneChanged();
}

} // namespace mitcad
