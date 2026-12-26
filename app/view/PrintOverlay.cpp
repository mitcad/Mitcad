// SPDX-License-Identifier: MIT
// Print Analysis in the 3D view (mitcad#620): the overhang and thin-wall
// triangles over the bodies, the thinnest point's marker and label, the
// narrow gaps between bodies (mitcad#1519) with the smallest one's marker
// and label, and the legend.
#include "PrintOverlay.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstring>
#include <initializer_list>
#include <memory>
#include <optional>
#include <utility>

#include <QFont>
#include <QFontMetrics>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QPalette>
#include <QPen>
#include <QPoint>
#include <QRectF>
#include <QRect>
#include <QSizeF>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Aspect_PolygonOffsetMode.hxx>
#include <Aspect_TypeOfTriedronPosition.hxx>
#include <Graphic3d_AlphaMode.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_NameOfMaterial.hxx>
#include <Graphic3d_Texture2D.hxx>
#include <Graphic3d_TextureEnv.hxx>
#include <Graphic3d_TextureParams.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Graphic3d_ZLayerSettings.hxx>
#include <Image_PixMap.hxx>
#include <NCollection_Sequence.hxx>
#include <NCollection_Vec2.hxx>
#include <V3d_View.hxx>
#include <V3d_Viewer.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "DepthWrite.hpp"
#include "ViewCard.hpp"
#include "../commands/PrintAnalysis.hpp"
#include "../commands/SymmetryCheck.hpp"
#include "../commands/ThicknessAnalysis.hpp"
#include "../framework/LengthUnits.hpp"
#include "ViewToolTip.hpp"

namespace mitcad {
namespace {

// How far the triangles lie off the body's surface, along their normals
// (mm), over the polygon offset: the analysis' mesh and the view's differ
// on curved faces by their deviations (a few hundredths of a millimetre).
// The thin walls' lie over the overhangs' where a triangle is both.
constexpr double kOverhangLift = 0.05;
constexpr double kThinLift = 0.08;

constexpr qreal kMargin = 12.0;  // from the view's edges and the cards over it
constexpr qreal kPadding = 8.0;  // inside a card
constexpr qreal kSwatch = 12.0;  // a legend colour's square
constexpr qreal kMarker = 7.0;   // the marker's radius

Quantity_Color occtColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

// The triangles of one colour as a group of the presentation: flat (light
// does not darken them, as the section caps), both sides, in front of the
// body's own faces they lie on.
void addTriangles(const occ::handle<Prs3d_Presentation>& presentation, const std::vector<float>& xyz,
                  const QColor& color, double lift, float offset) {
  const std::size_t count = xyz.size() / 9;
  if (count == 0) {
    return;
  }
  occ::handle<Graphic3d_ArrayOfTriangles> triangles =
      new Graphic3d_ArrayOfTriangles(static_cast<int>(count * 3));
  for (std::size_t t = 0; t < count; ++t) {
    const float* v = xyz.data() + t * 9;
    const gp_Pnt a(v[0], v[1], v[2]);
    const gp_Pnt b(v[3], v[4], v[5]);
    const gp_Pnt c(v[6], v[7], v[8]);
    const gp_Vec normal = gp_Vec(a, b).Crossed(gp_Vec(a, c));
    const double length = normal.Magnitude();
    const gp_Vec shift = length > 1e-12 ? normal * (lift / length) : gp_Vec(0.0, 0.0, 0.0);
    for (const gp_Pnt& corner : {a, b, c}) {
      triangles->AddVertex(corner.Translated(shift));
    }
  }
  occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
  aspect->SetInteriorStyle(Aspect_IS_SOLID);
  aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
  aspect->SetInteriorColor(occtColor(color));
  aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
  aspect->SetPolygonOffsets(Aspect_POM_Fill, offset, offset);
  const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
  group->SetGroupPrimitivesAspect(aspect);
  group->AddPrimitiveArray(triangles);
}

// The overhang and thin-wall triangles, in design coordinates; not
// pickable.
class PrintTriangles : public AIS_InteractiveObject {
public:
  explicit PrintTriangles(const PrintOverlay& overlay)
      : m_overhangs(overlay.overhangs), m_thin(overlay.thin), m_overhangColor(overlay.overhangColor),
        m_thinColor(overlay.thinColor), m_draft(overlay.draft), m_draftColors(overlay.draftColors),
        m_zebra(overlay.zebra), m_zebraColors(overlay.zebraColors) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // The categories' colours for another background (mitcad#1041); the
  // caller has the presentation computed again.
  void setColors(const QColor& overhang, const QColor& thin, const std::array<QColor, 3>& draft) {
    m_overhangColor = overhang;
    m_thinColor = thin;
    m_draftColors = draft;
  }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    addTriangles(presentation, m_overhangs, m_overhangColor, kOverhangLift, -1.0f);
    addTriangles(presentation, m_thin, m_thinColor, kThinLift, -2.0f);
    // Draft Analysis' classes (mitcad#2166): each triangle in one class.
    for (std::size_t c = 0; c < m_draft.size(); ++c) {
      addTriangles(presentation, m_draft[c], m_draftColors[c], kOverhangLift, -1.0f);
    }
    // A Zebra's dark and light stripes (mitcad#2517), cut along their
    // borders by the model.
    for (std::size_t b = 0; b < m_zebra.size(); ++b) {
      addTriangles(presentation, m_zebra[b], m_zebraColors[b], kOverhangLift, -1.0f);
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<float> m_overhangs;
  std::vector<float> m_thin;
  QColor m_overhangColor;
  QColor m_thinColor;
  std::array<std::vector<float>, 3> m_draft;
  std::array<QColor, 3> m_draftColors;
  std::array<std::vector<float>, 2> m_zebra;
  std::array<QColor, 2> m_zebraColors;
};

// The part of its color a Draft Analysis' class shows wherever the light
// falls (mitcad#6673); the rest follows the view's directional lights. In
// the deepest shade the classes are still apart in lightness (app.unit
// color_roles).
constexpr double kDraftUnshaded = 0.6;

// A material's share of the light, 0 to 1, the same in every channel, as
// OCCT takes it: it scales the class' color and has none of its own.
Quantity_Color evenShare(double share) { return Quantity_Color(share, share, share, Quantity_TOC_RGB); }

// A Draft Analysis' classes over the bodies (mitcad#6673): each class in its
// color, shaded so that a curved face reads as one, with the bodies' own
// edges drawn over it as the visual style draws them. The triangles are
// drawn twice, each time shaded:
//
// 1. Just behind the faces they color, with their depth: where the body's
//    own faces are not drawn (a hidden body), they hide each other, and the
//    edges at the faces still lie in front of them.
// 2. Just in front of the faces, over them, writing no depth: the edges,
//    drawn later, meet the faces' depth as they do without the analysis
//    (view/BodyStencil.hpp), so that none of them is left out where the
//    fill lies over it and none behind a face shows.
//
// How far off the faces: kOverhangLift, and what a flat triangle of a round
// face lies under it (PrintOverlay::draftLifts), which a coarse refinement
// makes long. Each corner moves along its own normal, so the triangles of a
// face stay joined and the body does not show between them. Not pickable.
class DraftTriangles : public AIS_InteractiveObject {
public:
  // `reflectance`: how much of the directional lights the classes reflect,
  // OcctViewer::m_draftReflectance.
  DraftTriangles(const PrintOverlay& overlay, double reflectance)
      : m_draft(overlay.draft), m_normals(overlay.draftNormals), m_lifts(overlay.draftLifts),
        m_colors(overlay.draftColors), m_reflectance(reflectance), m_edgesOver(std::make_shared<bool>(true)) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // The classes' colors and reflectance; the caller has the presentation
  // computed again.
  void setLook(const std::array<QColor, 3>& colors, double reflectance) {
    m_colors = colors;
    m_reflectance = reflectance;
  }
  // Whether the second drawing writes no depth, from the next frame on:
  // over a see-through body it does, as the body's faces, drawn later,
  // would tint it.
  void setEdgesOver(bool over) { *m_edgesOver = over; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    for (std::size_t c = 0; c < m_draft.size(); ++c) {
      addClass(presentation, c, false);
    }
    for (std::size_t c = 0; c < m_draft.size(); ++c) {
      addClass(presentation, c, true);
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  void addClass(const occ::handle<Prs3d_Presentation>& presentation, std::size_t c, bool front) const {
    const std::vector<float>& xyz = m_draft[c];
    const std::size_t count = xyz.size() / 9;
    if (count == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles =
        new Graphic3d_ArrayOfTriangles(static_cast<int>(count * 3), 0, Graphic3d_ArrayFlags_VertexNormal);
    for (std::size_t t = 0; t < count; ++t) {
      const float* v = xyz.data() + t * 9;
      const float* n = m_normals[c].data() + t * 9;
      const gp_Pnt corners[3] = {gp_Pnt(v[0], v[1], v[2]), gp_Pnt(v[3], v[4], v[5]), gp_Pnt(v[6], v[7], v[8])};
      gp_Vec facet = gp_Vec(corners[0], corners[1]).Crossed(gp_Vec(corners[0], corners[2]));
      const double length = facet.Magnitude();
      facet = length > 1e-12 ? facet / length : gp_Vec(0.0, 0.0, 0.0);
      for (std::size_t k = 0; k < 3; ++k) {
        const gp_Vec given(n[k * 3], n[k * 3 + 1], n[k * 3 + 2]);
        const gp_Dir normal = given.Magnitude() > 1e-6 ? gp_Dir(given)
                              : length > 1e-12         ? gp_Dir(facet)
                                                       : gp_Dir(0.0, 0.0, 1.0);
        const double lift = kOverhangLift + static_cast<double>(m_lifts[c][t * 3 + k]);
        triangles->AddVertex(corners[k].Translated(gp_Vec(normal) * (front ? lift : -lift)), normal);
      }
    }
    // The class' color as it is where the lights are the brightest, no less
    // than kDraftUnshaded of it anywhere: matte, and the ambient light, the
    // same all round, left out, so that the shade shows the shape alone.
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_UserDefined);
    material.SetMaterialType(Graphic3d_MATERIAL_ASPECT); // the color is the aspect's
    material.SetAmbientColor(evenShare(0.0));
    material.SetDiffuseColor(evenShare(m_reflectance));
    material.SetSpecularColor(evenShare(0.0));
    material.SetEmissiveColor(evenShare(kDraftUnshaded));
    occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
    aspect->SetInteriorStyle(Aspect_IS_SOLID);
    aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Phong);
    aspect->SetFrontMaterial(material);
    aspect->SetBackMaterial(material);
    aspect->SetInteriorColor(occtColor(m_colors[c]));
    aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    const float offset = front ? -1.0f : 1.0f;
    aspect->SetPolygonOffsets(Aspect_POM_Fill, offset, offset);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    const bool stopped = front && stopDepthWrites(group, m_edgesOver);
    group->AddPrimitiveArray(triangles);
    if (stopped) {
      restoreDepthWrites(group);
    }
  }

  std::array<std::vector<float>, 3> m_draft;
  std::array<std::vector<float>, 3> m_normals;
  std::array<std::vector<float>, 3> m_lifts;
  std::array<QColor, 3> m_colors;
  double m_reflectance = 1.0;
  std::shared_ptr<bool> m_edgesOver;
};

// How far a triangle is moved off the face it lies on along its normal:
// `lift` mm along the cross product of its edges, nothing for a sliver.
gp_Vec liftOf(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c, double lift) {
  const gp_Vec normal = gp_Vec(a, b).Crossed(gp_Vec(a, c));
  const double length = normal.Magnitude();
  return length > 1e-12 ? normal * (lift / length) : gp_Vec(0.0, 0.0, 0.0);
}

// A Curvature Map's triangles (mitcad#2517): each corner in its own color,
// shading across the triangle, flat (light does not darken them), both
// sides, in front of the faces they lie on; not pickable.
class ShadedTriangles : public AIS_InteractiveObject {
public:
  ShadedTriangles(const std::vector<float>& xyz, const std::vector<QRgb>& colors) : m_xyz(xyz), m_colors(colors) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const std::size_t count = std::min(m_xyz.size() / 9, m_colors.size() / 3);
    if (mode != 0 || count == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles =
        new Graphic3d_ArrayOfTriangles(static_cast<int>(count * 3), 0, Graphic3d_ArrayFlags_VertexColor);
    for (std::size_t t = 0; t < count; ++t) {
      const float* v = m_xyz.data() + t * 9;
      const gp_Pnt corners[3] = {gp_Pnt(v[0], v[1], v[2]), gp_Pnt(v[3], v[4], v[5]), gp_Pnt(v[6], v[7], v[8])};
      const gp_Vec shift = liftOf(corners[0], corners[1], corners[2], kOverhangLift);
      for (std::size_t k = 0; k < 3; ++k) {
        triangles->AddVertex(corners[k].Translated(shift), occtColor(QColor::fromRgb(m_colors[t * 3 + k])));
      }
    }
    occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
    aspect->SetInteriorStyle(Aspect_IS_SOLID);
    aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    aspect->SetInteriorColor(occtColor(QColor::fromRgb(m_colors[0])));
    aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    aspect->SetPolygonOffsets(Aspect_POM_Fill, -1.0f, -1.0f);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(triangles);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<float> m_xyz;
  std::vector<QRgb> m_colors;
};

// An Isocurve Analysis' curves (mitcad#2517): polylines on the faces (the
// model's points lifted a little along the face's normal), each point in
// its color, depth-tested with the bodies; not pickable.
class IsoLines : public AIS_InteractiveObject {
public:
  IsoLines(const std::vector<std::vector<float>>& lines, const std::vector<std::vector<QRgb>>& colors)
      : m_lines(lines), m_colors(colors) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    std::size_t segments = 0;
    const std::size_t lines = std::min(m_lines.size(), m_colors.size());
    for (std::size_t l = 0; l < lines; ++l) {
      const std::size_t points = std::min(m_lines[l].size() / 3, m_colors[l].size());
      segments += points > 1 ? points - 1 : 0;
    }
    if (mode != 0 || segments == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfSegments> array =
        new Graphic3d_ArrayOfSegments(static_cast<int>(segments * 2), 0, Graphic3d_ArrayFlags_VertexColor);
    QRgb first = 0;
    bool any = false;
    for (std::size_t l = 0; l < lines; ++l) {
      const std::vector<float>& line = m_lines[l];
      const std::vector<QRgb>& shades = m_colors[l];
      const std::size_t points = std::min(line.size() / 3, shades.size());
      for (std::size_t i = 0; i + 1 < points; ++i) {
        for (const std::size_t at : {i, i + 1}) {
          array->AddVertex(gp_Pnt(line[at * 3], line[at * 3 + 1], line[at * 3 + 2]),
                           occtColor(QColor::fromRgb(shades[at])));
        }
        if (!any) {
          first = shades[i];
          any = true;
        }
      }
    }
    // Each point has its own color; the aspect's is the first point's.
    occ::handle<Graphic3d_AspectLine3d> aspect =
        new Graphic3d_AspectLine3d(occtColor(QColor::fromRgb(first)), Aspect_TOL_SOLID, 1.5);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(array);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<std::vector<float>> m_lines;
  std::vector<std::vector<QRgb>> m_colors;
};

// An Environment Map's faces (mitcad#2517): the triangles with their
// corners' normals, a little in front of the faces, in a layer of their own
// that alone takes the view's environment texture: the view's shading
// reflects the picture in them by the camera's direction (a sphere map), so
// the reflection moves over the faces as the view turns. Not pickable.
class MirrorTriangles : public AIS_InteractiveObject {
public:
  MirrorTriangles(const std::vector<float>& xyz, const std::vector<float>& normals, const QColor& base)
      : m_xyz(xyz), m_normals(normals), m_base(base) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const std::size_t count = std::min(m_xyz.size(), m_normals.size()) / 9;
    if (mode != 0 || count == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles =
        new Graphic3d_ArrayOfTriangles(static_cast<int>(count * 3), 0, Graphic3d_ArrayFlags_VertexNormal);
    for (std::size_t t = 0; t < count; ++t) {
      const float* v = m_xyz.data() + t * 9;
      const float* n = m_normals.data() + t * 9;
      const gp_Pnt corners[3] = {gp_Pnt(v[0], v[1], v[2]), gp_Pnt(v[3], v[4], v[5]), gp_Pnt(v[6], v[7], v[8])};
      const gp_Vec shift = liftOf(corners[0], corners[1], corners[2], kOverhangLift);
      const gp_Vec facet = shift.Magnitude() > 0.0 ? shift : gp_Vec(0.0, 0.0, 1.0);
      for (std::size_t k = 0; k < 3; ++k) {
        const gp_Vec normal(n[k * 3], n[k * 3 + 1], n[k * 3 + 2]);
        triangles->AddVertex(corners[k].Translated(shift),
                             gp_Dir(normal.Magnitude() > 1e-9 ? normal : facet));
      }
    }
    occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
    aspect->SetInteriorStyle(Aspect_IS_SOLID);
    aspect->SetInteriorColor(occtColor(m_base));
    aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    aspect->SetPolygonOffsets(Aspect_POM_Fill, -1.0f, -1.0f);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(triangles);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<float> m_xyz;
  std::vector<float> m_normals;
  QColor m_base;
};

// A picture as OCCT's pixels, top row first.
occ::handle<Image_PixMap> pixelsOf(const QImage& image) {
  const QImage straight = image.convertToFormat(QImage::Format_ARGB32);
  occ::handle<Image_PixMap> pixels = new Image_PixMap();
  pixels->InitZero(Image_Format_BGRA, static_cast<std::size_t>(straight.width()),
                   static_cast<std::size_t>(straight.height()));
  pixels->SetTopDown(true);
  // QImage's ARGB32 is B, G, R, A in memory on little-endian machines.
  for (int y = 0; y < straight.height(); ++y) {
    std::memcpy(pixels->ChangeRow(static_cast<std::size_t>(y)), straight.constScanLine(y),
                static_cast<std::size_t>(straight.width()) * 4);
  }
  return pixels;
}

// The narrow gaps between bodies (mitcad#1519): a line between each gap's
// closest points and a dot at each end, in the gaps' colour, over the
// bodies (a gap lies between two faces, which would hide it); not
// pickable.
class PrintGaps : public AIS_InteractiveObject {
public:
  PrintGaps(const std::vector<float>& points, const QColor& color) : m_points(points), m_color(color) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // The gaps' colour for another background (mitcad#1041); the caller has
  // the presentation computed again.
  void setColor(const QColor& color) { m_color = color; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const std::size_t count = m_points.size() / 6;
    if (mode != 0 || count == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfSegments> lines = new Graphic3d_ArrayOfSegments(static_cast<int>(count * 2));
    occ::handle<Graphic3d_ArrayOfPoints> ends = new Graphic3d_ArrayOfPoints(static_cast<int>(count * 2));
    for (std::size_t g = 0; g < count; ++g) {
      const float* v = m_points.data() + g * 6;
      const gp_Pnt a(v[0], v[1], v[2]);
      const gp_Pnt b(v[3], v[4], v[5]);
      lines->AddVertex(a);
      lines->AddVertex(b);
      ends->AddVertex(a);
      ends->AddVertex(b);
    }
    const Quantity_Color color = occtColor(m_color);
    occ::handle<Graphic3d_AspectLine3d> lineAspect = new Graphic3d_AspectLine3d(color, Aspect_TOL_SOLID, 3.0);
    const occ::handle<Graphic3d_Group> lineGroup = presentation->NewGroup();
    lineGroup->SetGroupPrimitivesAspect(lineAspect);
    lineGroup->AddPrimitiveArray(lines);
    occ::handle<Graphic3d_AspectMarker3d> endAspect = new Graphic3d_AspectMarker3d(Aspect_TOM_BALL, color, 2.0);
    const occ::handle<Graphic3d_Group> endGroup = presentation->NewGroup();
    endGroup->SetGroupPrimitivesAspect(endAspect);
    endGroup->AddPrimitiveArray(ends);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<float> m_points;
  QColor m_color;
};

// Point Cloud Deviation's points (mitcad#2240): each in its own colour,
// depth-tested with the bodies, not pickable.
class DeviationPoints : public AIS_InteractiveObject {
public:
  DeviationPoints(const std::vector<float>& points, const std::vector<QRgb>& colors)
      : m_points(points), m_colors(colors) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const std::size_t count = std::min(m_points.size() / 3, m_colors.size());
    if (mode != 0 || count == 0) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfPoints> points = new Graphic3d_ArrayOfPoints(static_cast<int>(count), true);
    for (std::size_t i = 0; i < count; ++i) {
      const float* v = m_points.data() + i * 3;
      const QColor color = QColor::fromRgb(m_colors[i]);
      points->AddVertex(gp_Pnt(v[0], v[1], v[2]), occtColor(color));
    }
    // Each point has its own colour; the aspect's is the first point's.
    occ::handle<Graphic3d_AspectMarker3d> aspect =
        new Graphic3d_AspectMarker3d(Aspect_TOM_POINT, occtColor(QColor::fromRgb(m_colors[0])), 4.0);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(points);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<float> m_points;
  std::vector<QRgb> m_colors;
};

// The cards over the view (view/ViewCard.hpp, shared with the simulation
// results' legend, mitcad#1335), by the names this file gave them.
using PrintCard = ViewCard;

void drawCard(QPainter& painter, const QRectF& rect, const QPalette& palette) {
  drawViewCard(painter, rect, palette);
}

QImage cardImage(const QSizeF& size, qreal ratio) { return viewCardImage(size, ratio); }

void showCard(const occ::handle<AIS_InteractiveContext>& context, const occ::handle<AIS_InteractiveObject>& card,
              bool shown, Graphic3d_ZLayerId layer) {
  showViewCard(context, card, shown, layer);
}

// Paints a marker card: a ring in `color` with a white halo and a dot,
// around the point at the image's origin, and the label's card beside it;
// drawn at the point wherever the camera looks from, at its size on the
// screen.
void paintMarker(PrintCard& card, const gp_Pnt& point, const QString& label, const QColor& color, const QFont& font,
                 const QPalette& palette, qreal ratio) {
  const QFontMetrics metrics(font);
  const qreal line = metrics.height();
  constexpr qreal ring = kMarker + 2.0;
  QRectF area(-ring, -ring, 2.0 * ring, 2.0 * ring);
  QRectF labelCard;
  if (!label.isEmpty()) {
    labelCard = QRectF(kMarker + 6.0, -line / 2.0 - kPadding / 2.0, metrics.horizontalAdvance(label) + 2.0 * kPadding,
                       line + kPadding);
    area |= labelCard.adjusted(-1.0, -1.0, 1.0, 1.0);
  }
  // The point on a whole pixel of the image.
  const QPoint origin(static_cast<int>(std::ceil(-area.left() * ratio)),
                      static_cast<int>(std::ceil(-area.top() * ratio)));
  QImage image =
      cardImage(QSizeF(origin.x() / ratio + area.right() + 1.0, origin.y() / ratio + area.bottom() + 1.0), ratio);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setFont(font);
  painter.translate(origin.x() / ratio, origin.y() / ratio);
  const QPointF at(0.0, 0.0);
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(QColor(255, 255, 255, 220), 4.0));
  painter.drawEllipse(at, kMarker, kMarker);
  painter.setPen(QPen(color, 2.0));
  painter.drawEllipse(at, kMarker, kMarker);
  painter.setPen(Qt::NoPen);
  painter.setBrush(color);
  painter.drawEllipse(at, 2.5, 2.5);
  if (!label.isEmpty()) {
    drawCard(painter, labelCard, palette);
    painter.setPen(palette.color(QPalette::WindowText));
    painter.drawText(labelCard, Qt::AlignCenter, label);
  }
  painter.end();
  card.setImage(image, origin);
  card.SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_ZoomRotatePers, point));
}

} // namespace

void OcctViewer::setPrintOverlay(const PrintOverlay& overlay) {
  if (!m_printTriangles.IsNull()) {
    m_context->Remove(m_printTriangles, false);
    m_printTriangles.Nullify();
  }
  const bool drafts = !overlay.draft[0].empty() || !overlay.draft[1].empty() || !overlay.draft[2].empty();
  const bool stripes = !overlay.zebra[0].empty() || !overlay.zebra[1].empty(); // mitcad#2517
  // A Draft Analysis' classes, shaded with the edges over them (mitcad#6673).
  const bool shadedDraft = std::any_of(overlay.draftNormals.cbegin(), overlay.draftNormals.cend(),
                                       [](const std::vector<float>& normals) { return !normals.empty(); });
  const QStringList draftBodies = shadedDraft ? overlay.draftBodies : QStringList();
  const bool otherBodies = draftBodies != m_draftBodies;
  m_draftBodies = draftBodies;
  m_draftLook.clear();
  if (shadedDraft) {
    m_printTriangles = new DraftTriangles(overlay, m_draftReflectance);
    m_context->Display(m_printTriangles, 0, -1, false);
  } else if (!overlay.overhangs.empty() || !overlay.thin.empty() || drafts || stripes) {
    m_printTriangles = new PrintTriangles(overlay);
    m_context->Display(m_printTriangles, 0, -1, false);
  }
  // A Curvature Map's colored triangles, an Isocurve Analysis' curves and
  // an Environment Map's mirrored faces (mitcad#2517).
  for (occ::handle<AIS_InteractiveObject>* object : {&m_surfaceShading, &m_surfaceLines}) {
    if (!object->IsNull()) {
      m_context->Remove(*object, false);
      object->Nullify();
    }
  }
  if (!overlay.shaded.empty()) {
    m_surfaceShading = new ShadedTriangles(overlay.shaded, overlay.shadedColors);
    m_context->Display(m_surfaceShading, 0, -1, false);
  }
  if (!overlay.isoLines.empty()) {
    m_surfaceLines = new IsoLines(overlay.isoLines, overlay.isoColors);
    m_context->Display(m_surfaceLines, 0, -1, false);
  }
  setEnvironmentMap(overlay);
  if (!m_printGaps.IsNull()) {
    m_context->Remove(m_printGaps, false);
    m_printGaps.Nullify();
  }
  m_printGapRole = !overlay.distanceLine           ? ColorRole::PrintGap
                   : overlay.closerThanClearance ? ColorRole::Interference
                                                 : ColorRole::PreviewTarget;
  if (!overlay.gaps.empty()) {
    m_printGaps = new PrintGaps(overlay.gaps, overlay.gapColor);
    m_context->Display(m_printGaps, 0, -1, false);
    m_context->SetZLayer(m_printGaps, Graphic3d_ZLayerId_Topmost);
  }
  // Point Cloud Deviation's points (mitcad#2240), and their distances for
  // the hover's words (deviationToolTip).
  if (!m_deviationPoints.IsNull()) {
    m_context->Remove(m_deviationPoints, false);
    m_deviationPoints.Nullify();
  }
  m_deviationPlaces = overlay.cloudPoints;
  m_deviationDistances = overlay.cloudDistances;
  m_printUnit = overlay.unit; // mitcad#3449
  // Thickness Analysis' pieces and their walls (mitcad#2639), for the
  // hover's words (thicknessToolTip).
  if (overlay.thicknessValues.empty()) {
    m_thicknessPieces.clear();
    m_thicknessWalls.clear();
  } else {
    m_thicknessPieces = overlay.shaded;
    m_thicknessWalls = overlay.thicknessValues;
  }
  // A Symmetry Check's classes (mitcad#3867), for the hover's words
  // (symmetryToolTip) and its colors on another background.
  m_printSymmetry = overlay.symmetry;
  m_printAccessibility = overlay.accessibility; // mitcad#6673
  m_symmetryClasses = overlay.symmetry ? overlay.draft : std::array<std::vector<float>, 3>{};
  if (!overlay.cloudPoints.empty()) {
    m_deviationPoints = new DeviationPoints(overlay.cloudPoints, overlay.cloudColors);
    m_context->Display(m_deviationPoints, 0, -1, false);
  }
  if (m_printLabels == nullptr && !overlay.isEmpty()) {
    m_printLabels = new PrintOverlayLabels(this, m_context, [this] { sceneChanged(); });
  }
  if (m_printLabels != nullptr) {
    m_printLabels->setOverlay(overlay);
  }
  // For UI tests: what is drawn, when it changes; and how often it was set
  // while the view was navigated (a camera move computes nothing again).
  const QString logged = printOverlayLog(overlay);
  if (logged != m_loggedPrintOverlay) {
    m_loggedPrintOverlay = logged;
    qDebug().noquote() << logged;
  }
  if (m_navigationState.active()) {
    ++m_navigationPrintOverlays;
  }
  if (otherBodies && !m_shownHighlights.empty()) {
    setHighlights(m_shownHighlights); // filled on those bodies or not (onDraftClasses)
  }
  sceneChanged();
}

void OcctViewer::setEnvironmentMap(const PrintOverlay& overlay) {
  // An Environment Map (mitcad#2517): its faces in a layer of their own,
  // the only one that takes the view's environment texture, which is set
  // to the picture only while one is shown.
  if (!m_surfaceMirror.IsNull()) {
    m_context->Remove(m_surfaceMirror, false);
    m_surfaceMirror.Nullify();
  }
  if (overlay.mirror.empty() || overlay.environment.isNull()) {
    if (!m_view->TextureEnv().IsNull()) {
      m_view->SetTextureEnv(occ::handle<Graphic3d_TextureEnv>());
    }
    return;
  }
  if (m_environmentLayer == Graphic3d_ZLayerId_UNKNOWN) {
    // Just after the bodies' layer, against their depth; the layers of the
    // edges come after it.
    Graphic3d_ZLayerSettings mirror;
    mirror.SetName("environment map");
    mirror.SetClearDepth(false);
    mirror.SetEnvironmentTexture(true);
    m_viewer->InsertLayerAfter(m_environmentLayer, mirror, Graphic3d_ZLayerId_Default);
    // Every other layer draws without it: the bodies, the edges, the
    // sketches and the overlays keep their own shading.
    NCollection_Sequence<int> layers;
    m_viewer->GetAllZLayers(layers);
    for (int i = 1; i <= layers.Length(); ++i) {
      const int layer = layers.Value(i);
      if (layer == m_environmentLayer) {
        continue;
      }
      Graphic3d_ZLayerSettings settings = m_viewer->ZLayerSettings(layer);
      if (settings.UseEnvironmentTexture()) {
        settings.SetEnvironmentTexture(false);
        m_viewer->SetZLayerSettings(layer, settings);
      }
    }
  }
  occ::handle<Graphic3d_TextureEnv> texture = new Graphic3d_TextureEnv(pixelsOf(overlay.environment));
  m_view->SetTextureEnv(texture);
  m_surfaceMirror = new MirrorTriangles(overlay.mirror, overlay.mirrorNormals, overlay.zebraColors[1]);
  m_context->Display(m_surfaceMirror, 0, -1, false);
  m_context->SetZLayer(m_surfaceMirror, m_environmentLayer);
}

PrintOverlayLabels::PrintOverlayLabels(OcctViewer* viewer, occ::handle<AIS_InteractiveContext> context,
                                       std::function<void()> changed)
    : QObject(viewer), m_viewer(viewer), m_context(std::move(context)), m_changed(std::move(changed)),
      m_marker(new PrintCard()), m_gapMarker(new PrintCard()), m_legend(new PrintCard()),
      m_thickMarker(new PrintCard()) {
  // A frame was drawn: the screen, the theme or the cards over the view
  // may have changed (the camera alone changes nothing here: the view
  // keeps the marker at its point).
  connect(viewer, &OcctViewer::viewChanged, this, [this] {
    if (m_shown) {
      follow();
    }
  });
}

void PrintOverlayLabels::setOverlay(const PrintOverlay& overlay) {
  m_point.reset();
  if (overlay.thinnest) {
    const std::array<double, 3>& p = *overlay.thinnest;
    m_point = gp_Pnt(p[0], p[1], p[2]);
  }
  m_label = overlay.thinnestLabel;
  m_gapPoint.reset();
  if (overlay.narrowest) {
    const std::array<double, 3>& g = *overlay.narrowest;
    m_gapPoint = gp_Pnt(g[0], g[1], g[2]);
  }
  m_gapLabel = overlay.narrowestLabel;
  m_gapColor = overlay.gapColor;
  // Thickness Analysis' thickest wall (mitcad#2639).
  m_thickPoint.reset();
  if (overlay.thickest) {
    const std::array<double, 3>& t = *overlay.thickest;
    m_thickPoint = gp_Pnt(t[0], t[1], t[2]);
  }
  m_thickLabel = overlay.thickestLabel;
  m_thickColor = overlay.thickColor;
  // A Curvature Comb's markers (mitcad#3636).
  m_markers.clear();
  for (const PrintOverlay::Marker& marker : overlay.markers) {
    m_markers.push_back({gp_Pnt(marker.point[0], marker.point[1], marker.point[2]), marker.label, marker.color});
  }
  m_draftColors = overlay.draftColors;
  m_deviationColors = overlay.deviationColors;
  m_unmeasuredColor = overlay.unmeasuredColor;
  m_title = overlay.title;
  m_entries = overlay.legend;
  m_surface = overlay.surface;
  m_markerColor = overlay.thinColor;
  m_shown = !overlay.isEmpty();
  paintCards();
}

void PrintOverlayLabels::setColors(const QColor& overhang, const QColor& thin, const QColor& gap,
                                   const std::array<QColor, 3>& draft) {
  // The legend's categories: a Draft Analysis' classes have their colours
  // (mitcad#2166), the thin walls' entry has the marker's colour, the
  // narrow gaps' the gap marker's, the other is the overhangs'. A surface
  // quality analysis' colors are the same on either background
  // (mitcad#2517): its entries stay.
  for (auto& entry : m_entries) {
    if (m_surface) {
      break;
    }
    // A Point Cloud Deviation's scale (mitcad#2240) keeps its colours: its
    // points were coloured with them.
    if (entry.first.isValid() &&
        (std::find(m_deviationColors.cbegin(), m_deviationColors.cend(), entry.first) != m_deviationColors.cend() ||
         entry.first == m_unmeasuredColor)) {
      continue;
    }
    const auto known = std::find(m_draftColors.cbegin(), m_draftColors.cend(), entry.first);
    if (entry.first.isValid() && known != m_draftColors.cend()) {
      entry.first = draft[static_cast<std::size_t>(known - m_draftColors.cbegin())];
      continue;
    }
    entry.first = entry.first == m_markerColor ? thin : entry.first == m_gapColor ? gap : overhang;
  }
  m_markerColor = thin;
  m_gapColor = gap;
  m_draftColors = draft;
  if (m_shown) {
    paintCards();
    m_changed();
  }
}

std::array<QColor, 3> OcctViewer::classColors(bool accessibility, bool dark) {
  if (accessibility) {
    return {viewColor(ColorRole::AccessReached, dark), viewColor(ColorRole::AccessUnreached, dark),
            viewColor(ColorRole::AccessPartly, dark)};
  }
  return {viewColor(ColorRole::DraftPositive, dark), viewColor(ColorRole::DraftUnder, dark),
          viewColor(ColorRole::DraftNegative, dark)};
}

double OcctViewer::draftReflectance(double brightest) {
  return brightest > 0.0 ? std::min((1.0 - kDraftUnshaded) / brightest, 1.0) : 0.0;
}

bool OcctViewer::onDraftClasses(const HighlightDisplay& highlight) const {
  if (m_draftBodies.isEmpty()) {
    return false;
  }
  if (highlight.item.kind != SelectKind::Component) {
    const auto body = m_bodies.find(highlightBody(highlight));
    return body != m_bodies.end() && m_draftBodies.contains(QString::fromStdString(body->second.uid));
  }
  const std::string occurrence = highlight.item.occurrence.toStdString();
  return std::any_of(m_bodies.begin(), m_bodies.end(), [this, &occurrence](const auto& body) {
    const BodyEntry& entry = body.second;
    return (occurrence.empty() || entry.occurrence == occurrence || entry.occurrence.rfind(occurrence + "/", 0) == 0) &&
           m_draftBodies.contains(QString::fromStdString(entry.uid));
  });
}

void OcctViewer::followDraftBodies() {
  auto* const draft = dynamic_cast<DraftTriangles*>(m_printTriangles.get());
  if (draft == nullptr) {
    return;
  }
  // Drawn after the bodies' faces, over them; in Wireframe, which has none,
  // before the bodies' edges, which their depth then hides behind it.
  const bool wireframe = m_visualStyle == VisualStyle::Wireframe;
  // Over a body drawn see-through (the Translucent style, a transparent or
  // faded body, a ghost, one outside the active component) with its depth,
  // as that body's faces come last.
  bool seeThrough = false;
  for (const auto& [key, entry] : m_bodies) {
    const bool faint = entry.style == BodyDisplay::Style::Ghost ||
                       (entry.style == BodyDisplay::Style::Normal &&
                        (entry.inactive || (entry.fade > 0.0 && !wireframe) ||
                         drawnSeeThrough(entry) || drawnTranslucent(entry)));
    seeThrough = seeThrough || (faint && m_draftBodies.contains(QString::fromStdString(entry.uid)));
  }
  const QString look = seeThrough  ? QStringLiteral("over see-through bodies")
                       : wireframe ? QStringLiteral("under the bodies' lines")
                                   : QStringLiteral("shaded, the bodies' edges over them");
  if (look == m_draftLook) {
    return;
  }
  m_draftLook = look;
  draft->setEdgesOver(!seeThrough);
  m_context->SetDisplayPriority(m_printTriangles, wireframe ? Graphic3d_DisplayPriority_Below
                                                            : Graphic3d_DisplayPriority_Above);
  // For the UI tests (mitcad#6673).
  qDebug().noquote() << QStringLiteral("Draft classes drawn: %1").arg(look);
}

void OcctViewer::recolorPrintOverlay() {
  const QColor overhang = viewColor(ColorRole::PrintOverhang, m_backgroundDark);
  const QColor thin = viewColor(ColorRole::PrintThin, m_backgroundDark);
  // A Minimum Distance's line in its own role (mitcad#2519).
  const QColor gap = viewColor(m_printGapRole, m_backgroundDark);
  // The three classes are Draft Analysis', Accessibility Analysis'
  // (mitcad#6673) or a Symmetry Check's (mitcad#3867), each in its own roles.
  const std::array<QColor, 3> draft =
      m_printSymmetry ? symmetryColors(m_backgroundDark) : classColors(m_printAccessibility, m_backgroundDark);
  if (auto* triangles = dynamic_cast<PrintTriangles*>(m_printTriangles.get())) {
    triangles->setColors(overhang, thin, draft);
    m_context->Redisplay(m_printTriangles, false);
  } else if (auto* classes = dynamic_cast<DraftTriangles*>(m_printTriangles.get())) {
    classes->setLook(draft, m_draftReflectance);
    m_context->Redisplay(m_printTriangles, false);
  }
  if (auto* gaps = dynamic_cast<PrintGaps*>(m_printGaps.get())) {
    gaps->setColor(gap);
    m_context->Redisplay(m_printGaps, false);
  }
  if (m_printLabels != nullptr) {
    m_printLabels->setColors(overhang, thin, gap, draft);
  }
}

void PrintOverlayLabels::follow() {
  if (m_viewer->devicePixelRatioF() != m_ratio || m_viewer->palette().cacheKey() != m_paletteKey) {
    paintCards();
    m_changed();
  } else if (m_viewer->overlayInsets() != m_insets) {
    placeLegend();
    m_changed();
  }
}

void PrintOverlayLabels::paintCards() {
  m_ratio = m_viewer->devicePixelRatioF();
  m_paletteKey = m_viewer->palette().cacheKey();
  const QPalette palette = m_viewer->palette();
  const QFont font = m_viewer->font();
  const QFontMetrics metrics(font);
  const qreal line = metrics.height();
  auto* marker = static_cast<PrintCard*>(m_marker.get());
  auto* legend = static_cast<PrintCard*>(m_legend.get());

  // The thinnest point: a ring in the thin walls' colour with a dot, and
  // its label beside it, over everything (it may lie inside the body), at
  // the point wherever the camera looks from.
  const bool markerShown = m_shown && m_point.has_value();
  if (markerShown) {
    paintMarker(*marker, *m_point, m_label, m_markerColor, font, palette, m_ratio);
  }
  showCard(m_context, m_marker, markerShown, Graphic3d_ZLayerId_Topmost);
  // The smallest narrow gap (mitcad#1519) likewise, in the gaps' colour.
  const bool gapShown = m_shown && m_gapPoint.has_value();
  if (gapShown) {
    paintMarker(*static_cast<PrintCard*>(m_gapMarker.get()), *m_gapPoint, m_gapLabel, m_gapColor, font, palette,
                m_ratio);
  }
  showCard(m_context, m_gapMarker, gapShown, Graphic3d_ZLayerId_Topmost);
  // Thickness Analysis' thickest wall (mitcad#2639) likewise, in the
  // scale's thick end.
  const bool thickShown = m_shown && m_thickPoint.has_value();
  if (thickShown) {
    paintMarker(*static_cast<PrintCard*>(m_thickMarker.get()), *m_thickPoint, m_thickLabel, m_thickColor, font,
                palette, m_ratio);
  }
  showCard(m_context, m_thickMarker, thickShown, Graphic3d_ZLayerId_Topmost);
  // A Curvature Comb's markers (mitcad#3636) likewise, each in its color.
  while (m_markerCards.size() < m_markers.size()) {
    m_markerCards.push_back(new PrintCard());
  }
  for (std::size_t i = 0; i < m_markerCards.size(); ++i) {
    const bool shown = m_shown && i < m_markers.size();
    if (shown) {
      const Marker& comb = m_markers[i];
      paintMarker(*static_cast<PrintCard*>(m_markerCards[i].get()), comb.point, comb.label, comb.color, font, palette,
                  m_ratio);
    }
    showCard(m_context, m_markerCards[i], shown, Graphic3d_ZLayerId_Topmost);
  }

  // The legend in the lower left corner, clear of the cards over the view
  // (placeLegend).
  const bool legendShown = m_shown && !m_entries.empty();
  if (legendShown) {
    QFont bold = font;
    bold.setBold(true);
    const QFontMetrics boldMetrics(bold);
    qreal textWidth = boldMetrics.horizontalAdvance(m_title);
    for (const auto& entry : m_entries) {
      textWidth = std::max(textWidth, kSwatch + 6.0 + metrics.horizontalAdvance(entry.second));
    }
    const qreal cardHeight =
        line * static_cast<qreal>(m_entries.size() + (m_title.isEmpty() ? 0 : 1)) + 2.0 * kPadding;
    // A pixel around the card for its border.
    const QRectF card(1.0, 1.0, textWidth + 2.0 * kPadding, cardHeight);
    QImage image = cardImage(QSizeF(card.width() + 2.0, card.height() + 2.0), m_ratio);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    drawCard(painter, card, palette);
    qreal row = card.top() + kPadding;
    const qreal textLeft = card.left() + kPadding;
    if (!m_title.isEmpty()) {
      painter.setFont(bold);
      painter.setPen(palette.color(QPalette::WindowText));
      painter.drawText(QRectF(textLeft, row, textWidth, line), Qt::AlignLeft | Qt::AlignVCenter, m_title);
      row += line;
    }
    painter.setFont(font);
    for (const auto& [color, words] : m_entries) {
      painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
      painter.setBrush(color);
      painter.drawRect(QRectF(textLeft, row + (line - kSwatch) / 2.0, kSwatch, kSwatch));
      painter.setPen(palette.color(QPalette::WindowText));
      painter.drawText(QRectF(textLeft + kSwatch + 6.0, row, textWidth - kSwatch - 6.0, line),
                       Qt::AlignLeft | Qt::AlignVCenter, words);
      row += line;
    }
    painter.end();
    // The origin at the image's lower left corner.
    legend->setImage(image, QPoint(0, image.height()));
    placeLegend();
  }
  showCard(m_context, m_legend, legendShown, Graphic3d_ZLayerId_TopOSD);
}

void PrintOverlayLabels::placeLegend() {
  // The card's lower left corner kMargin from the view's, inside the
  // overlay insets (the card is drawn a pixel inside its image).
  m_insets = m_viewer->overlayInsets();
  const NCollection_Vec2<int> offset(qRound((m_insets.left() + kMargin - 1.0) * m_ratio),
                                     qRound((m_insets.bottom() + kMargin - 1.0) * m_ratio));
  m_legend->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_2d, Aspect_TOTP_LEFT_LOWER, offset));
}

bool OcctViewer::deviationToolTip(const QPoint& at, const QPoint& global) {
  // The measured point nearest the pointer, within a few pixels: its
  // distance in words (mitcad#2240).
  constexpr double kReach = 6.0;
  const std::size_t count = std::min(m_deviationPlaces.size() / 3, m_deviationDistances.size());
  if (m_deviationPoints.IsNull() || count == 0) {
    return false;
  }
  double best = kReach * kReach;
  std::optional<std::size_t> found;
  for (std::size_t i = 0; i < count; ++i) {
    const float* v = m_deviationPlaces.data() + i * 3;
    const QPointF p = toWidgetF(gp_Pnt(v[0], v[1], v[2]));
    const double dx = p.x() - at.x();
    const double dy = p.y() - at.y();
    if (dx * dx + dy * dy < best) {
      best = dx * dx + dy * dy;
      found = i;
    }
  }
  if (!found) {
    return false;
  }
  const double d = m_deviationDistances[*found];
  const QString side = d > 0.0 ? tr("outside") : d < 0.0 ? tr("inside") : tr("on the faces");
  // In the design's length unit (mitcad#3449); a mm design's words as
  // they were.
  const QString distance =
      readoutLength(std::abs(d), m_printUnit, QStringLiteral("%1 mm").arg(QString::number(std::abs(d), 'f', 3)));
  const QString tip = tr("Distance %1 (%2)").arg(distance, side);
  // For UI tests: what the hover says.
  qDebug().noquote() << QStringLiteral("Deviation hover: %1").arg(tip);
  // Closed once the pointer leaves the point's reach, never in the way of
  // a click (mitcad#4105).
  const float* v = m_deviationPlaces.data() + *found * 3;
  const QPointF point = toWidgetF(gp_Pnt(v[0], v[1], v[2]));
  showViewToolTip(global, tip, this,
                  QRectF(point.x() - kReach, point.y() - kReach, 2.0 * kReach, 2.0 * kReach).toAlignedRect());
  return true;
}

bool OcctViewer::thicknessToolTip(const QPoint& at, const QPoint& global) {
  // The colored piece under the pointer, the nearest along its ray: the
  // wall behind it in words (mitcad#2639).
  if (m_thicknessWalls.empty()) {
    return false;
  }
  const std::optional<std::pair<gp_Pnt, gp_Dir>> ray = pointerRay(QPointF(at));
  if (!ray) {
    return false;
  }
  const std::array<double, 3> origin{ray->first.X(), ray->first.Y(), ray->first.Z()};
  const std::array<double, 3> direction{ray->second.X(), ray->second.Y(), ray->second.Z()};
  const std::optional<double> wall = thicknessAt(m_thicknessPieces, m_thicknessWalls, origin, direction);
  if (!wall) {
    return false;
  }
  const QString tip = tr("Wall thickness %1")
                          .arg(readoutLength(*wall, m_printUnit,
                                             QStringLiteral("%1 mm").arg(QString::number(*wall, 'f', 3))));
  // For UI tests: what the hover says.
  qDebug().noquote() << QStringLiteral("Thickness hover: %1").arg(tip);
  // The pointer's own place: a move closes it, the next rest asks for the
  // face then under it; never in the way of a click (mitcad#4105).
  showViewToolTip(global, tip, this, QRect());
  return true;
}

bool OcctViewer::symmetryToolTip(const QPoint& at, const QPoint& global) {
  // The colored face under the pointer, the nearest along its ray: its
  // class in words (mitcad#3867).
  if (!m_printSymmetry ||
      (m_symmetryClasses[0].empty() && m_symmetryClasses[1].empty() && m_symmetryClasses[2].empty())) {
    return false;
  }
  const std::optional<std::pair<gp_Pnt, gp_Dir>> ray = pointerRay(QPointF(at));
  if (!ray) {
    return false;
  }
  const std::array<double, 3> origin{ray->first.X(), ray->first.Y(), ray->first.Z()};
  const std::array<double, 3> direction{ray->second.X(), ray->second.Y(), ray->second.Z()};
  const std::optional<int> found = symmetryClassAt(m_symmetryClasses, origin, direction);
  if (!found) {
    return false;
  }
  const QString tip = symmetryHoverText(*found);
  // For UI tests: what the hover says.
  qDebug().noquote() << QStringLiteral("Symmetry hover: %1").arg(tip);
  // The pointer's own place, as the thickness hover's (mitcad#4105).
  showViewToolTip(global, tip, this, QRect());
  return true;
}

} // namespace mitcad
