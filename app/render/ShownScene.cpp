// SPDX-License-Identifier: MIT
#include "render/ShownScene.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <utility>
#include <vector>

#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QSet>

#include "OcctViewer.hpp"
#include "framework/Command.hpp"
#include "render/DocumentScene.hpp"
#include "render/RenderBatch.hpp"
#include "render/RenderDecals.hpp"
#include "render/RenderScene.hpp"

namespace mitcad::render {

namespace {

// Decals (mitcad#2244): what the view draws on the faces, as bodies of
// their own, their images beside the scene's file.
void addDecals(SceneUpdate& scene, const std::vector<DecalShown>& decals, const QHash<QString, QImage>& images,
               const QString& folder) {
  for (DecalBody& decal : decalBodies(decals, images, folder)) {
    const bool held = std::any_of(scene.meshes.begin(), scene.meshes.end(),
                                  [&decal](const auto& known) { return known.first == decal.body.mesh; });
    if (!held) {
      scene.meshes.emplace_back(decal.body.mesh, std::move(decal.mesh));
    }
    scene.bodies.push_back(std::move(decal.body));
  }
}

} // namespace

ShownScene readShownScene(const OcctViewer& viewer, const QString& folder) {
  ShownScene read;
  std::vector<SceneBody> bodies;
  const std::vector<BodyDisplay> shown = viewer.shownBodies();
  std::vector<const Appearance*> looks;
  for (const BodyDisplay& body : shown) {
    SceneBody scene;
    scene.name = body.occurrence.empty() ? body.uid : body.uid + "@" + body.occurrence;
    if (!body.nestCopy.empty()) {
      scene.name += "#" + body.nestCopy; // a nested copy beside the body (mitcad#3698)
    }
    scene.shape = body.shape->occt();
    scene.placement = body.placement.Transformation();
    scene.appearance = body.appearance;
    scene.transparent = body.transparent; // mitcad#1093
    scene.grain = body.grain;             // mitcad#2604
    looks.push_back(&body.appearance);
    for (const BodyDisplay::FaceLook& look : body.faceLooks) {
      scene.faces.push_back({look.faces, look.appearance});
      looks.push_back(&look.appearance);
    }
    bodies.push_back(std::move(scene));
  }
  // Textures whose images are missing show their base colour (mitcad#53);
  // missing maps are left out (mitcad#314).
  read.missingTextures = missingTextures(looks);
  read.bodies = bodies.size();
  read.groups = viewer.shownGroups();
  read.scene = sceneOf(bodies);
  read.box = sceneBox(read.scene);
  addDecals(read.scene, viewer.drawnDecals(), viewer.drawnDecalImages(), folder);
  return read;
}

bool readDisplayStateScene(const CommandContext& model, const OcctViewer& viewer, const QString& state,
                           const QString& designFolder, const QString& folder, ShownScene& read, std::string& error) {
  // The placements the state shows, worked out by the model without
  // applying it (mitcad#5538).
  QJsonArray instances;
  try {
    instances = model
                    .query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")},
                                       {QStringLiteral("display_state"), state}})
                    .toArray();
  } catch (const std::exception& e) {
    error = e.what();
    return false;
  }
  SceneModel reader;
  reader.query = [&model](const QJsonObject& request) { return model.query(request); };
  reader.bodyShape = [&model](const QString& uid) { return model.bodyShape(uid); };
  const DocumentScene bodies = documentScene(reader, designFolder, instances);
  read.missingTextures = bodies.missingTextures;
  read.bodies = bodies.bodies.size();
  read.groups = sceneGroups(bodies, std::max(viewer.width(), viewer.height()) * viewer.devicePixelRatioF());
  read.scene = sceneOf(bodies.bodies);
  read.box = sceneBox(read.scene);
  // The view's decals on the bodies the state shows, where the view draws
  // them; a decal is on a body by its uid and its occurrence's path.
  QSet<QString> placed;
  for (const QJsonValue& value : instances) {
    const QJsonObject instance = value.toObject();
    // The occurrences' uids, as "O1/O4" or as a list of them.
    const QJsonValue pathValue = instance.value(QStringLiteral("path"));
    QString path = pathValue.toString();
    if (pathValue.isArray()) {
      QStringList steps;
      for (const QJsonValue& step : pathValue.toArray()) {
        steps << step.toString();
      }
      path = steps.join(QLatin1Char('/'));
    }
    placed.insert(instance.value(QStringLiteral("body")).toString() + QLatin1Char('@') + path);
  }
  std::vector<DecalShown> decals;
  for (const DecalShown& decal : viewer.drawnDecals()) {
    if (placed.contains(decal.body + QLatin1Char('@') + decal.occurrence)) {
      decals.push_back(decal);
    }
  }
  addDecals(read.scene, decals, viewer.drawnDecalImages(), folder);
  return true;
}

bool writeShownScene(const ShownScene& shown, const Origin& origin, const QString& scenePath, std::string& error) {
  return writeSceneFile(shown.scene, QDir::toNativeSeparators(scenePath).toStdString(), error, origin);
}

} // namespace mitcad::render
