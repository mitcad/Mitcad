// SPDX-License-Identifier: MIT
// Data exchange tests: round trips through STEP, IGES, STL and OBJ.
// Usage: test_geometry_base geometry_io [<directory for the test files> [<group>]]
// (the groups: kIoCases at the end; one ctest geometry.io.<group> each).

#include "mitcad/io/exchange.hpp"
#include "mitcad/io/face_mesh.hpp"
#include "mitcad/io/mesh_compare.hpp"
#include "mitcad/io/mesh_hold.hpp"
#include "mitcad/io/mesh_store.hpp"

#include "../../tests/step_null_face_bound.hpp"
#include "../src/step_names.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <limits>
#include <map>
#include <memory>
#include <new>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <utility>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepMesh_Context.hxx>
#include <BRepMesh_FaceChecker.hxx>
#include <BRepMesh_MeshAlgoFactory.hxx>
#include <BRepMesh_ShapeTool.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepBndLib.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Surface.hxx>
#include <Precision.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <gp_Ax1.hxx>
#include <IMeshData_Edge.hxx>
#include <IMeshData_Face.hxx>
#include <IMeshData_Model.hxx>
#include <IMeshTools_MeshAlgo.hxx>
#include <IMeshTools_MeshAlgoFactory.hxx>
#include <IMeshTools_Parameters.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <vector>

// STEP assemblies written with their structure (mitcad#1274).
#include <Quantity_Color.hxx>
#include <STEPCAFControl_Writer.hxx>
#include <TCollection_ExtendedString.hxx>
#include <TDF_Label.hxx>
#include <TDataStd_Name.hxx>
#include <TDocStd_Document.hxx>
#include <UnitsMethods_LengthUnit.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_ColorTool.hxx>
#include <XCAFDoc_ColorType.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>

#include "bundled_test.hpp"
#include "test_time_scale.hpp"

// windows.h (which OCCT headers such as Message_ProgressIndicator.hxx may
// bring in on Windows) defines near and far as empty macros, which would
// break near() below.
#ifdef near
#undef near
#endif
#ifdef far
#undef far
#endif

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_io.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(double a, double b, double tolerance) { return std::abs(a - b) <= tolerance; }

bool relative_near(double a, double b, double tolerance) {
  return std::abs(a - b) <= tolerance * std::max(1.0, std::abs(b));
}

// The deviation per millimetre of radius of a turn in 500 straight pieces:
// the bound of cylinders and cones for 20 000 triangles a face (mitcad#438).
const double kTurnDeviation = 1.0 - std::cos(3.14159265358979323846 / 500.0);

using mitcad::io::Body;
using mitcad::io::Color;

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

struct Box {
  double min[3];
  double max[3];
};

Box bbox(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, true, false);
  Box result{};
  box.Get(result.min[0], result.min[1], result.min[2], result.max[0], result.max[1], result.max[2]);
  return result;
}

bool same_box(const Box& a, const Box& b, double tolerance) {
  for (int i = 0; i < 3; ++i) {
    if (!near(a.min[i], b.min[i], tolerance) || !near(a.max[i], b.max[i], tolerance)) {
      std::fprintf(stderr, "bbox axis %d: [%g, %g] vs [%g, %g]\n", i, a.min[i], a.max[i], b.min[i],
                   b.max[i]);
      return false;
    }
  }
  return true;
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// A 60 x 40 x 20 block with all edges rounded by 3 mm.
TopoDS_Shape filleted_block() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(60.0, 40.0, 20.0).Shape();
  BRepFilletAPI_MakeFillet fillet(box);
  for (TopExp_Explorer it(box, TopAbs_EDGE); it.More(); it.Next()) {
    fillet.Add(3.0, TopoDS::Edge(it.Current()));
  }
  return fillet.Shape();
}

// A 50 x 30 x 20 block at (100, 0, 0) with a 12 mm hole through it.
TopoDS_Shape holed_block() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(100.0, 0.0, 0.0), 50.0, 30.0, 20.0).Shape();
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(125.0, 15.0, -1.0), gp::DZ()), 6.0, 22.0).Shape();
  return BRepAlgoAPI_Cut(box, hole).Shape();
}

std::vector<Body> sample_bodies() {
  return {Body{"Filleted block", filleted_block(), Color{0.8, 0.1, 0.1}, {}, {}},
          Body{"Holed block \xC3\xA4", holed_block(), Color{0.2, 0.4, 0.9}, {}, {}}};
}

bool same_color(const std::optional<Color>& a, const std::optional<Color>& b, double tolerance) {
  if (!a || !b) {
    return !a && !b;
  }
  return near(a->r, b->r, tolerance) && near(a->g, b->g, tolerance) && near(a->b, b->b, tolerance);
}

// Exact B-rep round trip: same volume, area and bounding box.
void check_same_solid(const TopoDS_Shape& original, const TopoDS_Shape& read) {
  CHECK(count(read, TopAbs_SOLID) == 1);
  CHECK(relative_near(volume(read), volume(original), 1e-6));
  CHECK(relative_near(area(read), area(original), 1e-6));
  CHECK(same_box(bbox(read), bbox(original), 1e-4));
}

std::string read_text(const std::string& path) {
  std::ifstream file(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
}

// Largest coordinate of the CARTESIAN_POINTs of a STEP file.
double max_step_coordinate(const std::string& path) {
  const std::string text = read_text(path);
  double largest = -1e300;
  std::size_t at = 0;
  while ((at = text.find("CARTESIAN_POINT(", at)) != std::string::npos) {
    // CARTESIAN_POINT('name',(x,y,z))
    const std::size_t open = text.find("(", text.find(",", at));
    const std::size_t close = text.find(")", open);
    std::string numbers = text.substr(open + 1, close - open - 1);
    std::replace(numbers.begin(), numbers.end(), ',', ' ');
    std::istringstream stream(numbers);
    double value = 0.0;
    while (stream >> value) {
      largest = std::max(largest, value);
    }
    at = close;
  }
  return largest;
}

void test_step(const std::string& dir) {
  const std::vector<Body> bodies = sample_bodies();
  for (const auto schema : {mitcad::io::StepSchema::AP214, mitcad::io::StepSchema::AP242}) {
    const bool ap242 = schema == mitcad::io::StepSchema::AP242;
    const std::string path = dir + (ap242 ? "/bodies-ap242.step" : "/bodies-ap214.stp");
    mitcad::io::write_step(path, bodies, {schema, mitcad::io::LengthUnit::Millimeter});
    const std::string text = read_text(path);
    CHECK(text.find(ap242 ? "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING" : "AUTOMOTIVE_DESIGN") !=
          std::string::npos);

    const std::vector<Body> read = mitcad::io::read_step(path);
    CHECK(read.size() == 2);
    if (read.size() != 2) {
      continue;
    }
    for (std::size_t i = 0; i < 2; ++i) {
      CHECK(read[i].name == bodies[i].name);
      CHECK(same_color(read[i].color, bodies[i].color, 1e-3));
      check_same_solid(bodies[i].shape, read[i].shape);
    }
  }
}

bool box_near(const Box& a, const Box& b, double tolerance);

// A placement as an OCCT transformation.
gp_Trsf transformation(const mitcad::io::Placement& placement) {
  gp_Trsf trsf;
  const auto& r = placement.rotation;
  const auto& t = placement.translation;
  trsf.SetValues(r[0][0], r[0][1], r[0][2], t[0], r[1][0], r[1][1], r[1][2], t[1], r[2][0], r[2][1], r[2][2],
                 t[2]);
  return trsf;
}

// The structure of a STEP assembly (mitcad#1274): a plate placed four
// times and an arm (a sub-assembly placing a pin twice) placed twice, the
// second arm turned a quarter about z. Read with its structure, each part
// and assembly is one node in its own coordinates; flattened, eight bodies.
void test_step_assembly_structure(const std::string& dir) {
  const occ::handle<TDocStd_Document> document = new TDocStd_Document("MDTV-XCAF");
  XCAFApp_Application::GetApplication()->InitDocument(document);
  XCAFDoc_DocumentTool::SetLengthUnit(document, 1.0, UnitsMethods_LengthUnit_Millimeter);
  const occ::handle<XCAFDoc_ShapeTool> shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
  const occ::handle<XCAFDoc_ColorTool> colors = XCAFDoc_DocumentTool::ColorTool(document->Main());
  const TopoDS_Shape plate_shape = BRepPrimAPI_MakeBox(100.0, 50.0, 2.0).Shape();
  const TopoDS_Shape pin_shape = BRepPrimAPI_MakeBox(20.0, 10.0, 5.0).Shape();
  const TDF_Label plate = shapes->AddShape(plate_shape, false);
  TDataStd_Name::Set(plate, TCollection_ExtendedString("Plate"));
  colors->SetColor(plate, Quantity_Color(0.2, 0.4, 0.6, Quantity_TOC_sRGB), XCAFDoc_ColorSurf);
  const TDF_Label pin = shapes->AddShape(pin_shape, false);
  TDataStd_Name::Set(pin, TCollection_ExtendedString("Pin"));
  const TDF_Label arm = shapes->NewShape();
  TDataStd_Name::Set(arm, TCollection_ExtendedString("Arm"));
  const auto moved = [](double x, double y, double turn) {
    gp_Trsf rotation;
    rotation.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), turn);
    gp_Trsf translation;
    translation.SetTranslation(gp_Vec(x, y, 0.0));
    return TopLoc_Location(translation * rotation);
  };
  shapes->AddComponent(arm, pin, moved(0.0, 0.0, 0.0));
  shapes->AddComponent(arm, pin, moved(0.0, 20.0, 0.0));
  const TDF_Label top = shapes->NewShape();
  TDataStd_Name::Set(top, TCollection_ExtendedString("Machine"));
  for (int i = 0; i < 4; ++i) {
    shapes->AddComponent(top, plate, moved(150.0 * static_cast<double>(i), 0.0, 0.0));
  }
  shapes->AddComponent(top, arm, moved(0.0, 100.0, 0.0));
  shapes->AddComponent(top, arm, moved(300.0, 100.0, 3.14159265358979323846 / 2.0));
  shapes->UpdateAssemblies();
  const std::string path = dir + "/machine.step";
  STEPCAFControl_Writer writer;
  writer.SetNameMode(true);
  writer.SetColorMode(true);
  CHECK(writer.Perform(document, path.c_str()));

  // Flattened as before: a body per placed copy.
  const std::vector<Body> flat = mitcad::io::read_step(path);
  CHECK(flat.size() == 8);
  const mitcad::io::StepRead without = mitcad::io::read_step_structured(path, false);
  CHECK(!without.assembly && without.bodies.size() == 8);

  const mitcad::io::StepRead read = mitcad::io::read_step_structured(path, true);
  CHECK(read.assembly.has_value() && read.bodies.empty());
  if (!read.assembly) {
    return;
  }
  const mitcad::io::StepAssembly& assembly = *read.assembly;
  CHECK(assembly.nodes.size() == 3);
  CHECK(assembly.roots.size() == 6);
  const auto node_named = [&](const std::string& name) -> const mitcad::io::StepAssembly::Node* {
    for (const mitcad::io::StepAssembly::Node& node : assembly.nodes) {
      if (node.name == name) {
        return &node;
      }
    }
    return nullptr;
  };
  const mitcad::io::StepAssembly::Node* plate_node = node_named("Plate");
  const mitcad::io::StepAssembly::Node* arm_node = node_named("Arm");
  const mitcad::io::StepAssembly::Node* pin_node = node_named("Pin");
  CHECK(plate_node != nullptr && arm_node != nullptr && pin_node != nullptr);
  if (plate_node == nullptr || arm_node == nullptr || pin_node == nullptr) {
    return;
  }
  // Each part's body once, where the part has it.
  CHECK(plate_node->bodies.size() == 1 && plate_node->instances.empty());
  CHECK(pin_node->bodies.size() == 1 && pin_node->instances.empty());
  CHECK(arm_node->bodies.empty() && arm_node->instances.size() == 2);
  if (plate_node->bodies.size() == 1 && pin_node->bodies.size() == 1) {
    CHECK(box_near(bbox(plate_node->bodies.front().shape), bbox(plate_shape), 1e-6));
    CHECK(box_near(bbox(pin_node->bodies.front().shape), bbox(pin_shape), 1e-6));
    CHECK(same_color(plate_node->bodies.front().color, Color{0.2, 0.4, 0.6}, 1e-3));
    CHECK(plate_node->bodies.front().name == "Plate");
  }
  std::size_t plates = 0;
  std::size_t arms = 0;
  for (const mitcad::io::StepAssembly::Instance& root : assembly.roots) {
    const mitcad::io::StepAssembly::Node& node = assembly.nodes.at(root.node);
    if (&node == plate_node) {
      CHECK(near(root.placement.translation[0], 150.0 * static_cast<double>(plates), 1e-9));
      ++plates;
    } else if (&node == arm_node) {
      ++arms;
    }
  }
  CHECK(plates == 4 && arms == 2);
  // The second pin of the turned arm: 20 mm along y in the arm, turned to
  // -20 mm along x, then moved to (300, 100).
  const mitcad::io::StepAssembly::Instance& turned = assembly.roots.back();
  const mitcad::io::StepAssembly::Instance& second = arm_node->instances.back();
  CHECK(&assembly.nodes.at(second.node) == pin_node);
  if (pin_node->bodies.size() == 1) {
    const TopoDS_Shape placed = pin_node->bodies.front().shape.Moved(
        TopLoc_Location(transformation(turned.placement) * transformation(second.placement)));
    CHECK(box_near(bbox(placed), Box{{270.0, 100.0, 0.0}, {280.0, 120.0, 5.0}}, 1e-6));
  }
  // The rotation is exact enough to be rigid.
  const auto& r = turned.placement.rotation;
  CHECK(near(r[0][0], 0.0, 1e-12) && near(r[0][1], -1.0, 1e-12) && near(r[1][0], 1.0, 1e-12));

  // A file of parts without an assembly has no structure.
  const std::string parts = dir + "/parts.step";
  mitcad::io::write_step(parts, {Body{"Plate", plate_shape, std::nullopt, {}, {}},
                                 Body{"Pin", pin_shape, std::nullopt, {}, {}}});
  const mitcad::io::StepRead plain = mitcad::io::read_step_structured(parts, true);
  CHECK(!plain.assembly && plain.bodies.size() == 2);

  // Bodies written as compounds of one solid each (as base features keep
  // imported bodies) are products placing their solid's product once:
  // still no assembly, the bodies named as before.
  std::vector<Body> wrapped;
  for (int i = 0; i < 3; ++i) {
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    builder.Add(compound, BRepPrimAPI_MakeBox(gp_Pnt(30.0 * i, 0.0, 0.0), 10.0, 10.0, 10.0).Shape());
    wrapped.push_back(Body{"Block " + std::to_string(i + 1), compound, std::nullopt, {}, {}});
  }
  const std::string compounds = dir + "/compounds.step";
  mitcad::io::write_step(compounds, wrapped);
  const mitcad::io::StepRead flat_compounds = mitcad::io::read_step_structured(compounds, true);
  CHECK(!flat_compounds.assembly && flat_compounds.bodies.size() == 3);
  CHECK(mitcad::io::read_step(compounds).size() == 3);
  // Placed twice, the same compound body is a part placed twice: the
  // product that holds the solid is the part, named after the body.
  mitcad::io::Placement there;
  there.translation = {0.0, 50.0, 0.0};
  wrapped.front().placements = {mitcad::io::Placement{}, there};
  const std::string twice = dir + "/compound-twice.step";
  mitcad::io::write_step(twice, {wrapped.front()});
  const mitcad::io::StepRead placed_twice = mitcad::io::read_step_structured(twice, true);
  CHECK(placed_twice.assembly.has_value());
  if (placed_twice.assembly) {
    const mitcad::io::StepAssembly& twice_assembly = *placed_twice.assembly;
    CHECK(twice_assembly.roots.size() == 2);
    CHECK(twice_assembly.roots.size() == 2 && twice_assembly.roots[0].node == twice_assembly.roots[1].node);
    const mitcad::io::StepAssembly::Node& block = twice_assembly.nodes.at(twice_assembly.roots.at(0).node);
    CHECK(block.instances.empty() && block.bodies.size() == 1);
    CHECK(!block.bodies.empty() && block.bodies.front().name == "Block 1");
  }
}

// A design's component tree written as STEP assemblies (mitcad#1915): an
// Arm (a sub-assembly placing a Pin twice) placed twice, the second turned
// a quarter about z, a Plate placed once, a Pair (a component of two
// bodies, each one solid) and a body of the design itself. Read back with
// its structure, each component is one node, both Arms one definition, the
// Pair one part whose bodies keep their names and colours; flattened, a
// body per placed copy. An instance of a definition that is not written,
// or of the definition that places it, is refused.
void test_step_tree(const std::string& dir) {
  using mitcad::io::Placement;
  using mitcad::io::StepTree;
  const TopoDS_Shape plate_shape = BRepPrimAPI_MakeBox(100.0, 50.0, 2.0).Shape();
  const TopoDS_Shape pin_shape = BRepPrimAPI_MakeBox(20.0, 10.0, 5.0).Shape();
  const TopoDS_Shape left = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(20.0, 0.0, 0.0), 10.0, 10.0, 5.0).Shape();
  const TopoDS_Shape loose = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -50.0, 0.0), 5.0, 5.0, 5.0).Shape();
  const auto at = [](double x, double y, double z, const std::string& name) {
    Placement placement;
    placement.translation = {x, y, z};
    placement.name = name;
    return placement;
  };
  Placement turned = at(300.0, 100.0, 0.0, "Arm:2");
  turned.rotation = {{{0.0, -1.0, 0.0}, {1.0, 0.0, 0.0}, {0.0, 0.0, 1.0}}};
  StepTree tree;
  tree.definitions.resize(5);
  tree.definitions[0].bodies = {Body{"Loose", loose, std::nullopt, {}, {}}};
  tree.definitions[0].instances = {
      StepTree::Instance{1, at(0.0, 0.0, -10.0, "Plate:1")}, StepTree::Instance{2, at(0.0, 100.0, 0.0, "Arm:1")},
      StepTree::Instance{2, turned}, StepTree::Instance{4, at(0.0, -100.0, 0.0, "Pair:1")}};
  tree.definitions[1].name = "Plate";
  tree.definitions[1].bodies = {Body{"Plate body", plate_shape, Color{0.2, 0.4, 0.6}, {}, {}}};
  tree.definitions[2].name = "Arm";
  tree.definitions[2].instances = {StepTree::Instance{3, at(0.0, 0.0, 0.0, "Pin:1")},
                                   StepTree::Instance{3, at(0.0, 20.0, 0.0, "Pin:2")}};
  tree.definitions[3].name = "Pin";
  tree.definitions[3].bodies = {Body{"Pin", pin_shape, std::nullopt, {}, {}}};
  tree.definitions[4].name = "Pair";
  tree.definitions[4].bodies = {Body{"Left", left, Color{1.0, 0.0, 0.0}, {}, {}},
                                Body{"Right", right, Color{0.0, 0.0, 1.0}, {}, {}}};
  const std::string path = dir + "/tree.step";
  mitcad::io::write_step_tree(path, tree);

  // Flattened: the Plate, four Pins, the Pair's two bodies and the loose one.
  CHECK(mitcad::io::read_step(path).size() == 8);

  const mitcad::io::StepRead read = mitcad::io::read_step_structured(path, true);
  CHECK(read.assembly.has_value());
  if (!read.assembly) {
    return;
  }
  const mitcad::io::StepAssembly& assembly = *read.assembly;
  const auto node_named = [&](const std::string& name) -> const mitcad::io::StepAssembly::Node* {
    for (const mitcad::io::StepAssembly::Node& node : assembly.nodes) {
      if (node.name == name) {
        return &node;
      }
    }
    return nullptr;
  };
  // Plate, Arm, Pin, Pair and the loose body's part: each once.
  CHECK(assembly.nodes.size() == 5);
  const mitcad::io::StepAssembly::Node* plate_node = node_named("Plate");
  const mitcad::io::StepAssembly::Node* arm_node = node_named("Arm");
  const mitcad::io::StepAssembly::Node* pin_node = node_named("Pin");
  const mitcad::io::StepAssembly::Node* pair_node = node_named("Pair");
  CHECK(plate_node != nullptr && arm_node != nullptr && pin_node != nullptr && pair_node != nullptr);
  if (plate_node == nullptr || arm_node == nullptr || pin_node == nullptr || pair_node == nullptr) {
    return;
  }
  // The design's instances first, then its own body, named as written.
  CHECK(assembly.roots.size() == 5);
  if (assembly.roots.size() == 5) {
    CHECK(&assembly.nodes.at(assembly.roots[0].node) == plate_node);
    CHECK(&assembly.nodes.at(assembly.roots[1].node) == arm_node);
    CHECK(assembly.roots[1].node == assembly.roots[2].node);
    CHECK(&assembly.nodes.at(assembly.roots[3].node) == pair_node);
    CHECK(assembly.roots[0].placement.name == "Plate:1");
    CHECK(assembly.roots[1].placement.name == "Arm:1");
    CHECK(assembly.roots[2].placement.name == "Arm:2");
    CHECK(assembly.roots[3].placement.name == "Pair:1");
    CHECK(near(assembly.roots[0].placement.translation[2], -10.0, 1e-6));
    CHECK(near(assembly.roots[3].placement.translation[1], -100.0, 1e-6));
    const auto& r = assembly.roots[2].placement.rotation;
    CHECK(near(r[0][0], 0.0, 1e-12) && near(r[0][1], -1.0, 1e-12) && near(r[1][0], 1.0, 1e-12));
    const mitcad::io::StepAssembly::Node& own = assembly.nodes.at(assembly.roots[4].node);
    CHECK(own.instances.empty() && own.bodies.size() == 1);
    if (own.bodies.size() == 1) {
      CHECK(own.bodies.front().name == "Loose");
      CHECK(box_near(bbox(own.bodies.front().shape), bbox(loose), 1e-6));
    }
  }
  // A part of one body is named after its component (its body as well).
  CHECK(plate_node->instances.empty() && plate_node->bodies.size() == 1);
  if (plate_node->bodies.size() == 1) {
    CHECK(plate_node->bodies.front().name == "Plate");
    CHECK(same_color(plate_node->bodies.front().color, Color{0.2, 0.4, 0.6}, 1e-3));
    CHECK(box_near(bbox(plate_node->bodies.front().shape), bbox(plate_shape), 1e-6));
  }
  // The Arm places the Pin twice, named after the occurrences.
  CHECK(arm_node->bodies.empty() && arm_node->instances.size() == 2);
  if (arm_node->instances.size() == 2) {
    CHECK(&assembly.nodes.at(arm_node->instances[0].node) == pin_node);
    CHECK(arm_node->instances[0].node == arm_node->instances[1].node);
    CHECK(arm_node->instances[0].placement.name == "Pin:1");
    CHECK(arm_node->instances[1].placement.name == "Pin:2");
    CHECK(near(arm_node->instances[1].placement.translation[1], 20.0, 1e-6));
  }
  // The second pin of the turned arm: 20 mm along y in the arm, turned to
  // -20 mm along x, then moved to (300, 100).
  if (pin_node->bodies.size() == 1 && arm_node->instances.size() == 2 && assembly.roots.size() == 5) {
    const TopoDS_Shape placed = pin_node->bodies.front().shape.Moved(TopLoc_Location(
        transformation(assembly.roots[2].placement) * transformation(arm_node->instances[1].placement)));
    CHECK(box_near(bbox(placed), Box{{270.0, 100.0, 0.0}, {280.0, 120.0, 5.0}}, 1e-6));
  }
  // The Pair: one part, its solids named and coloured as its bodies.
  CHECK(pair_node->instances.empty() && pair_node->bodies.size() == 2);
  for (const Body& body : pair_node->bodies) {
    CHECK(body.name == "Left" || body.name == "Right");
    if (body.name == "Left") {
      CHECK(near(volume(body.shape), 1000.0, 1e-6));
      CHECK(same_color(body.color, Color{1.0, 0.0, 0.0}, 1e-3));
    } else if (body.name == "Right") {
      CHECK(near(volume(body.shape), 500.0, 1e-6));
      CHECK(same_color(body.color, Color{0.0, 0.0, 1.0}, 1e-3));
    }
  }

  // Refused: an instance of a definition that is not written, and a
  // definition placed inside itself.
  for (const std::size_t refused : {std::size_t{7}, std::size_t{1}}) {
    StepTree bad;
    bad.definitions.resize(2);
    bad.definitions[0].instances = {StepTree::Instance{1, Placement{}}};
    bad.definitions[1].name = "Loop";
    bad.definitions[1].instances = {StepTree::Instance{refused, Placement{}}};
    bool threw = false;
    try {
      mitcad::io::write_step_tree(dir + "/refused.step", bad);
    } catch (const mitcad::io::Error&) {
      threw = true;
    }
    CHECK(threw);
  }
}

void test_step_units(const std::string& dir) {
  // A box from the origin to (1, 2, 3) inches.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(25.4, 50.8, 76.2).Shape();
  const std::string inch_path = dir + "/box-inch.step";
  const std::string mm_path = dir + "/box-mm.step";
  mitcad::io::write_step(inch_path, {Body{"Box", box, std::nullopt, {}, {}}},
                         {mitcad::io::StepSchema::AP214, mitcad::io::LengthUnit::Inch});
  mitcad::io::write_step(mm_path, {Body{"Box", box, std::nullopt, {}, {}}});
  // The file stores inches, and the import converts them back.
  CHECK(read_text(inch_path).find("INCH") != std::string::npos);
  CHECK(near(max_step_coordinate(inch_path), 3.0, 1e-9));
  CHECK(near(max_step_coordinate(mm_path), 76.2, 1e-9));
  for (const std::string& path : {inch_path, mm_path}) {
    const std::vector<Body> read = mitcad::io::read_step(path);
    CHECK(read.size() == 1);
    if (!read.empty()) {
      CHECK(read[0].name == "Box");
      CHECK(!read[0].color);
      check_same_solid(box, read[0].shape);
    }
  }
}

void test_step_multi_solid_part() {
  // One part with two solids comes back as two bodies.
  BRep_Builder builder;
  TopoDS_Compound pair;
  builder.MakeCompound(pair);
  builder.Add(pair, BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape());
  builder.Add(pair, BRepPrimAPI_MakeBox(gp_Pnt(20.0, 0.0, 0.0), 10.0, 10.0, 5.0).Shape());
  const std::string path = std::filesystem::temp_directory_path().string() + "/mitcad-io-pair.step";
  mitcad::io::write_step(path, {Body{"Pair", pair, Color{0.0, 1.0, 0.0}, {}, {}}});
  const std::vector<Body> read = mitcad::io::read_step(path);
  std::filesystem::remove(path);
  CHECK(read.size() == 2);
  if (read.size() == 2) {
    CHECK(read[0].name == "Pair");
    CHECK(read[1].name == "Pair (2)");
    CHECK(near(volume(read[0].shape), 1000.0, 1e-6));
    CHECK(near(volume(read[1].shape), 500.0, 1e-6));
    CHECK(same_color(read[1].color, Color{0.0, 1.0, 0.0}, 1e-3));
  }
}

// Writes a STEP file of a box per name, each named by a placeholder whose
// literals are then replaced by the name's raw bytes, and reads the names
// back.
std::vector<std::string> names_read_from_raw_bytes(const std::string& path,
                                                   const std::vector<std::string>& raw_names) {
  std::vector<Body> bodies;
  for (std::size_t i = 0; i < raw_names.size(); ++i) {
    const double x = 20.0 * static_cast<double>(i);
    const std::string placeholder = std::string("MITCADRAWNAME") + static_cast<char>('A' + i);
    bodies.push_back(Body{placeholder, BRepPrimAPI_MakeBox(gp_Pnt(x, 0.0, 0.0), 10.0, 10.0, 10.0).Shape(),
                          std::nullopt, {}, {}});
  }
  mitcad::io::write_step(path, bodies);
  std::string text = read_text(path);
  for (std::size_t i = 0; i < raw_names.size(); ++i) {
    const std::string literal = "'" + bodies[i].name + "'";
    const std::string raw_literal = "'" + raw_names[i] + "'";
    std::size_t replaced = 0;
    std::size_t at = 0;
    while ((at = text.find(literal, at)) != std::string::npos) {
      text.replace(at, literal.size(), raw_literal);
      at += raw_literal.size();
      ++replaced;
    }
    CHECK(replaced > 0);
  }
  {
    std::ofstream file(path, std::ios::binary | std::ios::trunc);
    file << text;
  }
  std::vector<std::string> names;
  for (const Body& body : mitcad::io::read_step(path)) {
    names.push_back(body.name);
  }
  return names;
}

void test_step_name_code_pages(const std::string& dir) {
  // Names written as raw bytes (mitcad#1002). Each string literal below is
  // split where a hexadecimal escape would take the next character in.
  // No language: the environment's would decide ties (mitcad#5274).
  mitcad::io::set_step_name_language("");

  // GBK, UTF-8 and ASCII in one file: the UTF-8 name is read as UTF-8, the
  // one that is not UTF-8 as GBK, the first code page that decodes it.
  const std::string gbk_raw = "\xB4\xF3\xCD\xB7\xB5\xE6\xC6\xAC" "-1.5";
  const std::string gbk_name = "\xE5\xA4\xA7\xE5\xA4\xB4\xE5\x9E\xAB\xE7\x89\x87" "-1.5";
  const std::string utf8_name = "\xE5\x9E\xAB\xE7\x89\x87" " " "\xC3\x9C" "n" "\xC3\xAF";
  const std::string ascii_name = "Washer M6";
  const std::vector<std::string> mixed =
      names_read_from_raw_bytes(dir + "/names-gbk.step", {gbk_raw, utf8_name, ascii_name});
  CHECK(mixed.size() == 3);
  if (mixed.size() == 3) {
    CHECK(mixed[0] == gbk_name);
    CHECK(mixed[1] == utf8_name);
    CHECK(mixed[2] == ascii_name);
  }

  // Shift-JIS: half-width katakana before a hyphen is no GBK, so the file
  // takes Shift-JIS, which decodes both names (the second ends in a byte
  // 0x5C, a backslash in ASCII).
  const std::vector<std::string> shift_jis = names_read_from_raw_bytes(
      dir + "/names-shift-jis.step", {"\xC5\xAF\xC4" "-M6", "\x95\x94\x95\x69\x95\x5C"});
  CHECK(shift_jis.size() == 2);
  if (shift_jis.size() == 2) {
    CHECK(shift_jis[0] == "\xEF\xBE\x85\xEF\xBD\xAF\xEF\xBE\x84" "-M6");
    CHECK(shift_jis[1] == "\xE9\x83\xA8\xE5\x93\x81\xE8\xA1\xA8");
  }

  // CP1252: GBK decodes neither name (the first's second byte is a digit,
  // the second puts a character between two letters) and Shift-JIS only
  // the first; CP1252 and CP1250 decode both with one letter foreign to
  // their languages (Ø to German, Ř to German), and CP1252 is the earlier.
  const std::vector<std::string> cp1252 = names_read_from_raw_bytes(
      dir + "/names-cp1252.step", {"\xD8" "20 Rohr", "Gr\xF6\xDF" "e"});
  CHECK(cp1252.size() == 2);
  if (cp1252.size() == 2) {
    CHECK(cp1252[0] == "\xC3\x98" "20 Rohr");
    CHECK(cp1252[1] == "Gr\xC3\xB6\xC3\x9F" "e");
  }
}

// A STEP text with one product per name (raw bytes), recoded for
// `language` (mitcad#5274).
std::string recoded_names(const std::vector<std::string>& names, const std::string& language,
                          mitcad::io::detail::StepNameRecoding& recoding) {
  std::string text = "ISO-10303-21;\nHEADER;\nFILE_NAME('names.step','',(''),(''),'','','');\nENDSEC;\nDATA;\n";
  for (std::size_t i = 0; i < names.size(); ++i) {
    text += "#" + std::to_string(i + 1) + "=PRODUCT('" + names[i] + "','',$,());\n";
  }
  text += "ENDSEC;\nEND-ISO-10303-21;\n";
  recoding = mitcad::io::detail::recode_step_names(text, language);
  return text;
}

bool contains(const std::string& text, const std::string& part) {
  return text.find(part) != std::string::npos;
}

void test_step_name_recoding() {
  // The code page of names written as raw bytes (mitcad#5274), chosen by
  // recode_step_names with and without the user's language. Each string
  // literal below is split where a hexadecimal escape would take the next
  // character in.
  using mitcad::io::detail::describe;
  mitcad::io::detail::StepNameRecoding recoding;

  // Hungarian names in CP1250 (Zsámoly, Lépcső, Fűrész): GBK and
  // Shift-JIS put a character between two letters; CP1252 reads á, é, õ and
  // û, letters of no one of its languages, CP1250 Hungarian ones; with any
  // language or none.
  const std::vector<std::string> hungarian{"Zs\xE1" "moly", "L\xE9" "pcs\xF5", "F\xFB" "r\xE9" "sz"};
  for (const char* language : {"", "hu_HU.UTF-8", "hu-HU", "de_DE.UTF-8", "zh_CN"}) {
    const std::string text = recoded_names(hungarian, language, recoding);
    CHECK(recoding.code_page == "CP1250");
    CHECK(recoding.decoded == 3);
    CHECK(contains(text, "'Zs\\X2\\00E1\\X0\\moly'"));
    CHECK(contains(text, "'L\\X2\\00E9\\X0\\pcs\\X2\\0151\\X0\\'"));
    CHECK(contains(text, "'F\\X2\\0171\\X0\\r\\X2\\00E9\\X0\\sz'"));
    CHECK(describe(recoding) == "STEP names: CP1250 (3 of 4 names not ASCII)");
  }

  // A name both pages read as one language's ("Tõr", Portuguese, or "Tőr",
  // Hungarian): the earlier page, unless the language names the other.
  recoded_names({"T\xF5" "r"}, "", recoding);
  CHECK(recoding.code_page == "CP1252");
  for (const char* language : {"hu", "hu_HU.ISO-8859-2", "sr-Latn-RS", "sr_RS@latin", "pl_PL"}) {
    const std::string text = recoded_names({"T\xF5" "r"}, language, recoding);
    CHECK(recoding.code_page == "CP1250");
    CHECK(contains(text, "'T\\X2\\0151\\X0\\r'"));
  }

  // Polish in ISO 8859-2 (Śląsk): CP1252 and CP1250 put a symbol between
  // two letters ("¦l±sk").
  {
    const std::string text = recoded_names({"\xA6" "l\xB1" "sk"}, "", recoding);
    CHECK(recoding.code_page == "ISO-8859-2");
    CHECK(contains(text, "'\\X2\\015A\\X0\\l\\X2\\0105\\X0\\sk'"));
  }

  // Russian in CP1251 (Деталь) with the language.
  {
    const std::string text = recoded_names({"\xC4\xE5\xF2\xE0\xEB\xFC"}, "ru_RU.UTF-8", recoding);
    CHECK(recoding.code_page == "CP1251");
    CHECK(contains(text, "'\\X2\\0414043504420430043B044C\\X0\\'"));
  }

  // A Chinese name in GBK, whatever the language: no single-byte page
  // reads it without symbols among letters.
  for (const char* language : {"", "hu_HU", "de_DE", "zh_CN", "ja_JP"}) {
    const std::string text = recoded_names({"\xB4\xF3\xCD\xB7\xB5\xE6\xC6\xAC" "-1.5"}, language, recoding);
    CHECK(recoding.code_page == "GBK");
    CHECK(contains(text, "'\\X2\\5927593457AB7247\\X0\\-1.5'"));
  }

  // Japanese names in Shift-JIS (half-width katakana before a hyphen is no
  // GBK), whatever the language.
  for (const char* language : {"", "hu_HU", "de_DE", "ja_JP"}) {
    const std::string text =
        recoded_names({"\xC5\xAF\xC4" "-M6", "\x95\x94\x95\x69\x95\x5C"}, language, recoding);
    CHECK(recoding.code_page == "Shift-JIS");
    CHECK(recoding.decoded == 2);
    CHECK(contains(text, "'\\X2\\FF85FF6FFF84\\X0\\-M6'"));
    CHECK(contains(text, "'\\X2\\90E854C18868\\X0\\'"));
  }

  // German names in CP1252 without a language or with a Western one.
  for (const char* language : {"", "de_DE.UTF-8", "en-US"}) {
    const std::string text = recoded_names({"\xD8" "20 Rohr", "Gr\xF6\xDF" "e"}, language, recoding);
    CHECK(recoding.code_page == "CP1252");
    CHECK(contains(text, "'\\X2\\00D8\\X0\\20 Rohr'"));
    CHECK(contains(text, "'Gr\\X2\\00F600DF\\X0\\e'"));
  }

  // Files in UTF-8 and in STEP's escapes are kept as they are.
  for (const char* language : {"", "hu_HU"}) {
    std::string original = recoded_names({"Gr\xC3\xB6\xC3\x9F" "e"}, "", recoding);
    const std::string utf8 = recoded_names({"Gr\xC3\xB6\xC3\x9F" "e"}, language, recoding);
    CHECK(utf8 == original);
    CHECK(recoding.code_page == "UTF-8");
    CHECK(recoding.utf8 == 1);
    CHECK(recoding.decoded == 0);
    CHECK(describe(recoding) == "STEP names: UTF-8 (1 of 2 names not ASCII)");

    original = recoded_names({"Gr\\X2\\00F600DF\\X0\\e", "\\S\\D"}, "", recoding);
    const std::string escaped = recoded_names({"Gr\\X2\\00F600DF\\X0\\e", "\\S\\D"}, language, recoding);
    CHECK(escaped == original);
    CHECK(contains(escaped, "'Gr\\X2\\00F600DF\\X0\\e'"));
    CHECK(recoding.code_page == "UTF-8");
    CHECK(recoding.not_ascii == 0);
    CHECK(recoding.decoded == 0);
  }
}

void test_step_name_central_european(const std::string& dir) {
  // A file of Hungarian names in CP1250 (mitcad#5274) reads them right
  // with the Hungarian language and without a language.
  for (const char* language : {"", "hu_HU.UTF-8"}) {
    mitcad::io::set_step_name_language(language);
    const std::vector<std::string> names = names_read_from_raw_bytes(
        dir + "/names-cp1250.step", {"Zs\xE1" "moly", "L\xE9" "pcs\xF5", "F\xFB" "r\xE9" "sz"});
    CHECK(names.size() == 3);
    if (names.size() == 3) {
      CHECK(names[0] == "Zs\xC3\xA1" "moly");
      CHECK(names[1] == "L\xC3\xA9" "pcs\xC5\x91");
      CHECK(names[2] == "F\xC5\xB1" "r\xC3\xA9" "sz");
    }
  }
  mitcad::io::set_step_name_language("");
}

void test_step_null_face_bound(const std::string& dir) {
  // A box whose face has a bound the reader cannot resolve (mitcad#2028,
  // port patch 1820): it opens with its product's name instead of crashing
  // in OCCT's sub-shape name pass.
  const std::string path = dir + "/null-face-bound.step";
  {
    std::ofstream file(path, std::ios::binary | std::ios::trunc);
    file << mitcad::test::kStepNullFaceBound;
  }
  const mitcad::io::StepRead read = mitcad::io::read_step_structured(path, false);
  CHECK(!read.assembly);
  CHECK(read.bodies.size() == 1);
  if (read.bodies.size() == 1) {
    CHECK(read.bodies[0].name == "Null bound box");
    CHECK(near(volume(read.bodies[0].shape), 1000.0, 1e-6));
  }
}

void test_iges(const std::string& dir) {
  const std::vector<Body> bodies = sample_bodies();
  for (const bool solids : {true, false}) {
    const std::string path = dir + (solids ? "/bodies-solids.igs" : "/bodies-faces.iges");
    mitcad::io::write_iges(path, bodies, {mitcad::io::LengthUnit::Millimeter, solids});
    std::vector<Body> read = mitcad::io::read_iges(path);
    CHECK(read.size() == 2);
    if (read.size() != 2) {
      continue;
    }
    // Sewn bodies need not keep the file order.
    std::sort(read.begin(), read.end(), [](const Body& a, const Body& b) {
      return bbox(a.shape).min[0] < bbox(b.shape).min[0];
    });
    for (std::size_t i = 0; i < 2; ++i) {
      check_same_solid(bodies[i].shape, read[i].shape);
      CHECK(same_color(read[i].color, bodies[i].color, 1e-2));
    }
    // IGES names are ASCII.
    CHECK(read[0].name == "Filleted block");
    CHECK(read[1].name == "Holed block _");
  }
  // Inches: the reader converts to millimetres.
  const std::string inch_path = dir + "/bodies-inch.igs";
  mitcad::io::write_iges(inch_path, {bodies[1]}, {mitcad::io::LengthUnit::Inch, true});
  const std::vector<Body> read = mitcad::io::read_iges(inch_path);
  CHECK(read.size() == 1);
  if (!read.empty()) {
    check_same_solid(bodies[1].shape, read[0].shape);
  }
}

void test_triangulate_keeps_original() {
  const TopoDS_Shape block = filleted_block();
  const TopoDS_Shape mesh = mitcad::io::triangulate(block, mitcad::io::MeshOptions{});
  CHECK(mitcad::io::mesh_stats(block).triangles == 0);
  const mitcad::io::MeshStats stats = mitcad::io::mesh_stats(mesh);
  CHECK(stats.triangles > 100);
  CHECK(stats.faces == static_cast<std::size_t>(count(block, TopAbs_FACE)));
  CHECK(!mitcad::io::is_mesh(block));
  bool threw = false;
  try {
    mitcad::io::triangulate(block, mitcad::io::MeshOptions{0.0, 0.5, false, 0, false, false});
  } catch (const mitcad::io::Error&) {
    threw = true;
  }
  CHECK(threw);
}

// A hemispherical dome shell (mitcad#398): sphere faces of radii 4450 and
// 4550 mm times `scale`, and a flat ring.
TopoDS_Shape dome(double scale) {
  const double quarter = 2.0 * std::atan(1.0);
  const gp_Ax2 axis;
  const TopoDS_Shape outer = BRepPrimAPI_MakeSphere(axis, 4550.0 * scale, 0.0, quarter).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeSphere(axis, 4450.0 * scale, 0.0, quarter).Shape();
  return BRepAlgoAPI_Cut(outer, inner).Shape();
}

// Per face: its surface type and triangle count.
std::vector<std::pair<GeomAbs_SurfaceType, int>> face_triangles(const TopoDS_Shape& meshed) {
  std::vector<std::pair<GeomAbs_SurfaceType, int>> faces;
  for (TopExp_Explorer it(meshed, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(face, location);
    faces.emplace_back(BRepAdaptor_Surface(face).GetType(),
                       triangulation.IsNull() ? -1 : triangulation->NbTriangles());
  }
  return faces;
}

// Building-scale doubly curved faces (mitcad#398): the default export
// mesh gives each sphere face of a 9 m dome at most about the preset's
// triangles (with the absolute 0.03 mm, about 1.5 million in all), while
// a dome of 9 cm meshes exactly as without the limit. Counts, not times.
void test_building_scale_sphere(const std::string& dir) {
  using mitcad::io::MeshOptions;
  using mitcad::io::Refinement;
  const MeshOptions medium = MeshOptions::from(Refinement::Medium);
  CHECK(medium.face_triangles == 20000);
  const TopoDS_Shape big = dome(1.0);
  const TopoDS_Shape small = dome(0.01);
  CHECK(count(big, TopAbs_FACE) == 3);

  // The floor: none for the small dome's faces or the ring; a large
  // cylinder's side has the turn's (mitcad#438: 2e-5 of its radius), its
  // flat ends none.
  for (TopExp_Explorer it(small, TopAbs_FACE); it.More(); it.Next()) {
    CHECK(mitcad::io::face_deviation_floor(TopoDS::Face(it.Current()), 0.03, 20000) == 0.0);
  }
  for (TopExp_Explorer it(big, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const double floor = mitcad::io::face_deviation_floor(face, 0.03, 20000);
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Sphere) {
      // 0.8 * 2 pi R / 20000: 1.13 mm for R 4.5 m.
      CHECK(floor > 1.0 && floor < 1.25);
    } else {
      CHECK(floor == 0.0);
    }
  }
  const TopoDS_Shape tank = BRepPrimAPI_MakeCylinder(5000.0, 20000.0).Shape();
  for (TopExp_Explorer it(tank, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const double floor = mitcad::io::face_deviation_floor(face, 0.03, 20000);
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder) {
      CHECK(near(floor, 5000.0 * kTurnDeviation, 1e-6)); // 0.0987 mm
    } else {
      CHECK(floor == 0.0);
    }
  }

  // The default export mesh of the big dome: bounded per sphere face.
  std::size_t total = 0;
  for (const auto& [type, triangles] : face_triangles(mitcad::io::triangulate(big, medium))) {
    CHECK(triangles > 0);
    if (type == GeomAbs_Sphere) {
      std::printf("Dome sphere face: %d triangles\n", triangles);
      CHECK(triangles > 5000 && triangles <= 30000);
    }
    total += static_cast<std::size_t>(std::max(triangles, 0));
  }
  CHECK(total <= 70000);
  // An STL file of it with the default options: a few megabytes.
  const std::string path = dir + "/dome.stl";
  mitcad::io::write_stl(path, {big}, mitcad::io::StlWriteOptions{});
  const auto size = std::filesystem::file_size(path);
  std::printf("Dome STL: %llu bytes\n", static_cast<unsigned long long>(size));
  CHECK(size < 84 + 50 * 70000);

  // The small dome: the same triangles with the limit as without it.
  MeshOptions unlimited = medium;
  unlimited.face_triangles = 0;
  const auto limited = face_triangles(mitcad::io::triangulate(small, medium));
  const auto absolute = face_triangles(mitcad::io::triangulate(small, unlimited));
  CHECK(limited == absolute);

  // Meshed in place (the 3D view's meshes, made on the model's thread):
  // every face triangulated within the bound; meshing again keeps them.
  const TopoDS_Shape shown = dome(1.0);
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  CHECK(!mitcad::io::has_triangulation(shown));
  CHECK(mitcad::io::mesh_in_place(shown, view));
  CHECK(mitcad::io::has_triangulation(shown));
  std::vector<const Poly_Triangulation*> first;
  for (TopExp_Explorer it(shown, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    first.push_back(triangulation.get());
  }
  for (const auto& [type, triangles] : face_triangles(shown)) {
    if (type == GeomAbs_Sphere) {
      std::printf("Dome sphere face in place: %d triangles\n", triangles);
      CHECK(triangles > 5000 && triangles <= 30000);
    }
  }
  CHECK(mitcad::io::mesh_in_place(shown, view));
  std::size_t kept = 0;
  std::size_t index = 0;
  for (TopExp_Explorer it(shown, TopAbs_FACE); it.More(); it.Next(), ++index) {
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    kept += triangulation.get() == first[index] ? 1 : 0;
  }
  CHECK(kept == first.size());
}

// The faces' triangulations, in the shape's order.
std::vector<const Poly_Triangulation*> triangulation_pointers(const TopoDS_Shape& shape) {
  std::vector<const Poly_Triangulation*> meshes;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    meshes.push_back(BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).get());
  }
  return meshes;
}

// A cancel pressed before the meshing starts.
class StopAtOnce : public Message_ProgressIndicator {
public:
  bool UserBreak() override { return true; }
  void Show(const Message_ProgressScope&, const bool) override {}
};

// The view's meshes of several bodies at once (mitcad#438): one meshing of
// all their faces gives each face the triangulation that meshing the bodies
// one by one gives it (the face bound included), a body's copy in another
// placement shares its faces' triangulations, a mesh body is left as it
// is, triangulations already made are kept, and a stopped range stops it.
// Counts, not times.
void test_mesh_all_in_place() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  const auto bodies = [] {
    return std::vector<TopoDS_Shape>{dome(1.0), dome(0.01), filleted_block(), holed_block()};
  };
  const std::vector<TopoDS_Shape> alone = bodies();
  for (const TopoDS_Shape& body : alone) {
    CHECK(mitcad::io::mesh_in_place(body, view));
  }

  std::vector<TopoDS_Shape> together = bodies();
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(0.0, 200.0, 0.0));
  const TopoDS_Shape copy = together[2].Moved(TopLoc_Location(aside));
  together.push_back(copy);
  const TopoDS_Shape plain = mitcad::io::triangulate(holed_block(), MeshOptions{});
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> facets =
      BRep_Tool::Triangulation(TopoDS::Face(TopExp_Explorer(plain, TopAbs_FACE).Current()), location);
  const TopoDS_Shape mesh = mitcad::io::mesh_body(facets);
  together.push_back(mesh);
  CHECK(mitcad::io::mesh_all_in_place(together, view) == together.size());
  for (std::size_t i = 0; i < alone.size(); ++i) {
    CHECK(mitcad::io::has_triangulation(together[i]));
    CHECK(face_triangles(together[i]) == face_triangles(alone[i]));
  }
  for (const auto& [type, triangles] : face_triangles(together[0])) {
    if (type == GeomAbs_Sphere) {
      std::printf("Dome sphere face meshed with the others: %d triangles\n", triangles);
      CHECK(triangles > 5000 && triangles <= 30000);
    }
  }
  CHECK(mitcad::io::has_triangulation(copy));
  CHECK(triangulation_pointers(copy) == triangulation_pointers(together[2]));
  CHECK(triangulation_pointers(mesh) == std::vector<const Poly_Triangulation*>{facets.get()});

  // Meshed already: kept, and counted with the one meshed now.
  const auto first = triangulation_pointers(together[0]);
  const TopoDS_Shape fresh = filleted_block();
  CHECK(mitcad::io::mesh_all_in_place({together[0], fresh}, view) == 2);
  CHECK(triangulation_pointers(together[0]) == first);
  CHECK(face_triangles(fresh) == face_triangles(alone[2]));

  // Stopped: nothing meshed, nothing counted.
  const occ::handle<StopAtOnce> stop = new StopAtOnce();
  const std::vector<TopoDS_Shape> stopped{dome(1.0), filleted_block()};
  CHECK(mitcad::io::mesh_all_in_place(stopped, view, stop->Start()) == 0);
  CHECK(!mitcad::io::has_triangulation(stopped[0]));
  CHECK(!mitcad::io::has_triangulation(stopped[1]));
  // A copy's triangles too (mitcad#6426), which says so.
  bool cancelled = false;
  try {
    const occ::handle<StopAtOnce> at_once = new StopAtOnce();
    mitcad::io::indexed_mesh(holed_block(), view, at_once->Start());
  } catch (const mitcad::io::Cancelled&) {
    cancelled = true;
  }
  CHECK(cancelled);

  // Nothing to mesh.
  CHECK(mitcad::io::mesh_all_in_place({}, view) == 0);
  CHECK(mitcad::io::mesh_all_in_place({TopoDS_Shape()}, view) == 0);
}

// A 60 x 40 x 5 mm plate with 24 through holes of 4 mm: two planes with
// many hole wires (mitcad#635).
TopoDS_Shape perforated_plate() {
  BRep_Builder builder;
  TopoDS_Compound holes;
  builder.MakeCompound(holes);
  for (int x = 0; x < 6; ++x) {
    for (int y = 0; y < 4; ++y) {
      builder.Add(holes, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(5.0 + 10.0 * x, 5.0 + 10.0 * y, -1.0), gp::DZ()),
                                                  2.0, 7.0)
                             .Shape());
    }
  }
  return BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(60.0, 40.0, 5.0).Shape(), holes).Shape();
}

// A progress that watches a read's transfer (mitcad#2032): it has advanced
// once its position is above zero, which only the transfer moves (the
// parsing before it takes no range); with `stop` its user break says yes
// from then on, as a memory guard or a user's cancel that comes during the
// transfer. It counts the user breaks asked from then on.
class TransferWatch : public Message_ProgressIndicator {
public:
  explicit TransferWatch(bool stop) : m_stop(stop) {}

  bool UserBreak() override {
    if (!m_advanced.load()) {
      return false;
    }
    m_asked_after.fetch_add(1);
    return m_stop;
  }
  void Show(const Message_ProgressScope&, const bool) override {
    if (GetPosition() > 0.0) {
      m_advanced.store(true);
    }
  }

  bool advanced() const { return m_advanced.load(); }
  int asked_after() const { return m_asked_after.load(); }

private:
  const bool m_stop;
  std::atomic<bool> m_advanced{false};
  std::atomic<int> m_asked_after{0};
};

// Whether `read` throws mitcad::io::Cancelled (any other exception fails
// the check and is not one).
template <class Read>
bool read_cancelled(Read&& read) {
  try {
    read();
  } catch (const mitcad::io::Cancelled&) {
    return true;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "test_io.cpp: a stopped read failed otherwise: %s\n", error.what());
  }
  return false;
}

// STEP and IGES reads stopped by their progress range (mitcad#2032, the
// command's memory guard and the user's cancel): the file is parsed, which
// nothing stops, and its transfer runs within the range. A range that
// breaks during the transfer, or from the start (before the transfer), makes
// the read fail as cancelled, giving no bodies and no document; a range
// that does not break moves with the transfer and the read is whole.
void test_reads_stopped_in_transfer(const std::string& dir) {
  const std::vector<Body> bodies = sample_bodies();
  const std::string step = dir + "/stopped-transfer.step";
  const std::string iges = dir + "/stopped-transfer.igs";
  mitcad::io::write_step(step, bodies);
  mitcad::io::write_iges(iges, bodies);

  // Not stopped: the transfer moves the range on, and the read is whole.
  {
    const occ::handle<TransferWatch> watch = new TransferWatch(false);
    const std::vector<Body> read = mitcad::io::read_step(step, watch->Start());
    CHECK(read.size() == 2);
    CHECK(watch->advanced());
  }
  {
    const occ::handle<TransferWatch> watch = new TransferWatch(false);
    const std::vector<Body> read = mitcad::io::read_iges(iges, watch->Start());
    CHECK(read.size() == 2);
    CHECK(watch->advanced());
  }

  // Stopped during the transfer: once it has moved on, the break says yes.
  {
    const occ::handle<TransferWatch> watch = new TransferWatch(true);
    CHECK(read_cancelled([&] { mitcad::io::read_step(step, watch->Start()); }));
    CHECK(watch->advanced());
    CHECK(watch->asked_after() >= 1);
  }
  {
    const occ::handle<TransferWatch> watch = new TransferWatch(true);
    CHECK(read_cancelled([&] { mitcad::io::read_step_structured(step, true, watch->Start()); }));
    CHECK(watch->advanced());
  }
  {
    const occ::handle<TransferWatch> watch = new TransferWatch(true);
    CHECK(read_cancelled([&] { mitcad::io::read_iges(iges, watch->Start()); }));
    CHECK(watch->advanced());
  }
  // Through read_file, as the bridge reads a STEP or IGES file.
  {
    const occ::handle<TransferWatch> watch = new TransferWatch(true);
    CHECK(read_cancelled([&] { mitcad::io::read_file(step, watch->Start()); }));
  }

  // Stopped from the start: the read ends after the parsing, before the
  // transfer moves at all.
  {
    const occ::handle<Message_ProgressIndicator> stop = new StopAtOnce;
    CHECK(read_cancelled([&] { mitcad::io::read_step(step, stop->Start()); }));
  }
  {
    const occ::handle<Message_ProgressIndicator> stop = new StopAtOnce;
    CHECK(read_cancelled([&] { mitcad::io::read_iges(iges, stop->Start()); }));
  }

  // A read after a stopped one is whole (nothing of the stopped one stays
  // in the readers' shared settings).
  CHECK(mitcad::io::read_step(step).size() == 2);
}

// What a meshing reports (mitcad#635): every face meshed the first time,
// kept the second; planes through Delabella (MeshOptions::fast_planes)
// have the same nodes and as many triangles as by default, faces and
// shared edges agreeing.
void test_mesh_report_and_fast_planes() {
  using mitcad::io::MeshOptions;
  using mitcad::io::MeshReport;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  const TopoDS_Shape plate = perforated_plate();
  MeshReport first;
  CHECK(mitcad::io::mesh_in_place(plate, view, Message_ProgressRange(), &first));
  CHECK(first.faces == 30);
  CHECK(first.meshed == 30);
  CHECK(first.kept == 0);
  CHECK(first.failed == 0);
  CHECK(first.total > 0.0 && first.triangulate > 0.0);
  CHECK(!first.slowest.empty() && first.slowest.front().surface == "plane" &&
        first.slowest.front().wires == 25);
  CHECK(first.line().find("faces=30 kept=0 meshed=30") == 0);
  MeshReport again;
  CHECK(mitcad::io::mesh_in_place(plate, view, Message_ProgressRange(), &again));
  CHECK(again.kept == 30 && again.meshed == 0);

  MeshOptions fast = view;
  fast.fast_planes = true;
  const TopoDS_Shape quick = perforated_plate();
  MeshReport report;
  CHECK(mitcad::io::mesh_in_place(quick, fast, Message_ProgressRange(), &report));
  CHECK(report.meshed == 30 && report.failed == 0);
  const mitcad::io::MeshStats slow = mitcad::io::mesh_stats(plate);
  const mitcad::io::MeshStats delabella = mitcad::io::mesh_stats(quick);
  std::printf("Perforated plate: %zu triangles, %zu nodes by default; %zu, %zu with fast planes\n", slow.triangles,
              slow.nodes, delabella.triangles, delabella.nodes);
  CHECK(delabella.nodes == slow.nodes);
  CHECK(delabella.triangles == slow.triangles);
  CHECK(face_triangles(quick) == face_triangles(plate));
}

// Triangles that lie flat across a free-form face are split onto it (the
// mesher left a mold's lofted wall 0.6 mm off at 0.005 mm asked for), and
// those that hold stay as they are.
void test_deviation_held() {
  // A wall bulging by 2 mm over its 40 mm, 16 mm high.
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  for (int row = 1; row <= 2; ++row) {
    const double z = 16.0 * (row - 1);
    poles(1, row) = gp_Pnt(0.0, 0.0, z);
    poles(2, row) = gp_Pnt(20.0, 4.0 + z / 16.0, z);
    poles(3, row) = gp_Pnt(40.0, 0.0, z);
  }
  const occ::handle<Geom_BezierSurface> wall = new Geom_BezierSurface(poles);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wall, 1e-7).Face();
  // Two rows of points along its long edges, 16 pieces each, and one flat
  // strip of triangles leaning over the middle: each long.
  mitcad::io::FaceTriangles mesh;
  const auto add = [&](double u, double v) {
    mesh.parameters.emplace_back(u, v);
    mesh.points.push_back(wall->Value(u, v));
    return static_cast<int>(mesh.points.size() - 1);
  };
  constexpr int kPieces = 16;
  std::vector<int> low;
  std::vector<int> high;
  for (int k = 0; k <= kPieces; ++k) {
    low.push_back(add(static_cast<double>(k) / kPieces, 0.0));
    high.push_back(add(static_cast<double>(k) / kPieces, 1.0));
  }
  // A fan from the first corner of the low edge over the whole high one,
  // and one from the last corner of the high edge over the low one.
  for (std::size_t k = 0; k < kPieces; ++k) {
    mesh.triangles.push_back({low.front(), high[k + 1], high[k]});
    mesh.triangles.push_back({high.back(), low[k], low[k + 1]});
  }
  const mitcad::io::FaceTriangles before = mesh;
  CHECK(mitcad::io::triangles_deviation(face, mesh) > 1.0);
  const auto area_of = [](const mitcad::io::FaceTriangles& m) {
    double sum = 0.0;
    double least = 1e9;
    for (const std::array<int, 3>& t : m.triangles) {
      const auto uv = [&](int i) { return m.parameters[static_cast<std::size_t>(i)].XY(); };
      const double turned = 0.5 * (uv(t[1]) - uv(t[0])).Crossed(uv(t[2]) - uv(t[0]));
      sum += turned;
      least = std::min(least, turned);
    }
    return std::pair<double, double>(sum, least);
  };
  const std::size_t added = mitcad::io::hold_deviation(face, mesh, 0.005);
  CHECK(added > 0);
  CHECK(mesh.points.size() == before.points.size() + added);
  CHECK(mitcad::io::triangles_deviation(face, mesh) <= 0.0051);
  // Still the whole face once, nothing turned over.
  CHECK(near(area_of(mesh).first, 1.0, 1e-9));
  CHECK(area_of(mesh).second > 0.0);
  // The boundary's pieces are the ones it had.
  std::map<std::pair<int, int>, int> edges;
  for (const std::array<int, 3>& t : mesh.triangles) {
    for (std::size_t k = 0; k < 3; ++k) {
      ++edges[std::minmax(t[k], t[(k + 1) % 3])];
    }
  }
  const auto rim = std::count_if(edges.begin(), edges.end(), [](const auto& e) { return e.second == 1; });
  CHECK(rim == 2 * kPieces + 2);
  CHECK(std::all_of(edges.begin(), edges.end(), [](const auto& e) { return e.second <= 2; }));
  // The same again: nothing more to split, nothing changed.
  const mitcad::io::FaceTriangles held = mesh;
  CHECK(mitcad::io::hold_deviation(face, mesh, 0.005) == 0);
  CHECK(mesh.triangles == held.triangles);
  // What an export or the view splits a face by (mitcad#8095): the wall lies
  // off the strip, and no longer off what was held.
  CHECK(mitcad::io::surface_left(face, before, 0.01));
  CHECK(!mitcad::io::surface_left(face, held, 0.01));
  // A flat sheet whose parameters run in curves: the diagonal's middle by
  // its parameters lies 2 mm beside it, on the triangle next to it, so the
  // two triangles cover the sheet and stay.
  for (int row = 1; row <= 2; ++row) {
    const double y = 16.0 * (row - 1);
    poles(1, row) = gp_Pnt(0.0, y, 0.0);
    poles(2, row) = gp_Pnt(20.0, y + 4.0, 0.0);
    poles(3, row) = gp_Pnt(40.0, y, 0.0);
  }
  const occ::handle<Geom_BezierSurface> sheet = new Geom_BezierSurface(poles);
  const TopoDS_Face covered = BRepBuilderAPI_MakeFace(sheet, 1e-7).Face();
  mitcad::io::FaceTriangles two;
  for (const auto& [u, v] : {std::pair(0.0, 0.0), std::pair(1.0, 0.0), std::pair(1.0, 1.0), std::pair(0.0, 1.0)}) {
    two.parameters.emplace_back(u, v);
    two.points.push_back(sheet->Value(u, v));
  }
  two.triangles = {{0, 1, 2}, {0, 2, 3}};
  CHECK(mitcad::io::triangles_deviation(covered, two) > 1.0);
  CHECK(!mitcad::io::surface_left(covered, two, 0.01));
  // A tube: its surface closes on itself, and the mesher left no point between
  // the two sides of the seam. The edge from the one side to the other has
  // both ends in one place and the whole tube round between them: it is split
  // like any other (mitcad#8095: a thin pipe kept triangles across it).
  NCollection_Array2<gp_Pnt> rings(1, 4, 1, 2);
  for (int row = 1; row <= 2; ++row) {
    const double z = 16.0 * (row - 1);
    rings(1, row) = gp_Pnt(0.0, 0.0, z);
    rings(2, row) = gp_Pnt(6.0, 4.0, z);
    rings(3, row) = gp_Pnt(-6.0, 4.0, z);
    rings(4, row) = gp_Pnt(0.0, 0.0, z);
  }
  const occ::handle<Geom_BezierSurface> loop = new Geom_BezierSurface(rings);
  const TopoDS_Face tube = BRepBuilderAPI_MakeFace(loop, 1e-7).Face();
  mitcad::io::FaceTriangles pinched;
  const auto on_tube = [&](double u, double v) {
    pinched.parameters.emplace_back(u, v);
    pinched.points.push_back(loop->Value(u, v));
    return static_cast<int>(pinched.points.size() - 1);
  };
  constexpr int kRound = 32;
  std::vector<int> bottom;
  std::vector<int> top;
  for (int k = 0; k <= kRound; ++k) {
    bottom.push_back(on_tube(static_cast<double>(k) / kRound, 0.0));
    top.push_back(on_tube(static_cast<double>(k) / kRound, 1.0));
  }
  const int left = on_tube(0.0, 0.5);
  const int right = on_tube(1.0, 0.5);
  CHECK(pinched.points[static_cast<std::size_t>(left)].Distance(pinched.points[static_cast<std::size_t>(right)]) < 1e-9);
  for (std::size_t k = 0; k < kRound; ++k) {
    pinched.triangles.push_back({left, bottom[k], bottom[k + 1]});
    pinched.triangles.push_back({left, top[k + 1], top[k]});
  }
  pinched.triangles.push_back({left, bottom.back(), right});
  pinched.triangles.push_back({left, right, top.back()});
  CHECK(mitcad::io::surface_left(tube, pinched, 0.04));
  CHECK(mitcad::io::hold_deviation(tube, pinched, 0.02) > 0);
  CHECK(mitcad::io::triangles_deviation(tube, pinched) <= 0.0201);
  CHECK(!mitcad::io::surface_left(tube, pinched, 0.04));
  CHECK(near(area_of(pinched).first, 1.0, 1e-9));
  CHECK(area_of(pinched).second > 0.0);
  // A plane is left alone, whatever its triangles.
  mitcad::io::FaceTriangles flat;
  flat.points = {gp_Pnt(0, 0, 0), gp_Pnt(9, 0, 0), gp_Pnt(0, 9, 0)};
  flat.parameters = {gp_Pnt2d(0, 0), gp_Pnt2d(9, 0), gp_Pnt2d(0, 9)};
  flat.triangles = {{0, 1, 2}};
  CHECK(mitcad::io::hold_deviation(BRepBuilderAPI_MakeFace(gp_Pln(), 0.0, 9.0, 0.0, 9.0).Face(), flat, 1e-6) == 0);
}

// The perforated plate meshed by default and with planes through Delabella,
// compared face by face (mitcad#644): every face triangulated both ways
// and timed, the plate itself left without triangulations, planes with as
// many triangles and the same area both ways (the same boundary points),
// each face's area near its own and its deviation within its tolerance.
// A face measured by itself: a square of 10 mm in two triangles, then one
// of them turned over.
void test_compare_meshing() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions fast = view;
  fast.fast_planes = true;
  const TopoDS_Shape plate = perforated_plate();
  const mitcad::io::MeshComparison comparison = mitcad::io::compare_meshing({plate, TopoDS_Shape()}, view, fast);
  CHECK(!mitcad::io::has_triangulation(plate));
  CHECK(comparison.faces.size() == 30);
  CHECK(comparison.surfaceless == 0);
  CHECK(comparison.a.meshed == 30 && comparison.b.meshed == 30);
  CHECK(comparison.a.every_face_time.empty() && comparison.b.every_face_time.empty()); // let go
  int planes = 0;
  for (const mitcad::io::FaceMeshComparison& face : comparison.faces) {
    CHECK(face.body == 0);
    CHECK(face.a.triangulated && face.b.triangulated);
    CHECK(face.ms_a >= 0.0 && face.ms_b >= 0.0);
    CHECK(face.tolerance >= 0.01);
    CHECK(face.a.deviation <= face.tolerance && face.b.deviation <= face.tolerance);
    CHECK(face.a.folded == 0 && face.b.folded == 0);
    CHECK(relative_near(face.a.area, face.area, 1e-3));
    if (face.surface == "plane") {
      ++planes;
      CHECK(face.a.triangles == face.b.triangles);
      CHECK(relative_near(face.a.area, face.b.area, 1e-9));
      CHECK(face.a.deviation < 1e-9);
    } else {
      CHECK(face.surface == "cylinder");
      CHECK(face.a.deviation > 0.0);
    }
  }
  CHECK(planes == 6);

  BRepBuilderAPI_MakePolygon square(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(0, 10, 0), true);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), square.Wire(), true).Face();
  CHECK(!mitcad::io::face_mesh_quality(face).triangulated);
  occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(4, 2, true);
  const double corners[4][2] = {{0, 0}, {10, 0}, {10, 10}, {0, 10}};
  for (int i = 0; i < 4; ++i) {
    mesh->SetNode(i + 1, gp_Pnt(corners[i][0], corners[i][1], 0.0));
    mesh->SetUVNode(i + 1, gp_Pnt2d(corners[i][0], corners[i][1]));
  }
  mesh->SetTriangle(1, Poly_Triangle(1, 2, 3));
  mesh->SetTriangle(2, Poly_Triangle(1, 3, 4));
  BRep_Builder().UpdateFace(face, mesh);
  mitcad::io::FaceMeshQuality quality = mitcad::io::face_mesh_quality(face);
  CHECK(quality.triangulated && quality.triangles == 2 && quality.nodes == 4);
  CHECK(near(quality.area, 100.0, 1e-9));
  CHECK(quality.deviation < 1e-12 && quality.folded == 0);
  // Turned over on the first instead of beside it: a fold, and half the
  // face missing.
  mesh->SetNode(4, gp_Pnt(8, 2, 0));
  mesh->SetUVNode(4, gp_Pnt2d(8, 2));
  mesh->SetTriangle(2, Poly_Triangle(1, 4, 2));
  quality = mitcad::io::face_mesh_quality(face);
  CHECK(quality.folded == 1);
  CHECK(near(quality.area, 60.0, 1e-9));
}

// A stand-in for Delabella's planes (use_fast_plane_algorithms_for_tests,
// mitcad#644): a plane left without a triangulation, as Delabella left a
// regular quarter disc, or the default insertion's triangulation with one
// triangle more reaching 60 mm past the face, as Delabella covered a sliver
// many times over.
enum class Spoil { Nothing, Outside };

class SpoiledPlane : public IMeshTools_MeshAlgo {
public:
  SpoiledPlane(Spoil spoil, occ::handle<IMeshTools_MeshAlgo> inner) : m_spoil(spoil), m_inner(std::move(inner)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    if (m_spoil == Spoil::Nothing) {
      return;
    }
    m_inner->Perform(face, parameters, range);
    const TopoDS_Face& shape = face->GetFace();
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(shape, location);
    if (made.IsNull() || made->NbNodes() < 2 || !made->HasUVNodes()) {
      return;
    }
    const int nodes = made->NbNodes();
    const int triangles = made->NbTriangles();
    occ::handle<Poly_Triangulation> wider = new Poly_Triangulation(nodes + 1, triangles + 1, true);
    for (int i = 1; i <= nodes; ++i) {
      wider->SetNode(i, made->Node(i));
      wider->SetUVNode(i, made->UVNode(i));
    }
    for (int i = 1; i <= triangles; ++i) {
      wider->SetTriangle(i, made->Triangle(i));
    }
    const gp_Pnt2d outside(made->UVNode(1).X() + 37.0, made->UVNode(1).Y() + 49.0);
    wider->SetUVNode(nodes + 1, outside);
    wider->SetNode(nodes + 1, BRepAdaptor_Surface(shape, false).Value(outside.X(), outside.Y()));
    wider->SetTriangle(triangles + 1, Poly_Triangle(1, 2, nodes + 1));
    wider->Deflection(made->Deflection());
    BRep_Builder().UpdateFace(shape, wider);
  }

private:
  Spoil m_spoil;
  occ::handle<IMeshTools_MeshAlgo> m_inner;
};

class SpoiledPlanes : public IMeshTools_MeshAlgoFactory {
public:
  explicit SpoiledPlanes(Spoil spoil) : m_spoil(spoil) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    return new SpoiledPlane(m_spoil, BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters));
  }

private:
  Spoil m_spoil;
};

// A lens 20 mm long and 0.1 mm thick between two arcs of 1 000 mm radius:
// a sliver of a plane.
TopoDS_Shape plane_sliver() {
  const gp_Pnt a(0.0, 0.0, 0.0);
  const gp_Pnt b(20.0, 0.0, 0.0);
  const double radius = (100.0 + 0.05 * 0.05) / (2.0 * 0.05);
  const gp_Circ below(gp_Ax2(gp_Pnt(10.0, radius - 0.05, 0.0), gp::DZ()), radius);
  const gp_Circ above(gp_Ax2(gp_Pnt(10.0, 0.05 - radius, 0.0), gp::DZ()), radius);
  // Counter-clockwise round each centre: a to b along the bottom, b to a
  // along the top.
  const TopoDS_Edge bottom = BRepBuilderAPI_MakeEdge(below, a, b).Edge();
  const TopoDS_Edge top = BRepBuilderAPI_MakeEdge(above, b, a).Edge();
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(bottom, top).Wire(), true).Face();
}

// A quarter disc of 5 mm radius: two lines and an arc.
TopoDS_Shape quarter_disc() {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt x(5.0, 0.0, 0.0);
  const gp_Pnt y(0.0, 5.0, 0.0);
  const TopoDS_Edge arc = BRepBuilderAPI_MakeEdge(gp_Circ(gp::XOY(), 5.0), x, y).Edge();
  const TopoDS_Wire wire =
      BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(centre, x).Edge(), arc, BRepBuilderAPI_MakeEdge(y, centre).Edge())
          .Wire();
  return BRepBuilderAPI_MakeFace(wire, true).Face();
}

// Every plane of a meshed shape triangulated, its triangles covering the
// area its boundary's polygons enclose (io::plane_mesh_area), that area
// within `tolerance` of the face's own (relative); how many planes.
int planes_fit(const TopoDS_Shape& meshed, double tolerance) {
  int planes = 0;
  for (TopExp_Explorer it(meshed, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    ++planes;
    const mitcad::io::PlaneMeshArea area = mitcad::io::plane_mesh_area(face);
    GProp_GProps properties;
    BRepGProp::SurfaceProperties(face, properties);
    std::printf("Plane of %.4f mm²: boundary polygon %.4f mm², triangles %.4f mm²\n", properties.Mass(),
                area.boundary, area.triangles);
    CHECK(area.boundary > 0.0);
    CHECK(mitcad::io::plane_area_fits(area.triangles, area.boundary));
    CHECK(relative_near(area.boundary, properties.Mass(), tolerance));
  }
  return planes;
}

// The final display tier's planes (MeshOptions::check_planes, mitcad#644):
// through Delabella, a plane without a triangulation or with its area off
// its boundary's triangulated again by the default insertion. A perforated
// plate, a sliver and a quarter disc get triangulations covering their
// boundaries; the plate the default's triangles. With a stand-in for
// Delabella that leaves the planes without triangulations, or reaches past
// them, every plane is made again and gets the default's triangulation,
// counted in the report; the interactive tier (fast_planes unchecked)
// keeps the stand-in's.
void test_checked_planes() {
  using mitcad::io::MeshOptions;
  using mitcad::io::MeshReport;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions fast = view;
  fast.fast_planes = true;
  MeshOptions checked = fast;
  checked.check_planes = true;

  CHECK(mitcad::io::plane_area_fits(100.0, 100.09));
  CHECK(!mitcad::io::plane_area_fits(100.0, 100.2));
  CHECK(mitcad::io::plane_area_fits(0.0185, 0.018)); // 0.001 mm² at least
  CHECK(!mitcad::io::plane_area_fits(0.026, 0.018));
  CHECK(!mitcad::io::plane_area_fits(11.769, 0.018));
  CHECK(mitcad::io::plane_mesh_area(TopoDS::Face(quarter_disc())).boundary < 0.0); // not meshed

  const TopoDS_Shape reference = perforated_plate();
  CHECK(mitcad::io::mesh_in_place(reference, view));

  // Delabella, checked.
  const TopoDS_Shape plate = perforated_plate();
  MeshReport report;
  CHECK(mitcad::io::mesh_in_place(plate, checked, Message_ProgressRange(), &report));
  CHECK(report.meshed == 30 && report.failed == 0);
  CHECK(report.planes_redone == 0);
  CHECK(report.line().find("planes redone") == std::string::npos);
  CHECK(face_triangles(plate) == face_triangles(reference));
  CHECK(planes_fit(plate, 1e-2) == 6);
  // The sliver's arcs, 0.05 mm high, are polygons of a few points.
  const std::pair<TopoDS_Shape, double> shapes[] = {{plane_sliver(), 0.3}, {quarter_disc(), 1e-2}};
  for (const auto& [face, tolerance] : shapes) {
    CHECK(mitcad::io::mesh_in_place(face, checked));
    CHECK(mitcad::io::has_triangulation(face));
    CHECK(planes_fit(face, tolerance) == 1);
  }

  for (const Spoil spoil : {Spoil::Nothing, Spoil::Outside}) {
    mitcad::io::use_fast_plane_algorithms_for_tests(new SpoiledPlanes(spoil));
    // Checked: every plane made again by the default.
    const TopoDS_Shape redone = perforated_plate();
    MeshReport again;
    CHECK(mitcad::io::mesh_in_place(redone, checked, Message_ProgressRange(), &again));
    std::printf("Stand-in planes %s, checked: %s\n", spoil == Spoil::Nothing ? "missing" : "too large",
                again.line().c_str());
    CHECK(again.meshed == 30 && again.failed == 0);
    CHECK(again.planes_redone == 6);
    CHECK(again.line().find("; planes redone 6") != std::string::npos);
    CHECK(face_triangles(redone) == face_triangles(reference));
    CHECK(planes_fit(redone, 1e-2) == 6);
    const std::pair<TopoDS_Shape, double> spoilt[] = {{plane_sliver(), 0.3}, {quarter_disc(), 1e-2}};
    for (const auto& [face, tolerance] : spoilt) {
      MeshReport alone;
      CHECK(mitcad::io::mesh_in_place(face, checked, Message_ProgressRange(), &alone));
      CHECK(alone.planes_redone == 1);
      CHECK(mitcad::io::has_triangulation(face));
      CHECK(planes_fit(face, tolerance) == 1);
    }

    // Unchecked (the interactive tier): the stand-in's planes as they are.
    const TopoDS_Shape kept = perforated_plate();
    MeshReport unchecked;
    CHECK(mitcad::io::mesh_in_place(kept, fast, Message_ProgressRange(), &unchecked));
    CHECK(unchecked.planes_redone == 0);
    int spoiled = 0;
    for (TopExp_Explorer it(kept, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
        continue;
      }
      TopLoc_Location location;
      if (spoil == Spoil::Nothing) {
        spoiled += BRep_Tool::Triangulation(face, location).IsNull() ? 1 : 0;
      } else {
        const mitcad::io::PlaneMeshArea area = mitcad::io::plane_mesh_area(face);
        spoiled += area.boundary > 0.0 && !mitcad::io::plane_area_fits(area.triangles, area.boundary) ? 1 : 0;
      }
    }
    CHECK(spoiled == 6);
  }
  mitcad::io::use_fast_plane_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
}

// A face's triangulation given to the same face of a copy (mitcad#635):
// every face of a copy that shares the surfaces and curves takes its
// donor's, each edge with its polygons (a prism's top edges, its base's
// moved up, included), the meshing that follows keeps them all; a body
// made anew (its own surfaces and curves) takes none, and neither does a
// face that has a triangulation of its own.
void test_reuse_triangulations() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  BRepBuilderAPI_MakePolygon square(gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0), gp_Pnt(30, 20, 0), gp_Pnt(0, 20, 0), true);
  BRepBuilderAPI_MakeFace base(square.Wire(), true);
  BRepBuilderAPI_MakePolygon slot(gp_Pnt(5, 5, 0), gp_Pnt(5, 15, 0), gp_Pnt(25, 15, 0), gp_Pnt(25, 5, 0), true);
  base.Add(slot.Wire());
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(base.Face(), gp_Vec(0, 0, 5)).Shape();
  for (const TopoDS_Shape& donor : {perforated_plate(), prism}) {
    CHECK(mitcad::io::mesh_in_place(donor, view));
    int faces = 0;
    for (TopExp_Explorer it(donor, TopAbs_FACE); it.More(); it.Next()) {
      ++faces;
    }
    const TopoDS_Shape copy = BRepBuilderAPI_Copy(donor, false, false).Shape();
    CHECK(mitcad::io::mesh_stats(copy).triangles == 0);
    const std::size_t given = mitcad::io::reuse_triangulations(copy, {donor});
    std::printf("Reused %zu of %d faces\n", given, faces);
    CHECK(given == static_cast<std::size_t>(faces));
    CHECK(BRepTools::Triangulation(copy, 0.01, true));
    CHECK(mitcad::io::mesh_stats(copy).triangles == mitcad::io::mesh_stats(donor).triangles);
    mitcad::io::MeshReport report;
    CHECK(mitcad::io::mesh_in_place(copy, view, Message_ProgressRange(), &report));
    CHECK(report.kept == static_cast<std::size_t>(faces) && report.meshed == 0);
    CHECK(mitcad::io::reuse_triangulations(copy, {donor}) == 0);
  }
  const TopoDS_Shape plate = perforated_plate();
  const TopoDS_Shape anew = perforated_plate();
  CHECK(mitcad::io::mesh_in_place(plate, view));
  CHECK(mitcad::io::reuse_triangulations(anew, {plate}) == 0);
  CHECK(mitcad::io::reuse_triangulations(anew, {}) == 0);
}

// The area (mm²) of a face's triangulation in space, 0 without one.
double triangulated_area(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
  if (triangulation.IsNull()) {
    return 0.0;
  }
  double twice = 0.0;
  for (int t = 1; t <= triangulation->NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation->Triangle(t).Get(a, b, c);
    const gp_Pnt pa = triangulation->Node(a);
    twice += gp_Vec(pa, triangulation->Node(b)).Crossed(gp_Vec(pa, triangulation->Node(c))).Magnitude();
  }
  return 0.5 * twice;
}

// The area (mm²) of the triangles of a shape's cones.
double cone_mesh_area(const TopoDS_Shape& shape) {
  double area = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Cone) {
      area += triangulated_area(face);
    }
  }
  return area;
}

// A length x width rectangle on the xy plane, its corner at (x, 0, 0).
TopoDS_Face xy_rectangle(double x, double length, double width) {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(x, 0, 0), gp_Pnt(x + length, 0, 0), gp_Pnt(x + length, width, 0),
                                     gp_Pnt(x, width, 0), true);
  return BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
}

// A face's triangulation given to the same face placed the other way
// (GitHub #126, mitcad#1243): a prism's top is its base's face moved up by
// the face's location; a boolean that rebuilds the top keeps the move in
// its surface's placement instead. The copy's nodes are moved into the
// target face's frame, so the top lies at its height (it lay on the base,
// drawn and picked over the bottom, and was missing above); a triangulation
// copied as it was does not lie on the face (triangulation_on_face), and
// such a face is meshed rather than taken.
void test_reuse_moved_face() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  const TopoDS_Face base = xy_rectangle(0.0, 177.2, 25.0);
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0, 0, 5));
  const TopoDS_Face donor = TopoDS::Face(base.Moved(TopLoc_Location(up)));
  CHECK(mitcad::io::mesh_in_place(donor, view));
  CHECK(mitcad::io::triangulation_on_face(donor));
  // The same face with the move in its surface's placement, bounded by the
  // donor's edges as placed in it.
  const auto rebuilt = [&donor]() {
    TopLoc_Location placed;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(donor, placed);
    TopoDS_Face face;
    BRep_Builder builder;
    builder.MakeFace(face, surface, placed, BRep_Tool::Tolerance(donor));
    const TopoDS_Shape forward = donor.Oriented(TopAbs_FORWARD);
    for (TopExp_Explorer it(forward, TopAbs_WIRE); it.More(); it.Next()) {
      builder.Add(face, it.Current());
    }
    face.Orientation(donor.Orientation());
    return face;
  };
  const TopoDS_Face target = rebuilt();
  CHECK(target.Location().IsIdentity());
  CHECK(mitcad::io::reuse_triangulations(target, {donor}) == 1);
  CHECK(mitcad::io::triangulation_on_face(target));
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> given = BRep_Tool::Triangulation(target, location);
  CHECK(!given.IsNull());
  if (!given.IsNull()) {
    double lowest = 1e9;
    double highest = -1e9;
    for (int i = 1; i <= given->NbNodes(); ++i) {
      const double z = given->Node(i).Transformed(location.Transformation()).Z();
      lowest = std::min(lowest, z);
      highest = std::max(highest, z);
    }
    std::printf("Moved face: its copied nodes at z %.9g to %.9g\n", lowest, highest);
    CHECK(near(lowest, 5.0, 1e-6) && near(highest, 5.0, 1e-6));
    CHECK(relative_near(triangulated_area(target), 177.2 * 25.0, 1e-9));
  }
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(target, view, Message_ProgressRange(), &report));
  CHECK(report.kept == 1 && report.meshed == 0);
  CHECK(mitcad::io::triangulation_on_face(target));

  // The donor's triangulation as it was, in the donor's frame: it lies on
  // the base, not on the face.
  const TopoDS_Face misplaced = rebuilt();
  TopLoc_Location donor_location;
  BRep_Builder().UpdateFace(misplaced, BRep_Tool::Triangulation(donor, donor_location));
  CHECK(!mitcad::io::triangulation_on_face(misplaced));
  CHECK(!mitcad::io::triangulation_on_face(rebuilt()));
}

// The reported design's two bodies (GitHub #126, mitcad#1243): the
// 177.2 x 25 x 5 plate as shown, meshed, gives the faces a Join of a
// 6 x 25 x 10 block on its end left as they were (the top, the far end) to
// the joined body, made as the Join makes it (on a copy of the plate that
// shares its geometry, the coplanar faces merged after). Every face of the
// joined body then has a triangulation on the face covering its area, the
// faces given one kept by the meshing.
void test_reuse_join_on_end() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  const TopoDS_Shape plate = BRepPrimAPI_MakePrism(xy_rectangle(0.0, 177.2, 25.0), gp_Vec(0, 0, 5)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakePrism(xy_rectangle(177.2, 6.0, 25.0), gp_Vec(0, 0, 10)).Shape();
  CHECK(mitcad::io::mesh_in_place(plate, view));
  const TopoDS_Shape operand = BRepBuilderAPI_Copy(plate, false, false).Shape();
  BRepAlgoAPI_Fuse join(operand, block);
  CHECK(join.IsDone());
  if (!join.IsDone()) {
    return;
  }
  join.SimplifyResult();
  const TopoDS_Shape joined = join.Shape();
  CHECK(relative_near(volume(joined), 177.2 * 25.0 * 5.0 + 6.0 * 25.0 * 10.0, 1e-9));
  int faces = 0;
  for (TopExp_Explorer it(joined, TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  CHECK(faces == 8);
  const std::size_t given = mitcad::io::reuse_triangulations(joined, {plate});
  std::printf("Join on the plate's end: %zu of %d faces reused\n", given, faces);
  CHECK(given >= 1);
  for (TopExp_Explorer it(joined, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    if (!BRep_Tool::Triangulation(face, location).IsNull()) {
      CHECK(mitcad::io::triangulation_on_face(face));
    }
  }
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(joined, view, Message_ProgressRange(), &report));
  CHECK(report.kept == given);
  int covered = 0;
  for (TopExp_Explorer it(joined, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const bool on = mitcad::io::triangulation_on_face(face);
    const double exact = area(face);
    const double meshed = triangulated_area(face);
    CHECK(on);
    CHECK(near(meshed, exact, std::max(1e-6, 1e-9 * exact)));
    covered += on && near(meshed, exact, std::max(1e-6, 1e-9 * exact)) ? 1 : 0;
  }
  std::printf("Join on the plate's end: %d of %d faces meshed on the face, covering it\n", covered, faces);
}

// How many of the shape's edges have a polygon on each face's
// triangulation they bound (a seam's two count once).
int edge_polygons(const TopoDS_Shape& shape) {
  int found = 0;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      continue;
    }
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      if (!BRep_Tool::PolygonOnTriangulation(TopoDS::Edge(edges.Current()), triangulation, location).IsNull()) {
        ++found;
      }
    }
  }
  return found;
}

// Display triangulations kept in the result store (mitcad#858): the bytes
// of a meshed shape give a copy of it without triangulations the same
// triangles and edge polygons, which a meshing then keeps (nothing meshed
// again); a second time nothing; a shape of other faces, or bytes cut
// short, nothing at all (an error). A face met again in another placement
// is written once.
void test_display_mesh_bytes() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  BRep_Builder builder;
  TopoDS_Compound twice;
  builder.MakeCompound(twice);
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(50.0, 0.0, 0.0));
  builder.Add(twice, cylinder);
  builder.Add(twice, cylinder.Moved(TopLoc_Location(aside)));
  for (const TopoDS_Shape& meshed : {perforated_plate(), holed_block(), filleted_block(), TopoDS_Shape(twice)}) {
    CHECK(mitcad::io::mesh_in_place(meshed, view));
    const std::string bytes = mitcad::io::triangulation_bytes(meshed);
    // Taken for writing later (mitcad#880): the same bytes, also once the
    // shape's faces are meshed again (other triangulations, other edge
    // polygons) and after the shape is gone.
    {
      std::shared_ptr<const mitcad::io::TriangulationCapture> taken;
      std::string own;
      {
        const TopoDS_Shape held = BRepBuilderAPI_Copy(meshed, false, false).Shape();
        CHECK(mitcad::io::mesh_in_place(held, view));
        own = mitcad::io::triangulation_bytes(held);
        taken = mitcad::io::capture_triangulations(held);
        CHECK(mitcad::io::triangulation_bytes(*taken) == own);
        BRepTools::Clean(held);
        const MeshOptions coarse{0.5, 20.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
        CHECK(mitcad::io::mesh_in_place(held, coarse));
        CHECK(mitcad::io::triangulation_bytes(held) != own);
      }
      CHECK(!own.empty() && mitcad::io::triangulation_bytes(*taken) == own);
    }
    const TopoDS_Shape copy = BRepBuilderAPI_Copy(meshed, false, false).Shape();
    CHECK(mitcad::io::mesh_stats(copy).triangles == 0);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(copy, TopAbs_FACE, faces);
    // Every face counts once given one, also one in another placement that
    // shares its TShape with an earlier face or (in the copy) is a copy of it.
    const std::size_t given = mitcad::io::restore_triangulations(copy, bytes);
    std::printf("Display meshes: %zu bytes gave %zu of %d faces\n", bytes.size(), given, faces.Extent());
    CHECK(given == static_cast<std::size_t>(faces.Extent()));
    CHECK(mitcad::io::has_triangulation(copy));
    CHECK(mitcad::io::mesh_stats(copy).triangles == mitcad::io::mesh_stats(meshed).triangles);
    CHECK(mitcad::io::mesh_stats(copy).nodes == mitcad::io::mesh_stats(meshed).nodes);
    CHECK(edge_polygons(copy) == edge_polygons(meshed));
    CHECK(BRepTools::Triangulation(copy, 0.01, true));
    mitcad::io::MeshReport report;
    CHECK(mitcad::io::mesh_in_place(copy, view, Message_ProgressRange(), &report));
    CHECK(report.meshed == 0);
    CHECK(mitcad::io::restore_triangulations(copy, bytes) == 0);
    // The same bytes, cut short: nothing written.
    const TopoDS_Shape again = BRepBuilderAPI_Copy(meshed, false, false).Shape();
    bool refused = false;
    try {
      mitcad::io::restore_triangulations(again, std::string_view(bytes).substr(0, bytes.size() - 5));
    } catch (const std::runtime_error&) {
      refused = true;
    }
    CHECK(refused);
    CHECK(mitcad::io::mesh_stats(again).triangles == 0);
    // From a capture of a meshed copy instead of bytes (mitcad#881): the
    // body takes the copy's triangulations and edge polygons, the same
    // handles, as if it had been meshed itself.
    {
      const TopoDS_Shape body = BRepBuilderAPI_Copy(meshed, false, false).Shape();
      const TopoDS_Shape meshedCopy = BRepBuilderAPI_Copy(body, false, false).Shape();
      CHECK(mitcad::io::mesh_in_place(meshedCopy, view));
      const auto capture = mitcad::io::capture_triangulations(meshedCopy);
      CHECK(mitcad::io::restore_triangulations(body, *capture) == static_cast<std::size_t>(count(body, TopAbs_FACE)));
      CHECK(mitcad::io::has_triangulation(body));
      CHECK(mitcad::io::mesh_stats(body).triangles == mitcad::io::mesh_stats(meshed).triangles);
      CHECK(edge_polygons(body) == edge_polygons(meshed));
      TopLoc_Location here;
      TopLoc_Location there;
      CHECK(BRep_Tool::Triangulation(TopoDS::Face(TopExp_Explorer(body, TopAbs_FACE).Current()), here) ==
            BRep_Tool::Triangulation(TopoDS::Face(TopExp_Explorer(meshedCopy, TopAbs_FACE).Current()), there));
      CHECK(mitcad::io::restore_triangulations(body, *capture) == 0);
    }
  }
  // The cylinder twice again, sharing its TShape as the meshed compound
  // does: the repeated faces take the triangulations through it.
  {
    const TopoDS_Shape fresh = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
    TopoDS_Compound shared;
    builder.MakeCompound(shared);
    builder.Add(shared, fresh);
    builder.Add(shared, fresh.Moved(TopLoc_Location(aside)));
    const std::size_t given = mitcad::io::restore_triangulations(shared, mitcad::io::triangulation_bytes(twice));
    CHECK(given == static_cast<std::size_t>(count(shared, TopAbs_FACE)));
    CHECK(mitcad::io::has_triangulation(shared));
    CHECK(mitcad::io::mesh_stats(shared).triangles == mitcad::io::mesh_stats(twice).triangles);
  }
  // Bytes of another shape: nothing written.
  const TopoDS_Shape block = holed_block();
  CHECK(mitcad::io::mesh_in_place(block, view));
  const TopoDS_Shape other = filleted_block();
  bool refused = false;
  try {
    mitcad::io::restore_triangulations(other, mitcad::io::triangulation_bytes(block));
  } catch (const std::runtime_error&) {
    refused = true;
  }
  CHECK(refused);
  CHECK(mitcad::io::mesh_stats(other).triangles == 0);
  // So too a capture of another shape (mitcad#881).
  refused = false;
  try {
    mitcad::io::restore_triangulations(other, *mitcad::io::capture_triangulations(block));
  } catch (const std::runtime_error&) {
    refused = true;
  }
  CHECK(refused);
  CHECK(mitcad::io::mesh_stats(other).triangles == 0);
}

// The most points a circle edge of the shape's cylinder faces has in their
// triangulations (0 without one).
int circle_points(const TopoDS_Shape& meshed) {
  int most = 0;
  for (TopExp_Explorer faces(meshed, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Cylinder) {
      continue;
    }
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      continue;
    }
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (BRepAdaptor_Curve(edge).GetType() != GeomAbs_Circle) {
        continue;
      }
      const auto polygon = BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
      if (!polygon.IsNull()) {
        most = std::max(most, polygon->NbNodes());
      }
    }
  }
  return most;
}

// A stand-in for a face whose triangulation does not end (use_face_
// algorithms_for_tests, mitcad#846): a cylinder's face loops until it is
// released, never testing the stop, and then leaves a triangulation of the
// default insertion in the face it was given; other faces are triangulated
// by the default insertion and counted.
struct EndlessState {
  std::atomic<bool> entered{false};
  std::atomic<bool> release{false};
  std::atomic<bool> returned{false};
  std::atomic<int> others{0};
};

class EndlessFace : public IMeshTools_MeshAlgo {
public:
  EndlessFace(EndlessState& state, occ::handle<IMeshTools_MeshAlgo> inner, bool endless)
      : m_state(state), m_inner(std::move(inner)), m_endless(endless) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    if (!m_endless) {
      m_inner->Perform(face, parameters, range);
      ++m_state.others;
      return;
    }
    m_state.entered = true;
    while (!m_state.release) {
      std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    m_inner->Perform(face, parameters, Message_ProgressRange());
    m_state.returned = true;
  }

private:
  EndlessState& m_state;
  occ::handle<IMeshTools_MeshAlgo> m_inner;
  bool m_endless;
};

class EndlessCylinders : public IMeshTools_MeshAlgoFactory {
public:
  explicit EndlessCylinders(EndlessState& state) : m_state(state) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    return new EndlessFace(m_state, BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters),
                           type == GeomAbs_Cylinder);
  }

private:
  EndlessState& m_state;
};

// Stops once the endless face is under way and the other faces are done.
class StopWhenStuck : public Message_ProgressIndicator {
public:
  StopWhenStuck(const EndlessState& state, int others) : m_state(state), m_others(others) {}
  bool UserBreak() override { return m_state.entered && m_state.others >= m_others; }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  const EndlessState& m_state;
  int m_others;
};

// A meshing stopped while a face's triangulation does not end (mitcad#846):
// it returns as stopped within a few seconds (kMeshAbandonSeconds after the
// stop), the face counted as abandoned, the other faces keeping their
// triangulations; the abandoned face, once it ends, writes nothing into the
// shape. Then meshings go on as before, in parallel, and a meshing without
// a stop is not affected by the stand-in's absence.
void test_abandoned_face() {
  const mitcad::io::MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  EndlessState state;
  mitcad::io::use_face_algorithms_for_tests(new EndlessCylinders(state));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  const occ::handle<StopWhenStuck> stop = new StopWhenStuck(state, 2);
  mitcad::io::MeshReport report;
  const std::size_t abandonedBefore = mitcad::io::abandoned_faces();
  const auto start = std::chrono::steady_clock::now();
  const bool done = mitcad::io::mesh_in_place(cylinder, view, stop->Start(), &report);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("Endless face stopped: %.2f s; %s\n", seconds, report.line().c_str());
  CHECK(!done);
  CHECK(state.entered);
  CHECK(mitcad::test_time::within(seconds, mitcad::io::kMeshAbandonSeconds + 3.0,
                                  "stopping the endless face's meshing"));
  CHECK(report.abandoned == 1);
  CHECK(report.line().find("; abandoned 1") != std::string::npos);
  // Its worker counts in the process's abandoned faces until it ends
  // (mitcad#936).
  CHECK(mitcad::io::abandoned_faces() == abandonedBefore + 1);
  int planes = 0;
  TopoDS_Face round;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Cylinder) {
      round = face;
      CHECK(BRep_Tool::Triangulation(face, location).IsNull());
    } else {
      planes += BRep_Tool::Triangulation(face, location).IsNull() ? 0 : 1;
    }
  }
  CHECK(planes == 2);
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());

  // The abandoned face ends: its triangulation stays its private copy's.
  state.release = true;
  for (int i = 0; i < 2000 && !state.returned; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(state.returned);
  for (int i = 0; i < 2000 && mitcad::io::abandoned_faces() != abandonedBefore; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(mitcad::io::abandoned_faces() == abandonedBefore);
  std::this_thread::sleep_for(std::chrono::milliseconds(100));
  TopLoc_Location location;
  CHECK(!round.IsNull() && BRep_Tool::Triangulation(round, location).IsNull());

  // Meshings go on: with a range that is never stopped, and without one.
  const TopoDS_Shape again = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  const occ::handle<StopWhenStuck> never = new StopWhenStuck(state, 1000);
  CHECK(mitcad::io::mesh_in_place(again, view, never->Start()));
  CHECK(mitcad::io::has_triangulation(again));
  const TopoDS_Shape plain = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  mitcad::io::MeshReport plainReport;
  CHECK(mitcad::io::mesh_in_place(plain, view, Message_ProgressRange(), &plainReport));
  CHECK(mitcad::io::has_triangulation(plain));
  CHECK(plainReport.abandoned == 0 && plainReport.meshed == 3);
  CHECK(face_triangles(plain) == face_triangles(again));
}

// MeshOptions::abandon_seconds (mitcad#7292): a stopped meshing whose
// options wait less for a face that does not end returns before the default
// wait is over, here from the mesh of a job (indexed_mesh).
void test_abandon_seconds() {
  mitcad::io::MeshOptions options;
  options.abandon_seconds = 0.1;
  EndlessState state;
  mitcad::io::use_face_algorithms_for_tests(new EndlessCylinders(state));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  const occ::handle<StopWhenStuck> stop = new StopWhenStuck(state, 2);
  const std::size_t abandonedBefore = mitcad::io::abandoned_faces();
  bool cancelled = false;
  const auto start = std::chrono::steady_clock::now();
  try {
    mitcad::io::indexed_mesh(cylinder, options, stop->Start());
  } catch (const mitcad::io::Cancelled&) {
    cancelled = true;
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  CHECK(cancelled);
  CHECK(mitcad::test_time::within(seconds, mitcad::io::kMeshAbandonSeconds, "stopping with a short wait"));
  CHECK(mitcad::io::abandoned_faces() == abandonedBefore + 1);
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());

  // The abandoned face ends before its state goes.
  state.release = true;
  for (int i = 0; i < 2000 && mitcad::io::abandoned_faces() != abandonedBefore; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(mitcad::io::abandoned_faces() == abandonedBefore);
}

// A meshing whose range is never stopped while a face's triangulation does
// not end, with a time for each face (MeshOptions::face_seconds,
// mitcad#3031: GitHub #1066's preview waited 78 s for such a face): it
// returns as not stopped soon after that time, the face given up (counted
// as overdue, not as abandoned) and left without a triangulation, the
// other faces meshed. Once it ends, the face writes nothing into the shape.
void test_overdue_face() {
  mitcad::io::MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  view.face_seconds = 0.5;
  EndlessState state;
  mitcad::io::use_face_algorithms_for_tests(new EndlessCylinders(state));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  const occ::handle<StopWhenStuck> never = new StopWhenStuck(state, 1000);
  mitcad::io::MeshReport report;
  const std::size_t abandonedBefore = mitcad::io::abandoned_faces();
  const auto start = std::chrono::steady_clock::now();
  const bool done = mitcad::io::mesh_in_place(cylinder, view, never->Start(), &report);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("Endless face given up: %.2f s; %s\n", seconds, report.line().c_str());
  CHECK(done);
  CHECK(state.entered);
  CHECK(mitcad::test_time::within(seconds, view.face_seconds + 3.0, "giving up the endless face"));
  CHECK(report.overdue == 1);
  CHECK(report.abandoned == 0);
  CHECK(report.line().find("; overdue 1") != std::string::npos);
  CHECK(mitcad::io::abandoned_faces() == abandonedBefore + 1);
  int planes = 0;
  TopoDS_Face round;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Cylinder) {
      round = face;
      CHECK(BRep_Tool::Triangulation(face, location).IsNull());
    } else {
      planes += BRep_Tool::Triangulation(face, location).IsNull() ? 0 : 1;
    }
  }
  CHECK(planes == 2);
  CHECK(!mitcad::io::has_triangulation(cylinder));
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());

  state.release = true;
  for (int i = 0; i < 2000 && !state.returned; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(state.returned);
  for (int i = 0; i < 2000 && mitcad::io::abandoned_faces() != abandonedBefore; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(mitcad::io::abandoned_faces() == abandonedBefore);
  std::this_thread::sleep_for(std::chrono::milliseconds(100));
  TopLoc_Location location;
  CHECK(!round.IsNull() && BRep_Tool::Triangulation(round, location).IsNull());

  // Faces that end within their time are not affected: the same cylinder
  // meshed whole, nothing overdue.
  const TopoDS_Shape again = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  mitcad::io::MeshReport againReport;
  CHECK(mitcad::io::mesh_in_place(again, view, never->Start(), &againReport));
  CHECK(mitcad::io::has_triangulation(again));
  CHECK(againReport.overdue == 0 && againReport.abandoned == 0);
}

// A stand-in for a face's triangulation that throws what OCCT's own
// failures are not (use_face_algorithms_for_tests, mitcad#936): a
// std::runtime_error, or std::bad_alloc as a plain allocation that fails.
class ThrowingFace : public IMeshTools_MeshAlgo {
public:
  explicit ThrowingFace(bool allocation) : m_allocation(allocation) {}

  void Perform(const IMeshData::IFaceHandle&, const IMeshTools_Parameters&, const Message_ProgressRange&) override {
    if (m_allocation) {
      throw std::bad_alloc();
    }
    throw std::runtime_error("a face's triangulation threw");
  }

private:
  bool m_allocation;
};

// A cylinder's face through ThrowingFace, the others through the default
// insertion.
class ThrowingCylinders : public IMeshTools_MeshAlgoFactory {
public:
  explicit ThrowingCylinders(bool allocation) : m_allocation(allocation) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    if (type == GeomAbs_Cylinder) {
      return new ThrowingFace(m_allocation);
    }
    return BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters);
  }

private:
  bool m_allocation;
};

// A range that is never stopped: the meshing's own workers (mesh_in_place).
class NeverStops : public Message_ProgressIndicator {
public:
  bool UserBreak() override { return false; }
  void Show(const Message_ProgressScope&, const bool) override {}
};

// How many of a cylinder's planes have a triangulation; `roundMeshed`:
// whether its round face has one.
int meshed_planes(const TopoDS_Shape& cylinder, bool& roundMeshed) {
  int planes = 0;
  roundMeshed = false;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const bool meshed = !BRep_Tool::Triangulation(face, location).IsNull();
    if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Cylinder) {
      roundMeshed = meshed;
    } else {
      planes += meshed ? 1 : 0;
    }
  }
  return planes;
}

// A face whose triangulation throws something other than OCCT's failures
// (mitcad#936): with a range that can be stopped (the meshing's own
// detached workers, where an escaping exception ended the process through
// std::terminate) and without one (OCCT's pool, which threw it again on
// the meshing's thread), the meshing returns with that face failed and
// without a triangulation, the other faces meshed, the process alive. An
// allocation that fails leaves the face failed too, and the meshing then
// throws "out of memory", the other faces meshed.
void test_throwing_face() {
  const mitcad::io::MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  const bool ranges[] = {true, false};
  for (const bool active : ranges) {
    const occ::handle<NeverStops> never = new NeverStops();
    mitcad::io::use_face_algorithms_for_tests(new ThrowingCylinders(false));
    const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
    mitcad::io::MeshReport report;
    bool done = false;
    bool threw = false;
    try {
      done = mitcad::io::mesh_in_place(cylinder, view, active ? never->Start() : Message_ProgressRange(), &report);
    } catch (const std::exception& error) {
      threw = true;
      std::printf("Throwing face (%s): unexpected %s\n", active ? "own workers" : "OCCT's pool", error.what());
    }
    mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
    std::printf("Throwing face (%s): %s\n", active ? "own workers" : "OCCT's pool", report.line().c_str());
    CHECK(!threw);
    CHECK(done);
    CHECK(report.faces == 3 && report.failed == 1 && report.meshed == 2 && report.abandoned == 0);
    bool roundMeshed = true;
    CHECK(meshed_planes(cylinder, roundMeshed) == 2);
    CHECK(!roundMeshed);
  }
  for (const bool active : ranges) {
    const occ::handle<NeverStops> never = new NeverStops();
    mitcad::io::use_face_algorithms_for_tests(new ThrowingCylinders(true));
    const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
    std::string message;
    try {
      mitcad::io::mesh_in_place(cylinder, view, active ? never->Start() : Message_ProgressRange());
    } catch (const mitcad::io::Error& error) {
      message = error.what();
    } catch (const std::exception& error) {
      message = std::string("unexpected ") + error.what();
    }
    mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
    std::printf("Face out of memory (%s): %s\n", active ? "own workers" : "OCCT's pool", message.c_str());
    CHECK(message == "triangulation: out of memory");
    bool roundMeshed = true;
    CHECK(meshed_planes(cylinder, roundMeshed) == 2);
    CHECK(!roundMeshed);
  }
  // Meshings go on as before.
  const TopoDS_Shape plain = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  CHECK(mitcad::io::mesh_in_place(plain, view));
  CHECK(mitcad::io::has_triangulation(plain));
}

// Stand-ins for a cone's triangulation (use_face_algorithms_for_tests,
// mitcad#8122): one that fails, and the default insertion's with half of its
// triangles left out.
class FailingFace : public IMeshTools_MeshAlgo {
public:
  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters&,
               const Message_ProgressRange&) override {
    face->SetStatus(IMeshData_Failure);
  }
};

class HalvedFace : public IMeshTools_MeshAlgo {
public:
  explicit HalvedFace(occ::handle<IMeshTools_MeshAlgo> inner) : m_inner(std::move(inner)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    m_inner->Perform(face, parameters, range);
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> whole = BRep_Tool::Triangulation(face->GetFace(), location);
    if (whole.IsNull()) {
      return;
    }
    const occ::handle<Poly_Triangulation> half =
        new Poly_Triangulation(whole->NbNodes(), whole->NbTriangles() / 2, true, false);
    for (int i = 1; i <= whole->NbNodes(); ++i) {
      half->SetNode(i, whole->Node(i));
      half->SetUVNode(i, whole->UVNode(i));
    }
    for (int i = 1; i <= half->NbTriangles(); ++i) {
      half->SetTriangle(i, whole->Triangle(i));
    }
    BRep_Builder().UpdateFace(face->GetFace(), half);
  }

private:
  occ::handle<IMeshTools_MeshAlgo> m_inner;
};

// The first algorithm asked for a cone fails; the next is the default
// insertion, halved with `halved`.
class ConeFailsFirst : public IMeshTools_MeshAlgoFactory {
public:
  explicit ConeFailsFirst(bool halved) : m_halved(halved) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    if (type == GeomAbs_Cone && m_cones++ == 0) {
      return new FailingFace();
    }
    const occ::handle<IMeshTools_MeshAlgo> whole = BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters);
    if (type == GeomAbs_Cone && m_halved) {
      return new HalvedFace(whole);
    }
    return whole;
  }

private:
  bool m_halved;
  mutable std::atomic<int> m_cones{0};
};

// A 45 degree cone (the reported chamfer's radii, 9.5 to 11.5 mm) whose base
// triangulation fails is triangulated by the other base algorithm at the
// same deviation, with and without the face bound's hold, and counted; a
// second triangulation that covers half of the cone is not taken, and the
// face stays failed (mitcad#8122).
void test_failed_cone_by_other_algorithm() {
  const double degree = std::atan(1.0) / 45.0;
  for (const bool hold : {true, false}) {
    for (const bool halved : {false, true}) {
      mitcad::io::MeshOptions view{0.01, 12.0 * degree, false, 20000, true, true};
      view.size_deviation = 1e-3;
      view.size_deviation_max = 0.5;
      view.interior_angle = 15.0 * degree;
      view.small_circle_segments = 12;
      view.hold_face_triangles = hold;
      const TopoDS_Shape frustum = BRepPrimAPI_MakeCone(9.5, 11.5, 2.0).Shape();
      mitcad::io::MeshReport report;
      mitcad::io::use_face_algorithms_for_tests(new ConeFailsFirst(halved));
      const bool done = mitcad::io::mesh_in_place(frustum, view, Message_ProgressRange(), &report);
      mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
      std::printf("Failed cone (%s, %s): %s\n", hold ? "held" : "not held", halved ? "halved" : "whole",
                  report.line().c_str());
      CHECK(done);
      double area = 0.0;
      for (TopExp_Explorer it(frustum, TopAbs_FACE); it.More(); it.Next()) {
        const TopoDS_Face& face = TopoDS::Face(it.Current());
        TopLoc_Location location;
        const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face, location);
        if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Cone || made.IsNull()) {
          continue;
        }
        for (int t = 1; t <= made->NbTriangles(); ++t) {
          int a = 0;
          int b = 0;
          int c = 0;
          made->Triangle(t).Get(a, b, c);
          const gp_Pnt p = made->Node(a);
          area += 0.5 * gp_Vec(p, made->Node(b)).Crossed(gp_Vec(p, made->Node(c))).Magnitude();
        }
      }
      if (halved) {
        CHECK(report.failed == 1 && report.meshed == 2 && report.faces_redone == 0);
        CHECK(area == 0.0);
      } else {
        const double exact = 4.0 * std::atan(1.0) * (9.5 + 11.5) * 2.0 * std::sqrt(2.0);
        CHECK(report.failed == 0 && report.meshed == 3 && report.faces_redone == 1);
        CHECK(report.line().find("; faces redone 1") != std::string::npos);
        CHECK(std::abs(area - exact) <= 0.01 * exact);
      }
    }
  }
}

// A cone fails, by either base algorithm, at any deviation below `least`.
class ConeFailsFine : public IMeshTools_MeshAlgoFactory {
public:
  explicit ConeFailsFine(double least) : m_least(least) {}
  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    if (type == GeomAbs_Cone && parameters.Deflection < m_least) {
      return new FailingFace();
    }
    return BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters);
  }

private:
  double m_least;
};

// A 45 degree cone that no base algorithm triangulates finer than 0.1 mm
// (mitcad#8122): the view (MeshOptions::coarser_on_failure) gets it whole at a
// coarser deviation, which the triangulation records, its edges still those of
// its neighbours. A meshing without the option neither takes that
// triangulation over nor makes one, and an export names the face. One that no
// attempt triangulates stays failed.
void test_failed_cone_coarser_in_the_view() {
  const double degree = std::atan(1.0) / 45.0;
  const auto cone_deviation = [](const TopoDS_Shape& shape) {
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face, location);
      if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Cone && !made.IsNull()) {
        return made->Deflection();
      }
    }
    return 0.0;
  };
  mitcad::io::MeshOptions view{0.01, 12.0 * degree, false, 20000, true, true};
  view.size_deviation = 1e-3;
  view.size_deviation_max = 0.5;
  view.interior_angle = 15.0 * degree;
  view.small_circle_segments = 12;
  view.hold_face_triangles = true;
  view.coarser_on_failure = true;
  const TopoDS_Shape frustum = BRepPrimAPI_MakeCone(9.5, 11.5, 2.0).Shape();
  const double exact = 4.0 * std::atan(1.0) * (9.5 + 11.5) * 2.0 * std::sqrt(2.0);

  mitcad::io::use_face_algorithms_for_tests(new ConeFailsFine(0.1));
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(frustum, view, Message_ProgressRange(), &report));
  std::printf("Cone failing below 0.1 mm, for the view: %s; at %.3g mm\n", report.line().c_str(),
              cone_deviation(frustum));
  CHECK(report.failed == 0 && report.meshed == 3 && report.faces_coarser == 1 && report.faces_redone == 0);
  CHECK(report.line().find("; faces coarser 1") != std::string::npos);
  CHECK(std::abs(cone_mesh_area(frustum) - exact) <= 0.01 * exact);
  CHECK(cone_deviation(frustum) >= 0.1);
  CHECK(mitcad::io::torn_edges(frustum) == 0);

  mitcad::io::MeshOptions strict = view;
  strict.coarser_on_failure = false;
  mitcad::io::MeshReport refused;
  CHECK(mitcad::io::mesh_in_place(frustum, strict, Message_ProgressRange(), &refused));
  CHECK(refused.failed == 1 && refused.faces_coarser == 0);
  CHECK(cone_mesh_area(frustum) == 0.0);
  std::string surface;
  try {
    mitcad::io::indexed_mesh(frustum, mitcad::io::MeshOptions{});
  } catch (const mitcad::io::FaceError& error) {
    surface = error.surface();
  }
  CHECK(surface == "cone");

  mitcad::io::use_face_algorithms_for_tests(new ConeFailsFine(100.0));
  mitcad::io::MeshReport none;
  CHECK(mitcad::io::mesh_in_place(frustum, view, Message_ProgressRange(), &none));
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
  CHECK(none.failed == 1 && none.faces_coarser == 0);
  CHECK(cone_mesh_area(frustum) == 0.0);
}

// A stand-in for what OCCT's mesher left of a thin pipe (mitcad#8095): the
// default insertion's points on a closed tube's face, its parameters 0 to 1
// each way and the seam at u = 0 and 1, with triangles straight across the
// tube between the boundary's points alone. With points inside the seam an
// edge runs from each to the same place on the seam's other side, the whole
// tube round between its ends.
class PinchedFace : public IMeshTools_MeshAlgo {
public:
  explicit PinchedFace(occ::handle<IMeshTools_MeshAlgo> inner) : m_inner(std::move(inner)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    m_inner->Perform(face, parameters, range);
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> whole = BRep_Tool::Triangulation(face->GetFace(), location);
    if (whole.IsNull()) {
      return;
    }
    // The points on one side of the parameters' square, in order along it.
    const auto side = [&whole](bool of_u, double value) {
      std::vector<std::pair<double, int>> along;
      for (int i = 1; i <= whole->NbNodes(); ++i) {
        const gp_Pnt2d uv = whole->UVNode(i);
        if (std::abs((of_u ? uv.X() : uv.Y()) - value) < 1e-9) {
          along.emplace_back(of_u ? uv.Y() : uv.X(), i);
        }
      }
      std::sort(along.begin(), along.end());
      std::vector<int> points;
      for (const std::pair<double, int>& one : along) {
        points.push_back(one.second);
      }
      return points;
    };
    const std::vector<int> left = side(true, 0.0);
    const std::vector<int> right = side(true, 1.0);
    const std::vector<int> bottom = side(false, 0.0);
    const std::vector<int> top = side(false, 1.0);
    if (left.size() < 2 || right.size() != left.size() || bottom.size() < 2 || top.size() < 2) {
      face->SetStatus(IMeshData_Failure);
      return;
    }
    std::vector<Poly_Triangle> across;
    const std::size_t last = left.size() - 1;
    // Fans over the two ends' points, and between them the seam's one side
    // joined to its other.
    const int low = last > 1 ? left[1] : top.back();
    const int high = last > 1 ? left[last - 1] : left.front();
    for (std::size_t k = 0; k + 1 < bottom.size(); ++k) {
      across.emplace_back(low, bottom[k], bottom[k + 1]);
    }
    for (std::size_t k = 0; k + 1 < top.size(); ++k) {
      across.emplace_back(high, top[k + 1], top[k]);
    }
    if (last > 1) {
      across.emplace_back(low, right[0], right[1]);
      for (std::size_t i = 1; i + 1 < last; ++i) {
        across.emplace_back(left[i], right[i], right[i + 1]);
        across.emplace_back(left[i], right[i + 1], left[i + 1]);
      }
      across.emplace_back(high, right[last - 1], right[last]);
    }
    const occ::handle<Poly_Triangulation> pinched =
        new Poly_Triangulation(whole->NbNodes(), static_cast<int>(across.size()), true, false);
    for (int i = 1; i <= whole->NbNodes(); ++i) {
      pinched->SetNode(i, whole->Node(i));
      pinched->SetUVNode(i, whole->UVNode(i));
    }
    for (std::size_t i = 0; i < across.size(); ++i) {
      pinched->SetTriangle(static_cast<int>(i) + 1, across[i]);
    }
    BRep_Builder().UpdateFace(face->GetFace(), pinched);
  }

private:
  occ::handle<IMeshTools_MeshAlgo> m_inner;
};

// Bezier faces through PinchedFace, the others through the default insertion.
class PinchedTubes : public IMeshTools_MeshAlgoFactory {
public:
  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    const occ::handle<IMeshTools_MeshAlgo> whole = BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters);
    if (type == GeomAbs_BezierSurface && !whole.IsNull()) {
      return new PinchedFace(whole);
    }
    return whole;
  }
};

// A closed Bezier tube 3 mm across and 16 mm high, bent or straight, with its
// two flat ends, moved and turned away from the origin.
TopoDS_Shape moved_tube(bool bent) {
  const int rows = bent ? 3 : 2;
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, rows);
  for (int row = 1; row <= rows; ++row) {
    const double z = 16.0 * (row - 1) / (rows - 1);
    const double aside = bent && row == 2 ? 6.0 : 0.0;
    poles(1, row) = gp_Pnt(aside, 0.0, z);
    poles(2, row) = gp_Pnt(aside + 6.0, 4.0, z);
    poles(3, row) = gp_Pnt(aside - 6.0, 4.0, z);
    poles(4, row) = gp_Pnt(aside, 0.0, z);
  }
  const occ::handle<Geom_BezierSurface> round = new Geom_BezierSurface(poles);
  const TopoDS_Face tube = BRepBuilderAPI_MakeFace(round, 1e-7).Face();
  TopoDS_Compound body;
  BRep_Builder builder;
  builder.MakeCompound(body);
  builder.Add(body, tube);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(tube, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(edges(i));
    if (!BRep_Tool::IsClosed(edge, tube)) {
      builder.Add(body, BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face());
    }
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 2.0, 3.0)), 0.7);
  gp_Trsf away;
  away.SetTranslation(gp_Vec(50.0, -30.0, 20.0));
  return body.Moved(TopLoc_Location(away * turn));
}

// The face of moved_tube that is not flat, with its triangles where the body
// is and the deviation they record.
struct TubeMesh {
  TopoDS_Face face;
  mitcad::io::FaceTriangles mesh;
  double recorded = 0.0;
  bool moved = false; // the face has a placement of its own
};

TubeMesh tube_mesh(const TopoDS_Shape& body) {
  TubeMesh tube;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face, location);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_BezierSurface || made.IsNull()) {
      continue;
    }
    tube.face = face;
    tube.recorded = made->Deflection();
    tube.moved = !location.IsIdentity();
    for (int i = 1; i <= made->NbNodes(); ++i) {
      tube.mesh.points.push_back(made->Node(i).Transformed(location.Transformation()));
      tube.mesh.parameters.push_back(made->UVNode(i));
    }
    for (int i = 1; i <= made->NbTriangles(); ++i) {
      int a = 0;
      int b = 0;
      int c = 0;
      made->Triangle(i).Get(a, b, c);
      tube.mesh.triangles.push_back({a - 1, b - 1, c - 1});
    }
  }
  return tube;
}

// A tube that the mesher leaves pinched shut comes out of a whole meshing on
// its surface (mitcad#8095), whatever OCCT or the sweeps make of a pipe: at
// each export preset and with the view's options, in a body that is moved.
// The mesher's points keep their numbers, so that the tube meets its ends, and
// the view's bound of a face holds. A body meshed by its section keeps the
// mesher's triangles, and an export stops splitting at about four times its
// triangles a face.
void test_pinched_tube_held() {
  using mitcad::io::MeshOptions;
  const double degree = std::atan(1.0) / 45.0;
  MeshOptions view{0.01, 12.0 * degree, false, 20000, true, true};
  view.size_deviation = 1e-3;
  view.size_deviation_max = 0.5;
  view.interior_angle = 15.0 * degree;
  view.small_circle_segments = 12;
  view.hold_face_triangles = true;
  view.coarser_on_failure = true;
  struct Case {
    const char* name;
    MeshOptions options;
    bool in_place;
  };
  const std::vector<Case> cases{{"low", MeshOptions::from(mitcad::io::Refinement::Low), false},
                                {"medium", MeshOptions::from(mitcad::io::Refinement::Medium), false},
                                {"high", MeshOptions::from(mitcad::io::Refinement::High), false},
                                {"the view", view, true}};
  for (const Case& one : cases) {
    const double asked = mitcad::io::shape_deviation(moved_tube(true), one.options);
    const auto meshed = [&one](const MeshOptions& options) {
      const TopoDS_Shape body = moved_tube(true);
      if (!one.in_place) {
        return mitcad::io::triangulate(body, options);
      }
      CHECK(mitcad::io::mesh_in_place(body, options));
      return body;
    };
    // By a section so small that it changes nothing but the splitting: the
    // least step it gives is the mesher's own.
    MeshOptions by_section = one.options;
    by_section.section = 0.4 * asked;
    mitcad::io::use_face_algorithms_for_tests(new PinchedTubes());
    const TopoDS_Shape left = meshed(by_section);
    const TopoDS_Shape held = meshed(one.options);
    mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());

    const TubeMesh before = tube_mesh(left);
    const TubeMesh after = tube_mesh(held);
    CHECK(!before.face.IsNull() && !after.face.IsNull());
    if (before.face.IsNull() || after.face.IsNull()) {
      continue;
    }
    const double off = mitcad::io::triangles_deviation(after.face, after.mesh);
    std::printf("Pinched tube, %s: %zu triangles %.3g mm off, held %zu triangles %.3g mm off at %.3g mm\n", one.name,
                before.mesh.triangles.size(), mitcad::io::triangles_deviation(before.face, before.mesh),
                after.mesh.triangles.size(), off, asked);
    // The stand-in's triangles, some of their edges with no length.
    CHECK(mitcad::io::triangles_deviation(before.face, before.mesh) > 1.0);
    const auto shut = [&before](const std::array<int, 3>& t) {
      const auto a = static_cast<std::size_t>(t[0]);
      const auto b = static_cast<std::size_t>(t[1]);
      return before.mesh.points[a].Distance(before.mesh.points[b]) < 1e-6;
    };
    CHECK(std::any_of(before.mesh.triangles.begin(), before.mesh.triangles.end(), shut));

    CHECK(off <= 2.0 * asked);
    CHECK(after.mesh.triangles.size() > before.mesh.triangles.size());
    CHECK(after.mesh.triangles.size() <= one.options.face_triangles);
    // The points there were, by their numbers, and every point where the
    // surface has its parameters.
    CHECK(after.mesh.points.size() > before.mesh.points.size());
    double moved = 0.0;
    for (std::size_t i = 0; i < before.mesh.points.size() && i < after.mesh.points.size(); ++i) {
      moved = std::max(moved, before.mesh.points[i].Distance(after.mesh.points[i]));
    }
    CHECK(moved < 1e-9);
    const BRepAdaptor_Surface surface(after.face, false);
    double astray = 0.0;
    for (std::size_t i = 0; i < after.mesh.points.size(); ++i) {
      const gp_Pnt2d& uv = after.mesh.parameters[i];
      astray = std::max(astray, after.mesh.points[i].Distance(surface.Value(uv.X(), uv.Y())));
    }
    CHECK(astray < 1e-6);
    CHECK(mitcad::io::torn_edges(held) == 0);
    if (one.in_place) {
      CHECK(after.moved);
      // It records the deviation asked for: the same options keep it.
      mitcad::io::MeshReport again;
      CHECK(mitcad::io::mesh_in_place(held, one.options, Message_ProgressRange(), &again));
      CHECK(again.kept == again.faces && again.meshed == 0);
    }
  }

  // Far finer than its triangles a face allow, on a tube with no floor for
  // its deviation (it is straight): split until it has four times as many,
  // each round at most four for one, and recorded as off.
  const MeshOptions few{0.0005, 15.0 * degree, false, 500, false, false};
  mitcad::io::use_face_algorithms_for_tests(new PinchedTubes());
  const TubeMesh ended = tube_mesh(mitcad::io::triangulate(moved_tube(false), few));
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
  CHECK(!ended.face.IsNull());
  if (!ended.face.IsNull()) {
    CHECK(mitcad::io::face_deviation_floor(ended.face, few.linear_deflection, few.face_triangles) <
          few.linear_deflection);
    const double off = mitcad::io::triangles_deviation(ended.face, ended.mesh);
    std::printf("Pinched tube, 500 triangles a face: %zu triangles, %.3g mm off, recorded %.3g\n",
                ended.mesh.triangles.size(), off, ended.recorded);
    CHECK(ended.mesh.triangles.size() >= 4 * few.face_triangles);
    CHECK(ended.mesh.triangles.size() < 16 * few.face_triangles);
    CHECK(off > 2.0 * few.linear_deflection);
    CHECK(ended.recorded > few.linear_deflection);
  }
}

// A square plate of 1 650 mm, 125 to 1 775 mm from the origin on both axes,
// less a disc of `radius` about the origin: a concave arc cut from its
// corner (mitcad#846).
TopoDS_Shape corner_cut_square(double radius) {
  const double low = 125.0;
  const double high = 1775.0;
  const double along = std::sqrt(radius * radius - low * low);
  const gp_Pnt arc_end(low, along, 0.0);
  const gp_Pnt arc_start(along, low, 0.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(arc_end, gp_Pnt(low, high, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(low, high, 0.0), gp_Pnt(high, high, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(high, high, 0.0), gp_Pnt(high, low, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(high, low, 0.0), arc_start).Edge());
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), radius);
  wire.Add(BRepBuilderAPI_MakeEdge(circle, arc_start, arc_end).Edge());
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

// Planes whose boundary is nearly cocircular, through Delabella (OCCT port
// patch 1070, mitcad#846): a square less a disc about its corner, the arc in
// 150 to 300 points at the view's deviation. Delabella's rounded in-circle
// signs contradicted each other on such arcs, and its hull walk crashed or
// never ended: with a disc of 1 200 mm (a building's plate) on Windows,
// and with the other radii here on Linux too (a crash, then two endless
// loops). Each plane meshes in both of the view's Delabella tiers, the
// interactive one (unchecked) and the checked one, its triangles covering
// the area its boundary encloses, none made again by the default insertion.
void test_nearly_cocircular_planes() {
  using mitcad::io::MeshOptions;
  using mitcad::io::MeshReport;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions preview = view;
  preview.fast_planes = true;
  MeshOptions checked = preview;
  checked.check_planes = true;
  // 400 mm + 5 mm steps + 0.37 mm: the radii of a sweep that failed.
  const double radii[] = {1200.0, 400.0 + 163 * 5.0 + 0.37, 400.0 + 194 * 5.0 + 0.37, 400.0 + 227 * 5.0 + 0.37};
  for (const double radius : radii) {
    for (const MeshOptions& options : {preview, checked}) {
      const TopoDS_Shape plate = corner_cut_square(radius);
      MeshReport report;
      CHECK(mitcad::io::mesh_in_place(plate, options, Message_ProgressRange(), &report));
      std::printf("Corner cut by a disc of %.2f mm, %s: %s\n", radius,
                  options.check_planes ? "checked" : "interactive", report.line().c_str());
      CHECK(report.meshed == 1 && report.failed == 0);
      CHECK(report.planes_redone == 0);
      CHECK(planes_fit(plate, 1e-4) == 1);
    }
  }
}

// The search of BRepMesh's healer for crossing segments of a plane's wires
// (BRepMesh_FaceChecker, OCCT port patch 1081, mitcad#884) no longer
// searches wires whose boxes are apart against each other; the crossings
// it finds are the same. A 100 mm square with 64 holes apart from each
// other and from it: no crossings. With two more holes that overlap each
// other: their two edges cross, and no others. (The overlapping holes'
// centres are offset in both directions: with them on one line 2 mm apart,
// both polygons have a point where the circles cross, which is a touch and
// not a crossing.)
void test_face_checker_wire_boxes() {
  const auto circle = [](double x, double y) {
    const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(x, y, 0.0), gp::DZ()), 2.0)).Edge();
    return BRepBuilderAPI_MakeWire(edge).Wire();
  };
  for (const bool overlapping : {false, true}) {
    BRepBuilderAPI_MakeFace maker(gp_Pln(gp::XOY()), 0.0, 100.0, 0.0, 100.0);
    for (int i = 0; i < 8; ++i) {
      for (int j = 0; j < 8; ++j) {
        maker.Add(TopoDS::Wire(circle(10.0 + 10.0 * i, 10.0 + 10.0 * j).Reversed()));
      }
    }
    std::vector<TopoDS_Edge> crossing;
    if (overlapping) {
      for (const gp_Pnt2d& centre : {gp_Pnt2d(45.0, 95.0), gp_Pnt2d(47.3, 95.4)}) {
        const TopoDS_Wire hole = circle(centre.X(), centre.Y());
        crossing.push_back(TopoDS::Edge(TopExp_Explorer(hole, TopAbs_EDGE).Current()));
        maker.Add(TopoDS::Wire(hole.Reversed()));
      }
    }
    const occ::handle<BRepMesh_Context> context = new BRepMesh_Context();
    context->SetShape(maker.Face());
    context->ChangeParameters().Deflection = 0.01;
    context->ChangeParameters().Angle = 5.0 * std::atan(1.0) / 45.0;
    context->ChangeParameters().InParallel = false;
    // What BRepMesh_IncrementalMesh fills in for those left unset.
    context->ChangeParameters().DeflectionInterior = 0.01;
    context->ChangeParameters().AngleInterior = 10.0 * std::atan(1.0) / 45.0;
    context->ChangeParameters().MinSize = 0.001;
    CHECK(context->BuildModel());
    CHECK(context->DiscretizeEdges());
    const occ::handle<IMeshData_Model>& model = context->GetModel();
    CHECK(model->FacesNb() == 1);
    CHECK(model->GetFace(0)->WiresNb() == (overlapping ? 67 : 65));
    BRepMesh_FaceChecker checker(model->GetFace(0), context->GetParameters());
    CHECK(checker.Perform() == !overlapping);
    const occ::handle<IMeshData::MapOfIEdgePtr>& found = checker.GetIntersectingEdges();
    CHECK(found->Extent() == static_cast<int>(crossing.size()));
    for (IMeshData::MapOfIEdgePtr::Iterator it(*found); it.More(); it.Next()) {
      const TopoDS_Edge& edge = it.Key()->GetEdge();
      CHECK(std::any_of(crossing.begin(), crossing.end(),
                        [&edge](const TopoDS_Edge& hole) { return hole.IsSame(edge); }));
    }
  }
}

// Rectangular planes through Delabella (OCCT port patch 1082, mitcad#1919):
// a rectangle's four corners are cocircular, and Delabella, which sorts the
// points by their distance from the middle of their box, met them in an
// order where the last lay beyond the contour's first edge where 64-bit
// long double rounding left the four distances' order exact and 53-bit
// rounding (MSVC, ARM) did not: the plane was left without a triangulation
// and the checked tier made it again by the default insertion (perf_holes'
// five square notch walls, a 10 mm cube's six faces). A cube and the
// rectangles of a sweep that failed so with 53 bits mesh through
// Delabella, unchecked and checked, every plane its own triangles and none
// made again. (With 64-bit long double they mesh without the patch too.)
void test_rectangular_planes() {
  using mitcad::io::MeshOptions;
  using mitcad::io::MeshReport;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions preview = view;
  preview.fast_planes = true;
  MeshOptions checked = preview;
  checked.check_planes = true;
  const auto rectangle = [](double x0, double y0, double x1, double y1) -> TopoDS_Shape {
    return BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), x0, x1, y0, y1).Face();
  };
  const std::pair<TopoDS_Shape, std::size_t> shapes[] = {
      {BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape(), 6},
      {BRepPrimAPI_MakeBox(gp_Pnt(20.0, 302.5, 0.0), 5.0, 5.0, 5.0).Shape(), 6},
      {rectangle(94.1, 28.23, 192.65, 126.78), 1},
      {rectangle(81.0, 24.3, 109.99, 53.29), 1},
      {rectangle(67.9, 20.37, 162.38, 149.808), 1},
      {rectangle(67.9, 20.37, 141.29, 93.76), 1}};
  for (const auto& [shape, planes] : shapes) {
    for (const MeshOptions& options : {preview, checked}) {
      const TopoDS_Shape meshed = BRepBuilderAPI_Copy(shape).Shape();
      MeshReport report;
      CHECK(mitcad::io::mesh_in_place(meshed, options, Message_ProgressRange(), &report));
      std::printf("Rectangular planes, %s: %s\n", options.check_planes ? "checked" : "interactive",
                  report.line().c_str());
      CHECK(report.meshed == planes && report.failed == 0);
      CHECK(report.planes_redone == 0);
      CHECK(planes_fit(meshed, 1e-9) == static_cast<int>(planes));
    }
  }
}

// Building-scale cylinders and cones (mitcad#438): at the view's absolute
// 0.01 mm a turn round a radius of metres took thousands of pieces, which
// their faces' triangles follow (BRepMesh puts no points inside a
// cylinder, and a cone's grid steps round it as finely). With the face
// bound, the deviation of a turn in 500 pieces (2e-5 of the radius; about
// 700 points on a circle, BRepMesh cutting edges at half their deviation)
// for the faces and the edges that bound them; a cylinder of centimetres, and
// a small bore through the large one with its edges, mesh as without the
// bound. Meshed in place again, the triangulations are kept. Counts, not
// times. Four groups (mitcad#2892: the three parts in one process needed
// about 3.7 GB at their peak; mitcad#2920: the floors and the counts alone
// as much): the floors and the tank's counts here, the cone's counts, the
// small faces and the meshing in place in the cases after it.
void test_building_scale_round_faces() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions unlimited = view;
  unlimited.face_triangles = 0;

  // The floors: the turn's for the side of a tank of 5 m radius and for a
  // cone of 6.8 m radius at its base, none for flat ends or a small can.
  const TopoDS_Shape tank = BRepPrimAPI_MakeCylinder(5000.0, 20000.0).Shape();
  const TopoDS_Shape roof = BRepPrimAPI_MakeCone(6800.0, 0.0, 5000.0).Shape();
  const TopoDS_Shape can = BRepPrimAPI_MakeCylinder(50.0, 100.0).Shape();
  int round = 0;
  for (const TopoDS_Shape& shape : {tank, roof, can}) {
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      const double floor = mitcad::io::face_deviation_floor(face, 0.01, 20000);
      const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face).GetType();
      if (shape.IsSame(tank) && type == GeomAbs_Cylinder) {
        CHECK(near(floor, 5000.0 * kTurnDeviation, 1e-6)); // 0.0987 mm
        ++round;
      } else if (shape.IsSame(roof) && type == GeomAbs_Cone) {
        CHECK(near(floor, 6800.0 * kTurnDeviation, 1e-6)); // 0.134 mm
        ++round;
      } else {
        CHECK(floor == 0.0);
      }
    }
  }
  CHECK(round == 2);

  // The tank in the view: far fewer triangles on the round face and on the
  // flat ends, whose triangles are their edges' too. Each meshing's faces
  // and top circle counted from the one copy, which goes before the other
  // meshing (the cone's counts: test_building_scale_cone_faces).
  int tank_turn = 0;
  int tank_plain_turn = 0;
  const auto tank_counts = [&tank](const MeshOptions& options, int& turn) {
    const TopoDS_Shape meshed = mitcad::io::triangulate(tank, options);
    turn = circle_points(meshed);
    return face_triangles(meshed);
  };
  const auto tank_bounded = tank_counts(view, tank_turn);
  const auto tank_plain = tank_counts(unlimited, tank_plain_turn);
  CHECK(tank_bounded.size() == tank_plain.size());
  for (std::size_t i = 0; i < tank_bounded.size() && i < tank_plain.size(); ++i) {
    std::printf("Tank face %zu: %d triangles, %d without the bound\n", i, tank_bounded[i].second,
                tank_plain[i].second);
    CHECK(tank_bounded[i].second > 0);
    CHECK(tank_bounded[i].second * 2 < tank_plain[i].second);
    if (tank_bounded[i].first == GeomAbs_Cylinder) {
      CHECK(tank_bounded[i].second <= 3000);
    }
  }
  std::printf("Tank's top circle: %d points, %d without the bound\n", tank_turn, tank_plain_turn);
  CHECK(tank_turn > 400 && tank_turn <= 1200);
  CHECK(tank_plain_turn >= 1500);
}

// The cone of test_building_scale_round_faces (6.8 m radius at its base,
// 5 m tall) in the view: far fewer triangles on the round face. A group of
// its own at 0.02 mm (mitcad#2920): without the bound, BRepMesh's grid on
// the cone steps round it at the deviation asked for at a radius of 6.8 m,
// and each of the grid's points goes in among the base circle's one by one;
// at 0.01 mm (240 000 triangles, ten times the bound's 25 000) the group
// it was in took about 3.7 GB and 40 s on one core, about twice the points
// of 0.02 mm, at which the bound's floor (0.134 mm) still meshes the face
// with about a fifth of the triangles. With the bound the round face meshes
// at its floor at either deviation; the tank's meshing without the bound is light
// (building_scale_small_faces meshes it so).
void test_building_scale_cone_faces() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.02, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions unlimited = view;
  unlimited.face_triangles = 0;
  const TopoDS_Shape roof = BRepPrimAPI_MakeCone(6800.0, 0.0, 5000.0).Shape();
  const auto roof_bounded = face_triangles(mitcad::io::triangulate(roof, view));
  const auto roof_plain = face_triangles(mitcad::io::triangulate(roof, unlimited));
  CHECK(roof_bounded.size() == roof_plain.size());
  for (std::size_t i = 0; i < roof_bounded.size() && i < roof_plain.size(); ++i) {
    std::printf("Roof face %zu: %d triangles, %d without the bound\n", i, roof_bounded[i].second,
                roof_plain[i].second);
    CHECK(roof_bounded[i].second > 0);
    if (roof_bounded[i].first == GeomAbs_Cone) {
      CHECK(roof_bounded[i].second <= 40000);
      CHECK(roof_bounded[i].second * 3 < roof_plain[i].second);
    }
  }
}

// A bore of 50 mm along x through the middle height of the tank of
// test_building_scale_round_faces (5 m radius, 20 m tall), 1 m beyond it
// at each end.
TopoDS_Shape building_scale_bore() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-6000.0, 0.0, 10000.0), gp::DX()), 50.0, 12000.0).Shape();
}

// Small round faces beside building-scale ones (test_building_scale_round_faces):
// a can meshed as without the bound, also a bore of 50 mm through the
// tank, whose edges lie on the large cylinder too.
void test_building_scale_small_faces() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions unlimited = view;
  unlimited.face_triangles = 0;
  const TopoDS_Shape tank = BRepPrimAPI_MakeCylinder(5000.0, 20000.0).Shape();
  const TopoDS_Shape can = BRepPrimAPI_MakeCylinder(50.0, 100.0).Shape();
  CHECK(face_triangles(mitcad::io::triangulate(can, view)) ==
        face_triangles(mitcad::io::triangulate(can, unlimited)));
  const TopoDS_Shape drilled = BRepAlgoAPI_Cut(tank, building_scale_bore()).Shape();
  const auto bores = [](const TopoDS_Shape& meshed) {
    std::vector<int> counts;
    for (TopExp_Explorer it(meshed, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      const BRepAdaptor_Surface surface(face);
      if (surface.GetType() == GeomAbs_Cylinder && surface.Cylinder().Radius() < 100.0) {
        TopLoc_Location location;
        const auto triangulation = BRep_Tool::Triangulation(face, location);
        counts.push_back(triangulation.IsNull() ? -1 : triangulation->NbTriangles());
      }
    }
    return counts;
  };
  const std::vector<int> bore_bounded = bores(mitcad::io::triangulate(drilled, view));
  CHECK(!bore_bounded.empty());
  CHECK(bore_bounded == bores(mitcad::io::triangulate(drilled, unlimited)));
}

// The building-scale shapes of test_building_scale_round_faces meshed in
// place twice (the view's meshes on the model's thread, then the view's own
// check): the coarser edges meet the bound again, and every triangulation
// is kept. One shape and its triangulations at a time.
void test_building_scale_meshed_in_place() {
  using mitcad::io::MeshOptions;
  const MeshOptions view{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  using Maker = TopoDS_Shape (*)();
  const Maker makers[] = {
      [] { return BRepPrimAPI_MakeCylinder(5000.0, 20000.0).Shape(); },
      [] { return BRepPrimAPI_MakeCone(6800.0, 0.0, 5000.0).Shape(); },
      [] { return BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(5000.0, 20000.0).Shape(), building_scale_bore()).Shape(); }};
  for (const Maker make : makers) {
    const TopoDS_Shape made = make();
    CHECK(mitcad::io::mesh_in_place(made, view));
    CHECK(mitcad::io::has_triangulation(made));
    const auto first = triangulation_pointers(made);
    CHECK(mitcad::io::mesh_in_place(made, view));
    CHECK(triangulation_pointers(made) == first);
  }
}

// A wavy B-spline sheet `size` mm square: bicubic, poles x poles control
// points up and down `height` mm in turn (a chequer), so doubly curved all
// over.
TopoDS_Shape wavy_sheet(double size, int poles, double height) {
  NCollection_Array2<gp_Pnt> points(1, poles, 1, poles);
  for (int i = 1; i <= poles; ++i) {
    for (int j = 1; j <= poles; ++j) {
      points.SetValue(i, j,
                      gp_Pnt(size * (i - 1) / (poles - 1), size * (j - 1) / (poles - 1),
                             (i + j) % 2 == 0 ? height : -height));
    }
  }
  NCollection_Array1<double> knots(1, poles - 2);
  NCollection_Array1<int> multiplicities(1, poles - 2);
  for (int k = 1; k <= poles - 2; ++k) {
    knots.SetValue(k, static_cast<double>(k - 1));
    multiplicities.SetValue(k, k == 1 || k == poles - 2 ? 4 : 1);
  }
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(points, knots, knots, multiplicities, multiplicities, 3, 3);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

// The view's deviation by size (MeshOptions::size_deviation, mitcad#1275):
// the deviation asked for up to a body of 10 mm across, then a thousandth
// of the diagonal in steps of the square root of 2 at or below it, at most
// the most; a copy moved and turned elsewhere the same; none without the
// option. Meshed together, bodies of other sizes get the triangulations
// each gets alone.
void test_shape_deviation() {
  using mitcad::io::MeshOptions;
  using mitcad::io::shape_deviation;
  MeshOptions view{0.01, 10.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  view.size_deviation = 1e-3;
  view.size_deviation_max = 0.5;
  view.interior_angle = 15.0 * std::atan(1.0) / 45.0;
  const TopoDS_Shape tiny = BRepPrimAPI_MakeBox(5.0, 5.0, 5.0).Shape();     // 8.7 mm across
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(30.0, 40.0, 1.0).Shape();  // 50 mm
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(100.0, 100.0, 100.0).Shape(); // 173 mm
  const TopoDS_Shape hall = BRepPrimAPI_MakeBox(10000.0, 8000.0, 6000.0).Shape();
  CHECK(near(shape_deviation(tiny, view), 0.01, 1e-12));
  CHECK(near(shape_deviation(plate, view), 0.04, 1e-12));
  CHECK(near(shape_deviation(block, view), 0.16, 1e-12));
  CHECK(near(shape_deviation(hall, view), 0.5, 1e-12));
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 0.5);
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(500.0, -300.0, 20.0));
  const TopoDS_Shape moved = block.Moved(TopLoc_Location(aside * turn));
  CHECK(near(shape_deviation(moved, view), 0.16, 1e-12));
  MeshOptions plain = view;
  plain.size_deviation = 0.0;
  CHECK(near(shape_deviation(hall, plain), 0.01, 1e-12));
  // The exports' presets keep their own deviations (mitcad#1275: only the
  // view's meshes go by size and hold their faces).
  for (const auto refinement :
       {mitcad::io::Refinement::Low, mitcad::io::Refinement::Medium, mitcad::io::Refinement::High}) {
    const MeshOptions preset = MeshOptions::from(refinement);
    CHECK(preset.size_deviation == 0.0 && preset.interior_angle == 0.0 && !preset.hold_face_triangles);
    CHECK(near(shape_deviation(hall, preset), preset.linear_deflection, 1e-12));
  }

  const auto bodies = [] { return std::vector<TopoDS_Shape>{filleted_block(), dome(1.0), dome(0.01)}; };
  const std::vector<TopoDS_Shape> alone = bodies();
  for (const TopoDS_Shape& body : alone) {
    CHECK(mitcad::io::mesh_in_place(body, view));
  }
  const std::vector<TopoDS_Shape> together = bodies();
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_all_in_place(together, view, Message_ProgressRange(), &report) == together.size());
  for (std::size_t i = 0; i < alone.size(); ++i) {
    CHECK(face_triangles(together[i]) == face_triangles(alone[i]));
  }
  std::printf("Bodies of three sizes meshed together: %s\n", report.line().c_str());
  CHECK(report.meshed == report.faces);
  // The view's meshes again with the same options: every face kept.
  mitcad::io::MeshReport again;
  CHECK(mitcad::io::mesh_all_in_place(together, view, Message_ProgressRange(), &again) == together.size());
  CHECK(again.kept == again.faces && again.meshed == 0);
  // A face whose deviation the size alone raised records at most the
  // deviation asked for (BRepMesh records the deviation it measured, which
  // may be less): the filleted block's (0.057 mm, the step under its 75
  // mm's thousandth) are all such.
  CHECK(near(shape_deviation(together[0], view), 0.01 * std::pow(2.0, 2.5), 1e-12));
  for (TopExp_Explorer it(together[0], TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    if (!triangulation.IsNull() && triangulation->Deflection() > 0.01 + 1e-12) {
      std::printf("Filleted block face records %g\n", triangulation->Deflection());
    }
    CHECK(!triangulation.IsNull() && triangulation->Deflection() <= 0.01 + 1e-12);
  }
}

// The pieces a turn of each circle edge of `radius` (within 1e-6 mm) in the
// shape's triangulations: each edge once, by its polygon on the first face
// met that has one, its pieces scaled to a whole turn (an arc's share).
std::vector<int> circle_segments(const TopoDS_Shape& meshed, double radius) {
  std::vector<int> segments;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  for (TopExp_Explorer faces(meshed, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      continue;
    }
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (seen.Contains(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() != GeomAbs_Circle || !near(curve.Circle().Radius(), radius, 1e-6)) {
        continue;
      }
      const auto polygon = BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
      if (polygon.IsNull()) {
        continue;
      }
      seen.Add(edge);
      const double turns = (curve.LastParameter() - curve.FirstParameter()) / (8.0 * std::atan(1.0));
      segments.push_back(static_cast<int>(std::lround((polygon->NbNodes() - 1) / turns)));
    }
  }
  return segments;
}

// Small circles by their size (MeshOptions::small_circle_segments,
// mitcad#879): a plate with holes of radius 0.1 mm, 1 mm and 10 mm, meshed
// with the view's 0.01 mm and 12 degrees (BRepMesh cuts edges in steps of
// half the deviation and half the angle: 60 pieces a turn wherever the
// deviation alone allows fewer). Full detail (0): 60 or more pieces for
// both small holes. Adaptive (12): the 0.1 mm hole in exactly 12 (its
// deviation alone would allow 10), the 1 mm one by its deviation (32: the
// step whose sag is 0.005 mm, 11.5 degrees), fewer than Full detail; the
// 10 mm hole, which its deviation cuts finer than the angle (100 pieces),
// the same in both. Fewer triangles in all; meshed again with the same
// options, every face kept; the exports' presets unchanged. Counts, not
// times.
void test_small_circles() {
  using mitcad::io::MeshOptions;
  using mitcad::io::small_circle_angle;
  const double degree = std::atan(1.0) / 45.0;
  // The rule itself.
  CHECK(near(small_circle_angle(10.0, 0.01, 12.0 * degree, 12), 12.0 * degree, 1e-15));
  CHECK(near(small_circle_angle(0.1, 0.01, 12.0 * degree, 12), 60.0 * degree, 1e-6));
  CHECK(small_circle_angle(0.1, 0.01, 12.0 * degree, 0) == 12.0 * degree);
  const double one = small_circle_angle(1.0, 0.01, 12.0 * degree, 12);
  CHECK(near(one, 4.0 * std::acos(1.0 - 0.005), 1e-12)); // twice the deviation's step
  for (const auto refinement :
       {mitcad::io::Refinement::Low, mitcad::io::Refinement::Medium, mitcad::io::Refinement::High}) {
    CHECK(MeshOptions::from(refinement).small_circle_segments == 0);
  }

  const auto plate = [] {
    TopoDS_Shape shape = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 60.0, 40.0, 2.0).Shape();
    const double holes[3][3] = {{8.0, 8.0, 0.1}, {16.0, 8.0, 1.0}, {40.0, 20.0, 10.0}};
    for (const auto& hole : holes) {
      const TopoDS_Shape tool =
          BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(hole[0], hole[1], -1.0), gp::DZ()), hole[2], 4.0).Shape();
      shape = BRepAlgoAPI_Cut(shape, tool).Shape();
    }
    return shape;
  };
  MeshOptions full{0.01, 12.0 * degree, false, 20000, true, true};
  full.interior_angle = 15.0 * degree;
  full.hold_face_triangles = true;
  MeshOptions adaptive = full;
  adaptive.small_circle_segments = 12;

  const TopoDS_Shape detailed = plate();
  const TopoDS_Shape sized = plate();
  CHECK(mitcad::io::mesh_in_place(detailed, full));
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(sized, adaptive, Message_ProgressRange(), &report));
  CHECK(report.failed == 0);
  const auto print = [](const char* name, const std::vector<int>& segments) {
    std::printf("Small circles %s:", name);
    for (const int n : segments) {
      std::printf(" %d", n);
    }
    std::printf("\n");
  };
  for (const double radius : {0.1, 1.0, 10.0}) {
    const std::vector<int> before = circle_segments(detailed, radius);
    const std::vector<int> after = circle_segments(sized, radius);
    std::printf("Hole of radius %g mm:\n", radius);
    print("full detail", before);
    print("adaptive", after);
    CHECK(before.size() >= 2 && after.size() == before.size()); // its top and bottom
    for (std::size_t i = 0; i < before.size() && i < after.size(); ++i) {
      if (radius < 5.0) {
        CHECK(before[i] >= 60);
        CHECK(after[i] >= 12 && after[i] < before[i]);
        if (radius < 0.5) {
          CHECK(after[i] == 12);
        } else {
          CHECK(after[i] >= 30 && after[i] <= 34);
        }
      } else {
        CHECK(after[i] == before[i]);
        CHECK(before[i] > 60);
      }
    }
  }
  const auto stats_full = mitcad::io::mesh_stats(detailed);
  const auto stats_adaptive = mitcad::io::mesh_stats(sized);
  std::printf("Plate with three holes: %zu triangles in full detail, %zu adaptive\n", stats_full.triangles,
              stats_adaptive.triangles);
  CHECK(stats_adaptive.triangles < stats_full.triangles);

  // Meshed again with the same options: every face kept, its edges too.
  mitcad::io::MeshReport again;
  CHECK(mitcad::io::mesh_in_place(sized, adaptive, Message_ProgressRange(), &again));
  CHECK(again.kept == again.faces && again.meshed == 0);
  for (const int n : circle_segments(sized, 0.1)) {
    CHECK(n == 12);
  }

  // A small conical recess (a countersink's cone, 0.25 to 0.75 mm round):
  // its inside no finer than its edges' circles, so fewer triangles than
  // in full detail.
  const auto countersunk = [] {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -5.0, -2.0), 10.0, 10.0, 2.0).Shape();
    const TopoDS_Shape cone =
        BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, -0.5), gp::DZ()), 0.25, 1.25, 1.0).Shape();
    return BRepAlgoAPI_Cut(box, cone).Shape();
  };
  const TopoDS_Shape coneFull = countersunk();
  const TopoDS_Shape coneSized = countersunk();
  CHECK(mitcad::io::mesh_in_place(coneFull, full));
  CHECK(mitcad::io::mesh_in_place(coneSized, adaptive));
  int coneTrianglesFull = 0;
  int coneTrianglesSized = 0;
  for (const auto& [type, triangles] : face_triangles(coneFull)) {
    coneTrianglesFull += type == GeomAbs_Cone ? triangles : 0;
  }
  for (const auto& [type, triangles] : face_triangles(coneSized)) {
    CHECK(triangles > 0);
    coneTrianglesSized += type == GeomAbs_Cone ? triangles : 0;
  }
  std::printf("Countersink cone: %d triangles in full detail, %d adaptive\n", coneTrianglesFull, coneTrianglesSized);
  CHECK(coneTrianglesSized > 0 && coneTrianglesSized < coneTrianglesFull);
}

// The face bound held (MeshOptions::hold_face_triangles, mitcad#1275): a
// wavy B-spline sheet of 24 mm is too small for the bound's floor (its
// diagonal under 62.5 mm at 0.01 mm), and at 0.01 mm takes far more
// triangles than the bound, as a small part's B-spline faces did; held, it
// takes at most the bound. With a bound of 2 000 (below). Meshed in place
// twice with the bound held, the triangulation is kept: it
// records the deviation asked for. Counts, not times.
void test_held_face_triangles() {
  using mitcad::io::MeshOptions;
  const MeshOptions plain{0.01, 5.0 * std::atan(1.0) / 45.0, false, 20000, false, false};
  MeshOptions held = plain;
  held.hold_face_triangles = true;
  const TopoDS_Shape sheet = wavy_sheet(24.0, 14, 3.0);
  CHECK(mitcad::io::face_deviation_floor(TopoDS::Face(TopExp_Explorer(sheet, TopAbs_FACE).Current()), 0.01,
                                         20000) == 0.0);
  const auto unbounded = face_triangles(mitcad::io::triangulate(sheet, plain));
  const auto bounded = face_triangles(mitcad::io::triangulate(sheet, held));
  CHECK(unbounded.size() == 1 && bounded.size() == 1);
  if (unbounded.size() == 1 && bounded.size() == 1) {
    std::printf("Wavy sheet: %d triangles, %d with the bound held\n", unbounded[0].second, bounded[0].second);
    CHECK(unbounded[0].second > 20000);
    CHECK(bounded[0].second > 0 && bounded[0].second <= 20000);
  }

  // A bound of 2 000: a sphere's and a filleted block's faces within it; a
  // torus's and the sheet's fewer than without the hold, though their
  // grids follow their edges' points (cut at 0.01 mm), which a face's
  // meshing again cannot thin.
  MeshOptions small = held;
  small.face_triangles = 2000;
  MeshOptions unheld = small;
  unheld.hold_face_triangles = false;
  const std::vector<std::pair<TopoDS_Shape, bool>> shapes{{wavy_sheet(24.0, 14, 3.0), false},
                                                          {BRepPrimAPI_MakeSphere(20.0).Shape(), true},
                                                          {BRepPrimAPI_MakeTorus(30.0, 5.0).Shape(), false},
                                                          {filleted_block(), true}};
  for (const auto& [shape, within] : shapes) {
    const auto bound = face_triangles(mitcad::io::triangulate(shape, small));
    const auto free = face_triangles(mitcad::io::triangulate(shape, unheld));
    CHECK(bound.size() == free.size());
    for (std::size_t i = 0; i < bound.size() && i < free.size(); ++i) {
      const auto [type, triangles] = bound[i];
      CHECK(triangles > 0);
      if (type == GeomAbs_Plane) {
        continue;
      }
      std::printf("Face of %s with a bound of 2000 held: %d triangles, %d without\n",
                  mitcad::io::surface_name(type), triangles, free[i].second);
      CHECK(triangles <= free[i].second);
      if (within) {
        CHECK(triangles <= 2000);
      } else if (free[i].second > 2000) {
        CHECK(triangles < free[i].second);
      }
    }
  }

  const TopoDS_Shape shown = wavy_sheet(24.0, 14, 3.0);
  CHECK(mitcad::io::mesh_in_place(shown, held));
  const auto first = triangulation_pointers(shown);
  CHECK(face_triangles(shown) == bounded);
  TopLoc_Location location;
  const auto made = BRep_Tool::Triangulation(TopoDS::Face(TopExp_Explorer(shown, TopAbs_FACE).Current()), location);
  if (!made.IsNull()) {
    std::printf("Wavy sheet held records %g\n", made->Deflection());
  }
  CHECK(!made.IsNull() && made->Deflection() <= 0.01 + 1e-12);
  CHECK(mitcad::io::mesh_in_place(shown, held));
  CHECK(triangulation_pointers(shown) == first);
}

void test_stl(const std::string& dir) {
  const TopoDS_Shape block = filleted_block();
  const Box exact = bbox(block);
  std::size_t previous = 0;
  for (const auto refinement :
       {mitcad::io::Refinement::Low, mitcad::io::Refinement::Medium, mitcad::io::Refinement::High}) {
    const mitcad::io::MeshOptions mesh = mitcad::io::MeshOptions::from(refinement);
    const std::size_t triangles =
        mitcad::io::mesh_stats(mitcad::io::triangulate(block, mesh)).triangles;
    CHECK(triangles > previous);
    previous = triangles;

    for (const auto format : {mitcad::io::StlFormat::Binary, mitcad::io::StlFormat::Ascii}) {
      const bool ascii = format == mitcad::io::StlFormat::Ascii;
      const std::string path = dir + "/block-" + std::to_string(static_cast<int>(refinement)) +
                               (ascii ? "-ascii.stl" : "-binary.stl");
      mitcad::io::write_stl(path, {block}, {format, mesh});
      const std::string text = read_text(path);
      if (ascii) {
        CHECK(text.rfind("solid", 0) == 0);
      } else {
        // 80 byte header, triangle count, 50 bytes per triangle.
        CHECK(text.size() == 84 + 50 * triangles);
      }
      const Body read = mitcad::io::read_stl(path);
      CHECK(read.name == path.substr(dir.size() + 1, path.size() - dir.size() - 5));
      CHECK(mitcad::io::is_mesh(read.shape));
      // The reader merges coincident nodes and drops the triangles that
      // collapse (OCCT meshes degenerate fillet corners into slivers).
      const std::size_t read_triangles = mitcad::io::mesh_stats(read.shape).triangles;
      CHECK(read_triangles <= triangles && read_triangles * 100 >= triangles * 98);
      // Mesh vertices lie on the surface: the box is within the deflection.
      CHECK(same_box(bbox(read.shape), exact, mesh.linear_deflection + 1e-3));
      // A mesh body exports again as it is.
      const std::string again = dir + "/again.stl";
      mitcad::io::write_stl(again, {read.shape}, {format, mesh});
      CHECK(mitcad::io::mesh_stats(mitcad::io::read_stl(again).shape).triangles ==
            read_triangles);
    }
  }
  // Two shapes into one file; inches on import.
  const std::string path = dir + "/two.stl";
  const TopoDS_Shape holed = holed_block();
  mitcad::io::write_stl(path, {block, holed});
  const Body inches = mitcad::io::read_stl(path, {25.4});
  const Box box = bbox(inches.shape);
  CHECK(near(box.max[0], 150.0 * 25.4, 1e-3));
  CHECK(near(box.min[2], 0.0, 1e-3));
}

// Each edge of the mesh shared by two triangles that run along it in
// opposite directions: a closed surface facing one way.
bool closed(const mitcad::io::IndexedMesh& mesh) {
  std::map<std::pair<std::uint32_t, std::uint32_t>, int> edges;
  for (const auto& t : mesh.triangles) {
    for (int k = 0; k < 3; ++k) {
      ++edges[{t[k], t[(k + 1) % 3]}];
    }
  }
  for (const auto& [edge, uses] : edges) {
    const auto back = edges.find({edge.second, edge.first});
    if (uses != 1 || back == edges.end() || back->second != 1) {
      std::fprintf(stderr, "edge %u-%u: %d uses\n", edge.first, edge.second, uses);
      return false;
    }
  }
  return !mesh.triangles.empty();
}

double mesh_volume(const mitcad::io::IndexedMesh& mesh) {
  double six = 0.0;
  for (const auto& t : mesh.triangles) {
    const auto& a = mesh.vertices[t[0]];
    const auto& b = mesh.vertices[t[1]];
    const auto& c = mesh.vertices[t[2]];
    six += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) +
           a[2] * (b[0] * c[1] - b[1] * c[0]);
  }
  return six / 6.0;
}

// The meshes of 3MF export (mitcad#13): closed, facing outwards, the
// volume within the deviation (times the area) of the body's, the body
// itself untouched; a mesh body's own triangles.
void test_indexed_mesh(const std::string& dir) {
  using mitcad::io::MeshOptions;
  using mitcad::io::Refinement;
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 50.0), 15.0).Shape();
  const TopoDS_Shape shapes[] = {BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape(), filleted_block(), holed_block(),
                                 sphere};
  for (const TopoDS_Shape& shape : shapes) {
    for (const Refinement refinement : {Refinement::Low, Refinement::High}) {
      const MeshOptions options = MeshOptions::from(refinement);
      const mitcad::io::IndexedMesh mesh = mitcad::io::indexed_mesh(shape, options);
      CHECK(closed(mesh));
      const double exact = volume(shape);
      const double meshed = mesh_volume(mesh);
      std::fprintf(stderr, "indexed mesh: %zu triangles, volume %.4f of %.4f\n", mesh.triangles.size(), meshed,
                   exact);
      CHECK(meshed > 0.0);
      CHECK(near(meshed, exact, area(shape) * options.linear_deflection));
      CHECK(mitcad::io::mesh_stats(shape).triangles == 0);
    }
  }
  // Each triangle's face (mitcad#2385): one per triangle, in the shape's
  // face order; every corner of a box's triangle on its face's plane, and
  // every face with triangles.
  {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape();
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(box, TopAbs_FACE, faces);
    const mitcad::io::IndexedMesh mesh = mitcad::io::indexed_mesh(box, MeshOptions::from(Refinement::High));
    CHECK(mesh.faces.size() == mesh.triangles.size());
    std::vector<int> used(static_cast<std::size_t>(faces.Extent()), 0);
    for (std::size_t t = 0; t < mesh.triangles.size() && t < mesh.faces.size(); ++t) {
      const int face = static_cast<int>(mesh.faces[t]);
      CHECK(face < faces.Extent());
      if (face >= faces.Extent()) {
        continue;
      }
      ++used[static_cast<std::size_t>(face)];
      const gp_Pln plane = BRepAdaptor_Surface(TopoDS::Face(faces.FindKey(face + 1))).Plane();
      for (const std::uint32_t v : mesh.triangles[t]) {
        const auto& p = mesh.vertices[v];
        CHECK(plane.Distance(gp_Pnt(p[0], p[1], p[2])) < 1e-9);
      }
    }
    CHECK(std::all_of(used.begin(), used.end(), [](int n) { return n > 0; }));
  }
  // Finer is closer.
  const TopoDS_Shape block = filleted_block();
  const double exact = volume(block);
  CHECK(std::abs(mesh_volume(mitcad::io::indexed_mesh(block, MeshOptions::from(Refinement::High))) - exact) <
        std::abs(mesh_volume(mitcad::io::indexed_mesh(block, MeshOptions::from(Refinement::Low))) - exact));
  // A mesh body (an STL read back) gives its own triangles.
  const std::string path = dir + "/indexed.stl";
  mitcad::io::write_stl(path, {block}, {mitcad::io::StlFormat::Binary, MeshOptions::from(Refinement::Medium)});
  const Body read = mitcad::io::read_stl(path);
  const mitcad::io::IndexedMesh mesh = mitcad::io::indexed_mesh(read.shape, MeshOptions::from(Refinement::High));
  CHECK(mesh.triangles.size() == mitcad::io::mesh_stats(read.shape).triangles);
  CHECK(mesh.faces.size() == mesh.triangles.size());
  CHECK(closed(mesh));
  CHECK(near(mesh_volume(mesh), exact, area(block) * 0.03));
}

// The shaded meshes of USDZ export (mitcad#123): a block per face in the
// shapes' face order, unit normals out of the body that agree with the
// winding of each triangle that has an area (a sphere's poles have
// collapsed ones), the surface's own normals on curved faces; a mesh body
// faceted.
void test_face_meshes(const std::string& dir) {
  using mitcad::io::FaceMeshes;
  using mitcad::io::MeshOptions;
  using mitcad::io::Refinement;
  const auto consistent = [](const FaceMeshes& mesh) {
    bool ok = mesh.vertices.size() == mesh.normals.size();
    std::size_t total = 0;
    for (const std::uint32_t count : mesh.face_triangles) {
      total += count;
    }
    ok = ok && total == mesh.triangles.size();
    for (const auto& n : mesh.normals) {
      ok = ok && std::abs(std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) - 1.0) < 1e-9;
    }
    for (const auto& t : mesh.triangles) {
      const auto& a = mesh.vertices[t[0]];
      const auto& b = mesh.vertices[t[1]];
      const auto& c = mesh.vertices[t[2]];
      const gp_Vec facet = gp_Vec(gp_Pnt(a[0], a[1], a[2]), gp_Pnt(b[0], b[1], b[2]))
                               .Crossed(gp_Vec(gp_Pnt(a[0], a[1], a[2]), gp_Pnt(c[0], c[1], c[2])));
      const double length = facet.Magnitude();
      for (const std::uint32_t corner : t) {
        const auto& n = mesh.normals[corner];
        if (length > 1e-12 && facet.Dot(gp_Vec(n[0], n[1], n[2])) <= 0.0) {
          std::fprintf(stderr, "face meshes: a normal %g %g %g against its triangle's %g %g %g\n", n[0], n[1], n[2],
                       facet.X() / length, facet.Y() / length, facet.Z() / length);
          ok = false;
        }
      }
    }
    return ok;
  };
  const MeshOptions options = MeshOptions::from(Refinement::Medium);
  // A box: six faces of two triangles and four vertices each, normals along
  // the axes.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape();
  const FaceMeshes boxed = mitcad::io::face_meshes(box, options);
  CHECK(boxed.face_triangles == std::vector<std::uint32_t>(6, 2));
  CHECK(boxed.vertices.size() == 24);
  CHECK(consistent(boxed));
  for (const auto& n : boxed.normals) {
    CHECK(std::abs(std::abs(n[0]) + std::abs(n[1]) + std::abs(n[2]) - 1.0) < 1e-12);
  }
  // A sphere: the surface's normals, outwards.
  const gp_Pnt center(0.0, 0.0, 50.0);
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(center, 15.0).Shape();
  const FaceMeshes round = mitcad::io::face_meshes(sphere, options);
  CHECK(consistent(round));
  double worst = 1.0;
  for (std::size_t i = 0; i < round.vertices.size(); ++i) {
    const auto& p = round.vertices[i];
    const auto& n = round.normals[i];
    const gp_Vec radial = gp_Vec(center, gp_Pnt(p[0], p[1], p[2])).Normalized();
    worst = std::min(worst, radial.Dot(gp_Vec(n[0], n[1], n[2])));
  }
  std::fprintf(stderr, "face meshes: sphere %zu triangles, worst normal cosine %.9f\n", round.triangles.size(),
               worst);
  CHECK(worst > 0.999);
  // Reversed faces (the hole's), fillets: every face, in the shape's order.
  for (const TopoDS_Shape& shape : {holed_block(), filleted_block()}) {
    const FaceMeshes mesh = mitcad::io::face_meshes(shape, options);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    CHECK(mesh.face_triangles.size() == static_cast<std::size_t>(faces.Extent()));
    CHECK(consistent(mesh));
    CHECK(mitcad::io::mesh_stats(shape).triangles == 0);
  }
  // A mesh body: faceted, three vertices per triangle.
  const std::string path = dir + "/faces.stl";
  mitcad::io::write_stl(path, {box}, {mitcad::io::StlFormat::Binary, options});
  const FaceMeshes faceted = mitcad::io::face_meshes(mitcad::io::read_stl(path).shape, options);
  CHECK(faceted.face_triangles == std::vector<std::uint32_t>{12});
  CHECK(faceted.vertices.size() == 36);
  CHECK(consistent(faceted));
  // Without texture coordinates, none (the box and the STL mesh).
  CHECK(boxed.uvs.empty() && faceted.uvs.empty());
  // A mesh body with texture coordinates as its UV nodes (mitcad#1862, a
  // glTF file's): each faceted vertex with its node's (mitcad#1874, for
  // USDZ export). A square of two triangles, u along x, v along y.
  occ::handle<Poly_Triangulation> square = new Poly_Triangulation(4, 2, true);
  for (int i = 0; i < 4; ++i) {
    const double u = (i & 1) ? 1.0 : 0.0;
    const double v = (i & 2) ? 1.0 : 0.0;
    square->SetNode(i + 1, gp_Pnt(20.0 * u, 10.0 * v, 0.0));
    square->SetUVNode(i + 1, gp_Pnt2d(u, v));
  }
  square->SetTriangle(1, Poly_Triangle(1, 2, 4));
  square->SetTriangle(2, Poly_Triangle(1, 4, 3));
  const FaceMeshes textured = mitcad::io::face_meshes(mitcad::io::mesh_body(square), options);
  CHECK(textured.vertices.size() == 6);
  CHECK(textured.uvs.size() == textured.vertices.size());
  for (std::size_t i = 0; i < textured.uvs.size() && i < textured.vertices.size(); ++i) {
    const auto& p = textured.vertices[i];
    CHECK(std::abs(textured.uvs[i][0] - p[0] / 20.0) < 1e-12 && std::abs(textured.uvs[i][1] - p[1] / 10.0) < 1e-12);
  }
  // Beside a face with a surface in one compound: one pair per vertex,
  // zeros on the box's. A shape with a mesh body is not meshed again, so
  // the box comes meshed (by triangulate on its own).
  const TopoDS_Shape meshed_box = mitcad::io::triangulate(box, options);
  TopoDS_Compound both;
  BRep_Builder builder;
  builder.MakeCompound(both);
  builder.Add(both, meshed_box);
  builder.Add(both, mitcad::io::mesh_body(square));
  const FaceMeshes mixed = mitcad::io::face_meshes(both, options);
  CHECK(mixed.uvs.size() == mixed.vertices.size());
  CHECK(mixed.vertices.size() == 24 + 6);
  for (std::size_t i = 0; i < 24 && i < mixed.uvs.size(); ++i) {
    CHECK(mixed.uvs[i][0] == 0.0 && mixed.uvs[i][1] == 0.0);
  }
}

// A helmet with a pin (mitcad#1567, mitcad#1568): a sphere of 6.9 mm about
// (0, 0, 1.2), turned `turn` radians about (1, 1, 0) through its centre,
// cut flat at z = 0 and joined with a cone from radius 3.2344 at z = 0 to
// 1.2 at z = -2.0344 and a pin of radius 1.2 down to z = -4. The sphere's
// cut circle has a radius of 3.234579, so a plane ring 0.18 µm wide is
// left between it and the cone's top circle, much narrower than the
// chords of either circle sag.
TopoDS_Shape helmet(double turn) {
  const gp_Pnt center(0.0, 0.0, 1.2);
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, 1.2));
  gp_Trsf turned;
  turned.SetRotation(gp_Ax1(center, gp_Dir(1.0, 1.0, 0.0)), turn);
  const TopoDS_Shape sphere =
      BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), 3.45).Shape().Moved(TopLoc_Location(turned * up));
  const TopoDS_Shape below = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -5.0), gp_Dir(0.0, 0.0, 1.0)), 5.0, 5.0)
                                 .Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(sphere, below).Shape();
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(0.0, 0.0, 0.0));
  profile.Add(gp_Pnt(3.2344, 0.0, 0.0));
  profile.Add(gp_Pnt(1.2, 0.0, -2.0344));
  profile.Add(gp_Pnt(1.2, 0.0, -4.0));
  profile.Add(gp_Pnt(0.0, 0.0, -4.0));
  profile.Close();
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(profile.Wire(), true).Face();
  const TopoDS_Shape pin =
      BRepPrimAPI_MakeRevol(section, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))).Shape();
  return BRepAlgoAPI_Fuse(cut, pin).Shape();
}

// The helmet's meshes (mitcad#1568): its ring's two circles, discretized
// at the meshing's deviation, cross each other where the sphere's seam
// does not start them at the same angle (the sphere turned), at less than
// the 5 degrees BRepMesh's check of crossing wires passes over; the ring
// was left without triangles or with its hole filled. The edges are cut
// finely enough that they do not cross: every face is triangulated, the
// mesh closed, its volume within the deviation of the body's, unturned as
// turned and as the 3D view meshes it (face_meshes).
void test_close_wires() {
  using mitcad::io::MeshOptions;
  using mitcad::io::Refinement;
  for (const double turn : {0.0, 37.0 * std::atan(1.0) / 45.0}) {
    const TopoDS_Shape shape = helmet(turn);
    // The ring is there.
    double narrowest = std::numeric_limits<double>::infinity();
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      if (BRepAdaptor_Surface(TopoDS::Face(it.Current()), false).GetType() == GeomAbs_Plane) {
        narrowest = std::min(narrowest, area(it.Current()));
      }
    }
    CHECK(narrowest < 0.004);
    for (const Refinement refinement : {Refinement::Low, Refinement::Medium, Refinement::High}) {
      const MeshOptions options = MeshOptions::from(refinement);
      std::string error;
      mitcad::io::IndexedMesh mesh;
      try {
        mesh = mitcad::io::indexed_mesh(shape, options);
      } catch (const mitcad::io::Error& failure) {
        error = failure.what();
      }
      const double exact = volume(shape);
      const double meshed = mesh_volume(mesh);
      std::fprintf(stderr, "helmet turned %.3f: %zu triangles, volume %.4f of %.4f %s\n", turn,
                   mesh.triangles.size(), meshed, exact, error.c_str());
      CHECK(error.empty());
      CHECK(closed(mesh));
      CHECK(near(meshed, exact, area(shape) * options.linear_deflection));
      bool faces_meshed = true;
      try {
        const mitcad::io::FaceMeshes faces = mitcad::io::face_meshes(shape, options);
        NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
        TopExp::MapShapes(shape, TopAbs_FACE, all);
        faces_meshed = faces.face_triangles.size() == static_cast<std::size_t>(all.Extent()) &&
                       std::all_of(faces.face_triangles.begin(), faces.face_triangles.end(),
                                   [](std::uint32_t count) { return count > 0; });
      } catch (const mitcad::io::Error& failure) {
        std::fprintf(stderr, "helmet face meshes: %s\n", failure.what());
        faces_meshed = false;
      }
      CHECK(faces_meshed);
    }
  }
}

// Two edges of one wire closer than their chords sag (mitcad#2954): a ring
// 0.18 µm wide (the helmet's) opened by a slanted slot, so that its outer
// arc (radius 3.234579, from 0.3 to 2 pi - 0.3 radians) and its inner arc
// (0.18 µm smaller, from 0.37 to 2 pi - 0.37) are edges of the plane's one
// wire, joined by two short lines, nowhere touching; extruded 1 mm. The
// arcs span different angles, so their polygons' points do not line up and
// the chords of one cross the other's at less than the 5 degrees BRepMesh's
// check of a wire's own crossings passes over: the plane was left without a
// triangulation. Its arcs are cut finely enough that they do not cross:
// every face is triangulated at Low, Medium and High, in the exports' mesh
// and in the 3D view's, and the mesh is closed.
TopoDS_Shape slotted_ring() {
  const double kTwoPi = 8.0 * std::atan(1.0);
  const double outer = 3.234579;
  const double inner = outer - 1.8e-4;
  const gp_Ax2 axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const gp_Circ big(axis, outer);
  const gp_Circ small(axis, inner);
  const auto at = [](double radius, double angle) {
    return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 0.0);
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(big, 0.3, kTwoPi - 0.3).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(outer, kTwoPi - 0.3), at(inner, kTwoPi - 0.37)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(small, 0.37, kTwoPi - 0.37).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(inner, 0.37), at(outer, 0.3)).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

void test_close_edges_of_one_wire() {
  using mitcad::io::MeshOptions;
  using mitcad::io::Refinement;
  const TopoDS_Shape shape = slotted_ring();
  // The ring's two planes (the slot's walls are planes too, but 0.2 mm
  // wide), each of one wire of its four edges.
  int planes = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current()), false).GetType() == GeomAbs_Plane &&
        area(it.Current()) < 0.004) {
      ++planes;
      CHECK(count(it.Current(), TopAbs_WIRE) == 1);
      CHECK(count(it.Current(), TopAbs_EDGE) == 4);
    }
  }
  CHECK(planes == 2);
  for (const Refinement refinement : {Refinement::Low, Refinement::Medium, Refinement::High}) {
    const MeshOptions options = MeshOptions::from(refinement);
    std::string error;
    mitcad::io::IndexedMesh mesh;
    try {
      mesh = mitcad::io::indexed_mesh(shape, options);
    } catch (const mitcad::io::Error& failure) {
      error = failure.what();
    }
    std::fprintf(stderr, "slotted ring at %.3g mm: %zu triangles %s\n", options.linear_deflection,
                 mesh.triangles.size(), error.c_str());
    CHECK(error.empty());
    CHECK(closed(mesh));
    bool faces_meshed = true;
    try {
      const mitcad::io::FaceMeshes faces = mitcad::io::face_meshes(shape, options);
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
      TopExp::MapShapes(shape, TopAbs_FACE, all);
      faces_meshed = faces.face_triangles.size() == static_cast<std::size_t>(all.Extent()) &&
                     std::all_of(faces.face_triangles.begin(), faces.face_triangles.end(),
                                 [](std::uint32_t triangles) { return triangles > 0; });
    } catch (const mitcad::io::Error& failure) {
      std::fprintf(stderr, "slotted ring face meshes: %s\n", failure.what());
      faces_meshed = false;
    }
    CHECK(faces_meshed);
  }
}

// An arc about `centre` (axis Z) as a spline of `pieces` quadratic arcs
// that meet at double knots, as joined curves come from exchange files: the
// circle exactly, each piece smooth, its parameter only continuous between.
TopoDS_Edge arc_in_pieces(const gp_Pnt& centre, double radius, double from, double to, int pieces) {
  NCollection_Array1<gp_Pnt> poles(1, 2 * pieces + 1);
  NCollection_Array1<double> weights(1, 2 * pieces + 1);
  NCollection_Array1<double> knots(1, pieces + 1);
  NCollection_Array1<int> multiplicities(1, pieces + 1);
  const double half = (to - from) / (2.0 * pieces);
  for (int i = 0; i <= 2 * pieces; ++i) {
    // Each piece's middle pole is where the tangents at its ends meet.
    const double weight = i % 2 == 0 ? 1.0 : std::cos(half);
    const double angle = from + half * i;
    poles(i + 1) = gp_Pnt(centre.X() + radius / weight * std::cos(angle),
                          centre.Y() + radius / weight * std::sin(angle), centre.Z());
    weights(i + 1) = weight;
  }
  for (int i = 0; i <= pieces; ++i) {
    knots(i + 1) = i;
    multiplicities(i + 1) = i == 0 || i == pieces ? 3 : 2;
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, weights, knots, multiplicities, 2);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

constexpr int kArcPieces = 120;

// Two edges of very many pieces that run at one distance (mitcad#6833): the
// slotted ring ten times as large, its two arcs splines of 120 pieces each.
// Their chords cross, so the meshing asks how far apart they are, and
// OCCT's search over all pairs of their pieces went through everything it
// had found before again after each pair: a time that grows with the cube
// of the pieces, while a file is opened.
// The ring is meshed, every face triangulated and the mesh closed.
void test_close_edges_of_many_pieces() {
  const double kTwoPi = 8.0 * std::atan(1.0);
  const double outer = 32.34579;
  const double inner = outer - 1.8e-4;
  const gp_Pnt origin(0.0, 0.0, 0.0);
  const auto at = [](double radius, double angle) {
    return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 0.0);
  };
  const TopoDS_Edge big = arc_in_pieces(origin, outer, 0.3, kTwoPi - 0.3, kArcPieces);
  const TopoDS_Edge small = arc_in_pieces(origin, inner, 0.37, kTwoPi - 0.37, kArcPieces);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(big);
  wire.Add(BRepBuilderAPI_MakeEdge(at(outer, kTwoPi - 0.3), at(inner, kTwoPi - 0.37)).Edge());
  wire.Add(small);
  wire.Add(BRepBuilderAPI_MakeEdge(at(inner, 0.37), at(outer, 0.3)).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape shape = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
  std::string error;
  mitcad::io::IndexedMesh mesh;
  try {
    mesh = mitcad::io::indexed_mesh(shape, mitcad::io::MeshOptions::from(mitcad::io::Refinement::Medium));
  } catch (const mitcad::io::Error& failure) {
    error = failure.what();
  }
  std::fprintf(stderr, "ring of arcs in %d pieces: %zu triangles %s\n", kArcPieces, mesh.triangles.size(),
               error.c_str());
  CHECK(error.empty());
  CHECK(!mesh.triangles.empty());
  CHECK(closed(mesh));
}

// How far apart two edges' curves are (mitcad#6833, edges_apart): whole
// curves and curves of many pieces alike, 0 where they touch or cross and
// where an edge cannot be measured.
void test_edges_apart() {
  using mitcad::io::edges_apart;
  const double kTwoPi = 8.0 * std::atan(1.0);
  const double outer = 32.34579;
  const double inner = outer - 1.8e-4;
  const gp_Pnt origin(0.0, 0.0, 0.0);
  const gp_Dir up(0.0, 0.0, 1.0);
  const TopoDS_Edge big = BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(origin, up), outer), 0.3, kTwoPi - 0.3).Edge();
  const TopoDS_Edge small = BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(origin, up), inner), 0.37, kTwoPi - 0.37).Edge();
  CHECK(near(edges_apart(big, small), 1.8e-4, 1e-7));

  const TopoDS_Edge big_pieces = arc_in_pieces(origin, outer, 0.3, kTwoPi - 0.3, kArcPieces);
  const TopoDS_Edge small_pieces = arc_in_pieces(origin, inner, 0.37, kTwoPi - 0.37, kArcPieces);
  // Far more pairs of pieces than OCCT's search takes whole.
  CHECK(BRepAdaptor_Curve(big_pieces).NbIntervals(GeomAbs_C1) == kArcPieces);
  CHECK(BRepAdaptor_Curve(small_pieces).NbIntervals(GeomAbs_C1) == kArcPieces);
  CHECK(near(edges_apart(big_pieces, small_pieces), 1.8e-4, 1e-7));
  CHECK(near(edges_apart(small_pieces, big_pieces), 1.8e-4, 1e-7));
  // 0.1 mm smaller and 0.05 mm off the centre: nearest at one place.
  const TopoDS_Edge beside =
      arc_in_pieces(gp_Pnt(-0.05, 0.0, 0.0), outer - 0.1, 0.37, kTwoPi - 0.37, kArcPieces);
  CHECK(near(edges_apart(big_pieces, beside), 0.05, 1e-6));
  // As large, 0.05 mm off the centre: they cross.
  const TopoDS_Edge across = arc_in_pieces(gp_Pnt(-0.05, 0.0, 0.0), outer, 0.37, kTwoPi - 0.37, kArcPieces);
  CHECK(edges_apart(big_pieces, across) == 0.0);

  // What cannot be measured is as if it touched.
  TopoDS_Edge degenerate;
  for (TopExp_Explorer it(BRepPrimAPI_MakeSphere(5.0).Shape(), TopAbs_EDGE); it.More(); it.Next()) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
      degenerate = TopoDS::Edge(it.Current());
    }
  }
  CHECK(!degenerate.IsNull());
  CHECK(edges_apart(big, degenerate) == 0.0);
  BRep_Builder builder;
  TopoDS_Edge without_curve;
  builder.MakeEdge(without_curve);
  CHECK(edges_apart(big, without_curve) == 0.0);
  CHECK(edges_apart(without_curve, big) == 0.0);
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(origin, up), 5.0);
  TopoDS_Edge short_edge;
  builder.MakeEdge(short_edge, circle, Precision::Confusion());
  builder.Range(short_edge, 0.0, 1e-9);
  CHECK(edges_apart(big, short_edge) == 0.0);
}

// A face a meshing leaves without a triangulation is named in the error
// (mitcad#1568): its index among the shape's faces and its surface's kind.
void test_untriangulated_face_named() {
  const mitcad::io::MeshOptions options = mitcad::io::MeshOptions::from(mitcad::io::Refinement::Medium);
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(cylinder, TopAbs_FACE, faces);
  int side = -1;
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (BRepAdaptor_Surface(TopoDS::Face(faces(i)), false).GetType() == GeomAbs_Cylinder) {
      side = i - 1;
    }
  }
  const std::string expected = "a face could not be triangulated: face " + std::to_string(side) + " (cylinder)";
  mitcad::io::use_face_algorithms_for_tests(new ThrowingCylinders(false));
  for (int kind = 0; kind < 2; ++kind) {
    std::string message;
    int index = -2;
    std::string surface;
    try {
      if (kind == 0) {
        mitcad::io::indexed_mesh(cylinder, options);
      } else {
        mitcad::io::face_meshes(cylinder, options);
      }
    } catch (const mitcad::io::FaceError& error) {
      message = error.what();
      index = error.index();
      surface = error.surface();
    } catch (const std::exception& error) {
      message = std::string("unexpected ") + error.what();
    }
    std::printf("Untriangulated face (%s): %s\n", kind == 0 ? "indexed mesh" : "face meshes", message.c_str());
    CHECK(message == expected);
    CHECK(index == side);
    CHECK(surface == "cylinder");
  }
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
  CHECK(mitcad::io::face_error_message("F4:top", "plane") == "a face could not be triangulated: F4:top (plane)");
}

void test_obj(const std::string& dir) {
  const std::vector<Body> bodies = sample_bodies();
  const std::string path = dir + "/bodies.obj";
  const mitcad::io::MeshOptions mesh = mitcad::io::MeshOptions::from(mitcad::io::Refinement::Low);
  mitcad::io::write_obj(path, bodies, {mesh, mitcad::io::LengthUnit::Millimeter});
  CHECK(std::filesystem::exists(dir + "/bodies.mtl"));
  const std::vector<Body> read = mitcad::io::read_obj(path);
  CHECK(read.size() == 2);
  if (read.size() == 2) {
    for (std::size_t i = 0; i < 2; ++i) {
      CHECK(read[i].name == bodies[i].name);
      CHECK(mitcad::io::is_mesh(read[i].shape));
      CHECK(mitcad::io::mesh_stats(read[i].shape).triangles ==
            mitcad::io::mesh_stats(mitcad::io::triangulate(bodies[i].shape, mesh)).triangles);
      CHECK(same_box(bbox(read[i].shape), bbox(bodies[i].shape), mesh.linear_deflection + 1e-3));
      CHECK(same_color(read[i].color, bodies[i].color, 1e-3));
    }
  }
  const std::vector<Body> scaled = mitcad::io::read_obj(path, {10.0});
  CHECK(scaled.size() == 2 && near(bbox(scaled[1].shape).max[0], 1500.0, 1e-2));
  // In centimetres (mitcad#734): a tenth of the numbers, the same size read
  // back at 10 mm per unit.
  const std::string centimetres = dir + "/bodies-cm.obj";
  mitcad::io::write_obj(centimetres, bodies, {mesh, mitcad::io::LengthUnit::Centimeter});
  const std::vector<Body> plain = mitcad::io::read_obj(centimetres);
  const std::vector<Body> sized = mitcad::io::read_obj(centimetres, {10.0});
  CHECK(plain.size() == 2 && sized.size() == 2);
  if (plain.size() == 2 && sized.size() == 2 && read.size() == 2) {
    CHECK(near(bbox(plain[1].shape).max[0], bbox(read[1].shape).max[0] / 10.0, 1e-4));
    CHECK(same_box(bbox(sized[1].shape), bbox(read[1].shape), 1e-3));
  }
  // Bodies of one colour read back without faces of their own colour.
  for (const Body& body : read) {
    CHECK(body.face_colors.empty());
  }
  // A face of its own colour (mitcad#3837: Print Regions' colours): a grey
  // block whose top is green is written with a material for each colour and
  // reads back as one grey body with its top a green face.
  const Color grey{0.5, 0.5, 0.5};
  const Color green{0.0, 1.0, 0.0};
  const Body colored{
      "Block", BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape(), grey, {}, {mitcad::io::FaceColor{5, green}}};
  const std::string colored_path = dir + "/face-colors.obj";
  mitcad::io::write_obj(colored_path, {colored}, {mesh, mitcad::io::LengthUnit::Millimeter});
  const std::vector<Body> back = mitcad::io::read_obj(colored_path);
  CHECK(back.size() == 1);
  if (back.size() == 1) {
    CHECK(same_color(back[0].color, grey, 1e-2));
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(back[0].shape, TopAbs_FACE, faces);
    std::size_t greens = 0;
    for (const mitcad::io::FaceColor& face : back[0].face_colors) {
      CHECK(same_color(face.color, green, 1e-2));
      if (face.face < static_cast<std::size_t>(faces.Extent())) {
        const Box top = bbox(faces(static_cast<int>(face.face) + 1));
        CHECK(near(top.min[2], 30.0, 1e-3) && near(top.max[2], 30.0, 1e-3));
        ++greens;
      }
    }
    CHECK(greens == 1);
  }
}

bool box_near(const Box& a, const Box& b, double tolerance) {
  for (int i = 0; i < 3; ++i) {
    if (!near(a.min[i], b.min[i], tolerance) || !near(a.max[i], b.max[i], tolerance)) {
      return false;
    }
  }
  return true;
}

// The body read back whose box is `box`, or null.
const Body* with_box(const std::vector<Body>& read, const Box& box, double tolerance) {
  const auto found = std::find_if(read.begin(), read.end(),
                                  [&](const Body& body) { return box_near(bbox(body.shape), box, tolerance); });
  return found == read.end() ? nullptr : &*found;
}

// Placements (mitcad#19): a 20 x 10 x 5 pin turned a quarter about z and
// moved 100 mm along x, and moved 50 mm along y; a block once as it is.
// Every format has the copies where the placements put them; STEP as an
// assembly with the pin's part placed twice.
void test_placements(const std::string& dir) {
  using mitcad::io::Placement;
  Placement turned;
  turned.rotation = {{{0.0, -1.0, 0.0}, {1.0, 0.0, 0.0}, {0.0, 0.0, 1.0}}};
  turned.translation = {100.0, 0.0, 0.0};
  turned.name = "Pin:1";
  Placement moved;
  moved.translation = {0.0, 50.0, 0.0};
  moved.name = "Pin:2";
  CHECK(!turned.is_identity() && Placement{}.is_identity());
  const TopoDS_Shape pin = BRepPrimAPI_MakeBox(20.0, 10.0, 5.0).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, 0.0), 10.0, 10.0, 10.0).Shape();
  const std::vector<Body> bodies = {Body{"Pin", pin, Color{0.1, 0.6, 0.2}, {turned, moved}, {}},
                                    Body{"Block", block, std::nullopt, {}, {}}};
  const Box first{{90.0, 0.0, 0.0}, {100.0, 20.0, 5.0}};
  const Box second{{0.0, 50.0, 0.0}, {20.0, 60.0, 5.0}};
  const Box own = bbox(block);
  // The copies in the order of the bodies and placements, as named.
  const std::vector<Body> placed = mitcad::io::placed_bodies(bodies);
  CHECK(placed.size() == 3);
  if (placed.size() == 3) {
    CHECK(placed[0].name == "Pin (Pin:1)" && placed[1].name == "Pin (Pin:2)" && placed[2].name == "Block");
    CHECK(box_near(bbox(placed[0].shape), first, 1e-6) && box_near(bbox(placed[1].shape), second, 1e-6));
    CHECK(placed[2].shape.IsSame(block) && placed[0].placements.empty());
    CHECK(same_color(placed[1].color, bodies[0].color, 0.0));
  }
  // The pin itself does not move.
  CHECK(box_near(bbox(pin), Box{{0.0, 0.0, 0.0}, {20.0, 10.0, 5.0}}, 1e-6));

  // STEP: an assembly named after the file, the pin's part once with an
  // instance per placement; read back, a body per instance.
  const std::string step = dir + "/placed.step";
  mitcad::io::write_step(step, bodies);
  const std::string text = read_text(step);
  const auto occurrences = [&text](const std::string& what) {
    std::size_t n = 0;
    for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) {
      ++n;
    }
    return n;
  };
  CHECK(occurrences("PRODUCT('Pin'") == 1);
  CHECK(occurrences("PRODUCT('placed'") == 1);
  CHECK(occurrences("NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 3);
  CHECK(occurrences("'Pin:1'") >= 1 && occurrences("'Pin:2'") >= 1);
  const std::vector<Body> from_step = mitcad::io::read_step(step);
  CHECK(from_step.size() == 3);
  for (const Box& box : {first, second}) {
    const Body* found = with_box(from_step, box, 1e-6);
    CHECK(found != nullptr && found->name == "Pin" && same_color(found->color, bodies[0].color, 1e-3));
  }
  const Body* found = with_box(from_step, own, 1e-6);
  CHECK(found != nullptr && found->name == "Block");
  // Read with its structure (mitcad#1274): the pin's part once, placed
  // twice, the block once.
  const mitcad::io::StepRead structured = mitcad::io::read_step_structured(step, true);
  CHECK(structured.assembly.has_value() && structured.bodies.empty());
  if (structured.assembly) {
    const mitcad::io::StepAssembly& assembly = *structured.assembly;
    CHECK(assembly.nodes.size() == 2 && assembly.roots.size() == 3);
    std::size_t pins = 0;
    for (const mitcad::io::StepAssembly::Instance& root : assembly.roots) {
      const mitcad::io::StepAssembly::Node& node = assembly.nodes.at(root.node);
      CHECK(node.bodies.size() == 1 && node.instances.empty());
      if (node.name == "Pin") {
        ++pins;
        CHECK(box_near(bbox(node.bodies.front().shape), bbox(pin), 1e-6));
        CHECK(same_color(node.bodies.front().color, bodies[0].color, 1e-3));
      }
    }
    CHECK(pins == 2);
  }

  // IGES and OBJ: a moved copy per placement, named with it.
  const std::string iges = dir + "/placed.igs";
  mitcad::io::write_iges(iges, bodies);
  const std::string obj = dir + "/placed.obj";
  const mitcad::io::MeshOptions mesh = mitcad::io::MeshOptions::from(mitcad::io::Refinement::Low);
  mitcad::io::write_obj(obj, bodies, {mesh, mitcad::io::LengthUnit::Millimeter});
  for (const std::vector<Body>& read : {mitcad::io::read_iges(iges), mitcad::io::read_obj(obj)}) {
    CHECK(read.size() == 3);
    const Body* a = with_box(read, first, 1e-3);
    const Body* b = with_box(read, second, 1e-3);
    const Body* c = with_box(read, own, 1e-3);
    CHECK(a != nullptr && a->name == "Pin (Pin:1)" && same_color(a->color, bodies[0].color, 1e-2));
    CHECK(b != nullptr && b->name == "Pin (Pin:2)");
    CHECK(c != nullptr && c->name == "Block");
  }

  // BRep and STL (by extension): the copies in one shape.
  const std::string brep = dir + "/placed.brep";
  mitcad::io::write_file(brep, bodies);
  const std::vector<Body> from_brep = mitcad::io::read_file(brep);
  CHECK(from_brep.size() == 1 && count(from_brep[0].shape, TopAbs_SOLID) == 3);
  std::vector<Body> solids;
  for (TopExp_Explorer it(from_brep[0].shape, TopAbs_SOLID); it.More(); it.Next()) {
    solids.push_back(Body{"", it.Current(), std::nullopt, {}, {}});
  }
  CHECK(with_box(solids, first, 1e-6) && with_box(solids, second, 1e-6) && with_box(solids, own, 1e-6));
  const std::string stl = dir + "/placed.stl";
  mitcad::io::write_file(stl, bodies);
  CHECK(box_near(bbox(mitcad::io::read_stl(stl).shape), Box{{-50.0, -50.0, 0.0}, {100.0, 60.0, 10.0}}, 1e-3));

  // A mesh body moves too (OBJ, BRep), by its location.
  const std::string pin_stl = dir + "/pin.stl";
  mitcad::io::write_stl(pin_stl, {pin});
  const Body scan{"Scan", mitcad::io::read_stl(pin_stl).shape, std::nullopt, {turned}, {}};
  const std::string mesh_obj = dir + "/scan.obj";
  mitcad::io::write_obj(mesh_obj, {scan}, {mesh, mitcad::io::LengthUnit::Millimeter});
  const std::vector<Body> scan_obj = mitcad::io::read_obj(mesh_obj);
  CHECK(scan_obj.size() == 1 && scan_obj[0].name == "Scan" && box_near(bbox(scan_obj[0].shape), first, 1e-3));
  const std::string mesh_brep = dir + "/scan.brep";
  mitcad::io::write_brep(mesh_brep, {scan});
  const std::vector<Body> scan_brep = mitcad::io::read_file(mesh_brep);
  CHECK(scan_brep.size() == 1 && mitcad::io::is_mesh(scan_brep[0].shape) &&
        box_near(bbox(scan_brep[0].shape), first, 1e-3));
}

void test_dispatch(const std::string& dir) {
  using mitcad::io::Format;
  CHECK(mitcad::io::format_of("a/b.STEP") == Format::Step);
  CHECK(mitcad::io::format_of("x.igs") == Format::Iges);
  CHECK(mitcad::io::format_of("x.Stl") == Format::Stl);
  CHECK(mitcad::io::format_of("x.obj") == Format::Obj);
  CHECK(mitcad::io::format_of("x.brep") == Format::Brep);
  CHECK(!mitcad::io::format_of("x.dwg"));
  CHECK(!mitcad::io::format_of("dir.v2/file"));

  const std::vector<Body> bodies = sample_bodies();
  const std::string path = dir + "/bodies.brep";
  mitcad::io::write_file(path, bodies);
  const std::vector<Body> read = mitcad::io::read_file(path);
  CHECK(read.size() == 1 && count(read[0].shape, TopAbs_SOLID) == 2);
  bool threw = false;
  try {
    mitcad::io::read_file(dir + "/missing.step");
  } catch (const mitcad::io::Error&) {
    threw = true;
  }
  CHECK(threw);
  threw = false;
  try {
    mitcad::io::write_file(dir + "/x.dwg", bodies);
  } catch (const mitcad::io::Error&) {
    threw = true;
  }
  CHECK(threw);
}

// The centre of face `index` of a shape (TopExp::MapShapes' order, from 0).
gp_Pnt face_center(const TopoDS_Shape& shape, std::size_t index) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  if (index >= static_cast<std::size_t>(faces.Extent())) {
    return gp_Pnt(1e9, 1e9, 1e9);
  }
  GProp_GProps props;
  BRepGProp::SurfaceProperties(faces(static_cast<int>(index) + 1), props);
  return props.CentreOfMass();
}

// A body read with one face of its own colour (mitcad#2313): the body in
// `body_color`, and among its faces coloured otherwise (beyond what a
// file's colour rounding changes) only the face at `center`, in
// `face_color`.
void check_face_color(const Body& read, const Color& body_color, const gp_Pnt& center, const Color& face_color,
                      const char* what) {
  CHECK(same_color(read.color, body_color, 1e-2));
  std::vector<mitcad::io::FaceColor> other;
  for (const mitcad::io::FaceColor& face : read.face_colors) {
    if (!same_color(face.color, read.color, 1e-2)) {
      other.push_back(face);
    }
  }
  CHECK(other.size() == 1);
  if (other.size() != 1) {
    std::fprintf(stderr, "%s: %zu faces of their own colour\n", what, other.size());
    return;
  }
  CHECK(face_center(read.shape, other[0].face).Distance(center) < 1e-6);
  CHECK(same_color(other[0].color, face_color, 1e-2));
}

// Faces coloured on their own (mitcad#2313): a STEP file of a grey block
// whose top face is green, written by OCCT's own writer as another
// program writes one, reads with that face's colour beside the body's;
// written again by write_step (a part, an assembly's part and a part of a
// component tree holding two bodies) and by write_iges (solids and faces),
// it reads back the same. Bodies without face colours read without.
void test_face_colors(const std::string& dir) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape();
  const std::size_t top = 5;
  const gp_Pnt top_center = face_center(block, top);
  const Color grey{0.5, 0.5, 0.5};
  const Color green{0.0, 1.0, 0.0};

  const occ::handle<TDocStd_Document> document = new TDocStd_Document("MDTV-XCAF");
  XCAFApp_Application::GetApplication()->InitDocument(document);
  XCAFDoc_DocumentTool::SetLengthUnit(document, 1.0, UnitsMethods_LengthUnit_Millimeter);
  const occ::handle<XCAFDoc_ShapeTool> shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
  const occ::handle<XCAFDoc_ColorTool> colors = XCAFDoc_DocumentTool::ColorTool(document->Main());
  const TDF_Label part = shapes->AddShape(block, false);
  TDataStd_Name::Set(part, TCollection_ExtendedString("Block"));
  colors->SetColor(part, Quantity_Color(0.5, 0.5, 0.5, Quantity_TOC_sRGB), XCAFDoc_ColorSurf);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(block, TopAbs_FACE, faces);
  const TDF_Label face = shapes->AddSubShape(part, faces(static_cast<int>(top) + 1));
  CHECK(!face.IsNull());
  colors->SetColor(face, Quantity_Color(0.0, 1.0, 0.0, Quantity_TOC_sRGB), XCAFDoc_ColorSurf);
  const std::string path = dir + "/face-colors.step";
  STEPCAFControl_Writer writer;
  writer.SetNameMode(true);
  writer.SetColorMode(true);
  CHECK(writer.Perform(document, path.c_str()));

  const std::vector<Body> read = mitcad::io::read_step(path);
  CHECK(read.size() == 1);
  if (read.size() != 1) {
    return;
  }
  check_face_color(read[0], grey, top_center, green, "OCCT's STEP file");

  // Written again as the import gives it, and read back.
  const Body colored = read[0];
  const std::string again = dir + "/face-colors-again.step";
  mitcad::io::write_step(again, {colored});
  const std::vector<Body> read_again = mitcad::io::read_step(again);
  CHECK(read_again.size() == 1);
  if (!read_again.empty()) {
    check_face_color(read_again[0], grey, top_center, green, "write_step");
  }

  // An assembly's part: placed twice, each placed copy with the face.
  Body placed = colored;
  placed.placements.resize(2);
  placed.placements[1].translation = {100.0, 0.0, 0.0};
  const std::string assembly = dir + "/face-colors-placed.step";
  mitcad::io::write_step(assembly, {placed});
  const std::vector<Body> read_placed = mitcad::io::read_step(assembly);
  CHECK(read_placed.size() == 2);
  for (const Body& body : read_placed) {
    const bool moved = bbox(body.shape).min[0] > 50.0;
    check_face_color(body, grey, moved ? top_center.Translated(gp_Vec(100.0, 0.0, 0.0)) : top_center, green,
                     "an assembly's part");
  }

  // A part of a component tree holding two bodies, one of them coloured.
  mitcad::io::StepTree tree;
  tree.definitions.resize(2);
  tree.definitions[0].instances = {mitcad::io::StepTree::Instance{1, {}}};
  tree.definitions[1].name = "Pair";
  const TopoDS_Shape plain = BRepPrimAPI_MakeBox(gp_Pnt(50.0, 0.0, 0.0), 5.0, 5.0, 5.0).Shape();
  tree.definitions[1].bodies = {colored, Body{"Plain", plain, Color{0.0, 0.0, 1.0}, {}, {}}};
  const std::string tree_path = dir + "/face-colors-tree.step";
  mitcad::io::write_step_tree(tree_path, tree);
  const std::vector<Body> read_tree = mitcad::io::read_step(tree_path);
  CHECK(read_tree.size() == 2);
  for (const Body& body : read_tree) {
    if (bbox(body.shape).min[0] > 25.0) {
      CHECK(same_color(body.color, Color{0.0, 0.0, 1.0}, 1e-2));
      CHECK(body.face_colors.empty());
    } else {
      check_face_color(body, grey, top_center, green, "a component tree's part");
    }
  }

  // IGES, as solids and as faces (sewn on reading).
  for (const bool solids : {true, false}) {
    const std::string iges = dir + (solids ? "/face-colors-solids.igs" : "/face-colors-faces.igs");
    mitcad::io::write_iges(iges, {colored}, {mitcad::io::LengthUnit::Millimeter, solids});
    const std::vector<Body> read_iges = mitcad::io::read_iges(iges);
    CHECK(read_iges.size() == 1);
    if (!read_iges.empty()) {
      check_face_color(read_iges[0], grey, top_center, green, solids ? "IGES solids" : "IGES faces");
    }
  }

  // The sample bodies have no faces of their own colour.
  const std::string plain_path = dir + "/face-colors-none.step";
  mitcad::io::write_step(plain_path, sample_bodies());
  for (const Body& body : mitcad::io::read_step(plain_path)) {
    CHECK(body.face_colors.empty());
  }
}

// A design of its own bodies only, as a component tree (mitcad#2861): two
// separate solids (the first red with a green top face, the second blue)
// are one top-level product holding both solids directly, without an
// assembly usage, in AP214 and AP242, named after the file; read back,
// the two bodies with their names, colours, the face colour and their
// places. In a coordinate system's frame (each body at the same placement,
// a quarter turn about z and 100 mm along x) they are moved within the
// same product, their shapes as they were. One solid is one product named
// after it, also when moved. A sheet beside a solid shares the part
// (mitcad#2897), and so does a body of two solids, read back as one body
// (mitcad#2958), also alone. Two bodies of the same name are a top-level
// product each (read back apart); a component's part of two bodies of
// the same name still gives a body per solid.
void test_step_tree_design_bodies(const std::string& dir) {
  using mitcad::io::Placement;
  using mitcad::io::StepTree;
  const TopoDS_Shape left = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(20.0, 0.0, 0.0), 10.0, 10.0, 5.0).Shape();
  const Box left_box = bbox(left);
  const Box right_box = bbox(right);
  const Color red{1.0, 0.0, 0.0};
  const Color blue{0.0, 0.0, 1.0};
  const Color green{0.0, 1.0, 0.0};
  const std::size_t top = 5;
  const gp_Pnt top_center = face_center(left, top);
  Placement frame;
  frame.rotation = {{{0.0, -1.0, 0.0}, {1.0, 0.0, 0.0}, {0.0, 0.0, 1.0}}};
  frame.translation = {100.0, 0.0, 0.0};
  const gp_Trsf frame_trsf = transformation(frame);
  const auto moved_box = [&frame_trsf](const TopoDS_Shape& shape) {
    return bbox(shape.Moved(TopLoc_Location(frame_trsf)));
  };
  const auto design = [&](const std::vector<Body>& bodies) {
    StepTree tree;
    tree.definitions.resize(1);
    tree.definitions[0].bodies = bodies;
    return tree;
  };
  const auto count = [](const std::string& text, const std::string& what) {
    std::size_t n = 0;
    for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) {
      ++n;
    }
    return n;
  };

  for (const bool framed : {false, true}) {
    std::vector<Placement> placements;
    if (framed) {
      placements.push_back(frame);
    }
    const std::vector<Body> bodies = {Body{"Left", left, red, placements, {mitcad::io::FaceColor{top, green}}},
                                      Body{"Right", right, blue, placements, {}}};
    for (const mitcad::io::StepSchema schema : {mitcad::io::StepSchema::AP214, mitcad::io::StepSchema::AP242}) {
      const bool ap242 = schema == mitcad::io::StepSchema::AP242;
      const std::string name = std::string(framed ? "framed" : "roots") + (ap242 ? "242" : "214");
      const std::string path = dir + "/" + name + ".step";
      mitcad::io::write_step_tree(path, design(bodies), {schema, mitcad::io::LengthUnit::Millimeter});
      const std::string text = read_text(path);
      CHECK(count(text, "PRODUCT('") == 1);
      CHECK(count(text, "PRODUCT('" + name + "'") == 1);
      CHECK(count(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
      CHECK(!mitcad::io::read_step_structured(path, true).assembly.has_value());
      const std::vector<Body> read = mitcad::io::read_step(path);
      CHECK(read.size() == 2);
      const Body* read_left = with_box(read, framed ? moved_box(left) : left_box, 1e-6);
      const Body* read_right = with_box(read, framed ? moved_box(right) : right_box, 1e-6);
      CHECK(read_left != nullptr && read_right != nullptr);
      if (read_left == nullptr || read_right == nullptr) {
        std::fprintf(stderr, "%s: the bodies are not where they were written\n", name.c_str());
        continue;
      }
      CHECK(read_left->name == "Left" && read_right->name == "Right");
      CHECK(near(volume(read_left->shape), 1000.0, 1e-6) && near(volume(read_right->shape), 500.0, 1e-6));
      CHECK(same_color(read_right->color, blue, 1e-2));
      check_face_color(*read_left, red, framed ? top_center.Transformed(frame_trsf) : top_center, green,
                       "a design's bodies as one part");
    }
  }
  // The shapes written stay where they were.
  CHECK(box_near(bbox(left), left_box, 1e-9) && box_near(bbox(right), right_box, 1e-9));
  CHECK(left.Location().IsIdentity() && right.Location().IsIdentity());

  // One solid: a product named after it, moved within it when framed.
  for (const bool framed : {false, true}) {
    std::vector<Placement> placements;
    if (framed) {
      placements.push_back(frame);
    }
    const std::string path = dir + (framed ? "/one-framed.step" : "/one.step");
    mitcad::io::write_step_tree(path, design({Body{"Only", left, red, placements, {}}}));
    const std::string text = read_text(path);
    CHECK(count(text, "PRODUCT('") == 1);
    CHECK(count(text, "PRODUCT('Only'") == 1);
    CHECK(count(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
    const std::vector<Body> read = mitcad::io::read_step(path);
    CHECK(read.size() == 1);
    if (read.size() == 1) {
      CHECK(read[0].name == "Only");
      CHECK(same_color(read[0].color, red, 1e-2));
      CHECK(box_near(bbox(read[0].shape), framed ? moved_box(left) : left_box, 1e-6));
    }
  }

  // A sheet beside a solid (mitcad#2897): one product holding both; read
  // back, the closed solid and the open sheet with their names and colours
  // (the solid named by its shell, as the reader labels a lone solid of a
  // part only through it).
  TopExp_Explorer faces(right, TopAbs_FACE);
  const TopoDS_Shape sheet = faces.Current();
  const Box sheet_box = bbox(sheet);
  const std::string mixed = dir + "/sheet-and-solid.step";
  mitcad::io::write_step_tree(mixed,
                              design({Body{"Solid", left, red, {}, {}}, Body{"Sheet", sheet, blue, {}, {}}}));
  {
    const std::string text = read_text(mixed);
    CHECK(count(text, "PRODUCT('") == 1);
    CHECK(count(text, "PRODUCT('sheet-and-solid'") == 1);
    CHECK(count(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
    const std::vector<Body> read = mitcad::io::read_step(mixed);
    CHECK(read.size() == 2);
    const Body* read_solid = with_box(read, left_box, 1e-6);
    const Body* read_sheet = with_box(read, sheet_box, 1e-6);
    CHECK(read_solid != nullptr && read_sheet != nullptr);
    if (read_solid != nullptr && read_sheet != nullptr) {
      CHECK(read_solid->name == "Solid" && read_sheet->name == "Sheet");
      CHECK(TopExp_Explorer(read_solid->shape, TopAbs_SOLID).More());
      CHECK(!TopExp_Explorer(read_sheet->shape, TopAbs_SOLID).More());
      CHECK(same_color(read_solid->color, red, 1e-2) && same_color(read_sheet->color, blue, 1e-2));
    }
  }

  // A body of two solids beside a solid (mitcad#2958): one product holding
  // the three solids; read back, the solid and the pair as one body of two
  // solids, with their names and colours.
  BRep_Builder builder;
  TopoDS_Compound pair;
  builder.MakeCompound(pair);
  builder.Add(pair, right);
  builder.Add(pair, BRepPrimAPI_MakeBox(gp_Pnt(40.0, 0.0, 0.0), 5.0, 5.0, 5.0).Shape());
  const Box pair_box = bbox(pair);
  const std::string shared = dir + "/pair-and-solid.step";
  mitcad::io::write_step_tree(shared, design({Body{"Solid", left, red, {}, {}}, Body{"Pair", pair, blue, {}, {}}}));
  {
    const std::string text = read_text(shared);
    CHECK(count(text, "PRODUCT('") == 1);
    CHECK(count(text, "PRODUCT('pair-and-solid'") == 1);
    CHECK(count(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
    const std::vector<Body> read = mitcad::io::read_step(shared);
    CHECK(read.size() == 2);
    const Body* read_solid = with_box(read, left_box, 1e-6);
    const Body* read_pair = with_box(read, pair_box, 1e-6);
    CHECK(read_solid != nullptr && read_pair != nullptr);
    if (read_solid != nullptr && read_pair != nullptr) {
      CHECK(read_solid->name == "Solid" && read_pair->name == "Pair");
      CHECK(near(volume(read_solid->shape), 1000.0, 1e-6));
      CHECK(near(volume(read_pair->shape), 625.0, 1e-6));
      CHECK(::count(read_pair->shape, TopAbs_SOLID) == 2);
      CHECK(same_color(read_solid->color, red, 1e-2) && same_color(read_pair->color, blue, 1e-2));
    }
  }

  // The pair alone (mitcad#2958): one product named after it, read back as
  // one body of two solids.
  const std::string alone = dir + "/pair-alone.step";
  mitcad::io::write_step_tree(alone, design({Body{"Pair", pair, blue, {}, {}}}));
  {
    const std::string text = read_text(alone);
    CHECK(count(text, "PRODUCT('") == 1);
    CHECK(count(text, "PRODUCT('Pair'") == 1);
    CHECK(count(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
    const std::vector<Body> read = mitcad::io::read_step(alone);
    CHECK(read.size() == 1);
    if (read.size() == 1) {
      CHECK(read[0].name == "Pair");
      CHECK(::count(read[0].shape, TopAbs_SOLID) == 2);
      CHECK(box_near(bbox(read[0].shape), pair_box, 1e-6));
      CHECK(same_color(read[0].color, blue, 1e-2));
    }
  }

  // Two bodies of the same name cannot share the part (read back, its
  // pieces of one name would be one body): a top-level product each, read
  // back as two bodies.
  const std::string same_names = dir + "/same-names.step";
  mitcad::io::write_step_tree(same_names,
                              design({Body{"Block", left, red, {}, {}}, Body{"Block", right, blue, {}, {}}}));
  {
    const std::string text = read_text(same_names);
    CHECK(count(text, "PRODUCT('") == 2);
    CHECK(count(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
    const std::vector<Body> read = mitcad::io::read_step(same_names);
    CHECK(read.size() == 2);
    CHECK(with_box(read, left_box, 1e-6) != nullptr && with_box(read, right_box, 1e-6) != nullptr);
  }

  // A component's part of two bodies of the same name keeps them apart as
  // before: read back, a body per solid.
  StepTree component;
  component.definitions.resize(2);
  component.definitions[0].instances = {StepTree::Instance{1, Placement{}}};
  component.definitions[1].name = "Twins";
  component.definitions[1].bodies = {Body{"Block", left, red, {}, {}}, Body{"Block", right, blue, {}, {}}};
  const std::string twins = dir + "/component-same-names.step";
  mitcad::io::write_step_tree(twins, component);
  {
    const std::vector<Body> read = mitcad::io::read_step(twins);
    CHECK(read.size() == 2);
    CHECK(with_box(read, left_box, 1e-6) != nullptr && with_box(read, right_box, 1e-6) != nullptr);
  }
  // The shapes written stay as they were.
  CHECK(box_near(bbox(pair), pair_box, 1e-9) && pair.Location().IsIdentity());
}

// A design of its own bodies only with sheets among them (mitcad#2897):
// two solids (the first red with a green top face, the second blue), an
// open shell (a box without its top, yellow) and a single face (cyan) are
// one top-level product holding all four directly, without an assembly
// usage, in AP214 and AP242, named after the file; read back, four bodies
// at their places, the two solids closed and the two sheets open, with
// their names, colours and the face colour. In a coordinate system's frame
// (a quarter turn about z and 100 mm along x) the sheets move with the
// solids within the same product. The two sheets alone are one product as
// well, read back as two open bodies. The shapes written stay as they
// were. Bodies of several pieces share the product too (mitcad#2958; see
// the last case).
void test_step_tree_design_sheets(const std::string& dir) {
  using mitcad::io::Placement;
  using mitcad::io::StepTree;
  const TopoDS_Shape left = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(20.0, 0.0, 0.0), 10.0, 10.0, 5.0).Shape();
  const TopoDS_Shape cup_box = BRepPrimAPI_MakeBox(gp_Pnt(40.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> cup_faces;
  TopExp::MapShapes(cup_box, TopAbs_FACE, cup_faces);
  BRep_Builder builder;
  TopoDS_Shell cup;
  builder.MakeShell(cup);
  // MakeBox's faces: x min and max, y min and max, z min and max; the
  // shell leaves out the top.
  for (int i = 1; i <= 5; ++i) {
    builder.Add(cup, cup_faces(i));
  }
  cup.Closed(false);
  const TopoDS_Shape patch = BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), 0.0, 10.0, 30.0, 40.0).Face();
  const Box left_box = bbox(left);
  const Box right_box = bbox(right);
  const Box cup_box_written = bbox(cup);
  const Box patch_box = bbox(patch);
  const Color red{1.0, 0.0, 0.0};
  const Color blue{0.0, 0.0, 1.0};
  const Color green{0.0, 1.0, 0.0};
  const Color yellow{1.0, 1.0, 0.0};
  const Color cyan{0.0, 1.0, 1.0};
  const std::size_t top = 5;
  const gp_Pnt top_center = face_center(left, top);
  Placement frame;
  frame.rotation = {{{0.0, -1.0, 0.0}, {1.0, 0.0, 0.0}, {0.0, 0.0, 1.0}}};
  frame.translation = {100.0, 0.0, 0.0};
  const gp_Trsf frame_trsf = transformation(frame);
  const auto design = [](const std::vector<Body>& bodies) {
    StepTree tree;
    tree.definitions.resize(1);
    tree.definitions[0].bodies = bodies;
    return tree;
  };
  const auto occurrences = [](const std::string& text, const std::string& what) {
    std::size_t n = 0;
    for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) {
      ++n;
    }
    return n;
  };
  // The body read back at the box of `shape` (moved into the frame when
  // `framed`), closed (a solid) or open as asked, named and coloured so.
  const auto check_body = [&](const std::vector<Body>& read, const TopoDS_Shape& shape, bool framed,
                              const std::string& name, bool closed, const Color& color,
                              const std::string& file) -> const Body* {
    const Box box = framed ? bbox(shape.Moved(TopLoc_Location(frame_trsf))) : bbox(shape);
    const Body* found = with_box(read, box, 1e-6);
    CHECK(found != nullptr);
    if (found == nullptr) {
      std::fprintf(stderr, "%s: %s is not where it was written\n", file.c_str(), name.c_str());
      return nullptr;
    }
    CHECK(found->name == name);
    CHECK(TopExp_Explorer(found->shape, TopAbs_SOLID).More() == closed);
    CHECK(TopExp_Explorer(found->shape, TopAbs_FACE).More());
    CHECK(same_color(found->color, color, 1e-2));
    return found;
  };

  for (const bool framed : {false, true}) {
    std::vector<Placement> placements;
    if (framed) {
      placements.push_back(frame);
    }
    const std::vector<Body> bodies = {Body{"Left", left, red, placements, {mitcad::io::FaceColor{top, green}}},
                                      Body{"Right", right, blue, placements, {}},
                                      Body{"Cup", cup, yellow, placements, {}},
                                      Body{"Patch", patch, cyan, placements, {}}};
    const std::vector<Body> sheets = {bodies[2], bodies[3]};
    for (const mitcad::io::StepSchema schema : {mitcad::io::StepSchema::AP214, mitcad::io::StepSchema::AP242}) {
      const bool ap242 = schema == mitcad::io::StepSchema::AP242;
      const std::string name = std::string(framed ? "framed-mixed" : "mixed") + (ap242 ? "242" : "214");
      const std::string path = dir + "/" + name + ".step";
      mitcad::io::write_step_tree(path, design(bodies), {schema, mitcad::io::LengthUnit::Millimeter});
      const std::string text = read_text(path);
      CHECK(occurrences(text, "PRODUCT('") == 1);
      CHECK(occurrences(text, "PRODUCT('" + name + "'") == 1);
      CHECK(occurrences(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
      CHECK(!mitcad::io::read_step_structured(path, true).assembly.has_value());
      const std::vector<Body> read = mitcad::io::read_step(path);
      CHECK(read.size() == 4);
      const Body* read_left = check_body(read, left, framed, "Left", true, red, name);
      const Body* read_right = check_body(read, right, framed, "Right", true, blue, name);
      const Body* read_cup = check_body(read, cup, framed, "Cup", false, yellow, name);
      const Body* read_patch = check_body(read, patch, framed, "Patch", false, cyan, name);
      if (read_left != nullptr) {
        CHECK(near(volume(read_left->shape), 1000.0, 1e-6));
        check_face_color(*read_left, red, framed ? top_center.Transformed(frame_trsf) : top_center, green,
                         "a solid beside sheets in one part");
      }
      if (read_right != nullptr) {
        CHECK(near(volume(read_right->shape), 500.0, 1e-6));
      }
      if (read_cup != nullptr) {
        CHECK(count(read_cup->shape, TopAbs_FACE) == 5);
        CHECK(near(area(read_cup->shape), 500.0, 1e-6));
      }
      if (read_patch != nullptr) {
        CHECK(count(read_patch->shape, TopAbs_FACE) == 1);
        CHECK(near(area(read_patch->shape), 100.0, 1e-6));
      }

      // The sheets alone: one product, two open bodies.
      const std::string sheets_name = std::string(framed ? "framed-sheets" : "sheets") + (ap242 ? "242" : "214");
      const std::string sheets_path = dir + "/" + sheets_name + ".step";
      mitcad::io::write_step_tree(sheets_path, design(sheets), {schema, mitcad::io::LengthUnit::Millimeter});
      const std::string sheets_text = read_text(sheets_path);
      CHECK(occurrences(sheets_text, "PRODUCT('") == 1);
      CHECK(occurrences(sheets_text, "PRODUCT('" + sheets_name + "'") == 1);
      CHECK(occurrences(sheets_text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
      const std::vector<Body> read_sheets = mitcad::io::read_step(sheets_path);
      CHECK(read_sheets.size() == 2);
      check_body(read_sheets, cup, framed, "Cup", false, yellow, sheets_name);
      check_body(read_sheets, patch, framed, "Patch", false, cyan, sheets_name);
    }
  }
  // The shapes written stay as they were.
  CHECK(box_near(bbox(left), left_box, 1e-9) && box_near(bbox(right), right_box, 1e-9));
  CHECK(box_near(bbox(cup), cup_box_written, 1e-9) && box_near(bbox(patch), patch_box, 1e-9));
  CHECK(cup.Location().IsIdentity() && patch.Location().IsIdentity());
  CHECK(patch.ShapeType() == TopAbs_FACE && count(cup, TopAbs_FACE) == 5);

  // Bodies of several pieces among them (mitcad#2958): a single solid (red,
  // its top face green), a body of two solids (blue, the top face of its
  // second solid green), the open shell (yellow) and a sheet body of two
  // separate shells (cyan) are one top-level product holding every piece
  // directly, without an assembly usage, in AP214 and AP242, also in the
  // frame; read back, four bodies at their places with their names,
  // colours and face colours, each body of several pieces one body.
  TopoDS_Compound pair;
  builder.MakeCompound(pair);
  builder.Add(pair, right);
  builder.Add(pair, BRepPrimAPI_MakeBox(gp_Pnt(60.0, 0.0, 0.0), 5.0, 5.0, 5.0).Shape());
  // MapShapes numbers the pair's faces: the first solid's six, then the
  // second's, whose top is the last.
  const std::size_t pair_top = 11;
  const gp_Pnt pair_top_center = face_center(pair, pair_top);
  TopoDS_Compound two_shells;
  builder.MakeCompound(two_shells);
  for (const double x : {20.0, 40.0}) {
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    builder.Add(shell, BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), x, x + 10.0, 30.0, 40.0).Face());
    shell.Closed(false);
    builder.Add(two_shells, shell);
  }
  const Box pair_box = bbox(pair);
  const Box two_shells_box = bbox(two_shells);
  for (const bool framed : {false, true}) {
    std::vector<Placement> placements;
    if (framed) {
      placements.push_back(frame);
    }
    const std::vector<Body> bodies = {
        Body{"Single", left, red, placements, {mitcad::io::FaceColor{top, green}}},
        Body{"Pair", pair, blue, placements, {mitcad::io::FaceColor{pair_top, green}}},
        Body{"Cup", cup, yellow, placements, {}}, Body{"Sheets", two_shells, cyan, placements, {}}};
    for (const mitcad::io::StepSchema schema : {mitcad::io::StepSchema::AP214, mitcad::io::StepSchema::AP242}) {
      const bool ap242 = schema == mitcad::io::StepSchema::AP242;
      const std::string name = std::string(framed ? "framed-pieces" : "pieces") + (ap242 ? "242" : "214");
      const std::string path = dir + "/" + name + ".step";
      mitcad::io::write_step_tree(path, design(bodies), {schema, mitcad::io::LengthUnit::Millimeter});
      const std::string text = read_text(path);
      CHECK(occurrences(text, "PRODUCT('") == 1);
      CHECK(occurrences(text, "PRODUCT('" + name + "'") == 1);
      CHECK(occurrences(text, "NEXT_ASSEMBLY_USAGE_OCCURRENCE") == 0);
      CHECK(!mitcad::io::read_step_structured(path, true).assembly.has_value());
      const std::vector<Body> read = mitcad::io::read_step(path);
      CHECK(read.size() == 4);
      const Body* read_single = check_body(read, left, framed, "Single", true, red, name);
      const Body* read_pair = check_body(read, pair, framed, "Pair", true, blue, name);
      const Body* read_cup = check_body(read, cup, framed, "Cup", false, yellow, name);
      const Body* read_sheets = check_body(read, two_shells, framed, "Sheets", false, cyan, name);
      if (read_single != nullptr) {
        CHECK(near(volume(read_single->shape), 1000.0, 1e-6));
        check_face_color(*read_single, red, framed ? top_center.Transformed(frame_trsf) : top_center, green,
                         "a solid beside bodies of several pieces");
      }
      if (read_pair != nullptr) {
        CHECK(count(read_pair->shape, TopAbs_SOLID) == 2);
        CHECK(near(volume(read_pair->shape), 625.0, 1e-6));
        check_face_color(*read_pair, blue, framed ? pair_top_center.Transformed(frame_trsf) : pair_top_center,
                         green, "a body of two solids in one part");
      }
      if (read_cup != nullptr) {
        CHECK(count(read_cup->shape, TopAbs_FACE) == 5);
      }
      if (read_sheets != nullptr) {
        CHECK(count(read_sheets->shape, TopAbs_SHELL) == 2);
        CHECK(count(read_sheets->shape, TopAbs_FACE) == 2);
        CHECK(near(area(read_sheets->shape), 200.0, 1e-6));
      }
    }
  }
  CHECK(box_near(bbox(pair), pair_box, 1e-9) && box_near(bbox(two_shells), two_shells_box, 1e-9));
  CHECK(pair.Location().IsIdentity() && two_shells.Location().IsIdentity());
}

// A cylinder meshed coarsely, one of its end faces without a triangulation
// (mitcad#3490): the faces a body shares with the body before a feature,
// meshed for the view, beside the faces the feature made anew.
struct TornCylinder {
  TopoDS_Shape shape;
  TopoDS_Face end; // left without a triangulation
};

TornCylinder cylinder_without_end(const mitcad::io::MeshOptions& options) {
  TornCylinder made;
  made.shape = BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape();
  CHECK(mitcad::io::mesh_in_place(made.shape, options));
  CHECK(mitcad::io::torn_edges(made.shape) == 0);
  for (TopExp_Explorer it(made.shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Plane) {
      made.end = face;
      break;
    }
  }
  CHECK(!made.end.IsNull());
  BRepMesh_ShapeTool::NullifyFace(made.end);
  CHECK(!mitcad::io::has_triangulation(made.shape));
  return made;
}

// A face kept with its triangulation must meet its edges as the meshing
// cuts them (mitcad#3490, cloud report #1190: a Circular Pattern's fins
// joined to a revolved base showed gaps at their roots, a render and the
// exported mesh solid). A coarsely meshed cylinder's end face takes a
// finely meshed copy's triangulation (reuse_triangulations, as a face a
// command left as it was takes the shown body's): the end's polygon for
// its circle is then finer than the side's, both within the coarse
// deviation, and the edge between them is torn. BRepMesh takes the edge's
// points from the finer polygon and kept the side as it was, with its
// coarse boundary along the circle; the side is triangulated again now, on
// the end's points, and the faces meet.
void test_kept_face_meets_its_edges() {
  using mitcad::io::MeshOptions;
  const double degree = std::atan(1.0) / 45.0;
  const MeshOptions coarse{0.1, 20.0 * degree, false, 20000, false, false};
  const MeshOptions fine{0.002, 5.0 * degree, false, 20000, false, false};
  const TornCylinder cylinder = cylinder_without_end(coarse);
  const TopoDS_Shape donor = BRepBuilderAPI_Copy(cylinder.shape, false, false).Shape();
  CHECK(mitcad::io::mesh_in_place(donor, fine));
  CHECK(mitcad::io::reuse_triangulations(cylinder.shape, {donor}) == 1);
  CHECK(mitcad::io::has_triangulation(cylinder.shape));
  const std::size_t before = mitcad::io::torn_edges(cylinder.shape);
  CHECK(before == 1);
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(cylinder.shape, coarse, Message_ProgressRange(), &report));
  const std::size_t after = mitcad::io::torn_edges(cylinder.shape);
  std::printf("Kept face beside a finer one: %zu torn edges before the meshing, %zu after; %s\n", before, after,
              report.line().c_str());
  CHECK(after == 0);
  CHECK(report.torn == 1 && report.meshed == 1 && report.kept == 2);
  CHECK(mitcad::io::has_triangulation(cylinder.shape));
  // A meshing again keeps every face: they meet now.
  mitcad::io::MeshReport again;
  CHECK(mitcad::io::mesh_in_place(cylinder.shape, coarse, Message_ProgressRange(), &again));
  CHECK(again.torn == 0 && again.meshed == 0 && again.kept == 3);
  CHECK(mitcad::io::torn_edges(cylinder.shape) == 0);
  // The boundary helpers themselves.
  const std::vector<gp_Pnt> line{gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0), gp_Pnt(2, 0, 0)};
  const std::vector<gp_Pnt> back{gp_Pnt(2, 0, 0), gp_Pnt(1, 0, 0), gp_Pnt(0, 0, 0)};
  const std::vector<gp_Pnt> moved{gp_Pnt(0, 0, 0), gp_Pnt(1, 1e-5, 0), gp_Pnt(2, 0, 0)};
  CHECK(mitcad::io::same_boundary(line, line) && mitcad::io::same_boundary(line, back));
  CHECK(!mitcad::io::same_boundary(line, moved));
  CHECK(!mitcad::io::same_boundary(line, {gp_Pnt(0, 0, 0), gp_Pnt(2, 0, 0)}));
  CHECK(!mitcad::io::same_boundary({}, {}));
}

// Stored display meshes given to a shape some of whose faces have their
// own (mitcad#3490: a body sharing faces with one meshed before, giveRemeshed
// and the meshing beside an open's recompute): a face whose stored polygon
// would not meet such a face's along their edge is left without a
// triangulation, and the meshing that follows triangulates it on that
// face's points. One stored from the same meshing as the face beside it
// meets it and is given.
void test_restore_meets_meshed_faces() {
  using mitcad::io::MeshOptions;
  const double degree = std::atan(1.0) / 45.0;
  const MeshOptions coarse{0.1, 20.0 * degree, false, 20000, false, false};
  const MeshOptions fine{0.002, 5.0 * degree, false, 20000, false, false};
  for (const bool bytes : {true, false}) {
    const TornCylinder cylinder = cylinder_without_end(coarse);
    const TopoDS_Shape donor = BRepBuilderAPI_Copy(cylinder.shape, false, false).Shape();
    CHECK(mitcad::io::mesh_in_place(donor, fine));
    const std::size_t given = bytes ? mitcad::io::restore_triangulations(cylinder.shape,
                                                                         mitcad::io::triangulation_bytes(donor))
                                    : mitcad::io::restore_triangulations(cylinder.shape,
                                                                         *mitcad::io::capture_triangulations(donor));
    CHECK(given == 0);
    CHECK(!mitcad::io::has_triangulation(cylinder.shape));
    CHECK(mitcad::io::torn_edges(cylinder.shape) == 0);
    mitcad::io::MeshReport report;
    CHECK(mitcad::io::mesh_in_place(cylinder.shape, coarse, Message_ProgressRange(), &report));
    std::printf("Restore beside a coarser face (%s): %zu faces given; %s\n", bytes ? "bytes" : "capture", given,
                report.line().c_str());
    CHECK(report.meshed == 1 && report.kept == 2 && report.torn == 0);
    CHECK(mitcad::io::has_triangulation(cylinder.shape));
    CHECK(mitcad::io::torn_edges(cylinder.shape) == 0);
  }
  // Stored from a meshing like the one the faces beside it have: given.
  const TornCylinder cylinder = cylinder_without_end(coarse);
  const TopoDS_Shape twin = BRepBuilderAPI_Copy(cylinder.shape, false, false).Shape();
  CHECK(mitcad::io::mesh_in_place(twin, coarse));
  CHECK(mitcad::io::restore_triangulations(cylinder.shape, mitcad::io::triangulation_bytes(twin)) == 1);
  CHECK(mitcad::io::has_triangulation(cylinder.shape));
  CHECK(mitcad::io::torn_edges(cylinder.shape) == 0);
}

// A hub revolved from a rectangle with thin fins revolved beside it and
// joined round it (mitcad#3490, the shape of cloud report #1190's design:
// Revolve, Revolve joined, Circular Pattern joined), meshed as the view
// meshes a command's result: the body with its first fin meshed and shown,
// then the body with every fin given that body's triangulations of the
// faces the pattern left as they were and meshed in place. Its faces meet
// along every edge, the fins' roots included, as a fresh meshing's do.
void test_joined_fins_meet_base() {
  using mitcad::io::MeshOptions;
  const double degree = std::atan(1.0) / 45.0;
  MeshOptions view{0.01, 12.0 * degree, false, 20000, true, true};
  view.size_deviation = 1e-3;
  view.size_deviation_max = 0.5;
  view.interior_angle = 15.0 * degree;
  view.hold_face_triangles = true;
  view.small_circle_segments = 12;
  const gp_Ax1 axis(gp_Pnt(0, 0, 0), gp::DZ());
  const auto revolved = [&axis](double inner, double outer, double low, double high, double angle) {
    BRepBuilderAPI_MakePolygon profile(gp_Pnt(inner, 0, low), gp_Pnt(outer, 0, low), gp_Pnt(outer, 0, high),
                                       gp_Pnt(inner, 0, high), true);
    return BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(), axis, angle).Shape();
  };
  const TopoDS_Shape hub = revolved(5.0, 20.0, 0.0, 10.0, 8.0 * std::atan(1.0));
  const TopoDS_Shape fin = revolved(20.0, 45.0, 2.0, 8.0, 4.0 * degree);
  BRepAlgoAPI_Fuse first(hub, fin);
  CHECK(first.IsDone());
  if (!first.IsDone()) {
    return;
  }
  const TopoDS_Shape before = first.Shape();
  CHECK(mitcad::io::mesh_in_place(before, view));
  CHECK(mitcad::io::torn_edges(before) == 0);
  TopoDS_Shape joined = before;
  for (int i = 1; i < 6; ++i) {
    gp_Trsf turn;
    turn.SetRotation(axis, i * 60.0 * degree);
    BRepAlgoAPI_Fuse next(joined, BRepBuilderAPI_Transform(fin, turn, true).Shape());
    CHECK(next.IsDone());
    if (!next.IsDone()) {
      return;
    }
    joined = next.Shape();
  }
  CHECK(count(joined, TopAbs_SOLID) == 1);
  const std::size_t reused = mitcad::io::reuse_triangulations(joined, {before});
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(joined, view, Message_ProgressRange(), &report));
  const std::size_t torn = mitcad::io::torn_edges(joined);
  std::printf("Fins joined round a hub: %zu faces reused, %zu torn edges after the meshing; %s\n", reused, torn,
              report.line().c_str());
  CHECK(mitcad::io::has_triangulation(joined));
  CHECK(torn == 0);
  const TopoDS_Shape fresh = BRepBuilderAPI_Copy(joined, false, false).Shape();
  CHECK(mitcad::io::mesh_in_place(fresh, view));
  CHECK(mitcad::io::has_triangulation(fresh));
  CHECK(mitcad::io::torn_edges(fresh) == 0);
}

// The cases by group (mitcad#2845): each ctest geometry.io.<group> runs one
// group in a process of its own, so that no single test holds the memory of
// every format's cases (the whole file needed about 4 GB at its peak; the
// building-scale meshings are groups of their own). Without a group every
// case runs, in this order; a group runs its cases in the same order.
struct IoCase {
  const char* group;
  void (*run)(const std::string& dir);
};

const IoCase kIoCases[] = {
    {"step", [](const std::string& dir) { test_step(dir); }},
    {"step", [](const std::string& dir) { test_step_units(dir); }},
    {"step", [](const std::string&) { test_step_multi_solid_part(); }},
    {"step", [](const std::string& dir) { test_step_name_code_pages(dir); }},
    {"step", [](const std::string& dir) { test_step_null_face_bound(dir); }},
    {"step", [](const std::string& dir) { test_step_assembly_structure(dir); }},
    {"step", [](const std::string& dir) { test_step_tree(dir); }},
    {"iges", [](const std::string& dir) { test_iges(dir); }},
    {"mesh", [](const std::string&) { test_triangulate_keeps_original(); }},
    {"building_scale_sphere", [](const std::string& dir) { test_building_scale_sphere(dir); }},
    {"mesh", [](const std::string&) { test_mesh_all_in_place(); }},
    {"read_stopped", [](const std::string& dir) { test_reads_stopped_in_transfer(dir); }},
    {"mesh", [](const std::string&) { test_mesh_report_and_fast_planes(); }},
    {"mesh_reuse", [](const std::string&) { test_reuse_triangulations(); }},
    {"mesh_reuse", [](const std::string&) { test_reuse_moved_face(); }},
    {"mesh_reuse", [](const std::string&) { test_reuse_join_on_end(); }},
    {"mesh_reuse", [](const std::string&) { test_display_mesh_bytes(); }},
    {"mesh_compare", [](const std::string&) { test_compare_meshing(); }},
    {"mesh", [](const std::string&) { test_deviation_held(); }},
    {"mesh", [](const std::string&) { test_checked_planes(); }},
    {"mesh_stopped",
     [](const std::string&) {
       test_abandoned_face();
       test_abandon_seconds();
     }},
    {"mesh_stopped", [](const std::string&) { test_throwing_face(); }},
    {"mesh", [](const std::string&) { test_nearly_cocircular_planes(); }},
    {"mesh", [](const std::string&) { test_face_checker_wire_boxes(); }},
    {"mesh", [](const std::string&) { test_rectangular_planes(); }},
    {"building_scale_round_faces", [](const std::string&) { test_building_scale_round_faces(); }},
    {"building_scale_cone_faces", [](const std::string&) { test_building_scale_cone_faces(); }},
    {"building_scale_small_faces", [](const std::string&) { test_building_scale_small_faces(); }},
    {"building_scale_meshed_in_place", [](const std::string&) { test_building_scale_meshed_in_place(); }},
    {"mesh", [](const std::string&) { test_shape_deviation(); }},
    {"mesh_compare", [](const std::string&) { test_small_circles(); }},
    {"mesh_reuse", [](const std::string&) { test_held_face_triangles(); }},
    {"stl", [](const std::string& dir) { test_stl(dir); }},
    {"stl", [](const std::string& dir) { test_indexed_mesh(dir); }},
    {"stl", [](const std::string& dir) { test_face_meshes(dir); }},
    {"mesh", [](const std::string&) { test_close_wires(); }},
    {"mesh", [](const std::string&) { test_untriangulated_face_named(); }},
    {"obj", [](const std::string& dir) { test_obj(dir); }},
    {"placements", [](const std::string& dir) { test_placements(dir); }},
    {"placements", [](const std::string& dir) { test_dispatch(dir); }},
    {"face_colors", [](const std::string& dir) { test_face_colors(dir); }},
    {"step", [](const std::string& dir) { test_step_tree_design_bodies(dir); }},
    {"step", [](const std::string& dir) { test_step_tree_design_sheets(dir); }},
    {"mesh", [](const std::string&) { test_close_edges_of_one_wire(); }},
    {"mesh_stopped", [](const std::string&) { test_overdue_face(); }},
    {"mesh_reuse", [](const std::string&) { test_kept_face_meets_its_edges(); }},
    {"mesh_reuse", [](const std::string&) { test_restore_meets_meshed_faces(); }},
    {"mesh_reuse", [](const std::string&) { test_joined_fins_meet_base(); }},
    {"step", [](const std::string&) { test_step_name_recoding(); }},
    {"step", [](const std::string& dir) { test_step_name_central_european(dir); }},
    {"mesh", [](const std::string&) { test_edges_apart(); }},
    {"mesh", [](const std::string&) { test_close_edges_of_many_pieces(); }},
    {"mesh", [](const std::string&) { test_failed_cone_by_other_algorithm(); }},
    {"mesh", [](const std::string&) { test_failed_cone_coarser_in_the_view(); }},
    {"mesh", [](const std::string&) { test_pinched_tube_held(); }},
};

} // namespace

// Usage: test_geometry_base geometry_io [<directory for the test files> [<group>]]
MITCAD_BUNDLED_TEST_ARGS(geometry_io) {
  const std::string dir =
      argc > 1 ? argv[1]
               : (std::filesystem::temp_directory_path() / "mitcad-test-geometry-io").string();
  const std::string group = argc > 2 ? argv[2] : "";
  bool known = group.empty();
  for (const IoCase& one : kIoCases) {
    known = known || group == one.group;
  }
  if (!known) {
    std::fprintf(stderr, "no case of the group '%s'; the groups:", group.c_str());
    std::string listed;
    for (const IoCase& one : kIoCases) {
      if (listed.find(std::string(" ") + one.group + " ") == std::string::npos) {
        listed += std::string(" ") + one.group + " ";
        std::fprintf(stderr, " %s", one.group);
      }
    }
    std::fprintf(stderr, "\n");
    return 2;
  }
  std::filesystem::create_directories(dir);
  mitcad::io::silence_occt_messages();
  try {
    for (const IoCase& one : kIoCases) {
      if (group.empty() || group == one.group) {
        one.run(dir);
      }
    }
  } catch (const std::exception& error) {
    std::fprintf(stderr, "unexpected exception: %s\n", error.what());
    return 1;
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  if (group.empty()) {
    std::printf("all geometry io tests passed\n");
  } else {
    std::printf("geometry io tests of the group %s passed\n", group.c_str());
  }
  return 0;
}
