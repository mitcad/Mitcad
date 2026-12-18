// SPDX-License-Identifier: MIT
#include "MeasureSets.hpp"

#include <algorithm>
#include <cstddef>
#include <map>
#include <set>

#include <QJsonValue>
#include <QObject>

namespace mitcad {

std::vector<MeasureRow> flatPatternRows(const QJsonObject& measured, const LengthFormat& unit,
                                        const std::function<QString(const QString&)>& words) {
  const QJsonValue value = measured.value(QStringLiteral("flat_pattern"));
  if (!value.isObject()) {
    return {};
  }
  const QJsonObject flat = value.toObject();
  const QJsonValue refusal = flat.value(QStringLiteral("refusal"));
  if (refusal.isString()) {
    const QString why = words ? words(refusal.toString()) : refusal.toString();
    return {{QObject::tr("Flat Pattern"), why, QObject::tr("Why the body's Flat Pattern cannot be developed")}};
  }
  const QJsonValue outer = flat.value(QStringLiteral("outer_boundary_length"));
  const QJsonValue inner = flat.value(QStringLiteral("inner_boundary_length"));
  if (!outer.isDouble() || !inner.isDouble()) {
    return {};
  }
  const double total = flat.value(QStringLiteral("boundary_length")).toDouble(outer.toDouble() + inner.toDouble());
  return {
      {QObject::tr("Total boundary length"), lengthInUnit(total, unit),
       QObject::tr("The Flat Pattern's outer boundary and all its holes and cut-outs added together")},
      {QObject::tr("Outer"), lengthInUnit(outer.toDouble(), unit),
       QObject::tr("The Flat Pattern's outer boundary alone: the blank's outer cutting perimeter")},
      {QObject::tr("Inner"), lengthInUnit(inner.toDouble(), unit),
       QObject::tr("The boundaries of all the Flat Pattern's holes and cut-outs added together")},
  };
}

namespace {

// The vertices' groups (union-find), each vertex by its index.
class VertexGroups {
public:
  int root(int vertex) {
    auto found = m_parent.find(vertex);
    if (found == m_parent.end()) {
      m_parent.emplace(vertex, vertex);
      return vertex;
    }
    int top = vertex;
    while (m_parent[top] != top) {
      top = m_parent[top];
    }
    // Shortened for the next look-up.
    int at = vertex;
    while (m_parent[at] != top) {
      const int next = m_parent[at];
      m_parent[at] = top;
      at = next;
    }
    return top;
  }
  void join(int a, int b) {
    const int ra = root(a);
    const int rb = root(b);
    if (ra != rb) {
      m_parent[std::max(ra, rb)] = std::min(ra, rb);
    }
  }

private:
  std::map<int, int> m_parent;
};

} // namespace

FaceSetBoundary faceSetBoundary(const std::vector<FaceSetEdge>& edges, const std::vector<int>& faces) {
  const std::set<int> picked(faces.cbegin(), faces.cend());
  const auto inSet = [&picked](int face) { return face >= 0 && picked.count(face) > 0; };
  FaceSetBoundary boundary;
  VertexGroups groups;
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const FaceSetEdge& edge = edges[i];
    // Exactly one of its sides in the set: an edge two picked faces share
    // and a seam of a picked face (the face on both sides) are inside it.
    const int sides = (inSet(edge.faces[0]) ? 1 : 0) + (inSet(edge.faces[1]) ? 1 : 0);
    if (sides != 1) {
      continue;
    }
    boundary.edges.push_back(static_cast<int>(i));
    if (edge.vertices[0] >= 0 && edge.vertices[1] >= 0) {
      groups.join(edge.vertices[0], edge.vertices[1]);
    }
  }
  // The loops, in the order their first edges come; an edge without
  // vertices a loop of its own.
  std::map<long long, std::size_t> loopOfGroup;
  for (const int index : boundary.edges) {
    const FaceSetEdge& edge = edges[static_cast<std::size_t>(index)];
    const int vertex = edge.vertices[0] >= 0 ? edge.vertices[0] : edge.vertices[1];
    const long long key = vertex >= 0 ? static_cast<long long>(groups.root(vertex)) : -2LL - index;
    auto found = loopOfGroup.find(key);
    if (found == loopOfGroup.end()) {
      found = loopOfGroup.emplace(key, boundary.loops.size()).first;
      boundary.loops.emplace_back();
      boundary.loopLengths.push_back(0.0);
    }
    boundary.loops[found->second].push_back(index);
    boundary.loopLengths[found->second] += edge.length;
    boundary.total += edge.length;
  }
  // The outer loop: the longest on the faces' outer wires (a hole's loop
  // lies on a face's inner wire), else the longest.
  const auto onOuterWire = [&edges](const std::vector<int>& loop) {
    return std::any_of(loop.cbegin(), loop.cend(),
                       [&edges](int index) { return edges[static_cast<std::size_t>(index)].outerWire; });
  };
  for (const bool outerOnly : {true, false}) {
    for (std::size_t l = 0; l < boundary.loops.size(); ++l) {
      if (outerOnly && !onOuterWire(boundary.loops[l])) {
        continue;
      }
      if (boundary.outer < 0 || boundary.loopLengths[l] > boundary.loopLengths[static_cast<std::size_t>(boundary.outer)]) {
        boundary.outer = static_cast<int>(l);
      }
    }
    if (boundary.outer >= 0) {
      break;
    }
  }
  if (boundary.outer >= 0) {
    boundary.outerLength = boundary.loopLengths[static_cast<std::size_t>(boundary.outer)];
    boundary.innerLength = boundary.total - boundary.outerLength;
  }
  return boundary;
}

std::vector<int> boundaryLoopOf(const FaceSetBoundary& boundary, int edge) {
  for (const std::vector<int>& loop : boundary.loops) {
    if (std::find(loop.cbegin(), loop.cend(), edge) != loop.cend()) {
      return loop;
    }
  }
  return {};
}

} // namespace mitcad
