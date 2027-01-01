// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <cstddef>
#include <vector>

#include "ImageReferences.hpp"

namespace mitcad {

// Where the view is looked at from: the eye in a perspective view, only the
// direction looked along in an orthographic one.
struct ImageEye {
  ImagePoint eye{};
  ImagePoint direction{};
  bool perspective = false;
};

// A piece of an image, flat and convex: its corners in the design and where
// each is on the image (fractions across from its left edge and down from
// its top edge).
struct ImagePiece {
  struct Corner {
    ImagePoint at{};
    double across = 0.0;
    double down = 0.0;
  };
  std::size_t image = 0; // its place in the list given
  std::vector<Corner> corners;
};

// The order in which images are drawn over one another without depth
// (mitcad#8110): the farther first, for any eye. No order of whole images is
// right where one reaches through another's plane, and their centers' distances
// mislead for images of different sizes or places. So the images are parted
// once by one another's planes (a binary space partition): what lies on the
// eye's side of a plane is never behind what lies on it or beyond. An image
// that no other's plane crosses stays whole. Images on one plane keep the
// list's order from both sides, the last one on top.
class ImageDepthOrder {
public:
  ImageDepthOrder() = default;
  // The images' corners: top left, top right, bottom right, bottom left. One
  // without an area has no piece.
  explicit ImageDepthOrder(const std::vector<std::array<ImagePoint, 4>>& images);

  const std::vector<ImagePiece>& pieces() const { return m_pieces; }
  // The pieces' indices, the farthest first.
  std::vector<std::size_t> farToNear(const ImageEye& eye) const;

private:
  static constexpr std::size_t kNone = static_cast<std::size_t>(-1);
  // A plane with the pieces on it, and what lies behind and in front of it.
  struct Node {
    ImagePoint normal{};
    double at = 0.0; // the plane's distance from the origin along the normal
    std::vector<std::size_t> pieces;
    std::size_t behind = kNone;
    std::size_t front = kNone;
  };

  std::size_t part(std::vector<ImagePiece> pieces);
  void append(std::size_t node, const ImageEye& eye, std::vector<std::size_t>& order) const;

  std::vector<std::array<ImagePoint, 4>> m_images; // whose planes part them
  std::vector<ImagePiece> m_pieces;
  std::vector<Node> m_nodes;
  std::size_t m_root = kNone;
};

} // namespace mitcad
