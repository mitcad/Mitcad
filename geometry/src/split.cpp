// SPDX-License-Identifier: MIT
#include "mitcad/geometry/split.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepFeat_SplitShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "split_pieces.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// The role key a cut face is named with: the tool face's name, a sketch
// segment, or none for a plane.
std::string split_name(const std::string& feature, const std::string& key) {
  return face_name(feature, "split", key);
}

double along(const TopoDS_Shape& solid, const gp_Dir& normal) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props);
  return std::round(gp_Vec(props.CentreOfMass().XYZ()).Dot(gp_Vec(normal)) * 1.0e6);
}

// Whether the import's trace is asked for (MITCAD_IMPORT_TRACE).
bool import_traced() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_IMPORT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_IMPORT_TRACE") != nullptr;
#endif
  }();
  return on;
}

// Where a slow split of a body spends its time (mitcad#5920: a bearing's
// cage cut in two by a plane took 11 s, and nothing said in which step): with
// the import's trace, one line on standard error for a split of a second or
// more, however it ended: the kernel's steps that took longest
// (detail::StepWatch) and the seconds the cutter before them (made to the
// body's box), the pieces' names and their check took.
class SplitTrace {
public:
  SplitTrace() : m_last(std::chrono::steady_clock::now()) {}

  // The cutter is made: the kernel's split starts.
  void prepared() {
    m_prepared = lap();
    if (import_traced()) {
      // (Only the last line, StepWatch::finish's, is kept.)
      m_steps.emplace([this](const std::string& line) { m_kernel = line; }, 0.25, 0);
    }
  }
  SplitTrace(const SplitTrace&) = delete;
  SplitTrace& operator=(const SplitTrace&) = delete;

  ~SplitTrace() {
    if (!m_steps) {
      return;
    }
    const double rest = lap();
    if (m_prepared + m_built + m_named + rest >= 1.0) {
      std::fprintf(stderr,
                   "split body trace: the kernel's split: %s; the cutter made before it in %.3f s, the pieces named "
                   "in %.3f s, the rest %.3f s\n",
                   m_kernel.empty() ? "stopped" : m_kernel.c_str(), m_prepared, m_named, rest);
      std::fflush(stderr);
    }
  }

  detail::StepWatch* steps() { return m_steps ? &*m_steps : nullptr; }

  // The kernel's split returned.
  void built(bool done) {
    m_built = lap();
    if (m_steps) {
      m_steps->finish(done ? "built" : "not done");
    }
  }
  // The pieces have their faces' names: what follows checks them.
  void named() { m_named = lap(); }

private:
  double lap() noexcept {
    const auto now = std::chrono::steady_clock::now();
    const double seconds = std::chrono::duration<double>(now - m_last).count();
    m_last = now;
    return seconds;
  }

  std::chrono::steady_clock::time_point m_last;
  double m_prepared = 0.0;
  double m_built = 0.0;
  double m_named = 0.0;
  std::string m_kernel;
  std::optional<detail::StepWatch> m_steps;
};

} // namespace

std::vector<ShapePtr> split_body(const std::string& feature, const Shape& body, const Tool& tool,
                                 bool extend) {
  detail::require_surfaces(body.occt(), "split body");
  return detail::run("split body", [&] {
    SplitTrace trace;
    const detail::Cutter cutter = detail::make_cutter(tool, detail::box_of(body.occt()), extend);
    BRepAlgoAPI_Splitter splitter;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(body.occt());
    // The cutter's parts as tools of their own: crossing open curves of
    // one sketch each cut (mitcad#4456).
    splitter.SetArguments(arguments);
    splitter.SetTools(detail::tool_list(cutter.parts));
    splitter.SetNonDestructive(true);
    trace.prepared();
    detail::interruptible([&](const Message_ProgressRange& range) { splitter.Build(range); }, nullptr,
                          trace.steps());
    trace.built(splitter.IsDone() && !splitter.HasErrors());
    if (!splitter.IsDone() || splitter.HasErrors()) {
      throw std::runtime_error("the body could not be split");
    }
    detail::FaceNamer namer(splitter.Shape());
    namer.carry(splitter, body);
    for (std::size_t i = 0; i < cutter.faces.size(); ++i) {
      const std::string name = split_name(feature, cutter.keys[i]);
      for (const TopoDS_Shape& image : splitter.Modified(cutter.faces[i])) {
        if (image.ShapeType() == TopAbs_FACE && !namer.named(image)) {
          namer.add(image, name);
        }
      }
      if (namer.contains(cutter.faces[i]) && !namer.named(cutter.faces[i])) {
        namer.add(cutter.faces[i], name);
      }
    }
    namer.finish();
    std::vector<detail::FaceNamer::Piece> pieces = namer.pieces();
    trace.named();
    if (pieces.size() < 2) {
      throw std::invalid_argument("the splitting tool does not divide the body");
    }
    if (cutter.normal) {
      std::stable_sort(pieces.begin(), pieces.end(), [&](const auto& a, const auto& b) {
        return along(a.shape->occt(), *cutter.normal) < along(b.shape->occt(), *cutter.normal);
      });
    }
    std::vector<ShapePtr> result;
    for (const detail::FaceNamer::Piece& piece : pieces) {
      detail::require_valid(piece.shape->occt(), "the split");
      result.push_back(piece.shape);
    }
    return result;
  });
}

ShapePtr split_faces(const std::string& feature, const Shape& body,
                     const std::vector<std::string>& faces, const Tool& tool, bool extend) {
  (void)feature;
  detail::require_surfaces(body.occt(), "split faces");
  const std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to split");
  return detail::run("split faces", [&] {
    const detail::Cutter cutter = detail::make_cutter(tool, detail::box_of(body.occt()), extend);
    // The cutter's parts as tools of their own (mitcad#4456): crossing
    // open curves of one sketch meet in a vertex on the face, so that both
    // cuts split it.
    BRepAlgoAPI_Section section;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(body.occt());
    section.SetArguments(arguments);
    section.SetTools(detail::tool_list(cutter.parts));
    section.ComputePCurveOn1(true);
    section.Approximation(true);
    // Destructive, it gave the body's edges p-curves on their planes in
    // place: the body is a cached result (T0e, input_check.hpp).
    section.SetNonDestructive(true);
    detail::build(section);
    if (!section.IsDone() || section.HasErrors()) {
      throw std::runtime_error("the faces could not be intersected with the tool");
    }
    BRepFeat_SplitShape splitter(body.occt());
    std::set<int> crossed;
    // The cuts made, for the pieces joined across a seam below.
    BRep_Builder builder;
    TopoDS_Compound cuts;
    builder.MakeCompound(cuts);
    for (TopExp_Explorer it(section.Shape(), TopAbs_EDGE); it.More(); it.Next()) {
      TopoDS_Shape face;
      if (!section.HasAncestorFaceOn1(it.Current(), face)) {
        continue;
      }
      const int index = body.face_index(face);
      if (std::find(chosen.begin(), chosen.end(), index) == chosen.end()) {
        continue;
      }
      splitter.Add(TopoDS::Edge(it.Current()), TopoDS::Face(body.face(index)));
      builder.Add(cuts, it.Current());
      crossed.insert(index);
    }
    for (int f : chosen) {
      if (crossed.count(f) == 0) {
        const std::string name = detail::primary_name(body, f);
        throw std::invalid_argument(
            face_error(name, "the tool does not cross one of the faces to split", "the tool does not cross face " + name));
      }
    }
    detail::build(splitter);
    if (!splitter.IsDone()) {
      throw std::runtime_error("the faces could not be split");
    }
    for (int f : chosen) {
      if (splitter.Modified(body.face(f)).Extent() < 2) {
        const std::string name = detail::primary_name(body, f);
        throw std::invalid_argument(
            face_error(name, "the tool does not split one of the faces", "the tool does not split face " + name));
      }
    }
    // A region of the tool across a face's seam is one face (mitcad#1853).
    return detail::named_split(splitter.Shape(), splitter, body, chosen, cuts);
  });
}

ShapePtr extended_tool(const Tool& tool, const gp_Pnt& low, const gp_Pnt& high, bool extend) {
  if (!(low.X() < high.X() && low.Y() < high.Y() && low.Z() < high.Z())) {
    throw std::invalid_argument("extended tool: the box is empty");
  }
  return detail::run("extended tool", [&] {
    Bnd_Box box;
    box.Update(low.X(), low.Y(), low.Z(), high.X(), high.Y(), high.Z());
    // The same cutter the split makes around its body's box.
    const detail::Cutter cutter = detail::make_cutter(tool, box, extend);
    const TopoDS_Shape clip = BRepPrimAPI_MakeBox(low, high).Shape();
    BRepAlgoAPI_Common common;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(cutter.shape);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(clip);
    common.SetArguments(arguments);
    common.SetTools(tools);
    common.SetNonDestructive(true);
    detail::build(common);
    if (!common.IsDone() || common.HasErrors()) {
      throw std::runtime_error("the tool could not be clipped to the bodies' box");
    }
    if (!TopExp_Explorer(common.Shape(), TopAbs_FACE).More()) {
      throw std::invalid_argument("the tool does not reach the bodies");
    }
    return std::make_shared<Shape>(common.Shape());
  });
}

} // namespace mitcad::geometry
