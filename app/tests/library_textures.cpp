// SPDX-License-Identifier: MIT
// The library looks' textures on the internet (mitcad#4092), without the
// network or the model: a look that becomes used in the design asks once
// on the machine (by its name and the download's size), is fetched by a
// fake source, kept in the texture cache with its note and embedded
// (embed_library_texture's texture: every map's data, the set's size,
// rotation, projection and source); a second design takes it from the
// cache without asking or fetching; a design opened is left as it is; a
// no asks nothing more until Fetch Texture; a test run asks nothing.
#include "UnitTests.hpp"
#include <cmath>
#include <cstdio>
#include <functional>
#include <memory>
#include <utility>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QTemporaryDir>
#include <QThread>

#include "materials/LibraryTextures.hpp"
#include "materials/TextureSource.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_textures.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Walnut's images turned a quarter turn (its grain runs along their
// height), radians.
constexpr double kQuarterTurn = 1.5707963267948966;

void waitFor(const std::function<bool()>& done, int ms = 10000) {
  QElapsedTimer timer;
  timer.start();
  while (!done() && timer.elapsed() < ms) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(2);
  }
}

// Lets queued calls run, for checks that nothing happened. A request goes
// through two of them (the use, then the source's answer); no timer runs
// here.
void settle() {
  for (int round = 0; round < 5; ++round) {
    QCoreApplication::processEvents();
  }
}

QByteArray jpeg(const QColor& color) {
  QImage image(8, 8, QImage::Format_RGB32);
  image.fill(color);
  QByteArray bytes;
  QBuffer buffer(&bytes);
  buffer.open(QIODevice::WriteOnly);
  CHECK(image.save(&buffer, "JPEG"));
  return bytes;
}

// A source that "downloads" a base colour, a normal and a roughness image
// into the texture cache, as the real ones keep their files.
class FakeSource : public TextureSource {
public:
  FakeSource(QString sourceId, int* fetches, const bool* height)
      : m_id(std::move(sourceId)), m_fetches(fetches), m_height(height) {}

  QString id() const override { return m_id; }
  QString name() const override { return m_id; }
  bool usesNetwork() const override { return true; }
  void categories(QObject* context, CategoriesDone done) override {
    deliver(context, [done] { done(QStringList(), QString()); });
  }
  void search(const QString&, const QString&, QObject* context, SearchDone done) override {
    deliver(context, [done] { done(QVector<TextureAsset>(), QString()); });
  }
  void thumbnail(const TextureAsset&, int, QObject* context, ThumbnailDone done) override {
    deliver(context, [done] { done(QImage()); });
  }
  void fetch(const TextureAsset& asset, const QString& resolution, QObject* context, FetchProgress,
             FetchDone done) override {
    ++*m_fetches;
    const QString folder = textureAssetFolder(m_id, asset.id, resolution);
    QDir().mkpath(folder);
    TextureFiles files;
    files.resolution = resolution;
    const struct {
      const char* map;
      const char* file;
      QColor color;
    } images[] = {{"base_color", "diff.jpg", QColor(110, 74, 48)},
                  {"normal", "nor_gl.jpg", QColor(128, 128, 255)},
                  {"roughness", "rough.jpg", QColor(140, 140, 140)},
                  {"displacement", "disp.jpg", QColor(90, 90, 90)}};
    for (const auto& image : images) {
      if (!*m_height && QLatin1String(image.map) == QLatin1String("displacement")) {
        continue;
      }
      const QString path = folder + QLatin1Char('/') + asset.id + QLatin1Char('_') + QLatin1String(image.file);
      QFile file(path);
      CHECK(file.open(QIODevice::WriteOnly));
      file.write(jpeg(image.color));
      files.maps.insert(QLatin1String(image.map), path);
    }
    deliver(context, [done, files] { done(files, QString()); });
  }

private:
  QString m_id;
  int* m_fetches;
  const bool* m_height; // whether the sets have a height image
};

QJsonObject look(const QString& id, const QString& name, const QString& source, const QString& asset,
                 const QString& projection, double rotation, double bytes, bool embedded) {
  return {{QStringLiteral("id"), id},
          {QStringLiteral("name"), name},
          {QStringLiteral("library"), true},
          {QStringLiteral("online_texture"),
           QJsonObject{{QStringLiteral("source"), source},
                       {QStringLiteral("source_name"), source == QLatin1String("polyhaven") ? QStringLiteral("Poly Haven")
                                                                                          : QStringLiteral("ambientCG")},
                       {QStringLiteral("asset"), asset},
                       {QStringLiteral("url"), QStringLiteral("https://example.test/") + asset},
                       {QStringLiteral("license"), QStringLiteral("CC0-1.0")},
                       {QStringLiteral("resolution"), QStringLiteral("2k")},
                       {QStringLiteral("size"), QJsonArray{1800.0, 1800.0}},
                       {QStringLiteral("rotation"), rotation},
                       {QStringLiteral("projection"), projection},
                       {QStringLiteral("bytes"), bytes},
                       {QStringLiteral("amount"), 0.3},
                       {QStringLiteral("height_image"), false},
                       {QStringLiteral("embedded"), embedded}}}};
}

// The `appearances` query as the tests need it: walnut, satin steel and
// copper with sets, a paint without.
QJsonArray appearances(bool walnutEmbedded = false) {
  return QJsonArray{
      look(QStringLiteral("wood_walnut"), QStringLiteral("Wood - Walnut"), QStringLiteral("polyhaven"),
           QStringLiteral("walnut_veneer"), QStringLiteral("grain"), kQuarterTurn, 8411289.0, walnutEmbedded),
      look(QStringLiteral("steel_satin"), QStringLiteral("Steel - Satin"), QStringLiteral("ambientcg"),
           QStringLiteral("Metal009"), QStringLiteral("box"), 0.0, 16660145.0, false),
      look(QStringLiteral("copper"), QStringLiteral("Copper"), QStringLiteral("ambientcg"),
           QStringLiteral("Metal047A"), QStringLiteral("box"), 0.0, 13373190.0, false),
      QJsonObject{{QStringLiteral("id"), QStringLiteral("paint_red")},
                  {QStringLiteral("name"), QStringLiteral("Paint - Red")},
                  {QStringLiteral("library"), true}}};
}

QSet<QString> used(std::initializer_list<const char*> ids) {
  QSet<QString> set;
  for (const char* id : ids) {
    set.insert(QLatin1String(id));
  }
  return set;
}

// The application's side, recorded.
struct Machine {
  TextureSettings settings;
  bool answer = true;
  bool mayAsk = true;
  int asked = 0;
  QString askedName;
  qint64 askedBytes = 0;
  int fetches = 0;
  bool height = true;
  QString design = QStringLiteral("design 1");
  QStringList embedded;
  QJsonObject lastTexture;

  LibraryTextures::Host host() {
    LibraryTextures::Host host;
    host.ask = [this](const QString& name, const QString&, qint64 bytes) {
      ++asked;
      askedName = name;
      askedBytes = bytes;
      return answer;
    };
    host.embed = [this](const QString& id, const QJsonObject& texture) {
      embedded << id;
      lastTexture = texture;
      return QString();
    };
    host.design = [this] { return design; };
    host.status = [](const QString&) {};
    host.loadSettings = [this] { return settings; };
    host.saveSettings = [this](const TextureSettings& saved) { settings = saved; };
    host.makeSource = [this](const QString& id) { return std::make_unique<FakeSource>(id, &fetches, &height); };
    host.mayAsk = [this] { return mayAsk; };
    return host;
  }
};

void parseTests() {
  const LibraryTextureSet set = libraryTextureSetOf(appearances().at(0).toObject());
  CHECK(set.valid());
  CHECK(set.look == QStringLiteral("wood_walnut"));
  CHECK(set.lookName == QStringLiteral("Wood - Walnut"));
  CHECK(set.sourceName == QStringLiteral("Poly Haven"));
  CHECK(set.size == 1800.0);
  CHECK(set.bytes == 8411289);
  CHECK(set.key() == QStringLiteral("polyhaven/walnut_veneer/2k"));
  CHECK(!libraryTextureSetOf(appearances().at(3).toObject()).valid());
  // A design's own appearance names none, even with the field.
  QJsonObject own = appearances().at(0).toObject();
  own.insert(QStringLiteral("library"), false);
  CHECK(!libraryTextureSetOf(own).valid());
}

void flowTests() {
  Machine machine;
  LibraryTextures textures(machine.host());
  // The design as opened: noted, nothing fetched.
  textures.designShown(appearances(), used({}));
  settle();
  CHECK(machine.asked == 0);
  // Walnut set on a body: asked once, by the name and the download.
  textures.designShown(appearances(), used({"wood_walnut"}));
  waitFor([&] { return !machine.embedded.isEmpty(); });
  CHECK(machine.asked == 1);
  CHECK(machine.askedName == QStringLiteral("Wood - Walnut"));
  CHECK(machine.askedBytes == 8411289);
  CHECK(machine.settings.libraryAsked);
  CHECK(machine.settings.allowNetwork);
  CHECK(machine.fetches == 1);
  CHECK(machine.embedded == QStringList{QStringLiteral("wood_walnut")});
  // The texture embedded: every map's image as data, laid as the set says.
  const QJsonObject& texture = machine.lastTexture;
  CHECK(!texture.value(QStringLiteral("data")).toString().isEmpty());
  CHECK(!texture.value(QStringLiteral("normal")).toObject().value(QStringLiteral("data")).toString().isEmpty());
  CHECK(!texture.value(QStringLiteral("roughness")).toObject().value(QStringLiteral("data")).toString().isEmpty());
  CHECK(texture.value(QStringLiteral("projection")).toString() == QStringLiteral("grain"));
  // The height image with the depth of its relief (mitcad#6169).
  const QJsonObject height = texture.value(QStringLiteral("displacement")).toObject();
  CHECK(!height.value(QStringLiteral("data")).toString().isEmpty());
  CHECK(height.value(QStringLiteral("amount")).toDouble() == 0.3);
  CHECK(std::abs(texture.value(QStringLiteral("rotation")).toDouble() - kQuarterTurn) < 1e-9);
  CHECK(texture.value(QStringLiteral("size")).toArray() == (QJsonArray{1800.0, 1800.0}));
  const QJsonObject source = texture.value(QStringLiteral("source")).toObject();
  CHECK(source.value(QStringLiteral("id")).toString() == QStringLiteral("polyhaven"));
  CHECK(source.value(QStringLiteral("asset")).toString() == QStringLiteral("walnut_veneer"));
  CHECK(source.value(QStringLiteral("resolution")).toString() == QStringLiteral("2k"));
  CHECK(source.value(QStringLiteral("license")).toString() == QStringLiteral("CC0-1.0"));
  // The cache keeps a note of the set.
  const LibraryTextureSet walnut = libraryTextureSetOf(appearances().at(0).toObject());
  CHECK(readLibraryCache(walnut).maps.size() == 4);
  CHECK(!textures.fetching(QStringLiteral("wood_walnut")));
  CHECK(textures.failure(QStringLiteral("wood_walnut")).isEmpty());

  // A second design opened with walnut: left as it is.
  machine.design = QStringLiteral("design 2");
  textures.designShown(appearances(), used({"wood_walnut"}));
  settle();
  CHECK(machine.embedded.size() == 1);
  // Walnut set again in it: from the cache, no question, no fetch.
  textures.designShown(appearances(), used({}));
  textures.designShown(appearances(), used({"wood_walnut"}));
  waitFor([&] { return machine.embedded.size() == 2; });
  CHECK(machine.embedded.size() == 2);
  CHECK(machine.asked == 1);
  CHECK(machine.fetches == 1);
  // A design that embeds it already gets nothing.
  machine.design = QStringLiteral("design 3");
  textures.designShown(appearances(true), used({}));
  textures.designShown(appearances(true), used({"wood_walnut"}));
  settle();
  CHECK(machine.embedded.size() == 2);
  // A look without a set (a gloss paint) gets nothing.
  textures.designShown(appearances(true), used({"wood_walnut", "paint_red"}));
  settle();
  CHECK(machine.embedded.size() == 2);
  // Allowed now: another look is fetched without a question.
  textures.designShown(appearances(true), used({"wood_walnut", "paint_red", "steel_satin"}));
  waitFor([&] { return machine.embedded.size() == 3; });
  CHECK(machine.asked == 1);
  CHECK(machine.fetches == 2);
  CHECK(machine.embedded.last() == QStringLiteral("steel_satin"));
  CHECK(machine.lastTexture.value(QStringLiteral("projection")).toString() == QStringLiteral("box"));
}

void refusalTests() {
  Machine machine;
  machine.answer = false;
  LibraryTextures textures(machine.host());
  textures.designShown(appearances(), used({}));
  textures.designShown(appearances(), used({"steel_satin"}));
  waitFor([&] { return machine.asked == 1; });
  settle();
  // No: today's look, nothing fetched, and the answer kept.
  CHECK(machine.asked == 1);
  CHECK(machine.fetches == 0);
  CHECK(machine.embedded.isEmpty());
  CHECK(machine.settings.libraryAsked);
  CHECK(!machine.settings.allowNetwork);
  // No further questions for other looks.
  textures.designShown(appearances(), used({"steel_satin", "copper"}));
  settle();
  CHECK(machine.asked == 1);
  CHECK(machine.fetches == 0);
  // Fetch Texture in Edit Appearances asks again; a yes fetches.
  machine.answer = true;
  textures.fetchNow(libraryTextureSetOf(appearances().at(2).toObject()));
  waitFor([&] { return !machine.embedded.isEmpty(); });
  CHECK(machine.asked == 2);
  CHECK(machine.settings.allowNetwork);
  CHECK(machine.embedded == QStringList{QStringLiteral("copper")});
}

// Print Appearance asks for the height image (mitcad#6169): a set fetched
// before without it is fetched again, by the same consent; a set from the
// cache that has it is embedded at once.
void heightImageTests() {
  Machine machine;
  machine.height = false; // a set of the time before
  LibraryTextures textures(machine.host());
  const LibraryTextureSet walnut = libraryTextureSetOf(appearances(true).at(0).toObject());
  CHECK(walnut.embedded);
  CHECK(!walnut.heightImage);
  CHECK(walnut.amount == 0.3);
  textures.fetchNow(walnut);
  waitFor([&] { return machine.embedded.size() == 1; });
  CHECK(readLibraryCache(walnut).maps.size() == 3);
  machine.height = true;
  textures.fetchHeightImage(walnut, false);
  CHECK(textures.fetching(QStringLiteral("wood_walnut")));
  waitFor([&] { return machine.embedded.size() == 2; });
  CHECK(machine.fetches == 2);
  CHECK(machine.asked == 1);
  CHECK(machine.lastTexture.contains(QStringLiteral("displacement")));
  CHECK(textures.failure(QStringLiteral("wood_walnut")).isEmpty());
  // In another design: from the cache.
  machine.design = QStringLiteral("design 2");
  textures.fetchHeightImage(walnut, false);
  waitFor([&] { return machine.embedded.size() == 3; });
  CHECK(machine.fetches == 2);
  // A design that has it needs nothing.
  LibraryTextureSet whole = walnut;
  whole.heightImage = true;
  textures.fetchHeightImage(whole, true);
  settle();
  CHECK(machine.embedded.size() == 3);
  // A source without one: said once, not tried again by itself.
  machine.height = false;
  const LibraryTextureSet steel = libraryTextureSetOf(appearances().at(1).toObject());
  textures.fetchHeightImage(steel, false);
  waitFor([&] { return machine.embedded.size() == 4; });
  CHECK(!textures.failure(QStringLiteral("steel_satin")).isEmpty());
  textures.fetchHeightImage(steel, false);
  settle();
  CHECK(machine.fetches == 3);
}

void testRunTests() {
  // In a UI test run a look set asks nothing by itself.
  Machine machine;
  machine.mayAsk = false;
  LibraryTextures textures(machine.host());
  textures.designShown(appearances(), used({}));
  textures.designShown(appearances(), used({"copper"}));
  settle();
  CHECK(machine.asked == 0);
  CHECK(machine.fetches == 0);
  CHECK(!machine.settings.libraryAsked);
}

} // namespace

int libraryTexturesTests() {
  QTemporaryDir dir;
  CHECK(dir.isValid());
  const QByteArray previous = qgetenv("MITCAD_TEXTURES_DIR");
  parseTests();
  qputenv("MITCAD_TEXTURES_DIR", dir.filePath(QStringLiteral("flow")).toUtf8());
  flowTests();
  qputenv("MITCAD_TEXTURES_DIR", dir.filePath(QStringLiteral("refusal")).toUtf8());
  refusalTests();
  qputenv("MITCAD_TEXTURES_DIR", dir.filePath(QStringLiteral("height-image")).toUtf8());
  heightImageTests();
  qputenv("MITCAD_TEXTURES_DIR", dir.filePath(QStringLiteral("test-run")).toUtf8());
  testRunTests();
  if (previous.isNull()) {
    qunsetenv("MITCAD_TEXTURES_DIR");
  } else {
    qputenv("MITCAD_TEXTURES_DIR", previous);
  }
  return failures;
}
MITCAD_UNIT_TEST(libraryTexturesTests);
