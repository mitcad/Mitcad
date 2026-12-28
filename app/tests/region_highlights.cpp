// SPDX-License-Identifier: MIT
// The picked regions' highlights that stay as they are drawn
// (view/RegionHighlights.hpp, mitcad#6402), counted: a list given anew after
// each preview, or drawn again for a body changed under a face picked beside
// the regions, drew a dense sketch's 271 regions each time. Those that are the
// same are drawn once; a region, a colour or the view's look that changed is
// drawn again, with all that lie after it in their layer.
#include "UnitTests.hpp"
#include "view/RegionHighlights.hpp"

#include <array>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <QColor>
#include <QString>
#include <TopoDS_Shape.hxx>
#include <gp_Pln.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "region_highlights.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::RegionHighlight;
using mitcad::RegionHighlightLook;
using mitcad::RegionHighlights;

constexpr std::size_t kRegions = 271;

TopoDS_Shape newFace() { return BRepBuilderAPI_MakeFace(gp_Pln(), 0.0, 1.0, 0.0, 1.0).Shape(); }

std::vector<RegionHighlight> sketchRegions() {
  std::vector<RegionHighlight> regions;
  for (std::size_t at = 0; at < kRegions; ++at) {
    RegionHighlight region;
    region.item.kind = mitcad::SelectKind::Profile;
    region.item.owner = QStringLiteral("F1");
    region.item.name = QStringLiteral("r%1").arg(at);
    region.shape = newFace();
    region.line = QColor(QStringLiteral("#1f7aff"));
    region.fill = region.line;
    regions.push_back(region);
  }
  return regions;
}

RegionHighlightLook offered() {
  RegionHighlightLook look;
  look.profilesFirst = true;
  look.reflectance = 0.8;
  look.boundaryWidth = 2.0;
  return look;
}

// The view's part: what stays is not drawn, the rest is, in the list's
// order. A drawing is the number of the draw that made it.
struct View {
  RegionHighlights<int> kept;
  std::vector<int> layer; // the drawings in their layer, in order
  int draws = 0;

  // How many regions were drawn for `next`.
  int show(const std::vector<RegionHighlight>& next, const RegionHighlightLook& look, bool keep = true) {
    const int before = draws;
    const std::size_t same = keep ? kept.same(next, look, layer.size()) : 0;
    kept.keepFirst(same);
    layer.resize(same);
    for (std::size_t at = same; at < next.size(); ++at) {
      layer.push_back(++draws);
      if (look.profilesFirst) {
        kept.add(next[at], look, draws);
      }
    }
    return draws - before;
  }
};

constexpr int kAll = static_cast<int>(kRegions);

void sameListDrawnOnce() {
  View view;
  const std::vector<RegionHighlight> regions = sketchRegions();
  CHECK(view.show(regions, offered()) == kAll);
  const std::vector<int> order = view.layer;
  // Ten previews accepted, and the body under them changed each time.
  for (int preview = 0; preview < 10; ++preview) {
    CHECK(view.show(regions, offered()) == 0);
  }
  CHECK(view.layer == order);
  CHECK(view.kept.size() == kRegions);
  CHECK(view.kept.drawn(7) == order[7]);
  // Where a click hit one is not part of its drawing.
  std::vector<RegionHighlight> clicked = regions;
  clicked[5].item.at = std::array<double, 3>{1.0, 2.0, 3.0};
  CHECK(view.show(clicked, offered()) == 0);
}

void changedOnesDrawnAgain() {
  const std::vector<RegionHighlight> regions = sketchRegions();
  // One picked more, after the others: that one.
  View view;
  std::vector<RegionHighlight> fewer(regions.begin(), regions.end() - 1);
  CHECK(view.show(fewer, offered()) == kAll - 1);
  CHECK(view.show(regions, offered()) == 1);
  // One taken out: those after it, so that their order stays the list's.
  std::vector<RegionHighlight> without = regions;
  without.erase(without.begin() + 200);
  CHECK(view.show(without, offered()) == kAll - 1 - 200);
  CHECK(view.layer.size() == kRegions - 1);
  // Another geometry, colour, fill or pickability of the first: all.
  const auto redraws = [&regions](void (*change)(RegionHighlight&)) {
    View shown;
    shown.show(regions, offered());
    std::vector<RegionHighlight> next = regions;
    change(next.front());
    return shown.show(next, offered());
  };
  CHECK(redraws([](RegionHighlight& region) { region.shape = newFace(); }) == kAll);
  CHECK(redraws([](RegionHighlight& region) { region.line = QColor(Qt::red); }) == kAll);
  CHECK(redraws([](RegionHighlight& region) { region.fill = QColor(Qt::red); }) == kAll);
  CHECK(redraws([](RegionHighlight& region) { region.pickable = false; }) == kAll);
  CHECK(redraws([](RegionHighlight& region) { region.item.occurrence = QStringLiteral("O1"); }) == kAll);
  CHECK(redraws([](RegionHighlight& region) { region.plain = false; }) == kAll);
}

void viewsLookDrawsAll() {
  const std::vector<RegionHighlight> regions = sketchRegions();
  View view;
  view.show(regions, offered());
  RegionHighlightLook wider = offered();
  wider.boundaryWidth = 3.0;
  CHECK(view.show(regions, wider) == kAll);
  RegionHighlightLook dimmer = wider;
  dimmer.reflectance = 0.5;
  CHECK(view.show(regions, dimmer) == kAll);
  CHECK(view.show(regions, dimmer) == 0);
  // What the view asks for itself (its lights, widths or section changed).
  CHECK(view.show(regions, dimmer, false) == kAll);
  CHECK(view.show(regions, dimmer) == 0);
  // Without an input that takes profiles none is kept, nor after it.
  RegionHighlightLook idle = dimmer;
  idle.profilesFirst = false;
  CHECK(view.show(regions, idle) == kAll);
  CHECK(view.show(regions, idle) == kAll);
  CHECK(view.show(regions, dimmer) == kAll);
  // Highlights in the layer that were not noted: all.
  view.kept.clear();
  CHECK(view.show(regions, dimmer) == kAll);
}

} // namespace

int regionHighlightsTests() {
  failures = 0;
  sameListDrawnOnce();
  changedOnesDrawnAgain();
  viewsLookDrawsAll();
  return failures;
}

MITCAD_UNIT_TEST(regionHighlightsTests);
