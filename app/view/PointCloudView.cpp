// SPDX-License-Identifier: MIT
// Point clouds in the 3D view (mitcad#2240): each shown cloud as points,
// depth-tested with the bodies, in the file's colours or the neutral grey
// of the view's background (the points a shown Point Cloud Deviation did
// not measure dimmed, mitcad#2265); never picked. The points stay single
// precision from the cloud's origin and the presentation is placed by the
// cloud's transform, so a scan far from the design's origin keeps its
// detail on the screen. Point Cloud Display (mitcad#3533) sets a cloud's
// point size, colors and opacity; its clip hands the view only the points
// it keeps.
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <utility>
#include <vector>

#include <QColor>
#include <QStringList>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_AlphaMode.hxx>
#include <Graphic3d_Group.hxx>
#include <NCollection_Vec4.hxx>
#include <OpenGl_Context.hxx>
#include <OpenGl_View.hxx>
#include <OpenGl_Window.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "PointClouds.hpp"

namespace mitcad {
namespace {

Quantity_Color colorOf(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

// A cloud's points, from its origin; the transform places them.
class CloudPoints : public AIS_InteractiveObject {
public:
  CloudPoints(PointCloudDrawn cloud, const QColor& plain) : m_cloud(std::move(cloud)), m_plain(plain) {
    gp_Trsf place;
    const auto& m = m_cloud.linear;
    const auto& t = m_cloud.translation;
    place.SetValues(m[0][0], m[0][1], m[0][2], t[0], m[1][0], m[1][1], m[1][2], t[1], m[2][0], m[2][1], m[2][2],
                    t[2]);
    SetLocalTransformation(place);
  }

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // The size handed to the renderer: the cloud's, or a UI test's
  // (OcctViewer::setTestPointSize, mitcad#3761), framebuffer pixels.
  double markerSize() const { return m_testSize > 0.0 ? m_testSize : m_cloud.pointSize; }
  void setTestSize(double size) { m_testSize = size; }
  const QString& name() const { return m_cloud.name; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const std::size_t count = m_cloud.count();
    if (mode != 0 || count == 0 || m_testSize < 0.0) {
      return; // a UI test's frame behind the points (mitcad#3761)
    }
    // The file's colors unless Point Cloud Display gives one color or the
    // theme's for every point (mitcad#3533); the cloud's own colors stay
    // as they are.
    const bool colored = m_cloud.colors.size() == count * 3 && !m_cloud.color.isValid() && !m_cloud.themeColor;
    const double opacity = std::clamp(m_cloud.opacity, 0.0, 1.0);
    const auto alpha = static_cast<std::uint8_t>(std::lround(opacity * 255.0));
    occ::handle<Graphic3d_ArrayOfPoints> points = new Graphic3d_ArrayOfPoints(static_cast<int>(count), colored);
    for (std::size_t i = 0; i < count; ++i) {
      const float* p = m_cloud.points.data() + i * 3;
      if (colored) {
        const std::uint8_t* c = m_cloud.colors.data() + i * 3;
        // As AddVertex with a Quantity_Color stores it, with the opacity.
        const Quantity_Color color = colorOf(QColor(c[0], c[1], c[2]));
        points->AddVertex(gp_Pnt(p[0], p[1], p[2]),
                          NCollection_Vec4<std::uint8_t>(static_cast<std::uint8_t>(color.Red() * 255.0),
                                                         static_cast<std::uint8_t>(color.Green() * 255.0),
                                                         static_cast<std::uint8_t>(color.Blue() * 255.0), alpha));
      } else {
        points->AddVertex(gp_Pnt(p[0], p[1], p[2]));
      }
    }
    // The size in the framebuffer's pixels: OCCT hands a point marker's
    // scale to glPointSize as it is, so 1 is one device pixel on a normal
    // and a high-DPI screen alike.
    const QColor plain = m_cloud.color.isValid() ? m_cloud.color : m_plain;
    occ::handle<Graphic3d_AspectMarker3d> aspect =
        new Graphic3d_AspectMarker3d(Aspect_TOM_POINT, colorOf(plain), static_cast<float>(markerSize()));
    if (opacity < 1.0) {
      // Blended where they are drawn (OCCT draws points in its opaque
      // pass; MaskBlend blends them there), depth-tested as before, with an
      // alpha cutoff low enough to keep faint points (as setLineOpacity).
      aspect->SetInteriorColor(Quantity_ColorRGBA(colorOf(plain), static_cast<float>(opacity)));
      aspect->SetAlphaMode(Graphic3d_AlphaMode_MaskBlend, 0.01f);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(points);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  PointCloudDrawn m_cloud;
  QColor m_plain;
  double m_testSize = 0.0;
};

} // namespace

void OcctViewer::setPointClouds(const std::vector<PointCloudDrawn>& clouds) {
  for (const occ::handle<AIS_InteractiveObject>& object : m_pointClouds) {
    m_context->Remove(object, false);
  }
  m_pointClouds.clear();
  // A cloud without colours in the neutral grey of the view's background;
  // a shown deviation's points it did not measure dimmed (mitcad#2265).
  const QColor plain = viewColor(ColorRole::DeviationNeutral, m_backgroundDark);
  const QColor dimmed = viewColor(ColorRole::DeviationUnmeasured, m_backgroundDark);
  for (const PointCloudDrawn& cloud : clouds) {
    if (cloud.count() == 0) {
      continue;
    }
    occ::handle<CloudPoints> points = new CloudPoints(cloud, cloud.unmeasured ? dimmed : plain);
    points->setTestSize(m_testPointSize);
    const occ::handle<AIS_InteractiveObject> object = points;
    m_context->Display(object, 0, -1, false);
    m_pointClouds.push_back(object);
  }
  // For UI tests: what is drawn, when it changes.
  const QString logged = pointCloudsLog(clouds);
  if (logged != m_loggedPointClouds) {
    m_loggedPointClouds = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

QString OcctViewer::setTestPointSize(double size) {
  // Below 0: the clouds not drawn, for a picture of what is behind them.
  m_testPointSize = !std::isfinite(size) ? 0.0 : size < 0.0 ? -1.0 : size;
  QStringList given;
  for (const occ::handle<AIS_InteractiveObject>& object : m_pointClouds) {
    auto* points = dynamic_cast<CloudPoints*>(object.get());
    if (points == nullptr) {
      continue;
    }
    points->setTestSize(m_testPointSize);
    m_context->Redisplay(object, false);
    given << (m_testPointSize < 0.0 ? QStringLiteral("%1 not drawn").arg(points->name())
                                    : QStringLiteral("%1 %2").arg(points->name()).arg(points->markerSize()));
  }
  sceneChanged();
  // What the context says of point sizes: OCCT hands the marker size to
  // glPointSize and to its shaders' gl_PointSize as it is, and the driver
  // rasterizes it rounded or not (multisampled points may cover part of a
  // pixel). Asked in OCCT's own context, as the view draws in it.
  // GL_POINT_SIZE_RANGE, GL_POINT_SIZE_GRANULARITY and
  // GL_ALIASED_POINT_SIZE_RANGE (a compatibility profile's points without
  // smoothing), by number: OCCT's GL types name only the last.
  constexpr GLenum kPointSizeRange = 0x0B12;
  constexpr GLenum kPointSizeGranularity = 0x0B13;
  constexpr GLenum kAliasedPointSizeRange = 0x846D;
  float range[2] = {0.0f, 0.0f};
  float aliased[2] = {0.0f, 0.0f};
  float granularity = 0.0f;
  bool asked = false;
  const occ::handle<OpenGl_View> glView =
      m_view.IsNull() ? occ::handle<OpenGl_View>() : occ::handle<OpenGl_View>::DownCast(m_view->View());
  if (!glView.IsNull() && !glView->GlWindow().IsNull()) {
    const occ::handle<OpenGl_Context> gl = glView->GlWindow()->GetGlContext();
    if (!gl.IsNull() && gl->MakeCurrent()) {
      gl->core11fwd->glGetFloatv(kPointSizeRange, range);
      gl->core11fwd->glGetFloatv(kPointSizeGranularity, &granularity);
      gl->core11fwd->glGetFloatv(kAliasedPointSizeRange, aliased);
      // A core profile has no aliased range and answers an error: not left
      // for OCCT's own error checks (a few at most, as a lost context
      // keeps answering one).
      for (int i = 0; i < 8 && gl->core11fwd->glGetError() != GL_NO_ERROR; ++i) {
      }
      asked = true;
    }
  }
  QString context = QStringLiteral("GL point sizes not known");
  if (asked) {
    context = QStringLiteral("GL point size range %1 to %2, granularity %3")
                  .arg(static_cast<double>(range[0]))
                  .arg(static_cast<double>(range[1]))
                  .arg(static_cast<double>(granularity));
    if (aliased[1] > 0.0f) {
      context += QStringLiteral(", aliased %1 to %2")
                     .arg(static_cast<double>(aliased[0]))
                     .arg(static_cast<double>(aliased[1]));
    }
  }
  return QStringLiteral("Point cloud marker size: %1 (framebuffer pixels, %2); device pixel ratio %3, "
                        "multisampling %4 samples; %5")
      .arg(given.isEmpty() ? QStringLiteral("no cloud shown") : given.join(QStringLiteral(", ")),
           m_testPointSize != 0.0 ? QStringLiteral("set by the test") : QStringLiteral("each cloud's own"))
      .arg(devicePixelRatioF())
      .arg(m_view.IsNull() ? 0 : m_view->RenderingParams().NbMsaaSamples)
      .arg(context);
}

} // namespace mitcad
