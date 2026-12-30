// SPDX-License-Identifier: MIT
#include "mitcad/geometry/tangent_chain.hpp"

#include <algorithm>
#include <cstddef>
#include <string>
#include <utility>

#include <BRepFilletAPI_MakeFillet.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>

#include "face_select.hpp"
#include "util.hpp"

namespace mitcad::geometry {

// Both run as the library's operations (util.hpp's run): the application
// asks for them on its UI thread as the pointer hovers (mitcad#1429), where
// on Windows a crash inside OCCT becomes an exception only in an operation
// (guard.cpp), as the edges' own checks (face_select.cpp, OCC_CATCH_SIGNALS)
// expect on every platform. A crash is then the query's error, and the
// hover shows the item alone.

std::vector<std::vector<int>> edge_tangent_chains(const Shape& body) {
  return detail::run("tangent chains", [&] {
    // The dressups' own rule (detail::follow_tangent_chains), grown from
    // each edge not in a chain yet: the rule is symmetric (two edges meet
    // end to end in the same direction or not), so a chain grown from any
    // of its sharp edges is the same.
    const detail::EdgeContinuations continuations(body);
    std::vector<char> seen(static_cast<std::size_t>(body.edge_count()), 0);
    std::vector<std::vector<int>> chains;
    for (int e = 0; e < body.edge_count(); ++e) {
      if (seen[static_cast<std::size_t>(e)] != 0) {
        continue;
      }
      seen[static_cast<std::size_t>(e)] = 1;
      std::vector<int> chain{e};
      // The edge's own continuations first: most edges have none, and then
      // whether the edge is sharp is never asked.
      const std::vector<int> first = continuations.next(e);
      if (first.empty() || !continuations.sharp(e)) {
        continue;
      }
      for (std::size_t i = 0; i < chain.size(); ++i) {
        const std::vector<int> next = i == 0 ? first : continuations.next(chain[i]);
        for (const int o : next) {
          if (seen[static_cast<std::size_t>(o)] == 0) {
            seen[static_cast<std::size_t>(o)] = 1;
            chain.push_back(o);
          }
        }
      }
      std::sort(chain.begin(), chain.end());
      chains.push_back(std::move(chain));
    }
    return chains;
  });
}

std::vector<std::vector<int>> face_tangent_chains(const Shape& body) {
  return detail::run("tangent chains", [&] {
    // The face operations' own growth (detail::tangent_closure) from each
    // face not in a chain yet, with the body's edges mapped once.
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
        ancestors;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
    std::vector<char> seen(static_cast<std::size_t>(body.face_count()), 0);
    std::vector<std::vector<int>> chains;
    for (int f = 0; f < body.face_count(); ++f) {
      if (seen[static_cast<std::size_t>(f)] != 0) {
        continue;
      }
      std::vector<int> chain = detail::tangent_closure(body, {f}, ancestors);
      for (const int member : chain) {
        seen[static_cast<std::size_t>(member)] = 1;
      }
      if (chain.size() > 1) {
        std::sort(chain.begin(), chain.end());
        chains.push_back(std::move(chain));
      }
    }
    return chains;
  });
}

bool one_fillet_contour(const Shape& body, const std::vector<std::string>& edges) {
  std::vector<int> asked;
  for (const std::string& name : edges) {
    const std::vector<int> found = body.find_edges(name);
    if (found.empty()) {
      return false;
    }
    asked.insert(asked.end(), found.begin(), found.end());
  }
  std::sort(asked.begin(), asked.end());
  asked.erase(std::unique(asked.begin(), asked.end()), asked.end());
  if (asked.size() < 2) {
    return false;
  }
  const auto holds_all = [&asked](const std::vector<int>& sorted) {
    return std::includes(sorted.begin(), sorted.end(), asked.begin(), asked.end());
  };
  const std::vector<std::vector<int>> chains = edge_tangent_chains(body);
  if (std::none_of(chains.begin(), chains.end(), holds_all)) {
    return false;
  }
  return detail::run("fillet contours", [&] {
    std::vector<int> contour;
    for (const int e : asked) {
      throw_if_cancelled();
      // As round_edges (dressup.cpp) sets the contour of this edge alone up:
      // it stops where the edges turn, and rolls past a sliver only between
      // selected edges.
      BRepFilletAPI_MakeFillet maker(body.occt());
      NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> alone;
      alone.Add(body.edge(e));
      maker.StopChainsAtTurns(alone);
      maker.RollOnPastSliversInto(alone);
      // (The radius shapes no contour.)
      maker.Add(1.0, body.edge(e));
      if (maker.NbContours() != 1) {
        return false;
      }
      std::vector<int> through;
      for (int i = 1; i <= maker.NbEdges(1); ++i) {
        through.push_back(body.edge_index(maker.Edge(1, i)));
      }
      std::sort(through.begin(), through.end());
      if (contour.empty()) {
        contour = through;
        if (!holds_all(contour)) {
          return false;
        }
      } else if (through != contour) {
        return false;
      }
    }
    return true;
  });
}

} // namespace mitcad::geometry
