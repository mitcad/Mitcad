// SPDX-License-Identifier: MIT
#pragma once

// ambientCG (https://ambientcg.com) as the source of the library looks'
// texture sets that Poly Haven does not have (mitcad#4092,
// LibraryTextures): CC0 sets, one zip of the maps per resolution and
// format (`https://ambientcg.com/get?file=<asset>_2K-JPG.zip`, no key).
// Only fetch() is used: the source is not offered in Edit Appearances'
// selector (not in textureSourceRegistry()), so it searches nothing. A
// set is fetched once: the zip's maps are unpacked into the texture cache
// and the zip is not kept, and later fetches read the cache.
//
// The zip's maps by their names' endings: `_Color` the base colour,
// `_NormalGL` the normal map (the OpenGL one; `_NormalDX` is left out),
// `_Roughness`, `_Metalness`, `_AmbientOcclusion`; the displacement map,
// the previews and the material files are left out.

#include <functional>
#include <memory>

#include <QMap>
#include <QString>
#include <QStringList>

#include "TextureFetcher.hpp"
#include "TextureSource.hpp"

namespace mitcad {

// Reads a zip file: its files' names, and one file written out. An error
// is a sentence; empty when it went well.
struct TextureZip {
  std::function<QStringList(const QString& zip, QString* error)> list;
  std::function<QString(const QString& zip, const QString& name, const QString& target)> extract;
};

// The bridge's zip reader (TextureZip.cpp, the application's: the unit
// tests give a zip reader of their own).
TextureZip bridgeTextureZip();

// The map of a zip entry of an ambientCG set (a name of
// textureSetMapNames()), empty for the files that are not taken.
QString ambientCgMapOf(const QString& entry);

class AmbientCgTextureSource : public TextureSource {
  Q_OBJECT

public:
  // `fetcher` null: makeTextureFetcher().
  explicit AmbientCgTextureSource(TextureZip zip, std::unique_ptr<TextureFetcher> fetcher = nullptr,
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
  // The maps unpacked before into `folder`, empty when there are none.
  static QMap<QString, QString> unpacked(const QString& folder, const QString& asset, const QString& resolution);

  TextureZip m_zip;
  std::unique_ptr<TextureFetcher> m_fetcher;
};

} // namespace mitcad
