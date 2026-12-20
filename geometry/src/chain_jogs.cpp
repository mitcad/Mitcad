// SPDX-License-Identifier: MIT
// A jog where a tangent chain breaks, found for the dressups to build on the
// body without it (mitcad#5169; chain_jogs.hpp).
#include "chain_jogs.hpp"

#include <cstddef>
#include <cstdio>
#include <optional>
#include <string>

#include <BRepAdaptor_Curve.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "narrow_faces.hpp"

namespace mitcad::geometry::detail {

namespace {

using VertexEdges = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The edge's unit tangent at the vertex, pointing away from the edge; none
// for an edge closed on the vertex or without a direction there.
std::optional<gp_Vec> away_from(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  const TopoDS_Vertex first = TopExp::FirstVertex(edge);
  const TopoDS_Vertex last = TopExp::LastVertex(edge);
  if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
    return std::nullopt;
  }
  const bool at_first = first.IsSame(vertex);
  if (!at_first && !last.IsSame(vertex)) {
    return std::nullopt;
  }
  // (The curve's own parameters: its forward vertex is at the first.)
  const BRepAdaptor_Curve curve(edge);
  gp_Pnt point;
  gp_Vec d;
  curve.D1(at_first ? curve.FirstParameter() : curve.LastParameter(), point, d);
  if (d.Magnitude() <= gp::Resolution()) {
    return std::nullopt;
  }
  d.Normalize();
  return at_first ? d.Reversed() : d;
}

// The face's first name, or its index, for the trace.
std::string face_label(const Shape& body, int face) {
  const auto& names = body.face_names(face);
  return names.empty() ? "face " + std::to_string(face) : names.front();
}

// With MITCAD_DRESSUP_TRACE, a line about the short edge `m`: whether it is
// a jog, and why not (mitcad#5169: the reporter's model was not rounded
// over its jog, and nothing said why).
void trace_jog(const Shape& body, int m, const std::string& what) {
  if (!chamfer_trace_on()) {
    return;
  }
  const gp_Pnt p = BRep_Tool::Pnt(TopExp::FirstVertex(body.edge(m)));
  char at[96];
  std::snprintf(at, sizeof at, "(%.4f, %.4f, %.4f)", p.X(), p.Y(), p.Z());
  trace_line("chain jogs: the short edge " + body.edge_name(m) + " at " + at + ": " + what);
}

} // namespace

ShapeMap chain_jog_faces(const Shape& body, const std::vector<int>& chain, const std::vector<char>& runs_on) {
  ShapeMap jogs;
  const EdgeContinuations continuations(body);
  const EdgeFaces edge_faces(body);
  VertexEdges edges_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  const auto set_of = [&](int edge) {
    return edge >= 0 && static_cast<std::size_t>(edge) < chain.size() ? chain[static_cast<std::size_t>(edge)] : -1;
  };
  const auto runs = [&](int set) {
    return set >= 0 && static_cast<std::size_t>(set) < runs_on.size() && runs_on[static_cast<std::size_t>(set)] != 0;
  };
  for (int m = 0; m < body.edge_count(); ++m) {
    try {
      OCC_CATCH_SIGNALS
      const TopoDS_Edge& jog = body.edge(m);
      if (BRep_Tool::Degenerated(jog)) {
        continue;
      }
      const TopoDS_Vertex ends[2] = {TopExp::FirstVertex(jog), TopExp::LastVertex(jog)};
      if (ends[0].IsNull() || ends[1].IsNull() || ends[0].IsSame(ends[1]) ||
          BRep_Tool::Pnt(ends[0]).Distance(BRep_Tool::Pnt(ends[1])) > kChainJog) {
        continue;
      }
      if (!(GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(jog)) <= kChainJog)) {
        continue;
      }
      const std::vector<int> beside = edge_faces.at(m);
      if (beside.size() != 2) {
        trace_jog(body, m, "on " + std::to_string(beside.size()) + " faces, not two");
        continue;
      }
      // (Why neither face beside it is a jog's band, for the trace.)
      std::string why;
      bool taken = false;
      for (std::size_t k = 0; k < 2; ++k) {
        const int band = beside[k];
        const int across = beside[1 - k];
        const std::string as_band = "with " + face_label(body, band) + " as the band: ";
        if (jogs.Contains(body.face(band))) {
          taken = true;
          continue;
        }
        if (!band_width(body.face(band), kChainJog)) {
          why += as_band + "wider than the jog; ";
          continue;
        }
        // At each end, the one sharp edge along the other face, off the
        // band.
        int along[2] = {-1, -1};
        bool one_each = true;
        for (std::size_t i = 0; i < 2 && one_each; ++i) {
          const int index = edges_of.FindIndex(ends[i]);
          if (index == 0) {
            one_each = false;
            break;
          }
          for (const TopoDS_Shape& shape : edges_of(index)) {
            const int o = body.edge_index(shape);
            if (o < 0 || o == m || BRep_Tool::Degenerated(TopoDS::Edge(shape)) || !continuations.sharp(o)) {
              continue;
            }
            const std::vector<int> faces = edge_faces.at(o);
            bool on_across = false;
            bool on_band = false;
            for (const int f : faces) {
              on_across = on_across || f == across;
              on_band = on_band || f == band;
            }
            if (!on_across || on_band) {
              continue;
            }
            if (along[i] >= 0 && along[i] != o) {
              one_each = false;
              break;
            }
            along[i] = o;
          }
          one_each = one_each && along[i] >= 0;
        }
        if (!one_each || along[0] == along[1]) {
          why += as_band + (along[0] >= 0 && along[0] == along[1] ? "one sharp edge at both ends; "
                                                                  : "not one sharp edge along the other face at each end; ");
          continue;
        }
        // One of them in a chain, the other in the same set's chain or, where
        // that set runs on along tangent chains, in none.
        const int sets[2] = {set_of(along[0]), set_of(along[1])};
        const int set = sets[0] >= 0 ? sets[0] : sets[1];
        if (set < 0) {
          why += as_band + "neither edge beside it in a chain; ";
          continue;
        }
        const int other = sets[0] >= 0 ? sets[1] : sets[0];
        if (other != set && !(other < 0 && runs(set))) {
          why += as_band + "the edges beside it in the chains of sets " + std::to_string(set) + " and " +
                 std::to_string(other) + "; ";
          continue;
        }
        // The two continue each other's direction across the jog.
        const std::optional<gp_Vec> first = away_from(body.edge(along[0]), ends[0]);
        const std::optional<gp_Vec> second = away_from(body.edge(along[1]), ends[1]);
        if (!first || !second || first->Angle(second->Reversed()) > kTangentChainAngle) {
          why += as_band + (first && second ? "the edges beside it turn by " +
                                                  std::to_string(first->Angle(second->Reversed())) + " rad; "
                                            : "no direction of an edge beside it at the jog; ");
          continue;
        }
        jogs.Add(body.face(band));
        taken = true;
        trace_jog(body, m, "a jog, " + face_label(body, band) + " taken out");
      }
      if (!taken && !why.empty()) {
        trace_jog(body, m, "no jog: " + why);
      }
    } catch (const Standard_Failure& failure) {
      const char* text = failure.what();
      trace_jog(body, m, std::string("no jog: the geometry kernel failed (") + (text ? text : "") + ")");
      continue;
    }
  }
  return jogs;
}

} // namespace mitcad::geometry::detail
