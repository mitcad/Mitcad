// SPDX-License-Identifier: MIT
// A simulation study's report on paper (mitcad#7830,
// app/command-notes/simulate-report-pictures.md): the page of the
// simulation_report query laid out on the pages of a PDF or a printer, with
// - each picture of the view as drawings, as wide as the page and never
//   wider or higher than it, its caption under it on the same page;
// - each table within the page's width: long names are parted, then the
//   letters made smaller; a heading's word and a value with its unit stay
//   whole (mitcad#8158); its headings again on every page it goes on to;
// - no heading alone at the foot of a page.
// Plain Qt Gui; read by the unit test report_pages.
#pragma once

#include <cstddef>
#include <memory>
#include <utility>
#include <vector>

#include <QObject>
#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QTextBlock>
#include <QTextDocument>
#include <QTextFormat>
#include <QTextObjectInterface>

class QPaintDevice;
class QPainter;
class QTextTable;

namespace mitcad::simulate {

struct ReportPicture; // ReportPicture.hpp

// The name the page's `index`th picture has as its source.
QString reportFigureName(std::size_t index);

// The pictures of the page, drawn where the text has them.
class ReportFigures : public QObject, public QTextObjectInterface {
  Q_OBJECT
  Q_INTERFACES(QTextObjectInterface)

public:
  explicit ReportFigures(std::vector<std::shared_ptr<const ReportPicture>> pictures)
      : m_pictures(std::move(pictures)) {}

  // The room a page has and the smallest height of a letter, both in the
  // paper's dots.
  void setPage(const QSizeF& body, double smallest);

  QSizeF intrinsicSize(QTextDocument* document, int position, const QTextFormat& format) override;
  void drawObject(QPainter* painter, const QRectF& rect, QTextDocument* document, int position,
                  const QTextFormat& format) override;

private:
  const ReportPicture* pictureOf(const QTextFormat& format) const;

  std::vector<std::shared_ptr<const ReportPicture>> m_pictures;
  QSizeF m_body;
  double m_smallest = 0.0;
};

class ReportPages {
public:
  // The query's page, its pictures named by reportFigureName.
  ReportPages(QString html, std::vector<std::shared_ptr<const ReportPicture>> pictures);

  // Lays the page out on paper of `device` with `room` dots to print on.
  void layOut(QPaintDevice& device, const QSizeF& room);
  int count() const { return m_count; }
  // Page `index`, from 0, its number at its foot.
  void paint(QPainter& painter, int index) const;

  const QTextDocument& document() const { return *m_document; }
  // The room of a page above its number.
  QSizeF body() const { return m_body; }
  // The widest table's width in dots, no more than the body's.
  double widestTable() const;

private:
  void separateFigures();
  void fitTables();
  void breakWords(bool anywhere);
  void keepTogether();
  std::vector<QTextTable*> tables() const;
  // The top and the foot of a block's line on the endless page.
  double lineTop(const QTextBlock& block, int line) const;
  double lineFoot(const QTextBlock& block, int line) const;
  int pageAt(double y) const;

  QString m_html;
  std::vector<std::shared_ptr<const ReportPicture>> m_pictures;
  std::unique_ptr<QTextDocument> m_document;
  std::unique_ptr<ReportFigures> m_figures;
  QSizeF m_room;
  QSizeF m_body;
  int m_count = 0;
};

// The report as a PDF of A4 pages with 15 mm margins; empty when written, else
// why not.
QString writeReportPdf(ReportPages& pages, const QString& path, const QString& title);

} // namespace mitcad::simulate
