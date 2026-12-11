// SPDX-License-Identifier: MIT
// A probe, not a test (mitcad#4108, GitHub mitcad/Mitcad#1426): the concave
// arc between two stacked offset round extrusions rounded and chamfered at
// many sizes, and for each size the steps MitCad's dressup takes, each on
// its own, so that the first one that fails shows: MitCad's Fillet or
// Chamfer of the arc (its result's added volume against the exact one, or
// its failure), the geometry kernel's own dressup of the arc, the
// narrow-face words (overflow_failure), the body with the narrow face
// continued past its far edge (fill_overflow, with and without the walls
// taken away) and the dressup on it put back (put_walls_back,
// cut_out_again), and the body with the material past the lower cylinder
// taken off near the arc's ends (the wall route of ended_on_end_planes,
// wall_end, at its three box sizes) with the kernel's and MitCad's dressups
// on it and the material put back. Run with MITCAD_TRACE_END_PLANES=1 for
// the end planes' steps on the standard error; each size starts with a line
// "=== <layout> <fillet|chamfer> <size>" on both outputs.
//
//   test_geometry_fillet_o_s probe_fillet_stacked_cylinders [layout] [fillet|chamfer] [size ...]
//
// Layouts: "report" (two circles of 25, 25 apart, 20 high each: the
// report's), "picture" (circles of 20, 24 apart, 10 high: mitcad#3941's).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "../src/cutouts.hpp"
#include "../src/history.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;

constexpr double kPiHere = 3.14159265358979323846;

struct Layout {
  const char* name;
  double lower;  // the lower extrusion's radius, about the z axis
  double upper;  // the upper one's radius
  double offset; // the upper one's centre on the x axis
  double top;    // the lower one's top, z
  double height; // the upper one's height
  std::vector<double> roundings;
  std::vector<double> bevels;
};

const std::vector<Layout>& layouts() {
  static const std::vector<Layout> all = {
      {"report", 25.0, 25.0, 25.0, 20.0, 20.0, {0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 13.0, 14.0, 20.0, 21.0},
       {2.0, 5.0, 10.0, 15.0, 15.3, 19.0, 20.0, 21.0}},
      {"picture", 20.0, 20.0, 24.0, 10.0, 10.0, {0.5, 1.0, 2.0, 3.0, 5.0, 8.0}, {1.0, 1.5, 3.0, 5.0, 8.0}},
  };
  return all;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

bool closed_solid(const TopoDS_Shape& shape) {
  if (count_of(shape, TopAbs_SOLID) != 1 || !BRepCheck_Analyzer(shape).IsValid()) {
    return false;
  }
  int shells = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    ++shells;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return shells > 0;
}

Region named_circle(double cx, double radius, const std::string& segment) {
  Region region = circle_region(cx, 0.0, radius);
  region.loops[0].segments[0].name = segment;
  region.name = "r{" + segment + "}";
  return region;
}

ShapePtr extruded(const std::string& feature, Region region, double base, double height) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, 0.0, base);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = height;
  return extrude(spec);
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The edge of `body` whose middle is nearest `middle` (within 1e-3), or -1.
int edge_near(const Shape& body, const gp_Pnt& middle) {
  int found = -1;
  double best = 1.0e-3;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const double d = middle_of(edge).Distance(middle);
    if (d < best) {
      best = d;
      found = e;
    }
  }
  return found;
}

// The exact material a dressup of `size` adds: its section swept round the
// upper axis within the lower cylinder (as test_fillet_stacked_cylinders
// integrates it).
double exact_added(const Layout& l, bool round, double size) {
  const auto span = [&l](double rho) {
    const double c = (rho * rho + l.offset * l.offset - l.lower * l.lower) / (2.0 * rho * l.offset);
    return 2.0 * std::acos(std::max(-1.0, std::min(1.0, c)));
  };
  const int n = 4000;
  const auto simpson = [](auto&& f, double a, double b) {
    const double h = (b - a) / n;
    double sum = f(a) + f(b);
    for (int i = 1; i < n; ++i) {
      sum += f(a + h * i) * (i % 2 == 1 ? 4.0 : 2.0);
    }
    return sum * h / 3.0;
  };
  if (round) {
    const double r = size;
    return simpson(
        [&](double t) {
          const double rho = l.upper + r - r * std::cos(t);
          return (r - r * std::sin(t)) * rho * span(rho) * r * std::sin(t);
        },
        0.0, kPiHere / 2.0);
  }
  const double d = size;
  return simpson([&](double rho) { return (l.upper + d - rho) * rho * span(rho); }, l.upper, l.upper + d);
}

// The geometry kernel's own dressup of `edges` of `shape` (a copy), in
// words.
std::string kernel_try(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, bool round, double size,
                       bool carry, double before, double exact) {
  try {
    OCC_CATCH_SIGNALS
    BRepBuilderAPI_Copy copier(shape);
    const TopoDS_Shape copy = copier.Shape();
    char text[512];
    if (round) {
      BRepFilletAPI_MakeFillet maker(copy);
      for (const TopoDS_Edge& edge : edges) {
        maker.Add(size, TopoDS::Edge(copier.Modified(edge).First()));
      }
      const int carried = carry ? maker.CarryChainsAcrossNotches() : 0;
      maker.Build();
      std::string status;
      for (int c = 1; c <= maker.NbContours(); ++c) {
        status += " " + std::to_string(static_cast<int>(maker.StripeStatus(c)));
      }
      if (!maker.IsDone()) {
        std::snprintf(text, sizeof text, "failed (carried %d), faulty contours %d, faulty vertices %d, status%s",
                      carried, maker.NbFaultyContours(), maker.NbFaultyVertices(), status.c_str());
        return text;
      }
      const double added = volume_of(maker.Shape()) - before;
      std::snprintf(text, sizeof text, "built (carried %d), closed solid %d, added %.6f (off %.3g), status%s", carried,
                    closed_solid(maker.Shape()) ? 1 : 0, added, added - exact, status.c_str());
      return text;
    }
    BRepFilletAPI_MakeChamfer maker(copy);
    for (const TopoDS_Edge& edge : edges) {
      maker.Add(size, TopoDS::Edge(copier.Modified(edge).First()));
    }
    maker.Build();
    if (!maker.IsDone()) {
      return "failed";
    }
    const double added = volume_of(maker.Shape()) - before;
    std::snprintf(text, sizeof text, "built, closed solid %d, added %.6f (off %.3g)", closed_solid(maker.Shape()) ? 1 : 0,
                  added, added - exact);
    return text;
  } catch (const Standard_Failure& failure) {
    return std::string("throws ") + failure.what();
  }
}

// MitCad's Fillet or Chamfer of `edges` (indices) of `shape`; prints the
// outcome after `label` and returns the result.
ShapePtr mitcad_try(const char* label, const Shape& shape, const std::vector<int>& edges, bool round, double size,
                    double before, double exact) {
  std::vector<std::string> names;
  for (const int e : edges) {
    names.push_back(shape.edge_name(e));
  }
  try {
    ShapePtr made;
    if (round) {
      FilletSet set;
      set.size = FilletSize::Constant;
      set.radius = size;
      set.tangent_chain = true;
      set.edges = names;
      made = fillet("F3", shape, {set}, true);
    } else {
      ChamferSet set;
      set.spec.type = ChamferType::EqualDistance;
      set.spec.distance = size;
      set.tangent_chain = true;
      set.edges = names;
      made = chamfer("F3", shape, {set});
    }
    if (!made) {
      std::printf("  %s: nothing\n", label);
      return nullptr;
    }
    const double added = volume_of(made->occt()) - before;
    std::printf("  %s: built, closed solid %d, %d faces, added %.6f (off %.3g), %zu notes\n", label,
                closed_solid(made->occt()) ? 1 : 0, made->face_count(), added, added - exact, made->notes().size());
    return made;
  } catch (const std::exception& failure) {
    std::string text = failure.what();
    const std::size_t tail = text.find("\n[placed: ");
    std::printf("  %s: fails: %s\n", label, text.substr(0, tail).c_str());
    if (tail != std::string::npos) {
      std::printf("  %s: detail: %s\n", label, text.substr(tail + 1, 600).c_str());
    }
    return nullptr;
  }
}

// The edges and faces at each end of `edge` of `shape`.
std::string ends_of(const TopoDS_Shape& shape, const TopoDS_Edge& edge) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_FACE, faces_at);
  std::string text;
  for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    if (!edges_at.Contains(vertex)) {
      text += " ?;";
      continue;
    }
    text += " " + std::to_string(edges_at.FindFromKey(vertex).Extent()) + " edges, " +
            std::to_string(faces_at.FindFromKey(vertex).Extent()) + " faces;";
  }
  return text;
}

void probe(const Layout& l, bool round, double size) {
  const char* what = round ? "fillet" : "chamfer";
  std::printf("=== %s %s %g\n", l.name, what, size);
  std::fflush(stdout);
  std::fprintf(stderr, "=== %s %s %g\n", l.name, what, size);
  std::fflush(stderr);
  const ShapePtr lower = extruded("F1", named_circle(0.0, l.lower, "c1"), 0.0, l.top);
  const ShapePtr upper = extruded("F2", named_circle(l.offset, l.upper, "c2"), l.top, l.height);
  const BooleanResult joined = boolean(BooleanOp::Join, {lower.get()}, *upper);
  if (joined.pieces.size() != 1) {
    std::printf("  the body: %zu pieces\n", joined.pieces.size());
    return;
  }
  const Shape& input = *joined.pieces.front().shape;
  const gp_Pnt middle(l.offset - l.upper, 0.0, l.top);
  const int e = edge_near(input, middle);
  if (e < 0) {
    std::printf("  the arc is not found\n");
    return;
  }
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(e));
  const double before = volume_of(input.occt());
  const double exact = exact_added(l, round, size);
  std::printf("  body: %d faces, %d edges, volume %.6f, exact added %.6f, ends%s\n", input.face_count(),
              input.edge_count(), before, exact, ends_of(input.occt(), edge).c_str());
  // MitCad's dressup.
  mitcad_try("MitCad", input, {e}, round, size, before, exact);
  std::fflush(stdout);
  // The kernel's own.
  std::printf("  kernel: %s\n", kernel_try(input.occt(), {edge}, round, size, false, before, exact).c_str());
  if (round) {
    std::printf("  kernel carried: %s\n", kernel_try(input.occt(), {edge}, round, size, true, before, exact).c_str());
  }
  std::vector<int> owner(static_cast<std::size_t>(input.edge_count()), -1);
  owner[static_cast<std::size_t>(e)] = 0;
  // The narrow-face words.
  try {
    const std::string where = detail::overflow_failure(*detail::working_copy(input), owner, size, what);
    std::printf("  narrow: %s\n", where.empty() ? "(none)" : where.substr(0, where.find("\n[placed: ")).c_str());
  } catch (const std::exception& failure) {
    std::printf("  narrow: throws %s\n", failure.what());
  }
  std::fflush(stdout);
  // The narrow face continued past its far edge.
  for (const bool walls : {false, true}) {
    const std::string label = std::string("filled (walls ") + (walls ? "1" : "0") + ")";
    try {
      const ShapePtr copy = detail::working_copy(input);
      std::optional<detail::Cutouts> cleared = detail::fill_overflow(*copy, owner, size, 1.0, walls);
      if (!cleared) {
        std::printf("  %s: none\n", label.c_str());
        continue;
      }
      const Shape& body = *cleared->body;
      std::vector<int> picked;
      std::vector<TopoDS_Edge> picked_edges;
      for (int i = 0; i < body.edge_count() && i < static_cast<int>(cleared->owner.size()); ++i) {
        if (cleared->owner[static_cast<std::size_t>(i)] >= 0) {
          picked.push_back(i);
          picked_edges.push_back(TopoDS::Edge(body.edge(i)));
        }
      }
      const double body_volume = volume_of(body.occt());
      std::printf("  %s: body valid %d, closed %d, %d faces, volume %+.6f against the input, %zu picked edges, "
                  "recut %.6f, rejoin %.6f, %zu walls, ends%s\n",
                  label.c_str(), BRepCheck_Analyzer(body.occt()).IsValid() ? 1 : 0, closed_solid(body.occt()) ? 1 : 0,
                  body.face_count(), body_volume - before, picked.size(),
                  cleared->recut.IsNull() ? 0.0 : volume_of(cleared->recut),
                  cleared->rejoin.IsNull() ? 0.0 : volume_of(cleared->rejoin), cleared->rising.size(),
                  picked_edges.empty() ? "" : ends_of(body.occt(), picked_edges.front()).c_str());
      if (picked.empty()) {
        continue;
      }
      std::printf("  %s kernel: %s\n", label.c_str(),
                  kernel_try(body.occt(), picked_edges, round, size, false, body_volume, 0.0).c_str());
      const ShapePtr made = mitcad_try((label + " MitCad").c_str(), body, picked, round, size, body_volume, 0.0);
      if (!made) {
        continue;
      }
      detail::Cutouts cutouts = *cleared;
      const std::string generated = std::string("F3:") + what + "(";
      const bool back = detail::put_walls_back(cutouts, *made, generated, *copy);
      const ShapePtr result = back ? detail::cut_out_again(made, cutouts, *copy) : nullptr;
      if (!result) {
        std::printf("  %s: walls back %d, cut out again: nothing\n", label.c_str(), back ? 1 : 0);
        continue;
      }
      const double added = volume_of(result->occt()) - before;
      std::printf("  %s: cut out again: closed solid %d, added %.6f (off %.3g)\n", label.c_str(),
                  closed_solid(result->occt()) ? 1 : 0, added, added - exact);
    } catch (const std::exception& failure) {
      // (OCCT's failures are std::exceptions too.)
      std::printf("  %s: throws %s\n", label.c_str(), failure.what());
    }
    std::fflush(stdout);
  }
  // The wall route: the material past the lower cylinder within a box of
  // `extent` times the size round each end taken off.
  const TopoDS_Shape rod =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -1.0), gp::DZ()), l.lower, l.top + l.height + 2.0).Shape();
  for (const double extent : {1.5, 2.2, 3.0}) {
    char label[64];
    std::snprintf(label, sizeof label, "wall %g", extent);
    try {
      const double s = extent * size + 1.0e-5;
      TopoDS_Shape tool;
      for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
        const gp_Pnt p = BRep_Tool::Pnt(vertex);
        const TopoDS_Shape box =
            BRepPrimAPI_MakeBox(gp_Pnt(p.X() - s, p.Y() - s, p.Z() - s), gp_Pnt(p.X() + s, p.Y() + s, p.Z() + s))
                .Shape();
        BRepAlgoAPI_Cut past(box, rod);
        if (!past.IsDone()) {
          tool.Nullify();
          break;
        }
        if (tool.IsNull()) {
          tool = past.Shape();
        } else {
          BRepAlgoAPI_Fuse both(tool, past.Shape());
          tool = both.IsDone() ? both.Shape() : TopoDS_Shape();
        }
      }
      if (tool.IsNull()) {
        std::printf("  %s: the regions past the ends fail\n", label);
        continue;
      }
      const Shape cutter(tool);
      const BooleanResult cleared = boolean(BooleanOp::Cut, {&input}, cutter);
      const BooleanResult taken = boolean(BooleanOp::Intersect, {&input}, cutter);
      if (cleared.pieces.size() != 1 || taken.pieces.empty()) {
        std::printf("  %s: %zu pieces cleared, %zu taken\n", label, cleared.pieces.size(), taken.pieces.size());
        continue;
      }
      const Shape& body = *cleared.pieces.front().shape;
      int picked = edge_near(body, middle_of(edge));
      if (picked < 0) {
        std::printf("  %s: the arc is not found on the cleared body\n", label);
        continue;
      }
      const TopoDS_Edge& on_body = TopoDS::Edge(body.edge(picked));
      const double body_volume = volume_of(body.occt());
      std::printf("  %s: body valid %d, %d faces, ends%s\n", label, BRepCheck_Analyzer(body.occt()).IsValid() ? 1 : 0,
                  body.face_count(), ends_of(body.occt(), on_body).c_str());
      std::printf("  %s kernel: %s\n", label,
                  kernel_try(body.occt(), {on_body}, round, size, false, body_volume, 0.0).c_str());
      if (round) {
        std::printf("  %s kernel carried: %s\n", label,
                    kernel_try(body.occt(), {on_body}, round, size, true, body_volume, 0.0).c_str());
      }
      const ShapePtr made =
          mitcad_try((std::string(label) + " MitCad").c_str(), body, {picked}, round, size, body_volume, 0.0);
      if (!made) {
        continue;
      }
      ShapePtr whole = made;
      for (const BooleanPiece& piece : taken.pieces) {
        const BooleanResult back = boolean(BooleanOp::Join, {whole.get()}, *piece.shape);
        if (back.pieces.size() != 1) {
          whole = nullptr;
          break;
        }
        whole = back.pieces.front().shape;
      }
      if (!whole) {
        std::printf("  %s: the material put back gives several pieces\n", label);
        continue;
      }
      const double added = volume_of(whole->occt()) - before;
      std::printf("  %s: put back: closed solid %d, added %.6f (off %.3g)\n", label,
                  closed_solid(whole->occt()) ? 1 : 0, added, added - exact);
    } catch (const std::exception& failure) {
      // (OCCT's failures are std::exceptions too.)
      std::printf("  %s: throws %s\n", label, failure.what());
    }
    std::fflush(stdout);
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(probe_fillet_stacked_cylinders) {
  // [layout] [fillet|chamfer] [size ...]: each narrows the run.
  std::string layout;
  int kinds = 3;
  std::vector<double> sizes;
  for (int i = 1; i < argc; ++i) {
    const std::string arg = argv[i];
    if (arg == "fillet") {
      kinds = 1;
    } else if (arg == "chamfer") {
      kinds = 2;
    } else if (arg == "report" || arg == "picture") {
      layout = arg;
    } else {
      sizes.push_back(std::atof(arg.c_str()));
    }
  }
  for (const Layout& l : layouts()) {
    if (!layout.empty() && layout != l.name) {
      continue;
    }
    for (const bool round : {true, false}) {
      if ((kinds & (round ? 1 : 2)) == 0) {
        continue;
      }
      for (const double size : sizes.empty() ? (round ? l.roundings : l.bevels) : sizes) {
        try {
          probe(l, round, size);
        } catch (const std::exception& failure) {
          std::printf("  throws %s\n", failure.what());
        }
        std::fflush(stdout);
      }
    }
  }
  return 0;
}
