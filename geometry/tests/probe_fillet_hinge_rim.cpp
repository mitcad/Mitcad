// SPDX-License-Identifier: MIT
// A probe of a hinge barrel's end rim rounded with 0.8 (GitHub
// mitcad/Mitcad#1319, mitcad#3796), for the diagnosis: no ctest, run by
// hand. Prints, never fails.
//
// The bodies are hinge_barrel.hpp's (a leaf, a barrel with a flat bevelled
// bottom, a knuckle notch): the blend and the valley, the blend with the
// notch's side at x -2 (beside the barrel's foot) or -6 (in the leaf, past
// the arc), with and without the countersunk hole, and with and without
// small roundings (0.3) first on the end face's edges beside the rim's
// start as the picture's adjacent roundings.
//
// For each: the input; the rim's tangent chain (MitCad's) with each edge's
// convexity and the edges at its ends; MitCad's fillet of the rim with 0.8
// (tangent chain, rolling ball corners) and, for context, 0.5 and 1.0:
// validity, closure, volume, largest vertex tolerance, or its error;
// OCCT's own fillet of the rim on a copy: done, valid, the vertices whose
// tolerances are inflated (above 1 and ten times what their edges need:
// where, how much, the edges' and p-curves' gaps), and the checker's
// findings once they are tightened; Shell (0.5 inside, the leaf's bottom
// removed) of the input and of MitCad's rounded result, whether its
// offset reaches the rim's corners. The bodies and OCCT's results are
// written to build/issue-1319/.
//
// test_geometry_fillet_f_n probe_fillet_hinge_rim [case]...

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <filesystem>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_ListOfStatus.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_TVertex.hxx>
#include <BRep_Tool.hxx>
#include <ChFi3d.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "../src/face_select.hpp"
#include "bundled_test.hpp"
#include "hinge_barrel.hpp"

namespace {

using namespace mitcad::geometry;
using namespace hinge_barrel;

const char* const kOut = "build/issue-1319";

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shells(solid.Current(), TopAbs_SHELL); shells.More(); shells.Next()) {
      if (!BRep_Tool::IsClosed(shells.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

double max_vertex_tolerance(const TopoDS_Shape& shape) {
  double worst = 0.0;
  for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next()) {
    worst = std::max(worst, BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
  }
  return worst;
}

void write(const TopoDS_Shape& shape, const std::string& stem) {
  std::error_code ignored;
  std::filesystem::create_directories(kOut, ignored);
  const std::string path = std::string(kOut) + "/" + stem + ".brep";
  BRepTools::Write(shape, path.c_str());
}

std::string slug(std::string text) {
  for (char& c : text) {
    if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '.' || c == '-')) {
      c = '-';
    }
  }
  return text;
}

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BSplineSurface:
    return "bspline";
  default:
    return "other";
  }
}

const char* curve_kind(const TopoDS_Edge& edge) {
  switch (BRepAdaptor_Curve(edge).GetType()) {
  case GeomAbs_Line:
    return "line";
  case GeomAbs_Circle:
    return "circle";
  case GeomAbs_Ellipse:
    return "ellipse";
  case GeomAbs_BSplineCurve:
    return "bspline";
  default:
    return "other";
  }
}

const char* convexity(const Shape& body, const detail::EdgeFaces& faces, int e) {
  const std::vector<int> at = faces.at(e);
  if (at.size() != 2) {
    return "free";
  }
  try {
    OCC_CATCH_SIGNALS
    switch (ChFi3d::DefineConnectType(body.edge(e), body.face(at[0]), body.face(at[1]), 1.0e-4, false)) {
    case ChFiDS_Convex:
      return "convex";
    case ChFiDS_Concave:
      return "concave";
    case ChFiDS_Tangential:
      return "tangent";
    default:
      return "mixed";
    }
  } catch (const Standard_Failure&) {
    return "unknown";
  }
}

void print_edge(const Shape& body, const detail::EdgeFaces& faces, int e) {
  const TopoDS_Edge& edge = body.edge(e);
  const gp_Pnt m = middle(edge);
  const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
  const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
  std::printf("    edge %d %s, %s, middle (%.4f, %.4f, %.4f), ends (%.4f, %.4f, %.4f) (%.4f, %.4f, %.4f), tol %.2e\n", e,
              curve_kind(edge), convexity(body, faces, e), m.X(), m.Y(), m.Z(), a.X(), a.Y(), a.Z(), b.X(), b.Y(),
              b.Z(), BRep_Tool::Tolerance(edge));
  for (const int f : faces.at(e)) {
    std::printf("      face %d %s %s\n", f, surface_kind(body.face(f)),
                body.face_names(f).empty() ? "(unnamed)" : body.face_names(f).front().c_str());
  }
}

void print_input(const std::string& name, const Shape& body) {
  std::printf("\n== %s: %d faces, %d edges, valid %d, closed %d, volume %.6f, largest vertex tolerance %.2e\n",
              name.c_str(), body.face_count(), body.edge_count(), BRepCheck_Analyzer(body.occt()).IsValid() ? 1 : 0,
              closed(body.occt()) ? 1 : 0, volume_of(body.occt()), max_vertex_tolerance(body.occt()));
}

// The rim's tangent chain as MitCad's dressups grow it, and the edges at
// its ends.
void print_chain(const Shape& body, const std::vector<int>& rim) {
  const detail::EdgeFaces faces(body);
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  for (const int e : rim) {
    owner[static_cast<std::size_t>(e)] = 0;
  }
  const int added = detail::follow_tangent_chains(body, owner, {1});
  std::printf("  rim chain: %zu selected, %d added\n", rim.size(), added);
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] == 0) {
      print_edge(body, faces, e);
    }
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  std::vector<int> beside;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] != 0) {
      continue;
    }
    const TopoDS_Edge& edge = body.edge(e);
    for (const TopoDS_Vertex& v : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
      const int index = edges_of.FindIndex(v);
      if (index == 0) {
        continue;
      }
      for (const TopoDS_Shape& other : edges_of(index)) {
        const int o = body.edge_index(other);
        if (o >= 0 && owner[static_cast<std::size_t>(o)] != 0 &&
            std::find(beside.begin(), beside.end(), o) == beside.end()) {
          beside.push_back(o);
        }
      }
    }
  }
  std::printf("  edges at the chain's ends:\n");
  for (const int e : beside) {
    print_edge(body, faces, e);
  }
}

// The vertices of `shape` whose tolerances are inflated (as
// detail::inflated_vertices finds them), printed where `print`; tightened
// where `tighten`.
int inflated(const TopoDS_Shape& shape, bool tighten, bool print) {
  using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
  Ancestors edges_of;
  Ancestors faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  int count = 0;
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance <= 1.0) {
      continue;
    }
    const gp_Pnt at = BRep_Tool::Pnt(vertex);
    double needed = 0.0;
    std::string detail;
    for (const TopoDS_Shape& e : edges_of(i)) {
      const TopoDS_Edge& edge = TopoDS::Edge(e);
      needed = std::max(needed, BRep_Tool::Tolerance(edge));
      char line[256];
      std::snprintf(line, sizeof line, "      edge %s tol %.2e", curve_kind(edge), BRep_Tool::Tolerance(edge));
      detail += line;
      if (BRep_Tool::Degenerated(edge)) {
        detail += " degenerated\n";
        continue;
      }
      const double t = BRep_Tool::Parameter(vertex, edge);
      double first = 0.0;
      double last = 0.0;
      if (const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last); !curve.IsNull()) {
        const double gap = curve->Value(t).Distance(at);
        needed = std::max(needed, gap);
        std::snprintf(line, sizeof line, ", curve end %.3e off", gap);
        detail += line;
      }
      const int index = faces_of.FindIndex(edge);
      if (index != 0) {
        for (const TopoDS_Shape& f : faces_of(index)) {
          const TopoDS_Face& face = TopoDS::Face(f);
          const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
          if (!pcurve.IsNull()) {
            const gp_Pnt2d uv = pcurve->Value(t);
            const double gap = BRep_Tool::Surface(face)->Value(uv.X(), uv.Y()).Distance(at);
            needed = std::max(needed, gap);
            std::snprintf(line, sizeof line, ", on %s %.3e off", surface_kind(face), gap);
            detail += line;
          }
        }
      }
      detail += "\n";
    }
    needed = 1.01 * needed + Precision::Confusion();
    if (tolerance <= 10.0 * needed) {
      continue;
    }
    ++count;
    if (print) {
      std::printf("    inflated vertex at (%.4f, %.4f, %.4f): tolerance %.4f, its edges need %.3e\n%s", at.X(), at.Y(),
                  at.Z(), tolerance, needed, detail.c_str());
    }
    if (tighten) {
      occ::down_cast<BRep_TVertex>(vertex.TShape())->Tolerance(needed);
    }
  }
  return count;
}

const char* type_word(TopAbs_ShapeEnum type) {
  switch (type) {
  case TopAbs_VERTEX:
    return "vertex";
  case TopAbs_EDGE:
    return "edge";
  case TopAbs_WIRE:
    return "wire";
  case TopAbs_FACE:
    return "face";
  case TopAbs_SHELL:
    return "shell";
  default:
    return "solid";
  }
}

void print_findings(const TopoDS_Shape& shape) {
  const BRepCheck_Analyzer analyzer(shape, true, true);
  if (analyzer.IsValid()) {
    std::printf("    checker: valid\n");
    return;
  }
  int printed = 0;
  for (const TopAbs_ShapeEnum type : {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID}) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
    TopExp::MapShapes(shape, type, all);
    for (int i = 1; i <= all.Extent() && printed < 30; ++i) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(all(i));
      if (result.IsNull()) {
        continue;
      }
      std::string statuses;
      for (const BRepCheck_Status status : result->Status()) {
        if (status != BRepCheck_NoError) {
          statuses += " " + std::to_string(static_cast<int>(status));
        }
      }
      if (statuses.empty()) {
        continue;
      }
      ++printed;
      gp_Pnt where;
      std::string kind;
      if (type == TopAbs_VERTEX) {
        where = BRep_Tool::Pnt(TopoDS::Vertex(all(i)));
      } else if (type == TopAbs_EDGE && !BRep_Tool::Degenerated(TopoDS::Edge(all(i)))) {
        where = middle(TopoDS::Edge(all(i)));
      } else if (type == TopAbs_FACE) {
        GProp_GProps props;
        BRepGProp::SurfaceProperties(all(i), props);
        where = props.CentreOfMass();
        kind = std::string(" ") + surface_kind(TopoDS::Face(all(i)));
      }
      std::printf("    checker: %s %d statuses%s near (%.4f, %.4f, %.4f)%s\n", type_word(type), i, statuses.c_str(),
                  where.X(), where.Y(), where.Z(), kind.c_str());
    }
  }
}

// Shell of the body, 0.5 inside, the leaf's bottom (z 0) removed.
void shell_of(const char* what, const Shape& body) {
  ShellSpec spec;
  for (int f = 0; f < body.face_count(); ++f) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    if (std::string(surface_kind(body.face(f))) == "plane" && std::abs(props.CentreOfMass().Z()) < 1e-6 &&
        !body.face_names(f).empty()) {
      spec.faces.push_back(body.face_names(f).front());
    }
  }
  spec.inside = 0.5;
  try {
    const ShapePtr hollow = shell("F7", body, spec);
    std::printf("  Shell of %s (%zu faces removed): valid %d, closed %d, volume %.6f, largest vertex tolerance %.2e, "
                "%zu notes, inflated vertices %d\n",
                what, spec.faces.size(), BRepCheck_Analyzer(hollow->occt()).IsValid() ? 1 : 0,
                closed(hollow->occt()) ? 1 : 0, volume_of(hollow->occt()), max_vertex_tolerance(hollow->occt()),
                hollow->notes().size(), inflated(hollow->occt(), false, true));
    for (const std::string& note : hollow->notes()) {
      std::printf("    note: %s\n", note.c_str());
    }
  } catch (const std::exception& error) {
    std::printf("  Shell of %s: fails: %s\n", what, error.what());
  }
}

ShapePtr mitcad_fillet(const std::string& name, const Shape& body, const std::vector<int>& rim, double r) {
  FilletSet set;
  for (const int e : rim) {
    set.edges.push_back(body.edge_name(e));
  }
  set.radius = r;
  set.tangent_chain = true;
  try {
    const ShapePtr made = fillet("F6", body, {set}, true);
    std::printf("  MitCad %.2f: valid %d, closed %d, volume %.6f, largest vertex tolerance %.2e, %zu notes, %zu infos\n",
                r, BRepCheck_Analyzer(made->occt()).IsValid() ? 1 : 0, closed(made->occt()) ? 1 : 0,
                volume_of(made->occt()), max_vertex_tolerance(made->occt()), made->notes().size(),
                made->infos().size());
    for (const std::string& note : made->notes()) {
      std::printf("    note: %s\n", note.c_str());
    }
    for (const std::string& info : made->infos()) {
      std::printf("    info: %s\n", info.c_str());
    }
    if (inflated(made->occt(), false, true) > 0) {
      std::printf("    (inflated vertices in MitCad's result)\n");
    }
    write(made->occt(), slug(name) + "-mitcad-" + std::to_string(static_cast<int>(std::lround(r * 100))));
    return made;
  } catch (const std::exception& error) {
    std::printf("  MitCad %.2f: fails: %s\n", r, error.what());
  }
  return nullptr;
}

void occt_fillet(const std::string& name, const Shape& body, const std::vector<int>& rim, double r) {
  try {
    OCC_CATCH_SIGNALS
    BRepBuilderAPI_Copy copier(body.occt());
    const TopoDS_Shape copy = copier.Shape();
    BRepFilletAPI_MakeFillet maker(copy);
    for (const int e : rim) {
      maker.Add(r, TopoDS::Edge(copier.Modified(body.edge(e)).First()));
    }
    maker.Build();
    std::printf("  OCCT %.2f: done %d", r, maker.IsDone() ? 1 : 0);
    for (int c = 1; c <= maker.NbContours(); ++c) {
      std::printf(", contour %d: %d edges, status %d", c, maker.NbEdges(c), static_cast<int>(maker.StripeStatus(c)));
    }
    if (!maker.IsDone()) {
      std::printf("\n");
      return;
    }
    const TopoDS_Shape result = maker.Shape();
    std::printf(", valid %d, closed %d, volume %.6f, largest vertex tolerance %.2e, %d surfaces\n",
                BRepCheck_Analyzer(result).IsValid() ? 1 : 0, closed(result) ? 1 : 0, volume_of(result),
                max_vertex_tolerance(result), maker.NbSurfaces());
    write(result, slug(name) + "-occt-" + std::to_string(static_cast<int>(std::lround(r * 100))));
    if (inflated(result, false, true) > 0) {
      BRepBuilderAPI_Copy tightened(result);
      inflated(tightened.Shape(), true, false);
      std::printf("   tightened:\n");
      print_findings(tightened.Shape());
    } else if (!BRepCheck_Analyzer(result).IsValid()) {
      print_findings(result);
    }
    for (int c = 1; c <= maker.NbContours(); ++c) {
      for (int ie = 1; ie <= maker.NbEdges(c); ++ie) {
        const NCollection_List<TopoDS_Shape>& made = maker.Generated(maker.Edge(c, ie));
        for (const TopoDS_Shape& f : made) {
          if (f.ShapeType() != TopAbs_FACE) {
            continue;
          }
          GProp_GProps props;
          BRepGProp::SurfaceProperties(f, props);
          std::printf("    generated by contour %d edge %d: %s, area %.6f\n", c, ie, surface_kind(TopoDS::Face(f)),
                      props.Mass());
        }
      }
    }
  } catch (const Standard_Failure& failure) {
    std::printf("  OCCT %.2f: throws %s\n", r, failure.what());
  }
}

void run(const std::string& name, Kind kind, double notch, bool countersink, bool small) {
  ShapePtr body;
  try {
    body = hinge(kind, notch, countersink);
  } catch (const std::exception& error) {
    std::printf("\n== %s: the body fails: %s\n", name.c_str(), error.what());
    return;
  }
  if (small) {
    const std::vector<int> edges = small_edges(*body, kind, notch);
    FilletSet set;
    for (const int e : edges) {
      set.edges.push_back(body->edge_name(e));
    }
    set.radius = 0.3;
    set.tangent_chain = false;
    try {
      body = fillet("F5", *body, {set}, true);
      std::printf("\n(%s: %zu edges rounded with 0.3 first)\n", name.c_str(), edges.size());
    } catch (const std::exception& error) {
      std::printf("\n== %s: the 0.3 roundings of %zu edges fail: %s\n", name.c_str(), edges.size(), error.what());
      return;
    }
  }
  print_input(name, *body);
  write(body->occt(), slug(name) + "-input");
  const std::vector<int> rim = rim_of(*body);
  if (rim.empty()) {
    std::printf("  no rim edge found\n");
    return;
  }
  print_chain(*body, rim);
  ShapePtr rounded;
  for (const double r : {0.8, 0.5, 1.0}) {
    ShapePtr made = mitcad_fillet(name, *body, rim, r);
    if (r == 0.8) {
      rounded = made;
    }
    occt_fillet(name, *body, rim, r);
  }
  shell_of("the input", *body);
  if (rounded) {
    shell_of("the 0.8 rounding", *rounded);
  }
}

struct Case {
  const char* name;
  Kind kind;
  double notch;
  bool countersink;
  bool small;
};

const Case kCases[] = {
    {"blend-notch-2", Kind::Blend, -2.0, false, false},
    {"blend-notch-6", Kind::Blend, -6.0, false, false},
    {"valley", Kind::Valley, kWall, false, false},
    {"blend-notch-2-hole", Kind::Blend, -2.0, true, false},
    {"blend-notch-6-hole", Kind::Blend, -6.0, true, false},
    {"valley-hole", Kind::Valley, kWall, true, false},
    {"blend-notch-2-small", Kind::Blend, -2.0, true, true},
    {"blend-notch-6-small", Kind::Blend, -6.0, true, true},
    {"valley-small", Kind::Valley, kWall, true, true},
};

} // namespace

MITCAD_BUNDLED_TEST_ARGS(probe_fillet_hinge_rim) {
  for (const Case& c : kCases) {
    bool wanted = argc < 2;
    for (int i = 1; i < argc; ++i) {
      wanted = wanted || std::string(argv[i]) == c.name;
    }
    if (!wanted) {
      continue;
    }
    try {
      run(c.name, c.kind, c.notch, c.countersink, c.small);
    } catch (const std::exception& error) {
      std::printf("%s: throws %s\n", c.name, error.what());
    }
    std::fflush(stdout);
  }
  return 0;
}
