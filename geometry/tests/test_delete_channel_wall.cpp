// SPDX-License-Identifier: MIT
// Delete Face of a wall of a closed channel through a body (mitcad#4226):
// a thin tunnel whose walls meet each other at concave edges all round it.
// The other walls cannot close the gap the deleted one leaves (across the
// channel they already meet each other); the geometry kernel's defeaturing
// of the wall alone fails because the walls' trimmed extensions end in no
// solid. The delete fills the channel: its walls go together, and an end
// face only they bound with them.
//
// Synthetic: a block 20 x 100 x 100 with a tunnel along x through its middle
// whose section is a curvilinear triangle (the corner of y > 48, z < 52
// outside a circle of radius 2.5 about y = 50, z = 50: a piece of a
// cylinder and two plane strips, about 0.12 mm2), as a pipe's cut leaves
// beside a corner; blind (to x = 12, closed by a small end face). Deleting
// the cylinder's piece gives the whole block back.
//
// The reported deletes: `delete_channel_wall --reported <folder>`, the folder
// the import wrote with the stored bodies of the reported design's states
// (MITCAD_IMPORT_DRESSUPS with MITCAD_IMPORT_DRESSUPS_ITEMS and
// MITCAD_IMPORT_DRESSUPS_STATES). cli.delete_channel_wall_reported
// (tools/cli/delete-channel-wall-reported-test.cmake) makes them from the
// design at each run, so no case has to be stored and none can go missing
// unseen. The file's two deletes, each other's mirror image, fill a channel
// 44 mm long beside a pipe's cut (50 faces to 47, 5.24 mm3; 47 to 44, 5.32
// mm3). They are found by those numbers among the states, and the deleted
// wall as the one curved face most of whose points are gone from the body's
// boundary after the delete. The results are within the history's exact match
// of the file's, with its faces. A delete or a wall that is not found fails the
// test, and what each gone face deleted alone gives is printed then.
//
// The deletes leave their inputs as they are: the input check is on.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <filesystem>
#include <fstream>
#include <regex>
#include <sstream>
#include <string>
#include <vector>

#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IntTools_Context.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

// The body with every face named "T:f<i>".
ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> names;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    names.push_back({f.Current(), {"T:f" + std::to_string(i++)}});
  }
  return std::make_shared<Shape>(body, names);
}

// The block with the tunnel cut along x from x0 to x1 (past the block's
// ends: through it), every face named "T:f<i>".
ShapePtr tunnelled(double x0, double x1) {
  const double length = x1 - x0;
  const TopoDS_Shape square = BRepPrimAPI_MakeBox(gp_Pnt(x0, 48, 49), length, 3, 3).Shape();
  const TopoDS_Shape round =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x0, 50, 50), gp_Dir(1, 0, 0)), 2.5, length).Shape();
  const TopoDS_Shape tunnel = BRepAlgoAPI_Cut(square, round).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 20, 100, 100).Shape();
  return named(BRepAlgoAPI_Cut(block, tunnel).Shape());
}

// The name of the body's one cylindrical face, empty where it has none.
std::string cylinder_of(const Shape& body) {
  for (int i = 0; i < body.face_count(); ++i) {
    if (BRepAdaptor_Surface(body.face(i)).GetType() == GeomAbs_Cylinder) {
      return body.face_names(i).empty() ? std::string() : body.face_names(i).front();
    }
  }
  return {};
}

// The index of the face carrying `name`, -1 where none does.
int face_named(const Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& own : shape.face_names(i)) {
      if (own == name) {
        return i;
      }
    }
  }
  return -1;
}

void check_filled(const char* what, double x1) {
  using namespace mitcad::geometry;
  const ShapePtr body = tunnelled(-1.0, x1);
  const double before = mass_properties(*body).volume;
  CHECK(before < 20.0 * 100.0 * 100.0 - 1.0);
  const std::string wall = cylinder_of(*body);
  CHECK(!wall.empty());
  if (wall.empty()) {
    return;
  }
  ShapePtr result;
  std::string error;
  try {
    result = delete_faces("F9", *body, {wall});
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  CHECK(result != nullptr);
  if (!result) {
    std::printf("%s: not deleted: %s\n", what, error.c_str());
    return;
  }
  // The block again: its volume, six faces, valid; the wall gone.
  CHECK_NEAR_TOL(mass_properties(*result).volume, 20.0 * 100.0 * 100.0, 1e-9);
  CHECK(result->face_count() == 6);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(face_named(*result, wall) < 0);
}

void test_blind_channel() { check_filled("blind channel", 12.0); }

// A body the import stored (serialize_shape's bytes), every face named
// "T:f<i>": the file's stored bodies carry no names.
ShapePtr stored(const std::filesystem::path& file) {
  std::ifstream in(file, std::ios::binary);
  std::ostringstream data;
  data << in.rdbuf();
  return named(mitcad::geometry::deserialize_shape(data.str())->occt());
}

// A stored body of the state that item `item` of the design made.
struct State {
  long item = 0;
  std::string file;
  ShapePtr body;
};

// Every stored body below the import's folder (I<item>-stored-<k>.shape), by
// item.
std::vector<State> stored_states(const std::filesystem::path& folder) {
  const std::regex name(R"(^I(\d+)-stored-\d+\.shape$)");
  std::vector<State> states;
  for (const auto& entry : std::filesystem::recursive_directory_iterator(folder)) {
    const std::string file = entry.path().filename().string();
    std::smatch match;
    if (entry.is_regular_file() && std::regex_match(file, match, name)) {
      states.push_back({std::strtol(match[1].str().c_str(), nullptr, 10), file, stored(entry.path())});
    }
  }
  std::sort(states.begin(), states.end(), [](const State& a, const State& b) {
    return a.item != b.item ? a.item < b.item : a.file < b.file;
  });
  return states;
}

// A delete of the reported design: its body's faces before and after it and
// the volume it fills, mm3 (reported with two decimals).
struct Reported {
  const char* what;
  int faces_before;
  int faces_after;
  double filled;
};
constexpr Reported kReported[] = {{"the first delete", 50, 47, 5.24}, {"the second delete", 47, 44, 5.32}};
constexpr double kFilledWithin = 0.02;

// The kind of a face's surface, for the output.
const char* kind_of(GeomAbs_SurfaceType type) {
  switch (type) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_BSplineSurface:
    return "B-spline surface";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  default:
    return "other surface";
  }
}

// How far a face's inner point lies from every face of the body after the
// delete where the face is gone there, mm: the channel is 0.6 mm across, a
// face that is left has its points on the boundary.
constexpr double kGone = 0.01;

// The grid of parameters laid over a curved face, and the most of its points
// inside the face that are measured.
constexpr int kGrid = 24;
constexpr std::size_t kMeasured = 15;

// Points inside a face, spread over it: a plane's one inner point, a curved
// face's points of a grid (the one inner point where none of them lies in it).
// One point does not tell for the channel's curved wall: the kernel's choice
// lies at the channel's mouth, 0.003 mm from the faces that close it.
std::vector<gp_Pnt> points_inside(const TopoDS_Face& face, const occ::handle<IntTools_Context>& context) {
  const BRepAdaptor_Surface surface(face);
  std::vector<gp_Pnt> inside;
  if (surface.GetType() != GeomAbs_Plane) {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i < kGrid; ++i) {
      for (int k = 0; k < kGrid; ++k) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / kGrid, v0 + (v1 - v0) * (k + 0.5) / kGrid);
        if (context->IsPointInFace(face, uv)) {
          inside.push_back(surface.Value(uv.X(), uv.Y()));
        }
      }
    }
  }
  if (inside.empty()) {
    gp_Pnt point;
    gp_Pnt2d uv;
    if (BOPTools_AlgoTools3D::PointInFace(face, point, uv, context) == 0) {
      inside.push_back(point);
    }
    return inside;
  }
  if (inside.size() <= kMeasured) {
    return inside;
  }
  std::vector<gp_Pnt> spread;
  for (std::size_t i = 0; i < kMeasured; ++i) {
    spread.push_back(inside[(2 * i + 1) * inside.size() / (2 * kMeasured)]);
  }
  return spread;
}

// The faces of a body that are gone from the boundary of the one after it:
// all of them, and the curved ones.
struct Gone {
  std::vector<std::string> all;
  std::vector<std::string> curved;
};

// The faces of `body` most of whose measured points are off the boundary of
// `after`. The wall the file deleted is the only curved one (the channel's
// other walls are plane strips). By distance and not by the surface's type or
// the side a point lies on, which depend on how the file stores the body. The
// gone faces are printed, and all of them where there is not one curved one.
Gone gone_faces(const char* what, const Shape& body, const Shape& after) {
  // The faces alone: a point inside a solid is at no distance from it.
  TopoDS_Compound boundary;
  BRep_Builder builder;
  builder.MakeCompound(boundary);
  for (int i = 0; i < after.face_count(); ++i) {
    builder.Add(boundary, after.face(i));
  }
  const occ::handle<IntTools_Context> context = new IntTools_Context();
  Gone gone;
  std::vector<std::string> gone_lines;
  std::vector<std::string> left_lines;
  for (int i = 0; i < body.face_count(); ++i) {
    const std::string& name = body.face_names(i).front();
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(body.face(i)).GetType();
    const std::vector<gp_Pnt> points = points_inside(body.face(i), context);
    CHECK(!points.empty());
    if (points.empty()) {
      std::printf("%s: %s (%s): no point inside it found\n", what, name.c_str(), kind_of(type));
      continue;
    }
    std::size_t off = 0;
    double farthest = -1.0;
    gp_Pnt at;
    for (const gp_Pnt& point : points) {
      const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), boundary);
      CHECK(distance.IsDone());
      if (!distance.IsDone()) {
        std::printf("%s: %s (%s): a distance was not found\n", what, name.c_str(), kind_of(type));
        continue;
      }
      if (distance.Value() > kGone) {
        ++off;
      }
      if (distance.Value() > farthest) {
        farthest = distance.Value();
        at = point;
      }
    }
    const bool is_gone = 2 * off > points.size();
    std::ostringstream line;
    line << name << " (" << kind_of(type) << "): " << off << " of " << points.size()
         << " points off the file's faces after it, the farthest " << farthest << " mm, at " << at.X() << ", " << at.Y()
         << ", " << at.Z();
    (is_gone ? gone_lines : left_lines).push_back(line.str());
    if (is_gone) {
      gone.all.push_back(name);
      if (type != GeomAbs_Plane) {
        gone.curved.push_back(name);
      }
    }
  }
  for (const std::string& line : gone_lines) {
    std::printf("%s: gone: %s\n", what, line.c_str());
  }
  if (gone.curved.size() != 1) {
    for (const std::string& line : left_lines) {
      std::printf("%s: left: %s\n", what, line.c_str());
    }
  }
  return gone;
}

// What the delete of each gone face alone gives, for the output of a failure:
// its volume and number of faces beside the file's, or its error.
void print_each_alone(const char* what, const Shape& input, const Shape& after, const std::vector<std::string>& faces) {
  using namespace mitcad::geometry;
  std::printf("%s: the file's body after it: %.6f mm3 (%d faces)\n", what, mass_properties(after).volume,
              after.face_count());
  for (const std::string& face : faces) {
    try {
      const ShapePtr result = delete_faces("F47", input, {face});
      std::printf("%s: %s alone: %.6f mm3 (%d faces)\n", what, face.c_str(), mass_properties(*result).volume,
                  result->face_count());
    } catch (const std::exception& failure) {
      std::printf("%s: %s alone: not deleted: %s\n", what, face.c_str(), failure.what());
    }
  }
}

void check_reported(const Reported& reported, const Shape& input, const Shape& after) {
  using namespace mitcad::geometry;
  const int failures_before = failures;
  const Gone gone = gone_faces(reported.what, input, after);
  CHECK(gone.curved.size() == 1);
  if (gone.curved.size() != 1) {
    std::printf("%s: %zu curved faces are gone from the file's body after it\n", reported.what, gone.curved.size());
    print_each_alone(reported.what, input, after, gone.all);
    return;
  }
  const std::string& wall = gone.curved.front();
  ShapePtr result;
  std::string error;
  try {
    result = delete_faces("F47", input, {wall});
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  CHECK(result != nullptr);
  if (!result) {
    std::printf("%s: %s not deleted: %s\n", reported.what, wall.c_str(), error.c_str());
    print_each_alone(reported.what, input, after, gone.all);
    return;
  }
  const double input_volume = mass_properties(input).volume;
  const double volume = mass_properties(*result).volume;
  const double stored_volume = mass_properties(after).volume;
  std::printf("%s: %.6f mm3 (%d faces); the file's %.6f mm3 (%d faces), %.6f mm3 filled\n", reported.what, volume,
              result->face_count(), stored_volume, after.face_count(), stored_volume - input_volume);
  // Within the history's exact match (1e-5 relative); the change itself
  // within 0.1 %.
  CHECK_NEAR_TOL(volume, stored_volume, 1e-5);
  CHECK(std::abs(volume - stored_volume) <= 1e-3 * std::abs(stored_volume - input_volume));
  CHECK(result->face_count() == after.face_count());
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(face_named(*result, wall) < 0);
  if (failures != failures_before) {
    print_each_alone(reported.what, input, after, gone.all);
  }
}

void test_reported_channel(const std::filesystem::path& folder) {
  using mitcad::geometry::mass_properties;
  const std::vector<State> states = stored_states(folder);
  bool all_found = true;
  for (const Reported& reported : kReported) {
    // The first state after the delete, and the last one before that.
    const State* before = nullptr;
    const State* after = nullptr;
    for (const State& later : states) {
      if (after != nullptr || later.body->face_count() != reported.faces_after) {
        continue;
      }
      const double volume = mass_properties(*later.body).volume;
      for (const State& earlier : states) {
        if (earlier.item < later.item && earlier.body->face_count() == reported.faces_before &&
            std::abs(volume - mass_properties(*earlier.body).volume - reported.filled) <= kFilledWithin) {
          before = &earlier;
          after = &later;
        }
      }
    }
    CHECK(before != nullptr && after != nullptr);
    if (before == nullptr || after == nullptr) {
      std::printf("%s: no states of %d and %d faces with %.2f mm3 between them\n", reported.what,
                  reported.faces_before, reported.faces_after, reported.filled);
      all_found = false;
      continue;
    }
    std::printf("%s: %s to %s\n", reported.what, before->file.c_str(), after->file.c_str());
    check_reported(reported, *before->body, *after->body);
  }
  if (!all_found) {
    for (const State& state : states) {
      std::printf("%s: %d faces, %.6f mm3\n", state.file.c_str(), state.body->face_count(),
                  mass_properties(*state.body).volume);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(delete_channel_wall) {
  // The bodies are read, never changed (T0e).
  mitcad::geometry::enable_input_checks(true);
  if (argc == 3 && std::strcmp(argv[1], "--reported") == 0) {
    test::guarded("test_reported_channel", [&] { test::test_reported_channel(argv[2]); });
  } else if (argc == 1) {
    test::guarded("test_blind_channel", test::test_blind_channel);
  } else {
    std::fprintf(stderr, "usage: delete_channel_wall [--reported <folder>]\n");
    return 2;
  }
  const std::vector<std::string> changes = mitcad::geometry::input_changes();
  for (const std::string& change : changes) {
    std::fprintf(stderr, "input changed: %s\n", change.c_str());
  }
  CHECK(changes.empty());
  if (test::failures == 0) {
    std::puts("test_delete_channel_wall: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
