// SPDX-License-Identifier: MIT
// Show Mesh and the study's report in the Simulate workspace (mitcad#3352;
// app/COMMANDS.md "The Simulate workspace: mesh, markers and the report";
// core/model-api/src/reference/simulation.md "Simulation: Show Mesh and the
// report"):
//
// - Show Mesh: a panel that draws the solved mesh of the current study in
//   the view (the simulation_mesh query): its outside colored by each
//   element's quality (the radius ratio) on the results' scale, the element
//   edges over it and the worst elements marked with their quality; the
//   panel's note lists the mesh's checks per body and the worst elements.
//   While the mesh is shown the command is Hide Mesh and takes it off
//   (mitcad#6725).
// - Save Report…: the simulation_report page with the views chosen for it
//   (or a picture of the view as shown when none was chosen), written as an
//   HTML page (the pictures inside it) or a PDF; with the file type that says
//   so each view as a PDF and an SVG of its own beside it (mitcad#6974), its
//   color bar apart when Add View to Report's Separate Color Bar says so. A
//   PDF and a print have the views as drawings (mitcad#7830, ReportPages.hpp).
// - Print Report…: the same page printed through the print dialog.
// - Add View to Report, Clear Report Views (mitcad#5179): the view as it is
//   kept for the current study's report with its legend in words, and what
//   the panel's Include checks put into it (mitcad#6974, ReportPicture.hpp);
//   the study's views taken off again.
#include "../MainWindow.hpp"
#include "../OcctViewer.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/NoteRow.hpp"
#include "../mcp/LogNames.hpp"
#include "../printing/PaperPrint.hpp"
#include "AirflowCurves.hpp"
#include "MeshNotes.hpp"
#include "NonlinearSteps.hpp"
#include "PathCurve.hpp"
#include "ReportPages.hpp"
#include "ReportPicture.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"
#include "ThermalTimes.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QBuffer>
#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPageLayout>
#include <QPainter>
#include <QPrinter>
#include <QSaveFile>
#include <QSizeF>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

// The most worst elements Show Mesh marks and lists.
constexpr int kMostWorst = 100;
// A chart's width in the report, in pixels of the screen.
constexpr int kChartWidth = 640;

QJsonObject queryOf(const char* name, QJsonObject fields) {
  fields.insert(QStringLiteral("query"), QString::fromLatin1(name));
  return fields;
}

QString figure(double value) { return QString::number(value, 'g', 3); }

// The mesh's checks of each body and its worst elements, for Show Mesh's
// note: words and numbers only, no places.
QString meshNote(const QJsonObject& answer, int worst) {
  if (!answer.value(QStringLiteral("meshed")).toBool()) {
    return MainWindow::tr("No mesh yet: generate it or solve the study first.");
  }
  QStringList lines;
  const QJsonObject mesh = answer.value(QStringLiteral("mesh")).toObject();
  lines << MainWindow::tr("%1 nodes, %2 elements")
               .arg(mesh.value(QStringLiteral("nodes")).toInteger())
               .arg(mesh.value(QStringLiteral("elements")).toInteger());
  // The device the solves ran on (mitcad#3882): the CPU, or the GPU's
  // adapter with its graphics interface.
  const QJsonObject solver = answer.value(QStringLiteral("solver")).toObject();
  const QString device = solver.value(QStringLiteral("device")).toString();
  if (!device.isEmpty()) {
    const bool direct = solver.value(QStringLiteral("method")).toString() == QStringLiteral("direct");
    lines << (direct ? MainWindow::tr("Solved on %1 by the direct solver, %2 unknowns")
                     : MainWindow::tr("Solved on %1 by the iterative solver, %2 unknowns"))
                 .arg(device)
                 .arg(solver.value(QStringLiteral("dofs")).toInteger());
    // Why not on the GPU (mitcad#7295).
    if (const QString fallback = simulate::fallbackNote(solver); !fallback.isEmpty()) {
      lines << fallback;
    }
  }
  for (const QJsonValue& value : mesh.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    const QJsonObject quality = body.value(QStringLiteral("quality")).toObject();
    QString line = MainWindow::tr("%1: %2 elements; dihedral angles %3° to %4°; radius ratio from %5 (mean %6)")
                       .arg(body.value(QStringLiteral("body")).toString())
                       .arg(body.value(QStringLiteral("elements")).toInteger())
                       .arg(figure(quality.value(QStringLiteral("min_dihedral")).toDouble()),
                            figure(quality.value(QStringLiteral("max_dihedral")).toDouble()),
                            figure(quality.value(QStringLiteral("min_radius_ratio")).toDouble()),
                            figure(quality.value(QStringLiteral("mean_radius_ratio")).toDouble()));
    if (body.value(QStringLiteral("volume_difference")).isDouble()) {
      //: %1 the difference with its percent sign ("0.12 %").
      line += MainWindow::tr("; volume %1 from the body's")
                  .arg(simulate::withUnit(figure(100.0 * body.value(QStringLiteral("volume_difference")).toDouble()),
                                          QStringLiteral("%")));
    }
    // Its meshing time (mitcad#5178).
    if (body.value(QStringLiteral("seconds")).isDouble()) {
      //: %1 the time with its unit ("0.42 s").
      line += MainWindow::tr("; meshed in %1")
                  .arg(simulate::keptTogether(
                      MainWindow::tr("%1 s").arg(figure(body.value(QStringLiteral("seconds")).toDouble()))));
    }
    const qint64 missing = body.value(QStringLiteral("missing_faces")).toInteger();
    if (missing > 0) {
      line += MainWindow::tr("; %n face(s) left out", nullptr, static_cast<int>(missing));
    }
    lines << line;
  }
  const QJsonArray worstElements = answer.value(QStringLiteral("worst")).toArray();
  QStringList listed;
  for (qsizetype k = 0; k < worstElements.size() && k < worst; ++k) {
    const QJsonObject element = worstElements.at(k).toObject();
    listed << MainWindow::tr("%1 (%2, angles %3° to %4°)")
                  .arg(figure(element.value(QStringLiteral("radius_ratio")).toDouble()),
                       element.value(QStringLiteral("body")).toString(),
                       figure(element.value(QStringLiteral("min_dihedral")).toDouble()),
                       figure(element.value(QStringLiteral("max_dihedral")).toDouble()));
  }
  if (!listed.isEmpty()) {
    lines << MainWindow::tr("Worst elements by radius ratio (1 is a regular tetrahedron): %1")
                 .arg(listed.join(QStringLiteral("; ")));
  }
  return lines.join(QLatin1Char('\n'));
}

// A picture of the simulation_report query.
QJsonObject pictureOf(const QString& title, const QString& legend, const QString& src,
                      const std::vector<std::pair<QString, QString>>& values) {
  QJsonObject picture{{QStringLiteral("title"), title},
                      {QStringLiteral("legend"), legend},
                      {QStringLiteral("src"), src}};
  if (!values.empty()) {
    QJsonArray rows;
    for (const auto& [name, value] : values) {
      rows.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("value"), value}});
    }
    picture.insert(QStringLiteral("values"), rows);
  }
  return picture;
}

// How many worst elements the panel asks for: its value, 0 to kMostWorst.
int worstOf(const CommandState& state) {
  const double value = state.value(QStringLiteral("worst"));
  if (!std::isfinite(value)) {
    return 10;
  }
  return std::clamp(static_cast<int>(std::lround(value)), 0, kMostWorst);
}

} // namespace

void MainWindow::registerSimulateReportCommands() {
  m_registry->add(simulationShowMeshCommand());
  const auto hasStudy = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  const QStringList keywords = {QStringLiteral("simulation"), QStringLiteral("report"), QStringLiteral("study"),
                                QStringLiteral("html"),       QStringLiteral("pdf"),    QStringLiteral("results")};
  CommandDef save;
  save.id = QStringLiteral("simulate.report");
  save.name = tr("Save Report…");
  save.icon = QStringLiteral("export");
  save.tooltip = tr("Writes the current study's report as a web page or a PDF");
  save.kind = CommandDef::Kind::Action;
  save.mode = CommandDef::Mode::Model;
  save.keywords = keywords;
  save.enabled = hasStudy;
  save.run = [this] { saveSimulationReport(simulationStudy()); };
  m_registry->add(save);
  CommandDef print;
  print.id = QStringLiteral("simulate.print_report");
  print.name = tr("Print Report…");
  print.icon = QStringLiteral("print");
  print.tooltip = tr("Prints the current study's report");
  print.kind = CommandDef::Kind::Action;
  print.mode = CommandDef::Mode::Model;
  print.keywords = keywords;
  print.enabled = hasStudy;
  print.run = [this] { printSimulationReport(simulationStudy()); };
  m_registry->add(print);
  // The views chosen for the report (mitcad#5179).
  m_registry->add(simulationAddReportViewCommand());
  CommandDef clearViews;
  clearViews.id = QStringLiteral("simulate.clear_report_views");
  clearViews.name = tr("Clear Report Views");
  clearViews.icon = QStringLiteral("delete");
  clearViews.tooltip = tr("Takes the views added to the current study's report off it");
  clearViews.kind = CommandDef::Kind::Action;
  clearViews.mode = CommandDef::Mode::Model;
  clearViews.keywords = keywords + QStringList{QStringLiteral("picture"), QStringLiteral("view")};
  clearViews.enabled = [this] { return simulationReportViewCount(simulationStudy()) > 0; };
  clearViews.disabledReason = [this] {
    return simulationReportViewCount(simulationStudy()) > 0 ? QString() : tr("no view was added to the report");
  };
  clearViews.run = [this] {
    const QString study = simulationStudy();
    const int count = simulationReportViewCount(study);
    m_simulationReportViews.erase(std::remove_if(m_simulationReportViews.begin(), m_simulationReportViews.end(),
                                                 [&study](const SimulationReportView& view) {
                                                   return view.study == study;
                                                 }),
                                  m_simulationReportViews.end());
    qInfo().noquote() << QStringLiteral("Simulation report views cleared: %1, %2 view(s)").arg(study).arg(count);
    // Clear Report Views is available only while the study has views.
    updateActions();
    showStatus(tr("The report of %1 shows the current view again.").arg(study), NoticeLevel::Information);
  };
  m_registry->add(clearViews);
}

int MainWindow::simulationReportViewCount(const QString& study) const {
  return static_cast<int>(std::count_if(m_simulationReportViews.begin(), m_simulationReportViews.end(),
                                        [&study](const SimulationReportView& view) { return view.study == study; }));
}

bool MainWindow::simulationShowsMeshEdges() const {
  return !m_simulationShown.edges.empty() || !m_simulationShown.elementEdges.empty();
}

simulate::ReportInclude MainWindow::simulationReportInclude() const {
  const simulate::ResultsMesh& shown = m_viewer->simulationResults();
  return simulate::reportInclude(simulationShowsMeshEdges(), shown.showMarkers, shown.verticalBar);
}

CommandDef MainWindow::simulationAddReportViewCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.add_report_view");
  def.name = tr("Add View to Report");
  def.icon = QStringLiteral("render-image");
  def.tooltip = tr("Adds a picture of the view to the current study's report");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("report"),    QStringLiteral("study"),
                  QStringLiteral("html"),       QStringLiteral("pdf"),       QStringLiteral("svg"),
                  QStringLiteral("results"),    QStringLiteral("picture"),   QStringLiteral("view"),
                  QStringLiteral("wireframe"),  QStringLiteral("color bar"), QStringLiteral("legend")};
  const auto withBar = [](const CommandState& state) { return state.checked(QStringLiteral("color_bar")); };
  // The choices are the user's last ones (simulate::reportInclude), which
  // Save Report follows too: no Make Default beside them.
  def.inputs = {
      checkInput(QStringLiteral("mesh_edges"), tr("Mesh Edges"))
          .withHeading(tr("Include"))
          .withTooltip(tr("Draws the edges of the mesh's elements over the shaded shape"))
          .withoutMakeDefault()
          .withVisible([this](const CommandState&) {
            return simulationMeshEdgesOffered() || simulationShowsMeshEdges();
          }),
      checkInput(QStringLiteral("color_bar"), tr("Color Bar"), true)
          .withTooltip(tr("Draws the color bar with values between its ends into the picture"))
          .withoutMakeDefault(),
      choiceInput(QStringLiteral("bar_corner"), tr("Corner"),
                  {{QStringLiteral("lower_left"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Lower Left"))},
                   {QStringLiteral("lower_right"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Lower Right"))},
                   {QStringLiteral("upper_left"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Upper Left"))},
                   {QStringLiteral("upper_right"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Upper Right"))}},
                  QStringLiteral("lower_left"))
          .withTooltip(tr("The corner of the picture the color bar is drawn in"))
          .withoutMakeDefault()
          .withVisible(withBar),
      valueInput(QStringLiteral("bar_size"), tr("Size (%)"), ValueKind::Unitless, QStringLiteral("100"))
          .withSlider(simulate::kSmallestBar, simulate::kLargestBar, 0)
          .withTooltip(tr("The color bar's size in the picture, 100 as in the view"))
          .withoutMakeDefault()
          .withVisible(withBar),
      simulationBarOrientationInput().withoutMakeDefault().withVisible(withBar),
      checkInput(QStringLiteral("separate_bar"), tr("Separate Color Bar"))
          .withTooltip(tr("Saves the model and the color bar as files of their own when each view is saved as PDF "
                          "and SVG"))
          .withoutMakeDefault()
          .withVisible(withBar),
      checkInput(QStringLiteral("min_max"), tr("Min and Max"), true)
          .withTooltip(tr("Marks the places of the lowest and highest values, or Show Mesh's worst elements"))
          .withoutMakeDefault()
          .withVisible([this](const CommandState&) { return !m_simulationShown.markers.empty(); }),
      checkInput(QStringLiteral("value_table"), tr("Value Table"))
          .withTooltip(tr("Lists the lowest and highest values and the probes' under the picture in the report"))
          .withoutMakeDefault()
          .withVisible([this](const CommandState&) { return !simulate::reportValues(m_simulationShown).empty(); }),
  };
  def.enabled = [this] { return !m_simulationShown.empty() && m_simulationShown.study == simulationStudy(); };
  def.disabledReason = [this] {
    return !m_simulationShown.empty() && m_simulationShown.study == simulationStudy() ? QString()
                                                                                      : tr("no results are shown");
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    const simulate::ReportInclude include = simulationReportInclude();
    state.setChecked(QStringLiteral("mesh_edges"), include.meshEdges);
    state.setChecked(QStringLiteral("color_bar"), include.colorBar);
    state.setChoice(QStringLiteral("bar_corner"), simulate::barCornerKey(include.corner));
    state.setText(QStringLiteral("bar_size"), QString::number(include.barSize));
    state.setChoice(QStringLiteral("orientation"), simulate::barOrientationKey(include.vertical));
    state.setChecked(QStringLiteral("separate_bar"), include.separateBar);
    state.setChecked(QStringLiteral("min_max"), include.minMax);
    state.setChecked(QStringLiteral("value_table"), include.valueTable);
    qInfo().noquote() << QStringLiteral("Simulation report view panel: %1, %2").arg(simulationStudy(), include.log());
  };
  def.build = [withBar](const CommandState& state, const CommandContext&) -> Built {
    const double size = state.value(QStringLiteral("bar_size"));
    if (withBar(state) && !(size >= simulate::kSmallestBar && size <= simulate::kLargestBar)) {
      return Built::failure(
          tr("Type a size from %1 to %2 percent.").arg(simulate::kSmallestBar).arg(simulate::kLargestBar),
          QStringLiteral("bar_size"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    simulate::ReportInclude include = simulationReportInclude();
    include.meshEdges = state.checked(QStringLiteral("mesh_edges"));
    include.colorBar = state.checked(QStringLiteral("color_bar"));
    include.minMax = state.checked(QStringLiteral("min_max"));
    include.valueTable = state.checked(QStringLiteral("value_table"));
    if (include.colorBar) {
      include.corner = simulate::barCornerOf(state.choice(QStringLiteral("bar_corner")));
      include.barSize = static_cast<int>(std::lround(state.value(QStringLiteral("bar_size"))));
      include.vertical = simulate::isVerticalBar(state.choice(QStringLiteral("orientation")));
      include.separateBar = state.checked(QStringLiteral("separate_bar"));
    }
    if (!addSimulationReportView(include)) {
      return false;
    }
    simulate::ReportOffers offers;
    offers.meshEdges = simulationMeshEdgesOffered() || simulationShowsMeshEdges();
    offers.minMax = !m_simulationShown.markers.empty();
    offers.valueTable = !simulate::reportValues(m_simulationShown).empty();
    simulate::keepReportInclude(include, offers);
    return true;
  };
  return def;
}

std::optional<MainWindow::SimulationReportView>
MainWindow::simulationReportView(const QString& study, const simulate::ReportInclude& include) {
  // What the view draws: the result, its deformation (a moving shape where it
  // is now), the camera and the section planes shown.
  simulate::ResultsMesh mesh = m_viewer->simulationResults();
  if (mesh.empty()) {
    mesh = m_simulationShown;
  }
  if (include.meshEdges && mesh.edges.empty() && mesh.elementEdges.empty() && simulationMeshEdgesOffered()) {
    // The view does without the edges: the same results asked for with them.
    QJsonObject field = m_simulationShownField;
    field.insert(QStringLiteral("mesh_edges"), true);
    QString why;
    const simulate::ResultsMesh lined = simulationFieldMesh(field, why);
    if (lined.empty()) {
      qWarning().noquote() << QStringLiteral("Simulation report view without mesh edges: %1").arg(logname::text(why));
    } else {
      mesh = lined;
    }
  } else if (!include.meshEdges) {
    mesh.elementEdges.clear();
    if (!mesh.edges.empty()) {
      mesh.edges.clear();
      mesh.creases = simulate::creaseEdges(mesh);
    }
  }
  mesh.showMarkers = include.minMax;
  auto picture = std::make_shared<simulate::ReportPicture>(
      m_viewer->simulationReportPicture(mesh, include, simulate::reportPictureSize(m_viewer->size())));
  if (picture->empty()) {
    return std::nullopt;
  }
  const simulate::LegendText text = simulate::legendText(mesh);
  SimulationReportView view;
  view.study = study;
  view.title = text.title;
  view.legend = simulate::legendWords(text);
  view.image = simulate::pixelPicture(*picture);
  if (include.valueTable) {
    view.values = simulate::reportValues(mesh);
  }
  qInfo().noquote() << QStringLiteral("Simulation report picture of %1 as drawings: %2 x %3, %4 color patch(es)%5")
                           .arg(study)
                           .arg(picture->image.width())
                           .arg(picture->image.height())
                           .arg(static_cast<qint64>(picture->faces.size()))
                           .arg(picture->before.isNull() ? QString() : QStringLiteral(", with an image over them"));
  qInfo().noquote() << QStringLiteral("Simulation report picture of %1: %2; %3 line(s) seen, %4 label(s), "
                                      "%5 value(s) on the color bar, %6 in the table")
                           .arg(study, include.log())
                           .arg(static_cast<qint64>(picture->lines.size()))
                           .arg(static_cast<int>(picture->labels.size()))
                           .arg(simulate::barValues(*picture))
                           .arg(static_cast<int>(view.values.size()));
  view.picture = std::move(picture);
  return view;
}

bool MainWindow::addSimulationReportView(const simulate::ReportInclude& include) {
  const QString study = simulationStudy();
  if (m_simulationShown.empty() || m_simulationShown.study != study) {
    showHint(tr("Show the study's results first: Results in the Simulate workspace."));
    return false;
  }
  std::optional<SimulationReportView> view = simulationReportView(study, include);
  if (!view) {
    showStatus(tr("Could not take a picture of the view."), NoticeLevel::Error);
    return false;
  }
  m_simulationReportViews.push_back(std::move(*view));
  const int count = simulationReportViewCount(study);
  qInfo().noquote() << QStringLiteral("Simulation report view added: %1, %2 view(s): %3")
                           .arg(study)
                           .arg(count)
                           .arg(simulate::legendLog(simulate::legendText(m_simulationShown)));
  // Clear Report Views becomes available (mitcad#5179).
  updateActions();
  showStatus(tr("Added view %1 to the report of %2.").arg(count).arg(study), NoticeLevel::Success);
  return true;
}

std::vector<MainWindow::SimulationReportView> MainWindow::simulationReportPictures(const QString& study) {
  std::vector<SimulationReportView> pictures;
  for (const SimulationReportView& view : m_simulationReportViews) {
    if (view.study == study) {
      pictures.push_back(view);
    }
  }
  // None chosen: the view as it is, when it shows the study's results or
  // mesh; its title the legend's. With what Add View to Report last included.
  if (pictures.empty() && !m_simulationShown.empty() && m_simulationShown.study == study) {
    std::optional<SimulationReportView> view = simulationReportView(study, simulationReportInclude());
    if (view) {
      pictures.push_back(std::move(*view));
    }
  }
  for (SimulationReportView& chart : simulationReportCharts(study)) {
    pictures.push_back(std::move(chart));
  }
  return pictures;
}

std::vector<MainWindow::SimulationReportView> MainWindow::simulationReportCharts(const QString& study) const {
  std::vector<SimulationReportView> charts;
  const auto add = [&charts, &study](const QString& title, const simulate::ResultCurve& curve) {
    if (curve.chart.isEmpty()) {
      return;
    }
    // An image on the page: no colors of its own and no legend beside it.
    constexpr double kRatio = 2.0;
    auto picture = std::make_shared<simulate::ReportPicture>();
    picture->image = noteChartImage(curve.chart, kChartWidth, kRatio);
    picture->image.setDevicePixelRatio(1.0); // the report counts an image's own pixels
    picture->surface = picture->image;
    picture->ratio = kRatio;
    picture->font = simulate::pictureFont(QGuiApplication::font());
    SimulationReportView view;
    view.study = study;
    view.title = title;
    view.legend = QString(curve.text).replace(QLatin1Char('\n'), QStringLiteral("; "));
    view.image = picture->image;
    view.picture = std::move(picture);
    charts.push_back(std::move(view));
    qInfo().noquote() << QStringLiteral("Simulation report chart of %1: %2").arg(study, chartLog(curve.chart));
  };
  if (str(m_snapshot.simulationStudy(study), "kind") == QStringLiteral("airflow")) {
    const AirflowCurveAnswers answers = airflowCurveAnswers(study, airflowDisplay(study));
    add(tr("Pressure around the section"), simulate::airflowSectionCurve(answers.section));
    add(tr("Along the path"), simulate::airflowPathCurve(answers.path, simulate::unitsFor(lengthUnit())));
    return charts;
  }
  const QJsonObject display = m_simulationDisplays.value(study);
  if (display.contains(QStringLiteral("mesh"))) {
    return charts; // Show Mesh took the results' place
  }
  const QJsonObject answer = simulationPathCurve(display, std::nullopt);
  QString title = tr("Along the path");
  if (const QString loadCase = str(answer, "load_case"); !loadCase.isEmpty()) {
    title = tr("%1, %2").arg(title, loadCase);
  }
  if (const QJsonValue time = answer.value(QStringLiteral("time")); time.isDouble()) {
    title = tr("%1 at %2").arg(title, simulate::timeText(time.toDouble(), simulate::timeUnitFor(
                                                                              answer.value(QStringLiteral("end")).toDouble())));
  }
  add(title, simulationPathChart(answer));
  return charts;
}

CommandDef MainWindow::simulationShowMeshCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.show_mesh");
  def.name = tr("Show Mesh");
  def.icon = QStringLiteral("grid");
  def.tooltip = tr("Shows the current study's mesh colored by its elements' quality");
  // While that mesh is shown the command is Hide Mesh (mitcad#6725).
  def.runsAtOnce = [this] {
    if (!showMeshHides()) {
      return false;
    }
    hideSimulationResults(QStringLiteral("Hide Mesh"));
    return true;
  };
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("mesh"),    QStringLiteral("element"),
                  QStringLiteral("quality"),    QStringLiteral("worst"),   QStringLiteral("tetrahedra"),
                  QStringLiteral("sliver"),     QStringLiteral("dihedral"), QStringLiteral("hide mesh"),
                  QStringLiteral("show mesh")};
  def.inputs = {
      checkInput(QStringLiteral("quality"), tr("Color by Quality"), true)
          .withTooltip(tr("Colors each element by its radius ratio, from blue for poor to violet for regular")),
      valueInput(QStringLiteral("worst"), tr("Worst Elements"), ValueKind::Unitless, QStringLiteral("10"))
          .withTooltip(tr("How many of the poorest elements are marked in the view and listed")),
      noteInput(QStringLiteral("info"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = meshNote(state.object(QStringLiteral("mesh")), worstOf(state));
                  if (!note.text.isEmpty()) {
                    // How the mesh OK keeps in the view goes again
                    // (mitcad#6728).
                    note.text += QLatin1Char('\n') +
                                 MainWindow::tr("OK keeps it in the view; Hide Mesh takes it off.");
                  }
                  return note;
                },
                nullptr),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  def.init = [this](CommandState& state, const CommandContext&) {
    QJsonObject answer;
    try {
      answer = query(queryOf("simulation_mesh", {{QStringLiteral("study"), simulationStudy()},
                                               {QStringLiteral("worst"), kMostWorst}}))
                   .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation mesh not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    state.setObject(QStringLiteral("mesh"), answer);
    qInfo().noquote() << QStringLiteral("Simulation mesh panel: %1, %2")
                             .arg(simulationStudy(), answer.value(QStringLiteral("solved")).toBool()
                                                         ? QStringLiteral("solved")
                                                     : answer.value(QStringLiteral("meshed")).toBool()
                                                         ? QStringLiteral("meshed")
                                                         : QStringLiteral("not solved"));
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    if (!state.object(QStringLiteral("mesh")).value(QStringLiteral("meshed")).toBool()) {
      return Built::failure(tr("%1 has no mesh yet: generate it or solve the study first.").arg(simulationStudy()));
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), simulationStudy()},
                                 {QStringLiteral("worst"), worstOf(state)},
                                 {QStringLiteral("quality"), state.checked(QStringLiteral("quality"))}});
  };
  def.acceptPreview = [this](const QJsonObject& field) {
    if (field.isEmpty()) {
      if (!m_simulationKept) {
        clearSimulationShown();
      }
      return QString();
    }
    m_simulationKept = false;
    // The study's display (mitcad#5924): shown again so by its eye or its
    // tab.
    const QString study = field.value(QStringLiteral("study")).toString();
    QJsonObject display{{QStringLiteral("mesh"), field}};
    if (!simulationStudySolved(study)) {
      // Looked at before the solve, whose results then take its place
      // (mitcad#6149).
      display.insert(QStringLiteral("before_solve"), true);
    }
    if (simulationStepsKept(study) > 0) {
      display.insert(simulate::kMeshOverSteps, true); // stays while more come (mitcad#6969)
    }
    m_simulationDisplays.insert(study, display);
    return showSimulationMesh(field);
  };
  def.accept = [this](const CommandState&, const CommandContext&) {
    if (m_simulationShown.empty()) {
      return false;
    }
    m_simulationKept = true;
    // Its eye on, and the session's switch (mitcad#5924).
    if (!m_simulationResultsOn) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by Show Mesh");
    }
    qInfo().noquote() << QStringLiteral("Simulation mesh kept: %1").arg(m_simulationShown.log());
    return true;
  };
  return def;
}

bool MainWindow::showMeshHides() const {
  return !m_session && !m_simulationShown.empty() &&
         m_simulationShown.quantity == QLatin1String("element_quality") && m_simulationShown.study == simulationStudy();
}

void MainWindow::syncShowMeshAction() {
  const QString id = QStringLiteral("simulate.show_mesh");
  const CommandDef* def = m_registry->find(id);
  const bool hides = showMeshHides();
  const QString name = hides ? tr("Hide Mesh") : tr("Show Mesh");
  if (def == nullptr || def->name == name) {
    return;
  }
  m_registry->rename(id, name,
                     hides ? tr("Takes the mesh off the view")
                           : tr("Shows the current study's mesh colored by its elements' quality"),
                     hides ? QCoreApplication::translate("RibbonLabel", "Hide Mesh")
                           : QCoreApplication::translate("RibbonLabel", "Show Mesh"));
  qInfo().noquote() << QStringLiteral("Simulation mesh command: %1")
                           .arg(hides ? QStringLiteral("Hide Mesh") : QStringLiteral("Show Mesh"));
}

QString MainWindow::showSimulationMesh(const QJsonObject& request) {
  animateSimulationMode(QJsonObject());
  animateSimulationSteps(QJsonObject());
  QJsonObject answer;
  try {
    answer = query(queryOf("simulation_mesh", {{QStringLiteral("study"), request.value(QStringLiteral("study"))},
                                             {QStringLiteral("worst"), request.value(QStringLiteral("worst"))}}))
                 .toObject();
  } catch (const std::exception& e) {
    return errorText(e);
  }
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(answer);
  if (mesh.empty()) {
    return tr("%1 has no mesh yet: generate it or solve the study first.")
        .arg(request.value(QStringLiteral("study")).toString());
  }
  if (!request.value(QStringLiteral("quality")).toBool()) {
    // One color: the scale's middle everywhere.
    std::fill(mesh.values.begin(), mesh.values.end(), 0.5f);
    mesh.min = 0.0;
    mesh.max = 1.0;
  }
  mesh.showMarkers = true;
  mesh.title = tr("Element quality (radius ratio)");
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

std::optional<simulate::ReportPages>
MainWindow::simulationReportPages(const QString& study, const std::vector<SimulationReportView>& pictures,
                                  QString& title) {
  // The pictures by their names in the page.
  QJsonArray shown;
  std::vector<std::shared_ptr<const simulate::ReportPicture>> drawn;
  for (std::size_t i = 0; i < pictures.size(); ++i) {
    drawn.push_back(pictures[i].picture);
    shown.append(pictureOf(pictures[i].title, pictures[i].legend, simulate::reportFigureName(i), pictures[i].values));
  }
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  QJsonObject answer;
  try {
    answer = query(queryOf("simulation_report",
                         {{QStringLiteral("study"), study},
                          {QStringLiteral("units"), units.imperial ? QStringLiteral("inch") : QStringLiteral("metric")},
                          {QStringLiteral("pictures"), shown}}))
                 .toObject();
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Simulation report refused: %1")
                             .arg(logname::text(QString::fromUtf8(e.what())));
    showStatus(tr("Could not make the report of %1: %2").arg(study, errorText(e)), NoticeLevel::Error);
    return std::nullopt;
  }
  title = answer.value(QStringLiteral("title")).toString();
  return simulate::ReportPages(answer.value(QStringLiteral("html")).toString(), std::move(drawn));
}

void MainWindow::saveSimulationReport(const QString& study) {
  if (study.isEmpty()) {
    showHint(tr("Add a study first: New Study in the Simulate workspace."));
    return;
  }
  const QString web = tr("Web page (*.html)");
  const QString pdf = tr("PDF document (*.pdf)");
  // The same with each view as files of its own beside the report
  // (mitcad#6974).
  const QString webViews = tr("Web page, and each view as PDF and SVG (*.html)");
  const QString pdfViews = tr("PDF document, and each view as PDF and SVG (*.pdf)");
  QString chosen = web;
  const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(study + QStringLiteral(".html"));
  QString path = dialogSaveFileName(this, tr("Save Report"), suggested,
                                    QStringList{web, pdf, webViews, pdfViews}.join(QStringLiteral(";;")), &chosen);
  if (path.isEmpty()) {
    return;
  }
  const QString suffix = QFileInfo(path).suffix().toLower();
  const bool asPdf = suffix == QStringLiteral("pdf") || (suffix != QStringLiteral("html") &&
                                                         suffix != QStringLiteral("htm") &&
                                                         (chosen == pdf || chosen == pdfViews));
  if (suffix.isEmpty()) {
    path += asPdf ? QStringLiteral(".pdf") : QStringLiteral(".html");
  }
  const std::vector<SimulationReportView> pictures = simulationReportPictures(study);
  QString title;
  std::optional<simulate::ReportPages> pages = simulationReportPages(study, pictures, title);
  if (!pages) {
    return;
  }
  const auto failed = [this, &path](const QString& why) {
    qInfo().noquote() << QStringLiteral("Simulation report not saved: %1").arg(logname::text(why));
    showStatus(tr("Could not save the report as %1: %2").arg(QFileInfo(path).fileName(), why), NoticeLevel::Error);
  };
  if (asPdf) {
    if (const QString why = simulate::writeReportPdf(*pages, path, title); !why.isEmpty()) {
      failed(why);
      return;
    }
    qInfo().noquote() << QStringLiteral("Simulation report pages: %1").arg(pages->count());
  } else {
    // The HTML page holds its pictures: the model's page asked again with
    // the pictures inside it as data URLs.
    QJsonArray inside;
    for (const SimulationReportView& picture : pictures) {
      QByteArray png;
      QBuffer buffer(&png);
      buffer.open(QIODevice::WriteOnly);
      picture.image.save(&buffer, "PNG");
      inside.append(pictureOf(picture.title, picture.legend,
                              QStringLiteral("data:image/png;base64,") + QString::fromLatin1(png.toBase64()),
                              picture.values));
    }
    QJsonObject answer;
    try {
      answer = query(queryOf("simulation_report", {{QStringLiteral("study"), study},
                                                 {QStringLiteral("units"), simulate::unitsFor(lengthUnit()).imperial
                                                                               ? QStringLiteral("inch")
                                                                               : QStringLiteral("metric")},
                                                 {QStringLiteral("pictures"), inside}}))
                   .toObject();
    } catch (const std::exception& e) {
      failed(errorText(e));
      return;
    }
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly) ||
        file.write(answer.value(QStringLiteral("html")).toString().toUtf8()) < 0 || !file.commit()) {
      failed(file.errorString());
      return;
    }
  }
  qInfo().noquote() << QStringLiteral("Simulation report saved: %1, %2, %3 picture(s)")
                           .arg(study, asPdf ? QStringLiteral("pdf") : QStringLiteral("html"))
                           .arg(static_cast<int>(pictures.size()));
  if ((chosen == webViews || chosen == pdfViews) && !saveSimulationReportViews(path, pictures)) {
    return; // it said why
  }
  showStatus(tr("Saved the report of %1 as %2.").arg(study, QFileInfo(path).fileName()), NoticeLevel::Success);
}

bool MainWindow::saveSimulationReportViews(const QString& report, const std::vector<SimulationReportView>& pictures) {
  const QFileInfo info(report);
  // The files, each with what writes it.
  struct ViewFile {
    QString path;
    QString title;
    const simulate::ReportPicture* picture = nullptr;
    QString (*write)(const simulate::ReportPicture&, const QString&, const QString&) = nullptr;
  };
  std::vector<ViewFile> files;
  int bars = 0;
  for (std::size_t i = 0; i < pictures.size(); ++i) {
    const SimulationReportView& view = pictures[i];
    if (view.picture == nullptr) {
      continue;
    }
    const QString base = info.absoluteDir().filePath(
        QStringLiteral("%1-view-%2").arg(info.completeBaseName()).arg(static_cast<int>(i) + 1));
    files.push_back({base + QStringLiteral(".pdf"), view.title, view.picture.get(), &simulate::writePicturePdf});
    files.push_back({base + QStringLiteral(".svg"), view.title, view.picture.get(), &simulate::writePictureSvg});
    if (simulate::hasOwnBar(*view.picture)) {
      ++bars;
      const QString bar = base + QStringLiteral("-color-bar");
      files.push_back({bar + QStringLiteral(".pdf"), view.title, view.picture.get(), &simulate::writeBarPdf});
      files.push_back({bar + QStringLiteral(".svg"), view.title, view.picture.get(), &simulate::writeBarSvg});
    }
  }
  // The dialog asked about the report's own file only.
  const int there = static_cast<int>(
      std::count_if(files.begin(), files.end(), [](const ViewFile& file) { return QFileInfo::exists(file.path); }));
  if (there > 0 &&
      sheetQuestion(this, tr("Save Report"),
                    tr("%n file(s) of the views are in the folder already. Replace them?", nullptr, there)) !=
          QMessageBox::Yes) {
    qInfo().noquote() << QStringLiteral("Simulation report views not saved: %1 file(s) kept").arg(there);
    showStatus(tr("Saved the report as %1. The views' own files were kept.").arg(info.fileName()),
               NoticeLevel::Information);
    return false;
  }
  for (const ViewFile& file : files) {
    const QString why = file.write(*file.picture, file.path, file.title);
    if (!why.isEmpty()) {
      const QFileInfo written(file.path);
      qInfo().noquote() << QStringLiteral("Simulation report not saved: a view as %1: %2")
                               .arg(written.suffix(), logname::text(why));
      showStatus(tr("Could not save the view as %1: %2").arg(written.fileName(), why), NoticeLevel::Error);
      return false;
    }
  }
  qInfo().noquote() << QStringLiteral("Simulation report views saved: %1 as PDF and SVG")
                           .arg(static_cast<int>(pictures.size()));
  if (bars > 0) {
    qInfo().noquote() << QStringLiteral("Simulation report color bars saved: %1 as PDF and SVG").arg(bars);
  }
  return true;
}

void MainWindow::printSimulationReport(const QString& study) {
  if (study.isEmpty()) {
    showHint(tr("Add a study first: New Study in the Simulate workspace."));
    return;
  }
  QString title;
  std::optional<simulate::ReportPages> laid = simulationReportPages(study, simulationReportPictures(study), title);
  if (!laid) {
    return;
  }
  const std::unique_ptr<QPrinter> made = printing::newPrinter(this);
  QPrinter& printer = *made;
  printer.setDocName(title);
  printer.setCreator(QStringLiteral("MitCad"));
  const auto layOut = [&laid, &printer] {
    laid->layOut(printer, QSizeF(printer.pageLayout().paintRectPixels(printer.resolution()).size()));
    return laid->count();
  };
  // The pages the dialog offers: the page laid out on the printer's paper.
  if (!printing::askPrinter(printer, this, layOut())) {
    return;
  }
  // Again: the dialog may have chosen another paper or printer.
  const int pages = layOut();
  QPainter painter;
  bool printed = painter.begin(&printer);
  bool first = true;
  for (int page = 0; printed && page < pages; ++page) {
    if (!printing::pageWanted(printer, page + 1)) {
      continue;
    }
    printed = first || printer.newPage();
    first = false;
    if (printed) {
      laid->paint(painter, page);
    }
  }
  if (!painter.isActive() || !painter.end() || !printed) {
    qInfo().noquote() << QStringLiteral("Simulation report of %1 not printed").arg(study);
    showStatus(tr("Could not print the report of %1.").arg(study), NoticeLevel::Error);
    return;
  }
  qInfo().noquote() << QStringLiteral("Simulation report printed: %1, %2 page(s) to %3")
                           .arg(study)
                           .arg(pages)
                           .arg(printing::printerTarget(printer));
  showStatus(tr("Printed the report of %1.").arg(study), NoticeLevel::Information);
}

} // namespace mitcad
