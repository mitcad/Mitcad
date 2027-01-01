// SPDX-License-Identifier: MIT
// A library component's preview (mitcad#5612): OcctViewer::libraryPreview,
// what Publish to Library takes "With an image of the view as its preview".
// It was the view's own frame, with the orientation cube cut at its edge,
// the origin's arrows, the grid and a design's construction planes around a
// small model; now the bodies alone, fitted in a square from the view's
// direction, on a transparent background (snapshot(), which leaves out the
// cube and the drawings over the view). Everything else the view shows is
// hidden from the view for the picture (its view affinity, so that neither
// its display nor its picking changes) and shown again after it: what the
// picture keeps is listed, not what it leaves out, so that no overlay is
// missed (a sketch profile's faint copy through the bodies was).
#include <algorithm>
#include <unordered_set>
#include <vector>

#include <QImage>
#include <QString>
#include <QtLogging>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_Structure.hxx>
#include <Graphic3d_ViewAffinity.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>

#include "../OcctViewer.hpp"

namespace mitcad {

QImage OcctViewer::libraryPreview() {
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    return QImage();
  }
  const WithoutShadingEffects bare(*this); // the part alone (mitcad#8209)
  settleCamera(); // a glide or a pending fit made first: the view's direction as it shows
  // Without components absurdly far from the rest, as Fit (mitcad#7847).
  const Bnd_Box box = framedBodiesBox();
  if (box.IsVoid()) {
    qInfo().noquote() << QStringLiteral("Library preview: no body shown");
    return QImage();
  }
  const QSize size(kLibraryPreviewSide, kLibraryPreviewSide);
  // The view's direction and projection, its camera fitted to the bodies in
  // the square picture.
  const occ::handle<Graphic3d_Camera> fitted = new Graphic3d_Camera();
  fitted->Copy(m_view->Camera());
  fitted->SetAspect(1.0);
  if (!m_view->FitMinMax(fitted, box, 0.1, 10.0 * Precision::Confusion())) {
    qInfo().noquote() << QStringLiteral("Library preview: the bodies cannot be fitted");
    return QImage();
  }
  // What the picture keeps: the shown bodies with their edges (their own
  // objects or their instanced copies' sets), what is drawn on them (section
  // caps and hatches, cosmetic threads, decals) and the passes their edges
  // are drawn with; the orientation cube is snapshot()'s to leave out.
  std::unordered_set<const AIS_InteractiveObject*> kept;
  const auto keep = [&kept](const occ::handle<AIS_InteractiveObject>& object) {
    if (!object.IsNull()) {
      kept.insert(object.get());
    }
  };
  for (const auto& [key, entry] : m_bodies) {
    const bool preview = entry.style == BodyDisplay::Style::New || entry.style == BodyDisplay::Style::Tool ||
                         entry.style == BodyDisplay::Style::CutTool;
    if (!preview) {
      keep(entry.object);
      keep(entry.hiddenEdges);
      keep(entry.visibleEdges);
    }
  }
  for (const auto& [key, set] : m_instanceSets) {
    keep(set.body);
    keep(set.hiddenEdges);
    keep(set.visibleEdges);
    keep(set.bodySet);
    keep(set.hiddenSet);
    keep(set.visibleSet);
  }
  for (const occ::handle<AIS_Shape>& object : m_sectionCaps) {
    keep(object);
  }
  for (const occ::handle<AIS_Shape>& object : m_sectionHatches) {
    keep(object);
  }
  for (const occ::handle<AIS_InteractiveObject>& object : m_decalObjects) {
    keep(object);
  }
  keep(m_threads);
  keep(m_wholeThreads);
  keep(m_bodyStencilFinisher);
  keep(m_highlightStencilFinisher);
  keep(m_orientationCube);
  // Everything else the view shows, out of the picture: hidden in this view
  // while it is taken (the grid, the origin and construction geometry, the
  // sketches with their profiles' fills and the faint copies of both drawn
  // through the bodies, highlights, hover marks, a command's preview, and
  // whatever overlay comes later). An object hidden from the view already
  // stays hidden.
  const int viewId = m_view->View()->Identification();
  std::vector<occ::handle<AIS_InteractiveObject>> hidden;
  NCollection_List<occ::handle<AIS_InteractiveObject>> shown;
  m_context->DisplayedObjects(shown);
  for (const occ::handle<AIS_InteractiveObject>& object : shown) {
    if (object.IsNull() || kept.count(object.get()) != 0 || !object->ViewAffinity()->IsVisible(viewId)) {
      continue;
    }
    m_context->SetViewAffinity(object, m_view, false);
    hidden.push_back(object);
  }
  // The shadows the view draws as structures of its own (a selection's, a
  // browser row's hover, a hovered face's reveal) likewise.
  std::vector<occ::handle<Graphic3d_Structure>> erased;
  const auto erase = [&erased](const auto& structures) {
    for (const occ::handle<Graphic3d_Structure>& structure : structures) {
      if (!structure.IsNull() && structure->IsDisplayed()) {
        structure->Erase();
        erased.push_back(structure);
      }
    }
  };
  erase(m_selectionShadows);
  erase(m_browserHoverShadows);
  erase(m_hoverRevealShadows);
  erase(std::vector<occ::handle<Graphic3d_Structure>>{m_browserDatumStructure});
  // The view's camera object stays (its owners keep the handle): its values
  // are swapped for the fitted ones and back, as snapshotFrom does.
  const occ::handle<Graphic3d_Camera> own = new Graphic3d_Camera(m_view->Camera());
  m_view->Camera()->Copy(fitted);
  followViewGroup(); // drawn about the bodies it frames, wherever the view looks (mitcad#7847)
  QImage image = snapshot(size, true, false);
  m_view->Camera()->Copy(own);
  followViewGroup();
  for (const occ::handle<AIS_InteractiveObject>& object : hidden) {
    m_context->SetViewAffinity(object, m_view, true);
  }
  for (const occ::handle<Graphic3d_Structure>& structure : erased) {
    structure->Display();
  }
  m_view->Invalidate();
  update();
  if (image.isNull()) {
    qInfo().noquote() << QStringLiteral("Library preview: the view cannot render one");
    return image;
  }
  // Where the picture is not transparent: the bodies, inside its margin
  // when the overlays are left out (UI tests, mitcad#5612).
  int left = image.width();
  int top = image.height();
  int right = -1;
  int bottom = -1;
  for (int y = 0; y < image.height(); ++y) {
    const auto* row = reinterpret_cast<const QRgb*>(image.constScanLine(y));
    for (int x = 0; x < image.width(); ++x) {
      if (qAlpha(row[x]) > 0) {
        left = std::min(left, x);
        right = std::max(right, x);
        top = std::min(top, y);
        bottom = std::max(bottom, y);
      }
    }
  }
  const QString drawn = right < 0 ? QStringLiteral("nothing drawn")
                                  : QStringLiteral("the bodies at %1,%2 to %3,%4")
                                        .arg(left)
                                        .arg(top)
                                        .arg(right)
                                        .arg(bottom);
  qInfo().noquote() << QStringLiteral("Library preview %1 x %2: %3 (%4 overlays left out)")
                           .arg(image.width())
                           .arg(image.height())
                           .arg(drawn)
                           .arg(static_cast<int>(hidden.size()));
  return image;
}

} // namespace mitcad
