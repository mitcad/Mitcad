// SPDX-License-Identifier: MIT
// CAM toolpaths in the 3D view (mitcad#1013, app/COMMANDS.md "The CNC
// group"): the shown setups' toolpaths as lines over the bodies, in the
// looks of cam::ToolpathScene (rapids dashed, cuts solid, entries in their
// own colour, the current operation thicker in the selection's colour, an
// operation out of date dotted and muted), and Simulate's tool as a
// cylinder of lines, a lathe's sub-spindle as lines in the edges' color
// (mitcad#2405), its zones and its turret too (mitcad#2412), and the cross
// on a place Simulate points at (mitcad#6619). Nothing of it is picked.
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstring>
#include <utility>
#include <vector>

#include <QColor>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Aspect_TypeOfLine.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../cam/CamFeedColor.hpp"
#include "../cam/CamToolpaths.hpp"
#include "../framework/Theme.hpp"

namespace mitcad {
namespace {

using Look = cam::ToolpathScene::Look;

Quantity_Color lineColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

// A look's colour role, line type and width. The roles are the view's
// own: rapids as hidden edges, cuts as an inspection's target, entries as
// the second input's, the current operation as a feature's input lines.
struct LineLook {
  ColorRole role;
  Aspect_TypeOfLine type;
  double width;
};

LineLook lookOf(Look look) {
  switch (look) {
  case Look::Rapid:
    return {ColorRole::HiddenEdge, Aspect_TOL_DASH, 1.0};
  case Look::Feed:
    return {ColorRole::PreviewTarget, Aspect_TOL_SOLID, 1.5};
  case Look::Entry:
    return {ColorRole::Input2, Aspect_TOL_SOLID, 1.5};
  case Look::Stale:
    return {ColorRole::HiddenEdge, Aspect_TOL_DOT, 1.0};
  case Look::Current:
    // The selected operation's cuts: the selection's colour at the cuts'
    // width (S4b; 2.5 made a dense toolpath one blob).
    return {ColorRole::SelectLine, Aspect_TOL_SOLID, 1.5};
  case Look::CurrentRapid:
    return {ColorRole::SelectLine, Aspect_TOL_DASH, 1.5};
  case Look::Profile:
    // A points profile (mitcad#2767): thin and dash-dot in the datum
    // axes' colour, as a centre line, so it reads as geometry, not a cut.
    return {ColorRole::DatumAxis, Aspect_TOL_DOTDASH, 1.0};
  case Look::Ramp:
    // Going down along the way (ramps, helices, a ramp down the contour,
    // mitcad#3017) as the fourth input's violet, apart from the cuts'
    // teal and the plunges' orange; no status hue.
    return {ColorRole::Input4, Aspect_TOL_SOLID, 1.5};
  case Look::CurrentEntry:
    // The selected operation's plunges and ramps keep their colours, a
    // little wider, drawn after its cuts (S4b).
    return {ColorRole::Input2, Aspect_TOL_SOLID, 2.0};
  case Look::CurrentRamp:
    return {ColorRole::Input4, Aspect_TOL_SOLID, 2.0};
  case Look::ByFeed: // in the color of its share of the feeds (Compute)
    return {ColorRole::SimulationHigh, Aspect_TOL_SOLID, 1.5};
  }
  return {ColorRole::PreviewTarget, Aspect_TOL_SOLID, 1.5};
}

// The tool as lines: a circle at the tip and at the top of the length
// drawn, and four lines between them.
std::vector<float> toolLines(const cam::ToolpathScene::Tool& tool) {
  std::vector<float> out;
  const gp_Pnt tip(tool.tip[0], tool.tip[1], tool.tip[2]);
  gp_Vec axis(tool.axis[0], tool.axis[1], tool.axis[2]);
  if (axis.Magnitude() < 1e-12) {
    axis = gp_Vec(0.0, 0.0, 1.0);
  }
  axis.Normalize();
  // Two directions across the axis.
  gp_Vec across = std::abs(axis.Z()) < 0.9 ? axis.Crossed(gp_Vec(0.0, 0.0, 1.0)) : axis.Crossed(gp_Vec(1.0, 0.0, 0.0));
  across.Normalize();
  const gp_Vec third = axis.Crossed(across);
  const double radius = tool.diameter / 2.0;
  const auto at = [&](double angle, double up) {
    return tip.Translated(across * (radius * std::cos(angle)) + third * (radius * std::sin(angle)) + axis * up);
  };
  const auto add = [&out](const gp_Pnt& a, const gp_Pnt& b) {
    for (const gp_Pnt* p : {&a, &b}) {
      out.push_back(static_cast<float>(p->X()));
      out.push_back(static_cast<float>(p->Y()));
      out.push_back(static_cast<float>(p->Z()));
    }
  };
  constexpr int kSteps = 24;
  constexpr double kTurn = 6.28318530717958647692;
  for (int i = 0; i < kSteps; ++i) {
    const double a = kTurn * i / kSteps;
    const double b = kTurn * (i + 1) / kSteps;
    add(at(a, 0.0), at(b, 0.0));
    add(at(a, tool.length), at(b, tool.length));
    if (i % (kSteps / 4) == 0) {
      add(at(a, 0.0), at(a, tool.length));
    }
  }
  return out;
}

// The programmed point as a cross of three lines through the tip, about
// half the tool's diameter long (at least 3 mm).
std::vector<float> pointLines(const cam::ToolpathScene::Tool& tool) {
  const double half = std::max(1.5, tool.diameter / 4.0);
  std::vector<float> out;
  for (int axis = 0; axis < 3; ++axis) {
    for (const double side : {-half, half}) {
      for (int k = 0; k < 3; ++k) {
        out.push_back(static_cast<float>(tool.tip[static_cast<std::size_t>(k)] + (k == axis ? side : 0.0)));
      }
    }
  }
  return out;
}

class CamToolpaths : public AIS_InteractiveObject {
public:
  CamToolpaths(cam::ToolpathScene scene, bool dark) : m_scene(std::move(scene)), m_dark(dark) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // Whether it draws these groups in this background (S4d: the lines
  // stay while only the tool moves).
  bool draws(const std::vector<cam::ToolpathScene::Group>& groups, bool dark) const {
    if (dark != m_dark || groups.size() != m_scene.groups.size()) {
      return false;
    }
    for (std::size_t g = 0; g < groups.size(); ++g) {
      const cam::ToolpathScene::Group& a = groups[g];
      const cam::ToolpathScene::Group& b = m_scene.groups[g];
      if (a.look != b.look || a.share != b.share || a.segments.size() != b.segments.size() ||
          (!a.segments.empty() &&
           std::memcmp(a.segments.data(), b.segments.data(), a.segments.size() * sizeof(float)) != 0)) {
        return false;
      }
    }
    return true;
  }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    for (const cam::ToolpathScene::Group& group : m_scene.groups) {
      const LineLook look = lookOf(group.look);
      const QColor color =
          group.look == Look::ByFeed ? cam::feedColor(group.share, m_dark) : viewColor(look.role, m_dark);
      addLines(presentation, group.segments, color, look.type, look.width);
    }
    if (m_scene.tool && m_scene.tool->lines) {
      addLines(presentation, toolLines(*m_scene.tool), viewColor(ColorRole::Handle, m_dark), Aspect_TOL_SOLID, 2.0);
    }
    // The programmed point (S4a): a cross at the tip, over the tool.
    if (m_scene.tool && m_scene.tool->point) {
      addLines(presentation, pointLines(*m_scene.tool), viewColor(ColorRole::CamGouge, m_dark), Aspect_TOL_SOLID, 3.0);
    }
    // The machine's parts where they are as the tool cuts (a lathe's
    // sub-spindle, mitcad#2405; its zones and its turret, mitcad#2412), in
    // the edges' color.
    addLines(presentation, m_scene.machine, viewColor(ColorRole::Edge, m_dark), Aspect_TOL_SOLID, 1.0);
    // A place Simulate points at (S6-3), over the rest.
    addLines(presentation, m_scene.marks, viewColor(ColorRole::CamGouge, m_dark), Aspect_TOL_SOLID, 3.0);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  static void addLines(const occ::handle<Prs3d_Presentation>& presentation, const std::vector<float>& segments,
                       const QColor& color, Aspect_TypeOfLine type, double width) {
    const std::size_t count = segments.size() / 6;
    if (count == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfSegments> lines = new Graphic3d_ArrayOfSegments(static_cast<int>(count * 2));
    for (std::size_t s = 0; s < count; ++s) {
      const float* v = segments.data() + s * 6;
      lines->AddVertex(gp_Pnt(v[0], v[1], v[2]));
      lines->AddVertex(gp_Pnt(v[3], v[4], v[5]));
    }
    occ::handle<Graphic3d_AspectLine3d> aspect = new Graphic3d_AspectLine3d(lineColor(color), type, width);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(lines);
  }

  cam::ToolpathScene m_scene;
  bool m_dark = false;
};

} // namespace

void OcctViewer::showCamToolpathPart(occ::handle<AIS_InteractiveObject>& object, cam::ToolpathScene part) {
  // Over the bodies, as the filament change rings are: a toolpath runs on
  // the faces it cuts and would hide in them.
  if (!object.IsNull()) {
    m_context->Remove(object, false);
    object.Nullify();
  }
  if (!part.empty()) {
    object = new CamToolpaths(std::move(part), m_backgroundDark);
    // Never cut by Simulate's section (I8).
    keepUncut(object);
    m_context->Display(object, 0, -1, false);
    m_context->SetZLayer(object, Graphic3d_ZLayerId_Topmost);
  }
}

void OcctViewer::moveCamToolpathTool(const cam::ToolpathScene& scene) {
  showCamToolpathPart(m_camToolpathTool, scene.moving());
  // The log's line as setCamToolpaths writes it: the lines' part as last
  // logged, the tool's as it is now.
  const QString tool = QStringLiteral("; tool at ");
  const qsizetype lines = m_loggedCamToolpaths.indexOf(tool);
  if (lines > 0 && scene.tool) {
    const cam::Point3& tip = scene.tool->tip;
    const QString logged = m_loggedCamToolpaths.left(lines) + tool +
                           QStringLiteral("%1, %2, %3")
                               .arg(cam::shortNumber(tip[0]), cam::shortNumber(tip[1]), cam::shortNumber(tip[2]));
    if (logged != m_loggedCamToolpaths) {
      m_loggedCamToolpaths = logged;
      qDebug().noquote() << logged;
    }
  }
  sceneChanged();
}

void OcctViewer::setCamToolpaths(const cam::ToolpathScene& scene) {
  // The lines again only when they changed: a frame of Simulate's player
  // moves the tool alone (S4d).
  const occ::handle<CamToolpaths> drawn = occ::handle<CamToolpaths>::DownCast(m_camToolpaths);
  if (drawn.IsNull() || !drawn->draws(scene.groups, m_backgroundDark)) {
    cam::ToolpathScene lines;
    lines.groups = scene.groups;
    showCamToolpathPart(m_camToolpaths, std::move(lines));
  }
  showCamToolpathPart(m_camToolpathTool, scene.moving());
  const QString logged = scene.log();
  if (logged != m_loggedCamToolpaths) {
    m_loggedCamToolpaths = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

} // namespace mitcad
