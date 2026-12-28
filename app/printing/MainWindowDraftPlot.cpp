// SPDX-License-Identifier: MIT
// A drawing's sheets on the system's printer (mitcad#4756, app/COMMANDS.md
// "2D drafting: plot to the system's printer"): File › Print… of a drawing
// and Plot typed on the drafting command line. Each sheet is written as
// Export Drawing writes it (SVG) with its plot settings (mitcad#4749: plot
// style table, line weights, paper, quarter turns, fit), then printed
// through Qt PrintSupport on every platform: the printer starts on the
// first sheet's paper, the system's print dialog chooses the printer, the
// paper and the copies, and a sheet fitted to its paper is printed within
// the printable area (printing::printSheets). The UI tests print to a PDF
// file (MITCAD_TEST_PRINT_PDF), never to a printer.
#include "../MainWindow.hpp"

#include <memory>
#include <utility>

#include <QDebug>
#include <QPrinter>
#include <QStringList>
#include <QTemporaryDir>
#include <QTimer>
#include <QVector>
#include <QtLogging>

#include "../drawings/DrawingWorkspace.hpp"
#include "../mcp/LogNames.hpp"
#include "PaperPrint.hpp"

namespace mitcad {
namespace {

QString plotMillimeters(double value) { return QString::number(value, 'g', 6); }

} // namespace

void MainWindow::connectDraftPlot() {
  connect(m_drawingWorkspace, &drawings::DrawingWorkspace::plotRequested, this, [this](const QList<int>& sheets) {
    // After the command line's response: the print dialog is modal.
    QTimer::singleShot(0, this, [this, sheets] {
      if (drawingOpen() && !m_drawingWorkspace->isCutSheet()) {
        printDrawingSheets(sheets, true);
      }
    });
  });
}

void MainWindow::printDrawingSheets(const QList<int>& sheets, bool plot) {
  const QString name = m_drawingWorkspace->name();
  const auto failed = [this, plot](const QString& what, const QString& error) {
    if (plot) {
      qWarning().noquote() << QStringLiteral("Plot of %1 failed: %2").arg(what, logname::text(error));
      showStatus(tr("Could not plot %1: %2").arg(what, error), NoticeLevel::Error);
    } else {
      qWarning().noquote() << QStringLiteral("Print of %1 failed: %2").arg(what, logname::text(error));
      showStatus(tr("Could not print %1: %2").arg(what, error), NoticeLevel::Error);
    }
  };
  QTemporaryDir folder;
  if (!folder.isValid()) {
    failed(name, folder.errorString());
    return;
  }
  QString error;
  QStringList warnings;
  const QVector<drawings::DrawingWorkspace::PrintSheet> written =
      m_drawingWorkspace->writePrintSheets(folder.path(), sheets, error, &warnings);
  if (written.isEmpty()) {
    failed(name, error);
    return;
  }
  QVector<printing::PrintPicture> pictures;
  QStringList sizes;
  QStringList plotted;
  for (const drawings::DrawingWorkspace::PrintSheet& sheet : written) {
    printing::PrintPicture picture = printing::svgPicture(sheet.file, &error);
    if (!picture.valid()) {
      failed(name, error);
      return;
    }
    picture.fitPrintable = sheet.fit;
    const QString size = QStringLiteral("%1 x %2 mm")
                             .arg(plotMillimeters(picture.size.width()), plotMillimeters(picture.size.height()));
    sizes << size;
    plotted << QStringLiteral("sheet %1 (%2, %3, %4)")
                   .arg(QString::number(sheet.sheet + 1), size,
                        sheet.fit ? QStringLiteral("fit") : QStringLiteral("1:1"),
                        sheet.styleTable.isEmpty() ? QStringLiteral("no plot style table") : sheet.styleTable);
    pictures << picture;
  }
  // Found without freezing the window (mitcad#1591); on the first sheet's
  // paper, which the dialog may change.
  const std::unique_ptr<QPrinter> made = printing::newPrinter(this);
  QPrinter& printer = *made;
  // The print job's name, which a printer that writes a file may offer as
  // its name: the design's file name (mitcad#5484).
  printer.setDocName(m_drawingWorkspace->fileBaseName());
  printer.setCreator(QStringLiteral("MitCad"));
  printer.setFullPage(true);
  printer.setPageLayout(printing::sheetLayout(pictures.first().size));
  // A job that would print sheets scaled asks first (mitcad#4582).
  if (!askSheetPrinter(printer, pictures)) {
    return;
  }
  int fitted = 0;
  const int pages = printing::printSheets(printer, pictures, error, &fitted);
  if (pages < 0) {
    failed(name, error);
    return;
  }
  const QString fittedNote = fitted > 0 ? QStringLiteral(", %1 fitted to the paper").arg(fitted) : QString();
  if (plot) {
    qInfo().noquote() << QStringLiteral("Plotted drawing %1: %2 page(s), %3%4 to %5")
                             .arg(name)
                             .arg(pages)
                             .arg(plotted.join(QStringLiteral(", ")), fittedNote, printing::printerTarget(printer));
  } else {
    qInfo().noquote() << QStringLiteral("Printed drawing %1: %2 page(s), sheets %3%4 to %5")
                             .arg(name)
                             .arg(pages)
                             .arg(sizes.join(QStringLiteral(", ")), fittedNote, printing::printerTarget(printer));
  }
  QString said = plot ? tr("Plotted %1 on %n page(s).", nullptr, pages).arg(name)
                      : tr("Printed %1 on %n page(s).", nullptr, pages).arg(name);
  // What the plot could not do as its settings ask (a plot style table
  // not there), in words.
  for (const QString& warning : std::as_const(warnings)) {
    qInfo().noquote() << QStringLiteral("%1 warning: %2").arg(plot ? QStringLiteral("Plot") : QStringLiteral("Print"),
                                                             logname::text(warning));
    said += QStringLiteral(" ") + warning;
  }
  showStatus(said, warnings.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning);
}

} // namespace mitcad
