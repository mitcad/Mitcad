// SPDX-License-Identifier: MIT
#include "bridge/exchange.hpp"

#include <cmath>
#include <cstddef>
#include <memory>
#include <new>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/brep_import.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/io/exchange.hpp"
#include "mitcad_bridge/brep_import.h"
#include "mitcad_bridge/kernel/exchange.h"

namespace mitcad::bridge {
namespace {

// The children of compounds, nested ones flattened: the bodies of a BRep
// file that holds several.
void collect_bodies(const TopoDS_Shape& shape, std::vector<TopoDS_Shape>& out) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    out.push_back(shape);
    return;
  }
  for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
    collect_bodies(it.Value(), out);
  }
}

std::vector<io::Body> read_bodies(const std::string& path, double unit_mm) {
  const auto format = io::format_of(path);
  if (!format) {
    throw std::runtime_error("unknown file type: " + path +
                             " (Mitcad imports .step, .stp, .iges, .igs, .brep, .stl and .obj)");
  }
  switch (*format) {
  case io::Format::Stl:
    return {io::read_stl(path, io::StlReadOptions{unit_mm})};
  case io::Format::Obj:
    return io::read_obj(path, io::ObjReadOptions{unit_mm});
  case io::Format::Brep: {
    std::vector<io::Body> bodies;
    for (io::Body& file : io::read_file(path)) {
      std::vector<TopoDS_Shape> shapes;
      collect_bodies(file.shape, shapes);
      for (TopoDS_Shape& shape : shapes) {
        bodies.push_back({file.name, std::move(shape), file.color, {}, {}});
      }
    }
    return bodies;
  }
  case io::Format::Step:
  case io::Format::Iges: {
    // The transfer stops when the command's monitor is cancelled
    // (mitcad#2032), as read_step_structure's.
    geometry::CancelRange stop;
    return io::read_file(path, stop.range());
  }
  }
  return {};
}

io::LengthUnit length_unit(LengthUnit unit) {
  switch (unit) {
  case LengthUnit::Centimeter:
    return io::LengthUnit::Centimeter;
  case LengthUnit::Meter:
    return io::LengthUnit::Meter;
  case LengthUnit::Inch:
    return io::LengthUnit::Inch;
  case LengthUnit::Foot:
    return io::LengthUnit::Foot;
  default:
    return io::LengthUnit::Millimeter;
  }
}

// The neutral B-rep model of a body of an .f3d file in the builder's form.
brep::Body to_body(const f3d::BrepBodyData& d) {
  brep::Body b;
  b.ints.assign(d.ints.begin(), d.ints.end());
  b.reals.assign(d.reals.begin(), d.reals.end());
  for (const auto& g : d.curves) {
    b.curves.push_back({g.kind, g.int_offset, g.int_count, g.real_offset, g.real_count});
  }
  for (const auto& g : d.surfaces) {
    b.surfaces.push_back({g.kind, g.int_offset, g.int_count, g.real_offset, g.real_count});
  }
  b.vertices.assign(d.vertices.begin(), d.vertices.end());
  for (const auto& e : d.edges) {
    b.edges.push_back({e.curve, e.v0, e.v1, e.t0, e.t1, e.tolerance});
  }
  for (const auto& f : d.faces) {
    b.faces.push_back(
        {f.surface, f.reversed, f.double_sided, f.first_loop, f.loop_count, f.first_point_loop, f.point_loop_count});
  }
  b.point_loops.assign(d.point_loops.begin(), d.point_loops.end());
  for (const auto& l : d.loops) {
    b.loops.push_back({l.first_coedge, l.coedge_count});
  }
  for (const auto& c : d.coedges) {
    b.coedges.push_back({c.edge, c.forward});
  }
  for (const auto& s : d.shells) {
    b.shells.push_back({s.lump, s.first_face, s.face_count, s.closed});
  }
  b.shell_faces.assign(d.shell_faces.begin(), d.shell_faces.end());
  b.lump_count = d.lump_count;
  b.transform.assign(d.transform.begin(), d.transform.end());
  return b;
}

} // namespace

std::shared_ptr<geometry::Shape> import_brep(rust::Str feature, rust::Slice<const std::uint8_t> data,
                                             std::uint32_t first_face) {
  const TopoDS_Shape shape =
      geometry::read_brep_data(reinterpret_cast<const char*>(data.data()), data.size());
  return geometry::import_body(shape, std::string(feature), static_cast<int>(first_face));
}

std::size_t face_count(const geometry::Shape& shape) {
  return static_cast<std::size_t>(shape.face_count());
}

rust::Vec<std::uint8_t> brep_data(const geometry::Shape& shape) {
  const std::string data = geometry::brep_data(shape.occt());
  rust::Vec<std::uint8_t> out;
  out.reserve(data.size());
  for (const char c : data) {
    out.push_back(static_cast<std::uint8_t>(c));
  }
  return out;
}

std::shared_ptr<geometry::Shape> adopt_body(rust::Str feature, const geometry::Shape& shape,
                                            std::uint32_t first_face) {
  return geometry::adopt_body(shape, std::string(feature), static_cast<int>(first_face));
}

std::shared_ptr<geometry::Shape> compound(const ShapeList& shapes) {
  std::vector<const geometry::Shape*> items;
  for (const auto& shape : shapes.items()) {
    items.push_back(shape.get());
  }
  return geometry::compound(items);
}

BodyKind body_kind(const geometry::Shape& shape) {
  switch (geometry::body_kind(shape.occt())) {
  case geometry::BodyKind::Solid:
    return BodyKind::Solid;
  case geometry::BodyKind::Sheet:
    return BodyKind::Sheet;
  case geometry::BodyKind::Mesh:
    return BodyKind::Mesh;
  case geometry::BodyKind::Empty:
    break;
  }
  return BodyKind::Empty;
}

rust::Vec<BodyInfo> read_file(rust::Str path, double unit_mm, ShapeList& shapes) {
  rust::Vec<BodyInfo> infos;
  for (io::Body& body : read_bodies(std::string(path), unit_mm)) {
    BodyInfo info;
    info.name = rust::String(body.name);
    info.has_color = body.color.has_value();
    // Colours pass through float and colour space conversions in files;
    // 1e-6 is far below what a display shows.
    const auto round = [](double c) { return std::round(c * 1e6) / 1e6; };
    if (body.color) {
      info.color = {round(body.color->r), round(body.color->g), round(body.color->b)};
    }
    for (const io::FaceColor& face : body.face_colors) {
      FaceColor out;
      out.face = face.face;
      out.color = {round(face.color.r), round(face.color.g), round(face.color.b)};
      info.face_colors.push_back(out);
    }
    infos.push_back(std::move(info));
    shapes.push(std::make_shared<geometry::Shape>(std::move(body.shape)));
  }
  return infos;
}

void write_file(rust::Str path_text, const ShapeList& shapes, rust::Slice<const BodyInfo> infos,
                const ExportSettings& settings) {
  const std::string path(path_text);
  if (shapes.size() != infos.size()) {
    throw std::invalid_argument("write_file: one body info per shape is needed");
  }
  std::vector<io::Body> bodies;
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    io::Body body;
    body.name = std::string(infos[i].name);
    body.shape = shapes.at(i)->occt();
    if (infos[i].has_color) {
      body.color = io::Color{infos[i].color[0], infos[i].color[1], infos[i].color[2]};
    }
    for (const FaceColor& face : infos[i].face_colors) {
      body.face_colors.push_back(io::FaceColor{face.face, io::Color{face.color[0], face.color[1], face.color[2]}});
    }
    for (const BodyPlacement& from : infos[i].placements) {
      io::Placement placement;
      for (std::size_t r = 0; r < 3; ++r) {
        for (std::size_t c = 0; c < 3; ++c) {
          placement.rotation[r][c] = from.rotation[3 * r + c];
        }
        placement.translation[r] = from.translation[r];
      }
      placement.name = std::string(from.name);
      body.placements.push_back(std::move(placement));
    }
    bodies.push_back(std::move(body));
  }
  io::MeshOptions mesh;
  mesh.linear_deflection = settings.deviation;
  mesh.angular_deflection = settings.angle;
  mesh.face_triangles = static_cast<std::size_t>(settings.face_triangles);
  const io::LengthUnit unit = length_unit(settings.unit);
  switch (settings.format) {
  case ExportFormat::Step:
    io::write_step(path, bodies,
                   io::StepWriteOptions{settings.ap242 ? io::StepSchema::AP242 : io::StepSchema::AP214, unit});
    return;
  case ExportFormat::Iges:
    io::write_iges(path, bodies, io::IgesWriteOptions{unit, true});
    return;
  case ExportFormat::Stl: {
    std::vector<TopoDS_Shape> meshes;
    for (const io::Body& body : io::placed_bodies(bodies)) {
      meshes.push_back(body.shape);
    }
    io::write_stl(path, meshes,
                  io::StlWriteOptions{settings.ascii ? io::StlFormat::Ascii : io::StlFormat::Binary, mesh});
    return;
  }
  case ExportFormat::Obj:
    io::write_obj(path, bodies, io::ObjWriteOptions{mesh, unit});
    return;
  case ExportFormat::Brep:
    io::write_brep(path, bodies);
    return;
  }
  throw std::invalid_argument("write_file: unknown format");
}

rust::Vec<F3dBody> f3d_bodies(rust::Str path, bool history, bool owners, ShapeList& shapes) {
  const rust::Vec<f3d::BrepBodyData> bodies = f3d::f3d_read_bodies(path);
  rust::Vec<F3dBody> out;
  for (const f3d::BrepBodyData& data : bodies) {
    if ((data.history && !history) || (!data.top_level && !owners)) {
      continue;
    }
    F3dBody body = build_brep_body(data, shapes);
    // What the converter could not read too (mitcad#3358), after the
    // builder's messages.
    for (const rust::String& issue : data.issues) {
      body.messages.push_back(rust::String("not read: " + std::string(issue)));
    }
    out.push_back(std::move(body));
  }
  return out;
}

F3dBody build_brep_body(const f3d::BrepBodyData& data, ShapeList& shapes) {
  return build_brep_body_walked(data, nullptr, shapes);
}

std::shared_ptr<BodyWalks> body_walks() {
  auto walks = std::make_shared<BodyWalks>();
  walks->faces = brep::walked_faces();
  return walks;
}

F3dBody build_brep_body_walked(const f3d::BrepBodyData& data, const std::shared_ptr<BodyWalks>& walks,
                               ShapeList& shapes) {
  F3dBody body;
  body.document = data.document;
  body.blob = data.blob;
  body.record = data.record;
  body.history = data.history;
  body.top_level = data.top_level;
  // The report's box is not kept here (mitcad#5286: OCCT's optimal box of
  // every face, costly on exact offset faces): the model boxes the body
  // itself when it needs to.
  brep::BuildOptions options;
  options.box = false;
  if (walks) {
    options.walked = walks->faces;
  }
  const brep::BuildResult result = brep::build_body(to_body(data), options);
  const brep::BuildReport& r = result.report;
  body.built = r.built && !result.shape.IsNull();
  body.solid = r.solid;
  body.valid = r.valid;
  body.volume = r.volume;
  body.area = r.area;
  body.faces = r.faces;
  body.issues = static_cast<std::uint32_t>(data.issues.size() + data.skipped_faces +
                                           static_cast<std::size_t>(r.curves_failed + r.surfaces_failed +
                                                                    r.edges_failed + r.faces_failed));
  body.error = rust::String(r.error);
  for (const std::string& message : r.messages) {
    body.messages.push_back(rust::String(message));
  }
  body.raw_volume = r.raw_volume;
  for (const auto& [name, seconds] : r.steps) {
    body.step_names.push_back(rust::String(name));
    body.step_seconds.push_back(seconds);
  }
  body.build_steps = rust::String(r.build_steps);
  std::shared_ptr<geometry::Shape> shape;
  if (body.built) {
    shape = std::make_shared<geometry::Shape>(result.shape);
    // The build measured the solid body as geometry::mass_properties does:
    // kept with it, so that the import's comparisons and the model do not
    // integrate its faces again (mitcad#4882).
    if (r.has_centre) {
      shape->set_measured({r.volume, r.area, r.centre[0], r.centre[1], r.centre[2]});
    }
  }
  shapes.push(shape);
  return body;
}

bool shape_is_valid(const geometry::Shape& shape) {
  if (shape.occt().IsNull()) {
    return false;
  }
  // The checker catches an allocation that fails and calls the sub-shape
  // invalid (mitcad#132): that is no answer. (On OCCT's thread pool, whose
  // jobs count as this thread's, mitcad#181.)
  const std::size_t failed = geometry::failed_allocations_in_thread();
  const bool valid = BRepCheck_Analyzer(shape.occt(), true, true).IsValid();
  if (geometry::failed_allocations_in_thread() != failed) {
    geometry::note_failed_allocation();
    throw std::bad_alloc();
  }
  return valid;
}

namespace {

// A check status as a stable key (snake case, as the model's words for it
// look it up); empty for no error.
const char* status_key(BRepCheck_Status status) {
  switch (status) {
  case BRepCheck_NoError:
    return "";
  case BRepCheck_InvalidPointOnCurve:
    return "invalid_point_on_curve";
  case BRepCheck_InvalidPointOnCurveOnSurface:
    return "invalid_point_on_curve_on_surface";
  case BRepCheck_InvalidPointOnSurface:
    return "invalid_point_on_surface";
  case BRepCheck_No3DCurve:
    return "no_3d_curve";
  case BRepCheck_Multiple3DCurve:
    return "multiple_3d_curve";
  case BRepCheck_Invalid3DCurve:
    return "invalid_3d_curve";
  case BRepCheck_NoCurveOnSurface:
    return "no_curve_on_surface";
  case BRepCheck_InvalidCurveOnSurface:
    return "invalid_curve_on_surface";
  case BRepCheck_InvalidCurveOnClosedSurface:
    return "invalid_curve_on_closed_surface";
  case BRepCheck_InvalidSameRangeFlag:
    return "invalid_same_range_flag";
  case BRepCheck_InvalidSameParameterFlag:
    return "invalid_same_parameter_flag";
  case BRepCheck_InvalidDegeneratedFlag:
    return "invalid_degenerated_flag";
  case BRepCheck_FreeEdge:
    return "free_edge";
  case BRepCheck_InvalidMultiConnexity:
    return "invalid_multi_connexity";
  case BRepCheck_InvalidRange:
    return "invalid_range";
  case BRepCheck_EmptyWire:
    return "empty_wire";
  case BRepCheck_RedundantEdge:
    return "redundant_edge";
  case BRepCheck_SelfIntersectingWire:
    return "self_intersecting_wire";
  case BRepCheck_NoSurface:
    return "no_surface";
  case BRepCheck_InvalidWire:
    return "invalid_wire";
  case BRepCheck_RedundantWire:
    return "redundant_wire";
  case BRepCheck_IntersectingWires:
    return "intersecting_wires";
  case BRepCheck_InvalidImbricationOfWires:
    return "invalid_imbrication_of_wires";
  case BRepCheck_EmptyShell:
    return "empty_shell";
  case BRepCheck_RedundantFace:
    return "redundant_face";
  case BRepCheck_InvalidImbricationOfShells:
    return "invalid_imbrication_of_shells";
  case BRepCheck_UnorientableShape:
    return "unorientable_shape";
  case BRepCheck_NotClosed:
    return "not_closed";
  case BRepCheck_NotConnected:
    return "not_connected";
  case BRepCheck_SubshapeNotInShape:
    return "subshape_not_in_shape";
  case BRepCheck_BadOrientation:
    return "bad_orientation";
  case BRepCheck_BadOrientationOfSubshape:
    return "bad_orientation_of_subshape";
  case BRepCheck_InvalidPolygonOnTriangulation:
    return "invalid_polygon_on_triangulation";
  case BRepCheck_InvalidToleranceValue:
    return "invalid_tolerance_value";
  case BRepCheck_EnclosedRegion:
    return "enclosed_region";
  case BRepCheck_CheckFail:
    return "check_fail";
  default:
    return "unknown";
  }
}

} // namespace

rust::Vec<rust::String> shape_validity_problems(const geometry::Shape& shape) {
  rust::Vec<rust::String> out;
  if (shape.occt().IsNull()) {
    out.push_back(rust::String("shape no_shape"));
    return out;
  }
  // As shape_is_valid: an allocation that fails in the checker is no
  // answer (mitcad#132).
  const std::size_t failed = geometry::failed_allocations_in_thread();
  const BRepCheck_Analyzer analyzer(shape.occt(), true, true);
  const bool valid = analyzer.IsValid();
  if (geometry::failed_allocations_in_thread() != failed) {
    geometry::note_failed_allocation();
    throw std::bad_alloc();
  }
  if (valid) {
    return out;
  }
  std::set<std::string> found;
  const auto add = [&found](const char* kind, const NCollection_List<BRepCheck_Status>& statuses) {
    for (const BRepCheck_Status status : statuses) {
      const std::string key = status_key(status);
      if (!key.empty()) {
        found.insert(std::string(kind) + " " + key);
      }
    }
  };
  const std::pair<TopAbs_ShapeEnum, const char*> kinds[] = {{TopAbs_VERTEX, "vertex"}, {TopAbs_EDGE, "edge"},
                                                            {TopAbs_WIRE, "wire"},     {TopAbs_FACE, "face"},
                                                            {TopAbs_SHELL, "shell"},   {TopAbs_SOLID, "solid"}};
  for (const auto& [type, kind] : kinds) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
    TopExp::MapShapes(shape.occt(), type, map);
    for (int i = 1; i <= map.Extent(); ++i) {
      const Handle(BRepCheck_Result)& result = analyzer.Result(map(i));
      if (result.IsNull()) {
        continue;
      }
      add(kind, result->Status());
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        add(kind, result->StatusOnShape());
      }
    }
  }
  for (const std::string& key : found) {
    out.push_back(rust::String(key));
  }
  if (out.empty()) {
    // Invalid without a status on any sub-shape.
    out.push_back(rust::String("shape check_fail"));
  }
  return out;
}

void catch_occt_crashes() { geometry::catch_occt_crashes(); }

std::shared_ptr<geometry::Shape> f3d_build_body(const f3d::BrepBodyData& data) {
  // The importer measures the bodies itself: no report measures.
  brep::BuildOptions options;
  options.measure = false;
  // Healing a large body takes minutes: its progress is the import's
  // (its watchdog, mitcad#82).
  options.progress = [] { f3d_build_progress(); };
  const brep::BuildResult result = brep::build_body(to_body(data), options);
  if (result.report.out_of_memory) {
    // (mitcad#132: the import is low on memory.)
    throw std::runtime_error("building a body of the file: out of memory");
  }
  if (!result.report.built || result.shape.IsNull()) {
    return nullptr;
  }
  auto shape = std::make_shared<geometry::Shape>(result.shape);
  // (Checked when it was healed: operations on it check only what they
  // change, geometry::detail::is_valid_where_changed.)
  if (result.report.valid) {
    shape->set_checked_valid(true);
  }
  return shape;
}

std::unique_ptr<F3dBases> f3d_bases() { return std::make_unique<F3dBases>(); }

void f3d_bases_add(F3dBases& bases, const std::shared_ptr<F3dBuilt>& built) {
  if (built && built->healed) {
    bases.bases.push_back(built->healed);
  }
}

std::shared_ptr<F3dBuilt> f3d_build_body_from(const f3d::BrepBodyData& data, const F3dBases& bases, bool keep) {
  brep::BuildOptions options;
  options.measure = false;
  options.progress = [] { f3d_build_progress(); };
  options.stopped = [] { return f3d_build_stopped(); };
  options.keep = keep;
  options.bases = bases.bases;
  const brep::BuildResult result = brep::build_body(to_body(data), options);
  if (result.report.out_of_memory) {
    throw std::runtime_error("building a body of the file: out of memory");
  }
  auto built = std::make_shared<F3dBuilt>();
  for (const std::string& message : result.report.messages) {
    // (And the faces made on vertex blends stored without their surface,
    // mitcad#3992.)
    if (message.rfind("healed as a whole", 0) == 0 || message.rfind("kept ", 0) == 0 ||
        message.rfind("taken in ", 0) == 0 || message.find("vertex blend") != std::string::npos) {
      built->note += (built->note.empty() ? "" : ", ") + message;
    }
  }
  if (result.report.built && !result.report.solid) {
    built->note += std::string(built->note.empty() ? "" : ", ") + "not a solid (" +
                   std::to_string(result.report.faces_failed) + " faces not built)";
  }
  if (result.report.built && !result.shape.IsNull()) {
    built->shape = std::make_shared<geometry::Shape>(result.shape);
    if (result.report.valid) {
      built->shape->set_checked_valid(true);
    }
    built->healed = result.healed;
    built->reused = static_cast<std::uint32_t>(result.report.reused_faces);
  }
  return built;
}

std::shared_ptr<geometry::Shape> f3d_built_shape(const F3dBuilt& built) { return built.shape; }

std::uint32_t f3d_built_reused(const F3dBuilt& built) { return built.reused; }

bool f3d_built_kept(const F3dBuilt& built) { return built.healed != nullptr; }

rust::String f3d_built_note(const F3dBuilt& built) { return rust::String(built.note); }

std::shared_ptr<geometry::Shape> f3d_read_body(rust::Slice<const std::uint8_t> data) {
  try {
    return std::make_shared<geometry::Shape>(
        geometry::read_brep_data(reinterpret_cast<const char*>(data.data()), data.size()));
  } catch (const std::exception&) {
    return nullptr;
  }
}

} // namespace mitcad::bridge
