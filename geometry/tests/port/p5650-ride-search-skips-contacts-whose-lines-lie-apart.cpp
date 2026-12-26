// SPDX-License-Identifier: MIT
// Port patch 5650: the search for two open stripes whose contacts on a face
// are one line (the rides of mitcad#4650, in ChFi3d_Builder::Compute) leaves
// out the pairs of contacts whose lines' boxes lie farther apart than its
// tolerance, before it projects one contact onto the other's line
// (mitcad#5650, follow-up of mitcad#5541).
//
// The search asked sameContact of every pair of contacts of two open stripes
// on a face they share, each projection onto the whole contact line. At the
// tight tolerances MitCad's dressup takes beside a short edge (kTight: the
// 3d approximation tolerance 1e-6) a walked contact's line is a long
// B-spline: a reported handle's six groove outlines, six stripes all on the
// handle's side, spent 88 s of a build of 119 s there on pairs of contacts
// on opposite sides of the handle. With the patch a pair whose boxes lie
// apart is not projected; what the search finds is unchanged.
//
// The body: a block 40 x 40 x 10 with three pockets 5 deep in its top, two
// of 4 x 12 along y (x 8 to 12 and 28 to 32, y 14 to 26) and one of 4 x 10
// turned 45 degrees about z round (20, 8). The long rim edges of each pocket
// rounded with 1: six open stripes, each one edge, all on the top face, so
// the search looks at 15 pairs of contacts there. The four contacts along
// y (x 7, 13, 27 and 33) run parallel and apart, so at least their six
// pairs lie apart by their boxes; the turned pocket's two contacts cross
// the others' lines where the stripes run on past their ends before the
// corners, so their boxes overlap and those pairs are projected as before.
//
// Checks, at OCCT's default tolerances and at kTight, with the fillet walk
// traced (MITCAD_TRACE_FILLET_WALK, the standard error read back): the
// rounding is built, valid, 27 faces, the same volume both ways (15305.40,
// as in DRAW in the OCCT lab), and the trace says that 15 pairs were looked
// at and at least 6 of them lay apart. Without the patch the trace has no
// such line and those checks fail.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <functional>
#include <initializer_list>
#include <sstream>
#include <string>
#include <system_error>
#include <vector>

#ifdef _WIN32
#include <io.h>
#include <stdlib.h>
#else
#include <stdlib.h>
#include <unistd.h>
#endif

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTop    = 10.0;
constexpr double kRadius = 1.0;

const char* const kRides = "fillet rides: ";

void set_environment(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  if (value[0] == '\0') {
    unsetenv(name);
  } else {
    setenv(name, value, 1);
  }
#endif
}

// What `run` writes on the standard error with the fillet walk traced
// (MITCAD_TRACE_FILLET_WALK): the standard error sent to a file of its own
// meanwhile and read back.
std::string traced(const std::function<void()>& run) {
  std::error_code       error;
  const auto            stamp = std::chrono::steady_clock::now().time_since_epoch().count();
  std::filesystem::path path  = std::filesystem::temp_directory_path(error);
  if (error) {
    path = std::filesystem::current_path();
  }
  path /= "mitcad-p5650-trace-" + std::to_string(static_cast<long long>(stamp)) + ".txt";
  std::FILE* file = nullptr;
#ifdef _MSC_VER
  if (fopen_s(&file, path.string().c_str(), "w+") != 0) {
    file = nullptr;
  }
#else
  file = std::fopen(path.string().c_str(), "w+");
#endif
  if (file == nullptr) {
    std::fprintf(stderr, "traced: cannot open %s\n", path.string().c_str());
    return std::string();
  }
  std::fflush(stderr);
#ifdef _WIN32
  const int  saved      = _dup(_fileno(stderr));
  const bool redirected = saved >= 0 && _dup2(_fileno(file), _fileno(stderr)) == 0;
#else
  const int  saved      = dup(fileno(stderr));
  const bool redirected = saved >= 0 && dup2(fileno(file), fileno(stderr)) >= 0;
#endif
  set_environment("MITCAD_TRACE_FILLET_WALK", "1");
  run();
  set_environment("MITCAD_TRACE_FILLET_WALK", "");
  std::fflush(stderr);
  if (saved >= 0) {
#ifdef _WIN32
    _dup2(saved, _fileno(stderr));
    _close(saved);
#else
    if (dup2(saved, fileno(stderr)) < 0) {
      std::fputs("traced: the standard error not restored\n", stdout);
    }
    close(saved);
#endif
  }
  std::string text;
  if (redirected) {
    std::rewind(file);
    char buffer[4096];
    for (std::size_t got = 0; (got = std::fread(buffer, 1, sizeof buffer, file)) > 0;) {
      text.append(buffer, got);
    }
  }
  std::fclose(file);
  std::filesystem::remove(path, error);
  return text;
}

// The block with its three pockets.
TopoDS_Shape pocketed_block() {
  TopoDS_Shape       body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 40.0, 40.0, kTop).Shape();
  const TopoDS_Shape p1   = BRepPrimAPI_MakeBox(gp_Pnt(8, 14, 5), 4.0, 12.0, 5.0).Shape();
  const TopoDS_Shape p2   = BRepPrimAPI_MakeBox(gp_Pnt(28, 14, 5), 4.0, 12.0, 5.0).Shape();
  gp_Trsf            turn, move;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), std::acos(-1.0) / 4.0);
  move.SetTranslation(gp_Vec(20, 8, 0));
  const TopoDS_Shape p3 =
    BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(-2, -5, 5), 4.0, 10.0, 5.0).Shape(), move * turn, true)
      .Shape();
  for (const TopoDS_Shape& pocket : {p1, p2, p3}) {
    BRepAlgoAPI_Cut cut(body, pocket);
    if (!cut.IsDone()) {
      return TopoDS_Shape();
    }
    body = cut.Shape();
  }
  return body;
}

double length_of(const TopoDS_Edge& edge) {
  GProp_GProps props;
  BRepGProp::LinearProperties(edge, props);
  return props.Mass();
}

// The pockets' long rim edges: on the top, 12 or 10 long.
std::vector<TopoDS_Edge> long_rim_edges(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge>       edges;
  const std::vector<TopoDS_Edge> on_top =
    port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-7; });
  for (const TopoDS_Edge& edge : on_top) {
    const double length = length_of(edge);
    if (std::abs(length - 12.0) < 1e-6 || std::abs(length - 10.0) < 1e-6) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// The two numbers of the trace's ride search line ("fillet rides: <pairs>
// pairs ..., <apart> of them apart ..."); false where there is none.
bool rides_line(const std::string& trace, int& pairs, int& apart) {
  const std::size_t at = trace.find(kRides);
  if (at == std::string::npos) {
    return false;
  }
  const std::size_t end  = trace.find('\n', at);
  const std::string line = trace.substr(at, end == std::string::npos ? std::string::npos : end - at);
  std::printf("  %s\n", line.c_str());
  const std::string between = " pairs of contacts of open stripes on a face, ";
  const std::size_t middle  = line.find(between);
  if (middle == std::string::npos) {
    return false;
  }
  const std::size_t  start = std::string(kRides).size();
  std::istringstream before(line.substr(start, middle - start));
  std::istringstream after(line.substr(middle + between.size()));
  return (before >> pairs) && (after >> apart);
}

// The pockets' long rim edges rounded with kRadius, the walk traced, at the
// default tolerances or at MitCad's kTight: checked as the header says;
// the result's volume.
double check_rounded(const TopoDS_Shape& body, const bool tight) {
  const std::vector<TopoDS_Edge> edges = long_rim_edges(body);
  CHECK(edges.size() == 6);
  TopoDS_Shape      result;
  const std::string trace = traced([&]() {
    BRepFilletAPI_MakeFillet fillet(body);
    if (tight) {
      fillet.SetParams(1.0e-3, 1.0e-7, 1.0e-9, 1.0e-6, 1.0e-8, 1.0e-5);
    }
    for (const TopoDS_Edge& edge : edges) {
      fillet.Add(kRadius, edge);
    }
    result = port::built(fillet, tight ? "fillet at tight tolerances" : "fillet");
  });
  std::printf("the pockets' long rim edges rounded%s: %s\n", tight ? " at tight tolerances" : "",
              result.IsNull() ? "failed" : "built");
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 27);
  int        pairs = 0, apart = 0;
  const bool found = rides_line(trace, pairs, apart);
  CHECK(found);
  CHECK(pairs == 15);
  CHECK(apart >= 6);
  CHECK(apart <= pairs);
  return result.IsNull() ? 0.0 : port::volume_of(result);
}

void test_contacts_apart_not_projected() {
  const TopoDS_Shape body = pocketed_block();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  CHECK(port::count_of(body, TopAbs_FACE) == 21);
  const double at_defaults = check_rounded(body, false);
  const double at_tight    = check_rounded(body, true);
  std::printf("volumes %.4f and %.4f (the block %.4f)\n", at_defaults, at_tight, port::volume_of(body));
  CHECK_NEAR_TOL(at_defaults, 15305.40, 1e-6);
  CHECK_NEAR_TOL(at_tight, at_defaults, 1e-7);
}

} // namespace

MITCAD_PORT_TEST("5650", test_contacts_apart_not_projected);
