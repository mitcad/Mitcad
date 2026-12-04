// SPDX-License-Identifier: MIT
// Reference Geometry collections (mitcad#3360, cloud report #1122): whole
// solids, faces and curves of several bodies gathered as one body, a
// compound that is never sewn or fused, and written to STEP with the
// body's name and every member.
//
// - edge_copies: a cylinder's circular top edge and a box's edge copied as
//   free curves, each apart, with their lengths and places; the bodies
//   are left as they were; a name that is no edge of the body, and no
//   names, are refused in words. free_curve_count counts free curves only.
// - A collection of a box's copy (a solid), another box's top face and
//   the cylinder's circle: a solid body kind, one free curve, and written
//   to STEP alone (the selected body) and with the design's other bodies
//   (the whole design, the source bodies present): one product named
//   BC_001 holding a solid, a surface model and a curve set; read back
//   (OCCT's reader and MitCad's), the body named BC_001 with its solid's
//   volume, its face's area and its curve's length, where they were.
// - A collection of two faces and one of curves only, each written alone
//   and with the design: the name and the geometry kept.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <STEPControl_Reader.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/edge_copies.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/io/step.hpp"

namespace test {
namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kCircle = 2.0 * kPi * 5.0;

ShapePtr primitive(const std::string& feature, mitcad::geometry::PrimitiveKind kind, const gp_Pnt& origin,
                   double a, double b, double c) {
  mitcad::geometry::PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = origin;
  spec.kind = kind;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return mitcad::geometry::primitive(spec);
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum what, TopAbs_ShapeEnum outside = TopAbs_SHAPE) {
  int n = 0;
  for (TopExp_Explorer it(shape, what, outside); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The free curves: their number and total length, and the faces outside
// solids: their total area.
struct Loose {
  int curves = 0;
  double length = 0.0;
  double face_area = 0.0;
  double solid_volume = 0.0;
  int solids = 0;
};

Loose loose(const TopoDS_Shape& shape) {
  Loose out;
  for (TopExp_Explorer it(shape, TopAbs_EDGE, TopAbs_FACE); it.More(); it.Next()) {
    ++out.curves;
    GProp_GProps props;
    BRepGProp::LinearProperties(it.Current(), props);
    out.length += props.Mass();
  }
  for (TopExp_Explorer it(shape, TopAbs_FACE, TopAbs_SOLID); it.More(); it.Next()) {
    out.face_area += area(it.Current());
  }
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++out.solids;
    out.solid_volume += volume(it.Current());
  }
  return out;
}

// The name of an edge of the shape whose curve is of `type`, or empty.
std::string edge_of(const Shape& shape, GeomAbs_CurveType type) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (shape.edge_name(i).empty() || BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    if (BRepAdaptor_Curve(shape.edge(i)).GetType() == type) {
      return shape.edge_name(i);
    }
  }
  return std::string();
}

std::string read_text(const std::string& path) {
  std::ifstream in(path, std::ios::binary);
  std::ostringstream text;
  text << in.rdbuf();
  return text.str();
}

std::size_t occurrences(const std::string& text, const std::string& what) {
  std::size_t n = 0;
  for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) {
    ++n;
  }
  return n;
}

// The whole file as OCCT's reader transfers it.
TopoDS_Shape read_back(const std::string& path) {
  STEPControl_Reader reader;
  if (reader.ReadFile(path.c_str()) != IFSelect_RetDone) {
    return TopoDS_Shape();
  }
  reader.TransferRoots();
  return reader.OneShape();
}

const mitcad::io::Body* named(const std::vector<mitcad::io::Body>& bodies, const std::string& name) {
  for (const mitcad::io::Body& body : bodies) {
    if (body.name == name) {
      return &body;
    }
  }
  return nullptr;
}

bool throws(const Shape& shape, const std::vector<std::string>& edges) {
  try {
    mitcad::geometry::edge_copies(shape, edges);
  } catch (const std::exception&) {
    return true;
  }
  return false;
}

// What a collection holds, to check it after a STEP round trip.
struct Expected {
  int solids = 0;
  double volume = 0.0;
  double face_area = 0.0;
  int curves = 0;
  double length = 0.0;
};

void check_loose(const TopoDS_Shape& shape, const Expected& expected, const std::string& what) {
  const Loose found = loose(shape);
  const bool same = found.solids == expected.solids && near(found.solid_volume, expected.volume, 1e-6) &&
                    near(found.face_area, expected.face_area, 1e-6) && found.curves == expected.curves &&
                    near(found.length, expected.length, 1e-6);
  if (!same) {
    std::fprintf(stderr,
                 "%s: %d solids of %.6f mm3, faces of %.6f mm2, %d curves of %.6f mm; expected %d, %.6f, %.6f, "
                 "%d, %.6f\n",
                 what.c_str(), found.solids, found.solid_volume, found.face_area, found.curves, found.length,
                 expected.solids, expected.volume, expected.face_area, expected.curves, expected.length);
  }
  CHECK(same);
}

// Writes the collection alone (the selected body) and with the source
// bodies (the whole design), checks the files' structure and reads them
// back.
void check_written(const std::string& dir, const std::string& stem, const mitcad::io::Body& collection,
                   const std::vector<mitcad::io::Body>& sources, const Expected& expected, bool curve_set,
                   bool surface_model, bool solid) {
  const std::string alone = dir + "/" + stem + "-alone.step";
  mitcad::io::write_step(alone, {collection});
  std::vector<mitcad::io::Body> all = sources;
  all.push_back(collection);
  mitcad::io::StepTree tree;
  tree.definitions.resize(1);
  tree.definitions[0].bodies = all;
  const std::string design = dir + "/" + stem + "-design.step";
  mitcad::io::write_step_tree(design, tree);
  std::vector<std::string> paths = {alone, design};
  // With curves, also alone in a component placed by the design beside
  // the sources: a product of its own with its name, in the component's.
  if (curve_set) {
    mitcad::io::StepTree placed;
    placed.definitions.resize(2);
    placed.definitions[0].bodies = sources;
    placed.definitions[0].instances = {mitcad::io::StepTree::Instance{1, mitcad::io::Placement{}}};
    placed.definitions[1].name = "Ports";
    placed.definitions[1].bodies = {collection};
    paths.push_back(dir + "/" + stem + "-component.step");
    mitcad::io::write_step_tree(paths.back(), placed);
  }

  for (const std::string& path : paths) {
    const std::string text = read_text(path);
    // Alone, and beside other bodies when it has curves, it is a product
    // of its own named after it; a collection of faces only shares the
    // design's one part with the other bodies there, its pieces named
    // after it (mitcad#2958).
    const std::string product = "PRODUCT('" + collection.name + "'";
    const std::size_t products = occurrences(text, product);
    if (path == alone || curve_set) {
      if (products != 1) {
        std::fprintf(stderr, "%s: %zu products named %s\n", path.c_str(), products, collection.name.c_str());
      }
      CHECK(products == 1);
    } else {
      CHECK(occurrences(text, "'" + collection.name + "'") > 0);
    }
    CHECK((occurrences(text, "GEOMETRIC_CURVE_SET") > 0) == curve_set);
    CHECK((occurrences(text, "SHELL_BASED_SURFACE_MODEL") > 0) == surface_model);
    if (solid) {
      CHECK(occurrences(text, "MANIFOLD_SOLID_BREP") > 0);
    }
    // MitCad's reader: the body by its name, with all its members.
    const std::vector<mitcad::io::Body> read = mitcad::io::read_step(path);
    const mitcad::io::Body* body = named(read, collection.name);
    CHECK(body != nullptr);
    if (body != nullptr) {
      check_loose(body->shape, expected, path + " (" + collection.name + ")");
    }
  }
  // OCCT's reader: the file alone holds the collection's geometry.
  check_loose(read_back(alone), expected, alone + " (OCCT's reader)");
}

int run(const std::string& dir) {
  using mitcad::geometry::PrimitiveKind;
  std::filesystem::create_directories(dir);
  const ShapePtr block = primitive("F1", PrimitiveKind::Box, gp_Pnt(0, 0, 0), 10, 10, 10);
  const ShapePtr plate = primitive("F2", PrimitiveKind::Box, gp_Pnt(0, 30, 0), 10, 10, 4);
  const ShapePtr cylinder = primitive("F3", PrimitiveKind::Cylinder, gp_Pnt(30, 0, 0), 5, 0, 10);

  // Copies of edges: a circle and a line, free curves apart.
  const std::string circle = edge_of(*cylinder, GeomAbs_Circle);
  const std::string line = edge_of(*block, GeomAbs_Line);
  CHECK(!circle.empty() && !line.empty());
  const int cylinder_edges = cylinder->edge_count();
  const ShapePtr circle_copy = mitcad::geometry::edge_copies(*cylinder, {circle});
  CHECK(count(circle_copy->occt(), TopAbs_FACE) == 0);
  CHECK(mitcad::geometry::free_curve_count(*circle_copy) == 1);
  CHECK(loose(circle_copy->occt()).curves == 1);
  CHECK_NEAR(loose(circle_copy->occt()).length, kCircle);
  CHECK(mitcad::geometry::body_kind(circle_copy->occt()) == mitcad::geometry::BodyKind::Empty);
  CHECK(throws(*block, {}));
  CHECK(throws(*block, {"E{F9:top|F9:side0}"}));
  // The sources are as they were.
  CHECK(cylinder->edge_count() == cylinder_edges);
  CHECK(mitcad::geometry::free_curve_count(*cylinder) == 0);
  CHECK(mitcad::geometry::free_curve_count(*block) == 0);

  // A mixed collection: the block's copy (as a whole body is copied), the
  // plate's top face and the cylinder's circle.
  const Shape block_copy(BRepBuilderAPI_Copy(block->occt(), true, false).Shape());
  const std::vector<int> tops = plate->find_faces("F2:top");
  CHECK(tops.size() == 1);
  if (tops.size() != 1) {
    return failures;
  }
  const Shape top_copy(BRepBuilderAPI_Copy(plate->face(tops.front()), true, false).Shape());
  const ShapePtr mixed = mitcad::geometry::compound({&block_copy, &top_copy, circle_copy.get()});
  CHECK(mitcad::geometry::body_kind(mixed->occt()) == mitcad::geometry::BodyKind::Solid);
  CHECK(mitcad::geometry::free_curve_count(*mixed) == 1);
  CHECK(count(mixed->occt(), TopAbs_SOLID) == 1);

  const std::vector<mitcad::io::Body> sources = {mitcad::io::Body{"Block", block->occt(), {}, {}, {}},
                                                 mitcad::io::Body{"Plate", plate->occt(), {}, {}, {}},
                                                 mitcad::io::Body{"Cylinder", cylinder->occt(), {}, {}, {}}};
  check_written(dir, "mixed", mitcad::io::Body{"BC_001", mixed->occt(), {}, {}, {}}, sources,
                Expected{1, 1000.0, 100.0, 1, kCircle}, true, true, true);

  // Faces only: the plate's top and the block's top, side by side.
  const std::vector<int> block_tops = block->find_faces("F1:top");
  CHECK(block_tops.size() == 1);
  if (block_tops.size() == 1) {
    const Shape block_top(BRepBuilderAPI_Copy(block->face(block_tops.front()), true, false).Shape());
    const ShapePtr faces = mitcad::geometry::compound({&block_top, &top_copy});
    check_written(dir, "faces", mitcad::io::Body{"BC_002", faces->occt(), {}, {}, {}}, sources,
                  Expected{0, 0.0, 200.0, 0, 0.0}, false, true, false);
  }

  // Curves only: the circle and a line of the block, apart.
  const ShapePtr line_copy = mitcad::geometry::edge_copies(*block, {line});
  const ShapePtr curves = mitcad::geometry::compound({circle_copy.get(), line_copy.get()});
  CHECK(mitcad::geometry::free_curve_count(*curves) == 2);
  check_written(dir, "curves", mitcad::io::Body{"BC_003", curves->occt(), {}, {}, {}}, sources,
                Expected{0, 0.0, 0.0, 2, kCircle + 10.0}, true, false, false);

  // Writing left the shapes as they were.
  CHECK(mitcad::geometry::free_curve_count(*mixed) == 1);
  CHECK_NEAR(volume(block->occt()), 1000.0);
  return failures;
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(reference_collection) {
  const std::string dir = argc > 1 ? argv[1] : "reference-collection";
  return test::run(dir);
}
