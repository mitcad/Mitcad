// SPDX-License-Identifier: MIT
#pragma once

// References of the user's own for a chat message that are no PNG or JPEG
// pictures (mitcad#3550, docs/ai-chat.md "Pictures of your own"): a WebP
// photo decoded (Qt's WebP image plugin), an SVG drawing rendered (Qt SVG)
// and chosen pages of a PDF file rendered (Qt PDF, in a build that has
// it), each into a PNG picture, or a JPEG one when the PNG would be larger
// than a picture may be. The limits come from the chat's Rust logic
// (core/mcp/src/chat/references.rs, the op pictures_check's "limits") and
// are applied before anything is decoded or rendered. Plain Qt (Gui, Svg,
// Pdf): no widgets, no bridge.

#include <QByteArray>
#include <QImage>
#include <QJsonObject>
#include <QList>
#include <QSize>
#include <QSizeF>
#include <QString>
#include <QtGlobal>

namespace mitcad::agent {

// What a file or a clipboard's data holds, read from its first bytes (its
// name's suffix only where they say nothing).
enum class ReferenceKind { Picture, WebP, Svg, Pdf, Other };

ReferenceKind referenceKind(const QString& name, const QByteArray& bytes);
// Whether a file of this name is taken when dropped or copied (by its
// suffix: .png, .jpg, .jpeg, .webp, .svg, .pdf).
bool isReferenceFileName(const QString& path);
// The kind a file of this name is, by its suffix alone.
ReferenceKind referenceKindOfName(const QString& path);
// The file chooser's filter of Attach File….
QString referenceFileFilter();

// Whether this build reads WebP files (Qt's WebP image plugin) and PDF
// files (Qt PDF).
bool webpReadable();
bool pdfReadable();
// Whether the build was configured with Qt's WebP plugin and with Qt PDF
// (cmake/ChatReferenceFormats.cmake, mitcad#5480): such a build is meant
// to read them, and its tests fail where it cannot.
bool webpConfigured();
bool pdfConfigured();
// The line the chat panel logs and `mitcad --chat-references` prints:
// "Chat references: WebP readable, PDF not readable; configured: WebP yes,
// PDF yes".
QString referenceFormatsLine();

// The limits (pictures_check's "limits"; the defaults are those of the
// Rust logic).
struct ReferenceLimits {
  qint64 fileBytes = qint64(32) << 20;
  qint64 pictureBytes = qint64(4) << 20;
  qint64 decodePixels = 64000000;
  double dpi = 200.0;
  int side = 4096;
  int minSide = 1600;
  static ReferenceLimits fromJson(const QJsonObject& limits);
};

// A drawing of `size` (in inches) rendered at the limits' resolution, its
// longer side within minSide and side; empty for a size that is none.
QSize drawingPixels(const QSizeF& inches, const ReferenceLimits& limits);
// A raster picture of `size` pixels scaled down so that its longer side is
// at most `side`.
QSize rasterPixels(const QSize& size, const ReferenceLimits& limits);
// `image` as PNG bytes, or JPEG (on white) when the PNG is larger than
// pictureBytes; empty with `problem` set when neither fits.
QByteArray encodeReferencePicture(const QImage& image, const ReferenceLimits& limits, QString* problem);

// One picture made from a reference: its name as the panel and the agent
// see it ("photo.webp", "drawing.svg", "datasheet.pdf page 3"), its PNG or
// JPEG bytes and its size in pixels.
struct ReferencePicture {
  QString name;
  QByteArray bytes;
  QSize size;
};

// A PDF file's pages; -1 with `problem` set when it cannot be read.
int pdfPageCount(const QByteArray& bytes, QString* problem);
// A WebP file decoded, or an SVG file rendered, into one picture named
// `name`; an empty picture with `problem` set when it cannot be.
ReferencePicture convertReference(const QString& name, ReferenceKind kind, const QByteArray& bytes,
                                  const ReferenceLimits& limits, QString* problem);
// The PDF file's `pages` (from 1, in that order) rendered, each named
// `pageName(name, page)`; on the first page that cannot be, the pictures
// so far are dropped and `problem` says why.
QList<ReferencePicture> convertPdfPages(const QString& name, const QByteArray& bytes, const QList<int>& pages,
                                        const ReferenceLimits& limits, QString* problem);
// "datasheet.pdf page 3".
QString pdfPageName(const QString& name, int page);

// A file name for a picture's bytes when it is added to the design
// (mitcad#3438): `name` where its suffix is the bytes' own type, else its
// base with .png or .jpg ("drawing.svg" → "drawing.png", "datasheet.pdf
// page 3" → "datasheet-page-3.png").
QString pictureFileName(const QString& name, const QByteArray& bytes);

} // namespace mitcad::agent
