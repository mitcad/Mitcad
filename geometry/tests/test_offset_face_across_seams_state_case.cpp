// SPDX-License-Identifier: MIT
// Offset of faces across seams on a reported plate's own stored body
// (mitcad#4913), on the case `offset-across-seams-rib-state` of
// MITCAD_GEOMETRY_CASES, written by the import's dump
// (MITCAD_IMPORT_DRESSUPS with MITCAD_IMPORT_DRESSUPS_ITEMS) from a
// reported design: `before.shape`, the body the file stores before its
// offset of faces (MitCad's stored shape bytes, deserialize_shape), and
// `after.shape`, the body it stores after it.
//
// The plate has a rib between two pockets. The rib's two walls meet 45
// degree bevels at its ends, and each bevel meets the pocket's side wall
// through a rounding of 3. The file's offset moves the two walls, the four
// bevels and the four roundings by -0.1 (and, carrying its tangent chain,
// the faces joined smoothly to them). Without the tangent chain MitCad
// takes the route across seams: each group of moved faces is thickened by
// the distance into a cell and the cells are cut from the body. On this
// body the cells were 67.91 and 67.46 mm³ but the cut took only 0.08 mm³
// (mitcad#4826). The test finds the rib's faces by their shape (a planar wall
// with planar neighbours at 45 degrees, each of those meeting a cylinder of
// radius 3 whose axis runs along their common edge; a wall in pieces is
// taken whole). On the file's own state before the offset one end of one
// wall has no bevel: it meets a rounding of 2 and a spline face there
// (mitcad#4974), so the test takes both walls, three bevels and their
// roundings of 3 (1314 mm²; the end's own faces are listed). It moves them
// by -0.1 without the tangent chain, and checks
// that the body loses the cells: the distance times the faces' area, within
// the strips at the steps. The offset's trace is on. Where the faces are
// not found, it prints each pair of faces at 45 degrees with the bevel's
// neighbours and the faces facing a wall found, with theirs.
//
// `test_geometry_booleans offset_face_across_seams_state_case --probe <dump
// folder> <item> [<case folder>]` reads every body of an import's dump
// folder, prints which of them hold the rib's faces, runs the offset on
// the file's stored body (an item's I<item>-stored-<k>, or a fillet's or
// chamfer's T<item>-<n>-after) and the replay's body before the item, and,
// with a case folder given, writes the case there.
//
// cli.offset_across_seams_rib_state (mitcad#4974,
// tools/cli/offset-across-seams-rib-state-test.cmake) does all of it on the
// reported design where MITCAD_F3D_CORPUS has it: the import writing the
// stored bodies before the offset (MITCAD_IMPORT_DRESSUPS_STATES,
// mitcad#6053), this probe writing the case into its own build folder, and this test on
// that case, so that the case need not be stored first.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <filesystem>
#include <fstream>
#include <map>
#include <memory>
#include <optional>
#include <regex>
#include <set>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr const char* kCase = "offset-across-seams-rib-state";
constexpr double kDistance = -0.1;
// The roundings between the bevels and the pockets' side walls, mm.
constexpr double kRounding = 3.0;
// How much the volume change may differ from the cells, relative: the
// strips at the concave edges between wall and bevel and where the rims
// and feet meet the moved faces' steps (2 % on the synthetic bevelled rib
// of test_offset_face_across_seams_rib).
constexpr double kStrips = 0.03;

std::string cases_root() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, "MITCAD_GEOMETRY_CASES") == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv("MITCAD_GEOMETRY_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// A body the import stored (serialize_shape's bytes), null where the file
// is missing or unreadable.
ShapePtr stored(const std::filesystem::path& file) {
  std::ifstream in(file, std::ios::binary);
  if (!in) {
    return nullptr;
  }
  std::ostringstream data;
  data << in.rdbuf();
  try {
    return deserialize_shape(data.str());
  } catch (const std::exception&) {
    return nullptr;
  }
}

// The body with every face named afresh, F1:face<i>: the file's stored
// bodies carry no names of MitCad's features.
ShapePtr named(const TopoDS_Shape& body) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> names;
  for (int i = 1; i <= faces.Extent(); ++i) {
    names.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  return std::make_shared<Shape>(body, names);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// A point in the middle of the face's parameter range and the face's
// normal there, out of the material.
bool middle(const TopoDS_Face& face, gp_Pnt& point, gp_Dir& normal) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face);
  gp_Vec du, dv;
  surface.D1((u0 + u1) / 2.0, (v0 + v1) / 2.0, point, du, dv);
  const gp_Vec n = du.Crossed(dv);
  if (n.Magnitude() < 1e-12) {
    return false;
  }
  normal = gp_Dir(n);
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return true;
}

std::optional<gp_Dir> plane_normal(const TopoDS_Face& face) {
  if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  gp_Pnt point;
  gp_Dir normal;
  if (!middle(face, point, normal)) {
    return std::nullopt;
  }
  return normal;
}

// The faces of `body` that share an edge with each face.
std::vector<std::set<int>> neighbours(const Shape& body) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<std::set<int>> out(static_cast<std::size_t>(body.face_count()));
  for (int e = 1; e <= faces_of.Extent(); ++e) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(faces_of.FindKey(e)))) {
      continue;
    }
    std::vector<int> around;
    for (const TopoDS_Shape& face : faces_of(e)) {
      const int f = body.face_index(face);
      if (f >= 0) {
        around.push_back(f);
      }
    }
    for (int a : around) {
      for (int b : around) {
        if (a != b) {
          out[static_cast<std::size_t>(a)].insert(b);
        }
      }
    }
  }
  return out;
}

// The rib's faces: its walls, their bevels and the roundings beside them.
struct Rib {
  std::vector<std::string> names;
  std::vector<int> faces;
  int walls = 0;
  int bevels = 0;
  int roundings = 0;
  double area = 0.0;
  // The volume the cells take: each face's area times the distance, a
  // rounding's times 1 +- |d| / 2r (its radius grows or shrinks by |d|).
  double cells = 0.0;
  std::string listing;
  // (mitcad#4974) Why the faces round the rib were taken or not: each
  // planar pair at 45 degrees with the bevel's other neighbours, and the
  // faces facing a wall found, with their neighbours.
  std::string diagnosis;
  // (mitcad#4974) The neighbours of each wall with a bevel at one end only:
  // on the file's state before the offset one end of one wall meets a
  // rounding of 2 and a spline face, not a bevel and a rounding of 3.
  std::string ends;
  // Two walls facing each other.
  bool facing = false;

  // Two walls (or more, where a wall is split), four bevels, four roundings.
  bool whole() const { return walls >= 2 && bevels == 4 && roundings == 4; }
  // The reported rib: both walls facing each other, a rounding of 3 beside
  // each bevel, three bevels or four (on the file's state before the offset
  // one end of a wall has none), about 1350 mm² of moved faces (the file's
  // cells were 67.91 and 67.46 mm³ at 0.1; without that end 1314 mm²).
  bool reported() const {
    return facing && walls >= 2 && bevels >= 3 && bevels <= 4 && roundings == bevels && area > 1200.0 &&
           area < 1500.0;
  }
};

// A face in a few words for the diagnosis: its kind, area and sizes.
std::string described(const TopoDS_Face& face, const std::optional<gp_Dir>& height) {
  std::ostringstream out;
  out.setf(std::ios::fixed);
  out.precision(4);
  const BRepAdaptor_Surface surface(face);
  out << "area " << area_of(face);
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    gp_Pnt point;
    gp_Dir normal;
    middle(face, point, normal);
    out << ", plane, normal (" << normal.X() << ", " << normal.Y() << ", " << normal.Z() << ")";
    break;
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder cylinder = surface.Cylinder();
    out << ", cylinder, radius " << cylinder.Radius();
    if (height) {
      out.precision(8);
      out << ", |axis . edge| " << std::abs(cylinder.Axis().Direction().Dot(*height));
    }
    break;
  }
  case GeomAbs_BSplineSurface:
    out << ", spline";
    break;
  case GeomAbs_Torus:
    out << ", torus";
    break;
  default:
    out << ", surface type " << static_cast<int>(surface.GetType());
    break;
  }
  return out.str();
}

// A planar wall with planar neighbours at 45 degrees (its bevels), each of
// which meets a cylinder of radius 3 whose axis runs along their common edge
// (the rounding to the pocket's side wall). A wall split in pieces has a
// bevel at one end of each piece (mitcad#4974: on the reported plate the
// finder that asked for two bevels on one face found only one of the rib's
// two walls).
Rib rib_faces(const Shape& body) {
  const std::vector<std::set<int>> around = neighbours(body);
  const double cos45 = std::sqrt(0.5);
  std::set<int> walls;
  std::set<int> bevels;
  std::set<int> roundings;
  std::ostringstream diagnosis;
  std::ostringstream ends;
  int pairs = 0;
  for (int w = 0; w < body.face_count(); ++w) {
    const std::optional<gp_Dir> wall = plane_normal(body.face(w));
    if (!wall) {
      continue;
    }
    std::vector<int> own_bevels;
    std::vector<int> own_roundings;
    for (int b : around[static_cast<std::size_t>(w)]) {
      const std::optional<gp_Dir> bevel = plane_normal(body.face(b));
      if (!bevel || std::abs(wall->Dot(*bevel) - cos45) > 2e-3) {
        continue;
      }
      const gp_Vec along = gp_Vec(*wall).Crossed(gp_Vec(*bevel));
      if (along.Magnitude() < 1e-9) {
        continue;
      }
      const gp_Dir height(along);
      std::vector<int> beside;
      std::ostringstream others;
      for (int r : around[static_cast<std::size_t>(b)]) {
        if (r == w) {
          continue;
        }
        others << "\n      face " << r << ": " << described(body.face(r), height);
        const BRepAdaptor_Surface surface(body.face(r));
        if (surface.GetType() != GeomAbs_Cylinder) {
          continue;
        }
        const gp_Cylinder cylinder = surface.Cylinder();
        if (std::abs(cylinder.Radius() - kRounding) > 1e-3 ||
            std::abs(cylinder.Axis().Direction().Dot(height)) < 1.0 - 1e-5) {
          continue;
        }
        beside.push_back(r);
      }
      if (!beside.empty()) {
        own_bevels.push_back(b);
        own_roundings.insert(own_roundings.end(), beside.begin(), beside.end());
      }
      if (++pairs <= 40) {
        diagnosis << "  45 degree pair: wall face " << w << " (" << described(body.face(w), std::nullopt)
                  << "), bevel face " << b << " (" << described(body.face(b), std::nullopt) << "), "
                  << (beside.empty() ? "no rounding of 3 along their edge" : "taken")
                  << "; the bevel's other neighbours:" << others.str() << "\n";
      }
    }
    if (!own_bevels.empty()) {
      walls.insert(w);
      bevels.insert(own_bevels.begin(), own_bevels.end());
      roundings.insert(own_roundings.begin(), own_roundings.end());
    }
    if (own_bevels.size() == 1) {
      ends << "  wall face " << w << " (" << described(body.face(w), std::nullopt) << ") has one bevel, face "
           << own_bevels.front() << "; its neighbours:";
      for (int n : around[static_cast<std::size_t>(w)]) {
        ends << "\n      face " << n << ": " << described(body.face(n), std::nullopt);
      }
      ends << "\n";
    }
  }
  bool facing = false;
  for (int a : walls) {
    for (int b : walls) {
      const std::optional<gp_Dir> na = plane_normal(body.face(a));
      const std::optional<gp_Dir> nb = plane_normal(body.face(b));
      facing = facing || (na && nb && na->Dot(*nb) < -1.0 + 1e-6);
    }
  }
  if (pairs > 40) {
    diagnosis << "  (" << pairs - 40 << " more 45 degree pairs)\n";
  }
  // The faces facing a wall found (the rib's other wall), with their
  // neighbours: where the finder missed it, which neighbour is not as it
  // expects.
  for (int w : walls) {
    const std::optional<gp_Dir> wall = plane_normal(body.face(w));
    const double area = area_of(body.face(w));
    for (int o = 0; o < body.face_count(); ++o) {
      const std::optional<gp_Dir> other = plane_normal(body.face(o));
      if (walls.count(o) != 0 || !other || wall->Dot(*other) > -1.0 + 1e-6) {
        continue;
      }
      const double other_area = area_of(body.face(o));
      if (other_area < 0.25 * area || other_area > 4.0 * area) {
        continue;
      }
      diagnosis << "  facing wall face " << w << ": face " << o << " (" << described(body.face(o), std::nullopt)
                << "), its neighbours:";
      for (int n : around[static_cast<std::size_t>(o)]) {
        diagnosis << "\n      face " << n << ": " << described(body.face(n), std::nullopt);
        if (const std::optional<gp_Dir> beside = plane_normal(body.face(n))) {
          diagnosis << ", cos to it " << other->Dot(*beside);
        }
      }
      diagnosis << "\n";
    }
  }
  Rib rib;
  rib.diagnosis = diagnosis.str();
  rib.ends = ends.str();
  rib.facing = facing;
  rib.walls = static_cast<int>(walls.size());
  rib.bevels = static_cast<int>(bevels.size());
  rib.roundings = static_cast<int>(roundings.size());
  const double t = std::abs(kDistance);
  std::ostringstream listing;
  listing.setf(std::ios::fixed);
  listing.precision(4);
  const auto add = [&](int f, const char* kind) {
    const TopoDS_Face& face = body.face(f);
    const double area = area_of(face);
    double cell = area * t;
    gp_Pnt point;
    gp_Dir normal;
    middle(face, point, normal);
    listing << "  " << kind << " face " << f << ": area " << area << ", at (" << point.X() << ", " << point.Y()
            << ", " << point.Z() << "), normal (" << normal.X() << ", " << normal.Y() << ", " << normal.Z()
            << "), " << (face.Orientation() == TopAbs_REVERSED ? "reversed" : "forward");
    if (std::strcmp(kind, "rounding") == 0) {
      const gp_Cylinder cylinder = BRepAdaptor_Surface(face).Cylinder();
      const gp_Vec axis(cylinder.Axis().Direction());
      gp_Vec radial(cylinder.Location(), point);
      radial -= axis * radial.Dot(axis);
      // The normal toward the axis: the material lies outside the
      // cylinder, and moved into it the rounding grows.
      const bool grows = gp_Vec(normal).Dot(radial) < 0.0;
      cell *= grows ? 1.0 + t / (2.0 * cylinder.Radius()) : 1.0 - t / (2.0 * cylinder.Radius());
      listing << ", radius " << cylinder.Radius() << (grows ? ", grows" : ", shrinks");
    }
    listing << "\n";
    rib.faces.push_back(f);
    if (!body.face_names(f).empty()) {
      rib.names.push_back(body.face_names(f).front());
    }
    rib.area += area;
    rib.cells += cell;
  };
  for (int f : walls) {
    add(f, "wall");
  }
  for (int f : bevels) {
    add(f, "bevel");
  }
  for (int f : roundings) {
    add(f, "rounding");
  }
  rib.listing = listing.str();
  return rib;
}

// The offset of the rib's faces without the tangent chain; its volume
// change, null with the error printed where it is refused.
ShapePtr offset_rib(const char* what, const Shape& body, const Rib& rib) {
  const auto start = std::chrono::steady_clock::now();
  try {
    ShapePtr result = offset_faces("F2", body, rib.names, kDistance, false);
    const double seconds =
        std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
    std::printf("%s: %zu faces moved, faces %d (before %d), valid %s, volume change %+.6f (the cells %+.6f, "
                "area %.4f), %.1f s\n",
                what, rib.names.size(), result->face_count(), body.face_count(),
                BRepCheck_Analyzer(result->occt()).IsValid() ? "yes" : "no",
                volume_of(result->occt()) - volume_of(body.occt()), -rib.cells, rib.area, seconds);
    return result;
  } catch (const std::exception& error) {
    std::printf("%s: refused: %s\n", what, error.what());
    return nullptr;
  }
}

void test_reported_state() {
  const std::string root = cases_root();
  if (root.empty()) {
    std::printf("test_reported_state: skipped (MITCAD_GEOMETRY_CASES is not set)\n");
    return;
  }
  const std::filesystem::path folder = std::filesystem::path(root) / kCase;
  if (!std::filesystem::is_directory(folder)) {
    std::printf("test_reported_state: skipped (MITCAD_GEOMETRY_CASES has no such case)\n");
    return;
  }
  const ShapePtr file = stored(folder / "before.shape");
  CHECK(file != nullptr);
  if (!file) {
    return;
  }
  const ShapePtr body = named(file->occt());
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const Rib rib = rib_faces(*body);
  std::printf("the rib's faces:\n%s%s", rib.listing.c_str(), rib.ends.c_str());
  if (!rib.reported()) {
    std::printf("the faces round the rib:\n%s", rib.diagnosis.c_str());
  }
  CHECK(rib.walls >= 2);
  CHECK(rib.bevels >= 3);
  CHECK(rib.roundings == rib.bevels);
  CHECK(rib.names.size() == static_cast<std::size_t>(rib.walls + rib.bevels + rib.roundings));
  // Both walls, about 1350 mm² of moved faces (the file's cells were 67.91
  // and 67.46).
  CHECK(rib.reported());
  const ShapePtr result = offset_rib("the stored body", *body, rib);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  // The cells cut with their whole volume (port patch 4974) and the five
  // walls at sharp edges taken away. Two of those walls stand at the top
  // ends of one rib wall, against the torus rounding the rib's top; that
  // torus is tangent to a moved rounding of 3, and the defeaturing closes
  // the gap there only when it does not grow the torus across that tangent
  // side (port patch 5018, mitcad#5018): without it this check fails.
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(result->occt()) - volume_of(body->occt()), -rib.cells, kStrips);
  // For comparison only: the file's own offset carries its tangent chain
  // (the walls, bevels and corner roundings round both pockets) and so
  // changes the volume by more.
  if (const ShapePtr after = stored(folder / "after.shape")) {
    std::printf("the file's own offset (with its tangent chain) changed the volume by %+.6f\n",
                volume_of(after->occt()) - volume_of(file->occt()));
  }
}

// One body of the dump folder: its file, the item and kind it was written
// for (I<item>-stored-<k>, I<item>-replay-<k>, T<item>-<n>[-before|-after]).
struct Dumped {
  std::filesystem::path file;
  long item = -1;
  std::string kind;
  ShapePtr body;
  Rib rib;
};

int probe(int argc, char** argv) {
  if (argc < 4) {
    std::printf("usage: offset_face_across_seams_state_case --probe <dump folder> <item> [<case folder>]\n");
    return 2;
  }
  const std::filesystem::path dump(argv[2]);
  const long item = std::strtol(argv[3], nullptr, 10);
  const std::regex named_item(R"(^I(\d+)-(stored|replay)-\d+\.shape$)");
  const std::regex failed_item(R"(^T(\d+)-\d+(-before|-after)?\.shape$)");
  std::vector<Dumped> bodies;
  if (!std::filesystem::is_directory(dump)) {
    std::printf("probe: no folder %s\n", dump.string().c_str());
    return 2;
  }
  for (const auto& entry : std::filesystem::recursive_directory_iterator(dump)) {
    if (!entry.is_regular_file()) {
      continue;
    }
    const std::string name = entry.path().filename().string();
    std::smatch m;
    Dumped d;
    d.file = entry.path();
    if (std::regex_match(name, m, named_item)) {
      d.item = std::strtol(m[1].str().c_str(), nullptr, 10);
      d.kind = m[2].str();
    } else if (std::regex_match(name, m, failed_item)) {
      d.item = std::strtol(m[1].str().c_str(), nullptr, 10);
      d.kind = m[2].matched ? "failed" + m[2].str() : "failed-input";
    } else {
      continue;
    }
    bodies.push_back(d);
  }
  std::sort(bodies.begin(), bodies.end(), [](const Dumped& a, const Dumped& b) { return a.file < b.file; });
  // The file's own states after an item: an item taken writes them as
  // I<item>-stored-<k>, a fillet or chamfer as T<item>-<n>-after (mitcad#4974:
  // on the reported plate the state after item 68, the one before the
  // offset, was there only as T68-…-after).
  const auto file_state = [](const Dumped& d) { return d.kind == "stored" || d.kind == "failed-after"; };
  const Dumped* stored_before = nullptr;
  const Dumped* replay_before = nullptr;
  const Dumped* failed_before = nullptr;
  // The newest of the file's states before the item, the largest body
  // (its rib's faces in words where none holds the whole rib).
  const Dumped* nearest = nullptr;
  for (Dumped& d : bodies) {
    const ShapePtr file = stored(d.file);
    if (!file) {
      std::printf("%s: unreadable\n", d.file.filename().string().c_str());
      continue;
    }
    d.body = named(file->occt());
    d.rib = rib_faces(*d.body);
    std::printf("%s: item %ld %s, %d faces, volume %.6f, valid %s, rib walls %d bevels %d roundings %d area %.4f\n",
                d.file.filename().string().c_str(), d.item, d.kind.c_str(), d.body->face_count(),
                volume_of(d.body->occt()), BRepCheck_Analyzer(d.body->occt()).IsValid() ? "yes" : "no", d.rib.walls,
                d.rib.bevels, d.rib.roundings, d.rib.area);
    if (file_state(d) && d.item < item &&
        (!nearest || d.item > nearest->item ||
         (d.item == nearest->item && d.body->face_count() > nearest->body->face_count()))) {
      nearest = &d;
    }
    if (!d.rib.reported()) {
      continue;
    }
    if (file_state(d) && d.item < item && (!stored_before || d.item >= stored_before->item)) {
      stored_before = &d;
    } else if (d.kind == "replay" && d.item < item && (!replay_before || d.item >= replay_before->item)) {
      replay_before = &d;
    } else if (d.kind == "failed-before" && d.item == item) {
      failed_before = &d;
    }
  }
  if (!stored_before && !failed_before && nearest) {
    std::printf("no state before item %ld holds the rib's faces; the faces round the rib in %s:\n%s", item,
                nearest->file.filename().string().c_str(), nearest->rib.diagnosis.c_str());
  }
  // The file's stored body after the item: of the item's stored bodies, the
  // one nearest in volume to the body before it.
  const Dumped* stored_after = nullptr;
  const Dumped* before_any = stored_before != nullptr ? stored_before : failed_before;
  if (before_any) {
    const double v = volume_of(before_any->body->occt());
    for (const Dumped& d : bodies) {
      if (d.body && file_state(d) && d.item == item &&
          (!stored_after || std::abs(volume_of(d.body->occt()) - v) <
                                std::abs(volume_of(stored_after->body->occt()) - v))) {
        stored_after = &d;
      }
    }
  }
  for (const Dumped* d : {stored_before, failed_before, replay_before}) {
    if (!d) {
      continue;
    }
    const std::string what = d->file.filename().string();
    std::printf("== %s (%s before item %ld): the rib's faces\n%s%s", what.c_str(), d->kind.c_str(), item,
                d->rib.listing.c_str(), d->rib.ends.c_str());
    std::fflush(stdout);
    offset_rib(what.c_str(), *d->body, d->rib);
    std::fflush(stdout);
  }
  if (stored_after && before_any) {
    std::printf("the file's own offset: %s, volume change %+.6f\n", stored_after->file.filename().string().c_str(),
                volume_of(stored_after->body->occt()) - volume_of(before_any->body->occt()));
  }
  if (argc > 4 && before_any) {
    const std::filesystem::path out = std::filesystem::path(argv[4]) / kCase;
    std::filesystem::create_directories(out);
    std::filesystem::copy_file(before_any->file, out / "before.shape",
                               std::filesystem::copy_options::overwrite_existing);
    if (stored_after) {
      std::filesystem::copy_file(stored_after->file, out / "after.shape",
                                 std::filesystem::copy_options::overwrite_existing);
    }
    std::printf("the case written to %s (before: %s)\n", out.string().c_str(),
                before_any->file.filename().string().c_str());
  }
  return 0;
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(offset_face_across_seams_state_case) {
  // The offset's trace (stderr): the chosen faces' edges, each cell's
  // volume, where it lies against the body, the body less the cells and,
  // where that took too little, why.
#ifdef _WIN32
  _putenv_s("MITCAD_IMPORT_TRACE", "1");
#else
  setenv("MITCAD_IMPORT_TRACE", "1", 1);
#endif
  if (argc > 1 && std::strcmp(argv[1], "--probe") == 0) {
    return test::probe(argc, argv);
  }
  test::guarded("test_reported_state", test::test_reported_state);
  if (test::failures == 0) {
    std::puts("test_offset_face_across_seams_state_case: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
