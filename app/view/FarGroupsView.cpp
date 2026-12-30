// SPDX-License-Identifier: MIT
// Parts absurdly far from the rest in the 3D view (mitcad#7093,
// view/FarGroups.hpp): what is shown in groups that no view can show
// together (the model's rule, mitcad_model::far_groups), the one a fit of
// everything frames, the turntables turn about (mitcad#7100) and pictures of
// the design frame (mitcad#7847), and the place the view's layers are drawn
// about.
//
// The layers' place: OCCT hands the renderer single precision places, and
// 26 000 km from the origin their steps are 2 m, so a part there is drawn
// beside where it is. OCCT's layers take an origin of their own for that
// (Graphic3d_ZLayerSettings::SetOrigin), which it takes off every place in
// double precision first. While the view looks at a far group, every layer
// has that group's middle as its origin (every one: the body stencil draws
// one layer's faces while another is drawn); else the design's, as always.
// Load OCCT's OpenGL declarations before OcctViewer pulls in Qt's on macOS.
#include "BodyStencil.hpp"

#include <algorithm>
#include <cstddef>
#include <optional>
#include <unordered_set>
#include <vector>

#include <BRepBndLib.hxx>
#include <Graphic3d_Structure.hxx>
#include <Graphic3d_ZLayerSettings.hxx>
#include <NCollection_Map.hxx>
#include <NCollection_Sequence.hxx>
#include <QDebug>
#include <QtLogging>
#include <gp.hxx>

#include "../LayoutGrid.hpp"
#include "../OcctViewer.hpp"
#include "FarGroups.hpp"
#include "ShownBoxes.hpp"
#include "SketchEntityBatch.hpp"

namespace mitcad {

std::vector<Bnd_Box> OcctViewer::shownGroups() const {
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    return {};
  }
  const QSize pixels = viewPixelSize();
  const double longer = std::max(pixels.width(), pixels.height());
  // The bodies first, from their presentations' bounds: in nearly every
  // design they are one group, and nothing more is looked at.
  ShownBoxes shown;
  std::unordered_set<const Graphic3d_Structure*> seen;
  for (const auto& [key, entry] : m_bodies) {
    (void)key;
    if (entry.object.IsNull()) {
      continue;
    }
    Bnd_Box box;
    for (const occ::handle<PrsMgr_Presentation>& presentation : entry.object->Presentations()) {
      if (!presentation.IsNull()) {
        seen.insert(presentation.get());
        box.Add(presentation->MinMaxValues());
      }
    }
    if (box.IsVoid()) {
      BRepBndLib::Add(entry.object->Shape().Moved(entry.placement), box);
    }
    shown.add(box, 1);
  }
  std::vector<Bnd_Box> groups = shown.groups(longer);
  if (groups.size() < 2) {
    return {};
  }
  // Bodies far apart. What else is shown may be seen in a view of
  // everything (a sketch reaching from one to the other), and then they
  // are one group with it. The Layout Grid follows the view and counts as
  // little as in a fit; a batch of sketch entities counts by its members,
  // which may belong to components far apart.
  if (!m_grid.IsNull()) {
    for (const occ::handle<PrsMgr_Presentation>& presentation : m_grid->Presentations()) {
      seen.insert(presentation.get());
    }
  }
  if (m_sketchBatches) {
    m_sketchBatches->update();
    std::vector<Bnd_Box> members;
    m_sketchBatches->memberBoxes(members, seen);
    for (const Bnd_Box& box : members) {
      shown.add(box, 0);
    }
  }
  NCollection_Map<occ::handle<Graphic3d_Structure>> displayed;
  m_view->View()->DisplayedStructures(displayed);
  for (NCollection_Map<occ::handle<Graphic3d_Structure>>::Iterator it(displayed); it.More(); it.Next()) {
    const occ::handle<Graphic3d_Structure>& structure = it.Key();
    if (structure.IsNull() || seen.count(structure.get()) != 0 || !structure->IsVisible() ||
        structure->IsInfinite() || !structure->TransformPersistence().IsNull()) {
      continue;
    }
    shown.add(structure->MinMaxValues(true), 0);
  }
  groups = shown.groups(longer);
  if (groups.size() < 2) {
    return {};
  }
  return groups;
}

std::optional<Bnd_Box> OcctViewer::groupToFrame(const Graphic3d_Camera& whole) const {
  const std::vector<Bnd_Box> groups = shownGroups();
  if (groups.size() < 2) {
    return std::nullopt;
  }
  // As this camera draws it: looking exactly along the line to the far
  // parts, a view of everything shows both.
  const double drawn = drawnBox(whole, groups.front(), viewPixelSize().height()).pixels;
  if (drawn >= kVisibleGroupPixels) {
    return std::nullopt;
  }
  qDebug().noquote() << QStringLiteral("View: the fit leaves out %1 group(s) far away, the rest would be %2 px")
                            .arg(groups.size() - 1)
                            .arg(drawn, 0, 'g', 3);
  return groups.front();
}

// Not groupToFrame: looking exactly along the line to the far parts, a view
// of everything shows both groups, but no longer once the camera turns.
Bnd_Box OcctViewer::framedBodiesBox(bool* leavesOut) const {
  if (leavesOut != nullptr) {
    *leavesOut = false;
  }
  const std::vector<Bnd_Box> groups = shownGroups();
  if (groups.size() >= 2) {
    const Bnd_Box box = bodiesBox(&groups.front());
    if (!box.IsVoid()) {
      if (leavesOut != nullptr) {
        *leavesOut = true;
      }
      return box;
    }
  }
  return bodiesBox();
}

void OcctViewer::updateViewGroups() {
  m_viewGroupsStale = false;
  m_viewGroups = shownGroups();
  if (const auto own = occ::handle<BodyStencilView>::DownCast(m_view->View()); !own.IsNull()) {
    own->setGroups(m_viewGroups);
  }
}

const std::vector<Bnd_Box>& OcctViewer::viewGroups() {
  if (m_viewGroupsStale) {
    updateViewGroups();
  }
  return m_viewGroups;
}

bool OcctViewer::followViewGroup() {
  const std::vector<Bnd_Box>& groups = viewGroups();
  gp_XYZ origin(0.0, 0.0, 0.0);
  if (groups.size() >= 2) {
    origin = farOrigin(cornersOf(groups[groupLookedAt(*m_view->Camera(), groups)]));
  }
  if (origin.IsEqual(m_layerOrigin, gp::Resolution())) {
    return false;
  }
  m_layerOrigin = origin;
  NCollection_Sequence<int> layers;
  m_viewer->GetAllZLayers(layers);
  for (int i = 1; i <= layers.Length(); ++i) {
    Graphic3d_ZLayerSettings settings = m_viewer->ZLayerSettings(layers.Value(i));
    settings.SetOrigin(origin);
    m_viewer->SetZLayerSettings(layers.Value(i), settings);
  }
  m_view->Invalidate();
  qDebug().noquote() << QStringLiteral("View: drawn about %1")
                            .arg(origin.Modulus() > 0.0 ? QStringLiteral("a group far away")
                                                        : QStringLiteral("the origin"));
  return true;
}

} // namespace mitcad
