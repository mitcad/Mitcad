// SPDX-License-Identifier: MIT
// A Community component's kept picture asked again (mitcad#4684,
// cloud/LibraryPreviews.hpp) against a small HTTP server of the test's own:
// a first fetch keeps the picture and its validators; a kept one is not
// asked for unless asked again (Update); asked again, the ETag goes as
// If-None-Match, else Last-Modified as If-Modified-Since; a 304 keeps the
// file, a 200 replaces it; without validators Update fetches it again; a
// failed fetch (an error, or no picture) keeps the old file.
// Then the sign-in and the refusals (mitcad#7304): the account's sign-in
// goes to the service's own address only, not to another host and not
// along a redirect to one, renewed once when refused; after a 429 nothing is
// asked for before its Retry-After has passed, in another window neither,
// then every waiting picture once, those shown first; one that answered 500
// is asked for again by Update, not as its tile is listed again.
#include "UnitTests.hpp"
#include "cloud/LibraryPreviews.hpp"

#include <algorithm>
#include <cstdio>
#include <functional>
#include <memory>
#include <utility>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QDateTime>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QHostAddress>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QLocale>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTemporaryDir>
#include <QTimer>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_previews.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

using Headers = QHash<QByteArray, QByteArray>; // lower-case names

// What the server sends for a request.
struct Served {
  int status = 200;
  QList<std::pair<QByteArray, QByteArray>> headers;
  QByteArray body;
};

// One answer per connection, then the connection closed; every request's
// headers, path and time kept.
class PictureServer {
public:
  PictureServer() {
    m_clock.start();
    m_server.listen(QHostAddress::LocalHost, 0);
    QObject::connect(&m_server, &QTcpServer::newConnection, &m_server, [this] { accept(); });
  }
  bool listening() const { return m_server.isListening(); }
  QString service() const { return QStringLiteral("http://127.0.0.1:%1").arg(m_server.serverPort()); }
  QString address(const QString& component = QStringLiteral("c")) const {
    return service() + QStringLiteral("/api/v1/libraries/l/components/%1/preview").arg(component);
  }

  std::function<Served(const Headers&)> answer;
  QList<Headers> requests;
  QStringList paths;    // of the requests
  QList<qint64> times;  // of the requests, in milliseconds

private:
  void accept() {
    while (QTcpSocket* socket = m_server.nextPendingConnection()) {
      auto received = std::make_shared<QByteArray>();
      QObject::connect(socket, &QTcpSocket::disconnected, socket, &QObject::deleteLater);
      QObject::connect(socket, &QTcpSocket::readyRead, socket, [this, socket, received] {
        received->append(socket->readAll());
        const qsizetype end = received->indexOf("\r\n\r\n");
        if (end < 0) {
          return;
        }
        Headers headers;
        const QList<QByteArray> lines = received->left(end).split('\n');
        for (qsizetype i = 1; i < lines.size(); ++i) {
          const QByteArray line = lines.at(i).trimmed();
          const qsizetype colon = line.indexOf(':');
          if (colon > 0) {
            headers.insert(line.left(colon).trimmed().toLower(), line.mid(colon + 1).trimmed());
          }
        }
        paths << QString::fromLatin1(lines.first().split(' ').value(1));
        times << m_clock.elapsed();
        received->clear();
        requests << headers;
        const Served served = answer ? answer(headers) : Served{404, {}, {}};
        QByteArray out = "HTTP/1.1 " + QByteArray::number(served.status) + " Answer\r\n";
        for (const auto& header : served.headers) {
          out += header.first + ": " + header.second + "\r\n";
        }
        out += "Content-Length: " + QByteArray::number(served.body.size()) + "\r\nConnection: close\r\n\r\n";
        out += served.body;
        socket->write(out);
        socket->disconnectFromHost();
      });
    }
  }

  QTcpServer m_server;
  QElapsedTimer m_clock;
};

QByteArray png(int width, int height, const QColor& colour) {
  QImage image(width, height, QImage::Format_RGB32);
  image.fill(colour);
  QByteArray data;
  QBuffer buffer(&data);
  buffer.open(QIODevice::WriteOnly);
  image.save(&buffer, "PNG");
  return data;
}

QByteArray contents(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

struct Fetched {
  bool told = false;
  QString path;
  bool written = false;
};

// One fetch, waited for (at most 15 seconds).
Fetched fetchNow(LibraryPreviews& previews, const QString& address, const QString& path, bool again) {
  auto fetched = std::make_shared<Fetched>();
  QEventLoop loop;
  previews.fetch(address, path, QStringLiteral("l/c"), again, [fetched, &loop](const QString& kept, bool written) {
    fetched->told = true;
    fetched->path = kept;
    fetched->written = written;
    loop.quit();
  });
  if (!fetched->told) {
    QTimer::singleShot(15000, &loop, &QEventLoop::quit);
    loop.exec();
  }
  return *fetched;
}

// The picture with an ETag the server honours, as MitCad Cloud's preview
// endpoint does.
Served withEtag(const Headers& request, const QByteArray& picture, const QByteArray& etag) {
  if (request.value("if-none-match") == etag) {
    return {304, {{"ETag", etag}}, {}};
  }
  return {200, {{"Content-Type", "image/png"}, {"ETag", etag}}, picture};
}

void etagTests() {
  PictureServer server;
  CHECK(server.listening());
  QTemporaryDir dir;
  CHECK(dir.isValid());
  const QString path = dir.filePath(QStringLiteral("library-previews/first.png"));
  CHECK(LibraryPreviews::validatorsPath(path) == dir.filePath(QStringLiteral("library-previews/first.json")));
  LibraryPreviews previews;
  const QByteArray white = png(8, 6, Qt::white);
  const QByteArray blue = png(10, 6, Qt::blue);
  QByteArray served = white;
  QByteArray etag = "\"white\"";
  server.answer = [&](const Headers& request) { return withEtag(request, served, etag); };

  // A first fetch: kept with its ETag, no condition sent.
  Fetched fetched = fetchNow(previews, server.address(), path, false);
  CHECK(fetched.told && fetched.path == path && fetched.written);
  CHECK(contents(path) == white);
  CHECK(server.requests.size() == 1 && !server.requests.last().contains("if-none-match"));
  const QJsonObject kept = QJsonDocument::fromJson(contents(LibraryPreviews::validatorsPath(path))).object();
  CHECK(kept.value(QStringLiteral("etag")).toString() == QStringLiteral("\"white\""));

  // Opened again without Update: the kept one, no request.
  fetched = fetchNow(previews, server.address(), path, false);
  CHECK(fetched.told && fetched.path == path && !fetched.written);
  CHECK(server.requests.size() == 1);

  // Update, unchanged: If-None-Match with the kept ETag, 304 keeps it.
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && !fetched.written);
  CHECK(server.requests.size() == 2 && server.requests.last().value("if-none-match") == "\"white\"");
  CHECK(!server.requests.last().contains("if-modified-since"));
  CHECK(contents(path) == white);

  // The service rendered it again: Update replaces it, the new ETag kept.
  served = blue;
  etag = "\"blue\"";
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && fetched.written);
  CHECK(server.requests.size() == 3 && server.requests.last().value("if-none-match") == "\"white\"");
  CHECK(contents(path) == blue);
  CHECK(QImage(path).width() == 10);
  const QJsonObject replaced = QJsonDocument::fromJson(contents(LibraryPreviews::validatorsPath(path))).object();
  CHECK(replaced.value(QStringLiteral("etag")).toString() == QStringLiteral("\"blue\""));
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && !fetched.written && server.requests.last().value("if-none-match") == "\"blue\"");

  // A failed fetch keeps the old picture: an error, then a page that is no
  // picture.
  server.answer = [](const Headers&) { return Served{500, {{"Content-Type", "text/plain"}}, "down"}; };
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && !fetched.written);
  CHECK(contents(path) == blue);
  server.answer = [](const Headers&) { return Served{200, {{"Content-Type", "text/html"}}, "<html></html>"}; };
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && !fetched.written);
  CHECK(contents(path) == blue);
  // Nothing kept and nothing fetched: no path.
  const QString none = dir.filePath(QStringLiteral("library-previews/none.png"));
  fetched = fetchNow(previews, server.address(), none, false);
  CHECK(fetched.told && fetched.path.isEmpty() && !fetched.written);
  CHECK(!QFileInfo::exists(none));
}

void lastModifiedTests() {
  PictureServer server;
  QTemporaryDir dir;
  const QString path = dir.filePath(QStringLiteral("library-previews/dated.png"));
  LibraryPreviews previews;
  const QByteArray stamp = "Sun, 13 Dec 2026 10:00:00 GMT";
  const QByteArray picture = png(8, 6, Qt::green);
  server.answer = [&](const Headers& request) {
    if (request.value("if-modified-since") == stamp) {
      return Served{304, {}, {}};
    }
    return Served{200, {{"Content-Type", "image/png"}, {"Last-Modified", stamp}}, picture};
  };
  Fetched fetched = fetchNow(previews, server.address(), path, false);
  CHECK(fetched.told && fetched.written && contents(path) == picture);
  // Without an ETag: Last-Modified as If-Modified-Since, 304 keeps it.
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && !fetched.written);
  CHECK(server.requests.size() == 2 && server.requests.last().value("if-modified-since") == stamp);
  CHECK(!server.requests.last().contains("if-none-match"));
  CHECK(contents(path) == picture);
}

void noValidatorTests() {
  PictureServer server;
  QTemporaryDir dir;
  const QString path = dir.filePath(QStringLiteral("library-previews/plain.png"));
  LibraryPreviews previews;
  QByteArray picture = png(8, 6, Qt::white);
  server.answer = [&](const Headers&) { return Served{200, {{"Content-Type", "image/png"}}, picture}; };
  Fetched fetched = fetchNow(previews, server.address(), path, false);
  CHECK(fetched.told && fetched.written && contents(path) == picture);
  // Opened again: not asked.
  fetched = fetchNow(previews, server.address(), path, false);
  CHECK(fetched.told && !fetched.written && server.requests.size() == 1);
  // Update: fetched again, without a condition, and replaced.
  picture = png(12, 6, Qt::blue);
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && fetched.written);
  CHECK(server.requests.size() == 2);
  CHECK(!server.requests.last().contains("if-none-match") && !server.requests.last().contains("if-modified-since"));
  CHECK(contents(path) == picture);
}

// A picture without a validator, for every request.
Served picture() { return {200, {{"Content-Type", "image/png"}}, png(8, 6, Qt::white)}; }

void signInTests() {
  PictureServer service;
  PictureServer other;
  CHECK(service.listening() && other.listening());
  service.answer = [](const Headers&) { return picture(); };
  other.answer = service.answer;
  QTemporaryDir dir;
  const auto path = [&dir](const char* name) { return dir.filePath(QString::fromLatin1(name)); };
  LibraryPreviews previews;
  QString token = QStringLiteral("first");
  QStringList refused; // what each ask was told
  previews.setSignIn({service.service(), [&](const QString& old, const std::function<void(const QString&)>& done) {
                        refused << old;
                        done(token);
                      }});

  // Signed in: the service's own address gets the sign-in, another host
  // (another port is one) does not and no sign-in is asked for it.
  CHECK(fetchNow(previews, service.address(), path("own.png"), false).written);
  CHECK(service.requests.size() == 1 && service.requests.last().value("authorization") == "Bearer first");
  CHECK(fetchNow(previews, other.address(), path("other.png"), false).written);
  CHECK(other.requests.size() == 1 && !other.requests.last().contains("authorization"));
  CHECK(refused == QStringList{QString()});

  // Along a redirect on the service it stays; to another host it does not
  // go, and not back from there either.
  service.answer = [&](const Headers&) {
    const bool moved = service.paths.last().endsWith(QLatin1String("/preview"));
    return moved ? Served{302, {{"Location", "/moved.png"}}, {}} : picture();
  };
  CHECK(fetchNow(previews, service.address(), path("moved.png"), false).written);
  CHECK(service.requests.size() == 3 && service.paths.last() == QStringLiteral("/moved.png"));
  CHECK(service.requests.last().value("authorization") == "Bearer first");
  service.answer = [&](const Headers&) {
    const bool away = service.paths.last().endsWith(QLatin1String("/preview"));
    return away ? Served{302, {{"Location", other.address(QStringLiteral("away")).toLatin1()}}, {}} : picture();
  };
  other.answer = [&](const Headers&) {
    return Served{302, {{"Location", (service.service() + QStringLiteral("/back.png")).toLatin1()}}, {}};
  };
  CHECK(fetchNow(previews, service.address(), path("away.png"), false).written);
  CHECK(service.requests.size() == 5 && other.requests.size() == 2);
  CHECK(service.requests.at(3).value("authorization") == "Bearer first");
  CHECK(!other.requests.last().contains("authorization"));
  CHECK(service.paths.last() == QStringLiteral("/back.png"));
  CHECK(!service.requests.last().contains("authorization"));

  // One the service refuses is renewed once; not renewed, or refused
  // again, the picture is asked for without.
  service.answer = [](const Headers& request) {
    const QByteArray sent = request.value("authorization");
    return sent.isEmpty() || sent == "Bearer second" ? picture() : Served{401, {}, {}};
  };
  refused.clear();
  previews.setSignIn({service.service(), [&](const QString& old, const std::function<void(const QString&)>& done) {
                        refused << old;
                        done(old.isEmpty() ? QStringLiteral("first") : token);
                      }});
  token = QStringLiteral("second");
  CHECK(fetchNow(previews, service.address(), path("renewed.png"), false).written);
  CHECK((refused == QStringList{QString(), QStringLiteral("first")}));
  CHECK(service.requests.size() == 7 && service.requests.last().value("authorization") == "Bearer second");
  for (const QString& bad : {QString(), QStringLiteral("third")}) {
    token = bad;
    const QString file = path(bad.isEmpty() ? "ended.png" : "refused.png");
    CHECK(fetchNow(previews, service.address(), file, false).written);
    CHECK(!service.requests.last().contains("authorization"));
  }
  CHECK(service.requests.size() == 12);

  // Signed out: none.
  previews.setSignIn({service.service(), [](const QString&, const std::function<void(const QString&)>& done) {
                        done(QString());
                      }});
  CHECK(fetchNow(previews, service.address(), path("out.png"), false).written);
  CHECK(service.requests.size() == 13 && !service.requests.last().contains("authorization"));
}

QStringList told; // the wait's log lines
QtMessageHandler handlerBefore = nullptr;

void keepWaits(QtMsgType type, const QMessageLogContext& context, const QString& message) {
  if (message.startsWith(QLatin1String("Library previews refused"))) {
    told << message;
  }
  if (handlerBefore != nullptr) {
    handlerBefore(type, context, message);
  }
}

void tooManyTests() {
  PictureServer server;
  QTemporaryDir dir;
  // The first four, all under way at once, are refused.
  server.answer = [&](const Headers&) {
    return server.requests.size() <= 4 ? Served{429, {{"Retry-After", "1"}}, {}} : picture();
  };
  LibraryPreviews previews;
  LibraryPreviews window; // another window's
  told.clear();
  handlerBefore = qInstallMessageHandler(keepWaits);
  int written = 0;
  QEventLoop loop;
  const auto fetch = [&](LibraryPreviews& from, const QString& component, bool again) {
    from.fetch(server.address(component), dir.filePath(component + QStringLiteral(".png")),
               QStringLiteral("l/") + component, again, [&](const QString& kept, bool now) {
                 CHECK(now && !kept.isEmpty());
                 if (++written == 10) {
                   loop.quit();
                 }
               });
  };
  previews.setShown([&dir] {
    return QSet<QString>{dir.filePath(QStringLiteral("p6.png")), dir.filePath(QStringLiteral("p7.png"))};
  });
  for (int i = 0; i < 8; ++i) {
    fetch(previews, QStringLiteral("p%1").arg(i), false);
  }
  // During the wait: Update of a ninth, and another window's tenth.
  QTimer::singleShot(400, &loop, [&] {
    CHECK(server.requests.size() == 4);
    fetch(previews, QStringLiteral("p8"), true);
    fetch(window, QStringLiteral("p9"), false);
  });
  QTimer::singleShot(15000, &loop, &QEventLoop::quit);
  loop.exec();
  qInstallMessageHandler(handlerBefore);
  CHECK(written == 10);
  CHECK(server.requests.size() == 14);
  if (server.requests.size() == 14) {
    // Nothing before the second had passed, then each once, the two shown
    // among the first of their window (seventh and eighth as asked for).
    CHECK(server.times.at(4) - server.times.at(3) >= 1000);
    const QStringList after = server.paths.mid(4);
    CHECK(QSet<QString>(after.cbegin(), after.cend()).size() == 10);
    QStringList first = after;
    first.removeIf([](const QString& path) { return path.contains(QLatin1String("/p9/")); });
    first = first.mid(0, 6);
    CHECK(std::any_of(first.cbegin(), first.cend(), [](const QString& p) { return p.contains(QLatin1String("/p6/")); }));
    CHECK(std::any_of(first.cbegin(), first.cend(), [](const QString& p) { return p.contains(QLatin1String("/p7/")); }));
  }
  CHECK((told == QStringList{QStringLiteral(
                     "Library previews refused as too many requests: none asked for in the next 1 s")}));

  // Turned off while they wait: given up, nothing asked for.
  PictureServer off;
  off.answer = [](const Headers&) { return Served{429, {{"Retry-After", "1"}}, {}}; };
  LibraryPreviews turnedOff;
  bool on = true;
  int given = 0;
  turnedOff.setEnabled([&on] { return on; });
  const auto giveUp = [&](const QString& kept, bool now) {
    CHECK(kept.isEmpty() && !now);
    ++given;
  };
  QTimer::singleShot(200, &loop, [&] {
    CHECK(off.requests.size() == 1 && given == 0);
    on = false;
    turnedOff.fetch(off.address(), dir.filePath(QStringLiteral("off-2.png")), QStringLiteral("l/off-2"), false, giveUp);
    loop.quit();
  });
  turnedOff.fetch(off.address(), dir.filePath(QStringLiteral("off-1.png")), QStringLiteral("l/off-1"), false, giveUp);
  loop.exec();
  CHECK(given == 2 && off.requests.size() == 1);

  // How long a refusal is respected.
  CHECK(LibraryPreviews::retryAfterSeconds("17") == 17);
  CHECK(LibraryPreviews::retryAfterSeconds("0") == 1);
  CHECK(LibraryPreviews::retryAfterSeconds("86400") == 3600);
  CHECK(LibraryPreviews::retryAfterSeconds("99999999999999999999999") == 3600);
  CHECK(LibraryPreviews::retryAfterSeconds("") == 60);
  CHECK(LibraryPreviews::retryAfterSeconds("soon") == 60);
  const auto date = [](int seconds) {
    return QLocale::c()
        .toString(QDateTime::currentDateTimeUtc().addSecs(seconds), QStringLiteral("ddd, dd MMM yyyy HH:mm:ss 'GMT'"))
        .toLatin1();
  };
  const int named = LibraryPreviews::retryAfterSeconds(date(120));
  CHECK(named > 100 && named <= 120);
  CHECK(LibraryPreviews::retryAfterSeconds(date(-120)) == 1);
}

void failedTests() {
  PictureServer server;
  QTemporaryDir dir;
  const QString path = dir.filePath(QStringLiteral("failed.png"));
  server.answer = [](const Headers&) { return Served{500, {}, {}}; };
  LibraryPreviews previews;
  Fetched fetched = fetchNow(previews, server.address(), path, false);
  CHECK(fetched.told && fetched.path.isEmpty() && server.requests.size() == 1);
  server.answer = [](const Headers&) { return picture(); };
  // Its tile listed again, in this window and in one opened anew.
  LibraryPreviews window;
  for (LibraryPreviews* from : {&previews, &window}) {
    fetched = fetchNow(*from, server.address(), path, false);
    CHECK(fetched.told && fetched.path.isEmpty() && !fetched.written);
  }
  CHECK(server.requests.size() == 1);
  // Update asks for it at once.
  fetched = fetchNow(previews, server.address(), path, true);
  CHECK(fetched.told && fetched.path == path && fetched.written && server.requests.size() == 2);
}

int libraryPreviewsTests() {
  failures = 0;
  etagTests();
  lastModifiedTests();
  noValidatorTests();
  signInTests();
  tooManyTests();
  failedTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(libraryPreviewsTests);
