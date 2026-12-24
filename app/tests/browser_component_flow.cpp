// SPDX-License-Identifier: MIT
// The web browser component's first use with a local manifest (mitcad#1579):
// a package (a zip of a component's folder) and an update manifest listing
// it, signed by mitcad-release with a key of the test's own; the manifest's
// offer read through the bridge, the package verified (signature, size,
// SHA-256), unpacked, checked and made the one in use, its helper made
// executable; a tampered package, a manifest signed with another key and
// another interface refused, nothing of them left; an older installed
// component replaced for the next start as Tutorials does for one too old
// to show tutorials (mitcad#2842); the same on a thread of the pool, as
// the application installs, and one stopped on the way (mitcad#6292), of
// which nothing stays; the package opened once however many files it has,
// and its files' names, checksums and declared sizes still checked
// (mitcad#6299). No network: the
// application's download (BrowserComponentDownload) is what fetches these
// files from the release.
//
// Usage: test_browser_component_flow <mitcad-release>

#include <cstdint>
#include <exception>
#include <cstdio>
#include <optional>
#include <utility>

#include <QBuffer>
#include <QByteArray>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QProcess>
#include <QProcessEnvironment>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QThread>
#include <QThreadPool>

#include "StoredZip.hpp"
#include "framework/Json.hpp"
#include "mitcad_bridge/lib.h"
#include "webbrowser/BrowserComponent.hpp"
#include "webbrowser/BrowserComponentInstall.hpp"
#include "webbrowser/ComponentBrowserHost.hpp"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_component_flow.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::storedzip::crc32;
using mitcad::storedzip::withDirectoryField;
using mitcad::storedzip::zipOf;

const QString kPlatform = QStringLiteral("linux-x64");
const QString kVersion = QStringLiteral("2026.1110.900");
const QString kCef = QStringLiteral("156.0.27+ga10dae3+chromium-156.0.8078.88");
// Test keys (Ed25519 seeds), never a release's.
const QString kKey = QStringLiteral("1111111111111111111111111111111111111111111111111111111111111111");
const QString kOtherKey = QStringLiteral("2222222222222222222222222222222222222222222222222222222222222222");

QByteArray componentJson(int abi, const QString& version) {
  return QJsonDocument(QJsonObject{{QStringLiteral("abi"), abi},
                                   {QStringLiteral("version"), version},
                                   {QStringLiteral("cef"), kCef},
                                   {QStringLiteral("platform"), kPlatform},
                                   {QStringLiteral("module"), QStringLiteral("mitcad-webbrowser.so")},
                                   {QStringLiteral("executables"),
                                    QJsonArray{QStringLiteral("mitcad-webbrowser-helper")}}})
      .toJson();
}

bool writeFile(const QString& path, const QByteArray& content) {
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write(content) == content.size();
}

QByteArray readFile(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

void checkSelectedWebModels(const QDir& work) {
  const QByteArray gltf(R"({
    "asset":{"version":"2.0"},
    "buffers":[{"uri":"./mesh/vertices%20data.bin","byteLength":60}],
    "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24}],
    "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                  "min":[0,0,0],"max":[1,1,0]},
                 {"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}],
    "images":[{"uri":"textures/tile.png"}],
    "textures":[{"source":0}],
    "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
    "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}]}],
    "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0
  })");
  // Triangle positions and corresponding texture coordinates.
  const QByteArray vertices = QByteArray::fromHex(
      "0000000000000000000000000000803f0000000000000000000000000000803f00000000"
      "00000000000000000000803f00000000000000000000803f");
  QImage image(1, 1, QImage::Format_ARGB32);
  image.fill(Qt::blue);
  QByteArray texture;
  QBuffer textureFile(&texture);
  CHECK(textureFile.open(QIODevice::WriteOnly));
  CHECK(image.save(&textureFile, "PNG"));
  const QString model = QStringLiteral("selection/part.gltf");
  const QString mesh = QStringLiteral("selection/mesh/vertices data.bin");
  const QString color = QStringLiteral("selection/textures/tile.png");
  const QString skipped = QStringLiteral("other/part.gltf");
  const QString archive = work.filePath(QStringLiteral("models.zip"));
  CHECK(writeFile(archive, zipOf({{model, gltf}, {mesh, vertices}, {color, texture},
                                 {skipped, gltf}, {QStringLiteral("readme.txt"), QByteArray("Parts")}})));
  const QDir root(work.filePath(QStringLiteral("selected")));
  const QByteArray archivePath = archive.toUtf8();
  const QByteArray selection = QJsonDocument(QJsonArray{model}).toJson(QJsonDocument::Compact);
  const QByteArray rootPath = root.path().toUtf8();
  try {
    const QJsonArray listing = mitcad::parseJson(mitcad::zip_list(mitcad::rustStr(archivePath))).array();
    CHECK(listing.size() == 5);
    CHECK(!root.exists());
    mitcad::zip_web_extract(mitcad::rustStr(archivePath), mitcad::rustStr(selection), mitcad::rustStr(rootPath));
    CHECK(readFile(root.filePath(model)) == gltf);
    CHECK(readFile(root.filePath(mesh)) == vertices);
    CHECK(readFile(root.filePath(color)) == texture);
    CHECK(!QFileInfo::exists(root.filePath(skipped)));
    CHECK(!QFileInfo::exists(root.filePath(QStringLiteral("readme.txt"))));

    const QDir waiting(work.filePath(QStringLiteral("waiting")));
    CHECK(QDir().mkdir(waiting.path()));
    const QString kept = waiting.filePath(QStringLiteral("part.gltf"));
    CHECK(QFile::copy(root.filePath(model), kept));
    const QByteArray source = root.filePath(model).toUtf8();
    const QByteArray target = kept.toUtf8();
    mitcad::copy_web_gltf_resources(mitcad::rustStr(source), mitcad::rustStr(target));
    CHECK(readFile(waiting.filePath(QStringLiteral("mesh/vertices data.bin"))) == vertices);
    CHECK(readFile(waiting.filePath(QStringLiteral("textures/tile.png"))) == texture);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "selected web models test failed: %s\n", error.what());
    ++failures;
  }
}

// mitcad-release with the key `key` in its environment: its output, or
// empty when it failed.
QByteArray release(const QString& tool, const QString& key, const QStringList& arguments) {
  QProcess process;
  QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
  environment.insert(QStringLiteral("MITCAD_RELEASE_KEY"), key);
  environment.remove(QStringLiteral("MITCAD_RELEASE_KEY_FILE"));
  process.setProcessEnvironment(environment);
  process.start(tool, arguments);
  if (!process.waitForFinished(60000) || process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0) {
    std::fprintf(stderr, "mitcad-release %s failed: %s\n", qPrintable(arguments.join(QLatin1Char(' '))),
                 process.readAllStandardError().constData());
    return QByteArray();
  }
  return process.readAllStandardOutput();
}

// A manifest listing `zip` as the package `version` of interface `abi`,
// signed with `key`.
QByteArray manifestFor(const QString& tool, const QString& key, const QString& zip, int abi, const QString& version,
                       const QString& out) {
  const QString fingerprint =
      QString::fromLatin1(QCryptographicHash::hash("module and CEF", QCryptographicHash::Sha256).toHex());
  const QByteArray output = release(
      tool, key,
      {QStringLiteral("manifest"), QStringLiteral("--version"), QStringLiteral("0.60.0"), QStringLiteral("--notes"),
       QStringLiteral("https://example.invalid/releases/tag/v0.60.0"), QStringLiteral("--browser"), kPlatform,
       QString::number(abi), version, kCef, fingerprint, zip,
       QStringLiteral("https://example.invalid/mitcad-browser-%1-linux-x64.zip").arg(version), QStringLiteral("--out"),
       out});
  return output.isEmpty() ? QByteArray() : readFile(out);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(browser_component_flow) {
  QCoreApplication app(argc, argv);
  if (argc != 2) {
    std::fprintf(stderr, "usage: test_browser_component_flow <mitcad-release>\n");
    return 2;
  }
  const QString tool = QString::fromLocal8Bit(argv[1]);
  qunsetenv("MITCAD_BROWSER_COMPONENT_DIR");
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QDir work(directory.path());
  checkSelectedWebModels(work);
  const int abi = mitcad::kComponentBrowserAbi;
  const QString keys = QString::fromLatin1(release(tool, kKey, {QStringLiteral("public-key")})).trimmed();
  CHECK(keys.size() == 64);

  // The package: a component's folder as the build stages it.
  const QByteArray package = zipOf({{QStringLiteral("component.json"), componentJson(abi, kVersion)},
                                    {QStringLiteral("mitcad-webbrowser.so"), QByteArray("the module")},
                                    {QStringLiteral("mitcad-webbrowser-helper"), QByteArray("the helper")},
                                    {QStringLiteral("locales/en-US.pak"), QByteArray("a locale")}});
  const QString zip = work.filePath(QStringLiteral("package.zip"));
  CHECK(writeFile(zip, package));
  const QByteArray manifest = manifestFor(tool, kKey, zip, abi, kVersion, work.filePath(QStringLiteral("m.json")));
  CHECK(!manifest.isEmpty());

  // The first use: nothing installed, the offer read, the package installed.
  const QString root = work.filePath(QStringLiteral("components"));
  QString problem;
  CHECK(!mitcad::installedBrowserComponent(root, &problem));
  QString error;
  const mitcad::BrowserOffer offer = mitcad::checkBrowserManifest(manifest, keys, kPlatform, abi, QString(), &error);
  CHECK(offer.status == mitcad::BrowserOffer::Status::Available);
  CHECK(offer.version == kVersion && offer.cef == kCef && offer.size == package.size());
  CHECK(mitcad::installBrowserPackage(manifest, keys, kPlatform, abi, offer, zip, root, &error));
  const std::optional<mitcad::BrowserComponentInfo> installed = mitcad::installedBrowserComponent(root, &problem);
  CHECK(installed && installed->version == kVersion && installed->abi == abi);
  CHECK(installed && readFile(QDir(installed->folder).filePath(QStringLiteral("mitcad-webbrowser.so"))) ==
                         QByteArray("the module"));
  CHECK(installed && QFileInfo::exists(QDir(installed->folder).filePath(QStringLiteral("locales/en-US.pak"))));
#ifndef Q_OS_WIN
  CHECK(installed && QFileInfo(QDir(installed->folder).filePath(QStringLiteral("mitcad-webbrowser-helper")))
                         .isExecutable());
#endif
  CHECK(!QFileInfo::exists(QDir(root).filePath(kVersion + QStringLiteral(".partial"))));
  // Installed: nothing newer offered.
  CHECK(mitcad::checkBrowserManifest(manifest, keys, kPlatform, abi, kVersion, &error).status ==
        mitcad::BrowserOffer::Status::Current);

  // Tutorials with an installed component of this interface that is too
  // old to show tutorials (mitcad#2842): the manifest checked for its
  // version offers the newer package, which is verified, installed beside
  // it and made the one of the next start; the one this run loaded stays.
  {
    const QString olderVersion = QStringLiteral("2026.1101.100");
    const QString olderZip = work.filePath(QStringLiteral("older.zip"));
    CHECK(writeFile(olderZip, zipOf({{QStringLiteral("component.json"), componentJson(abi, olderVersion)},
                                     {QStringLiteral("mitcad-webbrowser.so"), QByteArray("the older module")}})));
    const QByteArray olderManifest =
        manifestFor(tool, kKey, olderZip, abi, olderVersion, work.filePath(QStringLiteral("older.json")));
    const QString replacedRoot = work.filePath(QStringLiteral("replaced"));
    const mitcad::BrowserOffer first =
        mitcad::checkBrowserManifest(olderManifest, keys, kPlatform, abi, QString(), &error);
    CHECK(mitcad::installBrowserPackage(olderManifest, keys, kPlatform, abi, first, olderZip, replacedRoot, &error));
    const std::optional<mitcad::BrowserComponentInfo> inUse = mitcad::installedBrowserComponent(replacedRoot, &problem);
    CHECK(inUse && inUse->version == olderVersion);
    const mitcad::BrowserOffer newer = mitcad::checkBrowserManifest(manifest, keys, kPlatform, abi, olderVersion, &error);
    CHECK(newer.status == mitcad::BrowserOffer::Status::Available && newer.version == kVersion);
    CHECK(mitcad::tutorialComponentRecovery(newer) == mitcad::TutorialComponentRecovery::Replace);
    CHECK(mitcad::installBrowserPackage(manifest, keys, kPlatform, abi, newer, zip, replacedRoot, &error));
    const std::optional<mitcad::BrowserComponentInfo> next = mitcad::installedBrowserComponent(replacedRoot, &problem);
    CHECK(next && next->version == kVersion);
    CHECK(mitcad::removeOldBrowserComponents(replacedRoot, olderVersion) == 0);
    CHECK(QFileInfo(QDir(replacedRoot).filePath(olderVersion)).isDir());
    // Asked again with the new one installed: nothing newer.
    CHECK(mitcad::tutorialComponentRecovery(mitcad::checkBrowserManifest(manifest, keys, kPlatform, abi, kVersion,
                                                                         &error)) ==
          mitcad::TutorialComponentRecovery::NoneNewer);
    // The older manifest offers nothing newer than the one in use: it stays
    // refused for tutorials.
    CHECK(mitcad::tutorialComponentRecovery(mitcad::checkBrowserManifest(olderManifest, keys, kPlatform, abi,
                                                                         olderVersion, &error)) ==
          mitcad::TutorialComponentRecovery::NoneNewer);
    // A manifest not signed with the trusted key: not checked, nothing
    // installed of it.
    const QByteArray forgedNewer =
        manifestFor(tool, kOtherKey, zip, abi, kVersion, work.filePath(QStringLiteral("forged-newer.json")));
    CHECK(mitcad::tutorialComponentRecovery(mitcad::checkBrowserManifest(forgedNewer, keys, kPlatform, abi,
                                                                         olderVersion, &error)) ==
          mitcad::TutorialComponentRecovery::Unchecked);
  }

  // On a thread of the pool, as the application installs (mitcad#6292): an
  // installation stopped after its second file leaves the one in use and
  // nothing of its own; the next one, not stopped, installs the package, and
  // the older versions but the one in use this run are removed there too.
  {
    const QString poolRoot = work.filePath(QStringLiteral("pool"));
    const QString loadedVersion = QStringLiteral("2026.1101.200");
    const QString oldestVersion = QStringLiteral("2026.1001.100");
    for (const QString& version : {oldestVersion, loadedVersion}) {
      const QDir folder(QDir(poolRoot).filePath(version));
      CHECK(QDir().mkpath(folder.path()));
      CHECK(writeFile(folder.filePath(QStringLiteral("component.json")), componentJson(abi, version)));
      CHECK(writeFile(folder.filePath(QStringLiteral("mitcad-webbrowser.so")), QByteArray("an older module")));
    }
    CHECK(mitcad::activateBrowserComponent(poolRoot, loadedVersion, &error));
    const QThread* const testThread = QThread::currentThread();
    bool onPool = false;
    int asked = 0;
    bool stoppedInstalled = true;
    QString stoppedError;
    QThreadPool::globalInstance()->start([&] {
      onPool = QThread::currentThread() != testThread;
      stoppedInstalled = mitcad::installBrowserPackage(manifest, keys, kPlatform, abi, offer, zip, poolRoot,
                                                       &stoppedError, [&asked] { return ++asked > 2; });
    });
    CHECK(QThreadPool::globalInstance()->waitForDone(60000));
    CHECK(onPool);
    CHECK(!stoppedInstalled && asked == 3 && !stoppedError.isEmpty());
    CHECK(!QFileInfo::exists(QDir(poolRoot).filePath(kVersion)));
    CHECK(!QFileInfo::exists(QDir(poolRoot).filePath(kVersion + QStringLiteral(".partial"))));
    const std::optional<mitcad::BrowserComponentInfo> kept = mitcad::installedBrowserComponent(poolRoot, &problem);
    CHECK(kept && kept->version == loadedVersion);

    bool poolInstalled = false;
    int removed = 0;
    QString poolError;
    QThreadPool::globalInstance()->start([&] {
      poolInstalled = mitcad::installBrowserPackage(manifest, keys, kPlatform, abi, offer, zip, poolRoot, &poolError,
                                                    [] { return false; });
      removed = mitcad::removeOldBrowserComponents(poolRoot, loadedVersion);
    });
    CHECK(QThreadPool::globalInstance()->waitForDone(60000));
    CHECK(poolInstalled && poolError.isEmpty());
    const std::optional<mitcad::BrowserComponentInfo> next = mitcad::installedBrowserComponent(poolRoot, &problem);
    CHECK(next && next->version == kVersion);
    CHECK(removed == 1 && !QFileInfo::exists(QDir(poolRoot).filePath(oldestVersion)));
    CHECK(QFileInfo(QDir(poolRoot).filePath(loadedVersion)).isDir());
  }

  // Another interface: refused before any download, with the published ones.
  const mitcad::BrowserOffer other = mitcad::checkBrowserManifest(manifest, keys, kPlatform, abi + 1, QString(), &error);
  CHECK(other.status == mitcad::BrowserOffer::Status::OtherInterface && other.abis == QList<int>{abi});
  // No package for the platform.
  CHECK(mitcad::checkBrowserManifest(manifest, keys, QStringLiteral("windows-x64"), abi, QString(), &error).status ==
        mitcad::BrowserOffer::Status::None);

  // A package changed after signing: refused, nothing installed of it.
  const QString freshRoot = work.filePath(QStringLiteral("fresh"));
  QByteArray tampered = package;
  tampered[tampered.size() / 2] = static_cast<char>(tampered[tampered.size() / 2] ^ 0x5A);
  const QString tamperedZip = work.filePath(QStringLiteral("tampered.zip"));
  CHECK(writeFile(tamperedZip, tampered));
  error.clear();
  CHECK(!mitcad::installBrowserPackage(manifest, keys, kPlatform, abi, offer, tamperedZip, freshRoot, &error));
  CHECK(!error.isEmpty());
  CHECK(!mitcad::installedBrowserComponent(freshRoot, &problem));
  CHECK(!QFileInfo::exists(QDir(freshRoot).filePath(kVersion)));
  CHECK(!QFileInfo::exists(QDir(freshRoot).filePath(kVersion + QStringLiteral(".partial"))));

  // A manifest signed with another key than the trusted one: no offer.
  const QByteArray forged =
      manifestFor(tool, kOtherKey, zip, abi, kVersion, work.filePath(QStringLiteral("forged.json")));
  CHECK(!forged.isEmpty());
  error.clear();
  CHECK(mitcad::checkBrowserManifest(forged, keys, kPlatform, abi, QString(), &error).status ==
        mitcad::BrowserOffer::Status::Invalid);
  CHECK(!error.isEmpty());
  CHECK(!mitcad::installBrowserPackage(forged, keys, kPlatform, abi, offer, zip, freshRoot, &error));

  // A package whose component.json is of another interface than its entry.
  const QByteArray mismatched = zipOf({{QStringLiteral("component.json"), componentJson(abi + 1, kVersion)},
                                       {QStringLiteral("mitcad-webbrowser.so"), QByteArray("the module")}});
  const QString mismatchedZip = work.filePath(QStringLiteral("mismatched.zip"));
  CHECK(writeFile(mismatchedZip, mismatched));
  const QByteArray mismatchedManifest =
      manifestFor(tool, kKey, mismatchedZip, abi, kVersion, work.filePath(QStringLiteral("mismatched.json")));
  const mitcad::BrowserOffer mismatchedOffer =
      mitcad::checkBrowserManifest(mismatchedManifest, keys, kPlatform, abi, QString(), &error);
  CHECK(!mitcad::installBrowserPackage(mismatchedManifest, keys, kPlatform, abi, mismatchedOffer, mismatchedZip,
                                       freshRoot, &error));
  CHECK(!QFileInfo::exists(QDir(freshRoot).filePath(kVersion)));
  CHECK(!QFileInfo::exists(QDir(freshRoot).filePath(kVersion + QStringLiteral(".partial"))));

  // The package is read once for an installation, however many files it has
  // (mitcad#6299: it was read again for each), and every file of it is there.
  // `packed` signed and installed into the new folder `name`: whether it was,
  // with the reason in `error`.
  const auto installSigned = [&](const QByteArray& packed, const QString& name) {
    const QString file = work.filePath(name + QStringLiteral(".zip"));
    CHECK(writeFile(file, packed));
    const QByteArray signedManifest =
        manifestFor(tool, kKey, file, abi, kVersion, work.filePath(name + QStringLiteral(".json")));
    error.clear();
    const mitcad::BrowserOffer packedOffer =
        mitcad::checkBrowserManifest(signedManifest, keys, kPlatform, abi, QString(), &error);
    CHECK(packedOffer.status == mitcad::BrowserOffer::Status::Available);
    return mitcad::installBrowserPackage(signedManifest, keys, kPlatform, abi, packedOffer, file, work.filePath(name),
                                         &error);
  };
  const QList<QPair<QString, QByteArray>> smallest{
      {QStringLiteral("component.json"), componentJson(abi, kVersion)},
      {QStringLiteral("mitcad-webbrowser.so"), QByteArray("the module")}};
  for (const int locales : {1, 200}) {
    QList<QPair<QString, QByteArray>> files = smallest;
    for (int i = 0; i < locales; ++i) {
      files.append({QStringLiteral("locales/%1.pak").arg(i), QByteArray("locale ") + QByteArray::number(i)});
    }
    const QString name = QStringLiteral("locales-%1").arg(locales);
    const std::uint64_t before = mitcad::zip_opens();
    CHECK(installSigned(zipOf(files), name));
    const std::uint64_t opened = mitcad::zip_opens() - before;
    std::printf("a package of %d files: opened %d time(s)\n", static_cast<int>(files.size()),
                static_cast<int>(opened));
    CHECK(opened == 1);
    const QDir folder(QDir(work.filePath(name)).filePath(kVersion));
    for (const auto& [path, content] : std::as_const(files)) {
      CHECK(readFile(folder.filePath(path)) == content);
    }
  }

  // The checks of each file hold in the opened package: a name that would
  // leave the folder is left out; a file whose checksum is wrong, or that
  // declares far more than its bytes can hold, refuses the package although
  // it is signed, and nothing of it stays.
  {
    QList<QPair<QString, QByteArray>> files = smallest;
    files.append({QStringLiteral("../outside.pak"), QByteArray("outside")});
    CHECK(installSigned(zipOf(files), QStringLiteral("outside")));
    const QDir outsideRoot(work.filePath(QStringLiteral("outside")));
    CHECK(QFileInfo::exists(outsideRoot.filePath(kVersion + QStringLiteral("/mitcad-webbrowser.so"))));
    CHECK(!QFileInfo::exists(outsideRoot.filePath(QStringLiteral("outside.pak"))));

    const QString locale = QStringLiteral("locales/en-US.pak");
    files = smallest;
    files.append({locale, QByteArray("a locale")});
    const QByteArray whole = zipOf(files);
    const QList<QPair<QString, QByteArray>> damaged{
        {QStringLiteral("checksum"), withDirectoryField(whole, locale, 16, crc32(QByteArray("another")))},
        {QStringLiteral("size"), withDirectoryField(whole, locale, 24, 0x7FFFFFFFu)}};
    for (const auto& [name, packed] : damaged) {
      CHECK(!installSigned(packed, name));
      CHECK(error.startsWith(QStringLiteral("The web browser component's package could not be unpacked:")));
      const QDir damagedRoot(work.filePath(name));
      CHECK(!QFileInfo::exists(damagedRoot.filePath(kVersion)));
      CHECK(!QFileInfo::exists(damagedRoot.filePath(kVersion + QStringLiteral(".partial"))));
    }
  }

  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("browser component flow tests passed\n");
  return 0;
}
