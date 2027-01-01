// SPDX-License-Identifier: MIT
// Simulation results in the 3D view (mitcad#1335; app/COMMANDS.md "The
// Simulate workspace"): the outside of a study's results mesh, deformed by the
// chosen scale, a surface coloured by the shown quantity from the
// lowest value (SimulationLow, blue) through SimulationMid (teal) to the
// highest (SimulationHigh, violet), or in another of Results' palettes
// (mitcad#6728, ResultsMesh::scaleColors), the elements' edges and a grid over them
// when asked for, and its legend: a card in the view's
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
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <QCursor>
#include <QEvent>
#include <QImage>
#include <QMargins>
#include <QMouseEvent>
#include <QObject>
#include <QPainter>
#include <QPalette>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSize>
#include <QSizeF>

#include <Aspect_TypeOfTriedronPosition.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <NCollection_Vec2.hxx>

#include <QColor>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/ReportPicture.hpp"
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
    const std::vector<QColor> stops = m_mesh.scaleColors(m_dark);
    // What has no color of the scale is lit as a body: an airflow's bodies
    // while the lines have the colors (mitcad#6076), a topology study's shape.
    const int vertices = m_mesh.vertices();
    const int plain = m_mesh.oneColor ? vertices : std::min(m_mesh.plainVertices, vertices);
    addPlain(presentation, plain, m_mesh.oneColor ? viewColor(ColorRole::SimulationMid, m_dark)
                                           : viewColor(ColorRole::Body, m_dark));
    addColored(presentation, plain);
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
          flatFill(resultsColor(simulate::scaleColor(m_mesh.colorAt(iso.value), stops)));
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
    addLines(presentation, m_mesh.edges.empty() ? m_mesh.creases : m_mesh.edges, edgeColor);
    // The elements' edges and the grid over the colors (mitcad#6728).
    addLines(presentation, m_mesh.elementEdges, edgeColor);
    addLines(presentation, m_mesh.grid, edgeColor);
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

  // Lines between the mesh's vertices, two each.
  void addLines(const occ::handle<Prs3d_Presentation>& presentation, const std::vector<int>& edges,
                const QColor& color) const {
    if (edges.size() < 2) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfSegments> segments = new Graphic3d_ArrayOfSegments(static_cast<int>(edges.size()));
    for (const int vertex : edges) {
      segments->AddVertex(pointAt(vertex));
    }
    const occ::handle<Graphic3d_Group> lines = presentation->NewGroup();
    lines->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(resultsColor(color), Aspect_TOL_SOLID, 1.0));
    lines->AddPrimitiveArray(segments);
  }

  // The triangles of the first `count` vertices, as the array counts them:
  // from 1.
  std::vector<int> trianglesOf(int count) const {
    std::vector<int> found;
    const auto within = [count](int vertex) { return vertex < count; };
    for (std::size_t t = 0; t + 2 < m_mesh.triangles.size(); t += 3) {
      const int a = m_mesh.triangles[t];
      const int b = m_mesh.triangles[t + 1];
      const int c = m_mesh.triangles[t + 2];
      if (within(a) && within(b) && within(c)) {
        found.insert(found.end(), {a + 1, b + 1, c + 1});
      }
    }
    return found;
  }

  // The first `count` vertices' surface in one color, lit.
  void addPlain(const occ::handle<Prs3d_Presentation>& presentation, int count, const QColor& color) const {
    const std::vector<int> corners = trianglesOf(count);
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
  void addColored(const occ::handle<Prs3d_Presentation>& presentation, int first) const {
    const int vertices = m_mesh.vertices();
    const simulate::ColoredSurface surface = m_mesh.coloredSurface(first);
    const std::vector<int>& corners = surface.triangles;
    if (corners.empty()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        vertices - first + static_cast<int>(surface.zeros.size()), static_cast<int>(corners.size()),
        Graphic3d_ArrayFlags_VertexColor);
    // The same colors as a page's drawing of it has (simulationReportPicture).
    const std::vector<QColor> colors = m_mesh.surfaceColors(surface, m_dark);
    for (int v = first; v < vertices; ++v) {
      triangles->AddVertex(pointAt(v), resultsColor(colors[static_cast<std::size_t>(v)]));
    }
    // Where the value passes zero inside a triangle (mitcad#7529).
    for (std::size_t k = 0; k < surface.zeros.size(); ++k) {
      const simulate::ColoredSurface::Zero& zero = surface.zeros[k];
      const gp_XYZ from = pointAt(zero.from).XYZ();
      triangles->AddVertex(gp_Pnt(from + (pointAt(zero.to).XYZ() - from) * zero.share),
                           resultsColor(colors[static_cast<std::size_t>(vertices) + k]));
    }
    // The array counts from 1 at `first`.
    for (std::size_t t = 0; t < corners.size(); t += 3) {
      triangles->AddEdges(corners[t] - first + 1, corners[t + 1] - first + 1, corners[t + 2] - first + 1);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(flatFill(resultsColor(m_mesh.scaleColors(m_dark).front())));
    group->AddPrimitiveArray(triangles);
  }

  simulate::ResultsMesh m_mesh;
  bool m_dark = false;
};

// The markers and the study's probes (mitcad#3881) with their labels: a dot at
// a marker in its color of the scale (ResultsMesh::markerColor); a ring at a
// probe in the bodies' edge color, its label with its name and the shown
// quantity's value there.
std::vector<ViewLabel> resultsLabels(const simulate::ResultsMesh& mesh, bool dark) {
  std::vector<ViewLabel> labels;
  if (mesh.triangles.empty()) {
    return labels;
  }
  const auto add = [&labels](const QString& text, float x, float y, float z, ViewMark mark, const QColor& color) {
    ViewLabel label;
    label.text = text;
    label.at = gp_Pnt(x, y, z);
    label.mark = mark;
    label.markColor = color;
    labels.push_back(label);
  };
  if (mesh.showMarkers) {
    for (const simulate::ResultsMarker& marker : mesh.markers) {
      add(mesh.markerLabel(marker), marker.x, marker.y, marker.z, ViewMark::Dot, mesh.markerColor(marker, dark));
    }
  }
  for (const simulate::ResultsProbe& probe : mesh.probes) {
    add(mesh.probeLabel(probe), probe.x, probe.y, probe.z, ViewMark::Ring, viewColor(ColorRole::Edge, dark));
  }
  return labels;
}

constexpr double kLegendShare = 0.6; // of the view's free height, for a bar that stands
constexpr int kLegendDragStart = 4; // pixels before a press on it is a drag
constexpr int kLegendMargin = 11; // from the view's edges and the cards over it, with its border's pixel

// The legend of `mesh` as the view draws it (simulate/ReportPicture.hpp).
simulate::LegendLook legendLook(const simulate::ResultsMesh& mesh, bool dark, const OcctViewer& viewer) {
  simulate::LegendLook look;
  look.text = simulate::legendText(mesh);
  look.hasScale = mesh.hasScale();
  look.bands = mesh.bands;
  look.stops = mesh.scaleColors(dark);
  for (const simulate::InfillZone& zone : mesh.zones) {
    look.zoneColors.push_back(simulate::scaleColor(mesh.colorAt(zone.density), look.stops));
  }
  look.palette = viewer.palette();
  look.quiet = themeColor(quietTextRole(), look.palette);
  look.font = viewer.font();
  look.vertical = mesh.verticalBar;
  look.span = simulate::scaleSpan(mesh);
  return look;
}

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
    viewer->installEventFilter(this); // a drag of the card
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    return (watched == m_viewer && mouse(event)) || QObject::eventFilter(watched, event);
  }

  void setMesh(const simulate::ResultsMesh& mesh, bool dark) {
    // A shape in motion comes many times a second with the same legend: the
    // card is painted and shown again only when what it says changes
    // (mitcad#6728).
    const bool same = !m_mesh.empty() && !mesh.empty() && dark == m_dark && saysTheSame(mesh);
    m_mesh = mesh;
    m_dark = dark;
    if (!same) {
      paint();
    }
  }

  // What the view shows (a moving shape's picture among it).
  const simulate::ResultsMesh& mesh() const { return m_mesh; }

  // The card out of the view while a report's picture is rendered, and back.
  void takeOut() { showViewCard(m_context, m_card, false, Graphic3d_ZLayerId_TopOSD); }
  void putBack() { showViewCard(m_context, m_card, !m_mesh.empty(), Graphic3d_ZLayerId_TopOSD); }

private:
  // Whether the legend of `mesh` is the one painted.
  bool saysTheSame(const simulate::ResultsMesh& mesh) const {
    const simulate::LegendText was = simulate::legendText(m_mesh);
    const simulate::LegendText now = simulate::legendText(mesh);
    const auto densities = [](const simulate::ResultsMesh& of) {
      std::vector<double> places;
      for (const simulate::InfillZone& zone : of.zones) {
        places.push_back(of.colorAt(zone.density));
      }
      return places;
    };
    return was.title == now.title && was.heading == now.heading && was.low == now.low && was.high == now.high &&
           was.footer == now.footer && was.zones == now.zones && was.scene == now.scene && was.notice == now.notice &&
           m_mesh.bands == mesh.bands && m_mesh.colorScale == mesh.colorScale &&
           m_mesh.verticalBar == mesh.verticalBar &&
           (!mesh.verticalBar ||
            (m_mesh.colorMin() == mesh.colorMin() && m_mesh.colorMax() == mesh.colorMax())) &&
           m_mesh.hasScale() == mesh.hasScale() && densities(m_mesh) == densities(mesh);
  }

  void follow() {
    if (m_mesh.empty()) {
      return;
    }
    // A bar that stands is as high as the view has room for (mitcad#7830).
    // Clear of the cards, which may leave it no place as high as before.
    const bool resized = stands() && (freeHeight() != m_room || obstacles() != m_cards);
    if (m_viewer->devicePixelRatioF() != m_ratio || m_viewer->palette().cacheKey() != m_paletteKey || resized) {
      paint();
      m_changed();
    } else if (place()) {
      m_changed();
    }
  }

  // The height between the cards over the view.
  int freeHeight() const { return room().height(); }

  void paint() {
    m_ratio = m_viewer->devicePixelRatioF();
    m_paletteKey = m_viewer->palette().cacheKey();
    const bool shown = !m_mesh.empty();
    if (shown) {
      simulate::LegendLook look = legendLook(m_mesh, m_dark, *m_viewer);
      m_room = freeHeight();
      m_cards = obstacles();
      fit(look);
      const simulate::LegendText& text = look.text;
      const QSizeF size = simulate::legendSize(look);
      QImage image = viewCardImage(size, m_ratio);
      QPainter painter(&image);
      painter.setRenderHint(QPainter::Antialiasing);
      simulate::drawLegend(painter, QPointF(0.0, 0.0), look);
      painter.end();
      // The origin at the image's lower left corner.
      static_cast<ViewCard*>(m_card.get())->setImage(image, QPoint(0, image.height()));
      m_size = size.toSize();
      m_at = QRect();
      place();
      const QString logged = simulate::legendLog(text);
      if (logged != m_logged) {
        m_logged = logged;
        qDebug().noquote() << logged;
      }
      // The bar's colors from left to right, for the UI tests (mitcad#6725).
      QStringList colors;
      if (look.hasScale) {
        for (const QColor& color : look.stops) {
          colors << color.name();
        }
      }
      if (colors != m_loggedColors) {
        m_loggedColors = colors;
        qDebug().noquote() << QStringLiteral("Simulation legend colors: %1").arg(colors.join(QLatin1Char(' ')));
      }
    } else if (!m_logged.isEmpty()) {
      m_logged.clear();
      m_loggedColors.clear();
      qDebug().noquote() << QStringLiteral("Simulation legend: none");
    }
    if (!shown) {
      m_placed(QRectF());
    }
    showViewCard(m_context, m_card, shown, Graphic3d_ZLayerId_TopOSD);
  }

  // Whether the card moved.
  bool place() {
    const QRect free = room();
    const std::vector<QRect> cards = obstacles();
    std::optional<QPoint> dragged;
    if (m_wanted && stands()) {
      dragged = nearestPlace(m_size, free, cards, kLegendMargin, *m_wanted);
    }
    const QRect at(dragged ? *dragged : lowerLeftPlace(m_size, free, cards, kLegendMargin), m_size);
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
    if (stands() && uiPlacesLogged()) {
      const QPoint middle = m_viewer->mapTo(m_viewer->window(), at.center());
      qDebug().noquote() << QStringLiteral("Simulation color bar at %1,%2").arg(middle.x()).arg(middle.y());
    }
    return true;
  }

  bool stands() const { return m_mesh.verticalBar && m_mesh.hasScale(); }

  // The view between the cards over it, above the message band's row whether a
  // message shows or not: the card stays where it is as hints come and fade
  // (mitcad#8158).
  QRect room() const {
    return m_viewer->rect().marginsRemoved(m_viewer->overlayInsets()).adjusted(0, 0, 0, -m_viewer->messageRow());
  }

  std::vector<QRect> obstacles() const {
    std::vector<QRect> cards = m_viewer->coveredRects();
    if (m_viewer->badgeWidth() > 0) {
      cards.emplace_back(0, 0, m_viewer->badgeWidth(), m_viewer->height()); // a sketch's badge
    }
    // Only those in the room: the message band under it comes and goes.
    const QRect free = room();
    cards.erase(std::remove_if(cards.begin(), cards.end(), [&free](const QRect& card) { return !card.intersects(free); }),
                cards.end());
    return cards;
  }

  // The look of a bar that stands made as high as there is a place for it
  // clear of the cards: kLegendShare of the room, or less of it.
  void fit(simulate::LegendLook& look) const {
    const QRect free = room();
    const std::vector<QRect> cards = obstacles();
    for (const double share : {kLegendShare, 0.45, 0.3}) {
      simulate::fitLegend(look, free.height() * share);
      if (!stands() || nearestPlace(simulate::legendSize(look).toSize(), free, cards, kLegendMargin, free.bottomLeft())) {
        return;
      }
    }
  }

  // A bar that stands follows a left drag (mitcad#8158); every other press
  // and a bar that lies are the view's, as before.
  bool mouse(QEvent* event) {
    if (!stands()) {
      letGo();
      return false;
    }
    switch (event->type()) {
    case QEvent::MouseButtonPress:
    case QEvent::MouseButtonDblClick: {
      const auto* press = static_cast<QMouseEvent*>(event);
      if (press->button() != Qt::LeftButton || press->modifiers() != Qt::NoModifier ||
          !m_at.contains(press->position().toPoint())) {
        return false;
      }
      m_grab = press->position().toPoint() - m_at.topLeft();
      m_pressAt = press->position().toPoint();
      m_dragging = false;
      return true;
    }
    case QEvent::MouseMove: {
      const auto* move = static_cast<QMouseEvent*>(event);
      const QPoint at = move->position().toPoint();
      if (!m_grab) {
        const bool over = move->buttons() == Qt::NoButton && m_at.contains(at);
        if (over != m_hand) {
          m_hand = over;
          if (over) {
            m_viewer->setCursor(Qt::OpenHandCursor);
          } else {
            m_viewer->restoreCursor();
          }
        }
        return false; // the view still sees the move
      }
      if (!m_dragging && (at - m_pressAt).manhattanLength() >= kLegendDragStart) {
        m_dragging = true;
        m_viewer->setCursor(Qt::ClosedHandCursor);
      }
      if (m_dragging) {
        m_wanted = at - *m_grab;
        if (place()) {
          m_changed();
        }
      }
      return true;
    }
    case QEvent::MouseButtonRelease: {
      if (!m_grab || static_cast<QMouseEvent*>(event)->button() != Qt::LeftButton) {
        return false;
      }
      if (m_dragging) {
        // Where it lies, not where the pointer went past the edge.
        m_wanted = m_at.topLeft();
        qDebug().noquote() << QStringLiteral("Simulation legend dragged to %1,%2").arg(m_at.left()).arg(m_at.top());
      }
      letGo();
      return true;
    }
    case QEvent::Leave:
      if (!m_grab) {
        letGo();
      }
      return false;
    default:
      return false;
    }
  }

  void letGo() {
    const bool hand = m_hand || m_dragging;
    m_grab.reset();
    m_dragging = false;
    m_hand = false;
    if (hand) {
      m_viewer->restoreCursor();
    }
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
  int m_room = 0; // the free height a bar that stands was made for
  std::vector<QRect> m_cards; // and the cards over the view then
  // Where the user put a bar that stands, for as long as the view is open; the
  // nearest place there is when the room changes.
  std::optional<QPoint> m_wanted;
  std::optional<QPoint> m_grab; // the pointer on the card while it is pressed
  QPoint m_pressAt;
  bool m_dragging = false;
  bool m_hand = false; // the pointer is over it
  QString m_logged;
  QStringList m_loggedColors;
};

} // namespace

ViewLabels& OcctViewer::simulationLabels() {
  if (m_simulationLabels == nullptr) {
    m_simulationLabels = new ViewLabels(this, m_context, [this] { sceneChanged(); });
  }
  return *m_simulationLabels;
}

void OcctViewer::setSimulationResults(const simulate::ResultsMesh& mesh) {
  dropSimulationReading();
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
  // their labels. The results' own (mitcad#6728) come with them.
  m_simulationResultGlyphSet = mesh.glyphs;
  simulationLabels().setShown(ViewLabels::Group::Glyphs, mesh.empty());
  showSimulationGlyphs(mesh.empty());
  drawSimulationResultGlyphs();
  sceneChanged();
}

const simulate::ResultsMesh& OcctViewer::simulationResults() const {
  static const simulate::ResultsMesh none;
  return m_simulationLegend != nullptr ? static_cast<const SimulationLegend*>(m_simulationLegend)->mesh() : none;
}

simulate::ReportPicture OcctViewer::simulationReportPicture(const simulate::ResultsMesh& mesh,
                                                            const simulate::ReportInclude& include,
                                                            const QSize& size) {
  simulate::ReportPicture picture;
  if (m_view.IsNull() || mesh.empty() || size.isEmpty()) {
    return picture;
  }
  const WithoutShadingEffects plainLook(*this); // the results' colors alone (mitcad#8209)
  // The camera as snapshot() has it for a picture of that shape.
  const occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera(m_view->Camera());
  camera->SetAspect(static_cast<double>(size.width()) / size.height());
  const auto placeOf = [&camera, &size](const gp_Pnt& at) {
    const gp_Pnt ndc = camera->Project(at);
    return QPointF((ndc.X() + 1.0) * 0.5 * size.width(), (1.0 - ndc.Y()) * 0.5 * size.height());
  };

  // The labels and the legend are drawn over the picture, sharp at any size,
  // and are out of the view while it is rendered.
  std::vector<ViewLabel> labels = resultsLabels(mesh, m_backgroundDark);
  for (const ViewLabel& label : simulationLabels().shownBesideResults()) {
    labels.push_back(label);
  }
  simulationLabels().takeOut();
  auto* legend = static_cast<SimulationLegend*>(m_simulationLegend);
  if (legend != nullptr) {
    legend->takeOut();
  }
  const bool shown = !m_simulationResults.IsNull() && m_context->IsDisplayed(m_simulationResults);
  if (shown) {
    m_context->Erase(m_simulationResults, false);
  }
  const auto rendered = [this, &size](const simulate::ResultsMesh& drawn) {
    if (drawn.triangles.empty()) {
      return snapshot(size, false, false); // a flow study's arrows alone, or the scene without the shape
    }
    const occ::handle<AIS_InteractiveObject> object = new SimulationResultsObject(drawn, m_backgroundDark);
    m_context->Display(object, 0, -1, false);
    m_context->SetZLayer(object, Graphic3d_ZLayerId_Topmost);
    const QImage image = snapshot(size, false, false);
    m_context->Remove(object, false);
    return image;
  };
  picture.image = rendered(mesh);
  // Once more without what a page has as drawings: its lines, and its faces
  // where they are colored by a value (mitcad#7830). A shape that is lit, as a
  // topology study's or an external flow's plain bodies, stays an image.
  std::vector<int> lines = mesh.edges.empty() ? mesh.creases : mesh.edges;
  lines.insert(lines.end(), mesh.elementEdges.begin(), mesh.elementEdges.end());
  lines.insert(lines.end(), mesh.grid.begin(), mesh.grid.end());
  const bool colored = !mesh.triangles.empty() && !mesh.oneColor && mesh.plainVertices == 0;
  simulate::ResultsMesh bare = mesh;
  bare.edges.clear();
  bare.creases.clear();
  bare.elementEdges.clear();
  bare.grid.clear();
  if (picture.image.isNull()) {
    picture.surface = picture.image;
  } else if (!colored) {
    picture.surface = lines.empty() ? picture.image : rendered(bare);
  } else {
    // What else is drawn over the bodies: before the faces it goes over their
    // drawing, an image cleared elsewhere.
    std::vector<occ::handle<AIS_InteractiveObject>> beside;
    for (const occ::handle<AIS_InteractiveObject>& object : 
         {m_simulationResultGlyphs, m_simulationGlyphs, m_flowScene, m_flowRest}) {
      if (!object.IsNull() && m_context->IsDisplayed(object)) {
        beside.push_back(object);
      }
    }
    if (!beside.empty() || !mesh.isoSurfaces.empty() || !mesh.outline.empty()) {
      const QImage whole = rendered(bare);
      bare.isoSurfaces.clear();
      bare.outline.clear();
      for (const occ::handle<AIS_InteractiveObject>& object : beside) {
        m_context->Erase(object, false);
      }
      picture.before = simulate::whatDiffers(whole, rendered(bare));
      for (const occ::handle<AIS_InteractiveObject>& object : beside) {
        const bool flow = object == m_flowScene || object == m_flowRest;
        const Graphic3d_ZLayerId layer = flow ? Graphic3d_ZLayerId_Topmost : m_simulationGlyphLayer;
        m_context->Display(object, 0, -1, false);
        m_context->SetZLayer(object, layer);
      }
    }
    picture.surface = rendered(simulate::ResultsMesh());
  }
  if (shown) {
    m_context->Display(m_simulationResults, 0, -1, false);
    m_context->SetZLayer(m_simulationResults, Graphic3d_ZLayerId_Topmost);
  }
  if (legend != nullptr) {
    legend->putBack();
  }
  simulationLabels().putBack();
  sceneChanged();
  if (picture.image.isNull() || picture.surface.isNull()) {
    return simulate::ReportPicture();
  }

  if (!lines.empty() || colored) {
    // Each vertex' place in the picture and its depth, which is linear over
    // the picture: the distance along the view, or in a perspective the
    // negative of one over it.
    const bool flat = camera->IsOrthographic();
    const gp_XYZ eye = camera->Eye().XYZ();
    const gp_XYZ way = camera->Direction().XYZ();
    const auto pointAt = [&mesh](int vertex) {
      const std::size_t k = static_cast<std::size_t>(vertex) * 3;
      return gp_XYZ(mesh.points[k], mesh.points[k + 1], mesh.points[k + 2]);
    };
    std::vector<double> places;
    places.reserve(mesh.points.size());
    double depths = 0.0;
    int counted = 0;
    const auto addPlace = [&](const gp_Pnt& at) {
      const double distance = (at.XYZ() - eye).Dot(way);
      if (!flat && !(distance > 0.0)) {
        const double none = std::numeric_limits<double>::quiet_NaN();
        places.insert(places.end(), {none, none, none}); // behind the eye
        return;
      }
      const QPointF place = placeOf(at);
      places.insert(places.end(), {place.x(), place.y(), flat ? distance : -1.0 / distance});
      depths += distance;
      ++counted;
    };
    for (int v = 0; v < mesh.vertices(); ++v) {
      addPlace(gp_Pnt(pointAt(v)));
    }
    // Three pixels of depth are on the surface: it curves away at its rim.
    const double middle = counted > 0 ? depths / counted : 1.0;
    const double height = camera->ViewDimensions(flat ? camera->Distance() : middle).Y();
    const double slack = 3.0 * height / size.height();
    const double within = flat ? slack : slack / (middle * middle);
    picture.lines = simulate::visibleLines(places, mesh.triangles, lines, size, within);
    picture.lineColor = viewColor(ColorRole::Edge, m_backgroundDark);
    if (colored) {
      const simulate::ColoredSurface surface = mesh.coloredSurface(0);
      for (const simulate::ColoredSurface::Zero& zero : surface.zeros) {
        const gp_XYZ from = pointAt(zero.from);
        addPlace(gp_Pnt(from + (pointAt(zero.to) - from) * zero.share));
      }
      picture.faces = simulate::visibleFaces(places, surface.triangles, mesh.surfaceColors(surface, m_backgroundDark),
                                             size, within);
    }
  }
  for (const ViewLabel& label : labels) {
    if (label.text.isEmpty()) {
      continue;
    }
    if (!camera->IsOrthographic() &&
        !((label.at.XYZ() - camera->Eye().XYZ()).Dot(camera->Direction().XYZ()) > 0.0)) {
      continue; // behind the eye
    }
    simulate::PictureLabel made;
    made.text = label.text;
    made.at = placeOf(label.at);
    made.along = label.arrow ? made.at - placeOf(label.from) : QPointF();
    made.mark = label.mark;
    made.markColor = label.markColor;
    picture.labels.push_back(made);
  }
  picture.ratio = devicePixelRatioF();
  picture.font = simulate::pictureFont(font());
  picture.palette = palette();
  picture.corner = include.corner;
  picture.barScale = include.barSize / 100.0;
  picture.separateBar = include.separateBar;
  if (include.colorBar) {
    simulate::LegendLook look = legendLook(mesh, m_backgroundDark, *this);
    look.font = picture.font;
    look.vertical = include.vertical;
    look.ticks = simulate::scaleTicks(mesh); // one that stands gets its own where it is drawn
    picture.legend = look;
  }
  return picture;
}

} // namespace mitcad
