// SPDX-License-Identifier: MIT
#pragma once

// The scene of a final render as the 3D view shows the design: the shown
// bodies with their appearances (see-through ones as the rendered view
// shows them) and the decals drawn on their faces. Render Image
// (RenderImagePanel) and Export Turntable's rendered frames (mitcad#2523,
// view/TurntableExport.cpp) write the same scene file.
//
// A render shot that names a Display State (mitcad#5547) renders the bodies
// the state shows without applying it: readDisplayStateScene makes its
// scene from the model (the `instances` query with `display_state`,
// render/DocumentScene.hpp, as `mitcad-cli render` does), not from what
// the view draws.

#include <cstddef>
#include <string>
#include <vector>

#include <QString>
#include <QStringList>

#include <Bnd_Box.hxx>

#include "render/RenderScene.hpp"

namespace mitcad {
class CommandContext;
class OcctViewer;
}

namespace mitcad::render {

struct ShownScene {
  std::size_t bodies = 0;     // the shown bodies
  QStringList missingTextures; // render::missingTextures of their appearances
  // Their groups absurdly far apart, empty for one (render::frameGroup,
  // mitcad#7852).
  std::vector<Bnd_Box> groups;
  SceneUpdate scene; // the bodies and the decals, where the design has them
  Bnd_Box box;       // of the bodies
};

// The bodies the view shows and its decals, the decals' images written into
// `folder`. Reads the shapes' triangulations: only while no model job
// computes them.
ShownScene readShownScene(const OcctViewer& viewer, const QString& folder);

// The bodies the Display State `state` shows (mitcad#5547), as the model
// places them with their looks (render::documentScene, textures found in
// `designFolder`), and the view's decals on those of them it draws, as
// readShownScene has them. The design's display and its undo history stay
// as they are. Only while no model job computes. False, with `error`, when
// the model refuses the state (gone).
bool readDisplayStateScene(const CommandContext& model, const OcctViewer& viewer, const QString& state,
                           const QString& designFolder, const QString& folder, ShownScene& read, std::string& error);

// Writes them as the worker's scene file at `scenePath` (glTF binary), in
// the folder they were read into, about `origin` (render::originOf). False,
// with `error`, when the file cannot be written.
bool writeShownScene(const ShownScene& shown, const Origin& origin, const QString& scenePath, std::string& error);

} // namespace mitcad::render
