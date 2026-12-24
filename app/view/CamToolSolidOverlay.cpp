// SPDX-License-Identifier: MIT
// Simulate's tool as solids in the 3D view (simulation S4a, app/COMMANDS.md
// "The CNC group"): cam::ToolSolid's parts lit, each in its colour (the
// flutes in the handles' colour as the tool's lines were, the shank,
// holder and spindle nose in steel greys, a lathe insert gold), built once
// per tool in its own frame and moved to the tip by a local
// transformation, so playing only moves it. In the stock's layer, so the
// stock hides what is inside it; see-through when asked. Never picked.
#include <cstddef>
#include <utility>

#include <QColor>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Trsf.hxx>

#include "../OcctViewer.hpp"
#include "../cam/CamToolSolid.hpp"
#include "../framework/Theme.hpp"

namespace mitcad {
namespace {

// How much of the colour behind a see-through tool shows.
constexpr float kSeeThrough = 0.6f;

Quantity_Color solidColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

QColor partColor(cam::SolidPart::Kind kind, bool dark) {
  switch (kind) {
  case cam::SolidPart::Kind::Flutes:
    return viewColor(ColorRole::Handle, dark);
  case cam::SolidPart::Kind::Shank:
    return viewColor(ColorRole::CamToolShank, dark);
  case cam::SolidPart::Kind::Spindle:
    return viewColor(ColorRole::CamToolSpindle, dark);
  case cam::SolidPart::Kind::Insert:
    return viewColor(ColorRole::CamToolInsert, dark);
  case cam::SolidPart::Kind::Holder:
  case cam::SolidPart::Kind::LatheHolder:
  case cam::SolidPart::Kind::Table:
  case cam::SolidPart::Kind::Fixture:
    break;
  }
  return viewColor(ColorRole::CamToolHolder, dark);
}

class CamToolSolid : public AIS_InteractiveObject {
public:
  CamToolSolid(cam::ToolSolid solid, bool dark, bool seeThrough)
      : m_solid(std::move(solid)), m_dark(dark), m_seeThrough(seeThrough) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    for (const cam::SolidPart& part : m_solid.parts) {
      if (part.empty()) {
        continue;
      }
      occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
          part.vertices(), static_cast<int>(part.triangles.size()), Graphic3d_ArrayFlags_VertexNormal);
      for (int v = 0; v < part.vertices(); ++v) {
        const std::size_t k = static_cast<std::size_t>(v) * 3;
        triangles->AddVertex(gp_Pnt(part.points[k], part.points[k + 1], part.points[k + 2]),
                             gp_Dir(part.normals[k], part.normals[k + 1], part.normals[k + 2]));
      }
      for (std::size_t t = 0; t + 2 < part.triangles.size(); t += 3) {
        // The array's vertices count from 1.
        triangles->AddEdges(part.triangles[t] + 1, part.triangles[t + 1] + 1, part.triangles[t + 2] + 1);
      }
      const Quantity_Color color = solidColor(partColor(part.kind, m_dark));
      Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
      material.SetColor(color);
      if (m_seeThrough) {
        material.SetTransparency(kSeeThrough);
      }
      occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
      fill->SetInteriorStyle(Aspect_IS_SOLID);
      fill->SetInteriorColor(color);
      fill->SetFrontMaterial(material);
      fill->SetBackMaterial(material);
      fill->SetDistinguishOff();
      fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
      const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
      group->SetGroupPrimitivesAspect(fill);
      group->AddPrimitiveArray(triangles);
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  cam::ToolSolid m_solid;
  bool m_dark = false;
  bool m_seeThrough = false;
};

} // namespace

void OcctViewer::setCamToolSolid(const cam::ToolSolid& solid, bool seeThrough) {
  gp_Trsf place;
  if (!m_camToolSolid.IsNull()) {
    place = m_camToolSolid->LocalTransformation();
    m_context->Remove(m_camToolSolid, false);
    m_camToolSolid.Nullify();
  }
  if (!solid.empty()) {
    m_camToolSolid = new CamToolSolid(solid, m_backgroundDark, seeThrough);
    m_camToolSolid->SetLocalTransformation(place);
    // Never cut by Simulate's section (I8).
    keepUncut(m_camToolSolid);
    m_context->Display(m_camToolSolid, 0, -1, false);
    // With the stock (setCamStock): it hides the tool where the tool is in it.
    m_context->SetZLayer(m_camToolSolid, Graphic3d_ZLayerId_Topmost);
  }
  const QString logged = solid.empty() ? QStringLiteral("CAM tool solid overlay: none")
                                       : QStringLiteral("CAM tool solid overlay: %1 part(s), %2 triangles%3")
                                             .arg(solid.parts.size())
                                             .arg(solid.triangleCount())
                                             .arg(seeThrough ? QStringLiteral(", see-through") : QString());
  if (logged != m_loggedCamToolSolid) {
    m_loggedCamToolSolid = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

void OcctViewer::setCamToolPlace(const std::array<double, 3>& origin, const std::array<double, 3>& x,
                                 const std::array<double, 3>& y, const std::array<double, 3>& z) {
  if (m_camToolSolid.IsNull()) {
    return;
  }
  (void)y; // the frame is right-handed: Y follows from Z and X
  gp_Trsf place;
  try {
    place.SetTransformation(gp_Ax3(gp_Pnt(origin[0], origin[1], origin[2]), gp_Dir(z[0], z[1], z[2]),
                                   gp_Dir(x[0], x[1], x[2])));
    place.Invert();
  } catch (...) {
    return;
  }
  m_context->SetLocation(m_camToolSolid, TopLoc_Location(place));
  sceneChanged();
}

} // namespace mitcad
