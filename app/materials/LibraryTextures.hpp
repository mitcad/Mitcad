// SPDX-License-Identifier: MIT
#pragma once

// The library looks' textures on the internet (mitcad#4092): each library
// appearance whose surface shows names a CC0 texture set of Poly Haven or
// ambientCG (the model's table, core/model-base/src/appearance/
// online_textures.rs; the `appearances` query's `online_texture`). When a
// look becomes used in the design (set on a body, a face or a component,
// or chosen in Edit Appearances), not when it is drawn, LibraryTextures
// gets its set and embeds it in the design (`embed_library_texture`):
//
// - Fetched before on this machine: from the texture cache, without asking
//   or a request (the cache keeps a note of each set fetched whole).
// - Else, with texture sources on the internet allowed (Preferences ›
//   Textures), it is fetched in the background; the views show it when it
//   arrives.
// - Else the first time on the machine the user is asked, by the look's
//   name and the download's size; a yes allows texture sources on the
//   internet, a no leaves the look as it was and nothing is asked again
//   (TextureSettings::libraryAsked). Edit Appearances' Fetch asks again.
//
// A design that embeds its set has it on any machine and offline and never
// fetches it again. A design opened is left as it is: only a look that
// becomes used is fetched, so opening a design changes nothing in it.

#include <functional>
#include <memory>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>

#include "TextureSource.hpp"

namespace mitcad {

// A library look's set as the `appearances` query lists it
// (`online_texture`).
struct LibraryTextureSet {
  QString look;     // the library appearance's id; empty: the look names no set
  QString lookName; // its name (Wood - Walnut)
  QString source;   // polyhaven, ambientcg
  QString sourceName;
  QString asset;
  QString url;
  QString license;
  QString resolution;
  QString projection; // grain, box
  double size = 0.0;     // one repeat, mm
  double rotation = 0.0; // radians
  qint64 bytes = -1;     // the download
  bool embedded = false; // the design has it
  // Its height image (mitcad#6169): how deep its relief is, mm (0: the
  // image is flat), and whether the design's set has it.
  double amount = 0.0;
  bool heightImage = false;

  bool valid() const { return !look.isEmpty(); }
  // The set's key in the cache and among the fetches: the same set of two
  // looks is fetched once.
  QString key() const { return source + QLatin1Char('/') + asset + QLatin1Char('/') + resolution; }
};

// The set an `appearances` query entry names (invalid for none).
LibraryTextureSet libraryTextureSetOf(const QJsonObject& appearance);

// The texture of `embed_library_texture` for a set's files: each map's
// image embedded (`data`), the set's size, rotation and projection, its
// source (id, asset, resolution, licence, page). An error (a sentence)
// when an image cannot be read or is no PNG or JPEG.
QJsonObject libraryTextureJson(const LibraryTextureSet& set, const TextureFiles& files, QString* error);

// The note the cache keeps of a set fetched whole
// (`<cache>/<source>/<asset>/<resolution>/library-set.json`): its maps'
// files. readLibraryCache gives them when every file is still there, else
// empty maps.
void writeLibraryCache(const LibraryTextureSet& set, const TextureFiles& files);
TextureFiles readLibraryCache(const LibraryTextureSet& set);

// The real source of an id (polyhaven: PolyHavenTextureSource, ambientcg:
// AmbientCgTextureSource with the bridge's zip reader); null for another
// (TextureZip.cpp, the application's).
std::unique_ptr<TextureSource> makeLibraryTextureSource(const QString& id);

class LibraryTextures : public QObject {
  Q_OBJECT

public:
  // What it needs of the application; the tests give their own.
  struct Host {
    // Asks the question before the first fetch: true for yes. `sourceName`
    // and `bytes` are the set's.
    std::function<bool(const QString& lookName, const QString& sourceName, qint64 bytes)> ask;
    // Sends `embed_library_texture`; an error (a sentence) or empty.
    std::function<QString(const QString& look, const QJsonObject& texture)> embed;
    // The open design's identity (a new one for each design opened or
    // made): a set is embedded only in the design that asked for it.
    std::function<QString()> design;
    // A line for the status bar.
    std::function<void(const QString& text)> status;
    // The settings; TextureSettings::load and save when empty.
    std::function<TextureSettings()> loadSettings = {};
    std::function<void(const TextureSettings&)> saveSettings = {};
    // The source of an id (polyhaven, ambientcg): the application gives
    // makeLibraryTextureSource, the tests their own.
    std::function<std::unique_ptr<TextureSource>(const QString& id)> makeSource = {};
    // Whether looks set in the design may ask the question by themselves:
    // not in a UI test run, unless the test asks for it
    // (automaticQuestionsAllowed()).
    std::function<bool()> mayAsk = {};
    // Whether the window is free for a question and a change of the
    // design (no command panel or sketch open); always when empty. A look
    // set waits until it is, and is left when it is no longer used then (a
    // panel's preview taken back).
    std::function<bool()> ready = {};
  };

  explicit LibraryTextures(Host host, QObject* parent = nullptr);
  ~LibraryTextures() override;

  // The looks used in the open design (by bodies, faces and components)
  // and the `appearances` query: a look not used before in this design
  // that names a set it does not embed gets it. The first call for a
  // design notes what it uses and fetches nothing. Never asks or embeds
  // during the call: what it does comes later.
  void designShown(const QJsonArray& appearances, const QSet<QString>& used);
  // Edit Appearances' Fetch: the set now, asking first when texture
  // sources on the internet are not allowed (also after a no).
  void fetchNow(const LibraryTextureSet& set);
  // Print Appearance needs the set's height image (mitcad#6169): a set
  // embedded or fetched before without it is fetched again, by the same
  // consent as the others. By itself (`byUser` false) it asks once on the
  // machine and tries once; the card's button asks and tries again.
  void fetchHeightImage(const LibraryTextureSet& set, bool byUser);
  // Whether the set of `look` is being fetched, and the last fetch's error
  // for it (empty when none).
  bool fetching(const QString& look) const;
  QString failure(const QString& look) const;

  // Not in a UI test run (MITCAD_TEST_INPUT, MITCAD_TEST_SYNC=1 or
  // MITCAD_TEST_LOG_URLS=1), unless MITCAD_TEST_LIBRARY_TEXTURES=1.
  static bool automaticQuestionsAllowed();

signals:
  // A fetch started, ended or failed: Edit Appearances shows it.
  void changed();

private:
  // A look set in `design`: requested once the window is ready, if the
  // design still uses it.
  void requestIfUsed(const LibraryTextureSet& set, const QString& design);
  // `height`: with its height image, which a set from before lacks.
  void request(const LibraryTextureSet& set, bool byUser, bool height = false);
  void fetch(const LibraryTextureSet& set, bool height);
  void arrived(const LibraryTextureSet& set, const TextureFiles& files, const QString& error);
  void embed(const LibraryTextureSet& set, const TextureFiles& files);
  TextureSettings settings() const;
  void save(const TextureSettings& settings) const;
  TextureSource* source(const QString& id);

  Host m_host;
  QString m_design;          // the design designShown saw last
  QSet<QString> m_used;      // the looks it used then
  // The fetches under way by set key, with the looks waiting for each and
  // the design they are for.
  struct Waiting {
    LibraryTextureSet set;
    QString design;
    bool height = false; // its height image is what is wanted
  };
  QHash<QString, std::vector<Waiting>> m_fetches;
  QHash<QString, QString> m_failures; // by look
  std::vector<std::unique_ptr<TextureSource>> m_sources;
  // While the question is open, the requests that come meanwhile.
  struct Deferred {
    LibraryTextureSet set;
    bool byUser = false;
    bool height = false;
  };
  bool m_asking = false;
  std::vector<Deferred> m_deferred;
};

} // namespace mitcad
