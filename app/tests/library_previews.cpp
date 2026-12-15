// SPDX-License-Identifier: MIT
// A Community component's kept picture asked again (mitcad#4684,
// cloud/LibraryPreviews.hpp) against a small HTTP server of the test's own:
// a first fetch keeps the picture and its validators; a kept one is not
// asked for unless asked again (Update); asked again, the ETag goes as
// If-None-Match, else Last-Modified as If-Modified-Since; a 304 keeps the
// file, a 200 replaces it; without validators Update fetches it again; a
// failed fetch (an error, or no picture) keeps the old file.
#include "UnitTests.hpp"
#include "cloud/LibraryPreviews.hpp"

#include <cstdio>
#include <functional>
#include <memory>
#include <utility>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QHostAddress>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QString>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTemporaryDir>
#include <QTimer>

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
// headers kept.
class PictureServer {
public:
  PictureServer() {
    m_server.listen(QHostAddress::LocalHost, 0);
    QObject::connect(&m_server, &QTcpServer::newConnection, &m_server, [this] { accept(); });
  }
  bool listening() const { return m_server.isListening(); }
  QString address() const {
    return QStringLiteral("http://127.0.0.1:%1/api/v1/libraries/l/components/c/preview").arg(m_server.serverPort());
  }

  std::function<Served(const Headers&)> answer;
  QList<Headers> requests;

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

int libraryPreviewsTests() {
  failures = 0;
  etagTests();
  lastModifiedTests();
  noValidatorTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(libraryPreviewsTests);
