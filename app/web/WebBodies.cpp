// SPDX-License-Identifier: MIT
// The bodies of the web page and of File › Export's glTF types
// (web/WebPage.hpp, pageBodies): the visible bodies as placed, each meshed
// once on a copy of its shape, with their appearances. Apart from the page
// itself so that `mitcad-cli export` (mitcad#2210) builds it with the glTF
// writer and without the page's viewer and result store.
#include "web/WebPage.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <map>
#include <memory>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <QDebug>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPair>
#include <QSet>
#include <QVector>

#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

#include "framework/Appearances.hpp"
#include "framework/Command.hpp"
#include "mitcad/io/mesh.hpp"
#include "render/RenderBatch.hpp"
#include "render/RenderMesh.hpp"
#include "web/WebGlb.hpp"

namespace mitcad::web {

namespace {

// A doubly curved face gets about this many triangles at most (as the
// export's Medium refinement, io::MeshOptions): a large dome meshes a
// little coarser rather than taking millions of triangles.
constexpr std::size_t kFaceTriangles = 20000;

// The `instances` query's path: an array of occurrence uids or a text.
QString pathText(const QJsonValue& value) {
  if (value.isString()) {
    return value.toString();
  }
  QStringList uids;
  for (const QJsonValue& uid : value.toArray()) {
    uids << uid.toString();
  }
  return uids.join(QLatin1Char('/'));
}

// A placement of the model's queries (3 or 4 rows of 4 numbers) as a
// row-major 3 x 4 matrix.
std::array<double, 12> transformOf(const QJsonArray& rows) {
  std::array<double, 12> m{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0};
  if (rows.size() < 3) {
    return m;
  }
  for (int r = 0; r < 3; ++r) {
    const QJsonArray row = rows.at(r).toArray();
    for (int c = 0; c < 4; ++c) {
      m[static_cast<std::size_t>(r * 4 + c)] = row.at(c).toDouble(m[static_cast<std::size_t>(r * 4 + c)]);
    }
  }
  return m;
}

// A body's mesh for the page, on a copy of its shape. A face that cannot be
// triangulated at the deviation and angle asked for is meshed as the final
// render meshes a face without triangles (render::meshOf), and a warning says
// so: its surface's kind for a person, its names in the log (mitcad#8122).
render::MeshData bodyMeshOf(const geometry::Shape& shape, const io::MeshOptions& meshing, const QString& uid,
                            const QString& name, QStringList& warnings) {
  const TopoDS_Shape meshed = io::triangulate(shape.occt(), meshing);
  std::vector<io::FaceError> missed;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(meshed, TopAbs_FACE, faces);
  for (int f = 1; f <= faces.Extent(); ++f) {
    const TopoDS_Face& face = TopoDS::Face(faces(f));
    TopLoc_Location location;
    if (BRep_Tool::Triangulation(face, location).IsNull()) {
      missed.push_back(io::untriangulated_face(meshed, face));
    }
  }
  render::MeshData mesh = render::meshOf(meshed);
  for (const io::FaceError& error : missed) {
    const int index = error.index();
    const bool drawn = index >= 0 && static_cast<std::size_t>(index) < mesh.faceTriangles.size() &&
                       mesh.faceTriangles[static_cast<std::size_t>(index)] > 0;
    const QString surface = QString::fromStdString(error.surface());
    warnings << (drawn ? QObject::tr("%1: a face could not be meshed exactly (its surface: %2) and is coarser than asked")
                       : QObject::tr("%1: a face could not be meshed (its surface: %2) and is missing"))
                    .arg(name, surface);
    QStringList names;
    if (index >= 0 && index < shape.face_count()) {
      for (const std::string& known : shape.face_names(index)) {
        names << QString::fromStdString(known);
      }
    }
    qWarning().noquote() << QStringLiteral("Page mesh: %1: face %2 (%3; %4) %5")
                                .arg(uid)
                                .arg(index)
                                .arg(names.join(QStringLiteral(", ")), surface,
                                     drawn ? QStringLiteral("meshed coarser") : QStringLiteral("missing"));
  }
  return mesh;
}

} // namespace

std::vector<PageBody> pageBodies(const CommandContext& context, const PageOptions& options, QStringList& warnings) {
  // The appearances with their textures' image files (as the view and the
  // final render find them).
  QHash<QString, Appearance> known = appearancesById(appearancesOf(context.queryArray(QStringLiteral("appearances"))));
  const QJsonArray bodiesListed = context.queryArray(QStringLiteral("bodies"));
  // Only of the appearances in use: the library's woods and panels have
  // textures too (mitcad#2186).
  QSet<QString> used;
  for (const QJsonValue& value : bodiesListed) {
    const QJsonObject body = value.toObject();
    used.insert(body.value(QStringLiteral("appearance")).toString());
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      used.insert(face.toObject().value(QStringLiteral("appearance")).toString());
    }
  }
  for (Appearance& appearance : known) {
    if (appearance.hasTexture && used.contains(appearance.id)) {
      const QString id = appearance.id;
      resolveTextureMaps(appearance.texture, options.designFolder, [&context, id](const QString& map) {
        try {
          return QByteArray::fromBase64(context
                                            .queryObject({{QStringLiteral("query"), QStringLiteral("appearance_image")},
                                                          {QStringLiteral("id"), id},
                                                          {QStringLiteral("map"), map}})
                                            .value(QStringLiteral("data"))
                                            .toString()
                                            .toLatin1());
        } catch (const std::exception&) {
          return QByteArray();
        }
      });
    }
  }
  QHash<QString, QString> lookOf;
  QHash<QString, std::array<double, 3>> grainOf;
  QHash<QString, QString> nameOf;
  QHash<QString, QVector<QPair<QStringList, QString>>> faceAppearances;
  for (const QJsonValue& value : bodiesListed) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    nameOf.insert(uid, body.value(QStringLiteral("name")).toString(uid));
    lookOf.insert(uid, body.value(QStringLiteral("appearance")).toString());
    if (const std::optional<std::array<double, 3>> grain = bodyGrainOf(body)) {
      grainOf.insert(uid, *grain);
    }
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      QStringList names;
      for (const QJsonValue& name : face.toObject().value(QStringLiteral("faces")).toArray()) {
        names << name.toString();
      }
      faceAppearances[uid].append({names, face.toObject().value(QStringLiteral("appearance")).toString()});
    }
  }
  const auto materialOf = [&known](const QString& id) {
    // An unknown id (an imported one) or none: the default look.
    const auto appearance = known.constFind(id);
    render::MaterialData material =
        render::materialOf(appearance != known.cend() ? appearance.value() : Appearance());
    // Named in the files that keep names (glTF, mitcad#1826).
    if (appearance != known.cend()) {
      material.name = appearance.value().name.toStdString();
    }
    return material;
  };

  // The visible bodies as placed; each body meshed once, on a copy of its
  // shape (io::triangulate), its faces in the shape's order.
  const io::MeshOptions meshing{options.linearDeflection, options.angularDeflection, false, kFaceTriangles,
                                false, false};
  std::map<QString, std::shared_ptr<const render::MeshData>> meshes;
  std::map<QString, std::vector<render::FaceMaterial>> faceMaterials;
  std::vector<PageBody> bodies;
  // The visible placements; for File › Export those the view shows: in
  // the isolation while Isolate is on (mitcad#4280, the `instances`
  // query's `shown`).
  QJsonObject placed{{QStringLiteral("query"), QStringLiteral("instances")}};
  if (options.followIsolate) {
    placed.insert(QStringLiteral("shown"), true);
  }
  for (const QJsonValue& value : context.query(placed).toArray()) {
    const QJsonObject instance = value.toObject();
    if (!options.references && instance.value(QStringLiteral("reference")).toBool()) {
      continue;
    }
    const QString uid = instance.value(QStringLiteral("body")).toString();
    auto mesh = meshes.find(uid);
    if (mesh == meshes.end()) {
      std::shared_ptr<const render::MeshData> made;
      std::vector<render::FaceMaterial> faces;
      if (const std::shared_ptr<geometry::Shape> shape = context.bodyShape(uid)) {
        // A body that cannot be meshed is left out, and the page says so.
        try {
          made = std::make_shared<const render::MeshData>(
              bodyMeshOf(*shape, meshing, uid, nameOf.value(uid, uid), warnings));
        } catch (const Standard_Failure& failure) {
          warnings << QObject::tr("%1 is left out: it cannot be meshed (%2)")
                          .arg(nameOf.value(uid, uid), QString::fromUtf8(failure.what()));
        } catch (const std::exception& e) {
          warnings << QObject::tr("%1 is left out: it cannot be meshed (%2)")
                          .arg(nameOf.value(uid, uid), QString::fromUtf8(e.what()));
        }
        // The faces with appearances of their own by their names, grouped
        // by appearance (a face named twice takes the later one).
        std::map<int, QString> byFace;
        for (const auto& [names, id] : faceAppearances.value(uid)) {
          for (const QString& name : names) {
            for (const int face : shape->find_faces(name.toStdString())) {
              byFace[face] = id;
            }
          }
        }
        std::map<QString, std::vector<std::uint32_t>> byAppearance;
        for (const auto& [face, id] : byFace) {
          if (face >= 0) {
            byAppearance[id].push_back(static_cast<std::uint32_t>(face));
          }
        }
        for (const auto& [id, list] : byAppearance) {
          render::FaceMaterial group;
          group.faces = list;
          group.material = materialOf(id);
          faces.push_back(std::move(group));
        }
      }
      faceMaterials[uid] = std::move(faces);
      mesh = meshes.emplace(uid, made).first;
    }
    if (!mesh->second && options.whole) {
      throw std::runtime_error(QObject::tr("%1 cannot be meshed").arg(nameOf.value(uid, uid)).toStdString());
    }
    if (!mesh->second || mesh->second->indices.empty()) {
      continue;
    }
    PageBody body;
    body.uid = uid;
    body.name = instance.value(QStringLiteral("name")).toString(nameOf.value(uid, uid));
    body.occurrence = pathText(instance.value(QStringLiteral("path")));
    body.mesh = mesh->second;
    body.transform = transformOf(instance.value(QStringLiteral("transform")).toArray());
    body.material = materialOf(lookOf.value(uid));
    body.faces = faceMaterials[uid];
    if (const auto grain = grainOf.constFind(uid); grain != grainOf.cend()) {
      body.grain = grain.value(); // a Build panel's own grain (mitcad#2604)
    }
    bodies.push_back(std::move(body));
  }
  // Textures of the page's bodies whose images are missing (the view shows
  // their base colour).
  std::vector<Appearance> looks;
  for (const auto& [uid, made] : meshes) {
    if (!made) {
      continue;
    }
    QStringList ids{lookOf.value(uid)};
    for (const QPair<QStringList, QString>& group : faceAppearances.value(uid)) {
      ids << group.second;
    }
    for (const QString& id : std::as_const(ids)) {
      if (known.contains(id)) {
        looks.push_back(known.value(id));
      }
    }
  }
  std::vector<const Appearance*> lookPointers;
  for (const Appearance& look : looks) {
    lookPointers.push_back(&look);
  }
  warnings += render::missingTextures(lookPointers);
  return bodies;
}

} // namespace mitcad::web
