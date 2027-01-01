// SPDX-License-Identifier: MIT
// Cosmetic threads in the 3D view: the rings of every thread shown
// (ThreadRings.hpp), drawn over the bodies as one object of one array of
// lines, so that a design of many screws turns as one of few (mitcad#6716);
// never picked. A section's plane clips them; the rings of bodies that it
// leaves whole are a second object (mitcad#8186).
#include <cmath>
#include <cstddef>
#include <memory>
#include <utility>
#include <vector>

#include <QColor>
#include <QDebug>
#include <QLatin1Char>
#include <QString>
#include <QStringList>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_ClipPlane.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_SequenceOfHClipPlane.hxx>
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
  std::vector<PlacedThreadRings> cut;
  std::vector<PlacedThreadRings> whole;
  for (const PlacedThreadRings& thread : threads) {
    if (thread.rings && !thread.rings->points.empty()) {
      (thread.whole ? whole : cut).push_back(thread);
    }
  }
  // Nothing drawn, nothing to draw: the scene stays.
  if (cut.empty() && whole.empty() && m_threads.IsNull() && m_wholeThreads.IsNull()) {
    return;
  }
  const auto make = [this](occ::handle<AIS_InteractiveObject>& object, std::vector<PlacedThreadRings>& rings) {
    if (!object.IsNull()) {
      m_context->Remove(object, false);
      object.Nullify();
    }
    if (!rings.empty()) {
      object = new ThreadLines(std::move(rings));
    }
  };
  make(m_threads, cut);
  make(m_wholeThreads, whole);
  clipThreads();
  for (const occ::handle<AIS_InteractiveObject>& object : {m_threads, m_wholeThreads}) {
    if (!object.IsNull()) {
      m_context->Display(object, 0, -1, false);
    }
  }
  sceneChanged();
}

void OcctViewer::clipThreads() {
  if (m_threads.IsNull()) {
    return;
  }
  // Under a stand-in its plane alone: it is the newest, and the older cut
  // below it holds all that it keeps.
  const occ::handle<Graphic3d_ClipPlane>& plane = m_sectionStandIn.IsNull() ? m_sectionClip : m_sectionStandIn;
  const occ::handle<Graphic3d_SequenceOfHClipPlane> planes = new Graphic3d_SequenceOfHClipPlane();
  if (!plane.IsNull()) {
    planes->Append(plane);
  }
  m_threads->SetClipPlanes(planes);
  // For UI tests: the planes the rings have now, when they change.
  QStringList clips;
  for (Graphic3d_SequenceOfHClipPlane::Iterator it(m_threads->ClipPlanes()); it.More(); it.Next()) {
    const auto& equation = it.Value()->GetEquation();
    QStringList terms;
    for (int i = 0; i < 4; ++i) {
      // Without a "-0.00".
      terms << QString::number(std::round(equation[i] * 100.0) / 100.0 + 0.0, 'f', 2);
    }
    clips << terms.join(QLatin1Char(','));
  }
  const QString logged = clips.isEmpty() ? QStringLiteral("none") : clips.join(QStringLiteral("; "));
  if (logged != m_loggedThreadClip) {
    m_loggedThreadClip = logged;
    qDebug().noquote() << QStringLiteral("Cosmetic thread rings clipped at: %1").arg(logged);
  }
}

} // namespace mitcad
