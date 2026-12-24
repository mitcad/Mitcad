// SPDX-License-Identifier: MIT
#pragma once

// ambientCG (https://ambientcg.com) as the source of the library looks'
// texture sets that Poly Haven does not have (mitcad#4092,
// LibraryTextures): CC0 sets, one zip of the maps per resolution and
// format (`https://ambientcg.com/get?file=<asset>_2K-JPG.zip`, no key).
// Only fetch() is used: the source is not offered in Edit Appearances'
// selector (not in textureSourceRegistry()), so it searches nothing. A
// set is fetched once: the zip's maps are unpacked into the texture cache
// and the zip is not kept, and later fetches read the cache. Only a set
// unpacked whole is kept there, with a note of its maps
// (`unpacked-set.json`, mitcad#6307): when a map cannot be unpacked, none
// of the set's maps stay, and the next fetch downloads it again.
//
// The zip's maps by their names' endings: `_Color` the base colour,
// `_NormalGL` the normal map (the OpenGL one; `_NormalDX` is left out),
// `_Roughness`, `_Metalness`, `_AmbientOcclusion`, `_Displacement` the
// height image (mitcad#6169); the previews and the material files are left
// out. A set kept from before the height image was taken is fetched once
// more for it; one that has none is not asked for again.

#include <functional>
#include <memory>

#include <QMap>
#include <QString>
#include <QStringList>

#include "TextureFetcher.hpp"
#include "TextureSource.hpp"

namespace mitcad {

// An opened zip: its files' names, and one file written out (an error is a
// sentence; empty when it went well). It stays open as long as `extract`
// or a copy of it lives.
struct TextureZip {
  QStringList names;
  std::function<QString(const QString& name, const QString& target)> extract;
};

// Opens a zip file, once for all its files: a set is tens of megabytes,
// read whole each time it is opened (mitcad#6302). `error` is a sentence
// when it cannot be read, and the zip is then empty.
using TextureZipOpener = std::function<TextureZip(const QString& zip, QString* error)>;

// The bridge's zip reader as a TextureZipOpener (TextureZip.cpp, the
// application's: the unit tests give a zip reader of their own).
TextureZip openTextureZip(const QString& zip, QString* error);

// The map of a zip entry of an ambientCG set (a name of
// textureSetMapNames()), empty for the files that are not taken.
QString ambientCgMapOf(const QString& entry);

class AmbientCgTextureSource : public TextureSource {
  Q_OBJECT

public:
  // `fetcher` null: makeTextureFetcher().
  explicit AmbientCgTextureSource(TextureZipOpener openZip, std::unique_ptr<TextureFetcher> fetcher = nullptr,
                                  QObject* parent = nullptr);
  ~AmbientCgTextureSource() override;

  QString id() const override { return QStringLiteral("ambientcg"); }
  QString name() const override { return QStringLiteral("ambientCG"); }
  QString attribution() const override;
  bool usesNetwork() const override { return true; }

  // Not searched (see above): no categories, no assets, no thumbnails.
  void categories(QObject* context, CategoriesDone done) override;
  void search(const QString& text, const QString& category, QObject* context, SearchDone done) override;
  void thumbnail(const TextureAsset& asset, int size, QObject* context, ThumbnailDone done) override;
  // The set's maps in `resolution` (`1k`, `2k`, ...) as JPEG files in the
  // texture cache; the asset's `bytes` of that resolution, when known, is
  // the zip's size the download may not pass by much.
  void fetch(const TextureAsset& asset, const QString& resolution, QObject* context, FetchProgress progress,
             FetchDone done) override;

  // The zip's address (tests' fake fetchers answer it).
  static QString zipUrl(const QString& asset, const QString& resolution);

private:
  // A failed request as a sentence.
  static QString errorText(const TextureReply& reply);
  // The maps of the set unpacked whole into `folder` before, by its note;
  // empty without the note or when one of them is gone. `heightSought`:
  // whether its zip was looked through for a height image (mitcad#6169).
  static QMap<QString, QString> unpacked(const QString& folder, bool* heightSought);

  TextureZipOpener m_openZip;
  std::unique_ptr<TextureFetcher> m_fetcher;
};

} // namespace mitcad
