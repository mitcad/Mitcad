// SPDX-License-Identifier: MIT
// A dense sketch set aside (mitcad#6402, app/command-notes/dense-sketch-picks.md):
// its entities, its regions and the regions' highlights, taken off the view
// as a command that used them ends, are kept as they were drawn and shown
// again as the next edit opens. A drawing's 56 338 entities were removed one
// by one at every OK and Cancel (0.4 s) and made anew, with its 458 regions,
// at every edit (2 s), though nothing of them had changed.
#include "OcctViewer.hpp"

#include <algorithm>
#include <cstddef>
#include <memory>
#include <set>
#include <utility>
#include <vector>

#include <QtLogging>

#include "view/DenseSketch.hpp"
#include "view/SketchDashLines.hpp"

namespace mitcad {

namespace {

// How many changes of the bodies they wait, as the bodies set aside do.
constexpr std::uint64_t kAsideChanges = 8;

} // namespace

// ---------------------------------------------------------------------------
// The entities

bool OcctViewer::setSketchEntitiesAside(std::set<QString>& sketches) {
  if (m_sketchEntities.size() < denseLeast(kDenseEntities) || !m_sketchBatches ||
      m_sketchEntities.size() != m_sketchEntityKeys.size()) {
    return false;
  }
  dropSketchEntitiesAside(QLatin1String("others set aside"));
  // They stay in the context, which goes through none of them once their
  // picks are off; their batches, which draw them, are erased. A command that
  // took neither curves nor points has them off already.
  if (!m_entityPicks || m_entityPicks->curves || m_entityPicks->points) {
    m_context->ClearDetected(false); // one hovered
    for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
      m_context->Deactivate(object);
    }
  }
  m_entityPicksUnsettled = false;
  auto aside = std::make_unique<SketchEntitiesAside>();
  aside->dashPeriod = m_sketchDashPeriod;
  aside->change = m_bodyChanges;
  aside->infos.reserve(m_sketchEntities.size());
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    // Nothing that goes through what the view shows finds them.
    if (auto info = m_pickInfo.extract(object.get()); !info.empty()) {
      const QString& sketch = info.mapped().item.owner; // they come sketch by sketch
      if (aside->infos.empty() || aside->infos.back().mapped().item.owner != sketch) {
        sketches.insert(sketch);
      }
      aside->infos.push_back(std::move(info));
    }
  }
  for (const auto& [object, halo] : m_sketchEntityHalos) {
    (void)object;
    m_context->Erase(halo, false);
  }
  m_sketchBatches->setShown(false);
  aside->batches = std::exchange(m_sketchBatches, std::make_unique<SketchEntityBatches>(m_context));
  aside->keys.swap(m_sketchEntityKeys);
  aside->entries.swap(m_sketchEntityEntries);
  aside->objects.swap(m_sketchEntities);
  aside->ownPriority.swap(m_sketchOwnPriority);
  aside->ownPriorityKnown = std::exchange(m_sketchOwnPriorityKnown, false);
  aside->looks.swap(m_sketchEntityLooks);
  aside->halos.swap(m_sketchEntityHalos);
  aside->through.swap(m_sketchEntityThrough);
  aside->throughStyles.swap(m_sketchThroughStyles);
  // For the UI tests, as the bodies' line.
  qDebug().noquote() << QStringLiteral("View sketch entities set aside: %1")
                            .arg(static_cast<qulonglong>(aside->objects.size()));
  m_sketchEntitiesAside = std::move(aside);
  return true;
}

bool OcctViewer::takeSketchEntitiesBack(const std::vector<SketchEntityDisplay>& entities,
                                        std::set<QString>& sketches) {
  if (!m_sketchEntitiesAside || entities.empty()) {
    return false;
  }
  if (!m_sketchEntities.empty()) {
    // Beside others shown meanwhile: made anew.
    dropSketchEntitiesAside(QLatin1String("others shown"));
    return false;
  }
  SketchEntitiesAside& aside = *m_sketchEntitiesAside;
  const auto swapLists = [this, &aside] {
    aside.keys.swap(m_sketchEntityKeys);
    aside.entries.swap(m_sketchEntityEntries);
    aside.objects.swap(m_sketchEntities);
  };
  swapLists();
  if (!sameSketchEntities(entities)) {
    swapLists();
    dropSketchEntitiesAside(QLatin1String("other entities"));
    return false;
  }
  aside.ownPriority.swap(m_sketchOwnPriority);
  m_sketchOwnPriorityKnown = aside.ownPriorityKnown;
  aside.looks.swap(m_sketchEntityLooks);
  aside.halos.swap(m_sketchEntityHalos);
  aside.through.swap(m_sketchEntityThrough);
  aside.throughStyles.swap(m_sketchThroughStyles);
  m_pickInfo.reserve(m_pickInfo.size() + aside.infos.size());
  const QString* last = nullptr;
  for (auto& info : aside.infos) {
    const auto entered = m_pickInfo.insert(std::move(info));
    const QString& sketch = entered.position->second.item.owner;
    if (last == nullptr || *last != sketch) {
      sketches.insert(sketch);
      last = &sketch; // the map's entries stay where they are
    }
  }
  m_sketchBatches->removeAll(); // it draws none
  m_sketchBatches = std::move(aside.batches);
  m_sketchBatches->setShown(true);
  for (const auto& [object, halo] : m_sketchEntityHalos) {
    (void)object;
    m_context->Display(halo, AIS_WireFrame, -1, false);
  }
  // Their picks are off, as they were set aside: given before the next frame
  // or pick (settleEntityPicks), unless the command that shows them sets a
  // filter without curves and points first, as an edit of its profiles does.
  m_entityPicks = EntityPicks{false, false, devicePixelRatioF()};
  m_entityPicksUnsettled = true;
  // Their dashes at the zoom of now (updateSketchDashes went over the shown
  // ones only).
  if (aside.dashPeriod < m_sketchDashPeriod || aside.dashPeriod > m_sketchDashPeriod) {
    const auto relay = [this](const occ::handle<AIS_Shape>& object, bool own) {
      const occ::handle<SketchDashLines> dashed = occ::handle<SketchDashLines>::DownCast(object);
      if (dashed.IsNull() || !dashed->setPeriod(m_sketchDashPeriod)) {
        return;
      }
      if (own) {
        m_context->Redisplay(dashed, false);
      }
      dashed->redraw();
    };
    for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
      relay(object, false);
    }
    for (const auto& [object, through] : m_sketchEntityThrough) {
      (void)object;
      relay(through, false);
    }
    for (const auto& [object, halo] : m_sketchEntityHalos) {
      (void)object;
      relay(halo, true);
    }
    for (auto& [object, style] : m_sketchThroughStyles) {
      (void)object;
      if (style.image == nullptr) {
        style.period = m_sketchDashPeriod;
      }
    }
  }
  qDebug().noquote() << QStringLiteral("View sketch entities shown again as set aside: %1")
                            .arg(static_cast<qulonglong>(m_sketchEntities.size()));
  m_sketchEntitiesAside.reset();
  return true;
}

void OcctViewer::dropSketchEntitiesAside(QLatin1String cause) {
  if (!m_sketchEntitiesAside) {
    return;
  }
  const std::unique_ptr<SketchEntitiesAside> aside = std::exchange(m_sketchEntitiesAside, nullptr);
  qDebug().noquote() << QStringLiteral("View sketch entities set aside dropped: %1 (%2)")
                            .arg(static_cast<qulonglong>(aside->objects.size()))
                            .arg(cause);
  aside->batches->removeAll();
  for (const auto& [object, halo] : aside->halos) {
    (void)object;
    m_context->Remove(halo, false);
  }
  // Nothing draws or picks them: taken out of the context in slices.
  m_sketchObjectsLeaving.insert(m_sketchObjectsLeaving.end(), aside->objects.begin(), aside->objects.end());
  startRelease();
}

void OcctViewer::settleEntityPicks() {
  if (!m_entityPicksUnsettled || m_context.IsNull()) {
    return;
  }
  m_entityPicksUnsettled = false;
  const SelectFilter kinds = activeKinds();
  const EntityPicks wanted{kinds.testFlag(SelectKind::SketchCurve), kinds.testFlag(SelectKind::SketchPoint),
                           devicePixelRatioF()};
  if (!m_entityPicks || !(*m_entityPicks == wanted)) {
    activateAllPicking();
  }
}

// ---------------------------------------------------------------------------
// The regions

bool OcctViewer::setProfilesAside(std::map<ProfileKey, occ::handle<AIS_Shape>>& gone) {
  if (gone.size() < denseLeast(kDenseRegions) || !m_profiles.empty()) {
    return false;
  }
  if (std::any_of(gone.begin(), gone.end(), [this](const auto& entry) { return drawnInactive(entry.second); })) {
    return false; // pale: made anew in the look of the time
  }
  dropProfilesAside();
  m_profilesAside.look = m_profileFillLook;
  m_profilesAside.change = m_bodyChanges;
  for (const auto& [key, profile] : gone) {
    if (m_unfilledProfiles.erase(profile.get()) > 0) {
      m_profilesAside.unfilled.insert(key);
    }
    m_pickInfo.erase(profile.get());
    m_context->Erase(profile, false);
  }
  m_profilesAside.drawn = std::move(gone);
  gone.clear();
  return true;
}

occ::handle<AIS_Shape> OcctViewer::takeProfileBack(const ProfileKey& key, const TopoDS_Shape& face) {
  const auto found = m_profilesAside.drawn.find(key);
  if (found == m_profilesAside.drawn.end() || m_profilesAside.look != m_profileFillLook ||
      !found->second->Shape().IsEqual(face)) {
    return {};
  }
  const occ::handle<AIS_Shape> profile = found->second;
  m_profilesAside.drawn.erase(found);
  if (m_profilesAside.unfilled.erase(key) > 0) {
    m_unfilledProfiles.insert(profile.get()); // as it is drawn; setProfiles gives what it is now
  }
  return profile;
}

void OcctViewer::dropProfilesAside() {
  for (const auto& [key, profile] : m_profilesAside.drawn) {
    (void)key;
    m_context->Remove(profile, false);
  }
  m_profilesAside.drawn.clear();
  m_profilesAside.unfilled.clear();
}

// ---------------------------------------------------------------------------
// The regions' highlights

void OcctViewer::setRegionHighlightsAside() {
  // The input that took the profiles ended: the highlights noted are still
  // drawn, and erased, not removed, as the next list leaves them out
  // (removeHighlight).
  if (m_regionHighlights.size() >= denseLeast(kDenseRegions)) {
    dropRegionHighlightsAside();
    m_regionHighlightsAside.change = m_bodyChanges;
    m_regionHighlightsAside.look = m_regionHighlights.look();
    for (std::size_t at = 0; at < m_regionHighlights.size(); ++at) {
      const RegionHighlight& region = m_regionHighlights.highlight(at);
      m_regionHighlightsAside.byItem.emplace(regionKey(region.item),
                                             RegionAside{region, m_regionHighlights.drawn(at), false});
      m_regionHighlightsAside.objects.insert(m_regionHighlights.drawn(at).get());
    }
  }
  m_regionHighlights.clear();
}

QString OcctViewer::regionKey(const SelectionItem& item) {
  return QStringLiteral("%1|%2@%3").arg(item.owner, item.name, item.occurrence);
}

void OcctViewer::removeHighlight(const occ::handle<AIS_Shape>& highlight) {
  if (m_regionHighlightsAside.objects.count(highlight.get()) == 0) {
    remove(highlight);
    return;
  }
  m_pickInfo.erase(highlight.get());
  m_context->Erase(highlight, false);
  for (auto& [key, region] : m_regionHighlightsAside.byItem) {
    (void)key;
    if (region.drawn == highlight) {
      region.erased = true;
      break;
    }
  }
}

occ::handle<AIS_Shape> OcctViewer::takeRegionHighlightBack(const RegionHighlight& wanted) {
  const auto found = m_regionHighlightsAside.byItem.find(regionKey(wanted.item));
  if (found == m_regionHighlightsAside.byItem.end() || !found->second.erased ||
      !(m_regionHighlightsAside.look == regionHighlightLook()) || !found->second.region.sameDrawing(wanted)) {
    return {};
  }
  const occ::handle<AIS_Shape> drawn = found->second.drawn;
  m_regionHighlightsAside.objects.erase(drawn.get());
  m_regionHighlightsAside.byItem.erase(found);
  return drawn;
}

void OcctViewer::dropRegionHighlightsAside() {
  for (const auto& [key, region] : m_regionHighlightsAside.byItem) {
    (void)key;
    if (region.erased) {
      m_context->Remove(region.drawn, false);
    }
  }
  m_regionHighlightsAside.byItem.clear();
  m_regionHighlightsAside.objects.clear();
}

void OcctViewer::forgetSketchesAside() {
  if (m_context.IsNull()) {
    return;
  }
  dropSketchEntitiesAside(QLatin1String("another design"));
  dropProfilesAside();
  dropRegionHighlightsAside();
}

void OcctViewer::trimSketchesAside() {
  const auto old = [this](std::uint64_t change) { return m_bodyChanges - change > kAsideChanges; };
  if (m_sketchEntitiesAside && old(m_sketchEntitiesAside->change)) {
    dropSketchEntitiesAside(QLatin1String("not shown again"));
  }
  if (!m_profilesAside.drawn.empty() && old(m_profilesAside.change)) {
    dropProfilesAside();
  }
  if (!m_regionHighlightsAside.byItem.empty() && old(m_regionHighlightsAside.change)) {
    dropRegionHighlightsAside();
  }
}

} // namespace mitcad
