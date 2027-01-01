// SPDX-License-Identifier: MIT
// The view's meshes of a revolved base whose outer rim has a 1 mm round
// (mitcad#8056, MitCad Cloud report #2755): the reporter saw an open band
// round the base after the Fillet, and the log named one body "with faces
// that could not be meshed (not drawn)" in the preview, in its refinement and
// after Recompute All.
//
// The reporter's design is read from the report's archive (`cloud-2755/` under
// MITCAD_MITCAD_REPORTED, unpacked by rim-round-reported-test.cmake with the
// design it links beside it). Its last feature, F58, is that Fillet. As the
// window runs them:
//
//   1. the design opened, its link read, everything meshed;
//   2. F58 deleted (the body before it: the three earlier fillets);
//   3. the same Fillet previewed (the interactive tier, then refined),
//      committed, then Recompute All;
//   4. saved and opened again.
//
// Each time every face of every shown body has triangles, no body is counted
// incomplete, and the base is one valid closed solid; the Fillet's faces curve
// by 1 mm; the parameters (the link's among them) and the earlier fillets stay
// as they were.
//
// On a failure it says which face has no triangles: its names, its surface,
// its wires' edges and their polygons as the mesher cuts them, the mesher's
// status of the face after each of its phases, and which of the view's options
// or algorithms meshes it. The body and the face are left in the test's folder
// as .brep.
//
//   test_app_view rim_round_reported <design> <folder>
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepMesh_Context.hxx>
#include <BRepMesh_MeshAlgoFactory.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IMeshData_Curve.hxx>
#include <IMeshData_Edge.hxx>
#include <IMeshData_Face.hxx>
#include <IMeshData_Model.hxx>
#include <IMeshData_PCurve.hxx>
#include <IMeshData_Status.hxx>
#include <IMeshData_Wire.hxx>
#include <Message_ProgressRange.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "framework/DisplayMeshes.hpp"
#include "framework/Json.hpp"
#include "framework/ModelWorker.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/io/mesh.hpp"
#include "view/ViewTessellation.hpp"
#include "bundled_test.hpp"

namespace {

using mitcad::DisplayShapes;
using mitcad::Document;
using mitcad::compactJson;
using mitcad::parseObject;
using mitcad::rustStr;
using ShapePtr = std::shared_ptr<mitcad::geometry::Shape>;

int failures = 0;
QString folder;
bool described = false; // one failure is described in full

const QString kRound = QStringLiteral("F58"); // the reported Fillet
const char* const kBase = "F2.b0"; // the revolved base
constexpr double kRadius = 1.0;

void expect(bool condition, const std::string& state, const std::string& what) {
  if (!condition) {
    std::fprintf(stderr, "rim_round_reported: %s: check failed: %s\n", state.c_str(), what.c_str());
    ++failures;
  }
}

QJsonObject run(Document& document, const QJsonObject& command) {
  return parseObject(document.command(rustStr(compactJson(command))));
}

QJsonObject query(const Document& document, const QJsonObject& request) {
  return parseObject(document.query(rustStr(compactJson(request))));
}

bool bare(const TopoDS_Shape& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& mesh = BRep_Tool::Triangulation(TopoDS::Face(face), location);
  return mesh.IsNull() || mesh->NbTriangles() == 0;
}

std::vector<int> bareFaces(const mitcad::geometry::Shape& body) {
  std::vector<int> found;
  for (int f = 0; f < body.face_count(); ++f) {
    if (bare(body.face(f))) {
      found.push_back(f);
    }
  }
  return found;
}

std::string namesOf(const mitcad::geometry::Shape& body, int face) {
  std::string out;
  for (const std::string& name : body.face_names(face)) {
    out += (out.empty() ? "" : " | ") + name;
  }
  return out.empty() ? "(unnamed)" : out;
}

// ---- What a failure prints ----

// The mesher's status flags by name.
std::string statusOf(int flags) {
  static const std::pair<int, const char*> kNames[] = {{IMeshData_OpenWire, "open wire"},
                                                       {IMeshData_SelfIntersectingWire, "self-intersecting wire"},
                                                       {IMeshData_Failure, "failure"},
                                                       {IMeshData_ReMesh, "remesh"},
                                                       {IMeshData_UnorientedWire, "unoriented wire"},
                                                       {IMeshData_TooFewPoints, "too few points"},
                                                       {IMeshData_Outdated, "outdated"},
                                                       {IMeshData_Reused, "reused"},
                                                       {IMeshData_UserBreak, "user break"}};
  std::string out;
  for (const auto& [flag, name] : kNames) {
    if ((flags & flag) != 0) {
      out += (out.empty() ? "" : ", ") + std::string(name);
    }
  }
  return out.empty() ? "ok" : out;
}

// One line of the description that a failed run is reported with: of a test's
// log only lines with "check failed" are quoted, at most ten of them and 300
// characters of each (tools/testrun, failure_lines). Not counted as a failure.
void quote(const std::string& what) {
  std::fprintf(stderr, "rim_round_reported: check failed, %s\n", what.c_str());
}

// A face's surface, its range and the edges of its wires.
void describeFace(const mitcad::geometry::Shape& body, int index) {
  const TopoDS_Face& face = body.face(index);
  const BRepAdaptor_Surface surface(face, false);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  std::printf("face %d %s: %s, u %.9g to %.9g, v %.9g to %.9g, tolerance %.3g%s\n", index,
              namesOf(body, index).c_str(), mitcad::io::surface_name(surface.GetType()), u0, u1, v0, v1,
              BRep_Tool::Tolerance(face), face.Orientation() == TopAbs_REVERSED ? ", reversed" : "");
  if (surface.GetType() == GeomAbs_Torus) {
    std::printf("  torus of %.9g and %.9g mm\n", surface.Torus().MajorRadius(), surface.Torus().MinorRadius());
  } else if (surface.GetType() == GeomAbs_Cylinder) {
    std::printf("  cylinder of %.9g mm\n", surface.Cylinder().Radius());
  } else if (surface.GetType() == GeomAbs_Cone) {
    std::printf("  cone of %.9g mm, half angle %.9g\n", surface.Cone().RefRadius(), surface.Cone().SemiAngle());
  }
  quote(QString::asprintf("face %d of %d: %s, u %.7g to %.7g, v %.7g to %.7g, tolerance %.2g%s, ", index,
                          body.face_count(), mitcad::io::surface_name(surface.GetType()), u0, u1, v0, v1,
                          BRep_Tool::Tolerance(face), face.Orientation() == TopAbs_REVERSED ? ", reversed" : "")
            .toStdString() +
        namesOf(body, index));
  int room = 4; // quoted lines for its edges
  const auto quoteEdges = [&room](const std::string& edges) {
    if (room-- > 0) {
      quote(edges);
    }
  };
  int wire = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next(), ++wire) {
    std::string line; // its edges for quote(), several to a line
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const int at = body.edge_index(edge);
      const bool point = BRep_Tool::Degenerated(edge);
      gp_Pnt2d first;
      gp_Pnt2d last;
      BRep_Tool::UVPoints(edge, face, first, last);
      double length = 0.0;
      std::string across = "itself";
      if (!point) {
        length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge));
      }
      if (at >= 0) {
        for (const int other : body.edge_faces(at)) {
          if (other >= 0 && other != index) {
            across = "face " + std::to_string(other) + " " + namesOf(body, other);
          }
        }
      }
      std::printf("  wire %d edge %d%s%s%s: length %.9g, tolerance %.3g, (%.12g %.12g) to (%.12g %.12g), across: %s\n",
                  wire, at, point ? " (a point)" : "", BRep_Tool::IsClosed(edge, face) ? " (seam)" : "",
                  edge.Orientation() == TopAbs_REVERSED ? " (reversed)" : "", length, BRep_Tool::Tolerance(edge),
                  first.X(), first.Y(), last.X(), last.Y(), across.c_str());
      const std::string part =
          QString::asprintf(" e%d%s%s %.6g t%.2g (%.7g %.7g)>(%.7g %.7g);", at,
                            edge.Orientation() == TopAbs_REVERSED ? "r" : "",
                            point ? " point" : (BRep_Tool::IsClosed(edge, face) ? " seam" : ""), length,
                            BRep_Tool::Tolerance(edge), first.X(), first.Y(), last.X(), last.Y())
              .toStdString();
      if (line.size() + part.size() > 230) {
        quoteEdges(line);
        line.clear();
      }
      if (line.empty()) {
        line = "face " + std::to_string(index) + " wire " + std::to_string(wire) + ":";
      }
      line += part;
    }
    if (!line.empty()) {
      quoteEdges(line);
    }
  }
}

// The widest gap in a wire's polygon as the mesher has it, in the face's
// parameters: between the nearest ends of an edge and of the next one.
struct WireGap {
  double width = 0.0;
  int edge = -1; // the edge before it, by its place in the wire
};

WireGap widestGap(const IMeshData::IFaceHandle& face, const IMeshData::IWireHandle& wire) {
  const auto polygonOf = [&](int e) -> const IMeshData::IPCurveHandle& {
    return wire->GetEdge(e)->GetPCurve(face.get(), wire->GetEdgeOrientation(e));
  };
  WireGap widest;
  for (int e = 0; e < wire->EdgesNb(); ++e) {
    const IMeshData::IPCurveHandle& one = polygonOf(e);
    const IMeshData::IPCurveHandle& next = polygonOf((e + 1) % wire->EdgesNb());
    if (one->ParametersNb() == 0 || next->ParametersNb() == 0) {
      continue;
    }
    double width = -1.0;
    for (const int a : {0, one->ParametersNb() - 1}) {
      for (const int b : {0, next->ParametersNb() - 1}) {
        const double apart = one->GetPoint(a).Distance(next->GetPoint(b));
        width = width < 0.0 ? apart : std::min(width, apart);
      }
    }
    if (widest.edge < 0 || width > widest.width) {
      widest = {width, e};
    }
  }
  return widest;
}

// OCCT's mesher run a phase at a time on a copy of the body with the view's
// deviation and angles: the status of the bare faces after each, and their
// edges' polygons as the healed model has them. `summary` gets the statuses
// and each wire's widest gap, for quote().
void describePhases(const TopoDS_Shape& body, const std::vector<int>& faces, std::string& summary) {
  const mitcad::io::MeshOptions options = mitcad::viewMeshOptions();
  const occ::handle<BRepMesh_Context> context = new BRepMesh_Context();
  context->SetShape(body);
  IMeshTools_Parameters& parameters = context->ChangeParameters();
  parameters.Deflection = mitcad::io::shape_deviation(body, options);
  parameters.DeflectionInterior = parameters.Deflection;
  parameters.Angle = options.angular_deflection;
  parameters.AngleInterior = options.interior_angle;
  parameters.MinSize = 0.1 * parameters.Deflection;
  parameters.InParallel = false;
  std::printf("the mesher by its phases, at %.4g mm:\n", parameters.Deflection);
  // The mesher counts its faces in an order of its own: the body's face `f` by
  // its shape; -1 when the model has none.
  const mitcad::geometry::Shape numbered(body);
  const auto placeOf = [&](int f) {
    const occ::handle<IMeshData_Model>& model = context->GetModel();
    for (int m = 0; !model.IsNull() && m < model->FacesNb(); ++m) {
      if (model->GetFace(m)->GetFace().IsPartner(numbered.face(f))) {
        return m;
      }
    }
    return -1;
  };
  const auto say = [&](const char* phase, bool done) {
    const occ::handle<IMeshData_Model>& model = context->GetModel();
    std::printf("  %s: %s", phase, done ? "done" : "not done");
    for (const int f : faces) {
      if (const int place = placeOf(f); place >= 0) {
        const std::string status = statusOf(model->GetFace(place)->GetStatusMask());
        std::printf("; face %d %s", f, status.c_str());
        summary += std::string(" ") + phase + (done ? "" : " (not done)") + ": face " + std::to_string(f) + " " +
                   status + ";";
      }
    }
    std::printf("\n");
  };
  say("model", context->BuildModel());
  say("edges", context->DiscretizeEdges());
  say("healed", context->HealModel());
  const occ::handle<IMeshData_Model>& model = context->GetModel();
  for (const int f : faces) {
    const int place = placeOf(f);
    if (place < 0) {
      continue;
    }
    const IMeshData::IFaceHandle& face = model->GetFace(place);
    std::printf("  face %d: deviation %.4g\n", f, face->GetDeflection());
    for (int w = 0; w < face->WiresNb(); ++w) {
      const IMeshData::IWireHandle& wire = face->GetWire(w);
      std::printf("    wire %d: %s\n", w, statusOf(wire->GetStatusMask()).c_str());
      const WireGap gap = widestGap(face, wire);
      summary += QString::asprintf(" wire %d %s, widest gap %.3g after its edge %d of %d;", w,
                                   statusOf(wire->GetStatusMask()).c_str(), gap.width, gap.edge, wire->EdgesNb())
                     .toStdString();
      for (int e = 0; e < wire->EdgesNb(); ++e) {
        const IMeshData::IEdgePtr& edge = wire->GetEdge(e);
        const IMeshData::IPCurveHandle& polygon = edge->GetPCurve(face.get(), wire->GetEdgeOrientation(e));
        const int points = polygon->ParametersNb();
        std::printf("      edge %d: %s, deviation %.4g, %d points:", e, statusOf(edge->GetStatusMask()).c_str(),
                    edge->GetDeflection(), points);
        for (int p = 0; p < points; ++p) {
          if (p == 6 && points > 12) {
            std::printf(" ...");
            p = points - 6;
          }
          std::printf(" (%.12g %.12g)", polygon->GetPoint(p).X(), polygon->GetPoint(p).Y());
        }
        std::printf("\n");
      }
    }
  }
  say("checked", context->PreProcessModel());
  say("faces", context->DiscretizeFaces(Message_ProgressRange()));
}

// Which faces of the body stay bare with `options`; whether none does.
bool describeTry(const mitcad::geometry::Shape& body, const char* what, const mitcad::io::MeshOptions& options) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(body.occt(), true, false).Shape();
  std::string outcome;
  try {
    mitcad::io::mesh_in_place(copy, options);
  } catch (const std::exception& failure) {
    outcome = std::string(", ") + failure.what();
  }
  std::string left;
  const mitcad::geometry::Shape meshed(copy);
  for (const int f : bareFaces(meshed)) {
    left += " " + std::to_string(f);
  }
  std::printf("  %s: %s%s\n", what, left.empty() ? "every face" : ("without face" + left).c_str(), outcome.c_str());
  return left.empty() && outcome.empty();
}

void describe(const mitcad::geometry::Shape& body, const std::vector<int>& faces, const std::string& state) {
  if (described) {
    return;
  }
  described = true;
  std::printf("---- %s: %zu of %d faces without triangles ----\n", state.c_str(), faces.size(), body.face_count());
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(body.occt(), true, false).Shape();
  const std::string path = QDir(folder).filePath(QStringLiteral("body.brep")).toStdString();
  BRepTools::Write(copy, path.c_str());
  for (const int f : faces) {
    describeFace(body, f);
    const TopoDS_Shape alone = BRepBuilderAPI_Copy(body.face(f), true, false).Shape();
    const std::string file = QDir(folder).filePath(QStringLiteral("face-%1.brep").arg(f)).toStdString();
    BRepTools::Write(alone, file.c_str());
  }
  std::string summary = "phases:";
  try {
    describePhases(copy, faces, summary);
  } catch (const Standard_Failure& failure) {
    std::printf("  the phases ended: %s\n", failure.what());
    summary += std::string(" ended: ") + failure.what();
  }
  quote(summary);
  std::printf("the body meshed again:\n");
  std::string whole;
  const auto attempt = [&](const char* what, const mitcad::io::MeshOptions& options) {
    if (describeTry(body, what, options)) {
      whole += (whole.empty() ? "" : ", ") + std::string(what);
    }
  };
  const mitcad::io::MeshOptions view = mitcad::viewMeshOptions();
  attempt("as the view does", view);
  attempt("as a preview", mitcad::previewMeshOptions());
  mitcad::io::MeshOptions other = view;
  other.small_circle_segments = 0;
  attempt("small circles not by their size", other);
  other = view;
  other.hold_face_triangles = false;
  attempt("the face bound not held", other);
  other = view;
  other.face_triangles = 0;
  other.hold_face_triangles = false;
  attempt("no face bound", other);
  other = view;
  other.size_deviation = 0.0;
  attempt("at the plain deviation", other);
  mitcad::io::use_face_algorithms_for_tests(new BRepMesh_MeshAlgoFactory());
  attempt("tori by the default insertion", view);
  mitcad::io::use_face_algorithms_for_tests(nullptr);
  for (const auto& [name, refinement] : {std::make_pair("the exports' Low", mitcad::io::Refinement::Low),
                                         std::make_pair("the exports' Medium", mitcad::io::Refinement::Medium),
                                         std::make_pair("the exports' High", mitcad::io::Refinement::High)}) {
    attempt(name, mitcad::io::MeshOptions::from(refinement));
  }
  quote("meshed whole: " + (whole.empty() ? "by none of the options" : whole));
  std::fflush(stdout);
}

// ---- The checks ----

// Every face of every shape has triangles.
void expectWhole(const DisplayShapes& shapes, const std::string& state) {
  expect(!shapes.empty(), state, "a body");
  std::size_t triangles = 0;
  for (const ShapePtr& shape : shapes) {
    if (!shape) {
      expect(false, state, "a shape");
      continue;
    }
    const std::vector<int> left = bareFaces(*shape);
    triangles += mitcad::io::mesh_stats(shape->occt()).triangles;
    expect(left.empty(), state, "triangles on every face (" + std::to_string(left.size()) + " without)");
    if (!left.empty()) {
      describe(*shape, left, state);
    }
  }
  std::printf("%s: %zu bodies, %zu triangles\n", state.c_str(), shapes.size(), triangles);
  std::fflush(stdout);
}

void expectMeshed(const mitcad::DisplayMeshing& meshing, const std::string& state) {
  mitcad::logDisplayMeshing(meshing, QString::fromStdString(state));
  expect(meshing.incomplete == 0 && meshing.unfinished == 0, state, "no incomplete body");
}

// The base is one valid closed solid; its volume.
double expectSolid(const ShapePtr& base, const std::string& state) {
  expect(base != nullptr, state, "the revolved base");
  if (!base) {
    return 0.0;
  }
  int solids = 0;
  for (TopExp_Explorer it(base->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  bool closed = true;
  for (TopExp_Explorer it(base->occt(), TopAbs_SHELL); it.More(); it.Next()) {
    closed = closed && BRep_Tool::IsClosed(it.Current());
  }
  const bool valid = BRepCheck_Analyzer(base->occt()).IsValid();
  const double volume = mitcad::geometry::volume(*base);
  std::printf("%s: the base has %d faces, %.6f mm3, %s, %s\n", state.c_str(), base->face_count(), volume,
              valid ? "valid" : "not valid", closed ? "closed" : "open");
  expect(solids == 1 && closed && valid, state, "the base is one valid closed solid");
  return volume;
}

// The faces `feature` made curve by the radius somewhere round them.
void expectRound(const ShapePtr& base, const QString& feature, const std::string& state) {
  if (!base) {
    return;
  }
  const std::string prefix = feature.toStdString() + ":";
  int made = 0;
  for (int f = 0; f < base->face_count(); ++f) {
    const auto& names = base->face_names(f);
    if (std::none_of(names.begin(), names.end(), [&](const std::string& n) { return n.rfind(prefix, 0) == 0; })) {
      continue;
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(base->face(f), u0, u1, v0, v1);
    // (Port patch 8303: where the ball touches both arcs of the rib's foot short
    // of the vertex between them, a flat piece of the rib's underside is left,
    // less than a hundredth of a square millimetre. It is on the plate's top,
    // faces down and has no radius.)
    const BRepAdaptor_Surface surface(base->face(f));
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      const double up = plane.Axis().Direction().Z() * (plane.Direct() ? 1.0 : -1.0) *
                        (base->face(f).Orientation() == TopAbs_REVERSED ? -1.0 : 1.0);
      expect(up < -0.999999 && std::abs(plane.Location().Z() - 4.0) < 1e-6 && (u1 - u0) * (v1 - v0) < 0.01, state,
             QString::asprintf("a flat face only under the rib: face %d, %.4g by %.4g at height %.7g", f, u1 - u0,
                               v1 - v0, plane.Location().Z())
                 .toStdString());
      continue;
    }
    ++made;
    BRepLProp_SLProps at(surface, 0.5 * (u0 + u1), 0.5 * (v0 + v1), 2, 1e-9);
    const double bend =
        at.IsCurvatureDefined() ? std::max(std::abs(at.MaxCurvature()), std::abs(at.MinCurvature())) : 0.0;
    std::printf("%s: %s, radius %.9g\n", state.c_str(), names.front().c_str(), bend > 0.0 ? 1.0 / bend : 0.0);
    expect(bend > 0.0 && std::abs(1.0 / bend - kRadius) < 1e-4, state,
           QString::asprintf("a round of 1 mm: face %d, %s, has %.9g at (%.7g %.7g)", f,
                             mitcad::io::surface_name(BRepAdaptor_Surface(base->face(f)).GetType()),
                             bend > 0.0 ? 1.0 / bend : 0.0, 0.5 * (u0 + u1), 0.5 * (v0 + v1))
               .toStdString());
  }
  expect(made > 0, state, "the Fillet's faces on the base");
}

// The body the Fillet is made on, for a failed run's log (W-226): its vertices
// with a tolerance over 1e-5 mm, and the faces that have an edge on its outer
// rim (all of its edges 36 mm from the axis on the flat top) with their wires'
// edges. A walk that ends within a vertex's tolerance is taken to end in it.
void describeRim(const mitcad::geometry::Shape& body, const std::string& state) {
  static constexpr double kRim = 36.0; // static: MSVC may refuse them in the lambda uncaptured (C3493)
  static constexpr double kTop = 4.0;
  const auto onRim = [](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y()) - kRim) < 1e-4 && std::abs(p.Z() - kTop) < 1e-4;
  };
  std::printf("%s: largest tolerance: vertex %.4g, edge %.4g, face %.4g\n", state.c_str(),
              BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX), BRep_Tool::MaxTolerance(body.occt(), TopAbs_EDGE),
              BRep_Tool::MaxTolerance(body.occt(), TopAbs_FACE));
  // The vertices wider than 1e-3 mm, wherever they stand, and how far each of
  // their edges ends from them, on its curve and on its faces: what they need.
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      const TopoDS_Vertex& vertex = TopoDS::Vertex(v.Current());
      if (BRep_Tool::Tolerance(vertex) <= 1e-3) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(vertex);
      const double at = BRep_Tool::Parameter(vertex, edge);
      double onFaces = 0.0;
      for (const int f : body.edge_faces(e)) {
        if (f >= 0) {
          onFaces = std::max(onFaces, BRepAdaptor_Curve(edge, body.face(f)).Value(at).Distance(p));
        }
      }
      std::printf("%s: wide vertex (%.9g %.9g %.9g), tolerance %.4g: edge %d %s, tolerance %.3g, ends %.3g from it, "
                  "%.3g on its faces\n",
                  state.c_str(), p.X(), p.Y(), p.Z(), BRep_Tool::Tolerance(vertex), e, body.edge_name(e).c_str(),
                  BRep_Tool::Tolerance(edge), BRepAdaptor_Curve(edge).Value(at).Distance(p), onFaces);
    }
  }
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    bool atRim = false;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (!BRep_Tool::Degenerated(edge)) {
        const BRepAdaptor_Curve curve(edge);
        atRim = atRim || onRim(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())));
      }
    }
    if (!atRim) {
      continue;
    }
    std::printf("%s: at the rim, face %d %s\n", state.c_str(), f, namesOf(body, f).c_str());
    int wire = 0;
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next(), ++wire) {
      for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        const gp_Pnt a = curve.Value(curve.FirstParameter());
        const gp_Pnt b = curve.Value(curve.LastParameter());
        std::printf("  wire %d edge %d %s: (%.9g %.9g %.9g) to (%.9g %.9g %.9g), tolerance %.3g\n", wire,
                    body.edge_index(edge), body.edge_name(body.edge_index(edge)).c_str(), a.X(), a.Y(), a.Z(), b.X(),
                    b.Y(), b.Z(), BRep_Tool::Tolerance(edge));
      }
      for (TopExp_Explorer v(w.Current(), TopAbs_VERTEX); v.More(); v.Next()) {
        const TopoDS_Vertex& vertex = TopoDS::Vertex(v.Current());
        if (BRep_Tool::Tolerance(vertex) > 1e-5) {
          const gp_Pnt p = BRep_Tool::Pnt(vertex);
          std::printf("  wire %d vertex (%.9g %.9g %.9g), tolerance %.4g\n", wire, p.X(), p.Y(), p.Z(),
                      BRep_Tool::Tolerance(vertex));
        }
      }
    }
  }
}

QJsonArray timeline(const Document& document) {
  return query(document, QJsonObject{{"query", "timeline"}}).value(QStringLiteral("features")).toArray();
}

// Every feature ok; the fillets there.
QStringList fillets(const Document& document, const std::string& state) {
  QStringList found;
  for (const QJsonValue& value : timeline(document)) {
    const QJsonObject feature = value.toObject();
    const QString uid = feature.value(QStringLiteral("uid")).toString();
    const QString status = feature.value(QStringLiteral("status")).toString();
    if (status != QStringLiteral("ok")) {
      expect(false, state, uid.toStdString() + " is " + status.toStdString());
    }
    if (feature.value(QStringLiteral("type")).toString() == QStringLiteral("fillet")) {
      found << uid;
    }
  }
  return found;
}

// The parameters by name and value, those a link gives among them; without
// the ones of the Fillet that is made again.
QStringList parameters(const Document& document, const QString& leaveOut) {
  QStringList found;
  const QJsonArray rows =
      mitcad::parseJson(document.query(rustStr(compactJson(QJsonObject{{"query", "parameters"}})))).array();
  for (const QJsonValue& value : rows) {
    const QJsonObject row = value.toObject();
    const QString name = row.value(QStringLiteral("name")).toString();
    if (name != leaveOut) {
      found << name + QStringLiteral(" = ") + QString::number(row.value(QStringLiteral("value")).toDouble(), 'g', 12);
    }
  }
  found.sort();
  return found;
}

// A command as the command job runs it (DocumentSession::command).
QJsonObject command(Document& document, const QJsonObject& request, const std::string& state) {
  mitcad::ModelJob job;
  const DisplayShapes before = mitcad::shownBodyShapes(document);
  QJsonObject answer;
  {
    const mitcad::AttachedJob attached(document, job);
    answer = run(document, request);
  }
  expectMeshed(mitcad::meshForDisplay(mitcad::shownBodyShapes(document), job, mitcad::DisplayTier::Final, before),
               state);
  expectWhole(mitcad::shownBodyShapes(document), state);
  return answer;
}

// The Fillet previewed as the preview job does it, then refined.
void preview(Document& document, const QJsonObject& request) {
  const std::string state = "preview";
  mitcad::ModelJob job;
  QJsonObject report;
  {
    const mitcad::AttachedJob attached(document, job);
    report = parseObject(document.preview(rustStr(compactJson(request))));
  }
  expect(report.value(QStringLiteral("status")).toString() == QStringLiteral("ok"), state, "it is ok");
  const DisplayShapes shapes = mitcad::previewShapes(document, report);
  // Kept to the end, as the window keeps it: a body only knows its stand-in,
  // and it is this that holds it (DisplayMeshing::standIns).
  const mitcad::DisplayMeshing meshing =
      mitcad::meshForDisplay(shapes, job, mitcad::DisplayTier::Interactive, mitcad::previewDonors(document, report),
                             mitcad::DisplayUse::Preview);
  expectMeshed(meshing, state);
  DisplayShapes drawn;
  for (const ShapePtr& shape : shapes) {
    drawn.push_back(mitcad::displayShape(shape));
  }
  expectWhole(drawn, state);
  const DisplayShapes refinable = mitcad::refinableShapes(drawn);
  expect(!refinable.empty(), state, "a body to refine");
  mitcad::ModelJob refine;
  expectMeshed(mitcad::meshForDisplay(refinable, refine, mitcad::DisplayTier::Final,
                                      mitcad::shownBodyShapes(document), mitcad::DisplayUse::Refinement),
               "preview refined");
  expectWhole(refinable, "preview refined");
}

// The design opened with its link read, computed and meshed.
rust::Box<Document> opened(const QString& path, const std::string& state) {
  rust::Box<Document> document = mitcad::load_design(rustStr(path.toUtf8()));
  mitcad::ModelJob job;
  {
    const mitcad::AttachedJob attached(*document, job);
    run(*document, QJsonObject{{"cmd", "update_links"}, {"base", QFileInfo(path).absolutePath()}});
    run(*document, QJsonObject{{"cmd", "recompute"}});
  }
  expectMeshed(mitcad::meshForDisplay(mitcad::shownBodyShapes(*document), job), state);
  expectWhole(mitcad::shownBodyShapes(*document), state);
  return document;
}

void runChecks(const QString& design) {
  rust::Box<Document> document = opened(design, "opened");
  const QStringList roundings = fillets(*document, "opened");
  std::printf("%lld features, fillets %s\n", static_cast<long long>(timeline(*document).size()),
              roundings.join(QStringLiteral(" ")).toUtf8().constData());
  expect(roundings.size() == 4 && roundings.last() == kRound, "opened", "three fillets, then the reported one");
  const double rounded = expectSolid(document->body_shape(kBase), "opened");
  expectRound(document->body_shape(kBase), kRound, "opened");

  const QJsonObject feature = query(*document, QJsonObject{{"query", "feature"}, {"uid", kRound}});
  QJsonObject def = feature.value(QStringLiteral("def")).toObject();
  std::printf("the Fillet: %s\n", compactJson(def).constData());
  const QString size = def.value(QStringLiteral("radius")).toString(); // its parameter
  const QStringList values = parameters(*document, size);
  if (!def.contains(QStringLiteral("type"))) {
    def.insert(QStringLiteral("type"), QStringLiteral("fillet"));
  }
  if (def.contains(QStringLiteral("radius"))) {
    def.insert(QStringLiteral("radius"), kRadius);
  }

  command(*document, QJsonObject{{"cmd", "delete_feature"}, {"uid", kRound}}, "before the Fillet");
  const double sharp = expectSolid(document->body_shape(kBase), "before the Fillet");
  if (const ShapePtr base = document->body_shape(kBase)) {
    describeRim(*base, "before the Fillet");
  }
  expect(sharp > rounded, "before the Fillet", "more material than after it");

  const QJsonObject add{{"cmd", "add_feature"}, {"def", def}};
  preview(*document, add);
  const QString uid = command(*document, add, "committed").value(QStringLiteral("uid")).toString();
  const double made = expectSolid(document->body_shape(kBase), "committed");
  expectRound(document->body_shape(kBase), uid, "committed");
  expect(std::abs(made - rounded) < 1e-6 * rounded, "committed", "the body the design was saved with");

  command(*document, QJsonObject{{"cmd", "recompute"}}, "Recompute All");
  expectSolid(document->body_shape(kBase), "Recompute All");
  expect(fillets(*document, "Recompute All").size() == 4, "Recompute All", "the three earlier fillets and this one");

  const QString saved = QFileInfo(design).absoluteDir().filePath(QStringLiteral("rim-round-saved.mitcad"));
  document->save_design(rustStr(saved.toUtf8()), "auto");
  rust::Box<Document> again = opened(saved, "reopened");
  const double reopened = expectSolid(again->body_shape(kBase), "reopened");
  expect(std::abs(reopened - rounded) < 1e-6 * rounded, "reopened", "the same body");
  expect(fillets(*again, "reopened").size() == 4, "reopened", "the three earlier fillets and this one");
  const QJsonObject kept = query(*again, QJsonObject{{"query", "feature"}, {"uid", uid}});
  const QString own = kept.value(QStringLiteral("def")).toObject().value(QStringLiteral("radius")).toString();
  const QStringList now = parameters(*again, own);
  expect(now == values, "reopened",
         "the parameters as they were: " + values.join(QStringLiteral("; ")).toStdString() + " / now " +
             now.join(QStringLiteral("; ")).toStdString());
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(rim_round_reported) {
  QCoreApplication app(argc, argv);
  if (argc < 3) {
    std::fprintf(stderr, "rim_round_reported <design> <folder>\n");
    return 2;
  }
  folder = QString::fromLocal8Bit(argv[2]);
  QDir().mkpath(folder);
  try {
    runChecks(QString::fromLocal8Bit(argv[1]));
  } catch (const std::exception& e) {
    std::fprintf(stderr, "rim_round_reported: refused: %s\n", e.what());
    ++failures;
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("rim round reported: all checks passed\n");
  return 0;
}
