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
// test_probe_face_meshing <body.brep> [--seconds S] [--dump <folder>]
//
// Exits 2 when the body cannot be read, else 0.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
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
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/io/mesh.hpp"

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
  return options;
}

void mesh_whole(const TopoDS_Shape& body, const char* tier, bool check_planes, double seconds) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(body, true, false).Shape();
  const occ::handle<Deadline> deadline = new Deadline(seconds);
  mitcad::io::MeshReport report;
  const Clock::time_point start = Clock::now();
  bool done = false;
  try {
    done = mitcad::io::mesh_in_place(copy, view_options(check_planes), deadline->Start(), &report);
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

// A face that was slow or did not end, in detail (mitcad#3066): its
// parameter box against its surface's, each edge's curve, length,
// tolerance, ends in the face's parameters and check status in the face,
// and the face meshed again without Delabella's planes and the hold, at
// the deviation and at 10 and 100 times it, each stopped after `seconds`.
void face_detail(const BRepCheck_Analyzer& analyzer, const TopoDS_Face& face, double deviation, double seconds) {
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

} // namespace

int main(int argc, char** argv) {
  if (argc < 2) {
    std::fprintf(stderr, "usage: test_probe_face_meshing <body.brep> [--seconds S] [--dump <folder>]\n");
    return 2;
  }
  double seconds = 10.0;
  std::string dump;
  for (int i = 2; i + 1 < argc; i += 2) {
    const std::string key = argv[i];
    if (key == "--seconds") {
      seconds = std::atof(argv[i + 1]);
    } else if (key == "--dump") {
      dump = argv[i + 1];
    }
  }
  TopoDS_Shape body;
  BRep_Builder builder;
  if (!BRepTools::Read(body, argv[1], builder) || body.IsNull()) {
    std::fprintf(stderr, "cannot read %s\n", argv[1]);
    return 2;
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
    std::printf("face %d: %s, %d wires, %d edges, area %.6f, box [%.4f %.4f %.4f]-[%.4f %.4f %.4f], tolerance %.2g, "
                "check %s, %.1f ms, %zu triangles, failed %zu, abandoned %zu%s%s\n",
                i, surface, wires, edges, area.Mass(), x0, y0, z0, x1, y1, z1, tolerance,
                check_status(analyzer, face).c_str(), ms, mitcad::io::mesh_stats(copy).triangles, report.failed,
                report.abandoned, error.empty() ? "" : ", error ", error.c_str());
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
  std::fflush(stdout);
  // Abandoned faces' threads may still run (mesh.hpp, abandoned_faces).
  std::_Exit(0);
}
