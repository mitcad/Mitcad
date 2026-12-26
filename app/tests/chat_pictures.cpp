// SPDX-License-Identifier: MIT
// The pictures attached to a chat message (mitcad#3312) as the panel checks
// them (pictures_check through the bridge, core/mcp/src/chat/pictures.rs),
// with pictures Qt itself wrote: a PNG and a JPEG are read with their real
// media types and sizes, a JPEG given as PNG goes as image/jpeg; the limits
// are those of the documentation. What is refused, and in which words, is
// proved in core/mcp/src/chat/pictures.rs.
// In the bundle test_app_services (app.chat_pictures): it needs the Rust
// bridge, which test_app does not link.
#include "agent/ChatLogic.hpp"

#include <cstdio>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "chat_pictures.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::agent::chatRequest;

// A picture of `width` x `height` pixels in `format` ("PNG", "JPG"), as
// base64.
QString encoded(int width, int height, const char* format) {
  QImage image(width, height, QImage::Format_RGB32);
  image.fill(QColor(Qt::darkCyan));
  QByteArray bytes;
  QBuffer buffer(&bytes);
  if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, format)) {
    return QString();
  }
  return QString::fromLatin1(bytes.toBase64());
}

// The start of a JPEG of `width` x `height` pixels as cameras and Qt's
// writer begin one (an APP0 segment, then the frame header), for when Qt's
// JPEG writer (a plugin) is not loaded here: the header is what a check
// reads.
QString jpegHeader(int width, int height) {
  QByteArray bytes = QByteArray::fromHex("ffd8ffe000104a46494600010100000100010000ffc0001108");
  bytes.append(char((height >> 8) & 0xff)).append(char(height & 0xff));
  bytes.append(char((width >> 8) & 0xff)).append(char(width & 0xff));
  bytes.append(QByteArray::fromHex("03012200021101031101ffd9"));
  return QString::fromLatin1(bytes.toBase64());
}

QJsonObject checked(const QJsonArray& images) {
  return chatRequest({{QStringLiteral("op"), QStringLiteral("pictures_check")}, {QStringLiteral("images"), images}});
}

QJsonObject image(const QString& data, const QString& mediaType = QString()) {
  QJsonObject picture{{QStringLiteral("data"), data}};
  if (!mediaType.isEmpty()) {
    picture.insert(QStringLiteral("media_type"), mediaType);
  }
  return picture;
}

} // namespace

MITCAD_BUNDLED_TEST(chat_pictures) {
  // The limits the documentation names (docs/ai-chat.md "Messages").
  const QJsonObject limits = checked(QJsonArray()).value(QStringLiteral("limits")).toObject();
  CHECK(limits.value(QStringLiteral("picture_bytes")).toInteger() == 4 * 1024 * 1024);
  CHECK(limits.value(QStringLiteral("picture_side")).toInteger() == 8000);
  CHECK(limits.value(QStringLiteral("pictures")).toInteger() == 10);
  CHECK(limits.value(QStringLiteral("message_bytes")).toInteger() == 16 * 1024 * 1024);

  // A PNG as Qt writes it and a JPEG (Qt's own when its writer is here),
  // the JPEG given as PNG.
  const QString png = encoded(64, 32, "PNG");
  CHECK(!png.isEmpty());
  const QString written = encoded(40, 30, "JPG");
  const QString jpeg = written.isEmpty() ? jpegHeader(40, 30) : written;
  const QJsonObject read = checked({image(png), image(jpeg, QStringLiteral("image/png"))});
  CHECK(read.value(QStringLiteral("ok")).toBool());
  const QJsonArray pictures = read.value(QStringLiteral("pictures")).toArray();
  CHECK(pictures.size() == 2);
  CHECK(pictures[0].toObject().value(QStringLiteral("media_type")).toString() == QStringLiteral("image/png"));
  CHECK(pictures[0].toObject().value(QStringLiteral("width")).toInt() == 64);
  CHECK(pictures[0].toObject().value(QStringLiteral("height")).toInt() == 32);
  CHECK(pictures[1].toObject().value(QStringLiteral("media_type")).toString() == QStringLiteral("image/jpeg"));
  CHECK(pictures[1].toObject().value(QStringLiteral("width")).toInt() == 40);
  CHECK(pictures[1].toObject().value(QStringLiteral("height")).toInt() == 30);

  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("chat pictures tests passed\n");
  return 0;
}
