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
//   volume, its face's area and its curve's length, where they were (the
//   centre of each within 1e-6 mm).
// - A collection of two faces and one of curves only, each written alone
//   and with the design: the name, the geometry and its place kept.
// - mitcad#3441: a collection of faces only, and one of a solid and a
//   face, alone in a component whose definition asks for it, is a product
//   named after the body (read back by that name); not asked for, the
//   component's part takes the component's name as before. A copy of an
//   edge named after its feature and the edge is "E{<curve>|<curve>}", a
//   name a transform with an instance's name, a compound and a stored
//   shape carry, and by which find_edges and curves_of (a path's and
//   Project's reading) find the one curve where it is.
// - mitcad#3475: the curves' own names read (free_curve_names) and set
//   again (with_free_curve_names) on the collection's B-rep data read
//   back, as a detached reference keeps them: found where they were, the
//   faces' names as they are; not one name per curve, or a name twice,
//   refused.
// - mitcad#6374: free_edge_copy, one open edge of a surface body copied by
//   its opening and a point on it: a straight one of a square sheet and the
//   round one of a disc, found by the copy's name, with its length, the
//   sheet left as it was; an opening the sheet does not have, and one
//   without a point that picks four edges, refused.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>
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
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/edge_copies.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/transform.hpp"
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

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum what, TopAbs_ShapeEnum outside = TopAbs_SHAPE) {
  int n = 0;
  for (TopExp_Explorer it(shape, what, outside); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The free curves: their number and total length, the faces outside solids:
// their total area, and the solids: their number and total volume; of each of
// the three their common centre (the origin where there are none).
struct Loose {
  int curves = 0;
  double length = 0.0;
  double face_area = 0.0;
  double solid_volume = 0.0;
  int solids = 0;
  gp_XYZ curve_centre{0.0, 0.0, 0.0};
  gp_XYZ face_centre{0.0, 0.0, 0.0};
  gp_XYZ solid_centre{0.0, 0.0, 0.0};
};

Loose loose(const TopoDS_Shape& shape) {
  Loose out;
  const auto add = [](const GProp_GProps& props, double& total, gp_XYZ& moment) {
    total += props.Mass();
    moment += props.CentreOfMass().XYZ() * props.Mass();
  };
  for (TopExp_Explorer it(shape, TopAbs_EDGE, TopAbs_FACE); it.More(); it.Next()) {
    ++out.curves;
    GProp_GProps props;
    BRepGProp::LinearProperties(it.Current(), props);
    add(props, out.length, out.curve_centre);
  }
  for (TopExp_Explorer it(shape, TopAbs_FACE, TopAbs_SOLID); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    add(props, out.face_area, out.face_centre);
  }
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++out.solids;
    GProp_GProps props;
    BRepGProp::VolumeProperties(it.Current(), props);
    add(props, out.solid_volume, out.solid_centre);
  }
  const auto centre = [](double total, gp_XYZ& moment) {
    if (total > 0.0) {
      moment /= total;
    }
  };
  centre(out.length, out.curve_centre);
  centre(out.face_area, out.face_centre);
  centre(out.solid_volume, out.solid_centre);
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

// What a collection holds, to check it after a STEP round trip.
struct Expected {
  int solids = 0;
  double volume = 0.0;
  double face_area = 0.0;
  int curves = 0;
  double length = 0.0;
};

// `before`: what the collection held before it was written, for the places.
void check_loose(const TopoDS_Shape& shape, const Expected& expected, const Loose& before,
                 const std::string& what) {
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
  const auto placed = [&what](const char* members, const gp_XYZ& at, const gp_XYZ& expected_at) {
    const double off = (at - expected_at).Modulus();
    if (off > 1e-6) {
      std::fprintf(stderr, "%s: the %s about (%.9f, %.9f, %.9f), not (%.9f, %.9f, %.9f)\n",
                   what.c_str(), members, at.X(), at.Y(), at.Z(), expected_at.X(), expected_at.Y(),
                   expected_at.Z());
    }
    return off <= 1e-6;
  };
  CHECK(placed("curves", found.curve_centre, before.curve_centre));
  CHECK(placed("faces", found.face_centre, before.face_centre));
  CHECK(placed("solids", found.solid_centre, before.solid_centre));
}

// Writes the collection alone (the selected body) and with the source
// bodies (the whole design), checks the files' structure and reads them
// back.
void check_written(const std::string& dir, const std::string& stem, const mitcad::io::Body& collection,
                   const std::vector<mitcad::io::Body>& sources, const Expected& expected, bool curve_set,
                   bool surface_model, bool solid) {
  const Loose before = loose(collection.shape);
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
      check_loose(body->shape, expected, before, path + " (" + collection.name + ")");
    }
  }
  // OCCT's reader: the file alone holds the collection's geometry.
  check_loose(read_back(alone), expected, before, alone + " (OCCT's reader)");
}

// The edges of the shape the name resolves to, and their curves as a path
// and Project read them (curves_of): one line from `from` to `to`.
void check_line(const Shape& shape, const std::string& name, const gp_Pnt& from, const gp_Pnt& to,
                const std::string& what) {
  const std::vector<int> found = shape.find_edges(name);
  CHECK(found.size() == 1);
  const std::vector<mitcad::geometry::ModelCurve> curves = mitcad::geometry::curves_of(shape, name);
  const bool line = curves.size() == 1 && curves.front().kind == mitcad::geometry::ModelCurveKind::Line;
  const bool placed = line && ((curves.front().start.Distance(from) < 1e-9 && curves.front().end.Distance(to) < 1e-9) ||
                               (curves.front().start.Distance(to) < 1e-9 && curves.front().end.Distance(from) < 1e-9));
  if (found.size() != 1 || !placed) {
    std::fprintf(stderr, "%s: %s finds %zu edges, %zu curves\n", what.c_str(), name.c_str(), found.size(),
                 curves.size());
  }
  CHECK(placed);
}

// Free curves' own names (mitcad#3441): a copy of a block's edge named
// after its feature and the edge is "E{<curve>|<curve>}"; the name is
// carried by a transform with an instance's name (moved and in place), a
// compound beside a solid and a face, and a stored shape read back, and a
// path and Project find the curve by it, where it is now.
void check_curve_names(const Shape& block, const Shape& solid, const Shape& face) {
  using mitcad::geometry::make_edge_name;
  const std::vector<int> lines = block.find_edges("E{F1:side0|F1:top}");
  CHECK(lines.size() == 1);
  if (lines.size() != 1) {
    return;
  }
  const std::string edge = block.edge_name(lines.front());
  const TopoDS_Edge& source = block.edge(lines.front());
  const gp_Pnt from = BRep_Tool::Pnt(TopExp::FirstVertex(source));
  const gp_Pnt to = BRep_Tool::Pnt(TopExp::LastVertex(source));
  const std::string curve = "F9:curve(" + edge + ")";
  const ShapePtr copy = mitcad::geometry::edge_copies(block, {edge}, {curve});
  CHECK(copy->edge_count() == 1);
  CHECK(copy->edge_name(0) == make_edge_name(curve, curve));
  check_line(*copy, make_edge_name(curve, curve), from, to, "the copy");
  // Without names, as before: a free curve without a name.
  const ShapePtr unnamed = mitcad::geometry::edge_copies(block, {edge});
  CHECK(unnamed->edge_name(0).empty());
  // A name for each copy, each its own.
  CHECK(throws_with([&] { mitcad::geometry::edge_copies(block, {edge}, {curve, curve}); },
                    "a name for each copy is needed"));
  CHECK(throws_with([&] { mitcad::geometry::edge_copies(block, {edge, edge}, {curve, curve}); },
                    "each copy needs a name of its own"));

  // In place in the feature's own component (an instance's name only),
  // and moved by another component's occurrence.
  const std::string inst1 = "F9:inst1(" + curve + ")";
  const ShapePtr in_place = mitcad::geometry::transform_shape(*copy, mitcad::geometry::Affine{}, "F9:inst1");
  check_line(*in_place, make_edge_name(inst1, inst1), from, to, "in place");
  mitcad::geometry::Affine up;
  up.translation = {0, 0, 20};
  const std::string inst2 = "F9:inst2(" + curve + ")";
  const ShapePtr moved = mitcad::geometry::transform_shape(*copy, up, "F9:inst2");
  const gp_Pnt from_up(from.X(), from.Y(), from.Z() + 20);
  const gp_Pnt to_up(to.X(), to.Y(), to.Z() + 20);
  check_line(*moved, make_edge_name(inst2, inst2), from_up, to_up, "moved");
  CHECK(moved->find_edges(make_edge_name(inst1, inst1)).empty());

  // One body with a solid and a face: both curves keep their names.
  const ShapePtr collection = mitcad::geometry::compound({&solid, &face, in_place.get(), moved.get()});
  CHECK(mitcad::geometry::free_curve_count(*collection) == 2);
  check_line(*collection, make_edge_name(inst1, inst1), from, to, "the collection");
  check_line(*collection, make_edge_name(inst2, inst2), from_up, to_up, "the collection");
  // The faces' edges keep the names they had.
  for (int i = 0; i < solid.edge_count(); ++i) {
    if (!solid.edge_name(i).empty()) {
      CHECK(collection->find_edges(solid.edge_name(i)).size() == 1);
    }
  }

  // Stored and read back (a design's results saved with it).
  const ShapePtr stored = mitcad::geometry::deserialize_shape(mitcad::geometry::serialize_shape(*collection));
  check_line(*stored, make_edge_name(inst1, inst1), from, to, "read back");
  check_line(*stored, make_edge_name(inst2, inst2), from_up, to_up, "read back");

  // Kept as a detached reference keeps it (mitcad#3475): its B-rep data
  // read back has the curves without names; their names, read before, set
  // again name them as they were, the faces as they are.
  const std::vector<std::string> kept = mitcad::geometry::free_curve_names(*collection);
  CHECK(kept.size() == 2);
  if (kept.size() != 2) {
    return;
  }
  CHECK(std::find(kept.begin(), kept.end(), inst1) != kept.end());
  CHECK(std::find(kept.begin(), kept.end(), inst2) != kept.end());
  const std::string data = mitcad::geometry::brep_data(collection->occt());
  const ShapePtr read =
      mitcad::geometry::import_body(mitcad::geometry::read_brep_data(data.data(), data.size()), "F9", 0);
  CHECK(read->find_edges(make_edge_name(inst1, inst1)).empty());
  CHECK(mitcad::geometry::free_curve_names(*read) == std::vector<std::string>(2));
  const ShapePtr named = mitcad::geometry::with_free_curve_names(*read, kept);
  check_line(*named, make_edge_name(inst1, inst1), from, to, "detached");
  check_line(*named, make_edge_name(inst2, inst2), from_up, to_up, "detached");
  CHECK(mitcad::geometry::free_curve_names(*named) == kept);
  CHECK(named->face_count() == read->face_count());
  for (int i = 0; i < read->face_count() && i < named->face_count(); ++i) {
    CHECK(named->face_names(i) == read->face_names(i));
  }
  // The shape it was given is left as it was.
  CHECK(read->find_edges(make_edge_name(inst1, inst1)).empty());
  // Not one name per curve, or one name twice: refused in words.
  CHECK(throws_with([&] { mitcad::geometry::with_free_curve_names(*read, {inst1}); },
                    "2 free curves, 1 names are given"));
  CHECK(throws_with([&] { mitcad::geometry::with_free_curve_names(*read, {inst1, inst1}); },
                    "two free curves are given the same name"));
  // An empty name leaves that curve without one.
  const ShapePtr one = mitcad::geometry::with_free_curve_names(*read, {kept[0], std::string()});
  CHECK(one->find_edges(make_edge_name(kept[0], kept[0])).size() == 1);
  CHECK(mitcad::geometry::free_curve_names(*one)[1].empty());
}

// A collection of faces only (or of a solid and faces) alone in a
// component (mitcad#3441): asked for, a product of its own named after the
// body, in the component's; not asked for, the component's part is named
// after the component, as an ordinary body alone in a component is.
void check_body_product(const std::string& dir, const mitcad::io::Body& collection,
                        const std::vector<mitcad::io::Body>& sources) {
  for (const bool asked : {true, false}) {
    mitcad::io::StepTree placed;
    placed.definitions.resize(2);
    placed.definitions[0].bodies = sources;
    placed.definitions[0].instances = {mitcad::io::StepTree::Instance{1, mitcad::io::Placement{}}};
    placed.definitions[1].name = "Ports";
    placed.definitions[1].bodies = {collection};
    placed.definitions[1].body_product = asked;
    const std::string path = dir + "/faces-component" + (asked ? "" : "-ordinary") + ".step";
    mitcad::io::write_step_tree(path, placed);
    const std::string text = read_text(path);
    const std::size_t own = occurrences(text, "PRODUCT('" + collection.name + "'");
    const std::size_t component = occurrences(text, "PRODUCT('Ports'");
    if (own != (asked ? 1U : 0U) || component != 1) {
      std::fprintf(stderr, "%s: %zu products named %s, %zu named Ports\n", path.c_str(), own,
                   collection.name.c_str(), component);
    }
    CHECK(own == (asked ? 1U : 0U));
    CHECK(component == 1);
    if (asked) {
      // Read back by its name, with its faces.
      const std::vector<mitcad::io::Body> read = mitcad::io::read_step(path);
      const mitcad::io::Body* body = named(read, collection.name);
      CHECK(body != nullptr);
      if (body != nullptr) {
        CHECK_NEAR(loose(body->shape).face_area, loose(collection.shape).face_area);
      }
    }
  }
}

// One open edge copied (mitcad#6374).
void check_free_edge_copy(const Shape& plate, const Shape& cylinder) {
  const std::string name = "E{F9:open_edge|F9:open_edge}";
  // The plate's top as a surface of its own: four open edges, 10 each.
  const ShapePtr sheet = mitcad::geometry::offset_surface("F8", plate, {"F2:top"}, 0.0, false);
  mitcad::geometry::OpeningEdges opening;
  CHECK(throws_with([&] { mitcad::geometry::free_edge_copy(*sheet, opening, "F9:open_edge"); },
                    "the opening picks 4 edges, not one"));
  opening.at = {gp_Pnt(5, 30, 4)};
  const ShapePtr straight = mitcad::geometry::free_edge_copy(*sheet, opening, "F9:open_edge");
  CHECK(count(straight->occt(), TopAbs_FACE) == 0);
  CHECK(mitcad::geometry::free_curve_count(*straight) == 1);
  CHECK_NEAR(loose(straight->occt()).length, 10.0);
  const std::vector<int> found = straight->find_edges(name);
  CHECK(found.size() == 1);
  if (found.size() == 1) {
    const BRepAdaptor_Curve curve(straight->edge(found.front()));
    CHECK(curve.GetType() == GeomAbs_Line);
    const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2);
    CHECK(middle.Distance(gp_Pnt(5, 30, 4)) < 1.0e-9);
  }
  opening.index = 1;
  // (The sheet has one opening.)
  CHECK(throws_with([&] { mitcad::geometry::free_edge_copy(*sheet, opening, "F9:open_edge"); },
                    "the body has no opening 1"));
  CHECK(sheet->edge_count() == 4);
  CHECK(mitcad::geometry::free_curve_count(*sheet) == 0);
  // The cylinder's top as a disc: its rim, a whole circle.
  const ShapePtr disc = mitcad::geometry::offset_surface("F10", cylinder, {"F3:top"}, 0.0, false);
  mitcad::geometry::OpeningEdges rim;
  rim.at = {gp_Pnt(25, 0, 10)};
  const ShapePtr round = mitcad::geometry::free_edge_copy(*disc, rim, "F9:open_edge");
  CHECK_NEAR(loose(round->occt()).length, kCircle);
  const std::vector<int> circle = round->find_edges(name);
  CHECK(circle.size() == 1);
  if (circle.size() == 1) {
    CHECK(BRepAdaptor_Curve(round->edge(circle.front())).GetType() == GeomAbs_Circle);
  }
}

int run(const std::string& dir) {
  using mitcad::geometry::PrimitiveKind;
  std::filesystem::create_directories(dir);
  const ShapePtr block = primitive("F1", PrimitiveKind::Box, gp_Pnt(0, 0, 0), 10, 10, 10);
  const ShapePtr plate = primitive("F2", PrimitiveKind::Box, gp_Pnt(0, 30, 0), 10, 10, 4);
  const ShapePtr cylinder = primitive("F3", PrimitiveKind::Cylinder, gp_Pnt(30, 0, 0), 5, 0, 10);

  // Copies of edges: a circle and a line, free curves apart.
  const std::string circle = "E{F3:side0|F3:top}";
  const std::string line = edge_of(*block, GeomAbs_Line);
  CHECK(cylinder->find_edges(circle).size() == 1 && !line.empty());
  const int cylinder_edges = cylinder->edge_count();
  const ShapePtr circle_copy = mitcad::geometry::edge_copies(*cylinder, {circle});
  CHECK(count(circle_copy->occt(), TopAbs_FACE) == 0);
  CHECK(mitcad::geometry::free_curve_count(*circle_copy) == 1);
  CHECK(loose(circle_copy->occt()).curves == 1);
  CHECK_NEAR(loose(circle_copy->occt()).length, kCircle);
  CHECK((loose(circle_copy->occt()).curve_centre - gp_XYZ(30.0, 0.0, 10.0)).Modulus() < 1e-6);
  CHECK(mitcad::geometry::body_kind(circle_copy->occt()) == mitcad::geometry::BodyKind::Empty);
  CHECK(throws_with([&] { mitcad::geometry::edge_copies(*block, {}); }, "no edges are given"));
  CHECK(throws_with([&] { mitcad::geometry::edge_copies(*block, {"E{F9:top|F9:side0}"}); },
                    "an edge is not on the body"));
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
    check_body_product(dir, mitcad::io::Body{"BC_002", faces->occt(), {}, {}, {}}, sources);
  }
  // A solid and a face, no curves, alone in a component too.
  const ShapePtr solid_and_face = mitcad::geometry::compound({&block_copy, &top_copy});
  check_body_product(dir, mitcad::io::Body{"BC_004", solid_and_face->occt(), {}, {}, {}}, sources);

  // One open edge of a surface (mitcad#6374).
  check_free_edge_copy(*plate, *cylinder);

  // The curves' own names (mitcad#3441).
  check_curve_names(*block, *block, top_copy);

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
