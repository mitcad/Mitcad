// SPDX-License-Identifier: MIT
#include "render/DocumentScene.hpp"

#include <array>
#include <initializer_list>
#include <map>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QHash>
#include <QPair>
#include <QSet>
#include <QVector>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "framework/Appearances.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "view/ShownBoxes.hpp"

namespace mitcad::render {

namespace {

// A placement of the model's queries: 3 or 4 rows of 4 numbers.
gp_Trsf trsfOf(const QJsonArray& rows) {
  const auto at = [&rows](int r, int c) { return rows[r].toArray()[c].toDouble(); };
  gp_Trsf trsf;
  if (rows.size() >= 3) {
    trsf.SetValues(at(0, 0), at(0, 1), at(0, 2), at(0, 3), at(1, 0), at(1, 1), at(1, 2), at(1, 3), at(2, 0),
                   at(2, 1), at(2, 2), at(2, 3));
  }
  return trsf;
}

QJsonArray queryArray(const SceneModel& model, const char* name) {
  return model.query(QJsonObject{{QStringLiteral("query"), QLatin1String(name)}}).toArray();
}

} // namespace

DocumentScene documentScene(const SceneModel& model, const QString& folder, const QJsonArray& instances) {
  // The bodies' appearances and their faces' (mitcad#53); textures with
  // their image files, of the appearances in use (the library's woods and
  // panels have textures too, mitcad#2186).
  QHash<QString, Appearance> known = appearancesById(appearancesOf(queryArray(model, "appearances")));
  const QJsonArray bodiesListed = queryArray(model, "bodies");
  QSet<QString> used;
  for (const QJsonValue& value : bodiesListed) {
    const QJsonObject body = value.toObject();
    used.insert(shownBodyAppearance(body));
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      used.insert(face.toObject().value(QStringLiteral("appearance")).toString());
    }
  }
  for (Appearance& appearance : known) {
    if (appearance.hasTexture && used.contains(appearance.id)) {
      const QString id = appearance.id;
      // The base colour's image and every map's (mitcad#314).
      resolveTextureMaps(appearance.texture, folder, [&model, &id](const QString& map) {
        const QJsonObject request{{QStringLiteral("query"), QStringLiteral("appearance_image")},
                                  {QStringLiteral("id"), id},
                                  {QStringLiteral("map"), map}};
        return QByteArray::fromBase64(
            model.query(request).toObject().value(QStringLiteral("data")).toString().toLatin1());
      });
    }
  }
  QHash<QString, Appearance> looks;
  QHash<QString, QVector<QPair<QStringList, QString>>> faceAppearances;
  // The way a Build panel's own grain runs (mitcad#2604), by body.
  QHash<QString, std::array<double, 3>> grains;
  for (const QJsonValue& value : bodiesListed) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    const auto appearance = known.constFind(shownBodyAppearance(body));
    if (appearance != known.cend()) {
      looks.insert(uid, appearance.value());
    }
    if (const std::optional<std::array<double, 3>> grain = bodyGrainOf(body)) {
      grains.insert(uid, *grain);
    }
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      QStringList names;
      for (const QJsonValue& name : face.toObject().value(QStringLiteral("faces")).toArray()) {
        names << name.toString();
      }
      faceAppearances[uid].append({names, face.toObject().value(QStringLiteral("appearance")).toString()});
    }
  }
  DocumentScene scene;
  for (const QJsonValue& value : instances) {
    const QJsonObject instance = value.toObject();
    const QString uid = instance.value(QStringLiteral("body")).toString();
    const std::shared_ptr<geometry::Shape> shape = model.bodyShape(uid);
    if (!shape) {
      continue;
    }
    SceneBody body;
    const QString occurrence = instance.value(QStringLiteral("occurrence")).toString();
    body.name = (occurrence.isEmpty() ? uid : uid + QLatin1Char('@') + occurrence).toStdString();
    body.shape = shape->occt();
    body.placement = trsfOf(instance.value(QStringLiteral("transform")).toArray());
    body.appearance = looks.value(uid);
    if (const auto grain = grains.constFind(uid); grain != grains.cend()) {
      body.grain = grain.value();
    }
    // The body's or an occurrence's on its path (mitcad#1093).
    body.transparent = instance.value(QStringLiteral("transparent")).toBool();
    // The faces by their names, grouped by appearance (a face named twice
    // takes the later one).
    std::map<int, QString> byFace;
    for (const auto& [names, id] : faceAppearances.value(uid)) {
      for (const QString& name : names) {
        for (const int face : shape->find_faces(name.toStdString())) {
          byFace[face] = id;
        }
      }
    }
    std::map<QString, std::vector<int>> byAppearance;
    for (const auto& [face, id] : byFace) {
      byAppearance[id].push_back(face);
    }
    for (const auto& [id, faces] : byAppearance) {
      body.faces.push_back({faces, known.value(id)});
    }
    // The box the views are fitted to: the body's as the model measures it
    // (its trimmed faces', geometry::bounding_box, mitcad#2020), placed.
    // OCCT's BRepBndLib::Add boxes a face without a mesh by its surface's
    // control points over the face's parameters: a supplier's spline faces
    // reached half a metre from a castor 70 mm across, which the iso view
    // then framed as a speck (mitcad#4275).
    const geometry::BoundingBox bounds = geometry::bounding_box(*shape);
    if (!bounds.empty) {
      Bnd_Box placed;
      for (const double x : {bounds.min.X(), bounds.max.X()}) {
        for (const double y : {bounds.min.Y(), bounds.max.Y()}) {
          for (const double z : {bounds.min.Z(), bounds.max.Z()}) {
            placed.Add(gp_Pnt(x, y, z).Transformed(body.placement));
          }
        }
      }
      scene.box.Add(placed);
      scene.boxes.push_back(placed);
    }
    scene.bodies.push_back(std::move(body));
  }
  // Textures whose base colour images are missing show their base colour;
  // maps whose images are missing are left out (mitcad#314).
  std::vector<const Appearance*> shownLooks;
  for (const SceneBody& body : scene.bodies) {
    shownLooks.push_back(&body.appearance);
    for (const SceneFaces& group : body.faces) {
      shownLooks.push_back(&group.appearance);
    }
  }
  scene.missingTextures = missingTextures(shownLooks);
  return scene;
}

std::vector<Bnd_Box> sceneGroups(const DocumentScene& scene, double pixels) {
  ShownBoxes shown;
  for (const Bnd_Box& box : scene.boxes) {
    shown.add(box, 1);
  }
  std::vector<Bnd_Box> groups = shown.groups(pixels);
  if (groups.size() < 2) {
    groups.clear();
  }
  return groups;
}

} // namespace mitcad::render
