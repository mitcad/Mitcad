// SPDX-License-Identifier: MIT
// The order in which the view draws image references over one another
// (mitcad#8110, view/ImageDepthOrder.hpp): the farther first from either
// side, also where the images' centers are nearer the other way round, and
// where two images cross.
#include "UnitTests.hpp"
#include "view/ImageDepthOrder.hpp"

#include <array>
#include <cstddef>
#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "image_depth_order.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ImageDepthOrder;
using mitcad::ImageEye;
using mitcad::ImagePiece;
using mitcad::ImagePoint;
using Corners = std::array<ImagePoint, 4>;

// A square image across the z axis.
Corners level(double x, double z, double half) {
  return {{{x - half, half, z}, {x + half, half, z}, {x + half, -half, z}, {x - half, -half, z}}};
}

// The images of the pieces in the order they are drawn.
std::vector<std::size_t> drawn(const ImageDepthOrder& order, const ImageEye& eye) {
  std::vector<std::size_t> images;
  for (const std::size_t piece : order.farToNear(eye)) {
    images.push_back(order.pieces()[piece].image);
  }
  return images;
}

ImageEye along(double x, double y, double z) { return ImageEye{{}, {x, y, z}, false}; }
ImageEye from(double x, double y, double z) { return ImageEye{{x, y, z}, {}, true}; }

} // namespace

int imageDepthOrderTests() {
  using Order = std::vector<std::size_t>;

  // Two level images, in both orders of the list, from above and below.
  for (const bool upperFirst : {true, false}) {
    const Corners upper = level(0.0, 10.0, 20.0);
    const Corners lower = level(0.0, 0.0, 20.0);
    const ImageDepthOrder order(upperFirst ? std::vector<Corners>{upper, lower} : std::vector<Corners>{lower, upper});
    const std::size_t top = upperFirst ? 0 : 1;
    CHECK((drawn(order, along(0.1, 0.1, -1.0)) == Order{1 - top, top}));
    CHECK((drawn(order, along(0.1, 0.1, 1.0)) == Order{top, 1 - top}));
    CHECK((drawn(order, from(0.0, 0.0, 100.0)) == Order{1 - top, top}));
    CHECK((drawn(order, from(0.0, 0.0, -100.0)) == Order{top, 1 - top}));
  }

  // The upper image's center is farther along the view than the lower one's,
  // and the upper one covers the lower one all the same.
  {
    const ImageDepthOrder order(std::vector<Corners>{level(100.0, 10.0, 120.0), level(0.0, 0.0, 10.0)});
    CHECK((drawn(order, along(1.0, 0.0, -0.5)) == Order{1, 0}));
  }

  // On one plane the last of the list is on top from both sides.
  {
    const ImageDepthOrder order(std::vector<Corners>{level(0.0, 5.0, 10.0), level(5.0, 5.0, 10.0)});
    CHECK((drawn(order, along(0.0, 0.0, -1.0)) == Order{0, 1}));
    CHECK((drawn(order, along(0.0, 0.0, 1.0)) == Order{0, 1}));
  }

  // An upright image through the middle of a level one: parted at the level
  // one's plane, its lower half behind it from above and in front from below,
  // each half with its own half of the picture.
  {
    const Corners upright{{{-10.0, 0.0, 10.0}, {10.0, 0.0, 10.0}, {10.0, 0.0, -10.0}, {-10.0, 0.0, -10.0}}};
    const ImageDepthOrder order(std::vector<Corners>{level(0.0, 0.0, 10.0), upright});
    CHECK(order.pieces().size() == 3);
    for (const bool above : {true, false}) {
      const Order pieces = order.farToNear(along(0.0, 1.0, above ? -1.0 : 1.0));
      CHECK(pieces.size() == 3);
      if (pieces.size() != 3) {
        continue;
      }
      CHECK(order.pieces()[pieces[1]].image == 0);
      const ImagePiece& nearest = order.pieces()[pieces[2]];
      CHECK(nearest.image == 1);
      CHECK(nearest.corners.size() == 4);
      for (const ImagePiece::Corner& corner : nearest.corners) {
        CHECK(above ? corner.at[2] >= -1.0e-9 : corner.at[2] <= 1.0e-9);
        // The picture's rows run down from z = 10.
        const double off = corner.down - (10.0 - corner.at[2]) / 20.0;
        CHECK(off * off < 1.0e-18);
      }
    }
  }

  // An image without an area is left out.
  CHECK(ImageDepthOrder(std::vector<Corners>{Corners{}}).pieces().empty());
  return failures;
}

MITCAD_UNIT_TEST(imageDepthOrderTests);
