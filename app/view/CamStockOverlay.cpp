// SPDX-License-Identifier: MIT
// Simulate's stock in the 3D view (mitcad#1013, phase 3; app/COMMANDS.md
// "The CNC group"): the stock as the program has cut it so far, a lit
// surface over the bodies (the part is inside it) with its sides, grey,
// or at the end shaded by the material it leaves over the part: grey where
// nothing is left, teal to violet as more is left, pink where the part is
// cut into. Nothing of it is picked. Before Simulate and after it, the
// uncut stock of the setups shown (mitcad#2552): see-through in the
// stock's grey with thin edges, in the view's own layer so the part is seen
// inside it and the toolpaths over it. And each shown setup's work zero
// (mitcad#2762): its labelled axes over everything, never picked.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QColor>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Aspect_TypeOfLine.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_ClipPlane.hxx>
#include <Graphic3d_SequenceOfHClipPlane.hxx>
#include <V3d_View.hxx>
#include <gp_Pln.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_ShaderObject.hxx>
#include <Graphic3d_ShaderProgram.hxx>
#include <Graphic3d_Texture2D.hxx>
#include <Graphic3d_TextureParams.hxx>
#include <Image_PixMap.hxx>
#include <Geom_Axis2Placement.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_DatumAspect.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../cam/CamSection.hpp"
#include "../cam/CamStock.hpp"
#include "../framework/Theme.hpp"
#include "AxisLetters.hpp"
#include "StockShine.hpp"

namespace mitcad {
namespace {

Quantity_Color stockColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

// The colours of the shades (cam::StockMesh::shades) by the view's
// background.
struct StockPalette {
  QColor stock;
  QColor thin;
  QColor thick;
  QColor gouge;

  // The classes compared with the part (S6), by cam::StockClass.
  std::array<QColor, cam::kStockClasses> classes;

  StockPalette(bool dark, const cam::StockLook& look)
      : stock(cam::stockLookColor(look, dark)), thin(viewColor(ColorRole::CamLeftThin, dark)),
        thick(viewColor(ColorRole::CamLeftThick, dark)), gouge(viewColor(ColorRole::CamGouge, dark)),
        classes{stock,                                       viewColor(ColorRole::CamCompareLeft, dark),
                stock,                                       viewColor(ColorRole::CamCompareOver, dark),
                viewColor(ColorRole::CamCompareGouge, dark),  viewColor(ColorRole::CamCompareNotJudged, dark)} {}

  Quantity_Color ofClass(float shade) const {
    const int c = std::clamp(static_cast<int>(std::lround(shade)), 0, cam::kStockClasses - 1);
    return stockColor(classes[static_cast<std::size_t>(c)]);
  }

  Quantity_Color of(float shade) const {
    if (shade < 0.0f) {
      return stockColor(gouge);
    }
    if (shade <= 0.0f) {
      return stockColor(stock);
    }
    const double t = std::clamp(static_cast<double>(shade), 0.0, 1.0);
    const auto mix = [t](double a, double b) { return a + (b - a) * t; };
    QColor color;
    color.setRgbF(static_cast<float>(mix(thin.redF(), thick.redF())), static_cast<float>(mix(thin.greenF(), thick.greenF())),
                  static_cast<float>(mix(thin.blueF(), thick.blueF())));
    return stockColor(color);
  }
};

// How the stock's surface is lit: as metal that mirrors a studio round the
// view (view/StockShine.hpp), so that cusps, tool marks and edges read, or
// as paint. The studio stands still while the view turns, as the view's
// lights do. A pixel looks its light up by the normal, once: where the
// surface turns within a pixel the lookup takes the mean of what it turns
// through (the picture's smaller copies), so cusps finer than the screen
// come out as an even sheen instead of a glitter that crawls as the view
// moves.
const char* const kStockVertexShader = R"glsl(
THE_SHADER_OUT vec3 stockWorld;
THE_SHADER_OUT vec3 stockNormal;
THE_SHADER_OUT vec2 stockScreen;
THE_SHADER_OUT vec4 stockColor;

void main()
{
  vec4 world  = occModelWorldMatrix * occVertex;
  stockWorld  = world.xyz / world.w;
  stockNormal = (occWorldViewMatrixInverseTranspose
                 * (occModelWorldMatrixInverseTranspose * vec4 (occNormal, 0.0))).xyz;
  stockColor  = occVertColor;
  gl_Position = occProjectionMatrix * occWorldViewMatrix * world;
  // The studio is near: its light moves over a flat face too.
  stockScreen = (0.495 - STOCK_SHINE_DISC) * gl_Position.xy / gl_Position.w;
}
)glsl";

const char* const kStockFragmentShader = R"glsl(
THE_SHADER_IN vec3 stockWorld;
THE_SHADER_IN vec3 stockNormal;
THE_SHADER_IN vec2 stockScreen;
THE_SHADER_IN vec4 stockColor;

void main()
{
#if defined(THE_MAX_CLIP_PLANES) && (THE_MAX_CLIP_PLANES > 0)
  for (int plane = 0; plane < occClipPlaneCount; ++plane)
  {
    if (dot (occClipPlaneEquations[plane].xyz, stockWorld) + occClipPlaneEquations[plane].w < 0.0)
    {
      discard;
    }
  }
#endif
  vec3 normal = normalize (stockNormal);
  // A face seen from its back (the stock from below).
  normal = normal.z < -0.05 ? -normal : normal;
  vec4 light = STOCK_SHINE_TOP * occTexture2D (occSampler0, 0.5 + STOCK_SHINE_DISC * normal.xy + stockScreen);
  // The vertex's alpha: 1 in the stock's own finish, less for a class of
  // the comparison, which is painted with some of the metal's sheen.
  vec3 paint = stockColor.rgb * (light.a + STOCK_SHEEN * (light.rgb - 0.6));
  vec3 own   = mix (stockColor.rgb * light.a + STOCK_GLOSS * light.rgb, STOCK_BRIGHT * stockColor.rgb * light.rgb, STOCK_METAL);
  vec3 color = min (stockColor.a > 0.75 ? own : paint, vec3 (1.0));
  // The framebuffer takes linear light (OcctViewer's SetFrameBufferSRGB).
  occSetFragColor (vec4 (color * color, 1.0));
}
)glsl";

// A metal's colour times this mirrors the studio; how much of the metal's
// sheen shows on a class's paint.
constexpr double kStockBright = 1.35;
constexpr double kStockSheen = 0.45;

// The studio's picture, one for every stock.
const occ::handle<Graphic3d_Texture2D>& stockShineTexture() {
  static const occ::handle<Graphic3d_Texture2D> texture = [] {
    constexpr std::size_t kSize = 128;
    constexpr std::size_t kRow = kSize * 4;
    const std::vector<std::uint8_t> bytes = stockShine(static_cast<int>(kSize));
    occ::handle<Image_PixMap> pixels = new Image_PixMap();
    if (pixels->InitTrash(Image_Format_RGBA, kSize, kSize, kRow)) {
      pixels->SetTopDown(false);
      std::memcpy(pixels->ChangeData(), bytes.data(), bytes.size());
    }
    occ::handle<Graphic3d_Texture2D> made = new Graphic3d_Texture2D(pixels);
    made->SetMipmapsGeneration(true);
    // Numbers for the shader, not a colour to turn into linear light.
    made->SetColorMap(false);
    made->GetParams()->SetFilter(Graphic3d_TOTF_TRILINEAR);
    // (The shader does not ask. Where it cannot be made, the stock is drawn
    // lit as other bodies are, not flat.)
    made->GetParams()->SetModulate(true);
    return made;
  }();
  return texture;
}

// The surface's program for a stock material's kind of surface
// (cam::stockSurface), made once each: every tile of a stock shares it.
occ::handle<Graphic3d_ShaderProgram> stockProgram(const cam::StockLook& look) {
  const cam::StockSurface surface = cam::stockSurface(look);
  const bool metal = surface == cam::StockSurface::Metal;
  const bool wood = surface == cam::StockSurface::Matt;
  const int kind = static_cast<int>(surface);
  static std::array<occ::handle<Graphic3d_ShaderProgram>, 3> made;
  occ::handle<Graphic3d_ShaderProgram>& program = made.at(static_cast<std::size_t>(kind));
  if (program.IsNull()) {
    const auto shader = [&](Graphic3d_TypeOfShaderObject type, const char* source) {
      const QByteArray numbers = QStringLiteral("#define STOCK_METAL %1\n#define STOCK_GLOSS %2\n"
                                                "#define STOCK_BRIGHT %3\n#define STOCK_SHEEN %4\n"
                                                "#define STOCK_SHINE_TOP %5\n#define STOCK_SHINE_DISC %6\n")
                                     .arg(metal ? 1.0 : 0.0, 0, 'f', 3)
                                     .arg(wood ? 0.03 : 0.12, 0, 'f', 3)
                                     .arg(kStockBright, 0, 'f', 3)
                                     .arg(metal ? kStockSheen : 0.0, 0, 'f', 3)
                                     .arg(kStockShineTop, 0, 'f', 3)
                                     .arg(kStockShineDisc, 0, 'f', 3)
                                     .toLatin1();
      return Graphic3d_ShaderObject::CreateFromSource(type, TCollection_AsciiString(numbers.constData()) + source);
    };
    program = new Graphic3d_ShaderProgram();
    program->SetId(TCollection_AsciiString("mitcad_cam_stock_") + kind);
    // The section's plane (I8) is a clipping plane of the view.
    program->SetNbClipPlanesMax(8);
    program->AttachShader(shader(Graphic3d_TOS_VERTEX, kStockVertexShader));
    program->AttachShader(shader(Graphic3d_TOS_FRAGMENT, kStockFragmentShader));
  }
  return program;
}

class CamStock : public AIS_InteractiveObject {
public:
  CamStock(const cam::StockMesh& mesh, bool dark, const cam::StockLook& look) : m_mesh(mesh), m_dark(dark), m_look(look) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0 || m_mesh.empty()) {
      return;
    }
    const StockPalette palette(m_dark, m_look);
    const int vertices = m_mesh.vertices();
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        vertices, static_cast<int>(m_mesh.triangles.size()),
        Graphic3d_ArrayFlags_VertexNormal | Graphic3d_ArrayFlags_VertexColor);
    // Straight into the array's buffer (a position, a normal, a colour):
    // a tile is made again for every frame that cuts it, and OCCT's own
    // calls make each normal a unit vector once more on the way.
    Graphic3d_Buffer& buffer = *triangles->Attributes();
    constexpr int kNormalAt = 3 * static_cast<int>(sizeof(float));
    constexpr int kColorAt = 2 * kNormalAt;
    using Bytes = std::array<std::uint8_t, 4>;
    // As the screen shows them (kStockFragmentShader works in the screen's
    // values), not OCCT's linear ones.
    const auto bytesOf = [](const Quantity_Color& c, std::uint8_t alpha) {
      double r = 0.0;
      double g = 0.0;
      double b = 0.0;
      c.Values(r, g, b, Quantity_TOC_sRGB);
      const auto byte = [](double v) { return static_cast<std::uint8_t>(std::lround(std::clamp(v, 0.0, 1.0) * 255.0)); };
      return Bytes{byte(r), byte(g), byte(b), alpha};
    };
    // The stock's own colour is drawn in its finish, a class as paint
    // (kStockFragmentShader).
    constexpr std::uint8_t kFinish = 255;
    constexpr std::uint8_t kPaint = 128;
    std::array<Bytes, cam::kStockClasses> classBytes{};
    for (std::size_t c = 0; c < classBytes.size(); ++c) {
      const bool own = c == static_cast<std::size_t>(cam::StockClass::Cut) ||
                       c == static_cast<std::size_t>(cam::StockClass::Within);
      classBytes[c] = bytesOf(palette.ofClass(static_cast<float>(c)), own ? kFinish : kPaint);
    }
    const Bytes own = bytesOf(palette.of(0.0f), kFinish);
    for (int v = 0; v < vertices; ++v) {
      const std::size_t k = static_cast<std::size_t>(v) * 3;
      std::uint8_t* to = buffer.changeValue(v);
      std::memcpy(to, &m_mesh.points[k], 3 * sizeof(float));
      std::memcpy(to + kNormalAt, &m_mesh.normals[k], 3 * sizeof(float));
      Bytes color = own;
      if (m_mesh.compared) {
        const int c = static_cast<int>(std::lround(m_mesh.shades[static_cast<std::size_t>(v)]));
        color = classBytes[static_cast<std::size_t>(std::clamp(c, 0, cam::kStockClasses - 1))];
      } else if (m_mesh.remaining) {
        const float shade = m_mesh.shades[static_cast<std::size_t>(v)];
        color = shade == 0.0f ? own : bytesOf(palette.of(shade), kPaint);
      }
      std::memcpy(to + kColorAt, color.data(), color.size());
    }
    buffer.NbElements = vertices;
    Graphic3d_IndexBuffer& indices = *triangles->Indices();
    for (std::size_t t = 0; t < m_mesh.triangles.size(); ++t) {
      indices.SetIndex(static_cast<int>(t), m_mesh.triangles[t]);
    }
    indices.NbElements = static_cast<int>(m_mesh.triangles.size());
    // The vertices carry the colour; the lit material is multiplied by
    // it, so the material is white. In the stock's colour it squared the
    // colour: the stock as cut drew nearly black (mitcad#2569).
    const Quantity_Color white(Quantity_NOC_WHITE);
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
    material.SetColor(white);
    // Its finish (S6-4): metal bright and sharp in its highlights, plastic
    // softer, wood matte.
    const cam::StockFinish finish = cam::stockFinish(m_look);
    material.SetSpecularColor(Quantity_Color(finish.shine, finish.shine, finish.shine, Quantity_TOC_RGB));
    material.SetShininess(static_cast<float>(finish.gloss));
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetInteriorColor(white);
    fill->SetFrontMaterial(material);
    fill->SetBackMaterial(material);
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    fill->SetTextureMap(stockShineTexture());
    fill->SetTextureMapOn();
    fill->SetShaderProgram(stockProgram(m_look));
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  cam::StockMesh m_mesh;
  bool m_dark = false;
  cam::StockLook m_look;
};

// Simulate's section's cut face (I8): unlit, so its three colours read as
// they are, both sides, the stock's outline over it.
class CamSectionFace : public AIS_InteractiveObject {
public:
  CamSectionFace(const cam::SectionMesh& mesh, bool dark, const cam::StockLook& look)
      : m_mesh(mesh), m_dark(dark), m_look(look) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0 || m_mesh.empty()) {
      return;
    }
    const std::array<Quantity_Color, cam::kSectionKinds> colours{
        stockColor(cam::stockLookColor(m_look, m_dark)), stockColor(viewColor(ColorRole::SectionCap, m_dark)),
        stockColor(viewColor(ColorRole::CamGouge, m_dark))};
    // Each vertex the colour of its triangle (no vertex is shared by two
    // kinds).
    const int vertices = static_cast<int>(m_mesh.points.size() / 3);
    std::vector<unsigned char> kindOf(static_cast<std::size_t>(vertices), 0);
    for (std::size_t t = 0; t < m_mesh.kinds.size(); ++t) {
      for (std::size_t c = 0; c < 3; ++c) {
        kindOf[static_cast<std::size_t>(m_mesh.triangles[t * 3 + c])] = m_mesh.kinds[t];
      }
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        vertices, static_cast<int>(m_mesh.triangles.size()), Graphic3d_ArrayFlags_VertexColor);
    for (int v = 0; v < vertices; ++v) {
      const std::size_t k = static_cast<std::size_t>(v) * 3;
      triangles->AddVertex(gp_Pnt(m_mesh.points[k], m_mesh.points[k + 1], m_mesh.points[k + 2]),
                           colours[std::min<std::size_t>(kindOf[static_cast<std::size_t>(v)], colours.size() - 1)]);
    }
    for (std::size_t t = 0; t + 2 < m_mesh.triangles.size(); t += 3) {
      triangles->AddEdges(m_mesh.triangles[t] + 1, m_mesh.triangles[t + 1] + 1, m_mesh.triangles[t + 2] + 1);
    }
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    fill->SetDistinguishOff();
    const occ::handle<Graphic3d_Group> faces = presentation->NewGroup();
    faces->SetGroupPrimitivesAspect(fill);
    faces->AddPrimitiveArray(triangles);
    const auto lines = [&](const std::vector<float>& segments, double width) {
      if (segments.size() < 6) {
        return;
      }
      occ::handle<Graphic3d_ArrayOfSegments> array = new Graphic3d_ArrayOfSegments(static_cast<int>(segments.size() / 3));
      for (std::size_t k = 0; k + 2 < segments.size(); k += 3) {
        array->AddVertex(gp_Pnt(segments[k], segments[k + 1], segments[k + 2]));
      }
      const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
      group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(
          stockColor(viewColor(ColorRole::CamStockEdge, m_dark)), Aspect_TOL_SOLID, width));
      group->AddPrimitiveArray(array);
    };
    lines(m_mesh.outline, 2.0);
    lines(m_mesh.partLine, 1.0);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  cam::SectionMesh m_mesh;
  bool m_dark = false;
  cam::StockLook m_look;
};

// The uncut stock's faces: mostly see-through, the part inside them in
// sight (a quarter of the stock's colour over it).
constexpr float kUncutTransparency = 0.75f;
constexpr double kUncutEdgeWidth = 1.0;

class CamUncutStock : public AIS_InteractiveObject {
public:
  CamUncutStock(const cam::UncutStock& stock, bool dark) : m_stock(stock), m_dark(dark) {}

  // Recomputed by the context's Redisplay.
  void setDark(bool dark) { m_dark = dark; }
  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const cam::StockMesh& mesh = m_stock.surface;
    if (mode != 0 || mesh.empty()) {
      return;
    }
    const Quantity_Color color = stockColor(viewColor(ColorRole::CamStock, m_dark));
    const int vertices = mesh.vertices();
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        vertices, static_cast<int>(mesh.triangles.size()), Graphic3d_ArrayFlags_VertexNormal);
    for (int v = 0; v < vertices; ++v) {
      const std::size_t k = static_cast<std::size_t>(v) * 3;
      triangles->AddVertex(gp_Pnt(mesh.points[k], mesh.points[k + 1], mesh.points[k + 2]),
                           gp_Dir(mesh.normals[k], mesh.normals[k + 1], mesh.normals[k + 2]));
    }
    for (std::size_t t = 0; t + 2 < mesh.triangles.size(); t += 3) {
      // The array's vertices count from 1.
      triangles->AddEdges(mesh.triangles[t] + 1, mesh.triangles[t + 1] + 1, mesh.triangles[t + 2] + 1);
    }
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
    material.SetColor(color);
    material.SetTransparency(kUncutTransparency);
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetInteriorColor(color);
    fill->SetFrontMaterial(material);
    fill->SetBackMaterial(material);
    fill->SetDistinguishOff();
    // Both sides drawn: the far faces seen through the near ones.
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    const occ::handle<Graphic3d_Group> faces = presentation->NewGroup();
    faces->SetGroupPrimitivesAspect(fill);
    faces->AddPrimitiveArray(triangles);
    const std::vector<float>& edges = m_stock.edges;
    if (edges.size() >= 6) {
      occ::handle<Graphic3d_ArrayOfSegments> segments =
          new Graphic3d_ArrayOfSegments(static_cast<int>(edges.size() / 3));
      for (std::size_t k = 0; k + 2 < edges.size(); k += 3) {
        segments->AddVertex(gp_Pnt(edges[k], edges[k + 1], edges[k + 2]));
      }
      // In the stock's own grey by the background's tone, at least 3:1
      // on it (mitcad#2569: HiddenEdge's grey-blue was too faint on a
      // light background).
      const occ::handle<Graphic3d_Group> lines = presentation->NewGroup();
      lines->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(
          stockColor(viewColor(ColorRole::CamStockEdge, m_dark)), Aspect_TOL_SOLID, kUncutEdgeWidth));
      lines->AddPrimitiveArray(segments);
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  cam::UncutStock m_stock;
  bool m_dark = false;
};

} // namespace

bool OcctViewer::camStockShown() const {
  return std::any_of(m_camStockTiles.begin(), m_camStockTiles.end(),
                     [](const occ::handle<AIS_InteractiveObject>& tile) { return !tile.IsNull(); });
}

void OcctViewer::showCamStockTile(std::size_t tile, const cam::StockMesh& mesh) {
  occ::handle<AIS_InteractiveObject>& shown = m_camStockTiles[tile];
  if (!shown.IsNull()) {
    m_context->Remove(shown, false);
    shown.Nullify();
  }
  m_camStockTileSizes[tile] = {mesh.vertices(), mesh.triangleCount(), mesh.remaining, mesh.compared};
  if (!mesh.empty()) {
    // Over the bodies, as the toolpaths are: the part is inside the stock,
    // and the stock as cut is what Simulate shows.
    shown = new CamStock(mesh, m_backgroundDark, m_camStockLook);
    m_context->Display(shown, 0, -1, false);
    m_context->SetZLayer(shown, Graphic3d_ZLayerId_Topmost);
  }
}

void OcctViewer::camStockChanged() {
  const bool stockShown = camStockShown();
  // The uncut stock steps aside while the stock as cut is shown and comes
  // back, as the setups are now, when that clears (mitcad#2552).
  if (!m_camUncutStock.IsNull()) {
    if (stockShown) {
      m_context->Erase(m_camUncutStock, false);
    } else {
      m_context->Display(m_camUncutStock, 0, -1, false);
    }
  }
  int vertices = 0;
  int triangles = 0;
  bool remaining = false;
  bool compared = false;
  for (const CamStockTileSize& size : m_camStockTileSizes) {
    vertices += size.vertices;
    triangles += size.triangles;
    remaining = remaining || (size.triangles > 0 && size.remaining);
    compared = compared || (size.triangles > 0 && size.compared);
  }
  const QString logged = triangles == 0 ? QStringLiteral("CAM stock overlay: none")
                                        : QStringLiteral("CAM stock overlay: %1 vertices, %2 triangles, %3")
                                              .arg(vertices)
                                              .arg(triangles)
                                              .arg(compared    ? QStringLiteral("compared with the part")
                                                   : remaining ? QStringLiteral("by the material left")
                                                               : QStringLiteral("plain"));
  if (logged != m_loggedCamStock) {
    m_loggedCamStock = logged;
    qDebug().noquote() << logged;
  }
  logCamUncutStock();
  sceneChanged();
}

void OcctViewer::setCamStock(const cam::StockMesh& mesh) {
  setCamStockTiles({mesh});
}

void OcctViewer::setCamStockTiles(const std::vector<cam::StockMesh>& tiles) {
  for (occ::handle<AIS_InteractiveObject>& tile : m_camStockTiles) {
    if (!tile.IsNull()) {
      m_context->Remove(tile, false);
    }
  }
  m_camStockTiles.assign(tiles.size(), occ::handle<AIS_InteractiveObject>());
  m_camStockTileSizes.assign(tiles.size(), CamStockTileSize{});
  for (std::size_t t = 0; t < tiles.size(); ++t) {
    showCamStockTile(t, tiles[t]);
  }
  camStockChanged();
}

void OcctViewer::setCamStockLook(const cam::StockLook& look) {
  if (look != m_camStockLook) {
    qDebug().noquote() << QStringLiteral("CAM stock look: %1").arg(cam::stockLookName(look));
  }
  m_camStockLook = look;
}

void OcctViewer::updateCamStockTiles(const std::vector<std::pair<int, cam::StockMesh>>& changed) {
  for (const auto& [tile, mesh] : changed) {
    if (tile >= 0 && static_cast<std::size_t>(tile) < m_camStockTiles.size()) {
      showCamStockTile(static_cast<std::size_t>(tile), mesh);
    }
  }
  camStockChanged();
}

void OcctViewer::setCamUncutStock(const cam::UncutStock& stock) {
  if (!m_camUncutStock.IsNull()) {
    m_context->Remove(m_camUncutStock, false);
    m_camUncutStock.Nullify();
  }
  if (!stock.empty()) {
    // In the view's own layer, not over the bodies: the part is seen
    // inside it, the toolpaths (topmost) over it. Never picked (no
    // selection mode), so the part is picked through it.
    // While Simulate's stock is shown it waits (setCamStock shows it).
    m_camUncutStock = new CamUncutStock(stock, m_backgroundDark);
    if (!camStockShown()) {
      m_context->Display(m_camUncutStock, 0, -1, false);
    }
  }
  m_camUncutStockText = stock.log();
  logCamUncutStock();
  sceneChanged();
}

void OcctViewer::recolorCamUncutStock() {
  if (auto* stock = dynamic_cast<CamUncutStock*>(m_camUncutStock.get())) {
    stock->setDark(m_backgroundDark);
    m_context->Redisplay(m_camUncutStock, false);
  }
}

void OcctViewer::logCamUncutStock() {
  const bool aside = !m_camUncutStock.IsNull() && camStockShown();
  const QString logged =
      aside ? m_camUncutStockText + QStringLiteral(", under the cut stock") : m_camUncutStockText;
  if (logged != m_loggedCamUncutStock) {
    m_loggedCamUncutStock = logged;
    qDebug().noquote() << logged;
  }
}

void OcctViewer::setCamWorkZeros(const std::vector<cam::WorkZero>& zeros) {
  for (const occ::handle<AIS_InteractiveObject>& shown : m_camWorkZeros) {
    m_context->Remove(shown, false);
  }
  m_camWorkZeros.clear();
  // The axes' own colors (ColorRole::AxisX, AxisY, AxisZ: the same on
  // either background), labelled X, Y and Z.
  const Quantity_Color xColor = stockColor(viewColor(ColorRole::AxisX, m_backgroundDark));
  const Quantity_Color yColor = stockColor(viewColor(ColorRole::AxisY, m_backgroundDark));
  const Quantity_Color zColor = stockColor(viewColor(ColorRole::AxisZ, m_backgroundDark));
  // About 70 pixels long on the screen (the zoom persistence's units are
  // device pixels).
  const double length = 70.0 * lineRatio();
  std::vector<cam::WorkZero> drawn;
  for (const cam::WorkZero& zero : zeros) {
    const cam::Point3& z = zero.frame.z;
    const cam::Point3& x = zero.frame.x;
    const gp_Vec zAxis(z[0], z[1], z[2]);
    const gp_Vec xAxis(x[0], x[1], x[2]);
    // A frame without two crossing axes has no arrows to draw.
    if (zAxis.Magnitude() < 1e-9 || xAxis.Magnitude() < 1e-9 || zAxis.IsParallel(xAxis, 1e-6)) {
      continue;
    }
    // About its own origin, held at the work zero at one size on the
    // screen (the zoom persistence's anchor), the axes as the toolpaths'
    // (cam::WorkFrame::toModel).
    occ::handle<Geom_Axis2Placement> axes = new Geom_Axis2Placement(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(zAxis), gp_Dir(xAxis));
    occ::handle<LetteredTrihedron> arrows = new LetteredTrihedron(axes, m_axisLetterPictures);
    // Solid arrows (shaded cylinders and cones), easy to see over the part.
    arrows->SetDatumDisplayMode(Prs3d_DM_Shaded);
    // A lathe's X and Z (Y is unused there), a mill's three. Its own datum
    // aspect first: the axes drawn are set on it, and a new trihedron has
    // none of its own.
    occ::handle<Prs3d_DatumAspect> datum = new Prs3d_DatumAspect();
    datum->SetDrawDatumAxes(zero.lathe ? Prs3d_DatumAxes_XZAxes : Prs3d_DatumAxes_XYZAxes);
    arrows->Attributes()->SetDatumAspect(datum);
    arrows->SetSize(length);
    for (const auto& [axis, color] : {std::pair{Prs3d_DatumParts_XAxis, xColor},
                                      std::pair{Prs3d_DatumParts_YAxis, yColor},
                                      std::pair{Prs3d_DatumParts_ZAxis, zColor}}) {
      arrows->SetDatumPartColor(axis, color);
      arrows->SetArrowColor(axis, color);
      arrows->SetTextColor(axis, color);
    }
    const cam::Point3& at = zero.frame.origin;
    arrows->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_ZoomPers, gp_Pnt(at[0], at[1], at[2])));
    // In the work zeros' own layer after the topmost one: over the bodies,
    // the stock and the toolpaths. Shown, never picked (no selection mode),
    // so the model is picked as before.
    arrows->SetZLayer(m_camWorkZeroLayer);
    keepUncut(arrows);
    m_context->Display(arrows, 0, -1, false);
    m_camWorkZeros.push_back(arrows);
    drawn.push_back(zero);
  }
  const QString logged = cam::workZerosLog(drawn);
  if (logged != m_loggedCamWorkZeros) {
    m_loggedCamWorkZeros = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

} // namespace mitcad

namespace mitcad {

void OcctViewer::keepUncut(const occ::handle<AIS_InteractiveObject>& object) {
  if (object.IsNull()) {
    return;
  }
  occ::handle<Graphic3d_SequenceOfHClipPlane> none = new Graphic3d_SequenceOfHClipPlane();
  none->SetOverrideGlobal(true);
  object->SetClipPlanes(none);
}

void OcctViewer::setCamSection(const std::optional<std::pair<std::array<double, 3>, std::array<double, 3>>>& kept,
                               const cam::SectionMesh& face) {
  if (!m_camSectionFace.IsNull()) {
    m_context->Remove(m_camSectionFace, false);
    m_camSectionFace.Nullify();
  }
  if (!kept) {
    if (!m_camSectionClip.IsNull()) {
      m_view->RemoveClipPlane(m_camSectionClip);
      m_camSectionClip.Nullify();
    }
  } else {
    // OCCT keeps the side the plane's normal points to.
    const gp_Pln plane(gp_Pnt(kept->first[0], kept->first[1], kept->first[2]),
                       gp_Dir(kept->second[0], kept->second[1], kept->second[2]));
    if (m_camSectionClip.IsNull()) {
      m_camSectionClip = new Graphic3d_ClipPlane(plane);
      m_view->AddClipPlane(m_camSectionClip);
    } else {
      m_camSectionClip->SetEquation(plane);
    }
    if (!face.empty()) {
      m_camSectionFace = new CamSectionFace(face, m_backgroundDark, m_camStockLook);
      keepUncut(m_camSectionFace);
      m_context->Display(m_camSectionFace, 0, -1, false);
      // With the stock, so each hides what is behind the other.
      m_context->SetZLayer(m_camSectionFace, Graphic3d_ZLayerId_Topmost);
    }
  }
  const QString logged = !kept       ? QStringLiteral("CAM section face: none")
                         : face.empty() ? QStringLiteral("CAM section face: the plane misses the stock")
                                        : QStringLiteral("CAM section face: %1 triangles").arg(face.triangleCount());
  if (logged != m_loggedCamSection) {
    m_loggedCamSection = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

} // namespace mitcad
