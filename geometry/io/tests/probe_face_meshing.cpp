// SPDX-License-Identifier: MIT
// How the 3D view's meshing does on a body exported as .brep, face by face
// (mitcad#3031: a preview whose display meshing did not end): the body's
// validity, the whole body meshed as the interactive preview tier and the
// final tier mesh it (each stopped after a time limit), then every face on
// its own (a copy, with the body's deviation), its surface, wires, edges,
// area, box, largest tolerance, check status, time, triangles and whether
// its meshing had to be abandoned. A face that does not end within the
// limit is written to the dump folder as face-<index>.brep, and such a face
// and one slower than a second is described in detail (face_detail,
// mitcad#3066).
//
// With --export <low|medium|high>, the exports' meshing instead
// (mitcad#2954: Save as Mesh at High left a plane of a body without a
// triangulation, at Medium it did not): the body's export mesh at that
// preset (indexed_mesh) and its error, OCCT's own meshing of the body at
// the preset's deviation and angle with its status flags, and every face
// the export's meshing left without a triangulation in detail (export_
// face_detail): written to the dump folder as face-<index>.brep, its wires
// and edges, ShapeAnalysis's checks of each wire, the pairs of its edges
// that come closer than ten times the deviation away from a vertex they
// share, and the face meshed on its own at the preset and at half, twice
// and three times its deviation, by the export's meshing and by OCCT's.
//
// A STEP file (.step, .stp) is read as the import reads it (io::read_step,
// mitcad#4726: a screw whose thread is long rational B-spline faces), its
// bodies together, and the read's time is printed first; each face's line
// then also gives its wires' discretized points (the triangles a face's
// boundary alone makes), and MITCAD_MESH_TRACE=1 prints the face bound's
// attempts (io::MeshOptions::hold_face_triangles) on standard error. The
// whole body's tiers give up a face after the application's time for one
// (5 s for the preview tier, 60 s for the final tier, app/view/
// ViewTessellation.hpp), as the view does. With --quiet-below MS, only the
// faces slower than MS milliseconds, or left without a triangulation, get
// a line, and every surface kind a line of totals at the end.
//
// test_probe_face_meshing <body.brep|file.step> [--seconds S] [--dump <folder>]
//                         [--export low|medium|high] [--quiet-below MS]
//
// Exits 2 when the body cannot be read, else 0.

#include <algorithm>
#include <array>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <string>
#include <utility>

#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <Extrema_ExtPC.hxx>
#include <IMeshData_Status.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Wire.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_ListOfStatus.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <Standard_Failure.hxx>
#include <gp_Pnt2d.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <GProp_GProps.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/io/mesh.hpp"
#include "mitcad/io/step.hpp"

namespace {

using Clock = std::chrono::steady_clock;

// A stop after a time limit, as the job's cancel stops the view's meshing.
class Deadline : public Message_ProgressIndicator {
public:
  explicit Deadline(double seconds)
      : m_end(Clock::now() + std::chrono::milliseconds(static_cast<long long>(seconds * 1000.0))) {}
  bool UserBreak() override { return Clock::now() > m_end; }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  Clock::time_point m_end;
};

double ms_since(Clock::time_point start) {
  return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

// The view's options (app/view/ViewTessellation.hpp, viewMeshOptionsWith).
mitcad::io::MeshOptions view_options(bool check_planes) {
  constexpr double kPi = 3.14159265358979323846;
  mitcad::io::MeshOptions options{0.01, 12.0 * kPi / 180.0, false, 20000, true, check_planes};
  options.size_deviation = 1e-3;
  options.size_deviation_max = 0.5;
  options.interior_angle = 15.0 * kPi / 180.0;
  options.hold_face_triangles = true;
  options.small_circle_segments = 12;
  options.coarser_on_failure = true;
  return options;
}

void mesh_whole(const TopoDS_Shape& body, const char* tier, bool check_planes, double seconds) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(body, true, false).Shape();
  const occ::handle<Deadline> deadline = new Deadline(seconds);
  mitcad::io::MeshReport report;
  const Clock::time_point start = Clock::now();
  bool done = false;
  // The tiers' time for a face (app/view/ViewTessellation.hpp,
  // kPreviewFaceSeconds and kViewFaceSeconds).
  mitcad::io::MeshOptions options = view_options(check_planes);
  options.face_seconds = check_planes ? 60.0 : 5.0;
  try {
    done = mitcad::io::mesh_in_place(copy, options, deadline->Start(), &report);
  } catch (const std::exception& e) {
    std::printf("body %s: error %s\n", tier, e.what());
  }
  std::printf("body %s: %s in %.1f ms, %zu triangles; %s\n", tier, done ? "done" : "stopped", ms_since(start),
              mitcad::io::mesh_stats(copy).triangles, report.line().c_str());
  std::fflush(stdout);
}

std::string check_status(const BRepCheck_Analyzer& analyzer, const TopoDS_Shape& face) {
  const occ::handle<BRepCheck_Result> result = analyzer.Result(face);
  if (result.IsNull()) {
    return "unchecked";
  }
  std::string out;
  for (const BRepCheck_Status status : result->Status()) {
    if (status != BRepCheck_NoError) {
      out += (out.empty() ? "" : ",") + std::to_string(static_cast<int>(status));
    }
  }
  return out.empty() ? "ok" : out;
}

// A face's parameter box against its surface's, and each edge's curve,
// length, tolerance, ends in the face's parameters and check status in the
// face (mitcad#3066).
void describe_face(const BRepCheck_Analyzer& analyzer, const TopoDS_Face& face) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface natural(face, false);
  std::printf("  uv [%.6g %.6g]x[%.6g %.6g] of the surface's [%.6g %.6g]x[%.6g %.6g]%s%s, orientation %d\n", u0, u1,
              v0, v1, natural.FirstUParameter(), natural.LastUParameter(), natural.FirstVParameter(),
              natural.LastVParameter(), natural.IsUPeriodic() ? ", u periodic" : "",
              natural.IsVPeriodic() ? ", v periodic" : "", static_cast<int>(face.Orientation()));
  int index = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    std::printf("  wire%s\n", w.Current().IsSame(BRepTools::OuterWire(face)) ? " (outer)" : "");
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next(), ++index) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      GProp_GProps length;
      BRepGProp::LinearProperties(edge, length);
      gp_Pnt2d a;
      gp_Pnt2d b;
      std::string uv = "no curve on the face";
      try {
        BRep_Tool::UVPoints(edge, face, a, b);
        char text[160];
        std::snprintf(text, sizeof text, "(%.6g %.6g)-(%.6g %.6g)", a.X(), a.Y(), b.X(), b.Y());
        uv = text;
      } catch (const Standard_Failure&) {
      }
      std::string status = "ok";
      const occ::handle<BRepCheck_Result> result = analyzer.Result(edge);
      if (!result.IsNull() && result->IsStatusOnShape(face)) {
        status.clear();
        for (const BRepCheck_Status s : result->StatusOnShape(face)) {
          if (s != BRepCheck_NoError) {
            status += (status.empty() ? "" : ",") + std::to_string(static_cast<int>(s));
          }
        }
        if (status.empty()) {
          status = "ok";
        }
      }
      std::printf("    edge %d: %s%s%s, length %.6g, tolerance %.2g, uv %s, check %s\n", index,
                  BRep_Tool::Degenerated(edge) ? "degenerated" : "curve",
                  BRep_Tool::IsClosed(edge, face) ? ", seam" : "",
                  edge.Orientation() == TopAbs_REVERSED ? ", reversed" : "", length.Mass(),
                  BRep_Tool::Tolerance(edge), uv.c_str(), status.c_str());
    }
  }
}

// A face that was slow or did not end, in detail (mitcad#3066): as
// describe_face, and the face meshed again without Delabella's planes and
// the hold, at the deviation and at 10 and 100 times it, each stopped after
// `seconds`.
void face_detail(const BRepCheck_Analyzer& analyzer, const TopoDS_Face& face, double deviation, double seconds) {
  describe_face(analyzer, face);
  for (const double factor : {1.0, 10.0, 100.0}) {
    mitcad::io::MeshOptions options = view_options(false);
    options.fast_planes = false;
    options.hold_face_triangles = false;
    options.linear_deflection = deviation * factor;
    options.size_deviation = 0.0;
    const TopoDS_Shape copy = BRepBuilderAPI_Copy(face, true, false).Shape();
    const occ::handle<Deadline> deadline = new Deadline(seconds);
    mitcad::io::MeshReport report;
    const Clock::time_point start = Clock::now();
    std::string error;
    try {
      mitcad::io::mesh_in_place(copy, options, deadline->Start(), &report);
    } catch (const std::exception& e) {
      error = e.what();
    }
    std::printf("  plain meshing at %.4g mm: %.1f ms, %zu triangles, failed %zu, not ended %zu%s%s\n",
                options.linear_deflection, ms_since(start), mitcad::io::mesh_stats(copy).triangles, report.failed,
                report.abandoned, error.empty() ? "" : ", error ", error.c_str());
    std::fflush(stdout);
  }
}

// BRepMesh's status flags by name; "ok" for none.
std::string status_names(int flags) {
  static const std::pair<int, const char*> kNames[] = {
      {IMeshData_OpenWire, "open wire"},
      {IMeshData_SelfIntersectingWire, "self-intersecting wire"},
      {IMeshData_Failure, "failure"},
      {IMeshData_ReMesh, "remesh"},
      {IMeshData_UnorientedWire, "unoriented wire"},
      {IMeshData_TooFewPoints, "too few points"},
      {IMeshData_Outdated, "outdated"},
      {IMeshData_Reused, "reused"},
      {IMeshData_UserBreak, "user break"}};
  std::string out;
  for (const auto& [flag, name] : kNames) {
    if ((flags & flag) != 0) {
      out += (out.empty() ? "" : ", ") + std::string(name);
    }
  }
  return out.empty() ? "ok" : out;
}

// OCCT's own meshing of a copy of `shape` (BRepMesh_IncrementalMesh at the
// deviation and angle, in parallel): its status flags and how many faces it
// left without a triangulation.
std::string plain_meshing(const TopoDS_Shape& shape, double deviation, double angle) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  int flags = 0;
  std::string error;
  try {
    const BRepMesh_IncrementalMesh mesher(copy, deviation, false, angle, true);
    flags = mesher.GetStatusFlags();
  } catch (const Standard_Failure& failure) {
    error = failure.what();
  }
  int faces = 0;
  int bare = 0;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
    TopLoc_Location location;
    if (BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull()) {
      ++bare;
    }
  }
  char text[512];
  std::snprintf(text, sizeof text, "flags %s, %d of %d faces without triangles%s%s", status_names(flags).c_str(), bare,
                faces, error.empty() ? "" : ", error ", error.c_str());
  return text;
}

// The exports' meshing of `shape` (indexed_mesh): its triangles or its
// error.
std::string export_meshing(const TopoDS_Shape& shape, const mitcad::io::MeshOptions& options) {
  try {
    const mitcad::io::IndexedMesh mesh = mitcad::io::indexed_mesh(shape, options);
    return std::to_string(mesh.triangles.size()) + " triangles";
  } catch (const std::exception& e) {
    return std::string("error ") + e.what();
  }
}

// ShapeAnalysis's checks of each of the face's wires at the largest
// tolerance of its edges: their order, edges shorter than `deviation`,
// degenerated edges, crossings in the face's parameters and gaps.
void wire_checks(const TopoDS_Face& face, double deviation) {
  int index = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next(), ++index) {
    const TopoDS_Wire wire = TopoDS::Wire(w.Current());
    double tolerance = Precision::Confusion();
    for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
    try {
      ShapeAnalysis_Wire analysis(wire, face, tolerance);
      const bool order = analysis.CheckOrder();
      const bool short_edges = analysis.CheckSmall(deviation);
      const bool degenerated = analysis.CheckDegenerated();
      const bool crossing = analysis.CheckSelfIntersection();
      const bool gaps3d = analysis.CheckGaps3d();
      const double largest3d = analysis.MaxDistance3d();
      const bool gaps2d = analysis.CheckGaps2d();
      const double largest2d = analysis.MaxDistance2d();
      std::printf("  wire %d checks at %.2g: order %s, edges shorter than %.4g %s, degenerated %s, crossing %s, "
                  "3d gaps %s (largest %.3g), 2d gaps %s (largest %.3g)\n",
                  index, tolerance, order ? "wrong" : "ok", deviation, short_edges ? "yes" : "no",
                  degenerated ? "yes" : "no", crossing ? "yes" : "no", gaps3d ? "yes" : "no", largest3d,
                  gaps2d ? "yes" : "no", largest2d);
    } catch (const Standard_Failure& failure) {
      std::printf("  wire %d checks: error %s\n", index, failure.what());
    }
  }
}

// The distance from `p` to the edge's curve.
double distance_to(const gp_Pnt& p, const BRepAdaptor_Curve& curve) {
  double best = std::min(p.Distance(curve.Value(curve.FirstParameter())), p.Distance(curve.Value(curve.LastParameter())));
  const Extrema_ExtPC extrema(p, curve);
  if (extrema.IsDone()) {
    for (int k = 1; k <= extrema.NbExt(); ++k) {
      best = std::min(best, std::sqrt(extrema.SquareDistance(k)));
    }
  }
  return best;
}

// The pairs of the face's edges (numbered as describe_face numbers them)
// that come closer than `limit` at a point of one of them farther than
// `limit` from each vertex they share: each edge sampled at about a tenth
// of `limit` (16 to 2000 points), each point's distance to the other
// edges whose box it is within `limit` of. The closest such point of each
// pair, with how far it is from the nearest vertex of its edge.
void close_edges(const TopoDS_Face& face, double limit) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      edges.push_back(TopoDS::Edge(e.Current()));
    }
  }
  std::vector<Bnd_Box> boxes(edges.size());
  for (std::size_t j = 0; j < edges.size(); ++j) {
    BRepBndLib::Add(edges[j], boxes[j]);
    boxes[j].Enlarge(limit);
  }
  int found = 0;
  for (std::size_t i = 0; i < edges.size(); ++i) {
    if (BRep_Tool::Degenerated(edges[i])) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edges[i], first, last);
    GProp_GProps length;
    BRepGProp::LinearProperties(edges[i], length);
    const int points = std::clamp(static_cast<int>(length.Mass() / (0.1 * limit)), 16, 2000);
    const BRepAdaptor_Curve curve(edges[i]);
    for (std::size_t j = 0; j < edges.size(); ++j) {
      if (j == i || BRep_Tool::Degenerated(edges[j]) || edges[j].IsSame(edges[i])) {
        continue;
      }
      TopoDS_Vertex other_first;
      TopoDS_Vertex other_last;
      TopExp::Vertices(edges[j], other_first, other_last);
      std::vector<gp_Pnt> shared;
      for (const TopoDS_Vertex& v : {first, last}) {
        if (!v.IsNull() && (v.IsSame(other_first) || v.IsSame(other_last))) {
          shared.push_back(BRep_Tool::Pnt(v));
        }
      }
      const BRepAdaptor_Curve other(edges[j]);
      double closest = limit;
      gp_Pnt where;
      double from_vertex = 0.0;
      for (int k = 0; k <= points; ++k) {
        const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / points;
        const gp_Pnt p = curve.Value(t);
        if (boxes[j].IsOut(p)) {
          continue;
        }
        double away = std::min(p.Distance(curve.Value(curve.FirstParameter())),
                               p.Distance(curve.Value(curve.LastParameter())));
        bool near_shared = false;
        for (const gp_Pnt& s : shared) {
          near_shared = near_shared || p.Distance(s) < limit;
        }
        if (near_shared) {
          continue;
        }
        const double d = distance_to(p, other);
        if (d < closest) {
          closest = d;
          where = p;
          from_vertex = away;
        }
      }
      if (closest < limit) {
        ++found;
        std::printf("  edges %zu and %zu: %.6g mm apart at (%.6f %.6f %.6f), %.6g mm from edge %zu's nearer "
                    "end, %zu shared vertices\n",
                    i, j, closest, where.X(), where.Y(), where.Z(), from_vertex, i, shared.size());
      }
    }
  }
  std::printf("  edge pairs closer than %.4g mm away from their shared vertices: %d (each pair from both sides)\n", limit,
              found);
}

// A face the exports' meshing left without a triangulation (mitcad#2954):
// as describe_face, ShapeAnalysis's wire checks, its edges that come
// closer than ten times the deviation, and the face meshed on its own at
// the preset's deviation and at half, twice and three times it, by the
// exports' meshing and by OCCT's.
void export_face_detail(const BRepCheck_Analyzer& analyzer, const TopoDS_Face& face,
                        const mitcad::io::MeshOptions& options) {
  describe_face(analyzer, face);
  wire_checks(face, options.linear_deflection);
  try {
    close_edges(face, 10.0 * options.linear_deflection);
  } catch (const Standard_Failure& failure) {
    std::printf("  close edges: error %s\n", failure.what());
  }
  for (const double factor : {0.5, 1.0, 2.0, 3.0}) {
    mitcad::io::MeshOptions alone = options;
    alone.linear_deflection = options.linear_deflection * factor;
    std::printf("  on its own at %.4g mm: the export's meshing %s; OCCT's %s\n", alone.linear_deflection,
                export_meshing(face, alone).c_str(),
                plain_meshing(face, alone.linear_deflection, alone.angular_deflection).c_str());
    std::fflush(stdout);
  }
}

// The exports' meshing of the body at a preset (--export).
void probe_export(const TopoDS_Shape& body, const std::string& level, const std::string& dump) {
  using mitcad::io::Refinement;
  const Refinement refinement = level == "low"      ? Refinement::Low
                                : level == "medium" ? Refinement::Medium
                                                    : Refinement::High;
  const mitcad::io::MeshOptions options = mitcad::io::MeshOptions::from(refinement);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  const BRepCheck_Analyzer analyzer(body);
  GProp_GProps volume;
  BRepGProp::VolumeProperties(body, volume);
  constexpr double kDegrees = 180.0 / 3.14159265358979323846;
  std::printf("body: %d faces, valid %s, volume %.6f mm3; export at %s: %.4g mm, %.4g degrees\n", faces.Extent(),
              analyzer.IsValid() ? "yes" : "no", volume.Mass(), level.c_str(), options.linear_deflection,
              options.angular_deflection * kDegrees);
  std::printf("export mesh: %s\n", export_meshing(body, options).c_str());
  std::printf("OCCT's meshing: %s\n",
              plain_meshing(body, options.linear_deflection, options.angular_deflection).c_str());
  std::fflush(stdout);
  TopoDS_Shape meshed;
  try {
    meshed = mitcad::io::triangulate(body, options);
  } catch (const std::exception& e) {
    std::printf("triangulate: error %s\n", e.what());
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> copies;
  TopExp::MapShapes(meshed, TopAbs_FACE, copies);
  if (copies.Extent() != faces.Extent()) {
    std::printf("the meshed copy has %d faces, the body %d\n", copies.Extent(), faces.Extent());
    return;
  }
  int bare = 0;
  for (int i = 1; i <= copies.Extent(); ++i) {
    TopLoc_Location location;
    if (!BRep_Tool::Triangulation(TopoDS::Face(copies(i)), location).IsNull()) {
      continue;
    }
    ++bare;
    const TopoDS_Face face = TopoDS::Face(faces(i));
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area);
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    if (!box.IsVoid()) {
      box.Get(x0, y0, z0, x1, y1, z1);
    }
    std::printf("face %d (face %d in the export's error): %s, area %.6f, box [%.4f %.4f %.4f]-[%.4f %.4f %.4f], "
                "tolerance %.2g, check %s\n",
                i, i - 1, mitcad::io::surface_name(BRepAdaptor_Surface(face).GetType()), area.Mass(), x0, y0, z0, x1,
                y1, z1, BRep_Tool::Tolerance(face), check_status(analyzer, face).c_str());
    if (!dump.empty()) {
      const std::string path = dump + "/face-" + std::to_string(i) + ".brep";
      BRepTools::Write(face, path.c_str());
      std::printf("  written %s\n", path.c_str());
    }
    export_face_detail(analyzer, face, options);
  }
  std::printf("faces without a triangulation: %d of %d\n", bare, copies.Extent());
  std::fflush(stdout);
}

// Whether `path` names a STEP file (by its extension, either case).
bool is_step(const std::string& path) {
  const std::size_t dot = path.find_last_of('.');
  if (dot == std::string::npos) {
    return false;
  }
  std::string extension = path.substr(dot + 1);
  std::transform(extension.begin(), extension.end(), extension.begin(),
                 [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
  return extension == "step" || extension == "stp";
}

// The STEP file's bodies as the import reads them (io::read_step), one
// shape (a compound of several), and the read's time; false with a message
// when it cannot be read.
bool read_step_body(const std::string& path, TopoDS_Shape& body) {
  const Clock::time_point start = Clock::now();
  std::vector<mitcad::io::Body> bodies;
  try {
    bodies = mitcad::io::read_step(path);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "cannot read %s: %s\n", path.c_str(), e.what());
    return false;
  }
  const double ms = ms_since(start);
  if (bodies.size() == 1) {
    body = bodies.front().shape;
  } else {
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    for (const mitcad::io::Body& read : bodies) {
      builder.Add(compound, read.shape);
    }
    body = compound;
  }
  std::printf("read: %zu bodies in %.1f ms (the parse and the transfer)\n", bodies.size(), ms);
  std::fflush(stdout);
  return !body.IsNull();
}

// The points of a face's wires as its meshing discretized them (the
// report's face times), -1 when the report has none.
int boundary_points(const mitcad::io::MeshReport& report) {
  int points = -1;
  for (const mitcad::io::MeshReport::FaceTime& face : report.slowest) {
    points = std::max(points, face.points);
  }
  return points;
}

} // namespace

int main(int argc, char** argv) {
  if (argc < 2) {
    std::fprintf(stderr, "usage: test_probe_face_meshing <body.brep|file.step> [--seconds S] [--dump <folder>] "
                         "[--export low|medium|high] [--quiet-below MS]\n");
    return 2;
  }
  double seconds = 10.0;
  double quietBelow = -1.0;
  std::string dump;
  std::string level;
  for (int i = 2; i + 1 < argc; i += 2) {
    const std::string key = argv[i];
    if (key == "--seconds") {
      seconds = std::atof(argv[i + 1]);
    } else if (key == "--quiet-below") {
      quietBelow = std::atof(argv[i + 1]);
    } else if (key == "--dump") {
      dump = argv[i + 1];
    } else if (key == "--export") {
      level = argv[i + 1];
    }
  }
  TopoDS_Shape body;
  BRep_Builder builder;
  if (is_step(argv[1])) {
    if (!read_step_body(argv[1], body)) {
      return 2;
    }
  } else if (!BRepTools::Read(body, argv[1], builder) || body.IsNull()) {
    std::fprintf(stderr, "cannot read %s\n", argv[1]);
    return 2;
  }
  if (!level.empty()) {
    probe_export(body, level, dump);
    return 0;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  const BRepCheck_Analyzer analyzer(body);
  GProp_GProps volume;
  BRepGProp::VolumeProperties(body, volume);
  const double deviation = mitcad::io::shape_deviation(body, view_options(false));
  std::printf("body: %d faces, valid %s, volume %.6f mm3, deviation %.6f mm\n", faces.Extent(),
              analyzer.IsValid() ? "yes" : "no", volume.Mass(), deviation);
  std::fflush(stdout);
  mesh_whole(body, "preview tier", false, seconds);
  mesh_whole(body, "final tier", true, seconds);
  // Per surface kind: faces, their time (ms) and the longest one's.
  std::map<std::string, std::array<double, 3>> kinds;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face face = TopoDS::Face(faces(i));
    int wires = 0;
    int edges = 0;
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
      ++wires;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      ++edges;
    }
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area);
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    if (!box.IsVoid()) {
      box.Get(x0, y0, z0, x1, y1, z1);
    }
    double tolerance = BRep_Tool::Tolerance(face);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
    const char* surface = mitcad::io::surface_name(BRepAdaptor_Surface(face).GetType());
    mitcad::io::MeshOptions options = view_options(false);
    options.linear_deflection = deviation;
    options.size_deviation = 0.0;
    const TopoDS_Shape copy = BRepBuilderAPI_Copy(face, true, false).Shape();
    const occ::handle<Deadline> deadline = new Deadline(seconds);
    mitcad::io::MeshReport report;
    const Clock::time_point start = Clock::now();
    std::string error;
    try {
      mitcad::io::mesh_in_place(copy, options, deadline->Start(), &report);
    } catch (const std::exception& e) {
      error = e.what();
    }
    const double ms = ms_since(start);
    std::array<double, 3>& kind = kinds[surface];
    kind[0] += 1.0;
    kind[1] += ms;
    kind[2] = std::max(kind[2], ms);
    const bool bare = !mitcad::io::has_triangulation(copy);
    if (quietBelow >= 0.0 && ms < quietBelow && !bare && report.failed == 0 && report.abandoned == 0 &&
        error.empty()) {
      continue;
    }
    std::printf("face %d: %s, %d wires, %d edges, area %.6f, box [%.4f %.4f %.4f]-[%.4f %.4f %.4f], tolerance %.2g, "
                "check %s, %.1f ms, %zu triangles, boundary points %d, failed %zu, abandoned %zu%s%s\n",
                i, surface, wires, edges, area.Mass(), x0, y0, z0, x1, y1, z1, tolerance,
                check_status(analyzer, face).c_str(), ms, mitcad::io::mesh_stats(copy).triangles,
                boundary_points(report), report.failed, report.abandoned, error.empty() ? "" : ", error ",
                error.c_str());
    std::fflush(stdout);
    if (report.abandoned > 0 || ms > 1000.0) {
      if (!dump.empty()) {
        const std::string path = dump + "/face-" + std::to_string(i) + ".brep";
        BRepTools::Write(face, path.c_str());
        std::printf("  written %s\n", path.c_str());
      }
      face_detail(analyzer, face, deviation, seconds);
    }
  }
  for (const auto& kind : kinds) {
    std::printf("faces alone, %s: %.0f faces, %.1f ms in all, the longest %.1f ms\n", kind.first.c_str(),
                kind.second[0], kind.second[1], kind.second[2]);
  }
  std::fflush(stdout);
  // Abandoned faces' threads may still run (mesh.hpp, abandoned_faces).
  std::_Exit(0);
}
