// SPDX-License-Identifier: MIT
// WebP, SVG and PDF references of a chat message turned into pictures
// (agent/ChatReferences.hpp, mitcad#3550).
#include "ChatReferences.hpp"

#include <algorithm>
#include <cmath>

#include <QBuffer>
#include <QColor>
#include <QCoreApplication>
#include <QFileInfo>
#include <QImageReader>
#include <QJsonValue>
#include <QLocale>
#include <QPainter>
#include <QRegularExpression>
#include <QSvgRenderer>
#include <QtEndian>

#if defined(MITCAD_QT_PDF)
#include <QPdfDocument>
#include <QPdfDocumentRenderOptions>
#endif

namespace mitcad::agent {

namespace {

QString megabytes(qint64 bytes) { return QLocale().toString(double(bytes) / double(1 << 20), 'f', 1); }

QString wholeMegabytes(qint64 bytes) { return QLocale().toString(bytes >> 20); }

// Qt SVG's pixels per inch: its lengths in mm, cm and in become pixels at
// 90 per inch, and a drawing without units is taken at that size too.
constexpr double kSvgPixelsPerInch = 90.0;
// The JPEG quality of a picture whose PNG is too large: dimension text
// stays sharp.
constexpr int kJpegQuality = 90;

bool startsWith(const QByteArray& bytes, const char* head) { return bytes.startsWith(QByteArray(head)); }

bool isPng(const QByteArray& bytes) { return startsWith(bytes, "\x89PNG\r\n\x1a\n"); }

bool isJpeg(const QByteArray& bytes) {
  return bytes.size() >= 3 && static_cast<unsigned char>(bytes[0]) == 0xFF &&
         static_cast<unsigned char>(bytes[1]) == 0xD8 && static_cast<unsigned char>(bytes[2]) == 0xFF;
}

bool isWebP(const QByteArray& bytes) {
  return bytes.size() >= 12 && startsWith(bytes, "RIFF") && bytes.mid(8, 4) == "WEBP";
}

// What Qt's WebP plugin reads of a file before it says whether it can read
// it: the size of libwebp's WebPBitstreamFeatures (40 bytes). It refuses a
// shorter file, though a whole WebP picture can be shorter: a one-pixel
// lossless one is 34 bytes (mitcad#5589).
constexpr int kWebpPluginHead = 40;

// `bytes` as Qt's WebP plugin is given them: a whole WebP file shorter than
// what the plugin reads first followed by zero bytes up to that length.
// libwebp reads a file only up to the end of its RIFF chunk (the length its
// header gives), so the bytes after it are never decoded. A cut file (the
// RIFF chunk longer than the bytes) is given as it is and refused.
QByteArray webpForPlugin(const QByteArray& bytes) {
  if (bytes.size() >= kWebpPluginHead || !isWebP(bytes)) {
    return bytes;
  }
  const qint64 riffEnd = qint64(qFromLittleEndian<quint32>(bytes.constData() + 4)) + 8;
  if (riffEnd > bytes.size()) {
    return bytes;
  }
  QByteArray filled = bytes;
  filled.append(kWebpPluginHead - int(bytes.size()), '\0');
  return filled;
}

// A PDF's header may come after other bytes within its first kilobyte.
bool isPdf(const QByteArray& bytes) { return bytes.left(1024).contains("%PDF-"); }

// An XML document whose element is svg: its start (a declaration,
// comments, a document type) and then <svg.
bool isSvg(const QByteArray& bytes) {
  QByteArray head = bytes.left(4096).trimmed().toLower();
  if (head.startsWith("\xef\xbb\xbf")) {
    head = head.mid(3).trimmed();
  }
  return head.startsWith('<') && head.contains("<svg") && !head.contains("<html");
}

// The image on white, opaque: a transparent background is no black one
// to the agent.
QImage onWhite(const QImage& image) {
  if (!image.hasAlphaChannel()) {
    return image;
  }
  QImage flat(image.size(), QImage::Format_RGB32);
  flat.fill(Qt::white);
  QPainter painter(&flat);
  painter.drawImage(0, 0, image);
  painter.end();
  return flat;
}

QByteArray encoded(const QImage& image, const char* format, int quality) {
  QByteArray bytes;
  QBuffer buffer(&bytes);
  if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, format, quality)) {
    return QByteArray();
  }
  return bytes;
}

#if defined(MITCAD_QT_PDF)
// The document in `bytes`, loaded from the buffer (which it reads from
// while it is open); false with `problem` set when it cannot be read.
bool loadPdf(QPdfDocument& document, QBuffer& buffer, QString* problem) {
  if (!buffer.open(QIODevice::ReadOnly)) {
    *problem = QCoreApplication::translate("ChatReferences", "The PDF file could not be read.");
    return false;
  }
  document.load(&buffer);
  if (document.status() == QPdfDocument::Status::Ready && document.pageCount() > 0) {
    return true;
  }
  switch (document.error()) {
  case QPdfDocument::Error::IncorrectPassword:
  case QPdfDocument::Error::UnsupportedSecurityScheme:
    *problem = QCoreApplication::translate("ChatReferences", "The PDF file is protected by a password.");
    break;
  default:
    *problem = document.pageCount() == 0 && document.status() == QPdfDocument::Status::Ready
                   ? QCoreApplication::translate("ChatReferences", "The PDF file has no pages.")
                   : QCoreApplication::translate(
                       "ChatReferences", "The PDF file cannot be read: it is damaged or not a PDF file.");
    break;
  }
  return false;
}
#endif

} // namespace

ReferenceKind referenceKindOfName(const QString& path) {
  const QString suffix = QFileInfo(path).suffix().toLower();
  if (suffix == QStringLiteral("png") || suffix == QStringLiteral("jpg") || suffix == QStringLiteral("jpeg")) {
    return ReferenceKind::Picture;
  }
  if (suffix == QStringLiteral("webp")) {
    return ReferenceKind::WebP;
  }
  if (suffix == QStringLiteral("svg")) {
    return ReferenceKind::Svg;
  }
  if (suffix == QStringLiteral("pdf")) {
    return ReferenceKind::Pdf;
  }
  return ReferenceKind::Other;
}

ReferenceKind referenceKind(const QString& name, const QByteArray& bytes) {
  if (isPng(bytes) || isJpeg(bytes)) {
    return ReferenceKind::Picture;
  }
  if (isWebP(bytes)) {
    return ReferenceKind::WebP;
  }
  if (isPdf(bytes)) {
    return ReferenceKind::Pdf;
  }
  if (isSvg(bytes)) {
    return ReferenceKind::Svg;
  }
  // The bytes say nothing known: the name's suffix (a PNG named so but
  // broken is refused as a picture that cannot be read).
  return referenceKindOfName(name);
}

bool isReferenceFileName(const QString& path) { return referenceKindOfName(path) != ReferenceKind::Other; }

QString referenceFileFilter() {
  return QCoreApplication::translate(
      "ChatReferences", "Pictures, drawings and PDF files (*.png *.jpg *.jpeg *.webp *.svg *.pdf)");
}

bool webpReadable() { return QImageReader::supportedImageFormats().contains(QByteArrayLiteral("webp")); }

bool pdfReadable() {
#if defined(MITCAD_QT_PDF)
  return true;
#else
  return false;
#endif
}

bool webpConfigured() {
#if defined(MITCAD_QT_WEBP_PLUGIN)
  return true;
#else
  return false;
#endif
}

bool pdfConfigured() {
#if defined(MITCAD_QT_PDF)
  return true;
#else
  return false;
#endif
}

QString referenceFormatsLine() {
  const auto readable = [](bool yes) { return yes ? QStringLiteral("readable") : QStringLiteral("not readable"); };
  const auto configured = [](bool yes) { return yes ? QStringLiteral("yes") : QStringLiteral("no"); };
  return QStringLiteral("Chat references: WebP %1, PDF %2; configured: WebP %3, PDF %4")
      .arg(readable(webpReadable()), readable(pdfReadable()), configured(webpConfigured()),
           configured(pdfConfigured()));
}

ReferenceLimits ReferenceLimits::fromJson(const QJsonObject& limits) {
  ReferenceLimits read;
  const auto number = [&limits](const char* key, double fallback) {
    const double value = limits.value(QLatin1String(key)).toDouble(fallback);
    return value > 0.0 ? value : fallback;
  };
  read.fileBytes = qint64(number("reference_bytes", double(read.fileBytes)));
  read.pictureBytes = qint64(number("picture_bytes", double(read.pictureBytes)));
  read.decodePixels = qint64(number("reference_pixels", double(read.decodePixels)));
  read.dpi = number("reference_dpi", read.dpi);
  read.side = int(number("reference_side", read.side));
  read.minSide = std::min(read.side, int(number("reference_min_side", read.minSide)));
  return read;
}

QSize drawingPixels(const QSizeF& inches, const ReferenceLimits& limits) {
  const double width = inches.width() * limits.dpi;
  const double height = inches.height() * limits.dpi;
  if (!(width > 0.0 && height > 0.0) || !std::isfinite(width) || !std::isfinite(height)) {
    return QSize();
  }
  const double longer = std::max(width, height);
  const double scale = std::clamp(longer, double(limits.minSide), double(limits.side)) / longer;
  return QSize(std::clamp(int(std::lround(width * scale)), 1, limits.side),
               std::clamp(int(std::lround(height * scale)), 1, limits.side));
}

QSize rasterPixels(const QSize& size, const ReferenceLimits& limits) {
  const int longer = std::max(size.width(), size.height());
  if (longer <= limits.side || size.isEmpty()) {
    return size;
  }
  const double scale = double(limits.side) / double(longer);
  return QSize(std::max(1, int(std::lround(size.width() * scale))),
               std::max(1, int(std::lround(size.height() * scale))));
}

QByteArray encodeReferencePicture(const QImage& image, const ReferenceLimits& limits, QString* problem) {
  // PNG first: lines and text stay exact.
  QByteArray bytes = encoded(image, "PNG", -1);
  if (!bytes.isEmpty() && bytes.size() <= limits.pictureBytes) {
    return bytes;
  }
  // A photo or a scan: JPEG.
  bytes = encoded(onWhite(image), "JPG", kJpegQuality);
  if (bytes.isEmpty()) {
    *problem = QCoreApplication::translate("ChatReferences", "The picture made from it could not be written.");
    return QByteArray();
  }
  if (bytes.size() > limits.pictureBytes) {
    *problem = QCoreApplication::translate(
        "ChatReferences", "The picture made from it is %1 MB even as a JPEG; a picture may be at most %2 MB.")
                   .arg(megabytes(bytes.size()), wholeMegabytes(limits.pictureBytes));
    return QByteArray();
  }
  return bytes;
}

int pdfPageCount(const QByteArray& bytes, QString* problem) {
#if defined(MITCAD_QT_PDF)
  QByteArray data = bytes;
  QBuffer buffer(&data);
  QPdfDocument document(nullptr);
  if (!loadPdf(document, buffer, problem)) {
    return -1;
  }
  return document.pageCount();
#else
  Q_UNUSED(bytes);
  *problem = QCoreApplication::translate(
      "ChatReferences", "This build of MitCad cannot read PDF files; attach the pages as PNG pictures.");
  return -1;
#endif
}

ReferencePicture convertReference(const QString& name, ReferenceKind kind, const QByteArray& bytes,
                                  const ReferenceLimits& limits, QString* problem) {
  ReferencePicture picture;
  picture.name = name;
  QImage image;
  if (kind == ReferenceKind::WebP) {
    if (!webpReadable()) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "This build of MitCad cannot read WebP files; attach the picture as PNG or JPEG.");
      return ReferencePicture();
    }
    QByteArray data = webpForPlugin(bytes);
    QBuffer buffer(&data);
    if (!buffer.open(QIODevice::ReadOnly)) {
      *problem = QCoreApplication::translate("ChatReferences", "The WebP file could not be read.");
      return ReferencePicture();
    }
    QImageReader reader(&buffer, "webp");
    // Its size from its header, before anything is decoded.
    const QSize size = reader.size();
    if (!reader.canRead() || size.isEmpty()) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "The WebP file cannot be read: it is damaged or not a WebP picture.");
      return ReferencePicture();
    }
    if (qint64(size.width()) * qint64(size.height()) > limits.decodePixels) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "The WebP picture is %1 × %2 pixels; at most %3 million pixels can be read.")
                     .arg(size.width())
                     .arg(size.height())
                     .arg(QLocale().toString(double(limits.decodePixels) / 1e6, 'f', 0));
      return ReferencePicture();
    }
    const QSize wanted = rasterPixels(size, limits);
    if (wanted != size) {
      reader.setScaledSize(wanted);
    }
    reader.setAutoTransform(true);
    image = reader.read();
    if (image.isNull()) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "The WebP file cannot be read: it is damaged or not a WebP picture.");
      return ReferencePicture();
    }
  } else if (kind == ReferenceKind::Svg) {
    QSvgRenderer renderer(bytes);
    if (!renderer.isValid()) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "The SVG file cannot be read: it is damaged or not an SVG drawing.");
      return ReferencePicture();
    }
    QSizeF drawn = renderer.defaultSize();
    if (drawn.isEmpty()) {
      drawn = renderer.viewBoxF().size();
    }
    const QSize pixels = drawingPixels(drawn / kSvgPixelsPerInch, limits);
    if (pixels.isEmpty()) {
      *problem = QCoreApplication::translate("ChatReferences", "The SVG drawing has no size to draw it at.");
      return ReferencePicture();
    }
    image = QImage(pixels, QImage::Format_RGB32);
    image.fill(Qt::white);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setRenderHint(QPainter::TextAntialiasing);
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    renderer.render(&painter, QRectF(QPointF(0.0, 0.0), QSizeF(pixels)));
    painter.end();
  } else {
    *problem = QCoreApplication::translate(
        "ChatReferences", "Only PNG, JPEG, WebP, SVG and PDF files can be attached.");
    return ReferencePicture();
  }
  picture.bytes = encodeReferencePicture(image, limits, problem);
  if (picture.bytes.isEmpty()) {
    return ReferencePicture();
  }
  picture.size = image.size();
  return picture;
}

QList<ReferencePicture> convertPdfPages(const QString& name, const QByteArray& bytes, const QList<int>& pages,
                                        const ReferenceLimits& limits, QString* problem) {
  QList<ReferencePicture> pictures;
#if defined(MITCAD_QT_PDF)
  // A PDF page's size is in points.
  constexpr double kPointsPerInch = 72.0;
  QByteArray data = bytes;
  QBuffer buffer(&data);
  QPdfDocument document(nullptr);
  if (!loadPdf(document, buffer, problem)) {
    return {};
  }
  QPdfDocumentRenderOptions options;
  // Markups and stamps on the page are part of the drawing.
  options.setRenderFlags(QPdfDocumentRenderOptions::RenderFlag::Annotations);
  for (const int page : pages) {
    if (page < 1 || page > document.pageCount()) {
      *problem = QCoreApplication::translate(
                     "ChatReferences", "The PDF file has no page %1; it has %n page(s).", nullptr, document.pageCount())
                     .arg(page);
      return {};
    }
    const QSize pixels = drawingPixels(document.pagePointSize(page - 1) / kPointsPerInch, limits);
    if (pixels.isEmpty()) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "Page %1 of the PDF file has no size to draw it at.").arg(page);
      return {};
    }
    const QImage rendered = document.render(page - 1, pixels, options);
    if (rendered.isNull()) {
      *problem = QCoreApplication::translate("ChatReferences", "Page %1 of the PDF file could not be drawn.").arg(page);
      return {};
    }
    const QImage image = onWhite(rendered);
    ReferencePicture picture;
    picture.name = pdfPageName(name, page);
    QString why;
    picture.bytes = encodeReferencePicture(image, limits, &why);
    if (picture.bytes.isEmpty()) {
      *problem = QCoreApplication::translate(
          "ChatReferences", "Page %1 of the PDF file cannot be attached. %2").arg(page).arg(why);
      return {};
    }
    picture.size = image.size();
    pictures.append(picture);
  }
#else
  Q_UNUSED(name);
  Q_UNUSED(bytes);
  Q_UNUSED(pages);
  Q_UNUSED(limits);
  *problem = QCoreApplication::translate(
      "ChatReferences", "This build of MitCad cannot read PDF files; attach the pages as PNG pictures.");
#endif
  return pictures;
}

QString pdfPageName(const QString& name, int page) {
  return QCoreApplication::translate("ChatReferences", "%1 page %2").arg(name).arg(page);
}

QString pictureFileName(const QString& name, const QByteArray& bytes) {
  const bool jpeg = isJpeg(bytes);
  const QString suffix = QFileInfo(name).suffix().toLower();
  const bool same = jpeg ? (suffix == QStringLiteral("jpg") || suffix == QStringLiteral("jpeg"))
                         : suffix == QStringLiteral("png");
  if (same) {
    return name;
  }
  // The source's suffix out, spaces made dashes: "datasheet.pdf page 3"
  // becomes datasheet-page-3.
  static const QRegularExpression sourceSuffix(QStringLiteral("\\.(webp|svg|pdf|png|jpe?g)\\b"),
                                               QRegularExpression::CaseInsensitiveOption);
  QString base = name;
  base.replace(sourceSuffix, QString());
  base = base.simplified().replace(QLatin1Char(' '), QLatin1Char('-'));
  if (base.isEmpty()) {
    base = QStringLiteral("picture");
  }
  return base + (jpeg ? QStringLiteral(".jpg") : QStringLiteral(".png"));
}

} // namespace mitcad::agent
