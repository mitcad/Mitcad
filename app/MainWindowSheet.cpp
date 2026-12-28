// SPDX-License-Identifier: MIT
// Sheet metal in the main window (mitcad#210): Edit Sheet Rules and Show
// Flat Pattern, the actions of the SHEET PARTS tab besides its feature
// commands (commands/SheetCommands.cpp, which registers them in their
// sections), Export Flat Pattern (the Make tab) and Create Drawing of Flat
// Pattern (mitcad#2446).
#include "MainWindow.hpp"

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QMap>
#include <QSet>
#include <QStackedWidget>
#include <QTimer>
#include <QtLogging>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <exception>
#include <optional>
#include <utility>

#include "commands/Commands.hpp"
#include "commands/SheetProcess.hpp"
#include "drawings/DrawingTools.hpp"
#include "files/Print3d.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/CommandSession.hpp"
#include "framework/Dialogs.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

QJsonObject MainWindow::sheetBody(bool flat) const {
  QJsonArray sheets;
  try {
    sheets = queryArray(QStringLiteral("sheet_bodies"));
  } catch (const std::exception&) {
    return {};
  }
  const auto hasFlat = [](const QJsonObject& sheet) { return sheet.value(QStringLiteral("flat_pattern")).isObject(); };
  // The body of the selection: a body, or one of its faces or edges.
  for (const SelectionItem& item : m_selection) {
    for (const QJsonValue& value : sheets) {
      const QJsonObject sheet = value.toObject();
      if (sheet.value(QStringLiteral("body")).toString() == item.owner &&
          (item.kind == SelectKind::Body || item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
           item.kind == SelectKind::Vertex)) {
        return sheet;
      }
    }
  }
  if (flat) {
    for (const QJsonValue& value : sheets) {
      if (hasFlat(value.toObject())) {
        return value.toObject();
      }
    }
    return {};
  }
  return sheets.size() == 1 ? sheets.first().toObject() : QJsonObject();
}

void MainWindow::registerSheetActions() {
  const auto action = [this](const char* id, const QString& name, const char* icon, std::function<void()> run) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.run = std::move(run);
    def.enabled = [this] { return !sheetBody(false).isEmpty() || !sheetBody(true).isEmpty(); };
    return def;
  };

  CommandDef rules = action("sheet.edit_rules", tr("Edit Sheet Rules"), "sheet-rules", [this] {
    QJsonObject sheet = sheetBody(false);
    if (sheet.isEmpty()) {
      sheet = sheetBody(true);
    }
    const QString uid = sheet.value(QStringLiteral("rules")).toString();
    if (uid.isEmpty()) {
      showHint(tr("Edit Sheet Rules: select a sheet-metal body first."));
      return;
    }
    editFeature(uid);
  });
  rules.tooltip = tr("Edits the selected sheet's thickness, bend radius, K-factor and reliefs");
  rules.keywords = {QStringLiteral("sheet metal"), QStringLiteral("thickness"), QStringLiteral("k-factor")};

  CommandDef show = action("sheet.show_flat", tr("Show Flat Pattern"), "flat-pattern", [this] {
    const QJsonObject sheet = sheetBody(true);
    if (!sheet.value(QStringLiteral("flat_pattern")).isObject()) {
      showHint(tr("Show Flat Pattern: the sheet has no Flat Pattern; make one first."));
      return;
    }
    toggleFlatPattern(sheet.value(QStringLiteral("body")).toString());
  });
  show.tooltip = tr("Shows the selected sheet flat, or folded again");
  show.keywords = {QStringLiteral("sheet metal"), QStringLiteral("folded"), QStringLiteral("flat")};
  // The group's features with these two in their sections (mitcad#1778):
  // Edit Sheet Rules after Sheet Rules, Show Flat Pattern after Flat Pattern.
  registerSheetMetalCommands(*m_registry, *this, rules, show);

  CommandDef exporting = action("sheet.export_dxf", tr("Export Flat Pattern…"), "export-dxf", [this] {
    QJsonObject sheet = sheetBody(true);
    if (sheet.isEmpty()) {
      sheet = sheetBody(false);
    }
    if (sheet.isEmpty()) {
      showHint(tr("Export Flat Pattern: select a sheet-metal body first."));
      return;
    }
    exportFlatPattern(sheet.value(QStringLiteral("body")).toString());
  });
  // The Make tab's Laser group (mitcad#1049).
  exporting.tooltip = tr("Writes the selected sheet's Flat Pattern to a DXF file");
  exporting.keywords = {QStringLiteral("sheet metal"), QStringLiteral("dxf"), QStringLiteral("laser"),
                        QStringLiteral("drawing")};
  m_registry->add(exporting);

  // A drawing with the sheet's Flat Pattern placed on it (mitcad#2446),
  // beside Export Flat Pattern… on the Sheet Parts tab.
  CommandDef flatDrawing =
      action("sheet.flat_pattern_drawing", tr("Create Drawing of Flat Pattern…"), "drawing", [this] {
        QJsonObject sheet = sheetBody(true);
        if (sheet.isEmpty()) {
          sheet = sheetBody(false);
        }
        if (sheet.isEmpty()) {
          showHint(tr("Create Drawing of Flat Pattern: select a sheet-metal body first."));
          return;
        }
        createFlatPatternDrawing(sheet.value(QStringLiteral("body")).toString());
      });
  flatDrawing.tooltip = tr("Adds a drawing of the selected sheet's Flat Pattern and opens its sheet");
  flatDrawing.keywords = drawings::flatPatternKeywords();
  flatDrawing.keywords << QStringLiteral("drawing") << QStringLiteral("blueprint");
  flatDrawing.disabledReason = [this] {
    try {
      if (queryArray(QStringLiteral("sheet_bodies")).isEmpty()) {
        return tr("the design has no sheet-metal body");
      }
    } catch (const std::exception&) {
    }
    return tr("select a sheet-metal body first");
  };
  m_registry->add(flatDrawing);

  CommandDef bendTable = action("sheet.export_bend_table", tr("Export Bend Table…"), "bend-table", [this] {
    QJsonObject sheet = sheetBody(true);
    if (sheet.isEmpty()) {
      sheet = sheetBody(false);
    }
    if (sheet.isEmpty()) {
      showHint(tr("Export Bend Table: select a sheet-metal body first."));
      return;
    }
    const QString body = sheet.value(QStringLiteral("body")).toString();
    const QString name = bodyName(body);
    const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(name + QStringLiteral(".csv"));
    const QString jsonFilter = tr("JSON files (*.json)");
    QString filter;
    QString path = dialogSaveFileName(this, tr("Export Bend Table"), suggested,
                                      tr("CSV files (*.csv)") + QStringLiteral(";;") + jsonFilter, &filter);
    if (path.isEmpty()) {
      return;
    }
    const QString suffix = QFileInfo(path).suffix().toLower();
    const bool json = suffix == QStringLiteral("json") ||
                      (suffix != QStringLiteral("csv") && filter == jsonFilter);
    const QString format = json ? QStringLiteral("json") : QStringLiteral("csv");
    if (suffix.isEmpty()) {
      path += QStringLiteral(".") + format;
    }
    rememberDialogFolder(DialogGroup::Export, path);
    QJsonObject result;
    if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("export_bend_table")},
                     {QStringLiteral("body"), body},
                     {QStringLiteral("format"), format},
                     {QStringLiteral("path"), path}},
                    &result)) {
      sheetWarning(this, tr("Export Bend Table"), tr("Could not export:\n%1").arg(m_lastError));
      return;
    }
    const int bends = result.value(QStringLiteral("bends")).toInt();
    const int rows = result.value(QStringLiteral("rows")).toInt();
    qInfo().noquote() << QStringLiteral("Exported bend table: %1, %2 bend(s), %3 row(s)")
                             .arg(format)
                             .arg(bends)
                             .arg(rows);
    showHint(tr("Exported %n bend(s) to %1.", nullptr, bends).arg(QDir::toNativeSeparators(path)));
  });
  bendTable.tooltip = tr("Writes the selected sheet's bend settings and flat bend lines to CSV or JSON");
  bendTable.keywords = {QStringLiteral("sheet metal"), QStringLiteral("press brake"), QStringLiteral("csv"),
                        QStringLiteral("json")};
  m_registry->add(bendTable);

  // A board's die line (mitcad#1939): the Flat Pattern with its cut and
  // crease layers as DXF for cutting tables, or as PDF.
  CommandDef dieLine = action("sheet.export_die_line", tr("Export Die Line…"), "export-dxf", [this] {
    QJsonObject sheet = sheetBody(true);
    if (sheet.isEmpty()) {
      showHint(tr("Export Die Line: select a board sheet with a Flat Pattern first."));
      return;
    }
    const QString body = sheet.value(QStringLiteral("body")).toString();
    const QString name = bodyName(body);
    // "<design> - <body>" as a Flat Pattern's DXF (mitcad#5790).
    const QString suggested =
        QDir(dialogFolder(DialogGroup::Export)).filePath(designBodyFileBase(m_filePath, name) + QStringLiteral(".dxf"));
    qInfo().noquote() << QStringLiteral("Export Die Line suggests %1")
                             .arg(logname::file(QFileInfo(suggested).fileName()));
    const QString path = dialogSaveFileName(this, tr("Export Die Line"), suggested,
                                            tr("Die line for cutting tables (*.dxf);;Die line as PDF (*.pdf)"));
    if (path.isEmpty()) {
      return;
    }
    rememberDialogFolder(DialogGroup::Export, path);
    QJsonObject result;
    if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("export_die_line")},
                     {QStringLiteral("body"), body},
                     {QStringLiteral("path"), path}},
                    &result)) {
      sheetWarning(this, tr("Export Die Line"), tr("Could not export:\n%1").arg(m_lastError));
      return;
    }
    qInfo().noquote() << QStringLiteral("Exported %1: %2 die line of %3")
                             .arg(path, result.value(QStringLiteral("format")).toString(), name);
    showHint(tr("Exported the die line of %1 to %2.").arg(name, QDir::toNativeSeparators(path)));
  });
  dieLine.tooltip = tr("Writes the selected board sheet's die line: cut and crease lines as DXF or PDF");
  dieLine.keywords = {QStringLiteral("board"), QStringLiteral("carton"), QStringLiteral("crease"),
                      QStringLiteral("cutting table"), QStringLiteral("pdf")};
  const auto sheetEnabled = dieLine.enabled;
  dieLine.enabled = [this, sheetEnabled] {
    return sheetEnabled() && cmd::processAllows(*this, QStringLiteral("sheet.export_die_line"));
  };
  dieLine.disabledReason = [this] {
    return cmd::processReason(*this, QStringLiteral("sheet.export_die_line"));
  };
  m_registry->add(dieLine);

  // The sheet between flat and finished (mitcad#6759).
  registerFoldingCommand();
}

void MainWindow::toggleFlatPattern(const QString& body) {
  if (!canChangeModel(true)) {
    return;
  }
  bool shown = false;
  for (const QJsonValue& value : queryArray(QStringLiteral("sheet_bodies"))) {
    const QJsonObject sheet = value.toObject();
    if (sheet.value(QStringLiteral("body")).toString() == body) {
      shown = sheet.value(QStringLiteral("flat_pattern")).toObject().value(QStringLiteral("shown")).toBool();
    }
  }
  if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_flat_pattern")},
                       {QStringLiteral("body"), body},
                       {QStringLiteral("shown"), !shown}})) {
    qInfo().noquote() << QStringLiteral("Flat pattern of %1 %2").arg(bodyName(body), shown ? QStringLiteral("folded")
                                                                                           : QStringLiteral("shown"));
  }
}

void MainWindow::exportFlatPattern(const QString& body) {
  const QString name = bodyName(body);
  // A pattern laid flat by triangulation (mitcad#2442): its fold lines on
  // the bend layers too, when asked for.
  bool approximate = false;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("sheet_bodies"))) {
      const QJsonObject sheet = value.toObject();
      if (sheet.value(QStringLiteral("body")).toString() == body) {
        approximate = sheet.value(QStringLiteral("flat_pattern"))
                          .toObject()
                          .value(QStringLiteral("approximation"))
                          .toObject()
                          .value(QStringLiteral("method"))
                          .toString() == QStringLiteral("triangulation");
      }
    }
  } catch (const std::exception&) {
  }
  // "<design> - <body>" (mitcad#5484, mitcad#5790), the design's name once
  // for a body named as the design; the body's name while the design has no
  // file.
  const QString suggested =
      QDir(dialogFolder(DialogGroup::Export)).filePath(designBodyFileBase(m_filePath, name) + QStringLiteral(".dxf"));
  qInfo().noquote() << QStringLiteral("Export Flat Pattern suggests %1")
                           .arg(logname::file(QFileInfo(suggested).fileName()));
  // In the design's length unit unless another is chosen (mitcad#1408).
  QString unit = lengthUnit();
  const QString path = dialogSaveDxf(this, tr("Export Flat Pattern"), suggested, unit);
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  const bool folds =
      approximate && sheetQuestion(this, tr("Export Flat Pattern"),
                                   tr("The flat pattern of %1 is laid flat by triangulation. Write the lines it "
                                      "folds along too, on the bend layers?")
                                       .arg(name)) == QMessageBox::Yes;
  QJsonObject result;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("export_flat_pattern_dxf")},
                   {QStringLiteral("body"), body},
                   {QStringLiteral("path"), path},
                   {QStringLiteral("units"), unit},
                   {QStringLiteral("folds"), folds}},
                  &result)) {
    sheetWarning(this, tr("Export Flat Pattern"), tr("Could not export:\n%1").arg(m_lastError));
    qInfo().noquote() << QStringLiteral("Export of the flat pattern of %1 refused: %2")
                             .arg(name, logname::text(m_lastError));
    return;
  }
  QStringList layers;
  for (const QJsonValue& value : result.value(QStringLiteral("layers")).toArray()) {
    const QJsonObject layer = value.toObject();
    if (layer.value(QStringLiteral("entities")).toInt() > 0) {
      layers << QStringLiteral("%1 %2").arg(layer.value(QStringLiteral("name")).toString()).arg(layer.value(QStringLiteral("entities")).toInt());
    }
  }
  const QString written = result.value(QStringLiteral("units")).toString(unit);
  qInfo().noquote() << QStringLiteral("Exported %1: dxf flat pattern of %2, %3 entities (%4), in %5")
                           .arg(path, name)
                           .arg(result.value(QStringLiteral("entities")).toInt())
                           .arg(layers.join(QStringLiteral(", ")), written);
  showHint(tr("Exported the flat pattern of %1 to %2 (in %3).").arg(name, QDir::toNativeSeparators(path), written));
}

// ---------------------------------------------------------------------------
// A sketch edited without leaving the command that uses it (mitcad#1648:
// Flange's Edit Profile). The model command makes the sketch, or moves it
// back onto the wall, before the command's feature; the command's input
// names it; the panel is set aside (its preview gone, nothing previewed)
// while the sketch is open as Edit Sketch opens it, and Finish Sketch (or
// whatever else leaves the sketch, an undo that takes it back among them)
// brings the panel back with its preview computed anew. Cancel then takes
// the sketch back with the command (CommandSession::featuresInserted).

bool MainWindow::editSketchInCommand(const QString& commandId, const QString& input, const QJsonObject& command) {
  if (m_mode != Mode::Command || !m_session || m_session->def().id != commandId || m_session->suspended() ||
      m_sketchingSession) {
    return false;
  }
  const int depth = undoDepth();
  QJsonObject result;
  if (!runCommand(command, &result)) {
    return false; // the model's reason is shown
  }
  const QString sketch = result.value(QStringLiteral("sketch")).toString();
  const int added = result.value(QStringLiteral("added")).toInt();
  if (sketch.isEmpty()) {
    return false;
  }
  m_session->featuresInserted(added, depth);
  m_session->choose(input, sketch);
  const QString name = m_session->def().name;
  qDebug().noquote() << QStringLiteral("%1: editing sketch %2 (%3) in the command, %4 feature(s) added")
                            .arg(name, sketch, featureName(sketch))
                            .arg(added);
  // Once the panel's own action is over.
  const QPointer<CommandSession> session = m_session;
  afterEventWhenReadable(*this, this, [this, session, input, sketch, added, name] {
    if (!session || session.data() != m_session.data() || m_mode != Mode::Command) {
      qInfo().noquote() << QStringLiteral("%1: the sketch was not opened, the command ended").arg(name);
      return;
    }
    session->suspend();
    m_sketchingSession = session;
    m_sketchingPage = m_panelScroll;
    m_sketchingInput = input;
    m_sketchingSketch = sketch;
    m_sketchingAdded = added;
    m_session = nullptr;
    m_mode = Mode::Idle;
    updateBrowserSketchCurves(SelectFilter()); // the command's curve rows wait too (mitcad#1978)
    editSketch(sketch);
    if (m_mode != Mode::Sketch) {
      // The sketch did not open: the panel comes back at once.
      resumeSketchingCommand();
    }
    // The command's panel set aside for the sketch (mitcad#3253).
    noteGuideTool(QStringLiteral("ended"));
  });
  return true;
}

// A loft section's sketch edited from its panel (mitcad#4669, Section
// Sketches): as Edit Profile's, but the sketch is there already, so no model
// command runs, no feature is added and no input changes.
bool MainWindow::editSketchFromCommand(const QString& commandId, const QString& sketch) {
  if (m_mode != Mode::Command || !m_session || m_session->def().id != commandId || m_session->suspended() ||
      m_sketchingSession || sketch.isEmpty() || !sketchExists(sketch)) {
    return false;
  }
  const QString name = m_session->def().name;
  qDebug().noquote() << QStringLiteral("%1: editing sketch %2 (%3) from the command").arg(name, sketch,
                                                                                          featureName(sketch));
  const QPointer<CommandSession> session = m_session;
  QTimer::singleShot(0, this, [this, session, sketch, name] {
    if (!session || session.data() != m_session.data() || m_mode != Mode::Command) {
      qInfo().noquote() << QStringLiteral("%1: the sketch was not opened, the command ended").arg(name);
      return;
    }
    session->suspend();
    m_sketchingSession = session;
    m_sketchingPage = m_panelScroll;
    m_sketchingInput.clear(); // the command's inputs stay as they are
    m_sketchingSketch = sketch;
    m_sketchingAdded = 0;
    m_session = nullptr;
    m_mode = Mode::Idle;
    updateBrowserSketchCurves(SelectFilter());
    editSketch(sketch);
    if (m_mode != Mode::Sketch) {
      resumeSketchingCommand();
    }
    noteGuideTool(QStringLiteral("ended"));
  });
  return true;
}

void MainWindow::resumeSketchingCommand() {
  const QPointer<CommandSession> session = std::exchange(m_sketchingSession, nullptr);
  const QPointer<QWidget> page = std::exchange(m_sketchingPage, nullptr);
  if (!session) {
    return;
  }
  const QString name = session->def().name;
  if (m_mode != Mode::Idle || m_session) {
    // Another command or mode took over from the sketch: the command set
    // aside ends as Cancel ends it, without touching the one running now.
    QObject::disconnect(session.data(), nullptr, this, nullptr);
    session->cancel();
    session->deleteLater();
    if (page) {
      page->deleteLater();
    }
    // A Command dock shown for its panel closes again, unless the command
    // running now has its panel in it (mitcad#2857).
    if (!m_session) {
      endCommandDockReveal();
    }
    qInfo().noquote() << QStringLiteral("%1 set aside was cancelled: another command took over").arg(name);
    return;
  }
  // (A sketch opened from the command, mitcad#4669, was neither made for
  // it nor named by an input.)
  if (!sketchExists(m_sketchingSketch) && !m_sketchingInput.isEmpty()) {
    // An undo in the sketch took its making back: the command no longer
    // names it, nor counts the features made for it.
    session->featuresInserted(-m_sketchingAdded, -1);
    session->choose(m_sketchingInput, QString());
    qDebug().noquote() << QStringLiteral("%1: the sketch %2 is gone").arg(name, m_sketchingSketch);
  }
  m_session = session;
  m_mode = Mode::Command;
  updatePlaneNormals(); // a hovered construction plane's goes (mitcad#6564)
  if (page) {
    m_commandPages->setCurrentWidget(page);
  }
  session->resume();
  noteGuideTool(QStringLiteral("ended")); // its panel is the tool on again (mitcad#3253)
  updateActions();
  qDebug().noquote() << QStringLiteral("%1 back from the sketch %2").arg(name, featureName(m_sketchingSketch));
}

namespace {

// A Flat Pattern's frame (the `flat_pattern` query's `frame`): flat
// coordinates onto its viewed surface, in the body's coordinates.
struct FlatFrame {
  gp_Pnt origin;
  gp_Vec x;
  gp_Vec y;
  gp_Pnt at(double u, double v) const { return origin.Translated(x * u + y * v); }
  gp_Pnt at(const QJsonValue& point) const {
    const QJsonArray p = point.toArray();
    return at(p.at(0).toDouble(), p.at(1).toDouble());
  }
};

gp_Vec vectorOf(const QJsonValue& value) {
  const QJsonArray v = value.toArray();
  return gp_Vec(v.at(0).toDouble(), v.at(1).toDouble(), v.at(2).toDouble());
}

// The edge of a line, arc or circle of the Flat Pattern's forms (the
// model's SegmentGeometry in flat coordinates); none for other curves,
// which the forms do not have.
std::optional<TopoDS_Edge> flatEdge(const QJsonObject& curve, const FlatFrame& frame) {
  const QString type = curve.value(QStringLiteral("type")).toString();
  try {
    if (type == QStringLiteral("line")) {
      const gp_Pnt start = frame.at(curve.value(QStringLiteral("start")));
      const gp_Pnt end = frame.at(curve.value(QStringLiteral("end")));
      if (start.Distance(end) < 1e-9) {
        return std::nullopt;
      }
      return BRepBuilderAPI_MakeEdge(start, end).Edge();
    }
    if (type != QStringLiteral("arc") && type != QStringLiteral("circle")) {
      return std::nullopt;
    }
    const double radius = curve.value(QStringLiteral("radius")).toDouble();
    if (!(radius > 1e-9)) {
      return std::nullopt;
    }
    // Angles run from the flat x axis towards its y axis.
    const gp_Circ circle(gp_Ax2(frame.at(curve.value(QStringLiteral("center"))), gp_Dir(frame.x.Crossed(frame.y)),
                                gp_Dir(frame.x)),
                         radius);
    if (type == QStringLiteral("circle")) {
      return BRepBuilderAPI_MakeEdge(circle).Edge();
    }
    const double from = curve.value(QStringLiteral("start_angle")).toDouble();
    double to = curve.value(QStringLiteral("end_angle")).toDouble();
    constexpr double kTurn = 6.283185307179586;
    while (to <= from) {
      to += kTurn;
    }
    return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

} // namespace

void MainWindow::showFlatForms(const std::vector<BodyDisplay>& bodies) {
  // Only punches draw forms on a Flat Pattern.
  const bool punched =
      std::any_of(m_snapshot.features.cbegin(), m_snapshot.features.cend(),
                  [](const auto& feature) { return feature.type == QStringLiteral("sheet_punch"); });
  TopoDS_Compound lines;
  BRep_Builder builder;
  builder.MakeCompound(lines);
  int curves = 0;
  // How many forms each way draws, for UI tests: formed, footprint, mark.
  QMap<QString, int> ways;
  QSet<QString> flat;
  if (punched) {
    try {
      for (const QJsonValue& value : queryArray(QStringLiteral("sheet_bodies"))) {
        const QJsonObject pattern = value.toObject().value(QStringLiteral("flat_pattern")).toObject();
        if (pattern.value(QStringLiteral("shown")).toBool() &&
            pattern.value(QStringLiteral("status")).toString() == QStringLiteral("valid")) {
          flat.insert(value.toObject().value(QStringLiteral("body")).toString());
        }
      }
    } catch (const std::exception&) {
      // Drawn again after the next change.
    }
  }
  for (const QString& body : std::as_const(flat)) {
    QJsonObject pattern;
    try {
      pattern = query({{QStringLiteral("query"), QStringLiteral("flat_pattern")}, {QStringLiteral("body"), body}})
                    .toObject();
    } catch (const std::exception&) {
      continue;
    }
    const QJsonArray forms = pattern.value(QStringLiteral("forms")).toArray();
    if (forms.isEmpty()) {
      continue;
    }
    const QJsonObject frameJson = pattern.value(QStringLiteral("frame")).toObject();
    const gp_Vec origin = vectorOf(frameJson.value(QStringLiteral("origin")));
    const FlatFrame frame{gp_Pnt(origin.XYZ()), vectorOf(frameJson.value(QStringLiteral("x_axis"))),
                          vectorOf(frameJson.value(QStringLiteral("y_axis")))};
    if (frame.x.Magnitude() < 1e-9 || frame.y.Magnitude() < 1e-9) {
      continue;
    }
    std::vector<TopoDS_Edge> edges;
    for (const QJsonValue& value : forms) {
      const QJsonObject form = value.toObject();
      ways[form.value(QStringLiteral("flat")).toString()] += 1;
      for (const QJsonValue& curve : form.value(QStringLiteral("curves")).toArray()) {
        if (const std::optional<TopoDS_Edge> edge = flatEdge(curve.toObject(), frame)) {
          edges.push_back(*edge);
        }
      }
    }
    // Where the body is shown: every placement of it.
    for (const BodyDisplay& shown : bodies) {
      if (QString::fromStdString(shown.uid) != body) {
        continue;
      }
      for (const TopoDS_Edge& edge : edges) {
        builder.Add(lines, edge.Moved(shown.placement));
        ++curves;
      }
    }
  }
  m_viewer->setFlatForms(curves > 0 ? TopoDS_Shape(lines) : TopoDS_Shape());
  QStringList counts;
  for (auto it = ways.constBegin(); it != ways.constEnd(); ++it) {
    counts << QStringLiteral("%1 %2").arg(it.key()).arg(it.value());
  }
  const QString logged = counts.isEmpty() ? QStringLiteral("Flat pattern forms shown: 0")
                                          : QStringLiteral("Flat pattern forms shown: %1 curves (%2)")
                                                .arg(curves)
                                                .arg(counts.join(QStringLiteral(", ")));
  if (logged != m_loggedFlatForms) {
    m_loggedFlatForms = logged;
    qDebug().noquote() << logged;
  }
}

} // namespace mitcad
