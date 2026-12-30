// SPDX-License-Identifier: MIT
#pragma once

// What a component shows while it is placed (mitcad#6717; app/COMMANDS-2.md,
// "Place Component"): its bodies in their own appearances, their painted
// faces' too, instead of the preview's blue. A component not in the design
// yet has its looks from the `mount_preview` query (`looks`), one placed
// already (Mount Component's) from the design. The view draws them
// (OcctViewer::setPlacedPreview).

#include <array>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>

#include "../framework/Appearances.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad {

class CommandContext;
class CommandHost;

// An appearance as a body or a face shows it; one without an id is the
// default look.
struct PlacedLook {
  Appearance appearance;
  // The embedded images (base64 by the map's name) of an appearance the
  // design does not have yet; empty for one the design gives itself.
  QJsonObject images;
};

// A body of a component being placed.
struct PlacedBody {
  std::shared_ptr<geometry::Shape> shape;
  // Where it is drawn, in the design: several for several copies.
  std::vector<gp_Trsf> places = {gp_Trsf()};
  PlacedLook look;
  // Its faces with appearances of their own, by their indices in `shape`.
  std::vector<std::pair<std::vector<int>, PlacedLook>> faces;
  // The way its own wood grain runs (BodyDisplay::grain).
  std::optional<std::array<double, 3>> grain;
};

// The bodies of `shape` (`analysis_shape` `mount_preview`: the body itself
// for one, else a compound of them) in the looks `looks` (`mount_preview`'s,
// one per body in the same order). `placement`: where `shape` has the
// component, which turns the bodies' grain directions, given in the
// component's coordinates (mitcad#7659). None when the two do not fit
// together: the preview then keeps its usual look.
std::vector<PlacedBody> placedBodiesOf(const QJsonArray& looks, const TopoDS_Shape& shape, const gp_Trsf& placement);

// Whether any body in `looks` has a grain direction of its own.
bool looksHaveGrain(const QJsonArray& looks);

// The bodies an occurrence of the design places (a path from the root), its
// sub-occurrences' too, in their looks, each drawn at every one of `moves`
// from where it is now. None when it places none or the model cannot say.
std::vector<PlacedBody> placedBodiesOf(const CommandContext& model, const QString& occurrence,
                                       const std::vector<gp_Trsf>& moves);

// Finds the textures' image files the view reads: of an appearance with
// `images` from those, of any other as the design's bodies get theirs. On
// the window's thread.
void resolvePlacedTextures(std::vector<PlacedBody>& bodies, const CommandHost& host);

} // namespace mitcad
