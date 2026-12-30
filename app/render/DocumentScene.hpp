// SPDX-License-Identifier: MIT
#pragma once

// The scene of a final render made from the model rather than from the
// bodies the 3D view draws (mitcad#5547): the placements an `instances`
// query answers, with their appearances, their faces' and their textures.
// `mitcad-cli render` and the MCP server's ray-traced model_render
// (tools/cli/render-scene.hpp) render a design through it, and the
// application renders a render shot that names a Display State through it
// (render/ShownScene.cpp, readDisplayStateScene): the state's bodies,
// which the view does not draw while the state is not applied.

#include <functional>
#include <memory>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

#include <Bnd_Box.hxx>

#include "render/RenderBatch.hpp"

namespace mitcad::geometry {
class Shape;
}

namespace mitcad::render {

// What the scene reads of the model: a JSON query (reference/core.md;
// throws when it is refused) and a body's shape by its uid (null when it
// has none). The command line tool answers them from its document, the
// application from its CommandContext.
struct SceneModel {
  std::function<QJsonValue(const QJsonObject&)> query;
  std::function<std::shared_ptr<geometry::Shape>(const QString&)> bodyShape;
};

// The bodies of `instances` (entries of the `instances` query) as placed,
// with their appearances and their faces' (mitcad#53), textures with their
// image files found in `folder` or the design (mitcad#314); their box and
// each one's; and
// the textures' images that are not drawn (render::missingTextures).
struct DocumentScene {
  std::vector<SceneBody> bodies;
  Bnd_Box box;
  std::vector<Bnd_Box> boxes; // of each body that has one
  QStringList missingTextures;
};
DocumentScene documentScene(const SceneModel& model, const QString& folder, const QJsonArray& instances);

// The scene's bodies in groups that no picture `pixels` pixels along its
// longer side can show together (mitcad#7093): their boxes, the one Fit frames
// first; empty for one group, as nearly every design is. As
// OcctViewer::shownGroups gives those the 3D view shows (mitcad#7852).
std::vector<Bnd_Box> sceneGroups(const DocumentScene& scene, double pixels);

} // namespace mitcad::render
