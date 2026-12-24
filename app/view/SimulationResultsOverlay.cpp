// SPDX-License-Identifier: MIT
// Simulation results in the 3D view (mitcad#1335; app/COMMANDS.md "The
// Simulate workspace"): the outside of a study's results mesh, deformed by the
// chosen scale, a surface coloured by the shown quantity from the
// lowest value (SimulationLow, blue) through SimulationMid (teal) to the
// highest (SimulationHigh, violet), and its legend: a card in the view's
// lower left corner (view/ViewCard.hpp, as Print Analysis' legend) with
// the title, the colour bar between the lowest and the highest value, and
// the deformation's scale. The colours are the legend's own, not darkened by
// the lights, so that a place can be read off the legend; the body's sharp
// edges are drawn to keep its shape seen (mitcad#6074). Drawn over the bodies
// (it is the bodies, moved); nothing of it is picked. The markers' and the
// probes' dots, rings and labels are view/ViewLabels.hpp's.
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <functional>
#include <utility>
#include <vector>

#include <QFont>
#include <QFontMetrics>
#include <QImage>
#include <QLinearGradient>
#include <QMargins>
#include <QObject>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPoint>
#include <QRect>
#include <QRectF>
#include <QSize>
#include <QSizeF>

#include <Aspect_TypeOfTriedronPosition.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <NCollection_Vec2.hxx>

#include <QColor>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/SimulationResults.hpp"
#include "ViewCard.hpp"
#include "ViewLabelPlace.hpp"
#include "ViewLabels.hpp"

namespace mitcad {
namespace {

Quantity_Color resultsColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

class SimulationResultsObject : public AIS_InteractiveObject {
public:
  SimulationResultsObject(const simulate::ResultsMesh& mesh, bool dark) : m_mesh(mesh), m_dark(dark) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0 || m_mesh.triangles.empty()) {
      return; // a flow study's arrows alone are FlowSceneOverlay.cpp's
    }
    const QColor low = viewColor(ColorRole::SimulationLow, m_dark);
    const QColor mid = viewColor(ColorRole::SimulationMid, m_dark);
    const QColor high = viewColor(ColorRole::SimulationHigh, m_dark);
    // What has no color of the scale is lit as a body: an airflow's bodies
    // while the lines have the colors (mitcad#6076), a topology study's shape.
    const int vertices = m_mesh.vertices();
    const int plain = m_mesh.oneColor ? vertices : std::min(m_mesh.plainVertices, vertices);
    addPlain(presentation, plain, m_mesh.oneColor ? mid : viewColor(ColorRole::Body, m_dark));
    addColored(presentation, plain, low, mid, high);
    // Show Mesh's element edges, in the bodies' edge color (mitcad#3352).
    const QColor edgeColor = viewColor(ColorRole::Edge, m_dark);
    // Iso-surfaces inside the bodies, each flat in its value's color, and
    // the undeformed outline, dashed in the edge color (mitcad#5178).
    for (const simulate::ResultsIso& iso : m_mesh.isoSurfaces) {
      const int corners = static_cast<int>(iso.points.size() / 9) * 3;
      if (corners < 3) {
        continue;
      }
      occ::handle<Graphic3d_ArrayOfTriangles> surface = new Graphic3d_ArrayOfTriangles(corners);
      for (int k = 0; k < corners; ++k) {
        const std::size_t at = static_cast<std::size_t>(k) * 3;
        surface->AddVertex(gp_Pnt(iso.points[at], iso.points[at + 1], iso.points[at + 2]));
      }
      const occ::handle<Graphic3d_AspectFillArea3d> isoFill =
          flatFill(resultsColor(simulate::scaleColor(m_mesh.colorAt(iso.value), low, mid, high)));
      const occ::handle<Graphic3d_Group> isoGroup = presentation->NewGroup();
      isoGroup->SetGroupPrimitivesAspect(isoFill);
      isoGroup->AddPrimitiveArray(surface);
    }
    if (m_mesh.outline.size() >= 6) {
      const int ends = static_cast<int>(m_mesh.outline.size() / 3);
      occ::handle<Graphic3d_ArrayOfSegments> outline = new Graphic3d_ArrayOfSegments(ends);
      for (int k = 0; k < ends; ++k) {
        const std::size_t at = static_cast<std::size_t>(k) * 3;
        outline->AddVertex(gp_Pnt(m_mesh.outline[at], m_mesh.outline[at + 1], m_mesh.outline[at + 2]));
      }
      const occ::handle<Graphic3d_Group> outlineGroup = presentation->NewGroup();
      outlineGroup->SetGroupPrimitivesAspect(
          new Graphic3d_AspectLine3d(resultsColor(edgeColor), Aspect_TOL_DASH, 1.0));
      outlineGroup->AddPrimitiveArray(outline);
    }
    // Without them the surface's sharp edges: its colors alone do not show
    // where one face ends and the next begins.
    const std::vector<int>& edges = m_mesh.edges.empty() ? m_mesh.creases : m_mesh.edges;
    if (edges.size() >= 2) {
      occ::handle<Graphic3d_ArrayOfSegments> segments =
          new Graphic3d_ArrayOfSegments(static_cast<int>(edges.size()));
      for (const int vertex : edges) {
        const std::size_t k = static_cast<std::size_t>(vertex) * 3;
        segments->AddVertex(gp_Pnt(m_mesh.points[k], m_mesh.points[k + 1], m_mesh.points[k + 2]));
      }
      const occ::handle<Graphic3d_Group> lines = presentation->NewGroup();
      lines->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(resultsColor(edgeColor), Aspect_TOL_SOLID, 1.0));
      lines->AddPrimitiveArray(segments);
    }
    // The markers and the probes are resultsLabels'.
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  // A fill that shows its color, or its vertices' colors, as they are.
  static occ::handle<Graphic3d_AspectFillArea3d> flatFill(const Quantity_Color& color) {
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    fill->SetInteriorColor(color);
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    return fill;
  }

  gp_Pnt pointAt(int vertex) const {
    const std::size_t k = static_cast<std::size_t>(vertex) * 3;
    return gp_Pnt(m_mesh.points[k], m_mesh.points[k + 1], m_mesh.points[k + 2]);
  }

  // The triangles whose vertices are `first` up to `end`, as the array counts
  // them: from 1 at `first`.
  std::vector<int> trianglesOf(int first, int end) const {
    std::vector<int> found;
    const auto within = [first, end](int vertex) { return vertex >= first && vertex < end; };
    for (std::size_t t = 0; t + 2 < m_mesh.triangles.size(); t += 3) {
      const int a = m_mesh.triangles[t];
      const int b = m_mesh.triangles[t + 1];
      const int c = m_mesh.triangles[t + 2];
      if (within(a) && within(b) && within(c)) {
        found.insert(found.end(), {a - first + 1, b - first + 1, c - first + 1});
      }
    }
    return found;
  }

  // The first `count` vertices' surface in one color, lit.
  void addPlain(const occ::handle<Prs3d_Presentation>& presentation, int count, const QColor& color) const {
    const std::vector<int> corners = trianglesOf(0, count);
    if (corners.empty()) {
      return;
    }
    const std::vector<float> normals = simulate::vertexNormals(m_mesh);
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        count, static_cast<int>(corners.size()), Graphic3d_ArrayFlags_VertexNormal);
    for (int v = 0; v < count; ++v) {
      const std::size_t k = static_cast<std::size_t>(v) * 3;
      triangles->AddVertex(pointAt(v), gp_Dir(normals[k], normals[k + 1], normals[k + 2]));
    }
    for (std::size_t t = 0; t < corners.size(); t += 3) {
      triangles->AddEdges(corners[t], corners[t + 1], corners[t + 2]);
    }
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
    material.SetColor(resultsColor(color));
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetInteriorColor(resultsColor(color));
    fill->SetFrontMaterial(material);
    fill->SetBackMaterial(material);
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
  }

  // The surface of the vertices from `first` on, each in its value's color on
  // the legend's range, banded when it has bands (mitcad#5178). Unlit: a lit
  // surface shows a color of the legend only where it faces a light.
  void addColored(const occ::handle<Prs3d_Presentation>& presentation, int first, const QColor& low, const QColor& mid,
                  const QColor& high) const {
    const int vertices = m_mesh.vertices();
    const std::vector<int> corners = trianglesOf(first, vertices);
    if (corners.empty()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        vertices - first, static_cast<int>(corners.size()), Graphic3d_ArrayFlags_VertexColor);
    const QColor unknown = viewColor(ColorRole::Body, m_dark);
    for (int v = first; v < vertices; ++v) {
      const double value = static_cast<double>(m_mesh.values[static_cast<std::size_t>(v)]);
      triangles->AddVertex(pointAt(v), resultsColor(std::isnan(value)
                                                        ? unknown
                                                        : simulate::scaleColor(m_mesh.colorAt(value), low, mid, high)));
    }
    for (std::size_t t = 0; t < corners.size(); t += 3) {
      triangles->AddEdges(corners[t], corners[t + 1], corners[t + 2]);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(flatFill(resultsColor(mid)));
    group->AddPrimitiveArray(triangles);
  }

  simulate::ResultsMesh m_mesh;
  bool m_dark = false;
};

// The markers and the study's probes (mitcad#3881) with their labels: a dot at
// the lowest value's place in the low color, at the highest's and the worst
// elements' in the high color; a ring at a probe in the bodies' edge color, its
// label with its name and the shown quantity's value there.
std::vector<ViewLabel> resultsLabels(const simulate::ResultsMesh& mesh, bool dark) {
  std::vector<ViewLabel> labels;
  if (mesh.triangles.empty()) {
    return labels;
  }
  const auto add = [&labels, dark](const QString& text, float x, float y, float z, ViewMark mark, ColorRole role) {
    ViewLabel label;
    label.text = text;
    label.at = gp_Pnt(x, y, z);
    label.mark = mark;
    label.markColor = viewColor(role, dark);
    labels.push_back(label);
  };
  if (mesh.showMarkers) {
    for (const simulate::ResultsMarker& marker : mesh.markers) {
      const bool lowest = marker.kind == simulate::ResultsMarker::Kind::Lowest ||
                          marker.kind == simulate::ResultsMarker::Kind::HiddenLowest;
      add(mesh.markerLabel(marker), marker.x, marker.y, marker.z, ViewMark::Dot,
          lowest ? ColorRole::SimulationLow : ColorRole::SimulationHigh);
    }
  }
  for (const simulate::ResultsProbe& probe : mesh.probes) {
    add(mesh.probeLabel(probe), probe.x, probe.y, probe.z, ViewMark::Ring, ColorRole::Edge);
  }
  return labels;
}

constexpr int kLegendMargin = 11;     // from the view's edges and the cards over it, with its border's pixel
constexpr qreal kLegendPadding = 8.0; // inside the card
constexpr qreal kBarWidth = 160.0;    // the colour bar
constexpr qreal kBarHeight = 12.0;

// The legend card: painted again when the results, the screen's pixel
// ratio, the theme or the view's background change, and kept clear of
// the cards over the view (overlay insets, and the Browser's rows and the
// navigation bar in its corner: lowerLeftPlace); nothing while only the
// camera moves.
class SimulationLegend : public QObject {
public:
  // `placed`: where the card lies now on the view, empty while it is not
  // shown.
  SimulationLegend(OcctViewer* viewer, occ::handle<AIS_InteractiveContext> context, std::function<void()> changed,
                   std::function<void(const QRectF&)> placed)
      : QObject(viewer), m_viewer(viewer), m_context(std::move(context)), m_changed(std::move(changed)),
        m_placed(std::move(placed)), m_card(new ViewCard()) {
    connect(viewer, &OcctViewer::viewChanged, this, [this] { follow(); });
    connect(viewer, &OcctViewer::coveredChanged, this, [this] { follow(); });
    connect(viewer, &OcctViewer::overlayInsetsChanged, this, [this] { follow(); });
  }

  void setMesh(const simulate::ResultsMesh& mesh, bool dark) {
    m_mesh = mesh;
    m_dark = dark;
    paint();
  }

private:
  void follow() {
    if (m_mesh.empty()) {
      return;
    }
    if (m_viewer->devicePixelRatioF() != m_ratio || m_viewer->palette().cacheKey() != m_paletteKey) {
      paint();
      m_changed();
    } else if (place()) {
      m_changed();
    }
  }

  void paint() {
    m_ratio = m_viewer->devicePixelRatioF();
    m_paletteKey = m_viewer->palette().cacheKey();
    const bool shown = !m_mesh.empty();
    if (shown) {
      const simulate::LegendText text = simulate::legendText(m_mesh);
      const QPalette palette = m_viewer->palette();
      const QFont font = m_viewer->font();
      QFont bold = font;
      bold.setBold(true);
      const QFontMetrics metrics(font);
      const QFontMetrics boldMetrics(bold);
      const qreal line = metrics.height();
      // An infill's zones (mitcad#6068): a line each, its color before it.
      const qreal swatch = metrics.ascent();
      qreal zonesWidth = 0.0;
      for (const QString& zone : text.zones) {
        zonesWidth = std::max(zonesWidth, swatch + 6.0 + static_cast<qreal>(metrics.horizontalAdvance(zone)));
      }
      // A flow study's lines (mitcad#6074), and no scale where nothing is
      // colored.
      for (const QString& said : text.scene) {
        zonesWidth = std::max(zonesWidth, static_cast<qreal>(metrics.horizontalAdvance(said)));
      }
      const bool scale = m_mesh.hasScale();
      const bool footer = !text.footer.isEmpty();
      const bool notice = !text.notice.isEmpty();
      const qreal width = std::max({zonesWidth, kBarWidth, static_cast<qreal>(boldMetrics.horizontalAdvance(text.title)),
                                    static_cast<qreal>(metrics.horizontalAdvance(text.footer)),
                                    static_cast<qreal>(metrics.horizontalAdvance(text.notice)),
                                    static_cast<qreal>(metrics.horizontalAdvance(text.low) +
                                                       metrics.horizontalAdvance(text.high)) + 12.0});
      const qreal height =
          (1.0 + (scale ? 1.0 : 0.0) + (footer ? 1.0 : 0.0) + (notice ? 1.0 : 0.0) +
           static_cast<qreal>(text.zones.size() + text.scene.size())) *
              line +
          (scale ? kBarHeight + 6.0 : 3.0) + 2.0 * kLegendPadding;
      // A pixel around the card for its border.
      const QRectF card(1.0, 1.0, width + 2.0 * kLegendPadding, height);
      QImage image = viewCardImage(QSizeF(card.width() + 2.0, card.height() + 2.0), m_ratio);
      QPainter painter(&image);
      painter.setRenderHint(QPainter::Antialiasing);
      drawViewCard(painter, card, palette);
      const qreal left = card.left() + kLegendPadding;
      qreal row = card.top() + kLegendPadding;
      painter.setFont(bold);
      painter.setPen(palette.color(QPalette::WindowText));
      painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.title);
      row += line + 3.0;
      // The scale from the lowest value to the highest, as the surface has it.
      const QRectF bar(left, row, width, scale ? kBarHeight : 0.0);
      const QColor barLow = viewColor(ColorRole::SimulationLow, m_dark);
      const QColor barMid = viewColor(ColorRole::SimulationMid, m_dark);
      const QColor barHigh = viewColor(ColorRole::SimulationHigh, m_dark);
      painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
      if (m_mesh.bands >= 2) {
        // Banded colors (mitcad#5178): a flat block per band.
        const qreal step = bar.width() / m_mesh.bands;
        painter.setPen(Qt::NoPen);
        for (int band = 0; band < m_mesh.bands; ++band) {
          const double t = (band + 0.5) / m_mesh.bands;
          painter.setBrush(simulate::scaleColor(t, barLow, barMid, barHigh));
          painter.drawRect(QRectF(bar.left() + band * step, bar.top(), step, bar.height()));
        }
        painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
        painter.setBrush(Qt::NoBrush);
      } else {
        QLinearGradient gradient(bar.topLeft(), bar.topRight());
        gradient.setColorAt(0.0, barLow);
        gradient.setColorAt(0.5, barMid);
        gradient.setColorAt(1.0, barHigh);
        painter.setBrush(gradient);
      }
      painter.setFont(font);
      // The line written last; the zones' and the scene's go under it.
      row -= line;
      if (scale) {
        painter.drawRect(bar);
        row += line + kBarHeight + 3.0;
        painter.setPen(palette.color(QPalette::WindowText));
        painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.low);
        painter.drawText(QRectF(left, row, width, line), Qt::AlignRight | Qt::AlignVCenter, text.high);
      }
      painter.setPen(palette.color(QPalette::WindowText));
      if (footer) {
        row += line;
        painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.footer);
      }
      for (const QString& said : text.scene) {
        row += line;
        painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, said);
      }
      for (qsizetype i = 0; i < text.zones.size(); ++i) {
        row += line;
        const double at = m_mesh.colorAt(m_mesh.zones.at(static_cast<std::size_t>(i)).density);
        painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
        painter.setBrush(simulate::scaleColor(at, barLow, barMid, barHigh));
        painter.drawRect(QRectF(left, row + (line - swatch) / 2.0, swatch, swatch));
        painter.setPen(palette.color(QPalette::WindowText));
        painter.drawText(QRectF(left + swatch + 6.0, row, width - swatch - 6.0, line),
                         Qt::AlignLeft | Qt::AlignVCenter, text.zones.at(i));
      }
      // That simulation is experimental: last, in the quiet texts' color.
      if (notice) {
        row += line;
        painter.setPen(themeColor(quietTextRole(), palette));
        painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.notice);
      }
      painter.end();
      // The origin at the image's lower left corner.
      static_cast<ViewCard*>(m_card.get())->setImage(image, QPoint(0, image.height()));
      m_size = QSizeF(card.width() + 2.0, card.height() + 2.0).toSize();
      m_at = QRect();
      place();
      const QString logged = simulate::legendLog(text);
      if (logged != m_logged) {
        m_logged = logged;
        qDebug().noquote() << logged;
      }
    } else if (!m_logged.isEmpty()) {
      m_logged.clear();
      qDebug().noquote() << QStringLiteral("Simulation legend: none");
    }
    if (!shown) {
      m_placed(QRectF());
    }
    showViewCard(m_context, m_card, shown, Graphic3d_ZLayerId_TopOSD);
  }

  // Whether the card moved.
  bool place() {
    const QMargins insets = m_viewer->overlayInsets();
    const QRect free = m_viewer->rect().marginsRemoved(insets);
    std::vector<QRect> obstacles = m_viewer->coveredRects();
    if (m_viewer->badgeWidth() > 0) {
      obstacles.emplace_back(0, 0, m_viewer->badgeWidth(), m_viewer->height()); // a sketch's badge
    }
    const QRect at(lowerLeftPlace(m_size, free, obstacles, kLegendMargin), m_size);
    if (at == m_at && m_viewer->height() == m_height) {
      return false;
    }
    m_at = at;
    m_height = m_viewer->height();
    // From the view's lower left corner to the image's.
    const NCollection_Vec2<int> offset(qRound(at.left() * m_ratio), qRound((m_height - at.bottom() - 1) * m_ratio));
    m_card->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_2d, Aspect_TOTP_LEFT_LOWER, offset));
    m_placed(QRectF(at));
    qDebug().noquote() << QStringLiteral("Simulation legend at %1,%2 %3x%4 of the view")
                              .arg(at.left())
                              .arg(at.top())
                              .arg(at.width())
                              .arg(at.height());
    return true;
  }

  OcctViewer* m_viewer;
  occ::handle<AIS_InteractiveContext> m_context;
  std::function<void()> m_changed;
  std::function<void(const QRectF&)> m_placed;
  occ::handle<AIS_InteractiveObject> m_card;
  simulate::ResultsMesh m_mesh;
  bool m_dark = false;
  qreal m_ratio = 1.0;
  qint64 m_paletteKey = 0;
  QSize m_size; // the card's image on the view
  QRect m_at;   // where it lies
  int m_height = 0;
  QString m_logged;
};

} // namespace

ViewLabels& OcctViewer::simulationLabels() {
  if (m_simulationLabels == nullptr) {
    m_simulationLabels = new ViewLabels(this, m_context, [this] { sceneChanged(); });
  }
  return *m_simulationLabels;
}

void OcctViewer::setSimulationResults(const simulate::ResultsMesh& mesh) {
  if (!m_simulationResults.IsNull()) {
    m_context->Remove(m_simulationResults, false);
    m_simulationResults.Nullify();
  }
  // A flow study's arrows, lines and marks (mitcad#6074).
  setFlowScene(mesh);
  if (!mesh.triangles.empty()) {
    // Over the bodies: the results' surface is the bodies' own, moved.
    m_simulationResults = new SimulationResultsObject(mesh, m_backgroundDark);
    m_context->Display(m_simulationResults, 0, -1, false);
    m_context->SetZLayer(m_simulationResults, Graphic3d_ZLayerId_Topmost);
    if (mesh.airflow && mesh.cutTriangles > 0) {
      // An airflow's section reaches far past the bodies, as its lines do.
      showUnderNoCards(m_simulationResults);
    }
  }
  simulationLabels().setLabels(ViewLabels::Group::Results, resultsLabels(mesh, m_backgroundDark));
  // The legend (made with the first results shown).
  if (m_simulationLegend == nullptr && !mesh.empty()) {
    m_simulationLegend =
        new SimulationLegend(this, m_context, [this] { sceneChanged(); },
                             [this](const QRectF& legend) { simulationLabels().setLegend(legend); });
  }
  if (m_simulationLegend != nullptr) {
    static_cast<SimulationLegend*>(m_simulationLegend)->setMesh(mesh, m_backgroundDark);
  }
  const QString logged = mesh.log();
  if (logged != m_loggedSimulationResults) {
    m_loggedSimulationResults = logged;
    qDebug().noquote() << logged;
  }
  // The markers shown (mitcad#3352): logged when they change.
  const QString markers = mesh.markersLog();
  if (markers != m_loggedSimulationMarkers) {
    m_loggedSimulationMarkers = markers;
    qDebug().noquote() << markers;
  }
  // The probes and the section shown (mitcad#3881).
  const QString probes = mesh.probesLog();
  if (probes != m_loggedSimulationProbes) {
    m_loggedSimulationProbes = probes;
    qDebug().noquote() << probes;
  }
  const QString section = mesh.sectionLog();
  if (section != m_loggedSimulationSection) {
    m_loggedSimulationSection = section;
    qDebug().noquote() << section;
  }
  // The viewer's options (mitcad#5178).
  const QString options = mesh.optionsLog();
  if (options != m_loggedSimulationOptions) {
    m_loggedSimulationOptions = options;
    qDebug().noquote() << options;
  }
  // The study's glyphs stand where the undeformed bodies are: hidden
  // while results are shown, back when they go (mitcad#3881), and so are
  // their labels.
  simulationLabels().setShown(ViewLabels::Group::Glyphs, mesh.empty());
  if (!m_simulationGlyphs.IsNull()) {
    const bool shown = m_context->IsDisplayed(m_simulationGlyphs);
    if (mesh.empty() && !shown) {
      m_context->Display(m_simulationGlyphs, 0, -1, false);
      m_context->SetZLayer(m_simulationGlyphs, Graphic3d_ZLayerId_Topmost);
    } else if (!mesh.empty() && shown) {
      m_context->Erase(m_simulationGlyphs, false);
    }
  }
  sceneChanged();
}

} // namespace mitcad
