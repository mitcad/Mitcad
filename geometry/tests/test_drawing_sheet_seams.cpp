// SPDX-License-Identifier: MIT
// Drawing views of a sheet metal L whose cut crosses both tangent lines of
// its bend at a slant (mitcad#5431, GitHub #1724): the edges across the
// thickness where the cut's wall crosses a tangent line are tangent edges,
// left out with Tangent Edges off and drawn as tangent edges with it on; the
// cut's own corners stay sharp edges.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <map>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/drawing.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/sheet.hpp"
#include "mitcad/geometry/sheet_trim.hpp"
#include "bundled_test.hpp"

namespace {
using namespace mitcad::geometry;

// The L of test_sheet_bend.cpp: t = 2, inside radius 3, neutral radius 3.6
// (K 0.3); the base panel's chart x = -30..0 (the base at x = -30..0, z =
// -2..0), the bend's 0..kBA (about y, its centre at x 0, z 3), the
// flange's kBA..kBA + 15 (the flange at x = 3..5, z = 3..18); a chart's y is
// 20 - the body's y.
constexpr double kBA = 1.8 * test::kPi;

MaterialRegion polygon(const std::vector<gp_Pnt2d>& corners, const std::string& feature) {
  MaterialRegion result;
  MaterialLoop loop;
  for (std::size_t k = 0; k < corners.size(); ++k) {
    Segment s;
    s.kind = SegmentKind::Line;
    s.start = corners[k];
    s.end = corners[(k + 1) % corners.size()];
    loop.edges.push_back({{feature + ":sheet_curve(" + std::to_string(k) + ")", 0}, {s, {0, 1}}});
  }
  result.loops.push_back(loop);
  return result;
}

MaterialRegion rectangle(double x, double y, double width, double height, const std::string& feature) {
  return polygon({{x, y}, {x + width, y}, {x + width, y + height}, {x, y + height}}, feature);
}

const std::array<SheetDomainRef, 3> domains{{
    {SheetDomainKind::Panel, "F3", 0}, {SheetDomainKind::Bend, "F4", 0}, {SheetDomainKind::Panel, "F4", 0}}};

ShapePortSide port_side(const SheetPatch& patch, std::size_t index) {
  const auto& edge = patch.regions.front().loops.front().edges[index];
  const auto& s = edge.curve.geometry;
  return {{patch.domain, edge.piece}, edge.curve.range, {s.start.Y(), s.end.Y() - s.start.Y()}};
}

SheetChartShapeSpec uncut_l() {
  SheetChartShapeSpec spec;
  spec.thickness = 2;
  const PlaneEmbedding base{{{0, 20, -2}, {1, 0, 0}, {0, -1, 0}}, MaterialParity::Negative};
  const CylinderEmbedding bend{{0, 20, 3}, {0, -1, 0}, {0, 0, -1}, {1, 0, 0}, 3, 3.6, test::kPi / 2, false};
  const PlaneEmbedding flange{{{5, 20, 3 - kBA}, {0, 0, 1}, {0, -1, 0}}, MaterialParity::Negative};
  spec.patches.push_back({domains[0], {rectangle(-30, 0, 30, 20, "F10")}, base});
  spec.patches.push_back({domains[1], {rectangle(0, 0, kBA, 20, "F11")}, bend});
  spec.patches.push_back({domains[2], {rectangle(kBA, 0, 15, 20, "F12")}, flange});
  spec.ports.push_back({0, {0, 20}, port_side(spec.patches[0], 1), port_side(spec.patches[1], 3)});
  spec.ports.push_back({1, {0, 20}, port_side(spec.patches[1], 1), port_side(spec.patches[2], 3)});
  return spec;
}

// The L with the tool cut from its developed charts, settled as the model
// settles a trim (core/model/src/sheet/folded/cut.rs, settle): each piece
// keeps the curve it comes from, a tool's curve on both sides of a tangent
// line, and the pieces of one curve in one chart are numbered apart.
SheetChartShapeSpec cut_l(const MaterialRegion& tool) {
  SheetChartShapeSpec spec = uncut_l();
  SheetTrimSpec trim;
  for (const auto& patch : spec.patches) trim.domains.push_back({patch.domain, patch.regions, {}});
  for (const auto& port : spec.ports) {
    trim.seams.push_back({port.token,
                          {port.first.boundary, port.first.span, port.first.axial},
                          {port.second.boundary, port.second.span, port.second.axial},
                          port.axial_interval});
  }
  trim.tools.push_back(tool);
  const SheetTrimResult result = sheet_trim_domain(trim);
  CHECK(result.diagnostics.empty());
  CHECK(result.domains.size() == 3);
  CHECK(result.ports.size() == 4);
  const auto key = [](const SheetDomainRef& d) {
    return d.feature + (d.kind == SheetDomainKind::Panel ? ".p" : ".b") + std::to_string(d.slot);
  };
  std::map<std::pair<std::string, std::uint32_t>, MaterialEdge> material;
  std::map<std::pair<std::string, std::string>, std::uint32_t> pieces;
  for (auto& patch : spec.patches) {
    patch.regions.clear();
    for (const auto& domain : result.domains) {
      if (domain.domain != patch.domain) continue;
      for (const auto& region : domain.regions) {
        MaterialRegion output;
        for (const auto& loop : region.loops) {
          MaterialLoop boundary;
          for (const auto& edge : loop.edges) {
            CHECK(!edge.lineage.empty());
            const std::string curve = edge.lineage.empty() ? "F21:sheet_curve(" + std::to_string(edge.token) + ")"
                                                           : edge.lineage.front().source.piece.curve;
            const std::uint32_t piece = pieces[{key(domain.domain), curve}]++;
            MaterialEdge settled{{curve, piece}, edge.curve};
            material.emplace(std::make_pair(key(domain.domain), edge.token), settled);
            boundary.edges.push_back(std::move(settled));
          }
          output.loops.push_back(std::move(boundary));
        }
        patch.regions.push_back(std::move(output));
      }
    }
  }
  spec.ports.clear();
  for (const auto& port : result.ports) {
    const auto side = [&](const TrimEndpointSpan& end) {
      const auto& edge = material.at({key(end.domain), end.edge_token});
      const auto& s = edge.curve.geometry;
      return ShapePortSide{{end.domain, edge.piece}, end.range, {s.start.Y(), s.end.Y() - s.start.Y()}};
    };
    spec.ports.push_back({static_cast<std::uint32_t>(spec.ports.size()), port.axial_interval, side(port.first),
                          side(port.second)});
  }
  return spec;
}

ShapePtr only(const SheetChartShapeSpec& spec) {
  const auto result = sheet_shape(spec);
  CHECK(result.diagnostics.empty());
  CHECK(result.solids.size() == 1);
  if (result.solids.size() != 1) throw std::runtime_error("expected one L sheet solid");
  return result.solids.front().shape;
}

// The body's point where a chart point of the base panel (x < 0), the bend
// or the flange (x > kBA) lies, `depth` from the inside surface (0 to 2).
gp_Pnt on_l(double x, double y, double depth) {
  if (x <= 0) return {x, 20 - y, -depth};
  if (x >= kBA) return {3 + depth, 20 - y, 3 + (x - kBA)};
  const double angle = x / 3.6;
  const double r = 3 + depth;
  return {r * std::sin(angle), 20 - y, 3 - r * std::cos(angle)};
}

// A line across the thickness: at a chart point, from the inside surface to
// the outside.
struct Across {
  gp_Pnt inside;
  gp_Pnt outside;
  std::string what;
};

Across across(double x, double y, const std::string& what) { return {on_l(x, y, 0), on_l(x, y, 2), what}; }

DrawingViewSpec looking(const gp_Vec& toward_eye, bool smooth, bool exact) {
  DrawingViewSpec spec;
  spec.toward_eye = gp_Dir(toward_eye);
  spec.x_axis = gp_Dir(gp_Vec(0, 0, 1).Crossed(toward_eye));
  spec.hidden = true;
  spec.smooth = smooth;
  spec.exact = exact;
  return spec;
}

Point2 seen(const DrawingViewSpec& spec, const gp_Pnt& p) {
  const gp_Ax2 axes(gp::Origin(), spec.toward_eye, spec.x_axis);
  return {p.XYZ().Dot(axes.XDirection().XYZ()), p.XYZ().Dot(axes.YDirection().XYZ())};
}

std::vector<Point2> points_of(const DrawnCurve& curve) {
  if (curve.type != DrawnCurve::Type::Arc) return curve.points;
  std::vector<Point2> out;
  for (int k = 0; k <= 16; ++k) {
    const double a = curve.start + (curve.end - curve.start) * k / 16.0;
    out.push_back({curve.center[0] + curve.radius * std::cos(a), curve.center[1] + curve.radius * std::sin(a)});
  }
  return out;
}

double off_segment(const Point2& p, const Point2& a, const Point2& b) {
  const double dx = b[0] - a[0], dy = b[1] - a[1];
  const double length2 = dx * dx + dy * dy;
  double t = length2 > 0 ? ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2 : 0.0;
  t = std::min(1.0, std::max(0.0, t));
  return std::hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
}

// How long the view draws the line [a, b]: the length of the chords of its
// curves that `which` takes with both ends within `tolerance` of it (a
// polygonal view may join a line to the next one of its kind), chords
// shorter than a fiftieth of a millimetre left aside (an edge leaving the
// line's end).
template <class Which>
double drawn_along(const DrawnView& drawn, const Point2& a, const Point2& b, double tolerance, Which which) {
  double total = 0.0;
  for (const DrawnCurve& curve : drawn.curves) {
    if (!which(curve)) continue;
    const std::vector<Point2> points = points_of(curve);
    for (std::size_t k = 1; k < points.size(); ++k) {
      const double chord = std::hypot(points[k][0] - points[k - 1][0], points[k][1] - points[k - 1][1]);
      if (chord >= 0.02 && off_segment(points[k - 1], a, b) <= tolerance && off_segment(points[k], a, b) <= tolerance) {
        total += chord;
      }
    }
  }
  return total;
}

// Whether the section takes the line away (wholly or in part).
bool taken_away(const std::optional<DrawingSection>& section, const Across& line) {
  if (!section) return false;
  const gp_Vec normal(section->normal);
  return gp_Vec(section->origin, line.inside).Dot(normal) > 0 || gp_Vec(section->origin, line.outside).Dot(normal) > 0;
}

bool any_line(const DrawnCurve&) { return true; }
bool tangent_line(const DrawnCurve& c) { return c.kind == DrawnKind::Smooth; }
bool other_line(const DrawnCurve& c) { return c.kind != DrawnKind::Smooth; }

// The views the checks look along: none sees a wall of the cut edge on
// where it crosses a tangent line (its walls there face (1, +-1, 0) and
// (0, 1, +-1)), so no crossing lies on a wall's outline.
const std::vector<gp_Vec> kViews{{0.3, -0.9, 0.3}, {-0.3, -0.9, 0.35}, {0.7, -0.1, 0.7}, {-0.7, 0.12, 0.7},
                                 {0.25, 0.9, -0.35}};

// Each view of the cut L, exact and polygonal (the quick path), with
// Tangent Edges off and on (Hidden Edges on, so that every crossing is
// drawn where it is drawn at all): no line along a crossing with them off,
// tangent lines along it with them on; the cut's corners sharp lines.
void check_views(const char* name, const ShapePtr& sheet, const std::vector<Across>& crossings,
                 const std::vector<Across>& corners, const std::optional<DrawingSection>& section = std::nullopt) {
  int checked = 0;
  for (std::size_t v = 0; v < kViews.size(); ++v) {
    for (const bool exact : {true, false}) {
      if (section && v > 0) continue;
      DrawingViewSpec off = looking(section ? gp_Vec(section->normal.XYZ()) : kViews[v], false, exact);
      DrawingViewSpec on = looking(section ? gp_Vec(section->normal.XYZ()) : kViews[v], true, exact);
      off.section = section;
      on.section = section;
      const DrawnView without = project_view({sheet}, off);
      const DrawnView with = project_view({sheet}, on);
      const double tolerance = exact ? 1e-3 : 0.05;
      for (const Across& line : crossings) {
        const Point2 a = seen(off, line.inside), b = seen(off, line.outside);
        const double length = std::hypot(b[0] - a[0], b[1] - a[1]);
        if (length < 0.5 || taken_away(section, line)) continue;
        ++checked;
        const double drawn_off = drawn_along(without, a, b, tolerance, any_line);
        const double drawn_tangent = drawn_along(with, a, b, tolerance, tangent_line);
        const double drawn_other = drawn_along(with, a, b, tolerance, other_line);
        const bool ok = drawn_off <= 0.1 * length && drawn_tangent >= 0.8 * length && drawn_other <= 0.1 * length;
        CHECK(ok);
        if (!ok) {
          std::fprintf(stderr,
                       "%s, view %zu (%s): %s, %.3f long in the view: drawn %.3f with Tangent Edges off; with them on "
                       "%.3f as tangent lines, %.3f as other lines\n",
                       name, v, exact ? "exact" : "polygonal", line.what.c_str(), length, drawn_off, drawn_tangent,
                       drawn_other);
        }
      }
      for (const Across& line : corners) {
        const Point2 a = seen(off, line.inside), b = seen(off, line.outside);
        const double length = std::hypot(b[0] - a[0], b[1] - a[1]);
        if (length < 0.5 || taken_away(section, line)) continue;
        const double drawn_sharp = drawn_along(without, a, b, tolerance, other_line);
        const bool ok = drawn_sharp >= 0.8 * length;
        CHECK(ok);
        if (!ok) {
          std::fprintf(stderr, "%s, view %zu (%s): %s, %.3f long in the view, drawn %.3f as a sharp line\n", name, v,
                       exact ? "exact" : "polygonal", line.what.c_str(), length, drawn_sharp);
        }
      }
    }
  }
  CHECK(checked >= 4);
}

// A band at 45 degrees in the charts (y = x + 4 to y = x + 9) from the base
// (x = -3) across the bend to the flange (x = kBA + 3): each of its long
// sides crosses both tangent lines at 45 degrees; its ends' corners are
// real corners of the cut, in the base and in the flange.
void band_across_the_bend() {
  const MaterialRegion band = polygon({{-3, 1}, {kBA + 3, kBA + 7}, {kBA + 3, kBA + 12}, {-3, 6}}, "F20");
  const ShapePtr sheet = only(cut_l(band));
  const std::vector<Across> crossings{across(0, 4, "the lower side at the base's tangent line"),
                                      across(0, 9, "the upper side at the base's tangent line"),
                                      across(kBA, kBA + 4, "the lower side at the flange's tangent line"),
                                      across(kBA, kBA + 9, "the upper side at the flange's tangent line")};
  const std::vector<Across> corners{across(-3, 1, "the band's lower corner in the base"),
                                    across(-3, 6, "the band's upper corner in the base"),
                                    across(kBA + 3, kBA + 7, "the band's lower corner in the flange"),
                                    across(kBA + 3, kBA + 12, "the band's upper corner in the flange")};
  check_views("band", sheet, crossings, corners);
  // A section view whose plane cuts the flange beyond the band and looks at
  // its walls behind the cut. The plane lies 1 mm off the origin: through
  // the origin it would pass (3, 2, 3), straight in front of the upper
  // side's crossing at the base's tangent line ((0, 11, 0) plus ten times
  // the normal), and its cut line on the bend's and flange's inside would
  // leave that crossing's end in the view about 6 degrees from it, within
  // a polygonal view's tolerance for a third of a millimetre.
  check_views("band, section", sheet, crossings, corners,
              DrawingSection{gp_Pnt(0, -1, 0), gp_Dir(0.3, -0.9, 0.3)});
}

// A circle of radius 4 on the bend's middle: it crosses each tangent line
// at 45 degrees, twice; no corner.
void circle_across_the_bend() {
  Segment s;
  s.kind = SegmentKind::Circle;
  s.center = {kBA / 2, 10};
  s.radius = 4;
  MaterialLoop loop;
  loop.edges.push_back({{"F20:sheet_curve(0)", 0}, {s, {0, 2 * test::kPi}}});
  MaterialRegion circle;
  circle.loops.push_back(loop);
  const ShapePtr sheet = only(cut_l(circle));
  const double d = std::sqrt(16 - kBA * kBA / 4);
  check_views("circle", sheet,
              {across(0, 10 - d, "the circle at the base's tangent line, lower"),
               across(0, 10 + d, "the circle at the base's tangent line, upper"),
               across(kBA, 10 - d, "the circle at the flange's tangent line, lower"),
               across(kBA, 10 + d, "the circle at the flange's tangent line, upper")},
              {});
}

} // namespace

MITCAD_BUNDLED_TEST(drawing_sheet_seams) {
  enable_input_checks(true);
  test::guarded("sheet band across a bend in drawing views", band_across_the_bend);
  test::guarded("sheet circle across a bend in drawing views", circle_across_the_bend);
  CHECK(input_changes().empty());
  if (test::failures == 0) std::puts("test_drawing_sheet_seams: all checks passed");
  return test::failures == 0 ? 0 : 1;
}
