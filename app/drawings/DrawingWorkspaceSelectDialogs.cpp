// SPDX-License-Identifier: MIT
// The Quick Select and Image Adjust dialogs of 2D drafting in the Drawing
// workspace (mitcad#5453, app/COMMANDS.md "2D drafting: the Quick Select
// and Image Adjust dialogs"). The command line's Quick Select (`qselect`),
// Image Adjust (`imageadjust`) and PDF Adjust (`pdfadjust`) as dialogs
// (DraftQuickSelectDialog.hpp, DraftImageAdjustDialog.hpp), opened from:
//
// - the Drafting tab's Quick Select… (drafting.qselect) and the Properties
//   section's Quick Select button;
// - the Properties section's Image Adjust… and PDF Adjust… for a selection
//   that holds images or PDF underlays;
// - the drawing area's context menu (Quick Select…, and Image Adjust… or
//   PDF Adjust… for the selection), with no command running;
// - the command line: qselect typed with no command running, imageadjust
//   and pdfadjust with images or PDF underlays selected; a dash before the
//   name (-qselect) runs the command line's steps instead, as the
//   established programs type it, and so does imageadjust with nothing
//   selected (its first step asks for the images).
//
// Quick Select asks the model what each choice offers
// (`drafting_quick_select_choices`) and selects with `drafting_select`
// `filter`; the status bar says how many it found. Image Adjust changes the
// images with `drafting_adjust_image` as the values change, a moment after
// the last change (the view shows them while a slider is dragged); OK
// merges those steps into one undo step (`merge_undo`, the step's own
// label), Cancel takes them back (`undo` without keeping them for Redo).
//
// Convert PDF… (mitcad#8119, app/command-notes/convert-pdf.md), beside PDF
// Adjust… in both places, asks the model what the selected underlay becomes
// (`drafting_pdf_conversion`), says it with what is left out, and replaces
// it with `drafting_convert_pdf`, one undo step.
//
// Logs (for the UI tests): "Drafting drawing area at x,y" (its middle in
// the window, when it moves), "Drafting context menu: <entries>",
// "Drafting dialog from the command line: qselect", "Quick Select dialog
// found <n> entities, <m> selected", "Image Adjust dialog for <n>
// image(s)" (or "PDF underlay(s)"), "Image Adjust preview: <json>",
// "Image Adjust kept: <n> step(s) as one" and "Image Adjust closed by
// Cancel: <n> step(s) taken back", "Convert PDF asks: <json>", "Convert PDF
// cancelled", "Convert PDF refused: <why>" and "Convert PDF made <n>
// objects".
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <exception>
#include <memory>

#include <QAction>
#include <QDebug>
#include <QDialog>
#include <QFormLayout>
#include <QJsonDocument>
#include <QJsonValue>
#include <QLabel>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QSet>
#include <QTimer>

#include "../browser/DocumentHost.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UndoSteps.hpp"
#include "../mcp/LogNames.hpp"
#include "DraftCommandLine.hpp"
#include "DraftImageAdjustDialog.hpp"
#include "DraftQuickSelectDialog.hpp"
#include "DraftingCanvas.hpp"

namespace mitcad::drawings {
namespace {

const QString kImageType = QStringLiteral("IMAGE");
const QString kPdfType = QStringLiteral("PDFUNDERLAY");

// How long after the last change Image Adjust's preview is sent: the
// slider's moves while it is dragged come together.
constexpr int kPreviewDelayMs = 60;

QString compactJson(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

} // namespace

void DrawingWorkspace::setUpDraftDialogs() {
  if (m_draftCanvas == nullptr) {
    return;
  }
  // The drawing area's own menu, with no command running.
  m_draftCanvas->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_draftCanvas, &QWidget::customContextMenuRequested, this,
          [this](const QPoint& at) { draftContextMenu(at); });
  // Its middle logged where it is, for the UI tests' context menu there.
  auto logged = std::make_shared<QString>();
  new PlaceWatcher(m_draftCanvas, [this, logged] {
    if (!uiPlacesLogged() || m_draftCanvas == nullptr || !m_draftCanvas->isVisible()) {
      return;
    }
    const QPoint middle = m_draftCanvas->mapTo(window(), m_draftCanvas->rect().center());
    const QString line = QStringLiteral("Drafting drawing area at %1,%2").arg(middle.x()).arg(middle.y());
    if (line != *logged) {
      *logged = line;
      qDebug().noquote() << line;
    }
  });
  m_imageAdjustTimer = new QTimer(this);
  m_imageAdjustTimer->setSingleShot(true);
  m_imageAdjustTimer->setInterval(kPreviewDelayMs);
  connect(m_imageAdjustTimer, &QTimer::timeout, this, [this] { previewImageAdjust(); });
}

std::optional<int> DrawingWorkspace::draftDialogSheet() const {
  return m_modelShown ? std::nullopt : std::optional<int>(m_sheet);
}

int DrawingWorkspace::draftUndoDepth() const {
  try {
    return m_host.model()
        .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt(-1);
  } catch (const std::exception&) {
    return -1;
  }
}

QJsonObject DrawingWorkspace::draftDialogInput(const QJsonObject& input) {
  if (m_draftLine == nullptr || !m_draftLine->runningCommand().isEmpty() ||
      input.value(QStringLiteral("input")).toString() != QLatin1String("text")) {
    return {};
  }
  const QString typed = input.value(QStringLiteral("text")).toString().trimmed().toLower();
  QString which;
  if (typed == QLatin1String("qselect") || typed == QLatin1String("quick select")) {
    which = QStringLiteral("qselect");
  } else if (typed == QLatin1String("imageadjust") || typed == QLatin1String("image adjust")) {
    which = QStringLiteral("imageadjust");
  } else if (typed == QLatin1String("pdfadjust") || typed == QLatin1String("pdf adjust")) {
    which = QStringLiteral("pdfadjust");
  } else {
    return {};
  }
  // With nothing of its kind selected, Image Adjust's steps ask for it.
  if (which != QLatin1String("qselect") &&
      draftSelectedOfKind(which == QLatin1String("pdfadjust") ? kPdfType : kImageType, nullptr).isEmpty()) {
    return {};
  }
  qDebug().noquote() << QStringLiteral("Drafting dialog from the command line: %1").arg(which);
  // Opened once the line has shown this answer (an empty prompt).
  afterEvent([this, which] {
    if (which == QLatin1String("qselect")) {
      openDraftQuickSelect();
    } else {
      openDraftImageAdjust(which == QLatin1String("pdfadjust"));
    }
  });
  return QJsonObject{{QStringLiteral("dialog"), which}};
}

void DrawingWorkspace::draftContextMenu(const QPoint& at) {
  if (!isOpen() || !m_modelShown || m_draftLine == nullptr || m_draftCanvas == nullptr) {
    return;
  }
  // A command's steps keep the right button as they have it.
  if (!m_draftLine->runningCommand().isEmpty()) {
    return;
  }
  QMenu menu(this);
  menu.setObjectName(QStringLiteral("draftingAreaMenu"));
  QAction* quick = menu.addAction(themeIcon(QStringLiteral("quick-select")), tr("Quick Select…"));
  quick->setToolTip(tr("Selects the entities of a type whose property matches a value"));
  QAction* image = nullptr;
  QAction* pdf = nullptr;
  QAction* convert = nullptr;
  if (!draftSelectedOfKind(kImageType, nullptr).isEmpty()) {
    image = menu.addAction(tr("Image Adjust…"));
    image->setToolTip(tr("Adjusts the brightness, contrast and fade of the selected images"));
  }
  if (!draftSelectedOfKind(kPdfType, nullptr).isEmpty()) {
    pdf = menu.addAction(tr("PDF Adjust…"));
    pdf->setToolTip(tr("Adjusts the fade, contrast and monochrome of the selected PDF underlays"));
    convert = menu.addAction(tr("Convert PDF…"));
    convert->setToolTip(tr("Replaces the selected PDF underlay with lines, polylines, fills and texts to edit"));
  }
  QStringList entries;
  for (const QAction* action : menu.actions()) {
    entries << action->text();
  }
  addSymbolActions(menu, entries); // mitcad#6225
  qDebug().noquote() << QStringLiteral("Drafting context menu: %1").arg(entries.join(QStringLiteral(", ")));
  const QAction* chosen = execMenu(&menu, m_draftCanvas->mapToGlobal(at));
  if (chosen == nullptr) {
    return;
  }
  if (chosen == quick) {
    openDraftQuickSelect();
  } else if (chosen == image) {
    openDraftImageAdjust(false);
  } else if (chosen == pdf) {
    openDraftImageAdjust(true);
  } else if (chosen == convert) {
    convertDraftPdf();
  }
}

QJsonArray DrawingWorkspace::draftSelectedOfKind(const QString& dxfType, QJsonObject* first) const {
  if (!isOpen()) {
    return {};
  }
  QJsonObject selectionQuery{{QStringLiteral("query"), QStringLiteral("drafting_selection")},
                             {QStringLiteral("drawing"), m_drawing}};
  const std::optional<int> sheet = draftDialogSheet();
  if (sheet) {
    selectionQuery.insert(QStringLiteral("sheet"), *sheet);
  }
  const QJsonArray selected = draftingQuery(selectionQuery).value(QStringLiteral("handles")).toArray();
  if (selected.isEmpty()) {
    return {};
  }
  QSet<QString> chosen;
  for (const QJsonValue& handle : selected) {
    chosen.insert(handle.toString().toUpper());
  }
  // The images' and underlays' values, as their attachments list them.
  const QJsonObject images = draftingQuery(
      QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_images")}, {QStringLiteral("drawing"), m_drawing}});
  const QString kind = dxfType == kPdfType ? QStringLiteral("pdf") : QStringLiteral("image");
  QJsonArray out;
  for (const QJsonValue& value : images.value(QStringLiteral("images")).toArray()) {
    const QJsonObject attachment = value.toObject();
    if (attachment.value(QStringLiteral("kind")).toString() != kind) {
      continue;
    }
    for (const QJsonValue& placedValue : attachment.value(QStringLiteral("placed")).toArray()) {
      const QJsonObject placed = placedValue.toObject();
      const QString handle = placed.value(QStringLiteral("handle")).toString();
      if (!chosen.contains(handle.toUpper())) {
        continue;
      }
      out.append(handle);
      if (first != nullptr && first->isEmpty()) {
        *first = placed;
      }
    }
  }
  return out;
}

void DrawingWorkspace::openDraftQuickSelect() {
  if (!isOpen() || m_cutSheet || m_draftLine == nullptr) {
    return;
  }
  // A command running ends first, as Esc ends it.
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  const QString drawing = m_drawing;
  const std::optional<int> sheet = draftDialogSheet();
  auto choices = [this, drawing, sheet](const QJsonObject& asked) {
    if (!isOpen() || m_drawing != drawing) {
      return QJsonObject();
    }
    QJsonObject query = asked;
    query.insert(QStringLiteral("query"), QStringLiteral("drafting_quick_select_choices"));
    query.insert(QStringLiteral("drawing"), drawing);
    if (sheet) {
      query.insert(QStringLiteral("sheet"), *sheet);
    }
    return draftingQuery(query);
  };
  auto select = [this, drawing, sheet](const QJsonObject& filter) -> QString {
    if (!isOpen() || m_drawing != drawing) {
      return tr("The drawing was closed.");
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_select")},
                        {QStringLiteral("drawing"), drawing},
                        {QStringLiteral("how"), QStringLiteral("filter")},
                        {QStringLiteral("filter"), filter}};
    if (sheet) {
      command.insert(QStringLiteral("sheet"), *sheet);
    }
    QJsonObject answer;
    if (!draftSelect(command, &answer)) {
      const QString why = m_host.lastCancelled() ? QString() : mitcad::modelMessage(m_host.lastError());
      return why.isEmpty() ? tr("The entities could not be selected.") : why;
    }
    const int found = answer.value(QStringLiteral("found")).toInt();
    const int count = answer.value(QStringLiteral("count")).toInt();
    qDebug().noquote() << QStringLiteral("Quick Select dialog found %1 entities, %2 selected").arg(found).arg(count);
    setStatus(tr("Quick Select found %n entities.", "", found), false);
    return QString();
  };
  auto* dialog = new DraftQuickSelectDialog(choices, select, this);
  dialog->setAttribute(Qt::WA_DeleteOnClose);
  setErrorStyleSheet(dialog->refusal());
  connect(dialog, &QDialog::finished, this, [](int result) {
    qDebug().noquote() << QStringLiteral("Quick Select dialog closed: %1")
                              .arg(result == QDialog::Accepted ? QStringLiteral("OK") : QStringLiteral("Cancel"));
  });
  qDebug().noquote() << QStringLiteral("Quick Select dialog opened on the %1")
                            .arg(sheet ? QStringLiteral("sheet %1").arg(*sheet + 1) : QStringLiteral("model space"));
  dialog->open();
}

void DrawingWorkspace::openDraftImageAdjust(bool pdf) {
  if (!isOpen() || m_cutSheet || m_draftLine == nullptr || m_imageAdjust || m_imageAdjustTimer == nullptr) {
    return;
  }
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  QJsonObject first;
  const QJsonArray handles = draftSelectedOfKind(pdf ? kPdfType : kImageType, &first);
  if (handles.isEmpty()) {
    setStatus(pdf ? tr("Select a PDF underlay first: PDF Adjust changes the selected PDF underlays.")
                  : tr("Select an image first: Image Adjust changes the selected images."),
              true);
    return;
  }
  // An open drawing sketch is finished before the previews' steps are
  // counted (mitcad#6820).
  leaveOpenSketch(pdf ? QStringLiteral("PDF Adjust") : QStringLiteral("Image Adjust"));
  ImageAdjustSession session;
  session.handles = handles;
  session.pdf = pdf;
  session.sheet = draftDialogSheet();
  session.depth = draftUndoDepth();
  auto* dialog = new DraftImageAdjustDialog(pdf ? DraftImageAdjustDialog::Kind::Pdf : DraftImageAdjustDialog::Kind::Image,
                                            first, this);
  dialog->setAttribute(Qt::WA_DeleteOnClose);
  session.applied = dialog->values();
  m_imageAdjust = session;
  connect(dialog, &DraftImageAdjustDialog::changed, this, [this](const QJsonObject& values) {
    if (m_imageAdjust) {
      m_imageAdjust->pending = values;
      m_imageAdjustTimer->start();
    }
  });
  connect(dialog, &QDialog::finished, this, [this](int result) { endImageAdjust(result == QDialog::Accepted); });
  qDebug().noquote() << QStringLiteral("Image Adjust dialog for %1 %2")
                            .arg(handles.size())
                            .arg(pdf ? QStringLiteral("PDF underlay(s)") : QStringLiteral("image(s)"));
  dialog->open();
}

void DrawingWorkspace::previewImageAdjust() {
  if (!m_imageAdjust || m_imageAdjust->pending.isEmpty()) {
    return;
  }
  const QJsonObject values = m_imageAdjust->pending;
  m_imageAdjust->pending = QJsonObject();
  if (values == m_imageAdjust->applied || !isOpen()) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_adjust_image")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("handles"), m_imageAdjust->handles}};
  if (m_imageAdjust->sheet) {
    command.insert(QStringLiteral("sheet"), *m_imageAdjust->sheet);
  }
  for (auto it = values.begin(); it != values.end(); ++it) {
    command.insert(it.key(), it.value());
  }
  if (run(command)) {
    m_imageAdjust->applied = values;
    qDebug().noquote() << QStringLiteral("Image Adjust preview: %1").arg(compactJson(values));
  }
}

void DrawingWorkspace::endImageAdjust(bool keep) {
  if (!m_imageAdjust) {
    return;
  }
  m_imageAdjustTimer->stop();
  // OK keeps the last values even when their preview had not been sent.
  if (keep) {
    previewImageAdjust();
  }
  const ImageAdjustSession session = *m_imageAdjust;
  m_imageAdjust.reset();
  if (!isOpen() || session.depth < 0) {
    return;
  }
  const int steps = draftUndoDepth() - session.depth;
  if (keep) {
    // The previews' steps: one undo step, under the label of the last.
    if (steps > 1) {
      QString label;
      try {
        label = m_host.model()
                    .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("document")}})
                    .value(QStringLiteral("undo"))
                    .toString();
      } catch (const std::exception&) {
        label.clear();
      }
      if (label.isEmpty()) {
        label = session.pdf ? QStringLiteral("PDF Adjust") : QStringLiteral("Image Adjust");
      }
      run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                      {QStringLiteral("depth"), session.depth},
                      {QStringLiteral("label"), label}});
    }
    qDebug().noquote() << QStringLiteral("Image Adjust kept: %1 step(s) as one").arg(std::max(steps, 0));
    return;
  }
  // Cancel: the previews' steps taken back, the redo steps left as they
  // were.
  const UndoSteps previews(
      session.depth, [this](const QJsonObject& command) { return run(command); }, [this] { return draftUndoDepth(); },
      [this] { return m_host.lastCancelled(); });
  const int undone = previews.rollBack();
  qDebug().noquote() << QStringLiteral("Image Adjust closed by Cancel: %1 step(s) taken back").arg(undone);
}

void DrawingWorkspace::convertDraftPdf() {
  if (!isOpen() || m_cutSheet || m_draftLine == nullptr) {
    return;
  }
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  const QJsonArray handles = draftSelectedOfKind(kPdfType, nullptr);
  if (handles.size() != 1) {
    setStatus(tr("Select one PDF underlay: Convert PDF converts one at a time."), true);
    return;
  }
  // An open drawing sketch is finished first, as for PDF Adjust: the
  // conversion is a step of its own.
  leaveOpenSketch(QStringLiteral("Convert PDF"));
  const QString drawing = m_drawing;
  QJsonObject asked{{QStringLiteral("drawing"), drawing}, {QStringLiteral("handle"), handles.first()}};
  if (const std::optional<int> sheet = draftDialogSheet()) {
    asked.insert(QStringLiteral("sheet"), *sheet);
  }
  // What it becomes and what is left out, asked of the model before
  // anything changes; a page with nothing to convert is refused here.
  QJsonObject query = asked;
  query.insert(QStringLiteral("query"), QStringLiteral("drafting_pdf_conversion"));
  QJsonObject made;
  try {
    made = readModel().queryObject(query);
  } catch (const std::exception& e) {
    const QString why = mitcad::modelMessage(QString::fromUtf8(e.what()));
    qDebug().noquote() << QStringLiteral("Convert PDF refused: %1").arg(logname::text(why));
    setStatus(why, true);
    return;
  }
  const int lines = made.value(QStringLiteral("lines")).toInt();
  const int polylines = made.value(QStringLiteral("polylines")).toInt();
  const int fills = made.value(QStringLiteral("fills")).toInt();
  const int texts = made.value(QStringLiteral("texts")).toInt();
  QStringList parts;
  if (lines > 0) {
    parts << tr("%n line(s)", nullptr, lines);
  }
  if (polylines > 0) {
    parts << tr("%n polyline(s)", nullptr, polylines);
  }
  if (fills > 0) {
    parts << tr("%n fill(s)", nullptr, fills);
  }
  if (texts > 0) {
    parts << tr("%n text(s)", nullptr, texts);
  }
  QStringList details;
  for (const QJsonValue note : made.value(QStringLiteral("notes")).toArray()) {
    details << mitcad::modelMessage(note.toString());
  }
  QMessageBox box(details.isEmpty() ? QMessageBox::Question : QMessageBox::Warning, tr("Convert PDF"),
                  tr("Replace the selected PDF with objects you can edit: %1?").arg(QLocale().createSeparatedList(parts)),
                  QMessageBox::Cancel, this);
  details << tr("The PDF file does not change. Undo brings the PDF back.");
  box.setInformativeText(details.join(QLatin1Char('\n')));
  const QPushButton* convert = box.addButton(tr("C&onvert"), QMessageBox::AcceptRole);
  box.setEscapeButton(QMessageBox::Cancel);
  qDebug().noquote() << QStringLiteral("Convert PDF asks: %1").arg(compactJson(made));
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != convert) {
    qDebug().noquote() << QStringLiteral("Convert PDF cancelled");
    return;
  }
  // The drawing may have been closed under the question.
  if (!isOpen() || m_drawing != drawing) {
    return;
  }
  QJsonObject command = asked;
  command.insert(QStringLiteral("cmd"), QStringLiteral("drafting_convert_pdf"));
  if (run(command)) {
    const int count = lines + polylines + fills + texts;
    qInfo().noquote() << QStringLiteral("Convert PDF made %1 objects").arg(count);
    setStatus(tr("The PDF was converted to %n object(s).", nullptr, count), false);
  }
}

void DrawingWorkspace::addDraftAdjustButtons(const QJsonObject& answer) {
  bool images = false;
  bool pdfs = false;
  for (const QJsonValue& value : answer.value(QStringLiteral("types")).toArray()) {
    const QString type = value.toObject().value(QStringLiteral("type")).toString();
    images = images || type.compare(kImageType, Qt::CaseInsensitive) == 0;
    pdfs = pdfs || type.compare(kPdfType, Qt::CaseInsensitive) == 0;
  }
  if (images) {
    auto* adjust = new QPushButton(tr("Image Adjust…"));
    adjust->setObjectName(QStringLiteral("draftImageAdjust"));
    adjust->setToolTip(tr("Adjusts the brightness, contrast and fade of the selected images"));
    m_form->addRow(adjust);
    connect(adjust, &QPushButton::clicked, this, [this] {
      afterEvent([this] { openDraftImageAdjust(false); });
    });
  }
  if (pdfs) {
    auto* adjust = new QPushButton(tr("PDF Adjust…"));
    adjust->setObjectName(QStringLiteral("draftPdfAdjust"));
    adjust->setToolTip(tr("Adjusts the fade, contrast and monochrome of the selected PDF underlays"));
    m_form->addRow(adjust);
    connect(adjust, &QPushButton::clicked, this, [this] {
      afterEvent([this] { openDraftImageAdjust(true); });
    });
    auto* convert = new QPushButton(tr("Convert PDF…"));
    convert->setObjectName(QStringLiteral("draftConvertPdf"));
    convert->setToolTip(tr("Replaces the selected PDF underlay with lines, polylines, fills and texts to edit"));
    m_form->addRow(convert);
    connect(convert, &QPushButton::clicked, this, [this] {
      afterEvent([this] { convertDraftPdf(); });
    });
  }
}

} // namespace mitcad::drawings
