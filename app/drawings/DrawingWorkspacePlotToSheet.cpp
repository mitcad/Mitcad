// SPDX-License-Identifier: MIT
// The model space on a sheet (mitcad#5584, app/COMMANDS.md "2D drafting: the
// model space on a sheet"): Plot to Sheet on the Model tab and Model Space
// View on a sheet, commands of the app's own on the drafting command line
// (draftInput hands their input here), so that their points take the
// drafting snaps, their options are links and typed words, and Esc ends
// them as it ends the model's commands.
//
// Plot to Sheet: the area of the model space (Extents, the default; two
// corners, or a named view of the model space), the sheet (one of the
// drawing's, or a new one of a size), then the sheet's tab with the view's
// frame and the model's curves in it following the pointer at the scale
// chosen (on the line or in the panel, while placing too) until a click
// places it with `drafting_add_viewport`. A sheet's tab chosen, a click on
// a sheet or a sheet chosen in the panel while no area is picked takes the
// whole drawing and starts placing there (mitcad#5593). A new sheet is
// added to place it on and taken back (undone) before the view is placed,
// the sheet and the view then one undo step; Esc takes it back too, so
// that nothing is changed. A scale never crops the area: the frame is the
// area at the scale.
//
// Model Space View: two corners of the view's frame on the sheet, the
// model's extents fitted into it, or at the scale chosen the whole extents
// in a frame of their size at that scale, centred between the two corners
// (mitcad#5593: never a frame-sized crop of them; the frame's handles crop
// on purpose).
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>

#include <QComboBox>
#include <QDebug>
#include <QFont>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPolygonF>
#include <QTransform>

#include "../browser/DocumentHost.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UndoSteps.hpp"
#include "DraftBackground.hpp"
#include "DraftCommandLine.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"
#include "ViewportPlacing.hpp"

namespace mitcad::drawings {

namespace {

// The command line's names of the two commands.
QString plotCommandName(bool fromSheet) {
  return fromSheet ? QStringLiteral("modelspaceview") : QStringLiteral("plottosheet");
}

// Which of the two a typed name starts: 1 Plot to Sheet, 2 Model Space
// View, 0 neither. Their names as the completion lists them, any case,
// with or without spaces, and their aliases.
int typedPlotCommand(const QString& text) {
  QString name = text.trimmed().toLower();
  name.remove(QLatin1Char(' '));
  if (name == QLatin1String("plottosheet") || name == QLatin1String("pts")) {
    return 1;
  }
  if (name == QLatin1String("modelspaceview") || name == QLatin1String("msv")) {
    return 2;
  }
  return 0;
}

// A number for the log: up to six decimals, no "-0".
QString plotNumber(double value) {
  double rounded = std::round(value * 1.0e6) / 1.0e6;
  if (std::abs(rounded) < 5.0e-7) {
    rounded = 0.0;
  }
  return QString::number(rounded, 'g', 12);
}

QString plotPointText(const QPointF& p) { return QStringLiteral("%1,%2").arg(plotNumber(p.x()), plotNumber(p.y())); }

QString plotRectText(const QRectF& r) {
  return QStringLiteral("%1 to %2").arg(plotPointText(r.topLeft()), plotPointText(r.bottomRight()));
}

QPointF plotPointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

QJsonObject plotOptionJson(const QString& id, const QString& name) {
  return QJsonObject{{QStringLiteral("id"), id}, {QStringLiteral("name"), name}};
}

// The space's points to the painter's, as the hooks give them.
QTransform plotTransformOf(const std::function<QPointF(const QPointF&)>& toWidget) {
  const QPointF o = toWidget(QPointF(0.0, 0.0));
  const QPointF x = toWidget(QPointF(1.0, 0.0)) - o;
  const QPointF y = toWidget(QPointF(0.0, 1.0)) - o;
  return QTransform(x.x(), x.y(), y.x(), y.y(), o.x(), o.y());
}

QPolygonF plotCorners(const QRectF& r, const std::function<QPointF(const QPointF&)>& toWidget) {
  return QPolygonF{toWidget(r.topLeft()), toWidget(r.topRight()), toWidget(r.bottomRight()),
                   toWidget(r.bottomLeft())};
}

// The design's undo depth (the `document` query's), -1 when not known.
int plotUndoDepth(const DocumentHost& host) {
  try {
    refuseWhileHeld(host);
    return host.model()
        .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt(-1);
  } catch (const std::exception&) {
    return -1;
  }
}

// The sheet sizes a new sheet offers, as the model's `size` takes them.
QStringList plotSheetSizes() {
  return {QStringLiteral("A4"),     QStringLiteral("A3"),     QStringLiteral("A2"),     QStringLiteral("A1"),
          QStringLiteral("A0"),     QStringLiteral("ANSI_A"), QStringLiteral("ANSI_B"), QStringLiteral("ANSI_C"),
          QStringLiteral("ANSI_D"), QStringLiteral("ANSI_E")};
}

QString plotSizeLabel(const QString& size) { return QString(size).replace(QLatin1Char('_'), QLatin1Char(' ')); }

// The drawing's named views of its model space (`drafting_named_views`).
QJsonArray plotModelViews(const QJsonObject& answer) {
  QJsonArray out;
  for (const QJsonValue& value : answer.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    if (view.value(QStringLiteral("space")).toString() != QLatin1String("paper")) {
      out.append(view);
    }
  }
  return out;
}

QComboBox* plotCombo(const QList<QPair<QString, QString>>& choices, const QString& current) {
  auto* combo = new QComboBox;
  for (const auto& [value, label] : choices) {
    combo->addItem(label, value);
  }
  int index = combo->findData(current);
  if (index < 0 && !current.isEmpty()) {
    combo->addItem(current, current);
    index = combo->count() - 1;
  }
  combo->setCurrentIndex(std::max(0, index));
  return combo;
}

} // namespace

void DrawingWorkspace::startPlotToSheet() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  // A command running ends first, as Esc ends it (startDraftCommand).
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  qDebug().noquote() << QStringLiteral("Drafting command from the toolbar: %1").arg(plotCommandName(false));
  m_draftLine->giveText(plotCommandName(false));
  m_draftLine->field()->setFocus(Qt::OtherFocusReason);
}

void DrawingWorkspace::startModelSpaceView() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  // An open drawing sketch is finished first (mitcad#6819): the frame's
  // corners are clicked on the sheet.
  afterOpenSketch(plotCommandName(true), [this] {
    if (!m_draftLine->runningCommand().isEmpty()) {
      m_draftLine->cancel();
    }
    qDebug().noquote() << QStringLiteral("Drafting command from the toolbar: %1").arg(plotCommandName(true));
    m_draftLine->giveText(plotCommandName(true));
    m_draftLine->field()->setFocus(Qt::OtherFocusReason);
  });
}

bool DrawingWorkspace::plotTakes(const QJsonObject& input) const {
  if (m_plot.active) {
    return true;
  }
  // Only a name typed with no command running: anything else is a model
  // command's input.
  if (!m_draftLine->runningCommand().isEmpty() ||
      input.value(QStringLiteral("input")).toString() != QLatin1String("text")) {
    return false;
  }
  return typedPlotCommand(input.value(QStringLiteral("text")).toString()) != 0;
}

QJsonObject DrawingWorkspace::plotInput(const QJsonObject& input) {
  const QString kind = input.value(QStringLiteral("input")).toString();
  dropLinkTarget();
  QJsonObject response;
  if (!m_plot.active) {
    response = beginPlot(typedPlotCommand(input.value(QStringLiteral("text")).toString()) == 2);
  } else if (kind == QLatin1String("cancel")) {
    response = plotEnd(false);
  } else if (kind == QLatin1String("point")) {
    response = plotPoint(plotPointOf(input.value(QStringLiteral("at"))));
  } else if (kind == QLatin1String("option")) {
    response = plotOption(input.value(QStringLiteral("id")).toString());
  } else if (kind == QLatin1String("text")) {
    response = plotText(input.value(QStringLiteral("text")).toString());
  } else {
    // A selection or an entity is not asked: the step asked again.
    response = plotPrompt();
  }
  // As the model's answers are logged (draftInput), for the UI tests.
  qDebug().noquote() << QStringLiteral("Drafting command line: %1")
                            .arg(QString::fromUtf8(QJsonDocument(response).toJson(QJsonDocument::Compact)));
  return response;
}

void DrawingWorkspace::plotShow(const QJsonObject& response) {
  dropLinkTarget();
  qDebug().noquote() << QStringLiteral("Drafting command line: %1")
                            .arg(QString::fromUtf8(QJsonDocument(response).toJson(QJsonDocument::Compact)));
  m_draftLine->showResponse(response);
}

QJsonObject DrawingWorkspace::beginPlot(bool fromSheet) {
  m_plot = PlotState();
  m_plot.fromSheet = fromSheet;
  const std::optional<QRectF> extents = modelSpaceExtents();
  if (!extents) {
    qDebug().noquote() << QStringLiteral("Drawing %1 refused: the model space is empty")
                              .arg(fromSheet ? QStringLiteral("model space view") : QStringLiteral("plot to sheet"));
    return QJsonObject{{QStringLiteral("message"), tr("The drawing's model space has nothing to put on a sheet.")}};
  }
  // Each on its own area: typed on the other one, it switches.
  if (fromSheet && m_modelShown) {
    showModelSpace(false);
  } else if (!fromSheet && !m_modelShown) {
    showModelSpace(true);
  }
  m_plot.active = true;
  m_plot.sheet = m_sheet;
  m_plot.sheetBefore = m_sheet;
  if (fromSheet) {
    m_plot.window = *extents;
    m_plot.areaChosen = true;
    m_plot.step = PlotStep::FrameCorner;
    // At the sheet's scale where the sheet has a base view (mitcad#6965).
    if (!sheetScaleView(m_plot.sheet).isEmpty()) {
      m_plot.scale = QStringLiteral("sheet");
    }
    fetchPlotTiles(*extents);
    qDebug().noquote() << QStringLiteral("Drawing model space view started on sheet %1: extents %2")
                              .arg(m_sheet + 1)
                              .arg(plotRectText(*extents));
  } else {
    m_plot.step = PlotStep::Corner;
    qDebug().noquote() << QStringLiteral("Drawing plot to sheet started");
    // The whole drawing shown while its area is picked (mitcad#5591), with
    // the margin Zoom Extents leaves; the view before it given back by
    // plotEnd when no view is placed.
    const QRectF whole = extents->normalized();
    if (m_draftCanvas != nullptr && (whole.width() > 0.0 || whole.height() > 0.0)) {
      if (m_draftCanvas->placed()) {
        m_plot.modelViewBefore = m_draftCanvas->shownWindow();
      }
      const double margin = 0.05 * std::max(whole.width(), whole.height());
      m_draftCanvas->showWindow(whole.adjusted(-margin, -margin, margin, margin));
      qDebug().noquote() << QStringLiteral("Drawing plot to sheet: the Model tab shows the extents %1")
                                .arg(plotRectText(*extents));
    }
  }
  updatePlot();
  return plotPrompt();
}

QJsonObject DrawingWorkspace::plotPrompt(const QString& message) const {
  QString text;
  QString ask = QStringLiteral("point");
  QString answerDefault;
  QJsonArray options;
  switch (m_plot.step) {
  case PlotStep::Corner:
    text = tr("First corner of the area");
    options.append(plotOptionJson(QStringLiteral("extents"), tr("Extents")));
    options.append(plotOptionJson(QStringLiteral("view"), tr("View")));
    // Enter takes the whole drawing (mitcad#5593).
    answerDefault = tr("Extents");
    break;
  case PlotStep::OppositeCorner:
    text = tr("Opposite corner of the area");
    break;
  case PlotStep::NamedView: {
    text = tr("Name of the view");
    ask = QStringLiteral("text");
    const QJsonArray views = plotModelViews(draftingQuery(QJsonObject{
        {QStringLiteral("query"), QStringLiteral("drafting_named_views")}, {QStringLiteral("drawing"), m_drawing}}));
    for (const QJsonValue& value : views) {
      const QString name = value.toObject().value(QStringLiteral("name")).toString();
      options.append(plotOptionJson(name, name));
    }
    break;
  }
  case PlotStep::Sheet: {
    text = tr("Sheet to put it on");
    ask = QStringLiteral("option");
    const QJsonArray sheets = m_answer.value(QStringLiteral("sheets")).toArray();
    for (int i = 0; i < sheets.size(); ++i) {
      options.append(plotOptionJson(QStringLiteral("sheet:%1").arg(i),
                                    sheets.at(i).toObject().value(QStringLiteral("name")).toString()));
    }
    options.append(plotOptionJson(QStringLiteral("new"), tr("New Sheet")));
    answerDefault = sheets.at(m_plot.sheetBefore).toObject().value(QStringLiteral("name")).toString();
    break;
  }
  case PlotStep::SheetSize:
    text = tr("Size of the new sheet");
    ask = QStringLiteral("option");
    for (const QString& size : plotSheetSizes()) {
      options.append(plotOptionJson(size, plotSizeLabel(size)));
    }
    answerDefault = plotSizeLabel(m_plot.size);
    break;
  case PlotStep::Scale:
    text = tr("Scale, such as 1:10 or 2:1");
    ask = QStringLiteral("text");
    options.append(plotOptionJson(QStringLiteral("fit"), tr("Fit")));
    // The sheet's, followed as it changes (mitcad#6965).
    if (!sheetScaleView(m_plot.sheet).isEmpty()) {
      options.append(plotOptionJson(QStringLiteral("sheetscale"), tr("Sheet's Scale")));
    }
    answerDefault = plotFits() ? tr("Fit") : plotAtSheetScale() ? tr("Sheet's Scale") : m_plot.scale;
    break;
  case PlotStep::Place: {
    if (m_plot.basePoint) {
      // Placed by its base point (mitcad#5816).
      text = plotFits() && plotRatio() > 0.0
                 ? tr("Point on the sheet for the base point, fitted at %1").arg(viewportScaleText(plotRatio()))
                 : tr("Point on the sheet for the base point at %1").arg(plotScaleText());
    } else if (!plotFits()) {
      text = tr("Center of the view at %1").arg(plotScaleText());
    } else if (plotRatio() > 0.0) {
      text = tr("Center of the view, fitted at %1").arg(viewportScaleText(plotRatio()));
    } else {
      text = tr("Center of the view");
    }
    options.append(plotOptionJson(QStringLiteral("scale"), tr("Scale")));
    if (!plotFits()) {
      options.append(plotOptionJson(QStringLiteral("fit"), tr("Fit")));
    } else if (!m_plot.basePoint) {
      // Enter places it where Fit puts it, in the sheet's free area.
      answerDefault = tr("Fit");
    }
    // A point of the drafting placed on the click instead of the view's
    // middle (mitcad#5816), or the middle again.
    if (m_plot.basePoint) {
      options.append(plotOptionJson(QStringLiteral("center"), tr("Center")));
    } else {
      options.append(plotOptionJson(QStringLiteral("basepoint"), tr("Base Point")));
    }
    options.append(plotOptionJson(QStringLiteral("sheet"), tr("Sheet")));
    break;
  }
  case PlotStep::BasePoint:
    text = tr("Point of the drafting that goes where you click on the sheet");
    break;
  case PlotStep::FrameCorner:
    text = plotFits() ? tr("First corner of the view's frame")
                      : tr("First corner of the view's frame at %1").arg(plotScaleText());
    options.append(plotOptionJson(QStringLiteral("scale"), tr("Scale")));
    if (!plotFits()) {
      options.append(plotOptionJson(QStringLiteral("fit"), tr("Fit")));
    }
    break;
  case PlotStep::FrameOpposite:
    text = tr("Opposite corner of the frame");
    break;
  }
  QJsonObject prompt{{QStringLiteral("prompt"), text}, {QStringLiteral("ask"), ask}};
  if (!answerDefault.isEmpty()) {
    prompt.insert(QStringLiteral("default"), answerDefault);
  }
  if (!options.isEmpty()) {
    prompt.insert(QStringLiteral("options"), options);
  }
  QJsonObject response{{QStringLiteral("command"), plotCommandName(m_plot.fromSheet)},
                       {QStringLiteral("prompt"), prompt}};
  if (!message.isEmpty()) {
    response.insert(QStringLiteral("message"), message);
  }
  return response;
}

QJsonObject DrawingWorkspace::plotPoint(const QPointF& at) {
  switch (m_plot.step) {
  case PlotStep::Corner:
    if (!m_modelShown) {
      // A click on a sheet with no area picked: the whole drawing, placed
      // on this sheet (mitcad#5593).
      return plotWholeDrawingOn(m_sheet);
    }
    m_plot.first = at;
    m_plot.step = PlotStep::OppositeCorner;
    qDebug().noquote() << QStringLiteral("Drawing plot to sheet first corner %1").arg(plotPointText(at));
    updatePlot();
    return plotPrompt();
  case PlotStep::OppositeCorner: {
    if (!m_modelShown) {
      return plotWholeDrawingOn(m_sheet);
    }
    if (!m_plot.first) {
      return plotPrompt(tr("Pick the area's corners on the Model tab."));
    }
    const QRectF window = QRectF(*m_plot.first, at).normalized();
    if (!(window.width() > 0.0) || !(window.height() > 0.0)) {
      return plotPrompt(tr("The area has no width or no height: pick another corner."));
    }
    return plotAreaChosen(window);
  }
  case PlotStep::Place: {
    if (m_modelShown) {
      return plotPrompt(tr("Click on the sheet where the view goes."));
    }
    // On a design view, the point its Line's clicks snap to: a symbol's
    // base point onto a centerline's point (mitcad#5816).
    QPointF target = at;
    QString why;
    if (m_plot.basePoint) {
      const std::optional<QJsonObject> end = linkEndAt(at, &target, &why);
      if (!end) {
        target = at;
      }
    }
    return placePlot(target);
  }
  case PlotStep::BasePoint:
    if (!m_modelShown) {
      return plotPrompt(tr("Click the base point on the Model tab."));
    }
    m_plot.basePoint = at;
    qDebug().noquote() << QStringLiteral("Drawing plot to sheet base point %1").arg(plotPointText(at));
    showModelSpace(false);
    m_plot.step = PlotStep::Place;
    updatePlot();
    return plotPrompt();
  case PlotStep::FrameCorner:
    if (m_modelShown) {
      return plotPrompt(tr("Pick the frame's corners on the sheet."));
    }
    m_plot.first = at;
    m_plot.step = PlotStep::FrameOpposite;
    qDebug().noquote() << QStringLiteral("Drawing model space view first corner %1").arg(plotPointText(at));
    updatePlot();
    return plotPrompt();
  case PlotStep::FrameOpposite: {
    if (m_modelShown || !m_plot.first) {
      return plotPrompt(tr("Pick the frame's corners on the sheet."));
    }
    const QRectF frame = QRectF(*m_plot.first, at).normalized();
    if (!(frame.width() > 0.0) || !(frame.height() > 0.0)) {
      return plotPrompt(tr("The frame has no width or no height: pick another corner."));
    }
    return placeModelSpaceView(frame);
  }
  case PlotStep::NamedView:
  case PlotStep::Sheet:
  case PlotStep::SheetSize:
  case PlotStep::Scale:
    break;
  }
  return plotPrompt(tr("Choose one of the options first."));
}

QJsonObject DrawingWorkspace::plotText(const QString& text) {
  const QString typed = text.trimmed();
  const PlotStep step = m_plot.step;
  // A scale typed where the scale counts: at its own step, while placing
  // and at the frame's corners.
  if (step == PlotStep::Scale || step == PlotStep::Place || step == PlotStep::FrameCorner ||
      step == PlotStep::FrameOpposite) {
    bool fit = false;
    if (const std::optional<double> ratio = viewportScaleOf(typed, &fit)) {
      setPlotScale(fit ? QStringLiteral("fit") : viewportScaleText(*ratio));
      if (step == PlotStep::Scale) {
        m_plot.step = m_plot.afterScale;
      }
      return plotPrompt();
    }
  }
  // A point typed, in the area shown.
  if (const std::optional<QPointF> point = typedPoint(typed)) {
    return plotPoint(*point);
  }
  // An option by its name, its word or its first letter (that one only).
  const QJsonArray options =
      plotPrompt().value(QStringLiteral("prompt")).toObject().value(QStringLiteral("options")).toArray();
  if (!typed.isEmpty()) {
    QStringList initials;
    for (const QJsonValue& value : options) {
      const QJsonObject option = value.toObject();
      const QString id = option.value(QStringLiteral("id")).toString();
      const QString name = option.value(QStringLiteral("name")).toString();
      if (typed.compare(name, Qt::CaseInsensitive) == 0 || typed.compare(id, Qt::CaseInsensitive) == 0) {
        return plotOption(id);
      }
      if (typed.size() == 1 && name.startsWith(typed, Qt::CaseInsensitive)) {
        initials << id;
      }
    }
    if (initials.size() == 1) {
      return plotOption(initials.first());
    }
    return plotPrompt(tr("“%1” is not an answer to this step.").arg(typed));
  }
  // Enter: the step's default.
  switch (step) {
  case PlotStep::Sheet:
    return plotUseSheet(m_plot.sheetBefore);
  case PlotStep::SheetSize:
    return plotUseNewSheet(m_plot.size);
  case PlotStep::Scale:
    m_plot.step = m_plot.afterScale;
    return plotPrompt();
  case PlotStep::Place:
    if (m_plot.basePoint) {
      return plotPrompt(tr("Click where the base point goes on the sheet."));
    }
    if (plotFits()) {
      return placePlot(std::nullopt);
    }
    return plotPrompt(tr("Click where the view's center goes, or type a scale such as 1:10."));
  case PlotStep::Corner:
    // The default: the whole drawing (mitcad#5593).
    return plotOption(QStringLiteral("extents"));
  case PlotStep::OppositeCorner:
  case PlotStep::NamedView:
  case PlotStep::FrameCorner:
  case PlotStep::FrameOpposite:
  case PlotStep::BasePoint:
    break;
  }
  return plotPrompt();
}

QJsonObject DrawingWorkspace::plotOption(const QString& id) {
  // The steps whose options are their answers.
  if (m_plot.step == PlotStep::NamedView) {
    const QJsonArray views = plotModelViews(draftingQuery(QJsonObject{
        {QStringLiteral("query"), QStringLiteral("drafting_named_views")}, {QStringLiteral("drawing"), m_drawing}}));
    for (const QJsonValue& value : views) {
      const QJsonObject view = value.toObject();
      if (view.value(QStringLiteral("name")).toString().compare(id, Qt::CaseInsensitive) != 0) {
        continue;
      }
      const std::optional<QRectF> window = rectOfCorners(view.value(QStringLiteral("window")));
      if (!window || !(window->width() > 0.0) || !(window->height() > 0.0)) {
        return plotPrompt(tr("That view shows no area."));
      }
      qDebug().noquote() << QStringLiteral("Drawing plot to sheet view %1").arg(id);
      return plotAreaChosen(*window);
    }
    return plotPrompt(tr("The drawing has no view of its model space by that name."));
  }
  if (m_plot.step == PlotStep::SheetSize) {
    if (!plotSheetSizes().contains(id)) {
      return plotPrompt(tr("Choose one of the sizes."));
    }
    return plotUseNewSheet(id);
  }
  if (id == QLatin1String("extents")) {
    const std::optional<QRectF> extents = modelSpaceExtents();
    if (!extents) {
      return plotPrompt(tr("The drawing's model space has nothing to put on a sheet."));
    }
    qDebug().noquote() << QStringLiteral("Drawing plot to sheet extents");
    const QJsonObject response = plotAreaChosen(*extents);
    m_plot.areaIsExtents = true;
    m_plot.pickArea = false;
    return response;
  }
  if (id == QLatin1String("view")) {
    const QJsonArray views = plotModelViews(draftingQuery(QJsonObject{
        {QStringLiteral("query"), QStringLiteral("drafting_named_views")}, {QStringLiteral("drawing"), m_drawing}}));
    if (views.isEmpty()) {
      return plotPrompt(tr("The drawing has no named views of its model space."));
    }
    m_plot.step = PlotStep::NamedView;
    m_plot.first.reset();
    updatePlot();
    return plotPrompt();
  }
  if (id.startsWith(QLatin1String("sheet:"))) {
    bool ok = false;
    const int sheet = id.mid(6).toInt(&ok);
    if (!ok || sheet < 0 || sheet >= m_answer.value(QStringLiteral("sheets")).toArray().size()) {
      return plotPrompt(tr("The drawing has no such sheet."));
    }
    return plotUseSheet(sheet);
  }
  if (id == QLatin1String("new")) {
    m_plot.step = PlotStep::SheetSize;
    updatePlot();
    return plotPrompt();
  }
  if (id == QLatin1String("scale")) {
    m_plot.afterScale = m_plot.step;
    m_plot.step = PlotStep::Scale;
    updatePlot();
    return plotPrompt();
  }
  if (id == QLatin1String("fit")) {
    setPlotScale(QStringLiteral("fit"));
    if (m_plot.step == PlotStep::Scale) {
      m_plot.step = m_plot.afterScale;
    }
    return plotPrompt();
  }
  if (id == QLatin1String("sheetscale")) {
    if (!setPlotScale(QStringLiteral("sheet"))) {
      return plotPrompt(tr("The sheet has no base view yet, whose scale the view could follow."));
    }
    if (m_plot.step == PlotStep::Scale) {
      m_plot.step = m_plot.afterScale;
    }
    return plotPrompt();
  }
  // Base Point (mitcad#5816): a point of the drafting picked on the Model
  // tab, with its snaps (a block reference's too), goes where the sheet
  // is clicked; Center places it by its middle again.
  if (id == QLatin1String("basepoint") && m_plot.step == PlotStep::Place) {
    m_plot.step = PlotStep::BasePoint;
    showModelSpace(true);
    updatePlot();
    return plotPrompt();
  }
  if (id == QLatin1String("center") && m_plot.step == PlotStep::Place) {
    m_plot.basePoint.reset();
    updatePlot();
    return plotPrompt();
  }
  if (id == QLatin1String("sheet") && !m_plot.fromSheet) {
    // Another sheet: the new one added goes, the choice is asked again.
    takeBackAddedSheet();
    m_plot.newSheet = false;
    m_plot.step = PlotStep::Sheet;
    updatePlot();
    return plotPrompt();
  }
  return plotPrompt(tr("Choose one of the options."));
}

QJsonObject DrawingWorkspace::plotAreaChosen(const QRectF& window) {
  m_plot.window = window;
  m_plot.areaChosen = true;
  m_plot.areaIsExtents = false;
  m_plot.first.reset();
  fetchPlotTiles(window);
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet area %1").arg(plotRectText(window));
  m_plot.step = PlotStep::Sheet;
  updatePlot();
  return plotPrompt();
}

QJsonObject DrawingWorkspace::plotUseSheet(int sheet) {
  // The title block edited on the sheet left is kept first (mitcad#6418).
  if (sheet != m_sheet && !keepTitleBlock()) {
    return plotPrompt(mitcad::modelMessage(m_host.lastError()));
  }
  takeBackAddedSheet();
  m_plot.newSheet = false;
  m_plot.sheet = sheet;
  // Its tab opens, the frame following the pointer there.
  switchSheet(sheet);
  showModelSpace(false);
  fitPlot();
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet on sheet %1").arg(sheet + 1);
  m_plot.step = PlotStep::Place;
  updatePlot();
  return plotPrompt();
}

QJsonObject DrawingWorkspace::plotWholeDrawingOn(int sheet) {
  const std::optional<QRectF> extents = modelSpaceExtents();
  if (!extents) {
    return plotPrompt(tr("The drawing's model space has nothing to put on a sheet."));
  }
  m_plot.window = *extents;
  m_plot.areaChosen = true;
  m_plot.areaIsExtents = true;
  m_plot.pickArea = false;
  m_plot.first.reset();
  fetchPlotTiles(*extents);
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet: no area picked, the extents %1 taken on sheet %2")
                            .arg(plotRectText(*extents))
                            .arg(sheet + 1);
  setStatus(tr("No area was picked: the whole drawing is taken. Click on the sheet to place it."), false);
  return plotUseSheet(sheet);
}

QJsonObject DrawingWorkspace::plotPickArea() {
  takeBackAddedSheet();
  m_plot.newSheet = false;
  m_plot.pickArea = true;
  m_plot.areaChosen = false;
  m_plot.areaIsExtents = false;
  m_plot.window = QRectF();
  m_plot.tiles.clear();
  m_plot.first.reset();
  m_plot.step = PlotStep::Corner;
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet: the area to pick on the Model tab");
  showModelSpace(true);
  updatePlot();
  return plotPrompt();
}

void DrawingWorkspace::plotSheetShown() {
  if (!isOpen() || !m_plot.active || m_plot.fromSheet || m_modelShown) {
    return;
  }
  const int shown = m_sheet;
  if (!m_plot.areaChosen) {
    plotShow(plotWholeDrawingOn(shown));
    return;
  }
  // Placing on it already (or choosing its scale).
  if ((m_plot.step == PlotStep::Place || m_plot.step == PlotStep::Scale) && shown == m_plot.sheet) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet: sheet %1 chosen by its tab").arg(shown + 1);
  plotShow(plotUseSheet(shown));
}

QJsonObject DrawingWorkspace::plotUseNewSheet(const QString& size) {
  if (!keepTitleBlock()) { // as plotUseSheet (mitcad#6418)
    return plotPrompt(mitcad::modelMessage(m_host.lastError()));
  }
  takeBackAddedSheet();
  m_plot.size = size;
  m_plot.newSheet = true;
  QJsonObject result;
  if (!run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_drawing_sheet")},
                       {QStringLiteral("drawing"), m_drawing},
                       {QStringLiteral("size"), size}},
           &result)) {
    m_plot.step = PlotStep::Sheet;
    return plotPrompt(mitcad::modelMessage(m_host.lastError()));
  }
  const int sheet = result.value(QStringLiteral("sheet")).toInt();
  m_plot.addedSheet = sheet;
  m_plot.addedDepth = plotUndoDepth(m_host);
  m_plot.sheet = sheet;
  // Shown as the bar's + shows a new sheet (addSheet, showAddedSheet).
  m_sheet = sheet;
  dropPicks();
  refresh();
  showModelSpace(false);
  emit sheetShown(m_sheet);
  fitPlot();
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet on a new %1 sheet %2").arg(size).arg(sheet + 1);
  m_plot.step = PlotStep::Place;
  updatePlot();
  return plotPrompt();
}

bool DrawingWorkspace::takeBackAddedSheet() {
  if (m_plot.addedSheet < 0) {
    return true;
  }
  const int sheet = m_plot.addedSheet;
  m_plot.addedSheet = -1;
  m_sheet = m_plot.sheetBefore;
  m_plot.sheet = m_plot.sheetBefore;
  // Only the step that added it: an undo stack moved on in the meantime
  // (another window's change) keeps the sheet.
  if (plotUndoDepth(m_host) != m_plot.addedDepth) {
    qDebug().noquote() << QStringLiteral("Drawing plot to sheet: new sheet %1 kept, the undo stack moved on")
                              .arg(sheet + 1);
    refresh();
    return false;
  }
  QJsonObject result;
  const bool undone = m_host.runModelCommand(UndoSteps::dropCommand(), &result);
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet: new sheet %1 %2")
                            .arg(sheet + 1)
                            .arg(undone ? QStringLiteral("taken back") : QStringLiteral("not taken back"));
  refresh();
  emit sheetShown(m_sheet);
  return undone;
}

void DrawingWorkspace::fetchPlotTiles(const QRectF& window) {
  m_plot.tiles.clear();
  // Preview drawing views while placing off (mitcad#5931): the frame
  // alone follows the pointer, nothing of the model space is read for it;
  // its unit from the drawing's answer.
  if (!m_viewPreviewsOn) {
    m_plot.mmPerUnit = millimetresPerUnit(m_answer.value(QStringLiteral("drafting_units")).toObject());
    qDebug().noquote() << QStringLiteral("Drawing plot preview: off, the frame alone, %1 mm per unit")
                              .arg(plotNumber(m_plot.mmPerUnit));
    return;
  }
  DraftingViewKey key;
  key.space = QStringLiteral("plot");
  key.window = window;
  // About 1500 pixels across the area: enough for a frame of most of the
  // sheet, the preview's lines simplified beyond that.
  key.pixel = std::max(window.width(), window.height()) / 1500.0;
  if (!(key.pixel > 0.0)) {
    return;
  }
  const QJsonObject answer =
      draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_view")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("window"), rectCornersJson(window)},
                                {QStringLiteral("pixel"), key.pixel}});
  if (!answer.isEmpty()) {
    m_plot.tiles.take(key, answer);
  }
  m_plot.mmPerUnit = millimetresPerUnit(m_plot.tiles.units());
  qDebug().noquote() << QStringLiteral("Drawing plot preview: %1 tiles, %2 mm per unit")
                            .arg(m_plot.tiles.tileCount())
                            .arg(plotNumber(m_plot.mmPerUnit));
}

bool DrawingWorkspace::setPlotScale(const QString& value) {
  bool fit = false;
  if (value == QStringLiteral("sheet")) {
    if (sheetScaleView(m_plot.sheet).isEmpty()) {
      return false;
    }
  } else if (!viewportScaleOf(value, &fit)) {
    return false;
  }
  m_plot.scale = fit ? QStringLiteral("fit") : value;
  fitPlot();
  const QString command = m_plot.fromSheet ? QStringLiteral("model space view") : QStringLiteral("plot to sheet");
  qDebug().noquote() << QStringLiteral("Drawing %1 scale %2")
                            .arg(command, plotFits() ? QStringLiteral("fit") : m_plot.scale);
  updatePlot();
  return true;
}

QString DrawingWorkspace::plotScaleText() const {
  return plotAtSheetScale() ? viewportScaleText(plotRatio()) : m_plot.scale;
}

QJsonValue DrawingWorkspace::plotScaleJson() const {
  return plotAtSheetScale() ? QJsonValue(m_plot.scale) : QJsonValue(plotRatio());
}

void DrawingWorkspace::fitPlot() {
  m_plot.fitScale = 0.0;
  m_plot.fitPlace = QPointF();
  // Another sheet, without a scale to follow (mitcad#6965).
  if (plotAtSheetScale() && sheetScaleView(m_plot.sheet).isEmpty()) {
    m_plot.scale = QStringLiteral("fit");
  }
  if (m_plot.fromSheet || !m_plot.areaChosen || !plotFits() || m_modelShown) {
    return;
  }
  const QRectF area = sheetFreeArea();
  // The model's own fit (drafting_viewport_fit), as the placing's `fit`
  // makes it; worked out here as it does for an older model.
  const QJsonObject answer =
      draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_viewport_fit")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("window"), rectCornersJson(m_plot.window)},
                                {QStringLiteral("frame"), rectCornersJson(area)}});
  const double scale = answer.value(QStringLiteral("scale")).toDouble();
  if (scale > 0.0 && answer.value(QStringLiteral("place")).isArray()) {
    m_plot.fitScale = scale;
    m_plot.fitPlace = plotPointOf(answer.value(QStringLiteral("place")));
  } else {
    const ViewportPlacement fitted = fittedViewport(m_plot.window, area, m_plot.mmPerUnit);
    m_plot.fitScale = fitted.scale;
    m_plot.fitPlace = fitted.place;
  }
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet fit %1 at %2")
                            .arg(viewportScaleText(m_plot.fitScale), plotPointText(m_plot.fitPlace));
}

double DrawingWorkspace::plotRatio() const {
  if (plotAtSheetScale()) {
    return sheetScaleView(m_plot.sheet).value(QStringLiteral("scale")).toDouble();
  }
  if (!plotFits()) {
    bool fit = false;
    return viewportScaleOf(m_plot.scale, &fit).value_or(0.0);
  }
  return m_plot.fromSheet ? 0.0 : m_plot.fitScale;
}

std::optional<ViewportPlacement> DrawingWorkspace::plotPlacement() const {
  if (!m_plot.active || !m_plot.areaChosen || m_modelShown) {
    return std::nullopt;
  }
  if (!m_plot.fromSheet) {
    if (m_plot.step != PlotStep::Place) {
      return std::nullopt;
    }
    const double ratio = plotRatio();
    if (!(ratio > 0.0)) {
      return std::nullopt;
    }
    std::optional<QPointF> place;
    if (m_plot.basePoint) {
      // Placed by its base point (mitcad#5816): that point where the click
      // takes it (mitcad#6174: snapped on a view), the view's middle off it.
      if (m_linkTarget.at) {
        const double k = ratio * m_plot.mmPerUnit;
        place = *m_linkTarget.at - (*m_plot.basePoint - m_plot.window.center()) * k;
      }
    } else if (m_plot.pointer && m_plot.pointerOnSheet) {
      place = m_plot.pointer;
    } else if (plotFits()) {
      place = m_plot.fitPlace;
    }
    if (!place) {
      return std::nullopt;
    }
    return ViewportPlacement{m_plot.window, ratio, *place};
  }
  if (m_plot.step != PlotStep::FrameOpposite || !m_plot.first || !m_plot.pointer || !m_plot.pointerOnSheet) {
    return std::nullopt;
  }
  const QRectF frame = QRectF(*m_plot.first, *m_plot.pointer).normalized();
  if (!(frame.width() > 0.0) || !(frame.height() > 0.0)) {
    return std::nullopt;
  }
  if (plotFits()) {
    const ViewportPlacement fitted = fittedViewport(m_plot.window, frame, m_plot.mmPerUnit);
    if (!(fitted.scale > 0.0)) {
      return std::nullopt;
    }
    return fitted;
  }
  const double ratio = plotRatio();
  if (!(ratio > 0.0)) {
    return std::nullopt;
  }
  // At a scale chosen: the whole extents, the frame their size at it,
  // centred between the corners; never a crop of them (mitcad#5593).
  return ViewportPlacement{m_plot.window, ratio, frame.center()};
}

QRectF DrawingWorkspace::sheetFreeArea() const {
  const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_plot.sheet).toObject();
  const double w = sheet.value(QStringLiteral("width")).toDouble(420.0);
  const double h = sheet.value(QStringLiteral("height")).toDouble(297.0);
  // Within the border of ISO 5457's frame: 20 mm on the left (the binding
  // edge), 10 mm on the other sides; a small paper all of it.
  if (w > 60.0 && h > 40.0) {
    return QRectF(QPointF(20.0, 10.0), QPointF(w - 10.0, h - 10.0));
  }
  return QRectF(0.0, 0.0, w, h);
}

std::optional<QRectF> DrawingWorkspace::modelSpaceExtents() const {
  std::optional<QRectF> extents = rectOfCorners(
      draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_extents")},
                                {QStringLiteral("drawing"), m_drawing}})
          .value(QStringLiteral("extents")));
  if (!extents) {
    // An older model: the whole space's extents drafting_view answers.
    const QJsonObject whole =
        draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_view")},
                                  {QStringLiteral("drawing"), m_drawing},
                                  {QStringLiteral("window"), rectCornersJson(QRectF(0.0, 0.0, 1.0, 1.0))},
                                  {QStringLiteral("pixel"), 1.0}});
    extents = rectOfCorners(whole.value(QStringLiteral("extents")));
  }
  if (!extents) {
    return std::nullopt;
  }
  QRectF r = *extents;
  // A line along an axis, or a point: an area round it all the same.
  const double reach = std::max({r.width(), r.height(), 1.0}) * 0.05;
  if (!(r.width() > 0.0)) {
    r.adjust(-reach, 0.0, reach, 0.0);
  }
  if (!(r.height() > 0.0)) {
    r.adjust(0.0, -reach, 0.0, reach);
  }
  return r;
}

QJsonObject DrawingWorkspace::placePlot(std::optional<QPointF> at) {
  const double ratio = plotRatio();
  if (!(ratio > 0.0)) {
    return plotPrompt(tr("The area does not fit the sheet: type a scale such as 1:10."));
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_add_viewport")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("sheet"), m_plot.sheet},
                      {QStringLiteral("window"), rectCornersJson(m_plot.window)}};
  QPointF place;
  if (at && m_plot.basePoint) {
    // Its base point on the click (mitcad#5816): placed once, by that
    // point, at the scale shown.
    const QPointF model = *m_plot.basePoint;
    place = *at - (model - m_plot.window.center()) * (ratio * m_plot.mmPerUnit);
    command.insert(QStringLiteral("anchor"),
                   QJsonObject{{QStringLiteral("model"), QJsonArray{model.x(), model.y()}},
                               {QStringLiteral("at"), QJsonArray{at->x(), at->y()}}});
    command.insert(QStringLiteral("scale"), plotScaleJson());
  } else if (at) {
    place = *at;
    command.insert(QStringLiteral("place"), QJsonArray{place.x(), place.y()});
    command.insert(QStringLiteral("scale"), plotScaleJson());
  } else {
    // Enter at Fit: where the model's fit puts it, in the free area.
    place = m_plot.fitPlace;
    command.insert(QStringLiteral("fit"), rectCornersJson(sheetFreeArea()));
  }
  const QRectF frame = viewportFrame(m_plot.window, ratio, m_plot.mmPerUnit, place);
  if (m_plot.addedSheet >= 0) {
    // The new sheet and the view one undo step: the sheet added to place
    // it on taken back first.
    const int sheet = m_plot.addedSheet;
    const QString size = m_plot.size;
    if (takeBackAddedSheet()) {
      command.insert(QStringLiteral("sheet"), sheet);
      const QJsonArray steps{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_drawing_sheet")},
                                         {QStringLiteral("drawing"), m_drawing},
                                         {QStringLiteral("size"), size}},
                             command};
      qDebug().noquote() << QStringLiteral("Drawing commands: %1")
                                .arg(QString::fromUtf8(QJsonDocument(steps).toJson(QJsonDocument::Compact)));
      if (!m_host.runModelCommands(steps, tr("Plot to Sheet"))) {
        const QString why = m_host.lastCancelled() ? QString() : mitcad::modelMessage(m_host.lastError());
        if (!why.isEmpty()) {
          setStatus(why, true);
        }
        return plotEnd(false, why);
      }
      m_sheet = sheet;
      dropPicks();
      refresh();
      showModelSpace(false);
      emit sheetShown(m_sheet);
      qDebug().noquote() << QStringLiteral("Drawing plot to sheet placed on new sheet %1 at %2, scale %3, frame %4")
                                .arg(sheet + 1)
                                .arg(plotPointText(place), viewportScaleText(ratio), plotRectText(frame));
      return plotEnd(true);
    }
    // The sheet stays (the undo stack moved on): the view placed on it.
  }
  QJsonObject result;
  if (!run(command, &result)) {
    // Said in the status bar: placed again, or another scale.
    return plotPrompt(mitcad::modelMessage(m_host.lastError()));
  }
  const int view = result.value(QStringLiteral("view")).toInt();
  const std::optional<QRectF> made = rectOfCorners(result.value(QStringLiteral("frame")));
  qDebug().noquote() << QStringLiteral("Drawing plot to sheet placed: view %1 at %2, scale %3, frame %4")
                            .arg(view)
                            .arg(plotPointText(result.contains(QStringLiteral("place"))
                                                   ? plotPointOf(result.value(QStringLiteral("place")))
                                                   : place),
                                 viewportScaleText(result.value(QStringLiteral("scale")).toDouble(ratio)),
                                 plotRectText(made.value_or(frame)));
  const QJsonObject ended = plotEnd(true);
  // The view selected: its panel's Scale changes it at once.
  if (view != 0) {
    afterEvent([this, view] {
      if (isOpen() && !m_modelShown) {
        selectNow(view, 0);
      }
    });
  }
  return ended;
}

QJsonObject DrawingWorkspace::placeModelSpaceView(const QRectF& frame) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_add_viewport")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("sheet"), m_sheet}};
  if (plotFits()) {
    command.insert(QStringLiteral("window"), rectCornersJson(m_plot.window));
    command.insert(QStringLiteral("fit"), rectCornersJson(frame));
  } else {
    // The whole extents at the scale, centred between the corners: the
    // frame drawn says where, the scale how large (mitcad#5593).
    command.insert(QStringLiteral("window"), rectCornersJson(m_plot.window));
    command.insert(QStringLiteral("place"), QJsonArray{frame.center().x(), frame.center().y()});
    command.insert(QStringLiteral("scale"), plotScaleJson());
  }
  QJsonObject result;
  if (!run(command, &result)) {
    m_plot.first.reset();
    m_plot.step = PlotStep::FrameCorner;
    updatePlot();
    return plotPrompt(mitcad::modelMessage(m_host.lastError()));
  }
  const int view = result.value(QStringLiteral("view")).toInt();
  qDebug().noquote() << QStringLiteral("Drawing model space view placed: view %1 at %2, scale %3, frame %4")
                            .arg(view)
                            .arg(plotPointText(plotPointOf(result.value(QStringLiteral("place")))),
                                 viewportScaleText(result.value(QStringLiteral("scale")).toDouble()),
                                 plotRectText(rectOfCorners(result.value(QStringLiteral("frame"))).value_or(frame)));
  const QJsonObject ended = plotEnd(true);
  if (view != 0) {
    afterEvent([this, view] {
      if (isOpen() && !m_modelShown) {
        selectNow(view, 0);
      }
    });
  }
  return ended;
}

QJsonObject DrawingWorkspace::plotEnd(bool placed, const QString& message) {
  const bool fromSheet = m_plot.fromSheet;
  const std::optional<QRectF> modelViewBefore = m_plot.modelViewBefore;
  if (!placed) {
    takeBackAddedSheet();
  }
  m_plot = PlotState();
  dropLinkTarget();
  if (!placed) {
    qDebug().noquote() << QStringLiteral("Drawing %1 cancelled")
                              .arg(fromSheet ? QStringLiteral("model space view") : QStringLiteral("plot to sheet"));
    // The Model tab as the user had zoomed it (mitcad#5591).
    if (modelViewBefore && m_draftCanvas != nullptr) {
      m_draftCanvas->zoomWindow(*modelViewBefore);
      qDebug().noquote() << QStringLiteral("Drawing plot to sheet: the Model tab's view given back");
    }
  }
  updatePlot();
  QJsonObject response{{QStringLiteral("command"), QString()},
                       {QStringLiteral("ended"), placed ? QStringLiteral("finished") : QStringLiteral("cancelled")}};
  if (!message.isEmpty()) {
    response.insert(QStringLiteral("message"), message);
  }
  return response;
}

void DrawingWorkspace::plotPointer(std::optional<QPointF> at, bool onSheet) {
  if (!m_plot.active) {
    return;
  }
  m_plot.pointer = at;
  m_plot.pointerOnSheet = onSheet;
  // The base point's place on the sheet (mitcad#6174).
  linkTargetMoved(onSheet ? at : std::nullopt);
  if (onSheet) {
    m_sheetView->update();
  } else if (m_draftCanvas != nullptr) {
    m_draftCanvas->update();
  }
}

void DrawingWorkspace::updatePlot() {
  if (m_sheetView != nullptr) {
    m_sheetView->update();
  }
  if (m_draftCanvas != nullptr) {
    m_draftCanvas->update();
  }
  // The panel after the input's handling: a choice of its own may have
  // sent it.
  afterEvent([this] {
    if (isOpen()) {
      fillPanel();
    }
  });
}

void DrawingWorkspace::paintPlacedView(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                                       const DraftingTiles* tiles, const ViewportPlacement& placement,
                                       double mmPerUnit, const QRectF& frame) const {
  const QColor background = m_sheetView->paperColor();
  const QColor color = viewColor(ColorRole::SketchPreview, draftBackgroundIsDark(background));
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setBrush(Qt::NoBrush);
  if (tiles != nullptr) {
    // The model's curves in the frame, as the sheet draws a viewport's
    // (paintSheetDrafting).
    const QTransform toDevice =
        viewportTransform(placement, placement.scale * mmPerUnit) * plotTransformOf(toWidget);
    QPainterPath clip;
    clip.addRect(placement.window);
    painter.save();
    painter.setClipPath(toDevice.map(clip), Qt::IntersectClip);
    painter.setOpacity(0.8);
    tiles->paint(painter, toDevice, m_sheetView->pixelsPerMillimetre(), color, background);
    painter.restore();
  }
  QPen dashed(color, 1.0, Qt::DashLine);
  dashed.setCosmetic(true);
  painter.setPen(dashed);
  painter.drawPolygon(plotCorners(frame, toWidget));
  painter.restore();
}

void DrawingWorkspace::paintPlotPreview(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                                        bool onSheet) const {
  if (!m_plot.active || m_modelShown == onSheet) {
    return;
  }
  const QColor background = onSheet ? m_sheetView->paperColor()
                                    : (m_draftCanvas != nullptr ? m_draftCanvas->backgroundShown() : QColor(Qt::white));
  // As the drafting previews (DraftPreview.cpp): the sketch preview's
  // color for the background drawn, the band dashed and thin.
  const QColor color = viewColor(ColorRole::SketchPreview, draftBackgroundIsDark(background));
  QPen dashed(color, 1.0, Qt::DashLine);
  dashed.setCosmetic(true);
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setBrush(Qt::NoBrush);
  if (!onSheet) {
    // The area: being picked, or picked.
    QRectF area;
    if (m_plot.step == PlotStep::OppositeCorner && m_plot.first && m_plot.pointer && !m_plot.pointerOnSheet) {
      area = QRectF(*m_plot.first, *m_plot.pointer).normalized();
    } else if (!m_plot.fromSheet && m_plot.areaChosen) {
      area = m_plot.window;
    }
    if (!area.isNull()) {
      painter.setPen(dashed);
      painter.drawPolygon(plotCorners(area, toWidget));
    }
    painter.restore();
    return;
  }
  const std::optional<ViewportPlacement> placement = plotPlacement();
  if (placement) {
    paintPlacedView(painter, toWidget, &m_plot.tiles, *placement, m_plot.mmPerUnit,
                    viewportFrame(*placement, m_plot.mmPerUnit));
  } else if (m_plot.fromSheet && m_plot.step == PlotStep::FrameOpposite && m_plot.first && m_plot.pointer &&
             m_plot.pointerOnSheet) {
    painter.setPen(dashed);
    painter.drawPolygon(plotCorners(QRectF(*m_plot.first, *m_plot.pointer).normalized(), toWidget));
  }
  painter.restore();
}

QString DrawingWorkspace::plotStepText() const {
  const QString scale = plotFits() ? QString() : plotScaleText();
  if (m_plot.fromSheet) {
    switch (m_plot.step) {
    case PlotStep::FrameCorner:
      return plotFits() ? tr("Click the first corner of the view's frame on the sheet.")
                        : tr("Click the first corner of the view's frame on the sheet. At %1 the frame takes the "
                             "whole drawing's size.")
                              .arg(scale);
    case PlotStep::FrameOpposite:
      return plotFits() ? tr("Click the opposite corner: the whole drawing is fitted into the frame.")
                        : tr("Click the opposite corner: the whole drawing at %1 goes between the two corners.")
                              .arg(scale);
    case PlotStep::Scale:
      return tr("Choose the scale, or Fit to the Frame.");
    case PlotStep::Corner:
    case PlotStep::OppositeCorner:
    case PlotStep::NamedView:
    case PlotStep::Sheet:
    case PlotStep::SheetSize:
    case PlotStep::Place:
    case PlotStep::BasePoint:
      break;
    }
    return QString();
  }
  switch (m_plot.step) {
  case PlotStep::Corner:
    return tr("Step 1 of 4, Area: press Enter or go to a sheet for the whole drawing, or click the area's first "
              "corner on the Model tab.");
  case PlotStep::OppositeCorner:
    return tr("Step 1 of 4, Area: click the area's opposite corner on the Model tab.");
  case PlotStep::NamedView:
    return tr("Step 1 of 4, Area: type the name of a view of the model space.");
  case PlotStep::Sheet:
    return tr("Step 2 of 4, Sheet: choose the sheet the view goes on, or press Enter for the sheet shown.");
  case PlotStep::SheetSize:
    return tr("Step 2 of 4, Sheet: choose the new sheet's size.");
  case PlotStep::Scale:
    return tr("Step 3 of 4, Scale: choose a scale, or Fit to the Sheet.");
  case PlotStep::Place:
    if (m_plot.basePoint) {
      return tr("Step 4 of 4: click where the base point goes; on a view, its points and centerlines snap.");
    }
    return plotFits() ? tr("Step 4 of 4: click on the sheet to place it (Enter places it fitted to the sheet).")
                      : tr("Step 4 of 4: click on the sheet to place it at %1.").arg(scale);
  case PlotStep::BasePoint:
    return tr("Step 4 of 4, Base Point: click the point of the drafting that goes where you click on the sheet.");
  case PlotStep::FrameCorner:
  case PlotStep::FrameOpposite:
    break;
  }
  return QString();
}

void DrawingWorkspace::fillPlotPanel() {
  m_panelTitle->setText(m_plot.fromSheet ? tr("Model Space View") : tr("Plot to Sheet"));
  // The step under way in plain words, above the rows (as a required pick's
  // prompt is: DemiBold, the window's text; mitcad#5593).
  auto* asks = new QLabel(plotStepText());
  asks->setObjectName(QStringLiteral("plotAsks"));
  asks->setWordWrap(true);
  QFont strong = asks->font();
  strong.setWeight(QFont::DemiBold);
  asks->setFont(strong);
  m_form->addRow(asks);
  QStringList logged;
  if (!m_plot.fromSheet) {
    // The area: the whole drawing (the default) or picked on the Model tab.
    const bool picked = m_plot.areaChosen ? !m_plot.areaIsExtents : m_plot.pickArea;
    QComboBox* area = plotCombo({{QStringLiteral("extents"), tr("Whole Drawing (Extents)")},
                                 {QStringLiteral("pick"), tr("Pick on the Model Tab")}},
                                picked ? QStringLiteral("pick") : QStringLiteral("extents"));
    area->setObjectName(QStringLiteral("plotArea"));
    area->setToolTip(tr("What of the model space the view shows"));
    connect(area, &QComboBox::activated, this, [this, area](int index) {
      const QString value = area->itemData(index).toString();
      afterEvent([this, value] {
        if (!m_plot.active) {
          return;
        }
        qDebug().noquote() << QStringLiteral("Drawing plot panel area: %1").arg(value);
        plotShow(value == QLatin1String("pick") ? plotPickArea() : plotOption(QStringLiteral("extents")));
      });
    });
    addFittedRow(tr("Area"), area);
    logged << QStringLiteral("area %1").arg(picked ? QStringLiteral("pick") : QStringLiteral("extents"));
    // Its size in the drawing's unit, once taken.
    if (m_plot.areaChosen) {
      auto* size = new QLabel(tr("%1 × %2").arg(QLocale().toString(m_plot.window.width(), 'g', 6),
                                                QLocale().toString(m_plot.window.height(), 'g', 6)));
      size->setObjectName(QStringLiteral("plotAreaSize"));
      m_form->addRow(tr("Area size"), size);
    }
    // The sheet: one of the drawing's, or a new one; chosen with no area
    // picked, the whole drawing goes on it.
    QList<QPair<QString, QString>> sheets;
    const QJsonArray all = m_answer.value(QStringLiteral("sheets")).toArray();
    for (int i = 0; i < all.size(); ++i) {
      // The new sheet shown while placing is the New Sheet row's.
      if (i == m_plot.addedSheet) {
        continue;
      }
      sheets.append({QStringLiteral("sheet:%1").arg(i), all.at(i).toObject().value(QStringLiteral("name")).toString()});
    }
    sheets.append({QStringLiteral("new"), tr("New Sheet")});
    const QString current = m_plot.newSheet ? QStringLiteral("new") : QStringLiteral("sheet:%1").arg(m_plot.sheet);
    QComboBox* sheet = plotCombo(sheets, current);
    sheet->setObjectName(QStringLiteral("plotSheet"));
    sheet->setToolTip(tr("The sheet the view goes on; its tab opens when placing starts"));
    connect(sheet, &QComboBox::activated, this, [this, sheet](int index) {
      const QString value = sheet->itemData(index).toString();
      afterEvent([this, value] {
        if (!m_plot.active) {
          return;
        }
        qDebug().noquote() << QStringLiteral("Drawing plot panel sheet: %1").arg(value);
        if (!m_plot.areaChosen && value.startsWith(QLatin1String("sheet:"))) {
          // No area picked: the whole drawing, on that sheet.
          plotShow(plotWholeDrawingOn(value.mid(6).toInt()));
          return;
        }
        if (!m_plot.areaChosen) {
          // A new sheet with no area picked: the whole drawing too.
          const QJsonObject taken = plotOption(QStringLiteral("extents"));
          if (!m_plot.areaChosen) {
            plotShow(taken);
            return;
          }
        }
        plotShow(value == QLatin1String("new") ? plotUseNewSheet(m_plot.size) : plotOption(value));
      });
    });
    addFittedRow(tr("Sheet"), sheet);
    logged << QStringLiteral("sheet %1").arg(sheet->currentText());
    if (m_plot.newSheet) {
      QList<QPair<QString, QString>> sizes;
      for (const QString& size : plotSheetSizes()) {
        sizes.append({size, plotSizeLabel(size)});
      }
      QComboBox* size = plotCombo(sizes, m_plot.size);
      size->setObjectName(QStringLiteral("plotSheetSize"));
      size->setToolTip(tr("The new sheet's size"));
      connect(size, &QComboBox::activated, this, [this, size](int index) {
        const QString value = size->itemData(index).toString();
        afterEvent([this, value] {
          if (m_plot.active && m_plot.newSheet && value != m_plot.size) {
            plotShow(plotUseNewSheet(value));
          }
        });
      });
      addFittedRow(tr("Size"), size);
      logged << QStringLiteral("size %1").arg(m_plot.size);
    }
  }
  // The scale: the list a model space view's panel has, Fit first; any
  // ratio typed.
  QComboBox* scale = plotCombo(
      viewportScaleChoices(m_plot.fromSheet ? tr("Fit to the Frame") : tr("Fit to the Sheet"),
                           sheetScaleLabel(sheetScaleView(m_plot.sheet).value(QStringLiteral("scale_text")).toString())),
      m_plot.scale);
  scale->setObjectName(QStringLiteral("plotScale"));
  scale->setToolTip(m_plot.fromSheet
                        ? tr("The whole drawing fitted into the frame, or the scale it is shown at whole")
                        : tr("Fitted into the sheet's free area, or the scale it is placed at"));
  watchScale(scale, [this](const QString& chosen) {
    afterEvent([this, chosen] {
      if (m_plot.active && setPlotScale(chosen)) {
        plotShow(plotPrompt());
      }
    });
  });
  addFittedRow(tr("Scale"), scale);
  logged << QStringLiteral("scale %1").arg(m_plot.scale);
  if (!m_plot.fromSheet && plotFits() && m_plot.fitScale > 0.0) {
    auto* fitted = new QLabel(viewportScaleText(m_plot.fitScale));
    fitted->setObjectName(QStringLiteral("plotFitted"));
    m_form->addRow(tr("Fitted"), fitted);
    logged << QStringLiteral("fitted %1").arg(fitted->text());
  }
  // The steps in their order.
  auto* how = new QLabel(m_plot.fromSheet
                             ? tr("1. Scale: Fit to the Frame shows the whole drawing in the frame; a scale shows it "
                                  "whole at that scale.\n2. Click two corners of the view's frame on the sheet.\n"
                                  "Esc cancels.")
                             : tr("1. Area: the whole drawing, or two corners picked on the Model tab.\n"
                                  "2. Sheet: the sheet the view goes on.\n"
                                  "3. Scale: fitted to the sheet, or a scale from the list.\n"
                                  "4. Click on the sheet to place it.\nEsc cancels."));
  how->setObjectName(QStringLiteral("plotSteps"));
  how->setWordWrap(true);
  m_form->addRow(how);
  logged << QStringLiteral("asks \"%1\"").arg(asks->text());
  qDebug().noquote() << QStringLiteral("Drawing plot panel: %1").arg(logged.join(QStringLiteral(", ")));
}

} // namespace mitcad::drawings
