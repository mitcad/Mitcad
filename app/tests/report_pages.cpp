// SPDX-License-Identifier: MIT
// A simulation study's report on the pages of a PDF (simulate/ReportPages.hpp,
// mitcad#7830): a long beam's picture whole from end to end, its colored faces
// and texts drawings; a table with a long name within the page's width, its
// headings again on every page it goes on to; no heading apart from what it is
// over; the mesh table's words and values whole (mitcad#8158); on A4 and on Letter.
#include "UnitTests.hpp"
#include "simulate/ReportPages.hpp"
#include "simulate/ReportPicture.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QColor>
#include <QDir>
#include <QFile>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QImage>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPdfWriter>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTextBlock>
#include <QTextDocument>
#include <QTextLayout>
#include <QTextLine>
#ifdef MITCAD_QT_PDF
#include <QPdfDocument>
#include <QPdfSelection>
#endif

namespace {

using namespace mitcad::simulate;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "report_pages.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QColor kGreen(47, 158, 68);
const QColor kRed(212, 42, 42);

// A beam from side to side of a `size` picture, green at its left end and red at
// its right one, on a scene that is white all over: a color in the page is a
// drawing's.
std::shared_ptr<const ReportPicture> beam(const QSize& size) {
  auto picture = std::make_shared<ReportPicture>();
  picture->surface = QImage(size, QImage::Format_RGB32);
  picture->surface.fill(Qt::white);
  picture->image = picture->surface;
  const double right = size.width() - 20.0;
  const double top = size.height() * 0.4;
  const double foot = size.height() * 0.6;
  picture->faces = visibleFaces({20.0, top, 1.0, right, top, 1.0, right, foot, 1.0, 20.0, foot, 1.0}, {0, 1, 2, 0, 2, 3},
                                {kGreen, kRed, kRed, kGreen}, size, 0.1);
  picture->font = pictureFont(QGuiApplication::font());
  picture->palette = QGuiApplication::palette();
  const auto label = [&picture, top](const QString& text, double x) {
    PictureLabel made;
    made.text = text;
    made.at = QPointF(x, top);
    picture->labels.push_back(made);
  };
  label(QStringLiteral("Max 0.00012 mm"), 40.0);
  label(QStringLiteral("Min -0.194 mm"), right - 20.0);
  return picture;
}

// The page's font, with a bold face of its own as the application's has. On
// Windows the offscreen platform has only the fonts that a test loads, and one
// without a bold face is made bold by drawing each letter twice, a little
// aside: Qt PDF then reads every letter of a heading twice.
QString pageFont() {
#ifdef Q_OS_WIN
  const QDir fonts(QDir::fromNativeSeparators(qEnvironmentVariable("SystemRoot", QStringLiteral("C:/Windows"))) +
                   QStringLiteral("/Fonts"));
  const int regular = QFontDatabase::addApplicationFont(fonts.filePath(QStringLiteral("segoeui.ttf")));
  const int bold = QFontDatabase::addApplicationFont(fonts.filePath(QStringLiteral("segoeuib.ttf")));
  CHECK(regular >= 0 && bold >= 0);
  const QStringList families = QFontDatabase::applicationFontFamilies(bold);
  CHECK(!families.isEmpty());
  if (!families.isEmpty()) {
    return QStringLiteral("'%1'").arg(families.first());
  }
#endif
  return QStringLiteral("sans-serif");
}

// The query's page in small: sections of a heading and a line, a table of many
// rows with a name longer than its column, and two pictures.
QString page() {
  QString html = QStringLiteral("<!DOCTYPE html><html><head><style>body{font-family:%1;font-size:10pt;}"
                                "th,td{border-width:1px;border-style:solid;padding-left:6px;}</style></head><body>"
                                "<h1>Beam: simulation report</h1>\n")
                     .arg(pageFont());
  for (int k = 10; k < 50; ++k) {
    html += QStringLiteral("<h3>Section%1</h3>\n<p>Words%1 under it.</p>\n").arg(k);
  }
  html += QStringLiteral("<h2>Results</h2>\n<h3>Load cases</h3>\n<table>\n<thead><tr><th>Load case</th>"
                         "<th>Largest displacement</th><th>Largest stress</th><th>Lowest safety factor</th>"
                         "<th>Body</th></tr></thead>\n<tbody>\n");
  const QString name = QStringLiteral("Bracket_left_with_ribs_and_bosses_for_the_second_mount").repeated(2);
  for (int row = 0; row < 90; ++row) {
    html += QStringLiteral("<tr><td>Case%1</td><td>0.194\u00a0mm at (100, 20, 10)\u00a0mm</td><td>30.5\u00a0MPa</td>"
                           "<td>7.7</td><td>%2</td></tr>\n")
                .arg(row)
                .arg(name);
  }
  html += QStringLiteral("</tbody></table>\n<h2>Mesh</h2>\n<table>\n<thead><tr><th>Body</th><th>Nodes</th><th>Elements</th>"
                         "<th>Largest element</th><th>Volume against the body's</th><th>Largest node distance</th>"
                         "<th>Dihedral angles</th><th>Smallest radius ratio</th><th>Slivers</th><th>Faces left out</th>"
                         "<th>Meshing time</th></tr></thead>\n<tbody>\n<tr><td>Body1</td><td>6083</td><td>3302</td>"
                         "<td>5\u00a0mm</td><td>0.0001243\u00a0%</td><td>7.161e-15\u00a0mm</td><td>35.26° to 100.4°</td>"
                         "<td>0.4712 (mean 0.8123)</td><td>0</td><td>0</td><td>0.05123\u00a0s</td></tr>\n"
                         "</tbody></table>\n<h2>Pictures</h2>\n");
  for (std::size_t k = 0; k < 2; ++k) {
    html += QStringLiteral("<figure><img src=\"%1\" alt=\"\"><figcaption>Picture%2 caption<br>"
                           "<span>palette: Traffic Palette</span></figcaption></figure>\n")
                .arg(reportFigureName(k))
                .arg(static_cast<int>(k) + 1);
  }
  return html + QStringLiteral("</body></html>");
}

// The mesh table's lines as they are laid out: a word of a heading and a value
// with its unit are each on one line, and no text is wider than the page.
void checkMeshTable(const ReportPages& pages) {
  QStringList lines;
  for (QTextBlock block = pages.document().begin(); block.isValid(); block = block.next()) {
    const QTextLayout* layout = block.layout();
    for (int k = 0; k < layout->lineCount(); ++k) {
      const QTextLine line = layout->lineAt(k);
      QString text = block.text().mid(line.textStart(), line.textLength());
      lines << text.remove(QChar(0x2060)).remove(QChar(0x200B)).trimmed();
      CHECK(line.naturalTextWidth() <= pages.body().width() + 1.0);
    }
  }
  for (const QString& whole : {QStringLiteral("Elements"), QStringLiteral("Dihedral"), QStringLiteral("distance"),
                               QStringLiteral("Slivers"), QStringLiteral("0.0001243\u00a0%"),
                               QStringLiteral("7.161e-15\u00a0mm"), QStringLiteral("0.05123\u00a0s")}) {
    const bool found = std::any_of(lines.begin(), lines.end(), [&whole](const QString& line) { return line.contains(whole); });
    CHECK(found);
    if (!found) {
      std::fprintf(stderr, "report_pages: no line has the whole of %s\n", qPrintable(whole));
    }
  }
}

#ifdef MITCAD_QT_PDF
bool alike(const QColor& a, const QColor& b) {
  return std::abs(a.red() - b.red()) < 30 && std::abs(a.green() - b.green()) < 30 && std::abs(a.blue() - b.blue()) < 30;
}

// The columns of a page, 0 to 1 across it, where a color is seen first and last.
std::pair<double, double> acrossOf(const QImage& image, const QColor& color) {
  int first = -1;
  int last = -1;
  for (int x = 0; x < image.width(); ++x) {
    for (int y = 0; y < image.height(); ++y) {
      if (alike(image.pixelColor(x, y), color)) {
        first = first < 0 ? x : first;
        last = x;
        break;
      }
    }
  }
  return {static_cast<double>(first) / image.width(), static_cast<double>(last) / image.width()};
}

// `margin`: of the page's width, on each side.
void checkPages(const QString& path, double margin) {
  QPdfDocument document;
  CHECK(document.load(path) == QPdfDocument::Error::None);
  QStringList texts;
  for (int k = 0; k < document.pageCount(); ++k) {
    texts << document.getAllText(k).text();
  }
  CHECK(texts.size() >= 4);
  int tablePages = 0;
  int pictures = 0;
  for (int k = 0; k < texts.size(); ++k) {
    const QString& text = texts.at(k);
    // Each heading with its words, and neither on a second page out of sight.
    for (int section = 10; section < 50; ++section) {
      const bool heading = text.contains(QStringLiteral("Section%1").arg(section));
      const bool words = text.contains(QStringLiteral("Words%1").arg(section));
      CHECK(heading == words);
      if (heading != words) {
        std::fprintf(stderr, "report_pages: page %d of %d has only the %s of section %d\n", k + 1,
                     static_cast<int>(texts.size()), heading ? "heading" : "words", section);
      }
    }
    if (text.contains(QStringLiteral("30.5"))) {
      ++tablePages;
      CHECK(text.contains(QStringLiteral("Lowest")) && text.contains(QStringLiteral("safety")));
    }
    CHECK(!text.contains(QStringLiteral("Load cases")) || text.contains(QStringLiteral("30.5")));
    CHECK(!text.contains(QStringLiteral("Pictures")) || text.contains(QStringLiteral("Picture1")));
    for (int picture = 1; picture <= 2; ++picture) {
      if (!text.contains(QStringLiteral("Picture%1 caption").arg(picture))) {
        continue;
      }
      ++pictures;
      // Both ends' marks and colors, and the caption, within the margins.
      CHECK(text.contains(QStringLiteral("Max 0.00012")) && text.contains(QStringLiteral("Min -0.194")));
      const QImage image = document.render(k, QSize(800, 1100));
      const auto [green, greenEnd] = acrossOf(image, kGreen);
      const auto [redStart, red] = acrossOf(image, kRed);
      CHECK(green >= margin - 0.01 && green < 0.45);
      CHECK(red <= 1.0 - margin + 0.01 && red > 0.5);
      CHECK(greenEnd < redStart);
    }
  }
  CHECK(tablePages >= 2);
  CHECK(pictures == 2);
}
#endif

void pageTests() {
  const QTemporaryDir folder;
  CHECK(folder.isValid());
  // A wide view and a high one.
  const std::vector<std::shared_ptr<const ReportPicture>> pictures = {beam(QSize(1200, 500)), beam(QSize(700, 1200))};
  ReportPages pages(page(), pictures);
  const QString a4 = folder.filePath(QStringLiteral("a4.pdf"));
  CHECK(writeReportPdf(pages, a4, QStringLiteral("Beam")).isEmpty());
  CHECK(pages.widestTable() > 0.0 && pages.widestTable() <= pages.body().width() + 1.0);
  checkMeshTable(pages);
  CHECK(pages.document().lastBlock().layout()->lineCount() > 0); // the last picture is laid out
  // The scenes behind the faces are the only images.
  QFile file(a4);
  CHECK(file.open(QIODevice::ReadOnly));
  const QByteArray bytes = file.readAll();
  CHECK(bytes.startsWith("%PDF-") && bytes.contains("/Font"));
  CHECK(bytes.count("/Subtype /Image") <= 2);
  // Letter, as the print dialog may choose it after A4.
  const QString letter = folder.filePath(QStringLiteral("letter.pdf"));
  {
    QPdfWriter writer(letter);
    writer.setPageLayout(QPageLayout(QPageSize(QPageSize::Letter), QPageLayout::Portrait, QMarginsF(15, 15, 15, 15),
                                     QPageLayout::Millimeter));
    pages.layOut(writer, QSizeF(writer.pageLayout().paintRectPixels(writer.resolution()).size()));
    CHECK(pages.widestTable() <= pages.body().width() + 1.0);
    checkMeshTable(pages);
    QPainter painter(&writer);
    for (int k = 0; k < pages.count(); ++k) {
      CHECK(k == 0 || writer.newPage());
      pages.paint(painter, k);
    }
  }
  // A table too wide with the smallest letters: its values are broken, and the
  // pictures after it are there.
  const QString wide = folder.filePath(QStringLiteral("wide.pdf"));
  const QString cells = QStringLiteral("<td>0.0001243\u00a0%</td>").repeated(24);
  ReportPages broken(page().replace(QStringLiteral("<h2>Pictures</h2>"),
                                    QStringLiteral("<table><tbody><tr>%1</tr></tbody></table>\n<h2>Pictures</h2>").arg(cells)),
                     pictures);
  CHECK(writeReportPdf(broken, wide, QStringLiteral("Beam")).isEmpty());
  // Each of its columns is rounded to whole dots.
  CHECK(broken.widestTable() <= broken.body().width() + 24.0);
  CHECK(broken.document().lastBlock().layout()->lineCount() > 0);
#ifdef MITCAD_QT_PDF
  checkPages(a4, 15.0 / 210.0);
  checkPages(letter, 15.0 / 215.9);
  checkPages(wide, 15.0 / 210.0);
#else
  std::fprintf(stderr, "report_pages: no Qt PDF here: the pages are not rendered\n");
#endif
  // A folder that is not there: why.
  CHECK(!writeReportPdf(pages, folder.filePath(QStringLiteral("none/a4.pdf")), QString()).isEmpty());
}

} // namespace

int reportPagesTests() {
  failures = 0;
  pageTests();
  return failures;
}
MITCAD_UNIT_TEST(reportPagesTests);
