// SPDX-License-Identifier: MIT
#include "OpeningEdges.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <memory>
#include <string>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include <QJsonArray>

#include "mitcad/geometry/surfaces.hpp"

namespace mitcad {
namespace {

// The body's openings, worked out once and kept with it (mitcad#8048); null
// when they cannot be found.
std::shared_ptr<const geometry::OpenBoundaryIndex> openingsOf(const geometry::Shape& body) {
  try {
    return geometry::open_boundary_index(body);
  } catch (const std::exception&) {
    return nullptr;
  }
}

} // namespace

std::optional<QJsonObject> openingOfEdge(const geometry::Shape& body, int edge) {
  if (edge < 0 || edge >= body.edge_count()) {
    return std::nullopt;
  }
  // Only an edge of one face (not a seam) can be free: the loops are looked
  // for only then.
  const std::array<int, 2> faces = body.edge_faces(edge);
  if (faces[0] < 0 || faces[1] >= 0) {
    return std::nullopt;
  }
  const std::shared_ptr<const geometry::OpenBoundaryIndex> openings = openingsOf(body);
  const int at = openings ? openings->of_edge[static_cast<std::size_t>(edge)] : -1;
  if (at < 0) {
    return std::nullopt;
  }
  const geometry::OpenBoundaryEdges& boundary = openings->boundaries[static_cast<std::size_t>(at)];
  if (boundary.faces.empty()) {
    return std::nullopt;
  }
  QJsonArray names;
  for (const std::string& face : boundary.faces) {
    names.append(QString::fromStdString(face));
  }
  QJsonObject opening{{QStringLiteral("faces"), names}};
  // The model's default index is 0, left out as it writes it.
  if (const int index = openings->among_same_faces[static_cast<std::size_t>(at)]; index > 0) {
    opening.insert(QStringLiteral("index"), index);
  }
  return opening;
}

std::vector<int> openingEdges(const geometry::Shape& body, const QJsonObject& opening) {
  geometry::NameList faces;
  for (const QJsonValue& face : opening.value(QStringLiteral("faces")).toArray()) {
    faces.push_back(face.toString().toStdString());
  }
  std::sort(faces.begin(), faces.end());
  faces.erase(std::unique(faces.begin(), faces.end()), faces.end());
  if (faces.empty()) {
    return {};
  }
  const std::shared_ptr<const geometry::OpenBoundaryIndex> openings = openingsOf(body);
  if (!openings) {
    return {};
  }
  const int index = opening.value(QStringLiteral("index")).toInt(0);
  for (std::size_t i = 0; i < openings->boundaries.size(); ++i) {
    if (openings->among_same_faces[i] == index && openings->boundaries[i].faces == faces) {
      return openings->boundaries[i].edges;
    }
  }
  return {};
}

std::array<double, 3> edgeMiddle(const geometry::Shape& body, int edge) {
  const BRepAdaptor_Curve curve(body.edge(edge));
  const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2);
  const auto rounded = [](double v) { return std::round(v * 1.0e6) / 1.0e6 + 0.0; }; // no -0
  return {rounded(middle.X()), rounded(middle.Y()), rounded(middle.Z())};
}

std::optional<int> freeEdgeAt(const geometry::Shape& body, const QJsonObject& opening,
                              const std::array<double, 3>& at) {
  std::optional<int> nearest;
  double distance = 0.0;
  const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(gp_Pnt(at[0], at[1], at[2])).Vertex();
  for (const int e : openingEdges(body, opening)) {
    BRepExtrema_DistShapeShape measure(point, body.edge(e));
    if (measure.IsDone() && (!nearest || measure.Value() < distance)) {
      nearest = e;
      distance = measure.Value();
    }
  }
  return nearest;
}

} // namespace mitcad
