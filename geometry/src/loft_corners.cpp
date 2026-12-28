// SPDX-License-Identifier: MIT
#include "loft_corners.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <optional>
#include <stdexcept>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepGProp.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "loft_merge.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kPi = 3.14159265358979323846;

// A section turns a corner at a vertex where its direction changes by more
// than this (radians, one degree). Less is a join that is meant to be
// smooth: not a place to match sections at, though the vertex stays.
constexpr double kCorner = kPi / 180.0;

// What a half turn's difference between two corners costs, in lengths round
// the section: a corner is matched with one that turns alike before one that
// lies a little nearer.
constexpr double kTurnCost = 0.5;

// A closed section as it runs round: each vertex is where edge k starts.
struct Outline {
  std::vector<gp_Pnt> vertices;
  std::vector<double> turns; // the change of direction at each, with its sign about `normal`
  std::vector<std::size_t> corners;
  std::vector<gp_Pnt> samples;
  gp_Pnt centre;
  gp_Dir normal; // the section runs counter-clockwise about it
  double length = 0.0;
};

// The point and the direction of an edge, as its wire runs it, at the share
// `f` of its parameter's range.
std::pair<gp_Pnt, gp_Vec> along(const BRepAdaptor_Curve& curve, bool reversed, double f) {
  const double a = curve.FirstParameter();
  const double b = curve.LastParameter();
  gp_Pnt p;
  gp_Vec d;
  curve.D1(reversed ? b - (b - a) * f : a + (b - a) * f, p, d);
  if (reversed) {
    d.Reverse();
  }
  return {p, d};
}

// The section's outline, run the other way round when `turned`; nothing for
// one that goes round no area or has a degenerated edge.
std::optional<Outline> outline_of(const TopoDS_Wire& wire, bool turned) {
  Outline outline;
  std::vector<TopoDS_Edge> edges;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    if (BRep_Tool::Degenerated(it.Current())) {
      return std::nullopt;
    }
    edges.push_back(it.Current());
  }
  if (edges.empty()) {
    return std::nullopt;
  }
  if (turned) {
    std::reverse(edges.begin(), edges.end());
    for (TopoDS_Edge& edge : edges) {
      edge.Reverse();
    }
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(wire, props);
  outline.centre = props.CentreOfMass();
  outline.length = props.Mass();
  if (!(outline.length > 0.0)) {
    return std::nullopt;
  }
  constexpr int kSamples = 32;
  std::vector<gp_Vec> leaving;
  std::vector<gp_Vec> arriving;
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    const bool reversed = edge.Orientation() == TopAbs_REVERSED;
    outline.vertices.push_back(along(curve, reversed, 0.0).first);
    leaving.push_back(along(curve, reversed, 0.0).second);
    arriving.push_back(along(curve, reversed, 1.0).second);
    for (int k = 0; k < kSamples; ++k) {
      outline.samples.push_back(along(curve, reversed, static_cast<double>(k) / kSamples).first);
    }
  }
  gp_Vec area;
  const std::size_t count = outline.samples.size();
  for (std::size_t k = 0; k < count; ++k) {
    area += gp_Vec(outline.centre, outline.samples[k])
                .Crossed(gp_Vec(outline.centre, outline.samples[(k + 1) % count]));
  }
  if (!(area.Magnitude() > 1.0e-9 * outline.length * outline.length)) {
    return std::nullopt;
  }
  outline.normal = gp_Dir(area);
  const std::size_t n = edges.size();
  for (std::size_t k = 0; k < n; ++k) {
    const gp_Vec& before = arriving[(k + n - 1) % n];
    const gp_Vec& after = leaving[k];
    double turn = 0.0;
    if (before.Magnitude() > 1.0e-12 && after.Magnitude() > 1.0e-12) {
      turn = before.Angle(after);
      if (before.Crossed(after).Dot(gp_Vec(outline.normal)) < 0.0) {
        turn = -turn;
      }
    }
    outline.turns.push_back(turn);
    if (std::abs(turn) > kCorner) {
      outline.corners.push_back(k);
    }
  }
  return outline;
}

// Whether the section goes round its own centre.
bool round_its_centre(const Outline& outline) {
  const gp_Vec normal(outline.normal);
  double turn = 0.0;
  const std::size_t count = outline.samples.size();
  for (std::size_t k = 0; k < count; ++k) {
    const gp_Vec a(outline.centre, outline.samples[k]);
    const gp_Vec b(outline.centre, outline.samples[(k + 1) % count]);
    turn += std::atan2(a.Crossed(b).Dot(normal), a.Dot(b));
  }
  return std::abs(turn) > kPi;
}

// A vector in the plane of `here` laid on `before`: its plane turned onto
// that one's the shorter way, a half turn about the axis square to the way
// between the two sections.
gp_Vec laid_on(const gp_Vec& v, const Outline& here, const Outline& before) {
  const gp_Vec from(here.normal);
  const gp_Vec to(before.normal);
  gp_Vec axis = from.Crossed(to);
  if (axis.Magnitude() <= 1.0e-9) {
    if (from.Dot(to) > 0.0) {
      return v;
    }
    axis = gp_Vec(before.centre, here.centre).Crossed(to);
    if (axis.Magnitude() <= 1.0e-9) {
      axis = gp_Vec(gp_Ax2(gp::Origin(), before.normal).XDirection());
    }
  }
  return v.Rotated(gp_Ax1(gp::Origin(), gp_Dir(axis)), here.normal.Angle(before.normal));
}

// The corners of `here` that meet the vertices `chosen` of `before` (no more
// than `here` has corners), in the same order round it, for the least cost
// in all.
std::vector<std::size_t> meeting(const Outline& before, const std::vector<std::size_t>& chosen, const Outline& here) {
  const std::size_t m = chosen.size();
  const std::size_t n = here.corners.size();
  std::vector<gp_Vec> laid;
  for (const std::size_t corner : here.corners) {
    laid.push_back(laid_on(gp_Vec(here.centre, here.vertices[corner]), here, before) / here.length);
  }
  std::vector<std::vector<double>> costs(m, std::vector<double>(n));
  for (std::size_t a = 0; a < m; ++a) {
    const gp_Vec at = gp_Vec(before.centre, before.vertices[chosen[a]]) / before.length;
    for (std::size_t k = 0; k < n; ++k) {
      costs[a][k] = (at - laid[k]).Magnitude() +
                    kTurnCost * std::abs(before.turns[chosen[a]] - here.turns[here.corners[k]]) / kPi;
    }
  }
  // The first vertex meets corner s; the a-th one corner s + a + skipped,
  // `skipped` never falling from one to the next.
  constexpr double kNone = std::numeric_limits<double>::infinity();
  const std::size_t width = n - m + 1;
  double least = kNone;
  std::vector<std::size_t> best;
  for (std::size_t s = 0; s < n; ++s) {
    std::vector<double> sums(width, kNone);
    sums[0] = costs[0][s];
    std::vector<std::vector<std::size_t>> from(m, std::vector<std::size_t>(width, 0));
    for (std::size_t a = 1; a < m; ++a) {
      std::size_t low = 0;
      std::vector<double> next(width, kNone);
      for (std::size_t skipped = 0; skipped < width; ++skipped) {
        if (sums[skipped] < sums[low]) {
          low = skipped;
        }
        next[skipped] = sums[low] + costs[a][(s + a + skipped) % n];
        from[a][skipped] = low;
      }
      sums = std::move(next);
    }
    std::size_t skipped =
        static_cast<std::size_t>(std::distance(sums.begin(), std::min_element(sums.begin(), sums.end())));
    // Equal ones (a symmetric section) stay with the first, whatever the
    // last digits.
    if (!(sums[skipped] < least - 1.0e-9)) {
      continue;
    }
    least = sums[skipped];
    best.assign(m, 0);
    for (std::size_t a = m; a-- > 0;) {
      best[a] = here.corners[(s + a + skipped) % n];
      skipped = from[a][skipped];
    }
  }
  return best;
}

// The sections (as many edges each) from corresponding corners the same way
// round, of their own edges; nothing where they lie in no plane or their
// corners are not at the same places round them.
std::vector<TopoDS_Wire> edge_for_edge(const std::vector<SkinSection>& sections,
                                       const std::vector<std::size_t>& kept) {
  std::vector<TopoDS_Wire> wires;
  for (const std::size_t i : kept) {
    wires.push_back(TopoDS::Wire(sections[i].shape));
  }
  if (!align_closed_sections(wires, true)) {
    return {};
  }
  std::vector<std::size_t> corners;
  for (std::size_t k = 0; k < wires.size(); ++k) {
    const std::optional<Outline> outline = outline_of(wires[k], false);
    if (!outline || (k > 0 && outline->corners != corners)) {
      return {};
    }
    corners = outline->corners;
  }
  std::vector<TopoDS_Wire> all(sections.size());
  for (std::size_t k = 0; k < kept.size(); ++k) {
    all[kept[k]] = wires[k];
  }
  return all;
}

// The refusal where OCCT cannot match the sections and one has no corner:
// the first two neighbours it cannot match with each other.
[[noreturn]] void refuse(const std::vector<SkinSection>& sections, const std::vector<std::size_t>& kept,
                         const std::string& noun) {
  std::string which = "the " + noun + "s";
  for (std::size_t k = 1; k < kept.size(); ++k) {
    if (!kernel_matches({sections[kept[k - 1]], sections[kept[k]]})) {
      which = section_words(kept[k - 1], sections.size(), noun) + " and " +
              section_words(kept[k], sections.size(), noun);
      break;
    }
  }
  throw std::invalid_argument(which + " could not be matched with each other; add matching points to say which "
                                      "places on them meet, or choose " +
                              noun + "s of a more similar shape");
}

} // namespace

SectionPairing pair_at_corners(const std::vector<SkinSection>& sections, const std::string& noun) {
  SectionPairing pairing;
  std::vector<std::size_t> kept; // the sections that are not points
  for (std::size_t i = 0; i < sections.size(); ++i) {
    if (sections[i].point) {
      continue;
    }
    if (sections[i].shape.ShapeType() != TopAbs_WIRE || !BRep_Tool::IsClosed(sections[i].shape)) {
      return pairing;
    }
    kept.push_back(i);
  }
  if (kept.size() < 2) {
    return pairing;
  }
  const std::vector<bool> turned = turned_sections(sections);
  std::vector<Outline> outlines;
  for (const std::size_t i : kept) {
    std::optional<Outline> outline = outline_of(TopoDS::Wire(sections[i].shape), turned[i]);
    if (!outline) {
      return pairing;
    }
    outlines.push_back(std::move(*outline));
  }
  const bool beside = !std::all_of(outlines.begin(), outlines.end(), round_its_centre);
  const bool same_count = std::all_of(outlines.begin(), outlines.end(), [&](const Outline& outline) {
    return outline.vertices.size() == outlines.front().vertices.size();
  });
  std::size_t fewest = 0;
  for (std::size_t k = 1; k < outlines.size(); ++k) {
    if (outlines[k].corners.size() < outlines[fewest].corners.size()) {
      fewest = k;
    }
  }
  const bool corners = !outlines[fewest].corners.empty();
  if (!beside || !corners) {
    // OCCT's matching: vertex to vertex for as many edges each with corners,
    // which always gives a pairing; else from the centres.
    if ((same_count && corners) || kernel_matches(sections)) {
      return pairing;
    }
    if (!corners) {
      refuse(sections, kept, noun);
    }
  }
  if (same_count) {
    pairing.wires = edge_for_edge(sections, kept);
    if (!pairing.wires.empty()) {
      return pairing;
    }
  }
  // From the section with the fewest corners to its neighbours, and on.
  std::vector<std::vector<std::size_t>> chosen(outlines.size());
  chosen[fewest] = outlines[fewest].corners;
  for (std::size_t k = fewest + 1; k < outlines.size(); ++k) {
    chosen[k] = meeting(outlines[k - 1], chosen[k - 1], outlines[k]);
  }
  for (std::size_t k = fewest; k-- > 0;) {
    chosen[k] = meeting(outlines[k + 1], chosen[k + 1], outlines[k]);
  }
  std::vector<std::size_t> order(chosen.front().size());
  for (std::size_t a = 0; a < order.size(); ++a) {
    order[a] = a;
  }
  std::sort(order.begin(), order.end(),
            [&](std::size_t a, std::size_t b) { return chosen.front()[a] < chosen.front()[b]; });
  for (const std::size_t a : order) {
    std::vector<gp_Pnt> points(sections.size());
    for (std::size_t i = 0; i < sections.size(); ++i) {
      if (sections[i].point) {
        points[i] = BRep_Tool::Pnt(TopoDS::Vertex(sections[i].shape));
      }
    }
    for (std::size_t k = 0; k < kept.size(); ++k) {
      points[kept[k]] = outlines[k].vertices[chosen[k][a]];
    }
    pairing.corners.push_back(std::move(points));
  }
  return pairing;
}

} // namespace mitcad::geometry::detail
