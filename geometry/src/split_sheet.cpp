// SPDX-License-Identifier: MIT
// Split Body of a surface body (mitcad#8127): the same cutter and the same
// split as a solid's (split.cpp), its pieces the groups of faces the tool
// leaves joined instead of the result's solids.

#include "mitcad/geometry/split.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <memory>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "moved_seams.hpp"
#include "surface_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

using Faces = NCollection_List<TopoDS_Shape>;

double along(const TopoDS_Shape& sheet, const gp_Dir& normal) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(sheet, props);
  return std::round(gp_Vec(props.CentreOfMass().XYZ()).Dot(gp_Vec(normal)) * 1.0e6);
}

std::vector<ShapePtr> split_once(const Shape& body, const Tool& tool, bool extend) {
  const detail::Cutter cutter = detail::make_cutter(tool, detail::box_of(body.occt()), extend);
  BRepAlgoAPI_Splitter splitter;
  Faces arguments;
  arguments.Append(body.occt());
  splitter.SetArguments(arguments);
  splitter.SetTools(detail::tool_list(cutter.parts));
  splitter.SetNonDestructive(true);
  detail::build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors()) {
    throw std::runtime_error("the body could not be split");
  }
  detail::FaceNamer namer(splitter.Shape());
  namer.carry(splitter, body);
  namer.finish();
  const ShapePtr all = namer.shape();
  const std::vector<std::vector<TopoDS_Shape>> groups =
      detail::divided_sheets(splitter, body.occt(), all->occt(), cutter.faces);
  if (groups.empty()) {
    throw std::invalid_argument("the splitting tool does not divide the body");
  }
  std::vector<ShapePtr> pieces;
  std::vector<TopoDS_Shape> shapes;
  for (const std::vector<TopoDS_Shape>& group : groups) {
    const detail::OwnSheet sheet = detail::own_sheet(*all, group);
    auto piece = std::make_shared<Shape>(sheet.shape, sheet.faces);
    piece->set_open_edge_names(sheet.open_edges);
    detail::require_valid(piece->occt(), "the split");
    shapes.push_back(piece->occt());
    pieces.push_back(std::move(piece));
  }
  std::vector<std::size_t> order = detail::piece_order(shapes);
  if (cutter.normal) {
    std::vector<double> places;
    for (const TopoDS_Shape& shape : shapes) {
      places.push_back(along(shape, *cutter.normal));
    }
    std::stable_sort(order.begin(), order.end(), [&](std::size_t a, std::size_t b) { return places[a] < places[b]; });
  }
  std::vector<ShapePtr> result;
  for (const std::size_t i : order) {
    result.push_back(pieces[i]);
  }
  return result;
}

} // namespace

std::vector<ShapePtr> split_sheet(const Shape& body, const Tool& tool, bool extend) {
  detail::require_surfaces(body.occt(), "split body");
  if (TopExp_Explorer(body.occt(), TopAbs_SOLID).More()) {
    throw std::invalid_argument("split body: the body is a solid, not a surface body");
  }
  return detail::run("split body", [&] {
    // A face across its surface's seam line cut by one on the same surface,
    // as in Trim Surface (mitcad#5417, moved_seams.hpp).
    return detail::with_patches_turned_on_failure(
        [&] { return split_once(body, tool, extend); },
        [&]() -> std::optional<std::vector<ShapePtr>> {
          const ShapePtr turned = detail::patches_turned_off_seams(body);
          std::optional<Tool> again;
          if (tool.shape) {
            if (ShapePtr shape = detail::patches_turned_off_seams(*tool.shape)) {
              again = tool;
              again->shape = std::move(shape);
            }
          }
          if (!turned && !again) {
            return std::nullopt;
          }
          return split_once(turned ? *turned : body, again ? *again : tool, extend);
        });
  });
}

} // namespace mitcad::geometry
