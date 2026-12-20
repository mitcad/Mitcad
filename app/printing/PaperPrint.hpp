// SPDX-License-Identifier: MIT
#pragma once

// File › Print… (mitcad#1089): what is printed as a picture in millimetres,
// how the pictures go on pages, and the system's print dialog.
//
// - A drawing's sheets: each sheet on a page of its own size, at its scale
//   (printSheets); a printer that cannot change its paper between pages
//   gets each sheet at its size on paper of its size in either
//   orientation, else fitted to its paper after a question that shows the
//   scale (scaledSheets, mitcad#4582).
// - A sketch or a cut sheet: one picture at 1:1, tiled over as many pages as
//   it needs with an overlap, alignment marks and each page's row and column
//   (planActual), or fitted to one page (planFit).
// - The Cut List and Bill of Materials print as their PDF lays them out
//   (build/ListPages.hpp, paintListPages), and so does the Keyboard and
//   Mouse Overview's cheat sheet (mitcad#2095) on the paper of listPaper.
//
// The pages are painted in the printable area's millimetres (the paint
// rectangle of the printer's page layout), y down; paintPage scales them to
// the device. With MITCAD_TEST_PRINT_PDF set to a file, askPrinter skips
// the system's dialog and prints to that PDF file instead (the UI tests).

#include <functional>
#include <memory>
#include <vector>

#include <QLineF>
#include <QLocale>
#include <QMarginsF>
#include <QPageLayout>
#include <QPointF>
#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QTransform>
#include <QVector>

class QPainter;
class QPrinter;
class QWidget;

namespace mitcad::printing {

// Something to print: its size in millimetres and how it paints itself in
// them (x right, y down, the origin at its top left). `scale` is how many
// millimetres of paper a millimetre of the picture takes (1 at 1:1), so
// that texts, arrows and line widths can keep their size on paper.
//
// `extent`, when set, is the part of the picture's plane it paints at a
// scale (picture mm, (0, 0, size) at 1:1): a picture whose symbols and
// values keep their paper size reaches further below 1:1 (mitcad#1308).
// Its size on paper (the extent times the scale) must grow with the scale.
struct PrintPicture {
  QString name;
  QSizeF size;
  std::function<void(QPainter& painter, double scale)> paint;
  std::function<QRectF(double scale)> extent;
  // A drawing sheet plotted fitted to its paper (mitcad#4756, its plot
  // settings' fit): printed within the printer's printable area, so that
  // the margins the printer cannot print on cut nothing off (printSheets).
  bool fitPrintable = false;
  bool valid() const { return size.width() > 0.0 && size.height() > 0.0 && paint != nullptr; }
  QRectF extentAt(double scale) const { return extent ? extent(scale) : QRectF(QPointF(0.0, 0.0), size); }
};

enum class PrintScale { Actual, Fit };

// What a page shows, in the printable area's millimetres (y down).
struct PrintPage {
  int row = 0;    // from 0
  int column = 0; // from 0
  QRectF source;  // the part of the picture on the page (picture mm)
  QRectF area;    // where it goes on the page (page mm): the clip
  QTransform toPage; // picture mm to page mm
  QString label;     // "Row 1, column 2 (page 2 of 4)"; empty on a single page
  std::vector<QLineF> guides;  // the overlaps' edges (page mm), dashed
  std::vector<QPointF> marks;  // alignment crosses (page mm)
};

struct PrintPlan {
  int rows = 1;
  int columns = 1;
  double scale = 1.0;   // paper mm per picture mm
  double overlap = 0.0; // mm, between tiles
  QSizeF printable;
  std::vector<PrintPage> pages;
  int pageCount() const { return static_cast<int>(pages.size()); }
};

// The overlap of tiled pages and the band at the top of a tiled page that
// holds its label (mm).
constexpr double kTileOverlap = 10.0;
constexpr double kLabelBand = 6.0;
// The margins of a page that prints a picture (mm), before the printer's
// own minimum.
constexpr double kPageMargin = 10.0;

// A picture at 1:1 on pages of a printable area: one page, centred, when it
// fits; else tiles in rows and columns under a label band, each overlapping
// the next by `overlap`, with the overlaps' edges and alignment crosses
// that come out at the same place of the picture on both pages.
PrintPlan planActual(const QSizeF& picture, const QSizeF& printable, double overlap = kTileOverlap);
// A picture scaled to one page, centred, as large as fits.
PrintPlan planFit(const QSizeF& picture, const QSizeF& printable);
PrintPlan plan(PrintScale scale, const QSizeF& picture, const QSizeF& printable);
// The same for a picture with its extent at each scale: fitted to one page
// at the largest scale whose extent fits, the page's source that extent
// (mitcad#1308); 1:1 tiles by its size.
PrintPlan planFit(const PrintPicture& picture, const QSizeF& printable);
PrintPlan plan(PrintScale scale, const PrintPicture& picture, const QSizeF& printable);

// The printable area of a page layout (mm), and a layout of a paper with
// the margins of a picture's page.
QSizeF printableSize(const QPageLayout& layout);
QPageLayout pictureLayout(QPageSize::PageSizeId paper, QPageLayout::Orientation orientation);
// The orientation of `paper` in which the picture needs fewer pages (1:1)
// or is larger (fit); portrait when both are the same.
QPageLayout::Orientation bestOrientation(PrintScale scale, const QSizeF& picture, QPageSize::PageSizeId paper);
QPageLayout::Orientation bestOrientation(PrintScale scale, const PrintPicture& picture, QPageSize::PageSizeId paper);

// A paper as the Print panel remembers it (`print/paper`): its key ("A4",
// "Letter"), the same in every language of the UI (mitcad#1156).
QString paperSetting(QPageSize::PageSizeId paper);
// The paper of a remembered setting among `papers`: by its key, else (a
// setting from before mitcad#1156) by its display name; `fallback` when
// none matches.
QPageSize::PageSizeId paperFromSetting(const QString& setting, const std::vector<QPageSize::PageSizeId>& papers,
                                       QPageSize::PageSizeId fallback);
// The paper of a list printed in portrait (the Keyboard and Mouse
// Overview's cheat sheet, mitcad#2095): the paper File › Print remembers
// (`saved`, the setting `print/paper`) when it is A4 or Letter, else Letter
// under the US measurement system and A4 under the others, as the Print
// panel chooses.
QPageSize::PageSizeId listPaper(const QString& saved, QLocale::MeasurementSystem system);
// The setting File › Print remembers its paper in.
QString savedPrintPaper();

// Paints one page: `painter` has its origin at the printable area's top left
// in device pixels, `pixelsPerMm` of them a millimetre.
void paintPage(QPainter& painter, double pixelsPerMm, const PrintPlan& pagePlan, const PrintPage& page,
               const PrintPicture& picture);

// The pages of `to` (from 1, ascending) that print what pages `pages` (from
// 1) of `from` show, both plans of the same picture: in each of those
// pages' source, the fewest columns of `to` that cover its width and the
// fewest rows that cover its height (each the column or row that reaches
// furthest from where the cover has got to). The same pages when `to` lays
// the picture out as `from` does; pages out of `from` are left out.
std::vector<int> mapPages(const PrintPlan& from, const std::vector<int>& pages, const PrintPlan& to);

// Prints the picture on the printer's pages (its page layout as it is): the
// pages the printer's page range asks for, or all. With `offered` (the plan
// whose page count the print dialog's range was offered for, mitcad#1156),
// the range picks pages of that plan, mapped onto the pages printed
// (mapPages) when the dialog changed the paper or its orientation. The
// number of pages printed, or -1 with the reason.
int printPicture(QPrinter& printer, const PrintPicture& picture, PrintScale scale, QString& error,
                 const PrintPlan* offered = nullptr);

// A page layout of a sheet's size: the paper of that size, in the
// orientation the size gives, without margins.
QPageLayout sheetLayout(const QSizeF& sheet);
// Prints sheets each on a page of its size, at its scale, the printer set
// to full pages (the page range's sheets, or all). A printer that cannot
// change its paper while it prints (any but a PDF file) takes each sheet's
// size only for the first page; each sheet goes on its paper as placeSheet
// places it: at its size, turned a quarter when the paper has its size the
// other way round, scaled down only on a smaller paper (`fitted` counts
// the sheets printed scaled); a plot fitted to its paper (`fitPrintable`)
// as sheetPlace places it. The number of pages, or -1 with the reason.
int printSheets(QPrinter& printer, const QVector<PrintPicture>& sheets, QString& error, int* fitted = nullptr);
// Where printSheets draws a sheet of `sheet` size on a page (mitcad#4756),
// in the page's millimeters (`paper`: its full rectangle): from the
// paper's corner at the sheet's size when the paper has it; else fitted
// to the paper, centered (`*fitted` set). A sheet plotted fitted to its
// paper (`fitPrintable`) is fitted to the paper less the printer's
// unprintable margins (`unprintable`), centered there, not counted as
// fitted when the paper has its size. The scale is the place's width over
// the sheet's.
QRectF sheetPlace(const QSizeF& sheet, const QRectF& paper, const QMarginsF& unprintable, bool fitPrintable,
                  bool* fitted = nullptr);

// How a sheet goes on a paper (both in mm; mitcad#4582, GitHub #1599):
// - the paper has the sheet's size (within 0.5 mm): at its size, from the
//   paper's top left;
// - the paper has its size the other way round (a landscape sheet on a
//   portrait paper of its size, as a printer driver that keeps an
//   orientation of its own leaves it): at its size, turned a quarter, its
//   top along the paper's left edge, as a landscape page prints;
// - a paper the sheet fits on in either orientation: at its size,
//   centred, unturned when it fits both ways;
// - a smaller paper: scaled down to fit it, centred, turned when that
//   shows it larger (unturned when both are the same).
// A sheet is never enlarged: on a larger paper it keeps the drawing's
// scale.
struct SheetPlacement {
  double scale = 1.0; // paper mm per sheet mm
  bool turned = false;
  QTransform toPaper; // sheet mm to paper mm
  // Whether the sheet prints at another size than its own.
  bool scaled() const;
};
SheetPlacement placeSheet(const QSizeF& sheet, const QSizeF& paper);
// Paints a sheet placed on its paper: `painter` has its origin at the
// paper's top left in device pixels, `pixelsPerMm` of them a millimetre;
// the sheet is clipped to its size.
void paintSheet(QPainter& painter, double pixelsPerMm, const PrintPicture& sheet, const SheetPlacement& placement);

// A sheet that would print scaled: its page (from 1) and its scale.
struct ScaledSheet {
  int page = 0;
  double scale = 1.0;
};
// The sheets printSheets would print scaled (mitcad#4582): of `sizes`, the
// pages `wanted` (from 1, ascending), each on `paper` (a printer that
// keeps the paper of its first page) or, without it, on a page of its own
// size (a PDF file; scaled only when no paper has that size).
std::vector<ScaledSheet> scaledSheets(const QVector<QSizeF>& sizes, const std::vector<int>& wanted,
                                      const QSizeF* paper);
// The same on a printer as its print dialog left it: its page range's
// sheets (or all) on its paper, or each on its own for a PDF file.
std::vector<ScaledSheet> scaledSheets(const QPrinter& printer, const QVector<PrintPicture>& sheets);
// A scale as a percentage, to a tenth without a trailing zero, in the
// UI's language: "77.3%", "141%", "99.6%".
QString scalePercent(double scale);
// The question before a job that would print sheets scaled: `text` what
// is wrong, `details` each page and its scale (empty when the job is one
// page), at most twelve and how many more. `pages` is the job's number of
// pages.
struct ScaledSheetsText {
  QString text;
  QString details;
};
ScaledSheetsText scaledSheetsText(const std::vector<ScaledSheet>& scaled, int pages);

// A drawing's sheet as the model wrote it to an SVG file (millimetres: its
// view box); invalid with the reason when the file cannot be read.
PrintPicture svgPicture(const QString& path, QString* error = nullptr);

// Whether page `number` (from 1) is to be printed: the printer's page
// range, or every page when it has none.
bool pageWanted(const QPrinter& printer, int number);

// Runs `work` on a worker thread and waits for it while the application
// keeps painting and running its timers but takes no input, so that no
// other command starts meanwhile. When the work takes longer than
// `noteAfterMs`, a note with `note` (and the title `title`) shows over
// `parent` until it ends.
void waitForWork(QWidget* parent, const QString& title, const QString& note, const std::function<void()>& work,
                 int noteAfterMs = 500);

// The printer to print on, at high resolution: the system's default printer,
// or its first one when none is the default (Qt's choice), or a PDF printer
// when the system has none. Finding it can keep the print system busy for a
// minute (mitcad#1591: CUPS sets up a queue for a network printer it found
// but has not used lately and waits for that printer to answer, which a
// sleeping one does not), so where CUPS answers (Linux and the other Unix
// systems but macOS) it is found on a worker thread with waitForWork, the
// note "Looking for printers…" after half a second instead of a frozen
// window. Logged ("Printer found in <n> ms: <name>") when it took longer.
std::unique_ptr<QPrinter> newPrinter(QWidget* parent);

// The system's print dialog for a document of `pages` pages (0: unknown,
// then without a page range): printer, paper, copies. False when it was
// cancelled. With MITCAD_TEST_PRINT_PDF set, no dialog: the printer prints
// to that PDF file (logged "Print dialog skipped (test): <path>").
bool askPrinter(QPrinter& printer, QWidget* parent, int pages);
// Where the printer prints, for the log: the PDF file, or the printer's
// name.
QString printerTarget(const QPrinter& printer);

} // namespace mitcad::printing
