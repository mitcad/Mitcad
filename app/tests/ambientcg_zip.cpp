// SPDX-License-Identifier: MIT
// ambientCG's texture sets unpacked with the bridge's zip reader
// (mitcad#6302), as the application does: a set's zip is opened, which
// reads it whole, once however many maps it has (it was opened again for
// its listing and for each map); the reader's checks hold in the opened
// zip: a name that would leave the folder is left out, and a map whose
// checksum is wrong, or that declares far more than its bytes can hold, is
// refused with the map named. Such a set leaves none of its maps in the
// cache: fetched again with a sound zip, the server is asked and every map
// comes (mitcad#6307). No network: a fake fetcher answers with the
// zip. The names' endings, the cache and the other errors are
// ambientcg_source.cpp's.
#include "StoredZip.hpp"
#include "bundled_test.hpp"
#include "materials/AmbientCgTextureSource.hpp"
#include "materials/TextureFetcher.hpp"
#include "materials/TextureSource.hpp"
#include "mitcad_bridge/lib.h"

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QList>
#include <QObject>
#include <QPair>
#include <QString>
#include <QTemporaryDir>
#include <QThread>
#include <QUrl>

#include <cstdint>
#include <cstdio>
#include <memory>
#include <utility>

namespace {

using Files = QList<QPair<QString, QByteArray>>;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "ambientcg_zip.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Answers every request with the same bytes.
class OneAnswerFetcher : public mitcad::TextureFetcher {
public:
  // `asked` counts the requests.
  OneAnswerFetcher(QByteArray answer, int* asked) : m_answer(std::move(answer)), m_asked(asked) {}

  void get(const QUrl&, qint64, QObject* context, Progress, Done done) override {
    ++*m_asked;
    mitcad::TextureReply reply;
    reply.data = m_answer;
    reply.status = 200;
    later(context, [reply, done] { done(reply); });
  }

private:
  QByteArray m_answer;
  int* m_asked;
};

struct Fetched {
  mitcad::TextureFiles files;
  QString error;
  std::uint64_t opened = 0; // zips the bridge opened meanwhile
  int asked = 0;            // requests to the server
};

// The set `asset` fetched in 2K, `zip` its download.
Fetched fetchSet(const QString& asset, const QByteArray& zip) {
  Fetched fetched;
  mitcad::AmbientCgTextureSource source(mitcad::openTextureZip,
                                        std::make_unique<OneAnswerFetcher>(zip, &fetched.asked));
  mitcad::TextureAsset wanted;
  wanted.id = asset;
  bool done = false;
  QObject context;
  const std::uint64_t before = mitcad::zip_opens();
  source.fetch(wanted, QStringLiteral("2k"), &context, {},
               [&fetched, &done](const mitcad::TextureFiles& files, const QString& error) {
                 fetched.files = files;
                 fetched.error = error;
                 done = true;
               });
  QElapsedTimer timer;
  timer.start();
  while (!done && timer.elapsed() < 20000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(1);
  }
  CHECK(done);
  fetched.opened = mitcad::zip_opens() - before;
  return fetched;
}

QByteArray readFile(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// The name of a set's image in its zip.
QString imageName(const QString& asset, const char* ending) {
  return QStringLiteral("%1_2K-JPG_%2.jpg").arg(asset, QLatin1String(ending));
}

// The zip opened once for a set of one map and for one of all six, each
// map whole; from the cache, not at all.
void openedOnce() {
  const QList<QPair<const char*, const char*>> endings{{"Color", "base_color"},
                                                       {"NormalGL", "normal"},
                                                       {"Roughness", "roughness"},
                                                       {"Metalness", "metalness"},
                                                       {"AmbientOcclusion", "occlusion"},
                                                       {"Displacement", "displacement"}};
  for (const qsizetype maps : {qsizetype(1), endings.size()}) {
    const QString asset = QStringLiteral("Metal%1").arg(maps);
    Files zipped{{imageName(asset, "NormalDX"), QByteArray("not taken")},
                 {asset + QStringLiteral("_2K-JPG.mtlx"), QByteArray("<materialx/>")}};
    for (qsizetype i = 0; i < maps; ++i) {
      zipped.append({imageName(asset, endings.at(i).first), QByteArray("the image ") + endings.at(i).second});
    }
    const QByteArray zip = mitcad::storedzip::zipOf(zipped);
    const Fetched fetched = fetchSet(asset, zip);
    std::printf("a set of %d map(s): opened %d time(s)\n", static_cast<int>(maps), static_cast<int>(fetched.opened));
    CHECK(fetched.opened == 1);
    CHECK(fetched.error.isEmpty());
    CHECK(fetched.files.maps.size() == maps);
    for (qsizetype i = 0; i < maps; ++i) {
      const char* map = endings.at(i).second;
      CHECK(readFile(fetched.files.maps.value(QLatin1String(map))) == QByteArray("the image ") + map);
    }
    const Fetched again = fetchSet(asset, zip);
    CHECK(again.opened == 0);
    CHECK(again.asked == 0);
    CHECK(again.files.maps == fetched.files.maps);
  }
}

// What the reader refuses, in the zip opened once.
void refused(const QString& cache) {
  // A name that would leave the folder is no file of the set.
  const QString outside = QStringLiteral("Outside");
  const Fetched left = fetchSet(
      outside, mitcad::storedzip::zipOf({{QStringLiteral("../") + imageName(outside, "Color"), QByteArray("outside")},
                                         {imageName(outside, "Roughness"), QByteArray("inside")}}));
  CHECK(left.opened == 1);
  CHECK(left.files.maps.isEmpty());
  CHECK(left.error == QStringLiteral("ambientCG sent no base color image of Outside."));
  CHECK(!QFileInfo::exists(cache + QStringLiteral("/ambientcg/Outside/") + imageName(outside, "Color")));
  CHECK(!QFileInfo::exists(cache + QStringLiteral("/ambientcg/Outside/2k/") + imageName(outside, "Color")));

  // The directory's checksum (16) and size (24) of the second map.
  const QList<QPair<QString, QPair<qsizetype, std::uint32_t>>> damages{
      {QStringLiteral("Checksum"), {16, mitcad::storedzip::crc32(QByteArray("another"))}},
      {QStringLiteral("Size"), {24, 0x7FFFFFFFu}}};
  for (const auto& [asset, field] : damages) {
    const QString normal = imageName(asset, "NormalGL");
    const QByteArray whole = mitcad::storedzip::zipOf(
        {{imageName(asset, "Color"), QByteArray("the color")}, {normal, QByteArray("the normals")}});
    const Fetched damaged =
        fetchSet(asset, mitcad::storedzip::withDirectoryField(whole, normal, field.first, field.second));
    CHECK(damaged.opened == 1);
    CHECK(damaged.files.maps.isEmpty());
    CHECK(damaged.error.startsWith(
        QStringLiteral("The normal image of ambientCG's %1 could not be unpacked: ").arg(asset)));
    // The map before it is not kept either.
    CHECK(QDir(cache + QStringLiteral("/ambientcg/%1/2k").arg(asset))
              .entryList(QDir::AllEntries | QDir::NoDotAndDotDot)
              .isEmpty());
    const Fetched sound = fetchSet(asset, whole);
    CHECK(sound.asked == 1);
    CHECK(sound.error.isEmpty());
    CHECK(sound.files.maps.size() == 2);
    CHECK(readFile(sound.files.maps.value(QStringLiteral("base_color"))) == QByteArray("the color"));
    CHECK(readFile(sound.files.maps.value(QStringLiteral("normal"))) == QByteArray("the normals"));
  }

  // No zip at all: the reader's reason.
  const Fetched none = fetchSet(QStringLiteral("Nothing"), QByteArray("not a zip"));
  CHECK(none.opened == 1);
  CHECK(none.files.maps.isEmpty());
  CHECK(none.error.contains(QStringLiteral("not a zip file")));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(ambientcg_zip) {
  QCoreApplication app(argc, argv);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString cache = directory.filePath(QStringLiteral("cache"));
  qputenv("MITCAD_TEXTURES_DIR", cache.toUtf8());
  openedOnce();
  refused(cache);
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("ambientCG zip tests passed\n");
  return 0;
}
