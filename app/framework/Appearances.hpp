// SPDX-License-Identifier: MIT
#pragma once

// Appearances (mitcad#46): the model keeps Mitcad's library and the
// document's own appearances as physically based parameter sets
// (core/model-base/src/appearance.rs, the `appearances` query); a body names one
// by id (`set_body_appearance`), and so can single faces
// (`set_face_appearance`, mitcad#53). The shaded view colours a body or a
// face with the appearance's display colour, the rendered view uses every
// parameter and the texture. Physical materials are the model's own list
// (`steel`, ...).

#include <array>
#include <functional>
#include <optional>

#include <QByteArray>
#include <QColor>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// A map of a texture's set besides the base colour (mitcad#313): as the
// `appearances` query lists it, and the file the renderer reads.
struct AppearanceMap {
  bool present = false;  // the texture has this map
  QString path;          // relative to the design's folder or absolute
  bool embedded = false; // the image is in the design file
  QString imageSha256;   // of an embedded image
  // The image file the renderer reads (resolveTextureMaps): absolute;
  // empty when there is none, with the reason in `missing`.
  QString file = QString();
  QString missing = QString();
  // The colour channel that holds the map's values in an image that packs
  // several (mitcad#1862, the model's `channel`): 0 red, 1 green, 2 blue;
  // -1 the grey value.
  int channel = -1;
  // The map's values multiplied by it (mitcad#1874, the model's `factor`:
  // glTF's roughness and metalness factors); 1 when it has none.
  double factor = 1.0;
  // How far the displacement map's white stands above its black, mm
  // (mitcad#4093, the model's `amount`); kDefaultDisplacementAmount when
  // it has none. The displacement map only.
  double amount = 0.5;
  // Whether the views draw it. Not the height image of a set of a texture
  // source that has a normal map too (mitcad#6169): the normal map is the
  // same relief, which would show twice. It is for Print Appearance.
  bool drawn = true;

  bool operator==(const AppearanceMap& o) const {
    return present == o.present && path == o.path && embedded == o.embedded && imageSha256 == o.imageSha256 &&
           file == o.file && channel == o.channel && factor == o.factor && amount == o.amount &&
           drawn == o.drawn;
  }
  bool operator!=(const AppearanceMap& o) const { return !(*this == o); }
};

// The maps of a texture's set besides the base colour, in the order of
// AppearanceTexture::maps: the names the model uses ("normal",
// "roughness", "metalness", "occlusion"; reference/app-and-agents.md "Texture map sets";
// "displacement", mitcad#4093).
constexpr int kTextureMapCount = 5;
const std::array<const char*, kTextureMapCount>& textureMapNames();
// The index of the displacement map in AppearanceTexture::maps, and its
// amount when the model lists none (mm; the model's
// DEFAULT_DISPLACEMENT_AMOUNT).
constexpr std::size_t kDisplacementMap = 4;
constexpr double kDefaultDisplacementAmount = 0.5;

// An appearance's texture as the `appearances` query lists it (mitcad#53):
// an image for the base colour, projected onto the body, and the other
// maps of its set (mitcad#313), which share the projection.
struct AppearanceTexture {
  QJsonObject json; // as listed: sent back as it is, it keeps an embedded image
  QString path;     // the image file, relative to the design's folder or absolute
  double width = 100.0; // one repeat of the image, mm
  double height = 100.0;
  double rotation = 0.0; // radians
  bool planar = false;   // else box
  bool uv = false;       // by the body's own texture coordinates (mitcad#1862)
  bool grain = false;    // along each face's grain (mitcad#2186, render/GrainProjection.hpp)
  bool rings = false;    // around an axis (mitcad#8222, render/RingProjection.hpp)
  bool embedded = false; // the image is in the design file
  QString imageSha256;   // of an embedded image
  // The image file the renderer reads (resolveTexture): absolute; empty
  // when there is none, with the reason in `missing`.
  QString file = QString();
  QString missing = QString();
  // normal, roughness, metalness, occlusion, displacement
  // (textureMapNames()).
  std::array<AppearanceMap, kTextureMapCount> maps = {};

  // Whether the set has a base colour image (mitcad#4093: a set may have
  // only other maps).
  bool hasBase() const { return !path.isEmpty() || embedded; }
  // The colour the base colour image is multiplied by (mitcad#3712, the
  // model's `tint`), sRGB; white when it has none.
  QColor tint = QColor(Qt::white);

  bool operator==(const AppearanceTexture& o) const {
    return path == o.path && width == o.width && height == o.height && rotation == o.rotation &&
           planar == o.planar && uv == o.uv && grain == o.grain && rings == o.rings &&
           embedded == o.embedded && imageSha256 == o.imageSha256 &&
           file == o.file &&
           maps == o.maps && tint == o.tint;
  }
  bool operator!=(const AppearanceTexture& o) const { return !(*this == o); }
};

// An appearance as the `appearances` query lists it. Colours are sRGB.
struct Appearance {
  QString id;
  QString name;
  bool library = true;
  // What it is a look of (mitcad#1102): metal, plastic (General Plastic),
  // fdm_plastic, resin, wood (mitcad#1552) or other; the pickers offer a
  // material's class first.
  QString materialClass;
  QColor baseColor = QColor::fromRgbF(0.8f, 0.8f, 0.8f);
  double metalness = 0.0;
  double roughness = 0.5;
  double specular = 1.0;
  double transmission = 0.0;
  double ior = 1.5;
  double coat = 0.0;
  double coatRoughness = 0.03;
  double emission = 0.0;
  QColor emissionColor = QColor(Qt::white);
  double opacity = 1.0;
  // The texture: the rendered view draws it, the shaded view shows the
  // base colour.
  bool hasTexture = false;
  AppearanceTexture texture = AppearanceTexture();
  // The shaded view's colour (the base colour).
  QColor displayColor = baseColor;
  // Bodies that use it, and faces (body uid, face name as assigned).
  QStringList bodies;
  QVector<QPair<QString, QString>> faces = {};
  // A library look's CC0 texture set on the internet as the query lists it
  // (mitcad#4092, `online_texture`: source, asset, url, bytes, embedded,
  // ...); empty when it names none.
  QJsonObject onlineTexture = QJsonObject();

  // The same look: every parameter equal (not the name or the users).
  bool sameLook(const Appearance& other) const;
  // How opaque it is where nothing refracts, 0 to 1 (mitcad#8199: the shaded
  // view): glass stays faintly visible, as in the web page (GlbWriter::material).
  double visibleOpacity() const;
};

// The model's appearances (the `appearances` query: the library first).
QVector<Appearance> appearancesOf(const QJsonArray& query);
Appearance appearanceOf(const QJsonObject& value);
// The parameters as `create_appearance` / `edit_appearance` fields.
QJsonObject appearanceFields(const Appearance& appearance);
// By id; null for none.
const Appearance* findAppearance(const QVector<Appearance>& appearances, const QString& id);
// The appearances by id, for looking up many bodies.
QHash<QString, Appearance> appearancesById(const QVector<Appearance>& appearances);

// The way a body's own wood grain runs (mitcad#2604): the `bodies` query's
// `grain` of a body, a unit vector in its coordinates where its Build
// panel sets the grain; none otherwise (or not three finite numbers).
// Textures laid along the grain follow it (render/GrainProjection.hpp).
std::optional<std::array<double, 3>> bodyGrainOf(const QJsonObject& body);

// A preview swatch: a sphere lit by a soft sky and a light from the upper
// left, over a checkerboard that shows transmission and opacity; `size`
// device-independent pixels at the device pixel ratio. A texture's base
// colour image (mitcad#2186: the built-in woods' grain) covers the sphere
// at its real size, kSwatchSpan mm across, its width (the grain) to the
// right; without a readable image the base colour.
QImage appearanceSwatch(const Appearance& appearance, int size, qreal devicePixelRatio = 1.0);
// How much of a texture a swatch's sphere shows across (mm).
constexpr double kSwatchSpan = 250.0;

// Where swatches and the view get the bytes of an embedded texture image
// they have no file of yet (mitcad#2186: the built-in woods' and panels'
// images are the model's): appearance `id`'s image of `map` ("base_color"
// or a map's name; the `appearance_image` query). A main window sets it
// for itself (`owner`) and clears it when it goes; without one such a
// swatch shows the base colour.
using EmbeddedImageSource = std::function<QByteArray(const QString& id, const QString& map)>;
void setEmbeddedImageSource(const void* owner, EmbeddedImageSource source);
void clearEmbeddedImageSource(const void* owner);
// The base colour image file of an appearance's texture: its resolved
// `file`, else found as resolveTexture finds it (an embedded image through
// the source above); empty when there is none.
QString textureImageFile(const Appearance& appearance);

// Finds the image file of a texture for the renderer (mitcad#53): its path
// made absolute against the design's folder (empty for an unsaved design:
// a relative path is then missing), or an embedded image, written once per
// session into a temporary folder by its digest; `embeddedImage` gives its
// bytes when it is not there yet (the `appearance_image` query). Sets
// `file`, or `missing` with the reason.
void resolveTexture(AppearanceTexture& texture, const QString& documentFolder,
                    const std::function<QByteArray()>& embeddedImage);
// The same for the base colour and every map of the texture's set
// (mitcad#314), as the renderer needs them: `embeddedImage` gives the
// bytes of an embedded image of a map ("base_color", or a name of
// textureMapNames(): the `appearance_image` query's `map`). Sets each
// one's `file`, or its `missing`.
void resolveTextureMaps(AppearanceTexture& texture, const QString& documentFolder,
                        const std::function<QByteArray(const QString& map)>& embeddedImage);

// sRGB in [0, 1] as JSON and back.
QJsonArray colorJson(const QColor& color);
QColor colorOf(const QJsonValue& value);

// The model's physical materials (id, name), steel first as the default,
// then the built-in woods and panels (mitcad#1706), their names as the
// interface language shows them.
const QVector<QPair<QString, QString>>& physicalMaterials();
// The same materials with their names in English, as the model stores them
// (core/model-base/src/analysis.rs, MATERIALS, and the woods): the labels of
// a command's material choices, which the panel translates in the context
// Choice like every fixed choice (mitcad#2737; each name is marked there).
QVector<QPair<QString, QString>> physicalMaterialSources();
// Whether a built-in material is one of the woods and panels
// (mitcad#1706), which are not printed.
bool isBuiltInWood(const QString& id);

// A material's name as the interface shows it (mitcad#1689): the name of
// one of MitCad's own materials (a built-in one, or one of the base
// library's) with that id, as the model stores it in English, translated;
// any other name (one the user gave) as it is. The stored name stays the
// one commands, files, exports and logs use.
QString shownMaterialName(const QString& id, const QString& name);
// The same by the name alone, for an item known to be MitCad's own (the
// Built-in place of the libraries, or the design's copy of one).
QString shownOwnMaterialName(const QString& name);
// A material of the libraries' lists by where it lives (`place`: mitcad,
// user, project or design; `sourcePlace`: where the design's copy came
// from): Built-in, or the design's copy of a built-in item, by its name;
// the design's own by its id and name (a built-in it replaces); a library
// of the user's or the project's as stored, the names the user gave.
QString shownLibraryMaterialName(const QString& place, const QString& sourcePlace, const QString& id,
                                 const QString& name);

// The appearance a body shows, from its row of the `bodies` query: its own
// (or its source's), else the one chosen with the default material of its
// component or the root (`component_appearance`, mitcad#6570); empty for the
// default look.
inline QString shownBodyAppearance(const QJsonObject& body) {
  const QString own = body.value(QLatin1String("appearance")).toString();
  return own.isEmpty() ? body.value(QLatin1String("component_appearance")).toString() : own;
}

} // namespace mitcad
