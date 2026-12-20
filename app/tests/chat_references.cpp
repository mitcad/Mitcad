// SPDX-License-Identifier: MIT
// WebP, SVG and PDF references of a chat message turned into pictures
// (mitcad#3550, agent/ChatReferences.hpp): the kinds told apart by their
// bytes (the name only where they say nothing) and the files a drop takes
// by their names; the sizes a drawing and a photo get; the limits read;
// an SVG drawing with a dimension line and tolerance text rendered on
// white at 200 dots per inch with its text legible (about 20 pixels
// high), a large one within 4096 pixels, a broken one refused; a picture
// whose PNG is too large goes as JPEG, one too large either way is
// refused; a WebP decoded (where Qt's WebP plugin is there), a one-pixel
// one shorter than what the plugin reads first too, and one over
// the pixel limit refused before it is decoded; a vector drawing's and a
// scanned datasheet's PDF pages rendered in the order chosen with their
// names (with Qt PDF where the build has it), a page the file lacks and a
// broken file refused, and a build without Qt PDF saying so; the file
// names of converted pictures added to the design.
#include "UnitTests.hpp"
#include "agent/ChatReferences.hpp"

#include <algorithm>
#include <cstdio>
#include <initializer_list>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QFont>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QImage>
#include <QImageWriter>
#include <QJsonObject>
#include <QList>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPdfWriter>
#include <QPen>
#include <QRandomGenerator>
#include <QRect>
#include <QString>

namespace {

using namespace mitcad::agent;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "chat_references.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QByteArray saved(const QImage& image, const char* format) {
  QByteArray bytes;
  QBuffer buffer(&bytes);
  if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, format)) {
    return QByteArray();
  }
  return bytes;
}

bool isPng(const QByteArray& bytes) { return bytes.startsWith("\x89PNG"); }
bool isJpeg(const QByteArray& bytes) { return bytes.startsWith("\xff\xd8\xff"); }

// The dark pixels (gray below the middle) of `image` within `area`: how
// many, and how many rows they span.
struct Ink {
  int pixels = 0;
  int rows = 0;
};

Ink inkIn(const QImage& image, const QRect& area) {
  Ink ink;
  int top = -1;
  int bottom = -1;
  const QRect inside = area.intersected(image.rect());
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      if (qGray(image.pixel(x, y)) < 128) {
        ++ink.pixels;
        top = top < 0 ? y : top;
        bottom = y;
      }
    }
  }
  ink.rows = top < 0 ? 0 : bottom - top + 1;
  return ink;
}

// Millimetres as pixels at 200 dots per inch.
int at200(double millimetres) { return int(millimetres * 200.0 / 25.4); }

// A small drawing in millimetres: a dimension line and its text with a
// tolerance, 3.5 mm high, on an A5 sheet.
QByteArray svgDrawing(const char* size) {
  return QByteArray("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
                    "<!-- a dimensioned section -->\n"
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" ") +
         size +
         QByteArray(">\n"
                    "<line x1=\"20\" y1=\"60\" x2=\"120\" y2=\"60\" stroke=\"black\" stroke-width=\"0.35\"/>\n"
                    "<text x=\"20\" y=\"40\" font-family=\"sans-serif\" font-size=\"3.5\" fill=\"black\">"
                    "\xc3\x98" "12 H7 \xc2\xb1" "0.02</text>\n"
                    "</svg>\n");
}

void kindsAndNames() {
  QImage small(4, 4, QImage::Format_RGB32);
  small.fill(Qt::white);
  const QByteArray png = saved(small, "PNG");
  CHECK(referenceKind(QStringLiteral("a.png"), png) == ReferenceKind::Picture);
  // The bytes decide: a PNG named .webp is a picture, a WebP named .png a
  // WebP.
  CHECK(referenceKind(QStringLiteral("a.webp"), png) == ReferenceKind::Picture);
  CHECK(referenceKind(QStringLiteral("a.png"), QByteArray("RIFF\x10\0\0\0WEBPVP8 ", 16)) == ReferenceKind::WebP);
  CHECK(referenceKind(QStringLiteral("a.jpg"), QByteArray("\xff\xd8\xff\xe0", 4)) == ReferenceKind::Picture);
  CHECK(referenceKind(QStringLiteral("x"), QByteArray("%PDF-1.7\n")) == ReferenceKind::Pdf);
  // A PDF's header after other bytes.
  CHECK(referenceKind(QStringLiteral("x"), QByteArray(200, ' ') + "%PDF-1.4\n") == ReferenceKind::Pdf);
  CHECK(referenceKind(QStringLiteral("x"), svgDrawing("width=\"10mm\" height=\"10mm\"")) == ReferenceKind::Svg);
  CHECK(referenceKind(QStringLiteral("x"), QByteArray("\xef\xbb\xbf  <svg viewBox=\"0 0 1 1\"/>")) ==
        ReferenceKind::Svg);
  // A web page with a drawing in it is no SVG file.
  CHECK(referenceKind(QStringLiteral("x.html"), QByteArray("<html><body><svg/></body></html>")) ==
        ReferenceKind::Other);
  // Bytes that say nothing: the name.
  CHECK(referenceKind(QStringLiteral("broken.png"), QByteArray("nothing")) == ReferenceKind::Picture);
  CHECK(referenceKind(QStringLiteral("broken.PDF"), QByteArray("nothing")) == ReferenceKind::Pdf);
  CHECK(referenceKind(QStringLiteral("model.step"), QByteArray("ISO-10303-21;")) == ReferenceKind::Other);

  for (const char* name : {"a.png", "b.JPG", "c.jpeg", "d.webp", "e.svg", "f.Pdf", "/folder/g.pdf"}) {
    CHECK(isReferenceFileName(QString::fromLatin1(name)));
  }
  for (const char* name : {"a.dxf", "b.step", "c.svgz", "d", "e.gif"}) {
    CHECK(!isReferenceFileName(QString::fromLatin1(name)));
  }
  CHECK(referenceFileFilter().contains(QStringLiteral("*.webp")));
  CHECK(referenceFileFilter().contains(QStringLiteral("*.pdf")));
}

void sizesAndLimits() {
  const ReferenceLimits limits;
  // A4 at 200 dpi.
  CHECK(drawingPixels(QSizeF(595.0, 842.0) / 72.0, limits) == QSize(1653, 2339));
  // A0 within the longer side.
  const QSize a0 = drawingPixels(QSizeF(2384.0, 3370.0) / 72.0, limits);
  CHECK(a0.height() == 4096 && a0.width() == 2898);
  // A small drawing larger, its text legible.
  CHECK(drawingPixels(QSizeF(2.0, 1.0), limits) == QSize(1600, 800));
  CHECK(drawingPixels(QSizeF(0.0, 1.0), limits).isEmpty());
  CHECK(drawingPixels(QSizeF(-1.0, 1.0), limits).isEmpty());
  // A photo scaled down only.
  CHECK(rasterPixels(QSize(6000, 3000), limits) == QSize(4096, 2048));
  CHECK(rasterPixels(QSize(800, 600), limits) == QSize(800, 600));

  const ReferenceLimits read = ReferenceLimits::fromJson(
      QJsonObject{{QStringLiteral("reference_bytes"), 1000.0}, {QStringLiteral("picture_bytes"), 2000.0},
                  {QStringLiteral("reference_pixels"), 3000.0}, {QStringLiteral("reference_dpi"), 150.0},
                  {QStringLiteral("reference_side"), 3000.0}, {QStringLiteral("reference_min_side"), 5000.0}});
  CHECK(read.fileBytes == 1000 && read.pictureBytes == 2000 && read.decodePixels == 3000);
  CHECK(read.dpi == 150.0 && read.side == 3000);
  // The shorter side limit never above the longer.
  CHECK(read.minSide == 3000);
  const ReferenceLimits missing = ReferenceLimits::fromJson(QJsonObject());
  CHECK(missing.fileBytes == (qint64(32) << 20) && missing.side == 4096 && missing.minSide == 1600);
}

void svgDrawings() {
  const ReferenceLimits limits;
  QString problem;
  // A5 landscape in millimetres: 1653 x 1165 pixels at 200 dpi.
  const ReferencePicture picture =
      convertReference(QStringLiteral("section.svg"), ReferenceKind::Svg,
                       svgDrawing("width=\"210mm\" height=\"148mm\" viewBox=\"0 0 210 148\""), limits, &problem);
  CHECK(problem.isEmpty());
  CHECK(picture.name == QStringLiteral("section.svg"));
  CHECK(isPng(picture.bytes));
  CHECK(picture.size.width() >= 1600 && picture.size.width() <= 1800);
  const QImage image = QImage::fromData(picture.bytes);
  CHECK(image.size() == picture.size);
  // On white, the dimension line drawn, the text about 20 pixels high.
  CHECK(qGray(image.pixel(5, 5)) > 250);
  const double scale = double(image.width()) / 210.0;
  CHECK(inkIn(image, QRect(int(70 * scale), int(59 * scale), 2, int(2 * scale))).pixels > 0);
  // The offscreen platform on Windows has no fonts (it reads Qt's own
  // lib/fonts, which Qt no longer ships): no text to measure there.
  if (QFontDatabase::families().isEmpty()) {
    std::fprintf(stderr, "chat_references: no fonts on the %s platform: the SVG text is not checked\n",
                 QGuiApplication::platformName().toUtf8().constData());
  } else {
    const Ink text = inkIn(image, QRect(int(19 * scale), int(34 * scale), int(60 * scale), int(8 * scale)));
    CHECK(text.pixels > 200);
    CHECK(text.rows >= 15);
  }

  // A large sheet within 4096 pixels.
  const ReferencePicture large =
      convertReference(QStringLiteral("a0.svg"), ReferenceKind::Svg,
                       svgDrawing("width=\"1189mm\" height=\"841mm\" viewBox=\"0 0 1189 841\""), limits, &problem);
  CHECK(problem.isEmpty());
  CHECK(large.size.width() == 4096 && large.size.height() < 4096);

  problem.clear();
  const ReferencePicture broken = convertReference(QStringLiteral("broken.svg"), ReferenceKind::Svg,
                                                   QByteArray("<svg xmlns=\"http://www.w3.org/2000/svg\"><line"),
                                                   limits, &problem);
  CHECK(broken.bytes.isEmpty());
  CHECK(!problem.isEmpty());

  problem.clear();
  CHECK(convertReference(QStringLiteral("a.step"), ReferenceKind::Other, QByteArray("x"), limits, &problem)
            .bytes.isEmpty());
  CHECK(!problem.isEmpty());
}

void encodings() {
  // Noise: a PNG much larger than a JPEG of it.
  QImage noise(600, 400, QImage::Format_RGB32);
  QRandomGenerator random(3550);
  for (int y = 0; y < noise.height(); ++y) {
    for (int x = 0; x < noise.width(); ++x) {
      const int gray = 96 + int(random.bounded(64));
      noise.setPixel(x, y, qRgb(gray, gray, gray));
    }
  }
  ReferenceLimits limits;
  QString problem;
  CHECK(isPng(encodeReferencePicture(noise, limits, &problem)));
  CHECK(problem.isEmpty());
  if (QImageWriter::supportedImageFormats().contains("jpg")) {
    const QByteArray png = saved(noise, "PNG");
    QByteArray jpeg;
    QBuffer buffer(&jpeg);
    CHECK(buffer.open(QIODevice::WriteOnly) && noise.save(&buffer, "JPG", 90));
    CHECK(png.size() > jpeg.size());
    limits.pictureBytes = jpeg.size();
    CHECK(isJpeg(encodeReferencePicture(noise, limits, &problem)));
    CHECK(problem.isEmpty());
  }
  limits.pictureBytes = 100;
  CHECK(encodeReferencePicture(noise, limits, &problem).isEmpty());
  CHECK(!problem.isEmpty());
}

void webpPhotos() {
  ReferenceLimits limits;
  QString problem;
  if (!webpReadable()) {
    // Only a build configured without Qt's WebP plugin may lack it
    // (mitcad#5480): one configured with it lost the plugin on the way.
    if (webpConfigured()) {
      std::fprintf(stderr, "chat_references: the build is configured with Qt's WebP plugin, but WebP is not "
                           "readable: the plugin is not found\n");
    }
    CHECK(!webpConfigured());
    // A build without the plugin says so.
    CHECK(convertReference(QStringLiteral("photo.webp"), ReferenceKind::WebP, QByteArray("RIFF\0\0\0\0WEBP", 12),
                           limits, &problem)
              .bytes.isEmpty());
    CHECK(problem.contains(QStringLiteral("WebP")));
    std::fprintf(stderr, "chat_references: no WebP plugin here: the WebP decoding is not checked\n");
    return;
  }
  // A whole WebP picture shorter than the 40 bytes Qt's WebP plugin reads
  // first (mitcad#5589): the one-pixel lossless photo of the chat UI test
  // (WEBP_PIXEL in tools/ui-chat-test.py), 34 bytes.
  const QByteArray pixel = QByteArray::fromBase64("UklGRhoAAABXRUJQVlA4TA0AAAAvAAAAEAcQERGIiP4HAA==");
  CHECK(pixel.size() == 34);
  CHECK(referenceKind(QStringLiteral("photo.webp"), pixel) == ReferenceKind::WebP);
  const ReferencePicture one =
      convertReference(QStringLiteral("photo.webp"), ReferenceKind::WebP, pixel, limits, &problem);
  if (!problem.isEmpty()) {
    std::fprintf(stderr, "chat_references: the one-pixel WebP is refused: %s\n", problem.toUtf8().constData());
  }
  CHECK(problem.isEmpty());
  CHECK(one.size == QSize(1, 1));
  CHECK(isPng(one.bytes));
  // The same picture cut short stays refused.
  problem.clear();
  CHECK(convertReference(QStringLiteral("cut.webp"), ReferenceKind::WebP, pixel.left(28), limits, &problem)
            .bytes.isEmpty());
  CHECK(!problem.isEmpty());
  problem.clear();
  QImage photo(300, 200, QImage::Format_RGB32);
  photo.fill(QColor(200, 120, 40));
  const QByteArray webp = saved(photo, "webp");
  // Qt's WebP plugin writes too: a configured build checks the decoding.
  CHECK(!webpConfigured() || !webp.isEmpty());
  if (webp.isEmpty()) {
    std::fprintf(stderr, "chat_references: no WebP writer here: the WebP decoding is not checked\n");
    return;
  }
  CHECK(referenceKind(QStringLiteral("photo.webp"), webp) == ReferenceKind::WebP);
  const ReferencePicture picture =
      convertReference(QStringLiteral("photo.webp"), ReferenceKind::WebP, webp, limits, &problem);
  CHECK(problem.isEmpty());
  CHECK(picture.name == QStringLiteral("photo.webp"));
  CHECK(picture.size == QSize(300, 200));
  CHECK(isPng(picture.bytes) || isJpeg(picture.bytes));
  // Larger than the decoder may read: refused from its header.
  limits.decodePixels = 1000;
  CHECK(convertReference(QStringLiteral("photo.webp"), ReferenceKind::WebP, webp, limits, &problem).bytes.isEmpty());
  CHECK(problem.contains(QStringLiteral("300")));
  problem.clear();
  CHECK(convertReference(QStringLiteral("cut.webp"), ReferenceKind::WebP, webp.left(30), ReferenceLimits(), &problem)
            .bytes.isEmpty());
  CHECK(!problem.isEmpty());
}

// A PDF file of three A4 pages: a vector drawing with a dimension's
// tolerance text, a scanned datasheet (a noisy gray picture with text on
// it) and an empty page.
QByteArray pdfFile() {
  QByteArray bytes;
  QBuffer buffer(&bytes);
  if (!buffer.open(QIODevice::WriteOnly)) {
    return bytes;
  }
  QPdfWriter writer(&buffer);
  writer.setResolution(300);
  writer.setPageSize(QPageSize(QPageSize::A4));
  writer.setPageMargins(QMarginsF(0.0, 0.0, 0.0, 0.0), QPageLayout::Millimeter);
  const auto mm = [](double millimetres) { return int(millimetres * 300.0 / 25.4); };
  QPainter painter(&writer);
  QFont font(QStringLiteral("sans-serif"));
  font.setPointSizeF(10.0);
  painter.setFont(font);
  painter.setPen(QPen(Qt::black, mm(0.35)));
  painter.drawLine(mm(20), mm(60), mm(120), mm(60));
  painter.drawText(mm(20), mm(40), QStringLiteral("Ø12 H7 ±0.02"));
  writer.newPage();
  QImage scan(900, 1270, QImage::Format_RGB32);
  QRandomGenerator random(1193);
  for (int y = 0; y < scan.height(); ++y) {
    for (int x = 0; x < scan.width(); ++x) {
      const int gray = 200 + int(random.bounded(40));
      scan.setPixel(x, y, qRgb(gray, gray, gray));
    }
  }
  {
    QPainter onScan(&scan);
    QFont scanFont(QStringLiteral("sans-serif"));
    scanFont.setPixelSize(40);
    onScan.setFont(scanFont);
    onScan.setPen(Qt::black);
    onScan.drawText(100, 200, QStringLiteral("M6 x 1 - 6H"));
  }
  painter.drawImage(QRect(0, 0, mm(210), mm(297)), scan);
  writer.newPage();
  painter.end();
  return bytes;
}

void pdfPages() {
  const ReferenceLimits limits;
  QString problem;
  const QByteArray pdf = pdfFile();
  CHECK(referenceKind(QStringLiteral("datasheet.pdf"), pdf) == ReferenceKind::Pdf);
  // A build configured with Qt PDF reads PDF files (mitcad#5480).
  CHECK(pdfReadable() == pdfConfigured());
  if (!pdfReadable()) {
    // A build without Qt PDF says so and attaches nothing.
    CHECK(pdfPageCount(pdf, &problem) == -1);
    CHECK(problem.contains(QStringLiteral("PDF")));
    problem.clear();
    CHECK(convertPdfPages(QStringLiteral("datasheet.pdf"), pdf, {1}, limits, &problem).isEmpty());
    CHECK(!problem.isEmpty());
    std::fprintf(stderr, "chat_references: no Qt PDF here: the PDF pages are not checked\n");
    return;
  }
  CHECK(pdfPageCount(pdf, &problem) == 3);
  CHECK(problem.isEmpty());
  // The pages in the order chosen, each named with its number.
  const QList<ReferencePicture> pictures =
      convertPdfPages(QStringLiteral("datasheet.pdf"), pdf, {2, 1}, limits, &problem);
  CHECK(problem.isEmpty());
  CHECK(pictures.size() == 2);
  if (pictures.size() == 2) {
    CHECK(pictures[0].name == QStringLiteral("datasheet.pdf page 2"));
    CHECK(pictures[1].name == QStringLiteral("datasheet.pdf page 1"));
    for (const ReferencePicture& picture : pictures) {
      CHECK(picture.size == QSize(1654, 2339) || picture.size == QSize(1653, 2339));
      CHECK(picture.bytes.size() <= limits.pictureBytes);
      CHECK(isPng(picture.bytes) || isJpeg(picture.bytes));
    }
    // The drawing on white with its dimension line and legible text.
    const QImage drawing = QImage::fromData(pictures[1].bytes);
    CHECK(qGray(drawing.pixel(5, 5)) > 250);
    CHECK(inkIn(drawing, QRect(at200(70), at200(59), 2, at200(2))).pixels > 0);
    const Ink text = inkIn(drawing, QRect(at200(19), at200(34), at200(60), at200(8)));
    CHECK(text.pixels > 200);
    CHECK(text.rows >= 15);
    // The scan's text stays readable through its noise.
    const QImage scan = QImage::fromData(pictures[0].bytes);
    const double scale = double(scan.width()) / 900.0;
    const Ink printed = inkIn(scan, QRect(int(95 * scale), int(160 * scale), int(300 * scale), int(50 * scale)));
    CHECK(printed.pixels > 200);
    CHECK(printed.rows >= 30);
  }
  CHECK(pdfPageName(QStringLiteral("datasheet.pdf"), 3) == QStringLiteral("datasheet.pdf page 3"));

  problem.clear();
  CHECK(convertPdfPages(QStringLiteral("datasheet.pdf"), pdf, {1, 4}, limits, &problem).isEmpty());
  CHECK(problem.contains(QStringLiteral("4")));
  problem.clear();
  CHECK(pdfPageCount(QByteArray("%PDF-1.4\nnot a document"), &problem) == -1);
  CHECK(!problem.isEmpty());
  // A page too large for a picture even as JPEG.
  ReferenceLimits tiny;
  tiny.pictureBytes = 1000;
  problem.clear();
  CHECK(convertPdfPages(QStringLiteral("datasheet.pdf"), pdf, {2}, tiny, &problem).isEmpty());
  CHECK(!problem.isEmpty());
}

void fileNames() {
  const QByteArray png("\x89PNG\r\n\x1a\n", 8);
  const QByteArray jpeg("\xff\xd8\xff\xe0", 4);
  CHECK(pictureFileName(QStringLiteral("photo.png"), png) == QStringLiteral("photo.png"));
  CHECK(pictureFileName(QStringLiteral("photo.jpeg"), jpeg) == QStringLiteral("photo.jpeg"));
  CHECK(pictureFileName(QStringLiteral("drawing.svg"), png) == QStringLiteral("drawing.png"));
  CHECK(pictureFileName(QStringLiteral("photo.webp"), jpeg) == QStringLiteral("photo.jpg"));
  CHECK(pictureFileName(QStringLiteral("datasheet.pdf page 3"), png) == QStringLiteral("datasheet-page-3.png"));
  CHECK(pictureFileName(QStringLiteral("scan.PDF page 12"), jpeg) == QStringLiteral("scan-page-12.jpg"));
  CHECK(pictureFileName(QStringLiteral(".svg"), png) == QStringLiteral("picture.png"));
}

} // namespace

int chatReferencesTests() {
  failures = 0;
  kindsAndNames();
  sizesAndLimits();
  svgDrawings();
  encodings();
  webpPhotos();
  pdfPages();
  fileNames();
  return failures;
}

MITCAD_UNIT_TEST(chatReferencesTests);
