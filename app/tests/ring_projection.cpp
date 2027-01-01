// SPDX-License-Identifier: MIT
// The `rings` projection in the application (render/RingProjection.hpp,
// mitcad#8222) agrees with the model's rule
// (core/model-base/src/appearance/rings.rs, whose tests these mirror): the
// marks run round the given direction, or the body's Z without one, on a
// cylinder's side and in circles on its ends, although the end's triangles
// have corners on its rim only; and the meshes the renderer and the web
// export draw (ringMeshOf) carry them, two occurrences of one body sharing
// theirs.
#include "UnitTests.hpp"
#include "render/RingProjection.hpp"

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <optional>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "ring_projection.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using V3 = std::array<double, 3>;
using mitcad::render::MeshData;
using mitcad::render::RingMesh;

constexpr double kTurn = 2.0 * 3.14159265358979323846;
constexpr double kRadius = 25.0;
constexpr double kHeight = 60.0;
constexpr std::array<double, 2> kBeside{70.0, -30.0};
constexpr std::uint32_t kSides = 48;

// A cylinder along `axis` (0: X, 1: Y, 2: Z) standing beside the origin, as
// MeshData: its side, then its far end as one fan over the rim. Both share
// the rim's vertices, which only their positions matter for here.
MeshData cylinder(std::size_t axis) {
  MeshData mesh;
  for (const double height : {0.0, kHeight}) {
    for (std::uint32_t i = 0; i < kSides; ++i) {
      const double angle = kTurn * i / kSides;
      V3 p{};
      p[axis] = height;
      p[(axis + 1) % 3] = kBeside[0] + kRadius * std::cos(angle);
      p[(axis + 2) % 3] = kBeside[1] + kRadius * std::sin(angle);
      for (const double part : p) {
        mesh.positions.push_back(static_cast<float>(part));
      }
    }
  }
  for (std::uint32_t i = 0; i < kSides; ++i) {
    const std::uint32_t j = (i + 1) % kSides;
    mesh.indices.insert(mesh.indices.end(), {i, j, kSides + j, i, kSides + j, kSides + i});
  }
  for (std::uint32_t i = 1; i + 1 < kSides; ++i) {
    mesh.indices.insert(mesh.indices.end(), {kSides, kSides + i, kSides + i + 1});
  }
  mesh.faceTriangles = {2 * kSides, kSides - 2};
  return mesh;
}

V3 at(const std::vector<float>& values, std::uint32_t index) {
  return {values[index * 3], values[index * 3 + 1], values[index * 3 + 2]};
}

} // namespace

int ringProjectionTests() {
  using mitcad::render::GrainDirection;
  using mitcad::render::ringMeshOf;
  const std::array<float, 2> size{40.0f, 12.0f};
  const std::array<double, 2> noOffset{0.0, 0.0};
  for (const std::size_t axis : {std::size_t{0}, std::size_t{2}}) {
    // About X as the grain direction gives it; about Z without one.
    const MeshData mesh = cylinder(axis);
    const GrainDirection along = axis == 0 ? GrainDirection(V3{2.0, 0.0, 0.0}) : std::nullopt;
    const RingMesh ringed = ringMeshOf(mesh, {size, size}, noOffset, along);
    const std::vector<std::uint32_t>& triangles = ringed.mesh.faceTriangles;
    CHECK(triangles.size() == 2);
    if (triangles.size() != 2) {
      continue;
    }
    // The side's own triangles do; the end's fan is split for its circles.
    CHECK(triangles[0] == 2 * kSides);
    CHECK(triangles[1] > kSides);
    CHECK(ringed.mesh.indices.size() == std::size_t{3} * (triangles[0] + triangles[1]));
    CHECK(ringed.frames.coordinates.size() / 2 == ringed.mesh.positions.size() / 3);
    bool round = true;
    bool inPlace = true;
    bool straight = true;
    bool wholeTurn = false;
    for (std::size_t i = 0; i < ringed.mesh.indices.size(); i += 3) {
      const bool side = i / 3 < triangles[0];
      double read = 0.0;
      V3 middle{};
      for (std::size_t c = 0; c < 3; ++c) {
        const std::uint32_t index = ringed.mesh.indices[i + c];
        const V3 p = at(ringed.mesh.positions, index);
        const V3 u = at(ringed.frames.u, index);
        const double outX = p[(axis + 1) % 3] - kBeside[0];
        const double outY = p[(axis + 2) % 3] - kBeside[1];
        const double r = std::hypot(outX, outY);
        // Along a mark: square to the axis and to the way outward from it.
        round = round && std::abs(u[axis]) < 1e-5 &&
                (r < 0.01 || std::abs(u[(axis + 1) % 3] * outX + u[(axis + 2) % 3] * outY) < 1e-3 * r + 1e-4);
        // The marks follow each other along the side, and outward.
        const double v = ringed.frames.coordinates[std::size_t{index} * 2 + 1];
        inPlace = inPlace && std::abs(v - (side ? p[axis] : r)) < 1e-3;
        read += v / 3.0;
        for (std::size_t k = 0; k < 3; ++k) {
          middle[k] += p[k] / 3.0;
        }
        // Whole images round the side: where the turn begins again.
        const double images = ringed.frames.coordinates[std::size_t{index} * 2] / size[0];
        wholeTurn = wholeTurn || (side && std::abs(std::abs(images) - 2.0) < 1e-4);
      }
      if (!side) {
        // Inside a piece the circles are met as well.
        const double r = std::hypot(middle[(axis + 1) % 3] - kBeside[0], middle[(axis + 2) % 3] - kBeside[1]);
        straight = straight && std::abs(read - r) < 0.2;
      }
    }
    CHECK(round);
    CHECK(inPlace);
    CHECK(straight);
    // 2 pi 25 mm is 3.9 images of 40 mm: 4, half of them either way.
    CHECK(wholeTurn);
  }
  {
    // The rendered view: the marks take no grain offset, so occurrences of
    // one body share a mesh, one with an axis of its own does not; a face
    // with another look is left as it is.
    mitcad::render::BodyData a;
    a.id = "F1.b0@O1";
    a.materialKey = "steel turned";
    a.material.textureRings = true;
    a.material.textureSize = size;
    mitcad::render::BodyData b = a;
    b.id = "F1.b0@O2";
    CHECK(a.lookKey() == b.lookKey());
    b.grain = V3{1.0, 0.0, 0.0};
    CHECK(a.lookKey() != b.lookKey());
    mitcad::render::FaceMaterial plain;
    plain.faces = {1};
    a.faces = {plain};
    const MeshData mesh = cylinder(2);
    const std::vector<std::array<float, 2>> sizes = mitcad::render::ringSizes(a, mesh);
    CHECK(sizes.size() == 2 && sizes[0] == size && sizes[1][0] == 0.0f);
    CHECK(ringMeshOf(mesh, sizes, noOffset, std::nullopt).mesh.faceTriangles == mesh.faceTriangles);
    a.material.textureRings = false;
    CHECK(mitcad::render::ringSizes(a, mesh).empty());
  }
  return failures;
}
MITCAD_UNIT_TEST(ringProjectionTests);
