// SPDX-License-Identifier: MIT
#include "PlacedLooks.hpp"

#include <algorithm>
#include <exception>
#include <map>

#include <QByteArray>
#include <QHash>
#include <QSet>
#include <QStringList>

#include <TopoDS_Iterator.hxx>
#include <gp_Vec.hxx>

#include "../framework/Command.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/ModelShapes.hpp"

namespace mitcad {
namespace {

PlacedLook lookOf(const QJsonValue& value) {
  PlacedLook look;
  const QJsonObject listed = value.toObject();
  if (!listed.isEmpty()) {
    look.appearance = appearanceOf(listed);
    look.images = listed.value(QStringLiteral("images")).toObject();
  }
  return look;
}

QString pathOfInstance(const QJsonObject& instance) {
  QStringList steps;
  for (const QJsonValue& step : instance.value(QStringLiteral("path")).toArray()) {
    steps << step.toString();
  }
  return steps.join(QLatin1Char('/'));
}

} // namespace

std::vector<PlacedBody> placedBodiesOf(const QJsonArray& looks, const TopoDS_Shape& shape, const gp_Trsf& placement) {
  std::vector<TopoDS_Shape> shapes;
  if (shape.IsNull() || looks.isEmpty()) {
    return {};
  }
  if (looks.size() == 1) {
    shapes.push_back(shape);
  } else {
    for (TopoDS_Iterator child(shape); child.More(); child.Next()) {
      shapes.push_back(child.Value());
    }
  }
  if (shapes.size() != static_cast<std::size_t>(looks.size())) {
    return {};
  }
  std::vector<PlacedBody> bodies;
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    const QJsonObject listed = looks.at(static_cast<int>(i)).toObject();
    PlacedBody body;
    body.shape = std::make_shared<geometry::Shape>(shapes[i]);
    body.look = lookOf(listed.value(QStringLiteral("appearance")));
    for (const QJsonValue& value : listed.value(QStringLiteral("faces")).toArray()) {
      const QJsonObject painted = value.toObject();
      std::vector<int> faces;
      for (const QJsonValue& face : painted.value(QStringLiteral("faces")).toArray()) {
        faces.push_back(face.toInt());
      }
      body.faces.emplace_back(std::move(faces), lookOf(painted.value(QStringLiteral("appearance"))));
    }
    if (const std::optional<std::array<double, 3>> grain = bodyGrainOf(listed)) {
      const gp_Vec along = gp_Vec((*grain)[0], (*grain)[1], (*grain)[2]).Transformed(placement);
      body.grain = std::array<double, 3>{along.X(), along.Y(), along.Z()};
    }
    bodies.push_back(std::move(body));
  }
  return bodies;
}

bool looksHaveGrain(const QJsonArray& looks) {
  return std::any_of(looks.begin(), looks.end(),
                     [](const QJsonValue& look) { return bodyGrainOf(look.toObject()).has_value(); });
}

std::vector<PlacedBody> placedBodiesOf(const CommandContext& model, const QString& occurrence,
                                       const std::vector<gp_Trsf>& moves) {
  std::vector<PlacedBody> bodies;
  if (occurrence.isEmpty() || moves.empty()) {
    return bodies;
  }
  try {
    // The occurrence's bodies and where they are now.
    std::vector<std::pair<QString, gp_Trsf>> placed;
    // A machined occurrence's piece (mitcad#2131) shows the look of the
    // body it stands for.
    QHash<QString, QString> sources;
    for (const QJsonValue& value : model.queryArray(QStringLiteral("instances"))) {
      const QJsonObject instance = value.toObject();
      const QString path = pathOfInstance(instance);
      if (path != occurrence && !path.startsWith(occurrence + QLatin1Char('/'))) {
        continue;
      }
      if (!instance.value(QStringLiteral("visible")).toBool(true)) {
        continue;
      }
      const QString uid = instance.value(QStringLiteral("body")).toString();
      sources.insert(uid, instance.value(QStringLiteral("machined_from")).toString(uid));
      placed.emplace_back(uid, trsfOf(instance.value(QStringLiteral("transform")).toArray()));
    }
    if (placed.empty()) {
      return bodies;
    }
    QHash<QString, QJsonObject> listed;
    QSet<QString> used;
    const QStringList shown = sources.values();
    for (const QJsonValue& value : model.queryArray(QStringLiteral("bodies"))) {
      const QJsonObject body = value.toObject();
      const QString uid = body.value(QStringLiteral("uid")).toString();
      if (!shown.contains(uid)) {
        continue;
      }
      listed.insert(uid, body);
      used.insert(body.value(QStringLiteral("appearance")).toString());
      for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
        used.insert(face.toObject().value(QStringLiteral("appearance")).toString());
      }
    }
    used.remove(QString());
    QHash<QString, Appearance> known;
    if (!used.isEmpty()) {
      known = appearancesById(appearancesOf(
          model
              .query({{QStringLiteral("query"), QStringLiteral("appearances")},
                      {QStringLiteral("ids"), QJsonArray::fromStringList(QStringList(used.cbegin(), used.cend()))}})
              .toArray()));
    }
    for (const auto& [uid, at] : placed) {
      PlacedBody body;
      body.shape = model.bodyShape(uid);
      if (!body.shape) {
        continue;
      }
      body.places.clear();
      for (const gp_Trsf& move : moves) {
        body.places.push_back(move.Multiplied(at));
      }
      const QJsonObject attributes = listed.value(sources.value(uid));
      body.look.appearance = known.value(attributes.value(QStringLiteral("appearance")).toString());
      body.grain = bodyGrainOf(attributes);
      // A face named twice takes the later one, as the view's bodies do.
      std::map<int, QString> byFace;
      for (const QJsonValue& value : attributes.value(QStringLiteral("face_appearances")).toArray()) {
        const QJsonObject painted = value.toObject();
        for (const QJsonValue& name : painted.value(QStringLiteral("faces")).toArray()) {
          for (const int face : body.shape->find_faces(name.toString().toStdString())) {
            byFace[face] = painted.value(QStringLiteral("appearance")).toString();
          }
        }
      }
      std::map<QString, std::vector<int>> byAppearance;
      for (const auto& [face, id] : byFace) {
        byAppearance[id].push_back(face);
      }
      for (const auto& [id, faces] : byAppearance) {
        PlacedLook look;
        look.appearance = known.value(id);
        body.faces.emplace_back(faces, look);
      }
      bodies.push_back(std::move(body));
    }
  } catch (const std::exception&) {
    // The model cannot say now: the preview keeps its usual look.
    return {};
  }
  return bodies;
}

void resolvePlacedTextures(std::vector<PlacedBody>& bodies, const CommandHost& host) {
  const auto resolve = [&host](PlacedLook& look) {
    if (!look.appearance.hasTexture) {
      return;
    }
    if (look.images.isEmpty()) {
      host.resolveTextures(look.appearance);
      return;
    }
    // Its other maps, if any, are files with whole paths.
    resolveTextureMaps(look.appearance.texture, QString(), [&look](const QString& map) {
      return QByteArray::fromBase64(look.images.value(map).toString().toLatin1());
    });
  };
  for (PlacedBody& body : bodies) {
    resolve(body.look);
    for (auto& [faces, look] : body.faces) {
      resolve(look);
    }
  }
}

} // namespace mitcad
