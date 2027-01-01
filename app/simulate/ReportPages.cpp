// SPDX-License-Identifier: MIT
// A simulation study's report on paper: see ReportPages.hpp.
#include "ReportPages.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <utility>

#include <QAbstractTextDocumentLayout>
#include <QCoreApplication>
#include <QFontMetricsF>
#include <QIODevice>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPaintDevice>
#include <QPainter>
#include <QPalette>
#include <QPdfWriter>
#include <QRectF>
#include <QSaveFile>
#include <QTextBlock>
#include <QTextBlockFormat>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextFormat>
#include <QTextFragment>
#include <QTextFrame>
#include <QTextFrameFormat>
#include <QTextLayout>
#include <QTextLine>
#include <QTextOption>
#include <QTextTable>
#include <QTextTableCell>
#include <QTextTableFormat>

#include "ReportPicture.hpp"

namespace mitcad::simulate {
namespace {

constexpr double kHighestFigure = 0.72; // of a page, so that its caption has room
constexpr double kSmallestLetter = 7.5; // points, in a picture
constexpr double kPageNumber = 9.0;     // points
constexpr double kLetters = 10.0;       // points, the page's own
constexpr int kLongName = 12;           // letters a table never parts
constexpr double kNarrower[] = {0.85, 0.7, 0.6}; // the letters of a table too wide
constexpr char16_t kBreak = 0x200B;     // a line may end here, seen by nobody
constexpr char16_t kNoBreak = 0x2060;   // and here it may not
constexpr double kPdfMargin = 15.0;     // mm

double dotsOf(const QPaintDevice& device, double points) { return points * device.logicalDpiY() / 72.0; }

bool isFigure(const QTextFragment& fragment) { return fragment.isValid() && fragment.charFormat().isImageFormat(); }

// Where a long word may be parted: after a joint of it, else every kLongName
// letters. Positions in the text, from its end.
std::vector<int> partings(const QString& text) {
  std::vector<int> found;
  int run = 0;       // letters since the last place for a line's end
  bool unit = false; // after a number and its no-break space
  for (int i = 0; i < static_cast<int>(text.size()); ++i) {
    const QChar letter = text.at(i);
    if (letter == QChar(0x00A0)) {
      unit = true;
    } else if (letter.isSpace()) {
      run = 0;
      unit = false;
      continue;
    }
    ++run;
    const bool joint = letter == QLatin1Char('_') || letter == QLatin1Char('-') || letter == QLatin1Char('.') ||
                       letter == QLatin1Char('/') || letter == QLatin1Char(':');
    // Never inside a number or between a number and its unit.
    const bool more = i + 1 < static_cast<int>(text.size());
    const bool value =
        unit || letter.isDigit() || (more && (text.at(i + 1).isDigit() || text.at(i + 1) == QChar(0x00A0)));
    if (more && !letter.isHighSurrogate() && !value &&
        ((joint && run > 3) || run >= kLongName)) {
      found.push_back(i + 1);
      run = 0;
    }
  }
  std::reverse(found.begin(), found.end());
  return found;
}

// Before what follows a number's decimal point: the layout would end a line
// there. Positions in the text, from its end.
std::vector<int> decimalPoints(const QString& text) {
  std::vector<int> found;
  for (int i = static_cast<int>(text.size()) - 2; i > 0; --i) {
    if (text.at(i) == QLatin1Char('.') && text.at(i - 1).isDigit() && text.at(i + 1).isDigit()) {
      found.push_back(i + 1);
    }
  }
  return found;
}

} // namespace

QString reportFigureName(std::size_t index) {
  return QStringLiteral("mitcad-view-%1.png").arg(static_cast<int>(index) + 1);
}

// ---------------------------------------------------------------------------
// The pictures

void ReportFigures::setPage(const QSizeF& body, double smallest) {
  m_body = body;
  m_smallest = smallest;
}

const ReportPicture* ReportFigures::pictureOf(const QTextFormat& format) const {
  const QString name = format.toImageFormat().name();
  for (std::size_t i = 0; i < m_pictures.size(); ++i) {
    if (name == reportFigureName(i)) {
      return m_pictures[i].get();
    }
  }
  return nullptr;
}

QSizeF ReportFigures::intrinsicSize(QTextDocument*, int, const QTextFormat& format) {
  const ReportPicture* picture = pictureOf(format);
  if (picture == nullptr || picture->empty() || m_body.isEmpty()) {
    return QSizeF(0.0, 0.0);
  }
  // A dot less than the page: a line of its very width is taken for too long.
  return QSizeF(picture->image.size())
      .scaled(QSizeF(m_body.width() - 1.0, m_body.height() * kHighestFigure), Qt::KeepAspectRatio);
}

void ReportFigures::drawObject(QPainter* painter, const QRectF& rect, QTextDocument*, int, const QTextFormat& format) {
  if (const ReportPicture* picture = pictureOf(format); picture != nullptr && !picture->empty()) {
    drawPicture(*painter, rect, *picture, m_smallest);
  }
}

// ---------------------------------------------------------------------------
// The pages

ReportPages::ReportPages(QString html, std::vector<std::shared_ptr<const ReportPicture>> pictures)
    : m_html(std::move(html)), m_pictures(std::move(pictures)), m_document(std::make_unique<QTextDocument>()) {}

void ReportPages::layOut(QPaintDevice& device, const QSizeF& room) {
  // Made anew: another paper has other breaks.
  m_document = std::make_unique<QTextDocument>();
  m_figures = std::make_unique<ReportFigures>(m_pictures);
  m_room = room;
  // Whole dots: the layout's sum of the pages is then the same as paint()'s.
  m_body = QSizeF(room.width(), std::max(1.0, std::floor(room.height() - 2.0 * dotsOf(device, kPageNumber))));
  m_figures->setPage(m_body, dotsOf(device, kSmallestLetter));
  m_document->documentLayout()->registerHandler(QTextFormat::ImageObject, m_figures.get());
  m_document->documentLayout()->setPaintDevice(&device);
  m_document->setUndoRedoEnabled(false);
  m_document->setDocumentMargin(0.0);
  breakWords(false);
  m_document->setHtml(m_html);
  QTextFrameFormat whole = m_document->rootFrame()->frameFormat();
  whole.setMargin(0.0);
  whole.setPadding(0.0);
  whole.setBorder(0.0);
  m_document->rootFrame()->setFrameFormat(whole);
  separateFigures();
  for (QTextTable* table : tables()) {
    QTextTableFormat format = table->format();
    format.setHeaderRowCount(1);
    table->setFormat(format);
  }
  m_document->setPageSize(m_body);
  fitTables();
  keepTogether();
  m_count = std::max(1, m_document->pageCount());
}

// Each picture at the start of a paragraph of its own, its caption under it:
// the page's figures follow each other in one.
void ReportPages::separateFigures() {
  std::vector<int> places;
  for (QTextBlock block = m_document->begin(); block.isValid(); block = block.next()) {
    for (auto at = block.begin(); !at.atEnd(); ++at) {
      const QTextFragment fragment = at.fragment();
      if (!isFigure(fragment)) {
        continue;
      }
      // Two pictures of one format are one fragment.
      for (int k = 0; k < fragment.length(); ++k) {
        places.push_back(fragment.position() + k);
      }
    }
  }
  std::sort(places.rbegin(), places.rend());
  for (const int place : places) {
    QTextCursor cursor(m_document.get());
    cursor.setPosition(place + 1);
    cursor.insertText(QString(QChar::LineSeparator), QTextCharFormat());
    cursor.setPosition(place);
    if (!cursor.atBlockStart()) {
      cursor.insertBlock();
    }
  }
}

std::vector<QTextTable*> ReportPages::tables() const {
  std::vector<QTextTable*> found;
  for (QTextFrame* frame : m_document->rootFrame()->childFrames()) {
    if (auto* table = qobject_cast<QTextTable*>(frame)) {
      found.push_back(table);
    }
  }
  return found;
}

double ReportPages::widestTable() const {
  double widest = 0.0;
  for (QTextTable* table : tables()) {
    widest = std::max(widest, m_document->documentLayout()->frameBoundingRect(table).width());
  }
  return widest;
}

// Every table within the page's width: numbers whole, long names parted, the
// letters smaller step by step, and words broken anywhere only when nothing
// else helps. Leaves the document laid out to its end, which keepTogether
// needs: a change in one laid out in part loses what comes after it.
void ReportPages::fitTables() {
  const auto tooWide = [this](QTextTable* table) {
    return m_document->documentLayout()->frameBoundingRect(table).width() > m_body.width() + 1.0;
  };
  const auto eachBlock = [](QTextTable* table, const auto& visit) {
    for (int row = 0; row < table->rows(); ++row) {
      for (int column = 0; column < table->columns(); ++column) {
        const QTextTableCell cell = table->cellAt(row, column);
        for (auto at = cell.begin(); !at.atEnd(); ++at) {
          if (const QTextBlock block = at.currentBlock(); block.isValid()) {
            visit(block);
          }
        }
      }
    }
  };
  const auto put = [this](const QTextBlock& block, const std::vector<int>& places, char16_t what) {
    QTextCursor cursor(m_document.get());
    for (const int at : places) {
      cursor.setPosition(block.position() + at);
      cursor.insertText(QString(QChar(what)));
    }
  };
  // The changes to a table as one: else each lays the document out again.
  const auto asOne = [this](const auto& change) {
    QTextCursor cursor(m_document.get());
    cursor.beginEditBlock();
    change();
    cursor.endEditBlock();
  };
  const std::vector<QTextTable*> all = tables();
  // Laid out to its end first: the layout is made in steps, and a change before
  // its last one left what comes after without lines, and out of the pages.
  static_cast<void>(m_document->documentLayout()->documentSize());
  // A column is then as wide as its widest number (mitcad#8158).
  asOne([&] {
    for (QTextTable* table : all) {
      eachBlock(table, [&put](const QTextBlock& block) { put(block, decimalPoints(block.text()), kNoBreak); });
    }
  });
  bool fits = true;
  for (QTextTable* table : all) {
    if (!tooWide(table)) {
      continue;
    }
    // Long names first, which else hold a column as wide as they are.
    asOne([&] {
      eachBlock(table, [&put](const QTextBlock& block) { put(block, partings(block.text()), kBreak); });
    });
    double now = 1.0;
    for (const double share : kNarrower) {
      if (!tooWide(table)) {
        break;
      }
      const double times = share / now;
      now = share;
      asOne([&] {
        eachBlock(table, [times](const QTextBlock& block) {
          if (block.begin().atEnd()) {
            return; // an empty cell
          }
          const double points = block.begin().fragment().charFormat().fontPointSize();
          QTextCharFormat smaller;
          smaller.setFontPointSize((points > 0.0 ? points : kLetters) * times);
          QTextCursor cursor(block);
          cursor.movePosition(QTextCursor::EndOfBlock, QTextCursor::KeepAnchor);
          cursor.mergeCharFormat(smaller);
        });
      });
    }
    fits = fits && !tooWide(table);
  }
  // A long name in a heading or a line of text.
  for (QTextBlock block = m_document->begin(); block.isValid(); block = block.next()) {
    m_document->documentLayout()->blockBoundingRect(block); // laid out up to here
    const QTextLayout* layout = block.layout();
    for (int line = 0; line < layout->lineCount(); ++line) {
      if (layout->lineAt(line).naturalTextWidth() > m_body.width()) {
        put(block, partings(block.text()), kBreak);
        break;
      }
    }
  }
  if (!fits) {
    breakWords(true); // rather than lose a column at the paper's edge
    static_cast<void>(m_document->documentLayout()->documentSize()); // begun anew by that: to its end, as above
  }
}

// Whether a word may be broken anywhere when its line has no room for it. The
// layout else breaks headings and values before it lets a table grow.
void ReportPages::breakWords(bool anywhere) {
  QTextOption option = m_document->defaultTextOption();
  option.setWrapMode(anywhere ? QTextOption::WrapAtWordBoundaryOrAnywhere : QTextOption::WordWrap);
  m_document->setDefaultTextOption(option);
}

double ReportPages::lineTop(const QTextBlock& block, int line) const {
  const double top = m_document->documentLayout()->blockBoundingRect(block).top();
  const QTextLayout* layout = block.layout();
  return line < layout->lineCount() ? top + layout->lineAt(line).y() : top;
}

double ReportPages::lineFoot(const QTextBlock& block, int line) const {
  const QTextLayout* layout = block.layout();
  return lineTop(block, line) + (line < layout->lineCount() ? layout->lineAt(line).height() : 0.0);
}

int ReportPages::pageAt(double y) const { return static_cast<int>(std::floor(y / m_body.height())); }

void ReportPages::keepTogether() {
  const auto heading = [](const QTextBlock& block) { return block.isValid() && block.blockFormat().headingLevel() > 0; };
  const auto tableOf = [this](const QTextBlock& block) {
    QTextCursor cursor(m_document.get());
    cursor.setPosition(block.position());
    return cursor.currentTable();
  };
  // A new page before a block, or before the headings that belong to it.
  const auto breakBefore = [&](QTextBlock block, QTextTable* table) {
    QTextBlock first = table != nullptr ? m_document->findBlock(table->firstCursorPosition().position()) : block;
    bool headed = false;
    for (QTextBlock before = first.previous(); heading(before); before = before.previous()) {
      block = before;
      headed = true;
    }
    if (table != nullptr && !headed) {
      QTextTableFormat format = table->format();
      format.setPageBreakPolicy(QTextFormat::PageBreak_AlwaysBefore);
      table->setFormat(format);
      return;
    }
    QTextBlockFormat format;
    format.setPageBreakPolicy(QTextFormat::PageBreak_AlwaysBefore);
    QTextCursor cursor(block);
    cursor.mergeBlockFormat(format);
  };
  // From the first page on: a break moves only what comes after it.
  std::vector<int> moved; // blocks already given a page of their own
  for (QTextBlock block = m_document->begin(); block.isValid(); block = block.next()) {
    QTextTable* table = tableOf(block);
    QTextBlock last = block; // what must be on the page `block` begins on
    int line = 0;
    if (table != nullptr) {
      if (block != m_document->findBlock(table->firstCursorPosition().position())) {
        continue;
      }
      // The headings with the first row under them.
      last = m_document->findBlock(table->cellAt(std::min(1, table->rows() - 1), 0).firstCursorPosition().position());
    } else if (!block.begin().atEnd() && isFigure(block.begin().fragment())) {
      line = std::max(0, block.layout()->lineCount() - 1);
    } else if (heading(block)) {
      line = std::max(0, block.layout()->lineCount() - 1);
      const QTextBlock next = block.next();
      if (next.isValid() && !heading(next) && tableOf(next) == nullptr &&
          (next.begin().atEnd() || !isFigure(next.begin().fragment()))) {
        last = next;
        line = 0;
      }
    } else {
      continue;
    }
    if (pageAt(lineTop(block, 0) + 1.0) == pageAt(lineFoot(last, line) - 1.0)) {
      // At the top of a page, its heading left on the one before.
      const QTextBlock before = block.previous();
      if (!heading(before) || pageAt(lineTop(before, 0) + 1.0) == pageAt(lineTop(block, 0) + 1.0)) {
        continue;
      }
    }
    if (std::find(moved.begin(), moved.end(), block.blockNumber()) != moved.end()) {
      continue; // higher than a page
    }
    moved.push_back(block.blockNumber());
    breakBefore(block, table);
  }
}

void ReportPages::paint(QPainter& painter, int index) const {
  const QRectF part(0.0, index * m_body.height(), m_body.width(), m_body.height());
  painter.save();
  painter.translate(0.0, -part.top());
  painter.setClipRect(part);
  QAbstractTextDocumentLayout::PaintContext context;
  // Less than the page by a hair: a line that begins where the page ends touches
  // it, and its text would be in the PDF on both pages, out of sight on this one.
  context.clip = part.adjusted(0.0, 0.5, 0.0, -0.5);
  // Black on paper, whatever the window's theme.
  context.palette.setColor(QPalette::Text, Qt::black);
  m_document->documentLayout()->draw(&painter, context);
  painter.restore();
  painter.save();
  QFont font = m_document->defaultFont();
  font.setPointSizeF(kPageNumber);
  painter.setFont(font);
  painter.setPen(Qt::black);
  painter.drawText(QRectF(0.0, m_body.height(), m_room.width(), m_room.height() - m_body.height()),
                   Qt::AlignRight | Qt::AlignBottom, QString::number(index + 1));
  painter.restore();
}

QString writeReportPdf(ReportPages& pages, const QString& path, const QString& title) {
  const auto unwritten = [] {
    return QCoreApplication::translate("SimulationReport", "the PDF could not be written");
  };
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return file.errorString();
  }
  {
    QPdfWriter writer(&file);
    writer.setCreator(QStringLiteral("MitCad"));
    writer.setTitle(title);
    writer.setPageLayout(QPageLayout(QPageSize(QPageSize::A4), QPageLayout::Portrait,
                                     QMarginsF(kPdfMargin, kPdfMargin, kPdfMargin, kPdfMargin),
                                     QPageLayout::Millimeter));
    pages.layOut(writer, QSizeF(writer.pageLayout().paintRectPixels(writer.resolution()).size()));
    QPainter painter;
    bool written = painter.begin(&writer);
    for (int page = 0; written && page < pages.count(); ++page) {
      written = page == 0 || writer.newPage();
      if (written) {
        pages.paint(painter, page);
      }
    }
    if (!painter.isActive() || !painter.end() || !written) {
      file.cancelWriting();
      return unwritten();
    }
  }
  return file.commit() ? QString() : file.errorString();
}

} // namespace mitcad::simulate
