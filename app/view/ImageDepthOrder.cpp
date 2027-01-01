// SPDX-License-Identifier: MIT
// The far-to-near order of the image references that are drawn without
// depth (mitcad#8110).
#include "ImageDepthOrder.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

namespace mitcad {
namespace {

// Nearer to a plane than this (mm) is on it.
constexpr double kOnPlane = 1.0e-5;

double dot(const ImagePoint& a, const ImagePoint& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

ImagePoint minus(const ImagePoint& a, const ImagePoint& b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }

// The unit normal of an image, from its diagonals; zero without an area.
ImagePoint normalOf(const std::array<ImagePoint, 4>& corners) {
  const ImagePoint a = minus(corners[2], corners[0]);
  const ImagePoint b = minus(corners[3], corners[1]);
  const ImagePoint n{a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
  const double length = std::sqrt(dot(n, n));
  if (!(length > 0.0)) {
    return ImagePoint{};
  }
  return {n[0] / length, n[1] / length, n[2] / length};
}

// The part of a piece on one side of a plane; `heights` are its corners'
// distances from the plane, more than zero on the side kept.
ImagePiece sideOf(const ImagePiece& piece, const std::vector<double>& heights) {
  ImagePiece part;
  part.image = piece.image;
  for (std::size_t i = 0; i < piece.corners.size(); ++i) {
    const std::size_t next = (i + 1) % piece.corners.size();
    const ImagePiece::Corner& from = piece.corners[i];
    const ImagePiece::Corner& to = piece.corners[next];
    const double here = heights[i];
    const double there = heights[next];
    if (here >= -kOnPlane) {
      part.corners.push_back(from);
    }
    if ((here > kOnPlane && there < -kOnPlane) || (here < -kOnPlane && there > kOnPlane)) {
      const double t = here / (here - there);
      const auto between = [t](double a, double b) { return a + (b - a) * t; };
      ImagePiece::Corner cut;
      for (std::size_t axis = 0; axis < 3; ++axis) {
        cut.at[axis] = between(from.at[axis], to.at[axis]);
      }
      cut.across = between(from.across, to.across);
      cut.down = between(from.down, to.down);
      part.corners.push_back(cut);
    }
  }
  return part;
}

} // namespace

ImageDepthOrder::ImageDepthOrder(const std::vector<std::array<ImagePoint, 4>>& images) : m_images(images) {
  // Every image's own plane, one for those on the same: each parts what is
  // left on its two sides.
  std::vector<ImagePiece> whole;
  for (std::size_t i = 0; i < images.size(); ++i) {
    const std::array<ImagePoint, 4>& corners = images[i];
    if (dot(normalOf(corners), normalOf(corners)) < 0.5) {
      continue; // no area: nothing to see
    }
    ImagePiece piece;
    piece.image = i;
    piece.corners = {{corners[0], 0.0, 0.0}, {corners[1], 1.0, 0.0}, {corners[2], 1.0, 1.0}, {corners[3], 0.0, 1.0}};
    whole.push_back(std::move(piece));
  }
  m_root = part(std::move(whole));
}

std::size_t ImageDepthOrder::part(std::vector<ImagePiece> pieces) {
  if (pieces.empty()) {
    return kNone;
  }
  const std::size_t index = m_nodes.size();
  m_nodes.emplace_back();
  const std::array<ImagePoint, 4>& plane = m_images[pieces.front().image];
  const ImagePoint normal = normalOf(plane);
  const double at = dot(normal, plane[0]);
  std::vector<ImagePiece> behind;
  std::vector<ImagePiece> front;
  std::vector<std::size_t> own;
  for (ImagePiece& piece : pieces) {
    std::vector<double> heights;
    heights.reserve(piece.corners.size());
    for (const ImagePiece::Corner& corner : piece.corners) {
      heights.push_back(dot(normal, corner.at) - at);
    }
    const auto [low, high] = std::minmax_element(heights.begin(), heights.end());
    const bool below = *low < -kOnPlane;
    const bool above = *high > kOnPlane;
    if (!below && !above) {
      own.push_back(m_pieces.size());
      m_pieces.push_back(std::move(piece));
    } else if (!above) {
      behind.push_back(std::move(piece));
    } else if (!below) {
      front.push_back(std::move(piece));
    } else {
      front.push_back(sideOf(piece, heights));
      for (double& height : heights) {
        height = -height;
      }
      behind.push_back(sideOf(piece, heights));
    }
  }
  // By index: the parts below add nodes.
  const std::size_t behindNode = part(std::move(behind));
  const std::size_t frontNode = part(std::move(front));
  Node& node = m_nodes[index];
  node.normal = normal;
  node.at = at;
  node.pieces = std::move(own);
  node.behind = behindNode;
  node.front = frontNode;
  return index;
}

std::vector<std::size_t> ImageDepthOrder::farToNear(const ImageEye& eye) const {
  std::vector<std::size_t> order;
  order.reserve(m_pieces.size());
  append(m_root, eye, order);
  return order;
}

void ImageDepthOrder::append(std::size_t index, const ImageEye& eye, std::vector<std::size_t>& order) const {
  if (index == kNone) {
    return;
  }
  const Node& node = m_nodes[index];
  const double side = eye.perspective ? dot(node.normal, eye.eye) - node.at : -dot(node.normal, eye.direction);
  append(side >= 0.0 ? node.behind : node.front, eye, order);
  order.insert(order.end(), node.pieces.begin(), node.pieces.end());
  append(side >= 0.0 ? node.front : node.behind, eye, order);
}

} // namespace mitcad
