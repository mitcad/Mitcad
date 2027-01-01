// SPDX-License-Identifier: MIT
// The main window's File menu (U6, mitcad#175): New Design (New too,
// mitcad#145, projects/MainWindowProjectsPanel.cpp), Open (designs, and any
// file Import takes, as a new document), Open from Project (mitcad#530,
// MainWindowProjects.cpp), Open Recent, Open Read-Only, Close,
// Save, Save As, Revert (mitcad#6256, MainWindowRevert.cpp), Save with
// Description (P12d), Version History (P12e),
// Design Properties (mitcad#1088, browser/DesignPropertiesDialog.cpp), the
// Project submenu (mitcad#89, MainWindowProjects.cpp), Import, Export,
// Print (mitcad#1089, printing/MainWindowPaperPrint.cpp), Recover Designs
// (P8c, MainWindowAutosave.cpp); the INSERT group's Insert
// Mesh and Insert DXF, and Insert Component in the ASSEMBLE group; files
// dropped on the window.
#include "../MainWindow.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/ModelMessages.hpp"
#include "../WindowManager.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <memory>
#include <optional>
#include <functional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <QAction>
#include <QApplication>
#include <QDateTime>
#include <QDir>
#include <QDockWidget>
#include <QDragEnterEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QElapsedTimer>
#include <QFileDialog>
#include <QFileInfo>
#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QLocale>
#include <QMimeData>
#include <QPushButton>
#include <QRectF>
#include <QSaveFile>
#include <QScopeGuard>
#include <QSet>
#include <QSettings>
#include <QTemporaryDir>
#include <QUrl>
#include <QtLogging>
#include <QtMath>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/BrowserController.hpp"
#include "../browser/DocumentSnapshot.hpp"
#include "../drawings/DraftXrefReport.hpp"
// Recover of a damaged DXF or DWG file (mitcad#5229).
#include "../drawings/DraftRecoverReport.hpp"
#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandKeyTexts.hpp"
#include "../framework/Icons.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/NoticePlaces.hpp"
#include "../framework/WaitCursor.hpp"
#include "../render/RenderLights.hpp"
#include "../report/ReportCenter.hpp"
#include "../web/GltfExport.hpp"
#include "../web/WebPage.hpp"
#include "Autosave.hpp"
#include "FileCommands.hpp"
#include "BoardInsert.hpp"
#include "FileDialogs.hpp"
#include "FileFormats.hpp"
#include "F3dImport.hpp"
#include "ImportDeviations.hpp"
#include "InsertedOutlines.hpp"
#include "LeftOutWings.hpp"
#include "IamMissingFiles.hpp"
#include "Print3d.hpp"
#include "RecentDesigns.hpp"
#include "RecentEntries.hpp"
#include "SaveAsMesh.hpp"
#include "StartPage.hpp"
#include "StepAnnotations.hpp"
#include "mitcad/io/mesh.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// File › Open Recent's list, the Start tab's too (files/RecentDesigns.hpp).
const QString kRecentKey = recent::recentFilesKey();

QJsonObject cmd(const char* name, QJsonObject fields = {}) {
  fields.insert(QStringLiteral("cmd"), QLatin1String(name));
  return fields;
}

// Why a file with a SolidCraft extension is not opened (mitcad#1622): a .sc
// file of another program, by its format key, "Not a SolidCraft design:
// …"; empty for a design and for any other file.
QString solidcraftRefusal(const QString& path) {
  const QByteArray file = QFileInfo(path).absoluteFilePath().toUtf8();
  const rust::String refused = solidcraft_file_check(rustStr(file));
  return QString::fromUtf8(refused.data(), static_cast<qsizetype>(refused.size()));
}

// A menu's entries as the log shows them (mitcad#175): the names without
// their underlined letters and dots, "-" for a separator, a submenu as
// "Name > [its entries]" (`collapsed`: "Name >" only). Two separators in a
// row are one, as the menu shows them where the entry between them is
// hidden (Print outside a drawing in the top bar's File menu).
QString menuEntries(const QMenu* menu, const QMenu* collapsed) {
  QStringList entries;
  for (QAction* action : menu->actions()) {
    if (action->isSeparator()) {
      if (!action->isVisible()) {
        continue; // hidden by Sort menus alphabetically
      }
      if (!menu->separatorsCollapsible() || entries.isEmpty() || entries.last() != QLatin1String("-")) {
        entries << QStringLiteral("-");
      }
      continue;
    }
    if (!action->isVisible()) {
      continue;
    }
    QString name = action->text().remove(QLatin1Char('&')).trimmed();
    // (Three dots or the single ellipsis, mitcad#645.)
    while (name.endsWith(QLatin1Char('.')) || name.endsWith(QChar(0x2026))) {
      name.chop(1);
    }
    if (const QMenu* submenu = action->menu()) {
      name += submenu == collapsed ? QStringLiteral(" >")
                                   : QStringLiteral(" > [%1]").arg(menuEntries(submenu, collapsed));
    }
    entries << name;
  }
  return entries.join(QStringLiteral(" | "));
}

// A finished import's or export's status (mitcad#1040, docs/ui-conventions.md
// "Messages and severity"): every one reports its warnings the same way, a
// status line warning with their count and the first, the details in the
// log (and its report, where it has one); without warnings, information.
// What was left out on purpose (`leftOut`, sentences: mitcad#7196) follows the
// line itself, so that no warning takes its place.
// `places`: what the warnings are about, painted while the pointer is over
// the status (mitcad#7093). `files`: those the warnings say were not found
// (mitcad#7827).
void showDone(DocumentHost& host, const QString& text, const QStringList& warnings, const QString& what,
              const QStringList& leftOut = {}, const QJsonArray& places = QJsonArray(),
              const QStringList& files = {}) {
  for (const QString& left : leftOut) {
    qWarning().noquote() << QStringLiteral("%1: %2").arg(what, left);
  }
  const QString done = (QStringList{text} + leftOut).join(QLatin1Char(' '));
  for (const QString& warning : warnings) {
    qWarning().noquote() << QStringLiteral("%1: %2").arg(what, logname::text(warning));
  }
  if (warnings.isEmpty()) {
    host.showStatus(done, leftOut.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning);
    return;
  }
  const QString status = QObject::tr("%1 %n warning(s): %2", nullptr, static_cast<int>(warnings.size()))
                             .arg(done, warnings.first());
  host.showFileStatus(status, NoticeLevel::Warning, files, places);
}

// The files an import did not find (mitcad#7827): an assembly's part and
// assembly files, `path` being the assembly's own, and a drawing's external
// references.
QStringList importMissingFiles(const QJsonObject& result, const QString& path) {
  QStringList files = missingFilePaths(result.value(QStringLiteral("report")).toObject(),
                                       QFileInfo(path).absolutePath());
  for (const QJsonObject& drawing : {result, result.value(QStringLiteral("drawing_2d")).toObject()}) {
    for (const QJsonValue& file : drawing.value(QStringLiteral("xrefs"))
                                      .toObject()
                                      .value(QStringLiteral("missing_files"))
                                      .toArray()) {
      files << file.toString();
    }
  }
  return files;
}

// The log's line of a drawing's regions whose body MitCad cannot read
// (mitcad#5317), with their handles; empty when every region was read.
QString unreadRegionsLog(const QString& name, const QJsonObject& answer) {
  const QJsonObject unread = answer.value(QStringLiteral("unread_regions")).toObject();
  QStringList handles;
  for (const QJsonValue& handle : unread.value(QStringLiteral("handles")).toArray()) {
    handles << handle.toString();
  }
  if (handles.isEmpty()) {
    return QString();
  }
  return QStringLiteral("Opened %1: %2 regions not read, kept as stored and not drawn: %3")
      .arg(name)
      .arg(handles.size())
      .arg(handles.join(QStringLiteral(", ")));
}

// A result's warnings: its warning notices, or its `warnings` (mitcad#1040).
QStringList resultWarnings(const QJsonObject& result) {
  QStringList warnings;
  for (const QJsonValue& value : result.value(QStringLiteral("notices")).toArray()) {
    const QJsonObject notice = value.toObject();
    if (notice.value(QStringLiteral("level")).toString() != QStringLiteral("info")) {
      warnings << mitcad::modelMessage(notice.value(QStringLiteral("message")).toString());
    }
  }
  if (warnings.isEmpty()) {
    for (const QJsonValue& value : result.value(QStringLiteral("warnings")).toArray()) {
      warnings << value.toString();
    }
  }
  return warnings;
}

// The log's line of an import_file: its base feature and bodies, and the
// components and occurrences of a STEP assembly kept (mitcad#1274).
QString importedLine(const QString& name, const QJsonObject& result) {
  QString line = QStringLiteral("Imported %1 as %2: %3 body(ies)")
                     .arg(name, result.value(QStringLiteral("name")).toString())
                     .arg(result.value(QStringLiteral("bodies")).toArray().size());
  if (result.contains(QStringLiteral("components"))) {
    line += QStringLiteral(", %1 component(s), %2 occurrence(s)")
                .arg(result.value(QStringLiteral("components")).toArray().size())
                .arg(result.value(QStringLiteral("occurrences")).toInt());
  }
  // Find Repeated Parts at import (mitcad#1277): the components it made
  // and the copies their occurrences stand for.
  if (result.contains(QStringLiteral("repeated_parts"))) {
    const QJsonArray repeated =
        result.value(QStringLiteral("repeated_parts")).toObject().value(QStringLiteral("components")).toArray();
    qsizetype copies = 0;
    for (const QJsonValue& part : repeated) {
      copies += part.toObject().value(QStringLiteral("copies")).toArray().size();
    }
    line += QStringLiteral(", repeated parts: %1 component(s), %2 copies").arg(repeated.size()).arg(copies);
  }
  // The component the import wrapped the file in (mitcad#1629).
  if (const QJsonObject component = result.value(QStringLiteral("component")).toObject(); !component.isEmpty()) {
    line += QStringLiteral(", into component %1").arg(component.value(QStringLiteral("name")).toString());
  }
  // The annotations of a STEP AP242 file (mitcad#7236).
  if (const QJsonObject added = result.value(QStringLiteral("annotations")).toObject(); !added.isEmpty()) {
    line += QStringLiteral(", %1 annotation(s)").arg(added.value(QStringLiteral("added")).toInt());
  }
  return line;
}

// The status after an import_file (mitcad#1040: its warnings, whatever they
// are, as warnings with their count; the details in the log).
void showImported(DocumentHost& host, const QString& name, const QJsonObject& result) {
  showDone(host, QObject::tr("Imported %1.").arg(name), resultWarnings(result) + annotationRemarks(result),
           QStringLiteral("Import of %1").arg(name));
}

// The active component's placement in the design (its first occurrence,
// depth first as the `components` query lists the tree, as Mount places by
// it): from the active component's coordinates, in which insert_component
// places a component, to the design's; the identity for the root.
gp_Trsf activePlacement(const QJsonObject& components) {
  gp_Trsf world;
  const QString active = components.value(QStringLiteral("active")).toString();
  if (active.isEmpty() || active == QStringLiteral("C0")) {
    return world;
  }
  bool found = false;
  std::function<void(const QJsonArray&)> walk = [&](const QJsonArray& level) {
    for (const QJsonValue& value : level) {
      if (found) {
        return;
      }
      const QJsonObject node = value.toObject();
      if (node.value(QStringLiteral("component")).toString() == active) {
        world = trsfOf(node.value(QStringLiteral("world")).toArray());
        found = true;
        return;
      }
      walk(node.value(QStringLiteral("children")).toArray());
    }
  };
  walk(components.value(QStringLiteral("occurrences")).toArray());
  return world;
}

// insert_component's `transform` for a design file dropped on a face
// (mitcad#1894): at the point, its Z along the face's normal (the rotation
// about the origin first, then the move), both given in the design's
// coordinates and placed in the active component's (`active`:
// activePlacement).
QJsonObject dropPlacement(const gp_Pnt& worldPoint, const gp_Dir& worldNormal, const gp_Trsf& active) {
  const gp_Trsf back = active.Inverted();
  const gp_Pnt point = worldPoint.Transformed(back);
  const gp_Dir normal = worldNormal.Transformed(back);
  QJsonObject transform{{QStringLiteral("translation"), QJsonArray{point.X(), point.Y(), point.Z()}}};
  const gp_Dir z(0.0, 0.0, 1.0);
  const double angle = z.Angle(normal);
  if (angle > 1e-9) {
    gp_Vec axis = gp_Vec(z).Crossed(gp_Vec(normal));
    if (axis.Magnitude() < 1e-9) {
      axis = gp_Vec(1.0, 0.0, 0.0); // straight down: turned over about X
    } else {
      axis.Normalize();
    }
    transform.insert(QStringLiteral("rotation"),
                     QJsonObject{{QStringLiteral("axis"), QJsonArray{axis.X(), axis.Y(), axis.Z()}},
                                 {QStringLiteral("angle"), angle}});
  }
  return transform;
}

// The gap between files imported side by side into a design (mitcad#1894).
constexpr double kImportGapMm = 10.0;

// Insert Component's status once designs from outside the project (their
// files' names) are copied in and linked: where the copies are, the project
// or, for a design in a folder without one, the parts folder (mitcad#6513).
QString copiedAndLinkedStatus(const QStringList& names, bool inProject) {
  if (names.size() == 1) {
    return (inProject ? MainWindow::tr("%1 is copied into the project and linked; changes to the copy come in with "
                                       "Update Link.")
                      : MainWindow::tr("%1 is copied into the parts folder and linked; changes to the copy come in "
                                       "with Update Link."))
        .arg(names.first());
  }
  const auto count = static_cast<int>(names.size());
  return inProject ? MainWindow::tr("%n designs are copied into the project and linked; changes to the copies come in "
                                    "with Update Link.",
                                    nullptr, count)
                   : MainWindow::tr("%n designs are copied into the parts folder and linked; changes to the copies "
                                    "come in with Update Link.",
                                    nullptr, count);
}

} // namespace

// Design files of other formats into the open design (mitcad#1894,
// MainWindow::importDesignsIntoDesign).
struct DesignImportBatch {
  QStringList paths;
  int next = 0;        // the index of the next file to import
  bool linked = false; // saved in the project and linked, else copies
  QJsonValue at;       // the first file's placement (a drop), else none
  int depth = 0;       // the undo depth before the first file
  // The imported designs as files for insert_component (copies): gone
  // with the batch, as the copies need them no longer.
  QTemporaryDir copies;
  // The progress dialog between two files (F3dImport::takeProgress).
  QPointer<QDialog> progress;
  // The largest X of what came in so far, in the design's coordinates.
  std::optional<double> right;
  QStringList inserted; // the files that came in
  struct Report {
    QString name;
    QJsonObject result;
    int bodies = 0;
    QStringList missing; // the files it did not find (mitcad#7827)
  };
  std::vector<Report> reports;
  QStringList failed; // "file: why", for those that did not
  // Preserve geometry or Preserve parametric history (mitcad#7372): asked
  // for the first file it is about, the same for the rest.
  std::optional<bool> preserveHistory;
};

// ---------------------------------------------------------------------------
// Commands and the File menu

void MainWindow::registerFileCommands() {
  // The File menu's document commands (mitcad#1090): Open, Close, Save,
  // Save As, Revert and Exit.
  FileCommandRuns runs;
  runs.open = [this] { openDocument(); };
  runs.close = [this] { closeDocument(); };
  runs.save = [this] {
    if (m_inPlaceHolder && !m_mcpRequestActive) {
      saveInPlaceDesign();
    } else {
      save();
    }
  };
  // Save As…'s places (mitcad#2628): a folder, a project or MitCad Cloud.
  runs.saveAs = [this] { saveAsPlace(); };
  runs.exit = [this] { if (m_windowManager != nullptr) m_windowManager->quit(); else close(); };
  // A change since it was saved (the title's mark, which updateWindowTitle
  // keeps; it refreshes Save's state too), an untitled design, a read-only
  // window, whose Save offers a copy or a new version, or a design whose
  // opening took changed linked files, which only a save puts into its file
  // (mitcad#8096; not in Edit in Place, whose Save writes another design).
  runs.saveEnabled = [this] {
    return isWindowModified() || m_filePath.isEmpty() || windowReadOnly() || (m_openingTookLinks && !m_inPlaceHolder);
  };
  // Revert (mitcad#6256, files/MainWindowRevert.cpp).
  runs.revert = [this] { revertDocument(); };
  runs.revertState = [this] { return revertState(); };
  for (const CommandDef& fileCommand : fileDocumentCommands(runs)) {
    m_registry->add(fileCommand);
  }
  const auto def = [](const char* id, const QString& name, const char* icon, const QString& tooltip,
                      std::function<void()> run) {
    CommandDef d;
    d.id = QString::fromLatin1(id);
    d.name = name;
    d.icon = QString::fromLatin1(icon);
    d.tooltip = tooltip;
    d.kind = CommandDef::Kind::Action;
    d.mode = CommandDef::Mode::Model;
    d.run = std::move(run);
    return d;
  };
  // Register before createActions(), so the menu and command search share
  // the same live shortcut action in every document window (mitcad#1172).
  CommandDef newWindow = def("window.new", tr("New Window"), "new-design", tr("Opens another document window"),
                             [this] { if (m_windowManager != nullptr) m_windowManager->newWindow(this); });
  newWindow.shortcut = QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_N);
  newWindow.mode = CommandDef::Mode::Any;
  newWindow.duringCommands = true;
  m_registry->add(newWindow);
  // Open Designs…, Next and Previous Design, Next and Previous Tab
  // (mitcad#4515, files/MainWindowDesignSwitch.cpp).
  registerDesignSwitchCommands();
  CommandDef mesh = def("insert.mesh", tr("Insert Mesh"), "insert-mesh",
                        tr("Brings an STL or OBJ mesh in as a mesh body"), [this] { insertMesh(); });
  mesh.keywords = {QStringLiteral("stl"), QStringLiteral("obj"), QStringLiteral("mesh")};
  m_registry->add(mesh);
  CommandDef dxf = def("insert.dxf", tr("Insert DXF"), "insert-dxf",
                       tr("Brings a DXF drawing into a new sketch on a plane"), [this] { insertDxf(); });
  dxf.keywords = {QStringLiteral("dxf"), QStringLiteral("drawing"), QStringLiteral("2d")};
  m_registry->add(dxf);
  CommandDef dxfSketch = dxf;
  dxfSketch.id = QStringLiteral("sketch.insert_dxf");
  dxfSketch.tooltip = tr("Brings a DXF drawing into the sketch");
  dxfSketch.mode = CommandDef::Mode::Sketch;
  m_registry->add(dxfSketch);
  // SVG drawings (mitcad#473).
  CommandDef svg = def("insert.svg", tr("Insert SVG"), "insert-svg",
                       tr("Brings an SVG drawing into a new sketch on a plane"),
                       [this] { insertSvg(); });
  svg.keywords = {QStringLiteral("svg"), QStringLiteral("logo"), QStringLiteral("icon"), QStringLiteral("vector"),
                  QStringLiteral("drawing")};
  m_registry->add(svg);
  CommandDef svgSketch = svg;
  svgSketch.id = QStringLiteral("sketch.insert_svg");
  svgSketch.tooltip = tr("Brings an SVG drawing into the sketch");
  svgSketch.mode = CommandDef::Mode::Sketch;
  m_registry->add(svgSketch);
  // The panel both open once the file is chosen (mitcad#5709,
  // files/MainWindowSvgPlace.cpp).
  m_registry->add(svgPlacementCommand());
  // Point files and airfoils (mitcad#2232).
  CommandDef pointsDef = def("insert.points", tr("Insert Points"), "insert-points",
                             tr("Brings x y coordinates of a file into a new sketch as a spline or points"),
                             [this] { insertPoints(); });
  pointsDef.keywords = {QStringLiteral("points"), QStringLiteral("csv"), QStringLiteral("dat"),
                        QStringLiteral("coordinates"), QStringLiteral("airfoil"), QStringLiteral("spline")};
  m_registry->add(pointsDef);
  CommandDef pointsSketch = pointsDef;
  pointsSketch.id = QStringLiteral("sketch.insert_points");
  pointsSketch.tooltip = tr("Brings x y coordinates of a file into the sketch as a spline or points");
  pointsSketch.mode = CommandDef::Mode::Sketch;
  m_registry->add(pointsSketch);
  // Circuit boards from .kicad_pcb files (mitcad#2648, MainWindowBoard.cpp).
  registerBoardCommand();
  // Insert Sheet Parts… and its panel (mitcad#5795,
  // files/MainWindowSheetParts.cpp).
  registerSheetPartsCommands();
  CommandDef component = def("insert.component", tr("Insert Component"), "insert-component",
                             tr("Places another MitCad design here, linked or as a copy"),
                             [this] { insertComponent(); });
  // The ASSEMBLE menu's last section, with Insert from Library (mitcad#1778).
  component.keywords = {QStringLiteral("assembly"), QStringLiteral("external"), QStringLiteral("mitcad")};
  m_registry->add(component);
  CommandDef openDesign = def("insert.open_design", tr("From an Open Design…"), "insert-open-design",
                              tr("Inserts another open design from its saved file, linked or as a copy"),
                              [this] { insertOpenDesign(); });
  openDesign.keywords = {QStringLiteral("window"), QStringLiteral("tab"), QStringLiteral("assembly"),
                        QStringLiteral("component")};
  m_registry->add(openDesign);
  // Component from Web… (mitcad#1579, webbrowser/MainWindowComponentWeb.cpp).
  registerComponentWebCommand();
  CommandDef importDef = def("file.import", tr("Import…"), "import",
                             tr("Brings in STEP, IGES, STL, DXF and other CAD files, or opens them as designs"),
                             [this] { importFile(); });
  importDef.keywords = {QStringLiteral("step"),    QStringLiteral("iges"),  QStringLiteral("brep"),
                        QStringLiteral("f3d"),     QStringLiteral("f3z"),   QStringLiteral("freecad"),
                        QStringLiteral("fcstd"),   QStringLiteral("ipt"),   QStringLiteral("iam"),
                        QStringLiteral("ifc"),     QStringLiteral("ifczip"), QStringLiteral("rvt"),
                        QStringLiteral("rfa"),     QStringLiteral("solidcraft"), QStringLiteral("sc"),
                        QStringLiteral("dwg"),     QStringLiteral("3dm"),   QStringLiteral("open"),
                        QStringLiteral("gltf"),    QStringLiteral("glb"),   QStringLiteral("serp"),
                        QStringLiteral("kicad_pcb")};
  m_registry->add(importDef);
  CommandDef exportDef = def("file.export", tr("Export…"), "export",
                             tr("Bodies to STEP, IGES, STL, OBJ or BRep; a sketch to DXF"),
                             [this] { exportFile(); });
  exportDef.mode = CommandDef::Mode::Any;
  exportDef.keywords = {QStringLiteral("step"), QStringLiteral("stl"), QStringLiteral("dxf"),
                        QStringLiteral("save as"), QStringLiteral("3mf"), QStringLiteral("usdz"),
                        QStringLiteral("augmented reality"), QStringLiteral("gltf"), QStringLiteral("glb")};
  m_registry->add(exportDef);
  // Drawings with views, dimensions and a hole table (mitcad#471,
  // MainWindowDrawing.cpp).
  CommandDef drawingDef = def("file.export_drawing", tr("Export Drawing…"), "export",
                              tr("The bodies as a drawing with views, sizes and a hole table: PDF, SVG, DXF or DWG"),
                              [this] { exportDrawing(); });
  drawingDef.mode = CommandDef::Mode::Any;
  drawingDef.keywords = {QStringLiteral("drawing"), QStringLiteral("pdf"), QStringLiteral("svg"),
                         QStringLiteral("dxf"), QStringLiteral("dwg"), QStringLiteral("print"),
                         QStringLiteral("blueprint")};
  m_registry->add(drawingDef);
  // Print… (mitcad#1089, printing/MainWindowPaperPrint.cpp): the drawing,
  // the BUILD lists or the open sketch on paper.
  m_registry->add(paperPrintCommand());
  // Drawing Book… (mitcad#2448, printing/MainWindowDrawingBook.cpp): drawings
  // of the design and of its linked designs printed as one job.
  m_registry->add(drawingBookCommand());
  // A drawing kept in the design (mitcad#707, drawings/MainWindowDrawings.cpp):
  // in the root's Drawings folder, opened at once; with bodies or
  // occurrences selected, a drawing of them (mitcad#2399).
  CommandDef createDrawingDef = def("file.create_drawing", tr("Create Drawing…"), "drawing",
                                    tr("Adds a drawing of the design or of the selection and opens its sheet"),
                                    [this] { createDrawingOf(QStringLiteral("C0"), true); });
  createDrawingDef.keywords = {QStringLiteral("drawing"), QStringLiteral("sheet"), QStringLiteral("blueprint"),
                               QStringLiteral("2d"), QStringLiteral("views")};
  m_registry->add(createDrawingDef);
  registerDrawingCommands();
  // Send to Slicer (mitcad#13, mitcad#234, MainWindowPrint.cpp; once 3D
  // Print): a panel in the Make tab's 3D Print group (mitcad#1049).
  m_registry->add(print3dCommand());
  // The Printers and the Processes managers (mitcad#655, mitcad#1135):
  // next to Send to Slicer.
  m_registry->add(printersCommand());
  m_registry->add(processesCommand());
  // Plates… (mitcad#1050, MainWindowPlates.cpp): last in the 3D Print
  // group.
  m_registry->add(platesCommand());
  // Print Appearance (mitcad#6169, MainWindowPrintAppearance.cpp).
  m_registry->add(printAppearanceCommand());
  CommandDef recover = def("file.recover", tr("Recover Designs…"), "recover",
                           tr("Restores changes that were not saved when MitCad last ended without closing"),
                           [this] { recoverDocuments(false); });
  recover.mode = CommandDef::Mode::Any;
  recover.keywords = {QStringLiteral("autosave"), QStringLiteral("crash"), QStringLiteral("restore"),
                      QStringLiteral("unsaved"), QStringLiteral("backup")};
  m_registry->add(recover);
  // The design's summary (the root's property set Summary) and statistics
  // (mitcad#1088, browser/DesignPropertiesDialog.cpp): in the File menu and
  // the command search; a quick-access group may show it by its id.
  CommandDef designProperties =
      def("file.design_properties", tr("Design Properties…"), "design-properties",
          tr("Edits the design's summary and shows when and by whom it was saved"),
          [this] { m_controller->openDesignProperties(); });
  // Its statistics read in any window and mode (mitcad#1149): read-only,
  // during a command or a sketch the summary shows without editing.
  designProperties.mode = CommandDef::Mode::Any;
  designProperties.duringCommands = true;
  designProperties.keywords = {QStringLiteral("summary"),    QStringLiteral("title"),
                               QStringLiteral("author"),     QStringLiteral("subject"),
                               QStringLiteral("keywords"),   QStringLiteral("comments"),
                               QStringLiteral("metadata"),   QStringLiteral("statistics"),
                               QStringLiteral("created"),    QStringLiteral("last saved"),
                               QStringLiteral("title block"), QStringLiteral("file properties"),
                               QStringLiteral("document properties")};
  designProperties.enabled = [this] { return m_controller != nullptr; };
  m_registry->add(designProperties);
  // Optimize Design… (mitcad#5143, browser/OptimizeDesignDialog.cpp): the
  // design's unused resources with their sizes, the checked ones removed as
  // one undo step; beside Design Properties in Manage › Design and the File
  // menu.
  CommandDef optimizeDesign =
      def("file.optimize_design", tr("Optimize Design…"), "optimize-design",
          tr("Lists what nothing in the design uses, with sizes, to remove it"),
          [this] { m_controller->openOptimizeDesign(); });
  optimizeDesign.keywords = {QStringLiteral("unused"),       QStringLiteral("purge"),
                             QStringLiteral("clean up"),     QStringLiteral("file size"),
                             QStringLiteral("smaller file"), QStringLiteral("textures"),
                             QStringLiteral("materials"),    QStringLiteral("appearances")};
  optimizeDesign.enabled = [this] { return m_controller != nullptr && !windowReadOnly(); };
  m_registry->add(optimizeDesign);
  // Manage › Design and Manage › Rules (mitcad#1982). Recompute All: every
  // feature evaluated again from the start, without the cached results
  // (`recompute` with `all`), as a job with its progress and Cancel; what
  // it measured anew is one undo step, a failed feature said in words as
  // after every command (reportRecompute).
  CommandDef recomputeAll =
      def("manage.recompute_all", tr("Recompute All"), "recompute-all",
          tr("Computes every feature of the design again from the start"), [this] {
            QJsonObject result;
            // Its summary in the message band and the history as well
            // (mitcad#2864, reportRecompute); not left for a later command
            // when the run was refused before its report.
            m_recomputeSummaryWanted = true;
            const bool ran = runCommand({{QStringLiteral("cmd"), QStringLiteral("recompute")},
                                         {QStringLiteral("all"), true}},
                                        &result);
            m_recomputeSummaryWanted = false;
            refreshScene();
            if (ran) {
              qInfo().noquote() << QStringLiteral("Recompute All: %1 features, %2")
                                       .arg(result.value(QStringLiteral("recomputed")).toInt())
                                       .arg(result.value(QStringLiteral("changed")).toBool()
                                                ? QStringLiteral("one undo step")
                                                : QStringLiteral("no undo step"));
            }
          });
  recomputeAll.keywords = {QStringLiteral("rebuild"), QStringLiteral("regenerate"), QStringLiteral("update"),
                           QStringLiteral("refresh"), QStringLiteral("compute")};
  recomputeAll.enabled = [this] { return m_controller != nullptr && !windowReadOnly(); };
  m_registry->add(recomputeAll);
  // Units…: the design's length unit, as the browser's Units row offers it
  // (Change Active Units).
  CommandDef units = def("manage.units", tr("Units…"), "units", tr("Sets the design's length unit"),
                         [this] { m_controller->changeUnits(); });
  units.keywords = {QStringLiteral("change active units"), QStringLiteral("length unit"),
                    QStringLiteral("millimeters"), QStringLiteral("inches"), QStringLiteral("metric"),
                    QStringLiteral("imperial")};
  units.enabled = [this] { return m_controller != nullptr; };
  m_registry->add(units);
  // Export on Save… (mitcad#7241), as the Browser's row opens it.
  CommandDef exportOnSave = def("manage.export_on_save", tr("Export on Save…"), "export-on-save",
                                tr("Chooses the STEP, STL and 3MF files each save of the design writes"),
                                [this] { editExportOnSave(); });
  exportOnSave.keywords = {QStringLiteral("step"), QStringLiteral("stl"), QStringLiteral("3mf"),
                           QStringLiteral("automatic export"), QStringLiteral("auto export")};
  exportOnSave.enabled = [this] { return m_controller != nullptr && !windowReadOnly(); };
  m_registry->add(exportOnSave);
  // Plastic Rules: Plastic Feature opened on its Plastic Rule type.
  CommandDef plasticRules =
      def("manage.plastic_rules", tr("Plastic Rules"), "plastic-rules",
          tr("Adds a plastic rule: the wall, draft and clearance plastic features use"), [this] {
            startCommand(QStringLiteral("solid.plastic"), Selection(), nullptr);
            if (chooseInCommand(QStringLiteral("solid.plastic"), QStringLiteral("type"),
                                QStringLiteral("plastic_rule"))) {
              qInfo().noquote() << QStringLiteral("Plastic Rules: Plastic Feature on its Plastic Rule type");
            }
          });
  plasticRules.keywords = {QStringLiteral("plastic rule"), QStringLiteral("molded"), QStringLiteral("wall thickness"),
                           QStringLiteral("draft"), QStringLiteral("clearance")};
  plasticRules.enabled = [this] {
    const CommandDef* plastic = m_registry->find(QStringLiteral("solid.plastic"));
    return plastic != nullptr && isAvailable(*plastic);
  };
  m_registry->add(plasticRules);
}

void MainWindow::prepareFileMenuActions() {
  // mitcad#175: the document commands, saving and versions, the Project
  // submenu, import and export, Print (mitcad#1089), recovery, Exit; where
  // each is, is the command layout's File menu (mitcad#1951). Their texts
  // with the menu's underlined letters, set here on the shared actions.
  // The File menu of mitcad#2628: New Project… beside New Design (J now
  // that Save to Project left the menu), the Project and Share submenus'
  // entries (Close Project, Publish Design…); the commands that left the
  // menu keep their texts for the command search and the other menus.
  // Revert (mitcad#6256) has no underlined letter: each of its letters is
  // another entry's.
  const std::pair<const char*, QString> texts[] = {
      {"file.new_with_preset", tr("&New Design…")},
      {"file.new_project", tr("New Pro&ject…")},
      {"file.open", tr("&Open…")},
      {"file.open_from_project", tr("Open &from Project…")},
      {"file.open_read_only", tr("Open Rea&d-Only…")},
      {"file.close", tr("&Close")},
      {"file.save", tr("&Save")},
      {"file.save_as", tr("Save &As…")},
      {"file.save_to_project", tr("Save to Pro&ject…")},
      {"file.save_version", tr("Save &with Description…")},
      {"file.version_history", tr("Version &History…")},
      {"file.design_properties", tr("Design Proper&ties…")},
      // AI assistant content (mitcad#5776).
      {"file.design_instructions", tr("Design Instr&uctions…")},
      {"file.review_ai_content", tr("Re&view AI Assistant Content…")},
      {"file.optimize_design", tr("Optimi&ze Design…")},
      {"file.open_project", tr("&Open Project…")},
      {"file.open_remote", tr("Open from &Git…")},
      {"file.sync", tr("&Sync")},
      {"file.check_remote", tr("&Check for Newer Versions")},
      {"file.remote_browser", tr("Open in &Browser")},
      {"file.project_settings", tr("Project Se&ttings…")},
      {"file.close_project", tr("&Close Project")},
      {"file.export_drawing_pack", tr("&Export Drawing Pack…")},
      {"cloud.publish_design", tr("&Publish Design to MitCad Cloud…")},
      {"file.web_viewer", tr("&Web Viewer…")},
      {"file.update_web_viewer", tr("&Update Web Viewer")},
      {"file.import", tr("&Import…")},
      {"file.export", tr("&Export…")},
      {"file.export_script", tr("Export Ti&meline as Script…")},
      {"file.create_drawing", tr("Create Dra&wing…")},
      {"file.export_drawing", tr("Export &Drawing…")},
      {"file.print", tr("Prin&t…")},
      {"file.drawing_book", tr("Drawing &Book…")},
      {"file.recover", tr("Recover Desi&gns…")},
      {"file.exit", tr("E&xit")}};
  for (const auto& [id, text] : texts) {
    if (QAction* action = m_registry->action(QString::fromLatin1(id))) {
      action->setText(text);
    }
  }
  // QuitRole: "Quit MitCad" (Cmd+Q) in the application menu on macOS.
  if (QAction* exit = m_registry->action(QStringLiteral("file.exit"))) {
    exit->setMenuRole(QAction::QuitRole);
  }
}

void MainWindow::addRecentMenu(QMenu* file) {
  // Open Recent (the layout's extra "recent"): the recent designs and
  // projects, Recover Designs… last (mitcad#2628).
  m_recentMenu = file->addMenu(tr("Open &Recent"));
  m_recentMenu->setObjectName(QStringLiteral("fileOpenRecentMenu"));
  connect(m_recentMenu, &QMenu::aboutToShow, this, &MainWindow::updateRecentMenu);
  updateRecentMenu();
}

void MainWindow::logFileMenu(QMenu* file) {
  // For the UI tests: the entries as the menu opens.
  connect(file, &QMenu::aboutToShow, this, [this, file] {
    qDebug().noquote() << QStringLiteral("File menu: %1").arg(menuEntries(file, m_recentMenu));
  });
}

void MainWindow::addRecentFile(const QString& path) {
  // A Community publication's design in the cache is not one of the user's
  // (mitcad#2978): the Start page's Community opens it again.
  if (communityReadOnly() && QFileInfo(path) == QFileInfo(m_communityOpen.path)) {
    return;
  }
  // First in the list, with when it was opened or saved (the Start tab's
  // cards, mitcad#1258).
  recent::noteOpened(path);
}

void MainWindow::updateRecentMenu() {
  if (m_recentMenu == nullptr) {
    return;
  }
  m_recentMenu->clear();
  // The designs (newest first), each with the project it is in, then the
  // projects MitCad knows (newest first), each with its kind's icon and its
  // place in the tooltip (mitcad#2628, files/RecentEntries.hpp).
  const QStringList files = QSettings().value(kRecentKey).toStringList();
  QList<RecentEntry> designs;
  QStringList names;
  for (const QString& path : files) {
    const QString label = recentLabel(path);
    designs << recent::designEntry(path, label);
    names << QString(label).replace(QChar(0x2014), QLatin1Char('-'));
  }
  QList<RecentProject> projects;
  for (const QString& root : ProjectsSettings::load().known) {
    if (projects.size() >= recent::kRecentProjectCount) {
      break;
    }
    if (!QFileInfo(root).isDir()) {
      continue;
    }
    const ProjectState state = projectOfInspection(inspectFolder(root));
    if (!state.isProject() || !sameFolderPath(state.root, root)) {
      continue;
    }
    RecentProject project;
    project.root = state.root;
    project.name = QFileInfo(state.root).fileName();
    project.kind = state.kind == ProjectState::Kind::Cloud         ? RecentKind::Git
                   : state.kind == ProjectState::Kind::MitCadCloud ? RecentKind::MitCadCloud
                                                                   : RecentKind::Local;
    projects << project;
  }
  const QList<RecentEntry> entries = recent::entries(designs, projects);
  int number = 0;
  bool projectsStarted = false;
  for (const RecentEntry& entry : entries) {
    const bool design = entry.kind == RecentKind::Design;
    if (!design && !projectsStarted) {
      projectsStarted = true;
      if (number > 0) {
        m_recentMenu->addSeparator();
      }
    }
    const QString path = entry.path;
    QAction* action =
        design ? m_recentMenu->addAction(QStringLiteral("&%1 %2").arg(++number).arg(entry.label), this,
                                         [this, path] { openPath(path); })
               : m_recentMenu->addAction(entry.label, this, [this, path] { openProjectFolder(path, true); });
    action->setMenuRole(QAction::NoRole); // a file name is no About or Settings
    action->setIcon(themeIcon(recent::kindIcon(entry.kind)));
    action->setToolTip(entry.tooltip);
    action->setStatusTip(entry.tooltip);
  }
  if (entries.isEmpty()) {
    m_recentMenu->addAction(tr("No recent files"))->setEnabled(false);
  }
  m_recentMenu->setToolTipsVisible(true);
  if (!files.isEmpty()) {
    m_recentMenu->addSeparator();
    m_recentMenu->addAction(tr("Clear Recent Files"), this, [this] {
      recent::clearRecent(); // the pinned designs stay on the Start tab
      if (startPageShown()) {
        m_startPage->refresh();
      }
    });
  }
  // Recover Designs… last.
  if (QAction* recover = m_registry->action(QStringLiteral("file.recover"))) {
    m_recentMenu->addSeparator();
    m_recentMenu->addAction(recover);
  }
  if (m_recentMenu->isVisible() || !names.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Recent files: %1").arg(logname::design(names).join(QStringLiteral(" | ")));
  }
  if (m_recentMenu->isVisible() || !entries.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Open Recent: %1 | Recover Designs").arg(recent::logLine(entries));
  }
}

// ---------------------------------------------------------------------------
// Opening

bool MainWindow::openFile(const QString& path, QString& error) {
  // Busy until the design or import is shown (mitcad#5211): every way a
  // file opens comes here (the Projects panel, a file given to MitCad, a
  // link); joined to the guard of Open… or the window manager's open.
  const WaitCursor busy(QStringLiteral("open %1").arg(QFileInfo(path).fileName()), WaitCursor::Nesting::Join);
  const QFileInfo info(path);
  const FileKind kind = fileKind(path);
  if (kind != FileKind::Design && !info.isFile()) {
    error = tr("The file does not exist.");
    return false;
  }
  // A .sc file of another program is refused before the import starts.
  if (kind == FileKind::Solidcraft) {
    if (const QString refused = solidcraftRefusal(path); !refused.isEmpty()) {
      error = refused;
      return false;
    }
  }
  switch (kind) {
  case FileKind::Design:
    // Not while a window edits it in place without a tab, and changes made
    // to it in place and kept after a lock handover settled first
    // (mitcad#2527).
    if (!settleInPlaceForOpen(path, error)) {
      return false;
    }
    return loadDesign(path, error);
  case FileKind::F3d:
  case FileKind::FreeCad:
  case FileKind::Ipt:
  case FileKind::Ifc:
  case FileKind::Rvt:
  case FileKind::Solidcraft:
  case FileKind::Dwg:
  case FileKind::ThreeDm:
  case FileKind::Sldprt:
  case FileKind::Xt:
  case FileKind::Par:
    // After the window shows: the import has a progress dialog. (Opened by
    // openPath, it asks its choices, mitcad#507.)
    afterEventWhenIdle(*this, this,
                       [this, path, ask = m_askImportChoices] { startF3dImport(path, QJsonObject(), ask); });
    return true;
  case FileKind::Cad:
  case FileKind::Mesh:
  case FileKind::Gltf:
  case FileKind::Drawing:
  // A circuit board: a new design holding it linked (mitcad#2648).
  case FileKind::Board: {
    if (!startImportedDocument(path, error)) {
      return false;
    }
    addRecentFile(path);
    return true;
  }
  case FileKind::None:
    break;
  }
  error = tr("MitCad cannot open %1 files.").arg(info.suffix());
  return false;
}

void MainWindow::openPath(const QString& path) {
  if (deferForNativeCommand([this, path] { openPath(path); })) {
    return;
  }
  // Replacing this design asks about its changes first (as in openDocument).
  const bool replacing = m_windowManager == nullptr || GeneralSettings::load().openInCurrentWindow;
  if (replacing && !maybeSaveBeforeOpen()) {
    return;
  }
  // As a file chosen in Open…: a failure said (an empty error: cancelled),
  // a model error on the way too (mitcad#4335).
  openChosenFile(path, replacing, false);
}

// ---------------------------------------------------------------------------
// The drafting command line's external references (mitcad#5215)

void MainWindow::connectDraftReferences() {
  // Open Reference: after the command line's response is handled.
  connect(m_drawingWorkspace, &drawings::DrawingWorkspace::openReferenceRequested, this, [this](const QString& file) {
    afterEventWhenReadable(*this, this, [this, file] { openReferenceFile(file); });
  });
  m_drawingWorkspace->setUnsavedDrawingFiles([this] { return unsavedDrawingFiles(); });
}

QStringList MainWindow::unsavedDrawingFiles() const {
  QStringList files;
  if (m_windowManager == nullptr) {
    return files;
  }
  for (MainWindow* window : m_windowManager->windows()) {
    if (window == nullptr || !window->isModified()) {
      continue;
    }
    // The drawing file a tab was opened from, or saved to.
    for (const QString& path : {window->m_filePath, window->m_importedFrom}) {
      const QString suffix = QFileInfo(path).suffix().toLower();
      if (!path.isEmpty() && (suffix == QStringLiteral("dxf") || suffix == QStringLiteral("dwg"))) {
        files << QFileInfo(path).absoluteFilePath();
      }
    }
  }
  return files;
}

void MainWindow::openReferenceFile(const QString& file) {
  const QFileInfo info(file);
  const QString absolute = info.absoluteFilePath();
  qInfo().noquote() << QStringLiteral("Open Reference: %1").arg(QDir::toNativeSeparators(absolute));
  if (m_windowManager == nullptr) {
    showError(tr("%1 cannot be opened in a tab of its own here.").arg(info.fileName()));
    return;
  }
  // A tab opened from the drawing file already comes forward, as a design
  // open already does.
  const QString key = info.canonicalFilePath();
  for (MainWindow* window : m_windowManager->windows()) {
    if (window != nullptr && !window->m_importedFrom.isEmpty() && !key.isEmpty() &&
        QFileInfo(window->m_importedFrom).canonicalFilePath() == key) {
      qInfo().noquote() << QStringLiteral("Open Reference: brought %1 forward").arg(logname::file(info.fileName()));
      m_windowManager->present(window);
      return;
    }
  }
  QString error;
  MainWindow* opened = m_windowManager->openFileBeside(this, absolute, error);
  if (opened == nullptr && !error.isEmpty()) {
    showError(tr("Could not open %1:\n%2").arg(info.fileName(), error));
  }
}

void MainWindow::openExternalFile(const QString& path) {
  if (deferForNativeCommand([this, path] { openExternalFile(path); })) {
    return;
  }
  if (usesNativeUi()) {
    present();
  } else {
    // The top-level window: a document frame's while this main window is
    // one of its pages (mitcad#1172).
    QWidget* top = window();
    if (top->isMinimized()) {
      top->showNormal();
    }
    top->raise();
    activateWindow();
  }
  if (fileKind(path) == FileKind::None) {
    const QString message = tr("MitCad cannot open %1 files.").arg(QFileInfo(path).suffix());
    qWarning().noquote() << QStringLiteral("Could not open %1: %2").arg(logname::file(path), logname::text(message));
    sheetWarning(this, tr("MitCad"), message);
    return;
  }
  openPath(path);
}

bool MainWindow::startImportedDocument(const QString& path, QString& error) {
  const QString name = QFileInfo(path).fileName();
  const QString file = QFileInfo(path).absoluteFilePath();
  const FileKind kind = fileKind(path);
  // With MITCAD_LOG_TIMING, when the open starts on the clock UI tests
  // read (mitcad#4966): the open of a file passed at the start is timed
  // from here, not from the application's own start.
  if (timingLogged()) {
    qDebug().noquote() << QStringLiteral("Open of %1 started at %2 ms since the epoch")
                              .arg(logname::file(name))
                              .arg(QDateTime::currentMSecsSinceEpoch());
    // And how long the window's thread had waited for a processor by
    // then (mitcad#5495): a test's goal takes off what a loaded machine
    // gave to other work meanwhile.
    if (const double waited = processorWaitMs(); waited >= 0.0) {
      qDebug().noquote() << QStringLiteral("Open of %1 started: the UI thread had waited %2 ms for a processor")
                                .arg(logname::file(name))
                                .arg(qRound64(waited));
    }
  }
  // A STEP assembly's choice, asked when the user opens it (mitcad#1274).
  QString structure;
  bool repeatedParts = false;
  // The annotations of a STEP AP242 file (mitcad#7236): in unless the
  // user leaves them out.
  bool annotations = true;
  if (kind == FileKind::Cad && m_askImportChoices) {
    bool annotated = false;
    const std::optional<QString> chosen = askImportStructure(path, &repeatedParts, nullptr, &annotated);
    if (!chosen) {
      error.clear();
      return false;
    }
    structure = *chosen;
    if (annotated) {
      const std::optional<bool> include = askStepAnnotations(this, path);
      if (!include) {
        error.clear();
        return false;
      }
      annotations = *include;
    }
  }
  // A circuit board's choices (mitcad#2648), asked when the user opens it.
  BoardChoice board = savedBoardChoice();
  if (kind == FileKind::Board && m_askImportChoices) {
    const std::optional<BoardChoice> chosen = askBoardInsert(this, path);
    if (!chosen) {
      error.clear();
      return false;
    }
    board = *chosen;
  }
  QJsonObject result;
  QString sketch;
  // A damaged DXF file read with Recover (mitcad#5229): asked for by the
  // offer after it was refused, or by Recover on the command line.
  const bool recover = kind == FileKind::Drawing && !isSvgDrawing(file) && drawings::takeDraftRecover(file);
  // Import into a document owned by the opening job. The active model,
  // its history, edit lock and recovery stay until the whole import works.
  const DocumentMaker read = [&](ModelJob& job) {
    job.setStage(recover ? tr("Recovering %1").arg(name) : tr("Importing %1").arg(name));
    rust::Box<Document> document = new_document();
    const AttachedJob attached(*document, job);
    const auto run = [&](const QJsonObject& command) {
      if (job.control().is_cancelled()) { throw ComputationCancelled(); }
      const QJsonObject answer = parseObject(document->command(rustStr(compactJson(command))));
      if (job.control().is_cancelled()) { throw ComputationCancelled(); }
      const QJsonValue failure = answer.value(QStringLiteral("error"));
      if (!failure.isUndefined() && !failure.isNull()) {
        throw std::runtime_error(failure.toString(tr("The imported geometry could not be computed.")).toStdString());
      }
      return answer;
    };
    if (kind == FileKind::Drawing && !isSvgDrawing(file)) {
      // A DXF file opened is a design with one drawing whose model space
      // holds its 2D content (mitcad#4736); Insert still brings one into a
      // sketch.
      QJsonObject command = cmd("drafting_import_dxf", {{QStringLiteral("path"), file}});
      if (recover) {
        command.insert(QStringLiteral("recover"), true);
      }
      result = run(command);
    } else if (kind == FileKind::Drawing) {
      const QJsonObject created = run(cmd("sketch.create", {{QStringLiteral("plane"), QStringLiteral("xy")}}));
      sketch = created.value(QStringLiteral("uid")).toString();
      result = run(cmd("sketch.import_svg", {{QStringLiteral("sketch"), sketch}, {QStringLiteral("path"), file}}));
      run(cmd("merge_undo", {{QStringLiteral("depth"), 0},
                              {QStringLiteral("label"), tr("Insert %1").arg(name)}}));
    } else if (kind == FileKind::Board) {
      // Linked by its absolute path: the new design is not saved yet.
      result = run(boardCommand(file, board, QString()));
    } else {
      QJsonObject command = cmd("import_file", {{QStringLiteral("path"), file}});
      if (kind == FileKind::Mesh) {
        command.insert(QStringLiteral("unit_mm"), 1.0);
      }
      if (!structure.isEmpty()) {
        command.insert(QStringLiteral("structure"), structure);
      }
      // Find Repeated Parts in the import's undo step (mitcad#1277).
      if (repeatedParts) {
        command.insert(QStringLiteral("repeated_parts"), true);
      }
      // A file opened is the design itself, not a component in it
      // (mitcad#1629; the new document is empty, so this is the default
      // too).
      command.insert(QStringLiteral("wrap"), false);
      command.insert(QStringLiteral("annotations"), annotations);
      result = run(command);
    }
    return document;
  };
  // With its root active (mitcad#426).
  m_openingImport = true;
  const bool installed = installDocument(name, QString(), read, error);
  m_openingImport = false;
  if (!installed) {
    return false;
  }
  m_documentName = QFileInfo(path).completeBaseName();
  // The file it came from, for Send Feedback (mitcad#4670).
  noteImportedFrom(path, result);
  updateWindowTitle();
  m_autosave->saveSoon();
  if (kind == FileKind::Drawing && !isSvgDrawing(file)) {
    // The drawing the DXF file became (mitcad#4736): what was read, what
    // is not read yet and the file's defects, for the UI tests.
    qInfo().noquote() << QStringLiteral("Opened %1 as the drawing %2: %3 entities read, %4 not read, %5 warnings")
                             .arg(logname::file(name), result.value(QStringLiteral("name")).toString())
                             .arg(result.value(QStringLiteral("entities")).toInt())
                             .arg(result.value(QStringLiteral("refused")).toInt())
                             .arg(result.value(QStringLiteral("warnings")).toArray().size());
    // Its external references, loaded from their files (mitcad#5192):
    // those not found said once, as a warning with their count.
    qInfo().noquote() << drawings::draftXrefOpenLog(logname::file(name), result);
    const QString xrefs = drawings::draftXrefOpenMessage(result);
    // A damaged file read with Recover (mitcad#5229): what was mended, in
    // words, before the references' warning.
    QStringList said;
    if (const QString recovered = noteDraftRecovered(name, result); !recovered.isEmpty()) {
      said << recovered;
    }
    // Its regions whose body MitCad cannot read (mitcad#5317): counted in
    // words, their handles in the log.
    if (const QString unread = unreadRegionsLog(logname::file(name), result); !unread.isEmpty()) {
      qInfo().noquote() << unread;
      said << mitcad::modelMessage(result.value(QStringLiteral("unread_regions"))
                                       .toObject()
                                       .value(QStringLiteral("note"))
                                       .toString()) +
                  QLatin1Char('.');
    }
    if (!xrefs.isEmpty()) {
      said << xrefs;
    }
    if (!said.isEmpty()) {
      showFileStatus(said.join(QLatin1Char(' ')), NoticeLevel::Warning, importMissingFiles(result, file));
    }
  } else if (kind == FileKind::Drawing) {
    const QJsonObject model = queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                           {QStringLiteral("uid"), sketch}});
    qInfo().noquote() << QStringLiteral("Inserted %1 into %2: %3 curves, %4 points, %5 texts, %6 profiles, "
                                        "%7 warnings")
                             .arg(logname::file(name), model.value(QStringLiteral("name")).toString())
                             .arg(result.value(QStringLiteral("curves")).toInt())
                             .arg(result.value(QStringLiteral("points")).toInt())
                             .arg(result.value(QStringLiteral("text_count")).toInt())
                             .arg(model.value(QStringLiteral("regions")).toArray().size())
                             .arg(result.value(QStringLiteral("warnings")).toArray().size());
    // With MITCAD_LOG_TIMING, when the open ended on the same clock as its
    // start above (mitcad#5257): UI tests time the open to here, not to
    // when their own waits for the window let them look.
    if (timingLogged()) {
      qDebug().noquote() << QStringLiteral("Open of %1 ended at %2 ms since the epoch")
                                .arg(logname::file(name))
                                .arg(QDateTime::currentMSecsSinceEpoch());
      if (const double waited = processorWaitMs(); waited >= 0.0) {
        qDebug().noquote() << QStringLiteral("Open of %1 ended: the UI thread had waited %2 ms for a processor")
                                  .arg(logname::file(name))
                                  .arg(qRound64(waited));
      }
    }
    showHint(insertedSketchHint(*m_registry, name));
  } else if (kind == FileKind::Board) {
    logBoardInserted(name, result);
    showHint(boardInsertedHint(name, result));
  } else {
    qInfo().noquote() << importedLine(logname::file(name), result);
    showImported(*this, name, result);
    // What of its annotations came in otherwise, or not (mitcad#7236).
    if (m_askImportChoices) {
      showAnnotationReport(this, name, result);
    }
  }
  return true;
}

void MainWindow::closeDocument() {
  // Another design open: this one's window or tab closes. The last design
  // closes to the Start page or quits MitCad, as Preferences › General
  // says (WindowManager::closeDesign, mitcad#2142).
  if (m_windowManager != nullptr && m_windowManager->windows().size() > 1) {
    m_windowManager->closeDesign(this);
    return;
  }
  if (deferForNativeCommand([this] { closeDocument(); })) {
    return;
  }
#ifdef Q_OS_MACOS
  // The native menu receives Cmd+W even while a non-modal tool window is key.
  // window(): a design in a document frame (the shared Qt UI) is not a
  // window of its own; its frame is.
  if (QWidget* active = QApplication::activeWindow(); active != nullptr && active != window() && !active->isModal()) {
    active->close();
    return;
  }
#endif
  if (m_windowManager != nullptr) {
    m_windowManager->closeDesign(this);
    return;
  }
  // Without a window manager the window keeps an empty untitled design.
  if (!maybeSave()) {
    return;
  }
  if (!installEmptyDocument(QString())) {
    return;
  }
  qInfo() << "Document closed";
  showSketchHint(tr("Create a sketch to start modeling. S searches for commands."));
}

namespace {

// Whether a drag carries a local file MitCad opens or imports.
bool carriesFiles(const QMimeData* data) {
  const QList<QUrl> urls = data != nullptr ? data->urls() : QList<QUrl>();
  return std::any_of(urls.begin(), urls.end(), [](const QUrl& url) {
    return url.isLocalFile() && fileKind(url.toLocalFile()) != FileKind::None;
  });
}

} // namespace

void MainWindow::dragEnterEvent(QDragEnterEvent* event) {
  if (carriesFiles(event->mimeData())) {
    event->acceptProposedAction();
  }
}

void MainWindow::dragMoveEvent(QDragMoveEvent* event) {
  // Accepted here rather than left to the enter's state (mitcad#2289): a
  // move event made without the system's drag (the UI tests' drops, the
  // TestDriver's drop-files-on-widget) starts ignored, and QWidget's own
  // dragMoveEvent accepts nothing, so the drop on the 3D view was refused.
  if (carriesFiles(event->mimeData())) {
    event->acceptProposedAction();
  }
}

void MainWindow::dropEvent(QDropEvent* event) {
  QStringList paths;
  for (const QUrl& url : event->mimeData()->urls()) {
    if (url.isLocalFile() && fileKind(url.toLocalFile()) != FileKind::None) {
      paths << url.toLocalFile();
    }
  }
  if (paths.isEmpty()) {
    return;
  }
  event->acceptProposedAction();
  qDebug().noquote() << QStringLiteral("Dropped %1").arg(paths.join(QStringLiteral(", ")));
  // Over the 3D view (mitcad#1894): where, in its pixels.
  std::optional<QPointF> onView;
  if (m_viewer != nullptr && m_viewer->isVisible() && !startPageShown()) {
    const QPointF at = m_viewer->mapFromGlobal(mapToGlobal(event->position()));
    if (QRectF(m_viewer->rect()).contains(at)) {
      onView = at;
    }
  }
  openDropped(paths, onView);
}

void MainWindow::openDropped(const QStringList& paths, std::optional<QPointF> onView) {
  // Later, so that the drag ends first; a design opens, the rest come in
  // (from the Start page too, mitcad#1258, which the import leaves).
  // While a command is open they come in by its kind (mitcad#2281,
  // arriveDropped): at once beside an inspection, else when it closes.
  std::optional<ViewDrop> drop;
  // Only design files of other formats go in at the drop's place
  // (openDroppedNow); for them the place is worked out now, before the
  // camera can move, or at the job's end while a job computes the model
  // (mitcad#2527).
  const bool placed = onView && std::any_of(paths.cbegin(), paths.cend(), [](const QString& path) {
                        return importsAsComponent(fileKind(path));
                      });
  if (onView) {
    drop = ViewDrop{*onView, std::nullopt};
    if (placed && !modelBusy()) {
      placeViewDrop(*drop);
    }
  }
  afterEventWhenIdle(*this, this, [this, paths, drop, placed]() mutable {
    if (placed) {
      placeViewDrop(*drop);
    }
    arriveDropped(paths, drop);
  });
}

void MainWindow::placeViewDrop(ViewDrop& drop) {
  if (drop.at) {
    return;
  }
  drop.at = m_viewer != nullptr ? dropTransform(drop.pixel) : QJsonValue();
}

void MainWindow::openDroppedNow(const QStringList& paths, const std::optional<ViewDrop>& drop) {
  {
    // Design files of other formats dropped on the view of a design with
    // content come in as its components, without asking (mitcad#1894).
    QStringList designs;
    if (drop && m_mode == Mode::Idle) {
      for (const QString& path : paths) {
        if (importsAsComponent(fileKind(path)) && designHasContent(path)) {
          designs << path;
        }
      }
    }
    for (const QString& path : paths) {
      const FileKind kind = fileKind(path);
      if (designs.contains(path)) {
        continue;
      }
      if (kind == FileKind::Design) {
        openPath(path);
      } else if (importsAsComponent(kind) && m_mode == Mode::Idle) {
        // As before: a new document of its own.
        leaveStartPage();
        if (maybeSave()) {
          startF3dImport(path, QJsonObject(), true);
        }
      } else if (m_mode == Mode::Idle || kind == FileKind::Drawing) {
        leaveStartPage();
        importPath(path, true);
      }
    }
    if (!designs.isEmpty()) {
      // The first at the point of the face under the drop, its Z along the
      // face's normal; at the origin over empty space. Worked out at the
      // drop (openDropped places every drop of such a design).
      importDesignsIntoDesign(designs, false, drop->at.value_or(QJsonValue()));
    }
  }
}

QJsonValue MainWindow::dropTransform(const QPointF& onView) {
  // The view's point is the design's; the component goes into the active
  // component, placed in its coordinates.
  const std::optional<std::pair<gp_Pnt, gp_Dir>> hit = render::surfaceAt(*m_viewer, onView);
  if (!hit) {
    return QJsonValue();
  }
  gp_Trsf active;
  try {
    active = activePlacement(queryObject({{QStringLiteral("query"), QStringLiteral("components")}}));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Drop on the 3D view: the active component's placement not known: %1")
                                .arg(logname::text(errorText(e)));
  }
  return dropPlacement(hit->first, hit->second, active);
}

// ---------------------------------------------------------------------------
// A design of the Projects panel dragged onto the 3D view (mitcad#2428)

bool MainWindow::viewTakesProjectDesign(const QPoint& global) const {
  if (m_viewer == nullptr || !m_viewer->isVisible() || startPageShown()) {
    return false;
  }
  if (!QRectF(m_viewer->rect()).contains(QPointF(m_viewer->mapFromGlobal(global)))) {
    return false;
  }
  // Not where a card of the Floating layout (the Projects card itself, the
  // Browser, a command's panel; a window of its own or a widget over the
  // view) or a floating dock is over the view.
  const auto covers = [&global](const QWidget* over) {
    return over->isVisible() && !over->testAttribute(Qt::WA_TransparentForMouseEvents) &&
           QRect(over->mapToGlobal(QPoint(0, 0)), over->size()).contains(global);
  };
  const QList<GlassCard*> cards = findChildren<GlassCard*>();
  const QList<QDockWidget*> docks = findChildren<QDockWidget*>();
  return std::none_of(cards.cbegin(), cards.cend(), covers) &&
         std::none_of(docks.cbegin(), docks.cend(),
                      [&covers](const QDockWidget* dock) { return dock->isFloating() && covers(dock); });
}

void MainWindow::dropProjectDesigns(const QStringList& paths, const QPoint& global) {
  if (paths.isEmpty()) {
    return;
  }
  QStringList files;
  for (const QString& path : paths) {
    files << QFileInfo(path).fileName();
  }
  const QPointF at = m_viewer->mapFromGlobal(QPointF(global));
  qInfo().noquote() << QStringLiteral("Projects panel: %1 dropped on the 3D view at %2,%3")
                           .arg(logname::file(files).join(QStringLiteral(", ")))
                           .arg(qRound(at.x()))
                           .arg(qRound(at.y()));
  // Refused at once, whatever is open: waiting would not change it. The
  // check reads the document, so not while a job computes it (mitcad#2527):
  // then Insert Component checks when the design comes in. Of several
  // designs (mitcad#5418) only when none can go in: else Insert Component
  // skips those and says why.
  if (!modelBusy()) {
    QStringList refusals;
    for (const QString& path : paths) {
      const QString refusal = insertRefusal(path);
      if (!refusal.isEmpty()) {
        refusals << refusal;
      }
    }
    if (refusals.size() == paths.size()) {
      showStatus(refusals.join(QLatin1Char(' ')), NoticeLevel::Warning);
      return;
    }
  } else {
    sayDropWaitsForModel(paths);
  }
  Arrival arrival;
  arrival.paths = paths;
  arrival.drop = ViewDrop{at, std::nullopt};
  arrival.project = true;
  // Its place worked out now, before the camera can move; while a job
  // computes the model, at the job's end (mitcad#2527).
  if (!modelBusy()) {
    placeViewDrop(*arrival.drop);
  }
  // Later, so that the drag ends first (the panel still has the mouse).
  afterEventWhenIdle(*this, this, [this, arrival]() mutable {
    placeViewDrop(*arrival.drop);
    arriveProjectDesign(arrival);
  });
}

void MainWindow::insertDroppedDesigns(const QStringList& paths, const std::optional<ViewDrop>& drop) {
  if (paths.isEmpty()) {
    return;
  }
  leaveStartPage();
  // Worked out at the drop (dropProjectDesigns).
  const QJsonValue at = drop ? drop->at.value_or(QJsonValue()) : QJsonValue();
  const QString file = QFileInfo(paths.first()).fileName();
  if (at.isObject()) {
    const QJsonArray point = at.toObject().value(QStringLiteral("translation")).toArray();
    qInfo().noquote() << QStringLiteral("Projects panel: %1 goes in at the face under the drop, at %2, %3, %4 mm")
                             .arg(logname::file(file))
                             .arg(point.at(0).toDouble(), 0, 'f', 3)
                             .arg(point.at(1).toDouble(), 0, 'f', 3)
                             .arg(point.at(2).toDouble(), 0, 'f', 3);
  } else {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 goes in at the origin (no face under the drop)")
                             .arg(logname::file(file));
  }
  if (paths.size() == 1) {
    insertComponent(paths.first(), at);
    return;
  }
  // Several designs (mitcad#5418): as Insert from a Project inserts them,
  // the first at the drop, the others beside it.
  insertComponents(paths, at);
}

QJsonObject MainWindow::insertCheckRequest(const QString& path) const {
  const QFileInfo own(editedDesignFile());
  return {{QStringLiteral("query"), QStringLiteral("link_check")},
          {QStringLiteral("path"), QFileInfo(path).absoluteFilePath()},
          {QStringLiteral("base"), own.absolutePath()},
          {QStringLiteral("design"), own.absoluteFilePath()}};
}

QJsonObject MainWindow::insertLinkParts(const QString& path, const QString& stage, bool whole) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("link_parts")},
                      {QStringLiteral("path"), QFileInfo(path).absoluteFilePath()}};
  if (!m_filePath.isEmpty()) {
    request.insert(QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath());
  }
  if (!whole) {
    request.insert(QStringLiteral("rows_only"), true);
  }
  QElapsedTimer clock;
  clock.start();
  const QJsonObject tree = jobQuery(request, stage);
  // What came before the dialog (mitcad#6373).
  qInfo().noquote() << QStringLiteral("Insert Component read %1 in %2 ms, %3")
                           .arg(logname::file(QFileInfo(path).fileName()))
                           .arg(clock.elapsed())
                           .arg(tree.value(QStringLiteral("bodies")).isArray() ? QStringLiteral("evaluated")
                                                                               : QStringLiteral("not evaluated"));
  return tree;
}

QString MainWindow::insertRefusal(const QString& path) {
  if (m_filePath.isEmpty()) {
    return QString(); // a design never saved has no file to link back to
  }
  try {
    return insertRefusalOf(path, queryObject(insertCheckRequest(path)));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Insert Component: the links back not checked: %1")
                                .arg(logname::text(errorText(e)));
    return QString();
  }
}

QString MainWindow::insertRefusalOf(const QString& path, const QJsonObject& check) {
  const QString file = QFileInfo(path).fileName();
  const QJsonArray back = check.value(QStringLiteral("back")).toArray();
  if (back.isEmpty()) {
    return QString();
  }
  QStringList chain;
  for (const QJsonValue& value : back) {
    chain << QFileInfo(value.toString()).fileName();
  }
  qInfo().noquote() << QStringLiteral("Insert Component refused: %1 links back to the open design: %2")
                           .arg(logname::file(file), logname::file(chain).join(QStringLiteral(" > ")));
  if (back.size() == 1) {
    return tr("%1 is this design: a design cannot be a component of itself.").arg(file);
  }
  if (back.size() == 2) {
    return tr("%1 links this design, so this design would become a component of itself.").arg(file);
  }
  return tr("%1 links this design through %2, so this design would become a component of itself.")
      .arg(file, chain.mid(1, chain.size() - 2).join(QStringLiteral(", ")));
}

// ---------------------------------------------------------------------------
// Import

void MainWindow::importFile() {
  // One file or more (mitcad#1894).
  const QStringList paths =
      dialogOpenFileNames(this, tr("Import"), dialogFolder(DialogGroup::Import), importFilter());
  if (paths.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, paths.first());
  // What comes in shows in the 3D view (from the Start tab's Import
  // File…, mitcad#1258).
  leaveStartPage();
  if (paths.size() == 1) {
    importPath(paths.first(), true);
    return;
  }
  // Several: the design files of other formats together (each a component
  // of this design, or each a new design), the others one by one, each
  // asking what it asks alone.
  QStringList designs;
  for (const QString& path : paths) {
    if (importsAsComponent(fileKind(path))) {
      designs << path;
    } else {
      importPath(path, true);
    }
  }
  if (!designs.isEmpty()) {
    importDesignFiles(designs);
  }
}

bool MainWindow::designHasContent(const QString& path) {
  try {
    return queryObject({{QStringLiteral("query"), QStringLiteral("file_structure")},
                        {QStringLiteral("path"), QFileInfo(path).absoluteFilePath()}})
        .value(QStringLiteral("content"))
        .toBool();
  } catch (const std::exception& e) {
    // Asked then: nothing is lost by a question.
    qDebug().noquote() << QStringLiteral("file_structure of %1: %2")
                              .arg(logname::file(path), logname::text(errorText(e)));
    return true;
  }
}

bool MainWindow::importDesignFiles(const QStringList& paths) {
  if (paths.isEmpty()) {
    return false;
  }
  // One file into an empty design: a new design, as before, nothing asked.
  if (paths.size() == 1 && !designHasContent(paths.first())) {
    if (!maybeSave()) {
      return false;
    }
    startF3dImport(paths.first(), QJsonObject(), true);
    return true;
  }
  // Linked is offered for a saved design in a project with versions.
  const bool inProject = m_project.hasHistory() && !m_filePath.isEmpty();
  const std::optional<DesignImportPlace> place = askDesignImportPlace(this, paths, inProject);
  if (!place) {
    return false;
  }
  if (place->intoDesign) {
    importDesignsIntoDesign(paths, place->linked);
    return true;
  }
  for (const QString& path : paths) {
    openDesignBeside(path);
    // (Without a window manager the first replaces this design; the rest
    // would replace it again.)
    if (m_windowManager == nullptr) {
      break;
    }
  }
  return true;
}

void MainWindow::openDesignBeside(const QString& path) {
  if (m_windowManager == nullptr) {
    if (maybeSave()) {
      startF3dImport(path, QJsonObject(), true);
    }
    return;
  }
  QString error;
  if (m_windowManager->openFileBeside(this, path, error, true) == nullptr && !error.isEmpty()) {
    sheetWarning(this, tr("Import"), tr("Could not import %1:\n%2").arg(QDir::toNativeSeparators(path), error));
  }
}

bool MainWindow::importPath(const QString& path, bool interactive, QString* error) {
  QString reason;
  bool ok = true;
  switch (fileKind(path)) {
  case FileKind::F3d:
  case FileKind::FreeCad:
  case FileKind::Ipt:
  case FileKind::Ifc:
  case FileKind::Rvt:
  case FileKind::Solidcraft:
  case FileKind::Dwg:
  case FileKind::ThreeDm:
  case FileKind::Sldprt:
  case FileKind::Xt:
  case FileKind::Par:
    // A .sc file of another program is refused before the import starts
    // (mitcad#1622).
    if (fileKind(path) == FileKind::Solidcraft) {
      reason = solidcraftRefusal(path);
      if (!reason.isEmpty()) {
        ok = false;
        break;
      }
    }
    // A design with its history (an .ipt part, an .iam assembly, an .f3d
    // design, a FreeCAD document), or a .par, .psm or .asm file, into the
    // open design as a component, or as a new design (mitcad#1894): asked
    // while the design has content.
    if (interactive && importsAsComponent(fileKind(path))) {
      return importDesignFiles({path});
    }
    // Another one is a document of its own.
    if (interactive && !maybeSave()) {
      return false;
    }
    startF3dImport(path, QJsonObject(), interactive);
    return true;
  case FileKind::Design:
    insertComponent(path);
    return true;
  // A glTF file's node tree comes in as components (mitcad#1826): into a
  // design with content, in a component of its own unless asked otherwise,
  // as STEP's; its unit is the metre, nothing to ask.
  case FileKind::Cad:
  case FileKind::Gltf: {
    QString structure;
    bool repeatedParts = false;
    std::optional<bool> wrap;
    bool annotations = true;
    if (interactive) {
      bool wrapByDefault = false;
      bool annotated = false;
      const std::optional<QString> chosen =
          askImportStructure(path, &repeatedParts, &wrapByDefault, &annotated);
      if (!chosen) {
        return false;
      }
      structure = *chosen;
      // Into a design with content: a new component named after the file,
      // or the active component (mitcad#1629).
      if (wrapByDefault) {
        wrap = askImportPlace(this, path);
        if (!wrap) {
          return false;
        }
      }
      // The file's annotations (mitcad#7236).
      if (annotated) {
        const std::optional<bool> include = askStepAnnotations(this, path);
        if (!include) {
          return false;
        }
        annotations = *include;
      }
    }
    QJsonObject imported;
    ok = importCad(path, 1.0, &reason, &imported, structure, repeatedParts, wrap, false, annotations);
    if (ok && interactive) {
      showAnnotationReport(this, QFileInfo(path).fileName(), imported);
    }
    break;
  }
  case FileKind::Mesh: {
    MeshInsertChoice choice;
    if (interactive) {
      const std::optional<MeshInsertChoice> chosen = askMeshInsert(this, path);
      if (!chosen) {
        return false;
      }
      choice = *chosen;
    }
    beforeCountedSteps();
    const int depth = undoDepth();
    QJsonObject imported;
    // Move to origin (mitcad#5435): the model's Move in the import's undo
    // step, before any conversion, so that the solid and its kept mesh
    // body stay together.
    ok = importCad(path, choice.unitMillimetres, &reason, &imported, QString(), false, std::nullopt,
                   choice.toOrigin);
    if (ok && choice.toOrigin) {
      logMovedToOrigin(path, imported);
    }
    if (ok && choice.convert) {
      convertInsertedMeshes(path, imported, choice, depth);
    }
    break;
  }
  case FileKind::Drawing:
    ok = importDrawing(path, interactive, &reason);
    break;
  // A circuit board linked with its components (mitcad#2648).
  case FileKind::Board:
    ok = importBoard(path, interactive, &reason);
    break;
  case FileKind::None:
    reason = tr("MitCad cannot import %1 files.").arg(QFileInfo(path).suffix());
    ok = false;
    break;
  }
  if (!ok) {
    if (error != nullptr) {
      *error = reason;
    }
    if (interactive && !reason.isEmpty()) {
      sheetWarning(this, tr("Import"),
                           tr("Could not import %1:\n%2").arg(QDir::toNativeSeparators(path), reason));
    }
  }
  return ok;
}

std::optional<QString> MainWindow::askImportStructure(const QString& path, bool* repeatedParts,
                                                      bool* wrapByDefault, bool* annotated) {
  bool assembly = false;
  // Every file's answer says whether import_file wraps it in a component of
  // its own (mitcad#1629); only a STEP file's is read for an assembly.
  try {
    const QJsonObject answer = queryObject({{QStringLiteral("query"), QStringLiteral("file_structure")},
                                            {QStringLiteral("path"), QFileInfo(path).absoluteFilePath()}});
    assembly = answer.value(QStringLiteral("assembly")).toBool();
    if (wrapByDefault != nullptr) {
      *wrapByDefault = answer.value(QStringLiteral("wrap")).toBool();
    }
    if (annotated != nullptr) {
      *annotated = answer.value(QStringLiteral("annotations")).toBool();
    }
  } catch (const std::exception& e) {
    // The import says what is wrong with the file.
    qDebug().noquote() << QStringLiteral("file_structure of %1: %2")
                              .arg(logname::file(path), logname::text(errorText(e)));
  }
  if (!assembly) {
    return QString();
  }
  return askStepStructure(this, path, repeatedParts);
}

bool MainWindow::importCad(const QString& path, double unitMillimetres, QString* error, QJsonObject* imported,
                           const QString& structure, bool repeatedParts, std::optional<bool> wrap,
                           bool toOrigin, bool annotations) {
  if (!canChangeModel()) {
    *error = changeBlockedReason();
    return false;
  }
  QJsonObject command = cmd("import_file", {{QStringLiteral("path"), QFileInfo(path).absoluteFilePath()}});
  if (fileKind(path) == FileKind::Mesh) {
    command.insert(QStringLiteral("unit_mm"), unitMillimetres);
  }
  if (!structure.isEmpty()) {
    command.insert(QStringLiteral("structure"), structure);
  }
  // Find Repeated Parts in the import's undo step (mitcad#1277).
  if (repeatedParts) {
    command.insert(QStringLiteral("repeated_parts"), true);
  }
  // Into a new component or the active one, as asked (mitcad#1629); the
  // model's default when nothing was asked.
  if (wrap) {
    command.insert(QStringLiteral("wrap"), *wrap);
  }
  // Moved to the origin in the same undo step (mitcad#5435).
  if (toOrigin) {
    command.insert(QStringLiteral("to_origin"), true);
  }
  // Without the file's annotations, which come in by default (mitcad#7236).
  if (!annotations) {
    command.insert(QStringLiteral("annotations"), false);
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    *error = m_lastError;
    return false;
  }
  if (imported != nullptr) {
    *imported = result;
  }
  qInfo().noquote() << importedLine(logname::file(QFileInfo(path).fileName()), result);
  showImported(*this, QFileInfo(path).fileName(), result);
  m_viewer->fitAll();
  return true;
}

void MainWindow::logMovedToOrigin(const QString& path, const QJsonObject& imported) {
  const QString file = QFileInfo(path).fileName();
  // A coordinate in mm to a micrometre's millionth, without "-0".
  const auto number = [](double value) {
    const double rounded = std::round(value * 1e6) / 1e6;
    return QString::number(rounded == 0.0 ? 0.0 : rounded, 'g', 12);
  };
  const auto point = [&number](const QJsonArray& p) {
    return QStringLiteral("(%1, %2, %3)").arg(number(p.at(0).toDouble()), number(p.at(1).toDouble()),
                                              number(p.at(2).toDouble()));
  };
  const QJsonObject moved = imported.value(QStringLiteral("to_origin")).toObject();
  QStringList names;
  for (const QJsonValue& feature : moved.value(QStringLiteral("features")).toArray()) {
    names << feature.toObject().value(QStringLiteral("name")).toString();
  }
  if (names.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Insert Mesh: %1 is at the origin already").arg(logname::file(file));
  } else {
    qInfo().noquote() << QStringLiteral("Insert Mesh moved %1 to the origin by %2: offset %3 mm")
                             .arg(logname::file(file), names.join(QStringLiteral(", ")),
                                  point(moved.value(QStringLiteral("offset")).toArray()));
  }
  // The box of the bodies the import made in the component it went into
  // (those of a component it made are in that component's coordinates),
  // as the model measures them after the move (UI tests).
  QSet<QString> uids;
  for (const QJsonValue& body : imported.value(QStringLiteral("bodies")).toArray()) {
    uids.insert(body.toObject().value(QStringLiteral("uid")).toString());
  }
  const QJsonArray bodies =
      queryOrError({{QStringLiteral("query"), QStringLiteral("bodies")}, {QStringLiteral("bbox"), true}}).toArray();
  std::optional<QString> component;
  double low[3] = {0.0, 0.0, 0.0};
  double high[3] = {0.0, 0.0, 0.0};
  bool found = false;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    if (!uids.contains(body.value(QStringLiteral("uid")).toString())) {
      continue;
    }
    const QString in = body.value(QStringLiteral("component")).toString();
    if (!component) {
      component = in;
    }
    const QJsonObject box = body.value(QStringLiteral("bbox")).toObject();
    const QJsonArray min = box.value(QStringLiteral("min")).toArray();
    const QJsonArray max = box.value(QStringLiteral("max")).toArray();
    if (in != *component || min.size() != 3 || max.size() != 3) {
      continue;
    }
    for (int i = 0; i < 3; ++i) {
      low[i] = found ? std::min(low[i], min.at(i).toDouble()) : min.at(i).toDouble();
      high[i] = found ? std::max(high[i], max.at(i).toDouble()) : max.at(i).toDouble();
    }
    found = true;
  }
  if (found) {
    qInfo().noquote() << QStringLiteral("Insert Mesh box of %1: %2 to %3 mm")
                             .arg(logname::file(file), point(QJsonArray{low[0], low[1], low[2]}),
                                  point(QJsonArray{high[0], high[1], high[2]}));
  }
}

void MainWindow::convertInsertedMeshes(const QString& path, const QJsonObject& imported,
                                       const MeshInsertChoice& choice, int depth) {
  const QString file = QFileInfo(path).fileName();
  int converted = 0;
  QStringList refused;
  for (const QJsonValue& value : imported.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    if (body.value(QStringLiteral("kind")).toString() != QStringLiteral("mesh")) {
      continue;
    }
    const QString uid = body.value(QStringLiteral("uid")).toString();
    const QString name = body.value(QStringLiteral("name")).toString();
    const QJsonObject def{{QStringLiteral("type"), QStringLiteral("mesh_convert")},
                          {QStringLiteral("body"), uid},
                          {QStringLiteral("tolerance"), QStringLiteral("%1 mm").arg(choice.tolerance)},
                          {QStringLiteral("mode"), QStringLiteral("faceted")},
                          {QStringLiteral("angle"), QStringLiteral("%1 deg").arg(choice.angleDegrees)}};
    QJsonObject command = cmd("add_feature");
    command.insert(QStringLiteral("def"), def);
    QJsonObject result;
    if (runModelCommand(command, &result)) {
      ++converted;
      qInfo().noquote() << QStringLiteral("Insert Mesh converted %1 (%2) to a solid by %3")
                               .arg(logname::file(name), uid, result.value(QStringLiteral("name")).toString());
    } else {
      refused << QStringLiteral("%1: %2").arg(name, m_lastError);
      qWarning().noquote() << QStringLiteral("Insert Mesh did not convert %1 (%2): %3")
                                  .arg(logname::file(name), uid, logname::text(m_lastError));
    }
  }
  if (converted > 0 && undoDepth() > depth + 1) {
    runCommand(cmd("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), tr("Insert %1").arg(file)}}));
  }
  if (!refused.isEmpty()) {
    // The mesh body stays, shown; the model refused the conversion and
    // changed nothing.
    showWarning(tr("Inserted %1 as a mesh body; not converted to a solid: %2")
                    .arg(file, refused.join(QStringLiteral("; "))));
  } else if (converted > 0) {
    showHint(tr("Inserted %1 as a solid; the mesh body is kept, hidden.").arg(file));
  }
}

bool MainWindow::importDrawing(const QString& path, bool interactive, QString* error) {
  const QString file = QFileInfo(path).absoluteFilePath();
  // An SVG drawing (mitcad#473) or a DXF one.
  const bool svg = isSvgDrawing(path);
  // With MITCAD_LOG_TIMING, when the insert's work starts (its dialog
  // answered) and when it ends, on the clock UI tests read, with how long
  // the window's thread had waited for a processor by then, as the open's
  // lines (startImportedDocument): the dense drawing's UI tests time
  // File > Import (mitcad#5618), now that --open opens a DXF file as a
  // drawing (mitcad#4736).
  const QString insertName = QFileInfo(path).fileName();
  const auto logInsertTime = [&insertName](const QString& edge) {
    if (!timingLogged()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Insert of %1 %2 at %3 ms since the epoch")
                              .arg(logname::file(insertName), edge)
                              .arg(QDateTime::currentMSecsSinceEpoch());
    if (const double waited = processorWaitMs(); waited >= 0.0) {
      qDebug().noquote() << QStringLiteral("Insert of %1 %2: the UI thread had waited %3 ms for a processor")
                                .arg(logname::file(insertName), edge)
                                .arg(qRound64(waited));
    }
  };
  const auto report = [this, &path, svg](const QJsonObject& result, const QString& sketch) {
    // The sketch's name from the snapshot the refresh read and its profiles
    // counted by the command (mitcad#4966): a whole `sketch` query, read
    // and parsed on this thread for these two, took long after a drawing of
    // tens of thousands of curves.
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
    qInfo().noquote() << QStringLiteral("Inserted %1 into %2: %3 curves, %4 points, %5 texts, %6 profiles, "
                                        "%7 warnings%8")
                             .arg(logname::file(QFileInfo(path).fileName()),
                                  feature != nullptr ? feature->name : sketch)
                             .arg(result.value(QStringLiteral("curves")).toInt())
                             .arg(result.value(QStringLiteral("points")).toInt())
                             .arg(result.value(QStringLiteral("text_count")).toInt())
                             .arg(result.value(QStringLiteral("region_count")).toInt())
                             .arg(result.value(QStringLiteral("warnings")).toArray().size())
                             .arg(svg ? QStringLiteral(", %1 filled, %2 bands")
                                            .arg(result.value(QStringLiteral("filled")).toArray().size())
                                            .arg(result.value(QStringLiteral("bands")).toInt())
                                      : QString());
  };
  // The drawing's unit, layers and extent for the dialog (P9), or an SVG
  // drawing's size and contents.
  QJsonObject info;
  if (interactive) {
    try {
      info = queryObject({{QStringLiteral("query"), svg ? QStringLiteral("svg_info") : QStringLiteral("dxf_info")},
                          {QStringLiteral("path"), file}});
    } catch (const std::exception& e) {
      *error = errorText(e);
      return false;
    }
  }
  // A DXF drawing's dialog; an SVG drawing is placed by Insert SVG's panel
  // instead (mitcad#5709, startSvgPlacement).
  const auto ask = [this, &path, &info](const QVector<QPair<QString, QString>>& planes) {
    return askDxfInsert(this, path, planes, info);
  };
  // Where it goes and which layers.
  const auto importCommand = [&file, svg](const QString& sketch, const DxfChoice& choice) {
    if (svg) {
      QJsonObject command = cmd("sketch.import_svg", {{QStringLiteral("sketch"), sketch},
                                                      {QStringLiteral("path"), file},
                                                      {QStringLiteral("scale"), choice.scale},
                                                      {QStringLiteral("stroke_outline"), choice.strokeOutline}});
      if (choice.x != 0.0 || choice.y != 0.0) {
        command.insert(QStringLiteral("at"), QJsonArray{choice.x, choice.y});
      }
      return command;
    }
    QJsonObject command = cmd("sketch.import_dxf", {{QStringLiteral("sketch"), sketch},
                                                    {QStringLiteral("path"), file},
                                                    {QStringLiteral("unit"), choice.unit}});
    if (choice.x != 0.0 || choice.y != 0.0) {
      command.insert(QStringLiteral("at"), QJsonArray{choice.x, choice.y});
    }
    if (!choice.layers.isEmpty()) {
      command.insert(QStringLiteral("layers"), QJsonArray::fromStringList(choice.layers));
    }
    return command;
  };
  // In sketch mode, into the sketch being edited.
  if (m_mode == Mode::Sketch) {
    if (svg && interactive) {
      return startSvgPlacement(file, info, m_sketch->uid(), {}, QJsonValue(), QString(), error);
    }
    DxfChoice choice;
    choice.unit = QStringLiteral("mm");
    if (interactive) {
      const std::optional<DxfChoice> chosen = ask({});
      if (!chosen) {
        *error = QString();
        return false;
      }
      choice = *chosen;
    }
    logInsertTime(QStringLiteral("started"));
    QJsonObject result;
    if (!runCommand(importCommand(m_sketch->uid(), choice), &result)) {
      *error = m_lastError;
      return false;
    }
    refreshScene();
    report(result, m_sketch->uid());
    logInsertTime(QStringLiteral("ended"));
    // Outlines the drawing leaves open (mitcad#5835): Clean Up… offered.
    const int open = result.value(QStringLiteral("outlines")).toObject().value(QStringLiteral("open")).toInt();
    logInsertedOutlines(path, result);
    if (open > 0) {
      showHint(tr("Inserted %1: %n of its outline(s) do not close. Clean Up… in the Modify group joins their "
                  "ends and checks the sketch.",
                  nullptr, open)
                   .arg(QFileInfo(path).fileName()));
    }
    return true;
  }
  if (!canChangeModel()) {
    *error = changeBlockedReason();
    return false;
  }
  // A new sketch on a plane: an origin plane, or the selected plane or
  // planar face.
  QVector<QPair<QString, QString>> planes;
  QJsonValue selectedPlane;
  QString selectedOccurrence; // where it was picked (mitcad#100)
  if (m_selection.size() == 1 && (m_selection.first().kind == SelectKind::Plane ||
                                  (m_selection.first().kind == SelectKind::Face &&
                                   m_selection.first().geometry == QStringLiteral("plane")))) {
    const SelectionItem& item = m_selection.first();
    selectedPlane = item.kind == SelectKind::Plane
                        ? QJsonValue(item.owner)
                        : QJsonValue(QJsonObject{{QStringLiteral("face"), item.name},
                                                 {QStringLiteral("body"), item.owner}});
    selectedOccurrence = item.occurrence;
    planes.append({QStringLiteral("selected"), tr("Selected: %1").arg(pickListText(item, m_snapshot))});
  }
  planes.append({QStringLiteral("xy"), tr("XY plane")});
  planes.append({QStringLiteral("xz"), tr("XZ plane")});
  planes.append({QStringLiteral("yz"), tr("YZ plane")});
  if (svg && interactive) {
    return startSvgPlacement(file, info, QString(), planes, selectedPlane, selectedOccurrence, error);
  }
  DxfChoice choice;
  choice.plane = planes.first().first;
  choice.unit = QStringLiteral("mm");
  if (interactive) {
    const std::optional<DxfChoice> chosen = ask(planes);
    if (!chosen) {
      *error = QString();
      return false;
    }
    choice = *chosen;
  }
  logInsertTime(QStringLiteral("started"));
  const bool selected = choice.plane == QStringLiteral("selected");
  const QJsonValue plane = selected ? selectedPlane : QJsonValue(choice.plane);
  QJsonObject fields{{QStringLiteral("plane"), plane}};
  const bool originPlane = selectedPlane.isString() &&
                           QStringList{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")}.contains(
                               selectedPlane.toString());
  if (selected && !originPlane) {
    fields.insert(QStringLiteral("occurrence"), selectedOccurrence);
  }
  const UndoSteps steps = undoSteps();
  if (!svg && choice.perLayer) {
    // One sketch per layer (mitcad#5748): the model reads the drawing
    // once, makes a sketch named as each checked layer on this plane, all
    // placed by the one point the dialog worked out, as one undo step, and
    // takes them all back when a layer fails.
    QJsonObject command = cmd("sketch.import_dxf_layers", {{QStringLiteral("path"), file},
                                                           {QStringLiteral("unit"), choice.unit},
                                                           {QStringLiteral("layers"),
                                                            QJsonArray::fromStringList(choice.layers)}});
    for (auto it = fields.constBegin(); it != fields.constEnd(); ++it) {
      command.insert(it.key(), it.value());
    }
    if (choice.x != 0.0 || choice.y != 0.0) {
      command.insert(QStringLiteral("at"), QJsonArray{choice.x, choice.y});
    }
    QJsonObject result;
    if (!runCommand(command, &result)) {
      *error = m_lastError;
      return false;
    }
    const QString name = QFileInfo(path).fileName();
    steps.merge(tr("Insert %1").arg(name), true);
    refreshScene();
    const QJsonArray sketches = result.value(QStringLiteral("sketches")).toArray();
    for (const QJsonValue& made : sketches) {
      const QJsonObject one = made.toObject();
      report(one, one.value(QStringLiteral("uid")).toString());
    }
    logInsertTime(QStringLiteral("ended"));
    showHint(insertedLayersHint(*m_registry, name, static_cast<int>(sketches.size())));
    m_viewer->fitAll();
    return true;
  }
  QJsonObject created;
  if (!runCommand(cmd("sketch.create", fields), &created)) {
    *error = m_lastError;
    return false;
  }
  const QString sketch = created.value(QStringLiteral("uid")).toString();
  QJsonObject result;
  if (!runCommand(importCommand(sketch, choice), &result)) {
    const QString reason = m_lastError;
    takeBack(steps);
    refreshScene();
    *error = reason;
    return false;
  }
  steps.merge(tr("Insert %1").arg(QFileInfo(path).fileName()), true);
  refreshScene();
  report(result, sketch);
  logInsertTime(QStringLiteral("ended"));
  const QJsonArray filled = result.value(QStringLiteral("filled")).toArray();
  if (svg && !filled.isEmpty()) {
    // The regions the drawing fills, selected for Extrude (mitcad#473).
    Selection profiles;
    for (const QJsonValue& key : filled) {
      profiles.append({SelectKind::Profile, sketch, key.toString(), QStringLiteral("plane")});
    }
    setSelection(profiles);
    showHint(insertedRegionsHint(*m_registry, QFileInfo(path).fileName()));
  } else {
    showHint(insertedSketchHint(*m_registry, QFileInfo(path).fileName()));
  }
  // Outlines the drawing leaves open (mitcad#5835): Clean Up… offered in
  // the sketch.
  const int open = result.value(QStringLiteral("outlines")).toObject().value(QStringLiteral("open")).toInt();
  logInsertedOutlines(path, result);
  if (open > 0) {
    showHint(tr("Inserted %1: %n of its outline(s) do not close. Edit the sketch and use Clean Up… in its Modify "
                "group to join their ends.",
                nullptr, open)
                 .arg(QFileInfo(path).fileName()));
  }
  m_viewer->fitAll();
  return true;
}

void MainWindow::insertSvg() {
  const QString path = dialogOpenFileName(this, tr("Insert SVG"), dialogFolder(DialogGroup::Import),
                                          tr("SVG drawings (*.svg);;All files (*)"));
  if (!path.isEmpty()) {
    rememberDialogFolder(DialogGroup::Import, path);
    importPath(path, true);
  }
}

void MainWindow::insertPoints() {
  const QString path = dialogOpenFileName(this, tr("Insert Points"), dialogFolder(DialogGroup::Import),
                                          tr("Point files (*.csv *.txt *.dat);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  QString error;
  if (!importPointFile(path, true, &error) && !error.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Could not insert %1: %2").arg(logname::file(path), logname::text(error));
    sheetWarning(this, tr("Insert Points"),
                 tr("Could not insert %1:\n%2").arg(QDir::toNativeSeparators(path), error));
  }
}

bool MainWindow::importPointFile(const QString& path, bool interactive, QString* error) {
  const QString file = QFileInfo(path).absoluteFilePath();
  const QString name = QFileInfo(path).fileName();
  // What the dialog shows: the points, an airfoil's name and layout.
  QJsonObject info;
  try {
    info = queryObject({{QStringLiteral("query"), QStringLiteral("points_info")}, {QStringLiteral("path"), file}});
  } catch (const std::exception& e) {
    *error = errorText(e);
    return false;
  }
  const auto importCommand = [&file](const QString& sketch, const PointsChoice& choice) {
    QJsonObject command = cmd("sketch.import_points", {{QStringLiteral("sketch"), sketch},
                                                       {QStringLiteral("path"), file},
                                                       {QStringLiteral("airfoil"), choice.airfoil}});
    if (choice.asPoints) {
      command.insert(QStringLiteral("as"), QStringLiteral("points"));
    }
    if (choice.airfoil) {
      command.insert(QStringLiteral("chord"), choice.chord);
      command.insert(QStringLiteral("angle"), qDegreesToRadians(choice.angle));
      command.insert(QStringLiteral("close_trailing_edge"), choice.closeTrailingEdge);
    } else {
      command.insert(QStringLiteral("scale"), choice.scale);
    }
    if (choice.x != 0.0 || choice.y != 0.0) {
      command.insert(QStringLiteral("at"), QJsonArray{choice.x, choice.y});
    }
    return command;
  };
  const auto report = [this, &name](const QJsonObject& result, const QString& sketch) {
    const QJsonObject model = queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                           {QStringLiteral("uid"), sketch}});
    qInfo().noquote() << QStringLiteral("Inserted %1 into %2: %3 curves, %4 points, %5 profiles, %6 warnings, "
                                        "fit %7, %8 control points, deviation %9 mm")
                             .arg(logname::file(name), model.value(QStringLiteral("name")).toString())
                             .arg(result.value(QStringLiteral("curves")).toInt())
                             .arg(result.value(QStringLiteral("points")).toInt())
                             .arg(model.value(QStringLiteral("regions")).toArray().size())
                             .arg(result.value(QStringLiteral("warnings")).toArray().size())
                             .arg(result.value(QStringLiteral("fit")).toString(QStringLiteral("none")))
                             .arg(result.value(QStringLiteral("control_points")).toInt())
                             .arg(result.value(QStringLiteral("deviation")).toDouble(), 0, 'g', 4);
    const QJsonArray warnings = result.value(QStringLiteral("warnings")).toArray();
    if (!warnings.isEmpty()) {
      showWarning(tr("Inserted %1: %2").arg(name, modelMessage(warnings.first().toString())));
    }
    return model;
  };
  const auto ask = [this, &path, &info](const QVector<QPair<QString, QString>>& planes) {
    return askPointsInsert(this, path, planes, info, lengthUnit(), unitMillimetres());
  };
  PointsChoice defaults;
  defaults.airfoil = info.value(QStringLiteral("airfoil")).toBool();
  // In sketch mode, into the sketch being edited.
  if (m_mode == Mode::Sketch) {
    PointsChoice choice = defaults;
    if (interactive) {
      const std::optional<PointsChoice> chosen = ask({});
      if (!chosen) {
        *error = QString();
        return false;
      }
      choice = *chosen;
    }
    QJsonObject result;
    if (!runCommand(importCommand(m_sketch->uid(), choice), &result)) {
      *error = m_lastError;
      return false;
    }
    refreshScene();
    report(result, m_sketch->uid());
    return true;
  }
  if (!canChangeModel()) {
    *error = changeBlockedReason();
    return false;
  }
  // A new sketch on a plane: an origin plane, or the selected plane or
  // planar face (as Insert DXF).
  QVector<QPair<QString, QString>> planes;
  QJsonValue selectedPlane;
  QString selectedOccurrence;
  if (m_selection.size() == 1 && (m_selection.first().kind == SelectKind::Plane ||
                                  (m_selection.first().kind == SelectKind::Face &&
                                   m_selection.first().geometry == QStringLiteral("plane")))) {
    const SelectionItem& item = m_selection.first();
    selectedPlane = item.kind == SelectKind::Plane
                        ? QJsonValue(item.owner)
                        : QJsonValue(QJsonObject{{QStringLiteral("face"), item.name},
                                                 {QStringLiteral("body"), item.owner}});
    selectedOccurrence = item.occurrence;
    planes.append({QStringLiteral("selected"), tr("Selected: %1").arg(pickListText(item, m_snapshot))});
  }
  planes.append({QStringLiteral("xy"), tr("XY plane")});
  planes.append({QStringLiteral("xz"), tr("XZ plane")});
  planes.append({QStringLiteral("yz"), tr("YZ plane")});
  PointsChoice choice = defaults;
  choice.plane = planes.first().first;
  if (interactive) {
    const std::optional<PointsChoice> chosen = ask(planes);
    if (!chosen) {
      *error = QString();
      return false;
    }
    choice = *chosen;
  }
  const bool selected = choice.plane == QStringLiteral("selected");
  QJsonObject fields{{QStringLiteral("plane"), selected ? selectedPlane : QJsonValue(choice.plane)}};
  const bool originPlane = selectedPlane.isString() &&
                           QStringList{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")}.contains(
                               selectedPlane.toString());
  if (selected && !originPlane) {
    fields.insert(QStringLiteral("occurrence"), selectedOccurrence);
  }
  const UndoSteps steps = undoSteps();
  QJsonObject created;
  if (!runCommand(cmd("sketch.create", fields), &created)) {
    *error = m_lastError;
    return false;
  }
  const QString sketch = created.value(QStringLiteral("uid")).toString();
  QJsonObject result;
  if (!runCommand(importCommand(sketch, choice), &result)) {
    const QString reason = m_lastError;
    takeBack(steps);
    refreshScene();
    *error = reason;
    return false;
  }
  steps.merge(tr("Insert %1").arg(name), true);
  refreshScene();
  const QJsonObject model = report(result, sketch);
  // A closed profile (an airfoil with its trailing edge closed) comes
  // selected, so Extrude takes it.
  Selection profiles;
  for (const QJsonValue& region : model.value(QStringLiteral("regions")).toArray()) {
    profiles.append({SelectKind::Profile, sketch, region.toObject().value(QStringLiteral("key")).toString(),
                     QStringLiteral("plane")});
  }
  if (!profiles.isEmpty()) {
    setSelection(profiles);
    showHint(insertedProfileHint(*m_registry, name));
  } else {
    showHint(tr("Inserted %1.").arg(name));
  }
  m_viewer->fitAll();
  return true;
}

void MainWindow::insertMesh() {
  // A glTF file (mitcad#1826) comes in as File > Import takes it: its node
  // tree as components, in metres, nothing asked about the unit. A 3MF file
  // (mitcad#2156) as STL, in the unit it says.
  const QString path = dialogOpenFileName(this, tr("Insert Mesh"), dialogFolder(DialogGroup::Import), meshFilter());
  if (!path.isEmpty()) {
    rememberDialogFolder(DialogGroup::Import, path);
    importPath(path, true);
  }
}

void MainWindow::insertDxf() {
  const QString path = dialogOpenFileName(this, tr("Insert DXF"), dialogFolder(DialogGroup::Import),
                                          tr("DXF drawings (*.dxf *.DXF);;All files (*)"));
  if (!path.isEmpty()) {
    rememberDialogFolder(DialogGroup::Import, path);
    importPath(path, true);
  }
}

void MainWindow::insertComponent(const QString& given, const QJsonValue& at) {
  if (!canChangeModel()) {
    return;
  }
  QString path = given;
  if (path.isEmpty() && m_project.hasHistory()) {
    // In a project: a design of the listed projects, the current one first
    // (mitcad#176); Another File... the file dialog.
    ProjectPickerOptions options;
    options.mode = ProjectPickerOptions::Mode::Design;
    options.title = tr("Insert from a Project");
    options.text = tr("The design to insert as a component:");
    options.acceptText = tr("&Insert");
    options.otherText = tr("&Another File…");
    options.root = m_project.root;
    options.ownFile = m_filePath;
    // Several designs at once (mitcad#5090).
    options.multiple = true;
    const std::optional<ProjectPickerResult> picked = pickInProjects(this, options);
    if (!picked) {
      return;
    }
    if (!picked->other && picked->paths.size() > 1) {
      insertComponents(picked->paths);
      return;
    }
    if (!picked->other) {
      path = picked->path;
    }
  }
  if (path.isEmpty()) {
    path = dialogOpenFileName(this, tr("Insert Component"), dialogFolder(DialogGroup::Import),
                              tr("MitCad designs (*.mitcad)"));
    if (path.isEmpty()) {
      return;
    }
    rememberDialogFolder(DialogGroup::Import, path);
  }
  const QString absolute = QFileInfo(path).absoluteFilePath();
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(editedDesignFile()).absolutePath();
  // A link to a file outside the design's project would not be followed
  // when the design opens again (mitcad#929): said before inserting, with
  // the copy into the project offered (mitcad#1719). A design not saved yet
  // has no project to tell; it is asked as before.
  std::optional<bool> linked;
  bool copyIntoProject = false;
  // The design is in a project; else the copy goes to the parts folder
  // beside it, and the texts say so (mitcad#6513).
  bool inProject = true;
  // Linked parts of the design only (mitcad#2130), also of the copy into
  // the project (mitcad#2137).
  bool chooseParts = false;
  QString copyFolder;
  // The file's occurrences, bodies and configuration rows (the `link_parts`
  // query): for the row a design is linked in (mitcad#2695), read without
  // evaluating the design where the rows do not need it (mitcad#6373), and
  // evaluated for Choose parts… once that is picked. Read on the model's
  // worker (mitcad#4336), the window running on, with the progress dialog
  // and its Cancel once it takes long (ComputationCancelled).
  const QString readingStage = tr("Reading %1").arg(QFileInfo(path).fileName());
  QJsonObject tree;
  // The configuration row it is linked in (`config`); empty: none.
  QString row;
  // The rows a design linked whole is offered in (mitcad#2695): one with
  // components, or one with bodies of its own and no components, which then
  // comes in with options in the row, as a derived part of the file, and
  // follows the row as a linked subassembly does (mitcad#4254). A design
  // without bodies or rows: none.
  QStringList rows;
  QString defaultRow;
  bool presets = false; // an open table's rows (mitcad#2691)
  const auto readRows = [&tree, &rows, &defaultRow, &presets] {
    if (tree.value(QStringLiteral("occurrences")).toArray().isEmpty() &&
        tree.value(QStringLiteral("bodies")).toArray().isEmpty()) {
      return;
    }
    for (const QJsonValue& value : tree.value(QStringLiteral("rows")).toArray()) {
      rows << value.toString();
    }
    defaultRow = tree.value(QStringLiteral("default_row")).toString();
    presets = !tree.value(QStringLiteral("closed")).toBool();
  };
  if (!base.isEmpty()) {
    QJsonObject check;
    try {
      check = jobQuery(insertCheckRequest(path), readingStage);
    } catch (const ComputationCancelled&) {
      qDebug().noquote() << QStringLiteral("Insert Component: canceled while reading %1")
                                .arg(logname::file(QFileInfo(path).fileName()));
      return;
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Insert Component: the link not checked: %1")
                                  .arg(logname::text(errorText(e)));
    }
    // This design itself, or a design that links it, would make the design
    // a component of itself (mitcad#2428): refused in words, nothing asked.
    if (const QString refusal = insertRefusalOf(path, check); !refusal.isEmpty()) {
      showStatus(refusal, NoticeLevel::Warning);
      return;
    }
    if (check.value(QStringLiteral("followed")) == QJsonValue(false)) {
      copyFolder = check.value(QStringLiteral("folder")).toString();
      const QString root = QFileInfo(copyFolder).absolutePath();
      inProject = QFileInfo::exists(QDir(root).filePath(QStringLiteral(".mitcad/project.json")));
      const std::optional<OutsideLinkChoice> choice = askOutsideLink(this, path, inProject);
      if (!choice) {
        return;
      }
      // Chosen parts linked from the copy in the project, or copied with
      // their features (mitcad#4094).
      chooseParts = *choice == OutsideLinkChoice::CopyIntoProjectChooseParts ||
                    *choice == OutsideLinkChoice::CopyChooseParts;
      copyIntoProject = *choice == OutsideLinkChoice::CopyIntoProject ||
                        *choice == OutsideLinkChoice::CopyIntoProjectChooseParts;
      linked = copyIntoProject;
      // The copy linked whole: in one of its rows, as a file in the project
      // is (mitcad#4254), with the same dialog asking only the row. The
      // copy supplies later updates; the rows are read from the file asked
      // for, before anything is copied: the copy is that file's text, with
      // the same rows, and Cancel leaves no copy behind (as Choose parts…
      // does, mitcad#2137). Chosen parts offer their rows under their list
      // (mitcad#3958).
      if (copyIntoProject && !chooseParts) {
        try {
          tree = insertLinkParts(path, readingStage, false);
          readRows();
        } catch (const ComputationCancelled&) {
          qDebug().noquote() << QStringLiteral("Insert Component: canceled while reading %1")
                                    .arg(logname::file(QFileInfo(path).fileName()));
          return;
        } catch (const std::exception& e) {
          qWarning().noquote() << QStringLiteral("Insert Component: the rows not read: %1")
                                      .arg(logname::text(errorText(e)));
        }
        if (!rows.isEmpty()) {
          const std::optional<InsertLinkChoice> how =
              askLinked(this, path, rows, defaultRow, presets, true, true, inProject);
          if (!how) {
            return;
          }
          row = how->row;
        }
      }
    }
  }
  if (!linked) {
    // Not asked yet: a file in the project, or a design not saved. A design
    // with rows is linked whole in one of them.
    try {
      tree = insertLinkParts(path, readingStage, false);
      readRows();
    } catch (const ComputationCancelled&) {
      qDebug().noquote() << QStringLiteral("Insert Component: canceled while reading %1")
                                .arg(logname::file(QFileInfo(path).fileName()));
      return;
    } catch (const std::exception& e) {
      // Asked without rows; Choose parts… says why it cannot list the parts.
      qWarning().noquote() << QStringLiteral("Insert Component: the rows not read: %1")
                                  .arg(logname::text(errorText(e)));
    }
    const std::optional<InsertLinkChoice> how = askLinked(this, path, rows, defaultRow, presets);
    if (!how) {
      return;
    }
    linked = how->how == InsertLink::Whole || how->how == InsertLink::ChooseParts;
    chooseParts = how->how == InsertLink::ChooseParts || how->how == InsertLink::CopyChooseParts;
    row = how->row;
  }
  QJsonObject command = cmd("insert_component", {{QStringLiteral("path"), absolute}, {QStringLiteral("link"), *linked}});
  // The first in an empty component grounded as the base (mitcad#5831).
  command.insert(QStringLiteral("ground_first"), true);
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  // A linked subassembly in a row of its own (mitcad#2695).
  if (!row.isEmpty()) {
    command.insert(QStringLiteral("config"), row);
  }
  if (copyIntoProject) {
    command.insert(QStringLiteral("copy_into_project"), true);
  }
  // Where it was dropped (mitcad#2428).
  if (at.isObject()) {
    command.insert(QStringLiteral("transform"), at);
  }
  if (chooseParts) {
    // Listed from the file asked for, before anything is copied: the copy
    // into the project (made by insert_component) is that file's text, with
    // the same occurrences and body uids, so the parts are recorded against
    // the copy; Cancel here cancels the whole insert and leaves no copy
    // behind (mitcad#2137). Read again when it was not evaluated above.
    if (!tree.value(QStringLiteral("bodies")).isArray()) {
      try {
        tree = insertLinkParts(path, readingStage, true);
      } catch (const ComputationCancelled&) {
        qDebug().noquote() << QStringLiteral("Insert Component: canceled while reading %1")
                                  .arg(logname::file(QFileInfo(path).fileName()));
        return;
      } catch (const std::exception& e) {
        showError(tr("Could not read %1: %2").arg(QFileInfo(path).fileName(), errorText(e)));
        return;
      }
    }
    // A design with rows: the parts linked in one of them, the rows that
    // change a ticked part offered (the `link_part_rows` query,
    // mitcad#3958), read on the model's worker while the dialog stays
    // usable (mitcad#4336; the model keeps the rows it read, so that the
    // reads for the ticks are a comparison).
    LinkPartRowsQuery rowsFor;
    rowsFor.read = [this, absolute, base](const QJsonObject& parts, QObject* context, LinkPartRowsQuery::Done done) {
      QJsonObject request{{QStringLiteral("query"), QStringLiteral("link_part_rows")},
                          {QStringLiteral("path"), absolute},
                          {QStringLiteral("parts"), parts}};
      if (!base.isEmpty()) {
        request.insert(QStringLiteral("base"), base);
      }
      // Read on the worker, taken here once the job is done.
      auto answer = std::make_shared<QJsonObject>();
      return m_documentSession->queryAsync(
          QStringLiteral("rows for chosen parts"), request,
          [answer](const QJsonValue& value) { *answer = value.toObject(); }, context,
          [answer, done = std::move(done)](const DocumentSession::AsyncResult& outcome) {
            if (!outcome.succeeded() && !outcome.cancelled) {
              qWarning().noquote() << QStringLiteral("Choose Parts: the rows not read: %1")
                                          .arg(logname::text(outcome.error));
            }
            done(outcome.succeeded() ? *answer : QJsonObject(), outcome.cancelled);
          });
    };
    rowsFor.cancel = [this] { m_documentSession->cancelJob(); };
    // A copy is the design as its file has it, and the table of rows stays
    // there: no row to choose (mitcad#4094, mitcad#7119).
    const std::optional<LinkPartsChoice> choice =
        chooseLinkParts(this, tr("Choose Parts"), tree, false, *linked ? rowsFor : LinkPartRowsQuery());
    if (!choice) {
      return;
    }
    command.insert(QStringLiteral("parts"), choice->parts);
    if (!choice->row.isEmpty()) {
      command.insert(QStringLiteral("config"), choice->row);
    }
  }
  QJsonObject result;
  if (runModelCommand(command, &result)) {
    if (result.contains(QStringLiteral("parts"))) {
      QStringList names;
      for (const QJsonValue& value : result.value(QStringLiteral("parts")).toObject().value(QStringLiteral("names")).toArray()) {
        names << value.toString();
      }
      qInfo().noquote() << QStringLiteral("Linked parts of %1: %2")
                               .arg(result.value(QStringLiteral("name")).toString(), names.join(QStringLiteral(", ")));
    }
    // A copy of chosen parts (mitcad#4094).
    if (!*linked && chooseParts) {
      const QJsonObject parts = command.value(QStringLiteral("parts")).toObject();
      qInfo().noquote() << QStringLiteral("Copied chosen parts of %1: %2 occurrences, %3 root bodies")
                               .arg(logname::file(QFileInfo(path).fileName()))
                               .arg(parts.value(QStringLiteral("occurrences")).toArray().size())
                               .arg(parts.value(QStringLiteral("bodies")).toArray().size());
    }
    for (const QJsonValue& value : result.value(QStringLiteral("copied")).toArray()) {
      const QJsonObject copied = value.toObject();
      const QString to = copied.value(QStringLiteral("to")).toString();
      qInfo().noquote() << QStringLiteral("Insert Component: copied %1 into the project as %2")
                               .arg(logname::file(QFileInfo(copied.value(QStringLiteral("from")).toString()).fileName()),
                                    QDir(QFileInfo(copyFolder).absolutePath()).relativeFilePath(to));
    }
    qInfo().noquote() << QStringLiteral("Inserted component %1 (%2) from %3")
                             .arg(result.value(QStringLiteral("name")).toString(),
                                  *linked ? QStringLiteral("linked") : QStringLiteral("copy"),
                                  logname::file(QFileInfo(path).fileName()));
    if (copyIntoProject) {
      showStatus(copiedAndLinkedStatus({QFileInfo(path).fileName()}, inProject), NoticeLevel::Information);
    }
    // A drop on a face stays where the user looked (mitcad#2428).
    if (!at.isObject()) {
      m_viewer->fitAll();
    }
  }
}

void MainWindow::insertComponents(const QStringList& paths, const QJsonValue& at) {
  if (!canChangeModel()) {
    return;
  }
  // A design that would make this design a component of itself
  // (mitcad#2428) is skipped and named; the others go in.
  QStringList refusals;
  QStringList designs;
  QHash<QString, QJsonObject> checks; // each design's `link_check` answer
  const auto cancelled = [this](const QString& name) {
    endJobBatch();
    qDebug().noquote() << QStringLiteral("Insert Component: canceled while reading %1").arg(logname::file(name));
  };
  // The reads and the inserts behind one progress dialog with Cancel.
  beginJobBatch(tr("Reading the designs"));
  for (const QString& path : paths) {
    if (!m_filePath.isEmpty()) {
      const QString name = QFileInfo(path).fileName();
      const QString stage = tr("Reading %1").arg(name);
      setJobBatchStage(stage);
      try {
        checks.insert(path, jobQuery(insertCheckRequest(path), stage));
      } catch (const ComputationCancelled&) {
        cancelled(name);
        return;
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Insert Component: the link of %1 not checked: %2")
                                    .arg(logname::file(name), logname::text(errorText(e)));
      }
    }
    const QString refusal = insertRefusalOf(path, checks.value(path));
    if (refusal.isEmpty()) {
      designs << path;
    } else {
      refusals << refusal;
    }
  }
  qInfo().noquote() << QStringLiteral("Insert Component of %1 designs: %2 refused").arg(paths.size()).arg(refusals.size());
  const auto tellRefused = [this, &refusals] {
    if (!refusals.isEmpty()) {
      showStatus(refusals.join(QLatin1Char(' ')), NoticeLevel::Warning);
    }
  };
  if (designs.size() < 2) {
    // One left: inserted as one design is, with Choose parts….
    endJobBatch();
    if (!designs.isEmpty()) {
      insertComponent(designs.first(), at);
    }
    tellRefused();
    return;
  }
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(editedDesignFile()).absolutePath();
  // What each design becomes, asked before anything goes in: Cancel in any
  // question inserts none of them.
  struct Planned {
    QString path; // absolute
    QString name; // its file's name
    bool outside = false;
    bool linked = false;
    bool copyIntoProject = false;
    QString row; // a linked design's configuration row ("" none)
  };
  std::vector<Planned> planned;
  // The parts folder the copies of designs outside the project go to.
  QString copyFolder;
  for (const QString& path : std::as_const(designs)) {
    Planned plan;
    plan.path = QFileInfo(path).absoluteFilePath();
    plan.name = QFileInfo(path).fileName();
    // A link to a file outside the design's project would not be followed
    // (mitcad#929, mitcad#1719).
    const QJsonObject check = checks.value(path);
    if (check.value(QStringLiteral("followed")) == QJsonValue(false)) {
      plan.outside = true;
      if (copyFolder.isEmpty()) {
        copyFolder = check.value(QStringLiteral("folder")).toString();
      }
    }
    planned.push_back(plan);
  }
  QStringList inside;
  QStringList outside;
  for (const Planned& plan : planned) {
    (plan.outside ? outside : inside) << plan.path;
  }
  // Linked or Copy once for those in the project.
  bool insideLinked = false;
  if (!inside.isEmpty()) {
    pauseJobBatch();
    const std::optional<bool> how = askLinkedSeveral(this, inside);
    if (!how) {
      endJobBatch();
      return;
    }
    insideLinked = *how;
  }
  // The outside-link question once for those outside it.
  bool copyIntoProject = false;
  bool inProject = true; // else the copies go to the parts folder (mitcad#6513)
  if (!outside.isEmpty()) {
    pauseJobBatch();
    const QString root = QFileInfo(copyFolder).absolutePath();
    inProject = QFileInfo::exists(QDir(root).filePath(QStringLiteral(".mitcad/project.json")));
    const std::optional<OutsideLinkChoice> choice = askOutsideLinks(this, outside, inProject);
    if (!choice) {
      endJobBatch();
      return;
    }
    copyIntoProject = *choice == OutsideLinkChoice::CopyIntoProject;
  }
  // A design linked whole with configuration rows is linked in one of them
  // (mitcad#2695; the copy in the project too, mitcad#4254): its row asked.
  for (Planned& plan : planned) {
    plan.copyIntoProject = plan.outside && copyIntoProject;
    plan.linked = plan.outside ? copyIntoProject : insideLinked;
    if (!plan.linked) {
      continue;
    }
    const QString stage = tr("Reading %1").arg(plan.name);
    setJobBatchStage(stage);
    QJsonObject tree;
    try {
      tree = insertLinkParts(plan.path, stage, false);
    } catch (const ComputationCancelled&) {
      cancelled(plan.name);
      return;
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Insert Component: the rows of %1 not read: %2")
                                  .arg(logname::file(plan.name), logname::text(errorText(e)));
      continue;
    }
    if (tree.value(QStringLiteral("occurrences")).toArray().isEmpty() &&
        tree.value(QStringLiteral("bodies")).toArray().isEmpty()) {
      continue;
    }
    QStringList rows;
    for (const QJsonValue& value : tree.value(QStringLiteral("rows")).toArray()) {
      rows << value.toString();
    }
    if (rows.isEmpty()) {
      continue;
    }
    pauseJobBatch();
    const std::optional<InsertLinkChoice> how =
        askLinked(this, plan.path, rows, tree.value(QStringLiteral("default_row")).toString(),
                  !tree.value(QStringLiteral("closed")).toBool(), true, plan.copyIntoProject, inProject);
    if (!how) {
      endJobBatch();
      return;
    }
    plan.row = how->row;
  }
  // One after another, the first at the origin of the active component (at
  // a drop's place, mitcad#5418), each after it beside the ones before; one
  // undo step.
  beforeCountedSteps();
  const int depth = undoDepth();
  std::optional<double> right;
  QStringList inserted;
  QStringList copied;
  QStringList failed;
  bool stopped = false;
  const auto total = static_cast<int>(planned.size());
  int index = 0;
  for (const Planned& plan : planned) {
    ++index;
    if (jobBatchCancelled()) {
      stopped = true;
      break;
    }
    setJobBatchStage(tr("Inserting %1 (%2 of %3)").arg(plan.name).arg(index).arg(total));
    QJsonObject command =
        cmd("insert_component", {{QStringLiteral("path"), plan.path}, {QStringLiteral("link"), plan.linked}});
    // The first that goes into an empty component grounded as the base
    // (mitcad#5831); a refused one leaves that to the next.
    command.insert(QStringLiteral("ground_first"), true);
    if (!base.isEmpty()) {
      command.insert(QStringLiteral("base"), base);
    }
    if (!plan.row.isEmpty()) {
      command.insert(QStringLiteral("config"), plan.row);
    }
    if (plan.copyIntoProject) {
      command.insert(QStringLiteral("copy_into_project"), true);
    }
    // Dropped from the Projects panel (mitcad#5418): the first that goes
    // in at the drop, the others beside it.
    if (at.isObject() && inserted.isEmpty()) {
      command.insert(QStringLiteral("transform"), at);
    }
    QJsonObject result;
    if (!runModelCommand(command, &result)) {
      if (m_lastCancelled) {
        stopped = true;
        break;
      }
      qWarning().noquote() << QStringLiteral("Insert Component: %1 not inserted: %2")
                                  .arg(logname::file(plan.name), logname::text(m_lastError));
      failed << plan.name;
      continue;
    }
    for (const QJsonValue& value : result.value(QStringLiteral("copied")).toArray()) {
      const QJsonObject copy = value.toObject();
      qInfo().noquote() << QStringLiteral("Insert Component: copied %1 into the project as %2")
                               .arg(logname::file(QFileInfo(copy.value(QStringLiteral("from")).toString()).fileName()),
                                    QDir(QFileInfo(copyFolder).absolutePath())
                                        .relativeFilePath(copy.value(QStringLiteral("to")).toString()));
    }
    qInfo().noquote() << QStringLiteral("Inserted component %1 (%2) from %3")
                             .arg(result.value(QStringLiteral("name")).toString(),
                                  plan.linked ? QStringLiteral("linked") : QStringLiteral("copy"),
                                  logname::file(plan.name));
    placeBesideInserted(result.value(QStringLiteral("occurrence")).toString(), right,
                        QStringLiteral("Insert Component"), plan.name);
    inserted << plan.name;
    if (plan.copyIntoProject) {
      copied << plan.name;
    }
  }
  endJobBatch();
  const auto count = static_cast<int>(inserted.size());
  if (count > 1 && undoDepth() > depth + 1) {
    const QString label = tr("Insert %n components", nullptr, count);
    runCommand(cmd("merge_undo", {{QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}));
    qInfo().noquote() << QStringLiteral("Insert Component: one undo step: %1").arg(label);
  }
  qInfo().noquote() << QStringLiteral("Insert Component: %1 of %2 designs in: %3%4%5")
                           .arg(count)
                           .arg(paths.size())
                           .arg(inserted.isEmpty() ? QStringLiteral("none")
                                : logname::file(inserted).join(QStringLiteral(", ")),
                                failed.isEmpty() ? QString()
                                                 : QStringLiteral("; not in: %1")
                                                     .arg(logname::file(failed).join(QStringLiteral(", "))),
                                stopped ? QStringLiteral("; stopped") : QString());
  // Dropped at a face, the view stays as a single drop leaves it.
  if (count > 0 && !at.isObject()) {
    m_viewer->fitAll();
  }
  if (!copied.isEmpty()) {
    showStatus(copiedAndLinkedStatus(copied, inProject), NoticeLevel::Information);
  }
  if (stopped && count < total) {
    showStatus(tr("Insert Component stopped: the designs after the canceled one were not inserted."),
               NoticeLevel::Information);
  }
  tellRefused();
}

void MainWindow::startF3dImport(const QString& path, const QJsonObject& rerun, bool ask) {
  if (m_import) {
    showError(tr("An import is running."));
    return;
  }
  // A file of an import into this design (mitcad#1894): inserted as a
  // component when it is in, not opened as the document.
  const std::shared_ptr<DesignImportBatch> batch = rerun.isEmpty() ? m_designImport : nullptr;
  // A new import of a design: nothing decided about its deviating results
  // yet (mitcad#379).
  if (rerun.isEmpty() && !batch) {
    m_deviationsPath = path;
    m_deviationsDeclined.clear();
    m_deviationsRerunFrom = -1;
  }
  // The import runs to its end, or until its dialog stops it (T1e; the
  // time limit that Preferences once had, import/timeLimit, is not read).
  m_import = new F3dImport(path, this);
  if (!rerun.isEmpty()) {
    m_import->setOptions(rerun);
  } else if (fileKind(path) == FileKind::Dwg && drawings::takeDraftRecover(path)) {
    // A damaged .dwg read with Recover (mitcad#5229): its 2D content by
    // drafting_import_dwg's `recover` in the import process.
    m_import->setOptions(QJsonObject{{QStringLiteral("recover"), true}});
  }
  m_import->setAskChoices(ask);
  // Its end reads or replaces the design, or shows a message over it: once
  // no job holds the model (mitcad#6319). Until then the import counts as
  // running, and the results it handed over stay.
  m_import->setDelivery([this, name = QFileInfo(path).fileName()](QObject* context, std::function<void()> tell) {
    if (!modelHeld()) {
      tell();
      return;
    }
    qInfo().noquote() << QStringLiteral("Import of %1 waits until the model is idle").arg(logname::file(name));
    whenIdle(context, [name, tell = std::move(tell)] {
      qInfo().noquote() << QStringLiteral("Import of %1 goes on: the model is idle").arg(logname::file(name));
      tell();
    });
  });
  if (batch) {
    // One progress dialog for the batch: the one before's, kept shown
    // while more files follow.
    const auto count = static_cast<int>(batch->paths.size());
    m_import->setBatch(batch->next, count);
    m_import->setKeepProgress(batch->next < count);
    m_import->adoptProgress(batch->progress.data());
    batch->progress = nullptr;
    if (batch->preserveHistory) {
      m_import->setPreserveHistory(*batch->preserveHistory);
    }
  }
  connect(m_import, &F3dImport::finished, this,
          [this, path, batch](bool ok, const QByteArray& project, const QJsonObject& result, const QString& error) {
            const QString name = QFileInfo(path).fileName();
            if (batch) {
              // Into this design (mitcad#1894): its progress dialog for the
              // next file, then the design inserted.
              if (m_import) {
                batch->progress = m_import->takeProgress();
                if (!batch->preserveHistory) {
                  batch->preserveHistory = m_import->preserveHistory();
                }
              }
              m_import.clear();
              if (batch != m_designImport) {
                // (The batch ended meanwhile.)
                if (batch->progress) {
                  batch->progress->hide();
                  batch->progress->deleteLater();
                }
                return;
              }
              if (!ok) {
                if (error.isEmpty()) {
                  finishDesignImport(tr("Import of %1 canceled.").arg(name), true);
                } else {
                  qWarning().noquote() << QStringLiteral("Import of %1 failed: %2")
                                              .arg(logname::file(name), logname::text(error));
                  finishDesignImport(
                      tr("Could not import %1:\n%2").arg(QDir::toNativeSeparators(path), error));
                }
                return;
              }
              insertImportedDesign(path, project, result);
              return;
            }
            // (The import's object goes once this returns: no import runs
            // from now on, and one may start again, mitcad#379.)
            const QJsonObject options = m_import ? m_import->options() : QJsonObject();
            // (Its folder lasts while the import's object does: until this
            // returns.)
            const QString handedOver = m_import ? m_import->handedOverResults() : QString();
            m_import.clear();
            if (!ok) {
              if (error.isEmpty()) {
                showHint(tr("Import of %1 canceled.").arg(name));
                return;
              }
              // A .dwg the reader refuses: Recover offered, the reason with
              // it (mitcad#5229), unless this was Recover already.
              if (fileKind(path) == FileKind::Dwg && !options.value(QStringLiteral("recover")).toBool()) {
                qWarning().noquote() << QStringLiteral("Import of %1 failed: %2")
                                            .arg(logname::file(name), logname::text(error));
                if (offerDraftRecover(path, error)) {
                  return;
                }
              }
              const QString message = tr("Could not import %1:\n%2").arg(QDir::toNativeSeparators(path), error);
              qWarning().noquote() << QStringLiteral("Import of %1 failed: %2")
                                          .arg(logname::file(name), logname::text(error));
              // An error, shown once: its dialog (mitcad#1040); the status
              // line keeps it in one line for the log.
              qDebug().noquote() << statusLogLine(NoticeLevel::Error, message.simplified());
              if (m_reports != nullptr) {
                m_reports->errorShown(message); // a crash in the kernel (mitcad#62)
              }
              sheetCritical(this, tr("Import"), message);
              return;
            }
            // The process computed the design; this one reads it, with
            // progress and cancel, and takes the results the process handed
            // over rather than evaluating the features again (mitcad#413).
            QString reason;
            const DocumentMaker read = [&](ModelJob& job) {
              job.setStage(tr("Reading the imported %1").arg(name));
              return load_document(rustStr(project));
            };
            // With its root active (mitcad#426).
            m_openingImport = true;
            const bool installed = installDocument(name, QString(), read, reason, handedOver);
            m_openingImport = false;
            if (!installed) {
              if (reason.isEmpty()) {
                qInfo().noquote() << QStringLiteral("Opening the imported %1 cancelled").arg(logname::file(name));
                showHint(tr("Import of %1 canceled.").arg(name));
              } else {
                qWarning().noquote()
                    << QStringLiteral("Import of %1 failed: the imported design was not read: %2")
                           .arg(logname::file(name), logname::text(reason));
                sheetWarning(this, tr("Import"), tr("Could not read the imported design:\n%1").arg(reason));
              }
              return;
            }
            m_documentName = QFileInfo(path).completeBaseName();
            // The file it came from, for Send Feedback (mitcad#4670).
            noteImportedFrom(path, result);
            // Not saved anywhere yet: a design read is modified until it
            // is marked saved (P8), so closing it asks, and autosave
            // keeps it at once (a long import is not to be lost).
            updateWindowTitle();
            m_autosave->saveSoon();
            addRecentFile(path);
            const int bodies = static_cast<int>(queryArray(QStringLiteral("bodies")).size());
            const QString stop = importStop(result);
            qInfo().noquote() << QStringLiteral("Imported %1: %2 bodies; items %3%4")
                                     .arg(logname::file(name))
                                     .arg(bodies)
                                     .arg(importCounts(result))
                                     .arg(stop.isEmpty() ? QString() : QStringLiteral("; stopped %1").arg(stop));
            // The components the import made, with their bodies (an .rvt
            // project's levels, mitcad#274).
            const QJsonArray components = queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                              .value(QStringLiteral("components"))
                                              .toArray();
            if (components.size() > 1) {
              QStringList made;
              for (const QJsonValue& value : components) {
                const QJsonObject c = value.toObject();
                made << QStringLiteral("%1 (%2 bodies)")
                            .arg(c.value(QStringLiteral("name")).toString())
                            .arg(c.value(QStringLiteral("bodies")).isArray()
                                     ? static_cast<int>(c.value(QStringLiteral("bodies")).toArray().size())
                                     : c.value(QStringLiteral("bodies")).toInt());
              }
              qInfo().noquote() << QStringLiteral("Imported %1: components %2")
                                       .arg(logname::file(name), made.join(QStringLiteral(", ")));
            }
            // An assembly's components (mitcad#507): each one's features
            // (a part's replayed timeline, or its stored bodies' base
            // feature) and bodies, with MITCAD_LOG_VOLUMES their volume.
            if (QFileInfo(path).suffix().compare(QStringLiteral("iam"), Qt::CaseInsensitive) == 0) {
              const QJsonObject volumes = bodyVolumes(*this);
              for (qsizetype i = 1; i < components.size(); ++i) {
                const QJsonObject c = components.at(i).toObject();
                const QJsonArray uids = c.value(QStringLiteral("bodies")).toArray();
                double volume = 0.0;
                for (const QJsonValue& uid : uids) {
                  volume += volumes.value(uid.toString()).toObject().value(QStringLiteral("volume")).toDouble();
                }
                qInfo().noquote() << QStringLiteral("Imported %1: component %2: %3 features, %4 bodies%5")
                                         .arg(logname::file(name), c.value(QStringLiteral("name")).toString())
                                         .arg(c.value(QStringLiteral("features")).toArray().size())
                                         .arg(uids.size())
                                         .arg(volumes.isEmpty() ? QString()
                                                                : QStringLiteral(", volume %1 mm3").arg(volume, 0, 'f', 6));
              }
            }
            // The documents the design refers to (mitcad#196).
            const QJsonArray references = result.value(QStringLiteral("report"))
                                              .toObject()
                                              .value(QStringLiteral("designs"))
                                              .toArray()
                                              .first()
                                              .toObject()
                                              .value(QStringLiteral("references"))
                                              .toArray();
            if (!references.isEmpty()) {
              QStringList statuses;
              for (const QJsonValue& reference : references) {
                const QJsonObject r = reference.toObject();
                statuses << QStringLiteral("%1 %2").arg(r.value(QStringLiteral("name")).toString(),
                                                        r.value(QStringLiteral("status")).toString());
              }
              qInfo().noquote() << QStringLiteral("Imported %1: documents referred to: %2")
                                       .arg(logname::file(name), statuses.join(QStringLiteral(", ")));
            }
            // Its warnings as every import's (mitcad#1040): the outcomes
            // that left something out, with their count; the details in
            // the report.
            QStringList warned = resultWarnings(result);
            if (!stop.isEmpty()) {
              warned.prepend(importPreservedHistory(result)
                                 ? tr("stopped early, the rest kept its places in the timeline without a result")
                                 : tr("stopped early, the rest came in as the file's bodies"));
            }
            // A drawing's 2D content as a drawing of the design
            // (mitcad#4752; its notes are among the warnings): logged as a
            // DXF file's; a drawing with only 2D content opens as one,
            // without the 3D import's report.
            const QJsonObject drawing2d = result.value(QStringLiteral("drawing_2d")).toObject();
            if (!drawing2d.isEmpty()) {
              qInfo().noquote() << QStringLiteral("Opened %1 as the drawing %2: %3 entities read, %4 not read, "
                                                  "%5 warnings")
                                       .arg(logname::file(name), drawing2d.value(QStringLiteral("name")).toString())
                                       .arg(drawing2d.value(QStringLiteral("entities")).toInt())
                                       .arg(drawing2d.value(QStringLiteral("refused")).toInt())
                                       .arg(drawing2d.value(QStringLiteral("warnings")).toArray().size());
              // Its external references (mitcad#5192; those not found
              // are among the warnings).
              qInfo().noquote() << drawings::draftXrefOpenLog(logname::file(name), drawing2d);
              // Its regions whose body MitCad cannot read (mitcad#5317;
              // their count is among the warnings): their handles.
              if (const QString unread = unreadRegionsLog(logname::file(name), drawing2d); !unread.isEmpty()) {
                qInfo().noquote() << unread;
              }
              // Read with Recover (mitcad#5229): what was mended, in words,
              // first among the warnings.
              if (const QString recovered = noteDraftRecovered(name, drawing2d); !recovered.isEmpty()) {
                warned.prepend(recovered);
              }
            }
            if (!drawing2d.isEmpty() && bodies == 0) {
              showDone(*this, tr("Opened %1 as a drawing.").arg(name), warned,
                       QStringLiteral("Import of %1").arg(name), QStringList(), QJsonArray(),
                       importMissingFiles(result, path));
              return;
            }
            // An assembly's components placed very far away (mitcad#7093).
            const bool assembly =
                result.value(QStringLiteral("report")).toObject().value(QStringLiteral("format")).toString() ==
                QLatin1String("iam");
            showDone(*this, tr("Imported %1.").arg(name), warned, QStringLiteral("Import of %1").arg(name),
                     QStringList(),
                     assembly ? noticePlaces(result.value(QStringLiteral("notices")).toArray()) : QJsonArray(),
                     importMissingFiles(result, path));
            showImportReport(this, name, result, bodies);
            // Items whose results deviate from the file's (mitcad#379):
            // asked once the report is closed, with the design in view.
            if (stop.isEmpty()) {
              afterEventWhenIdle(*this, this,
                                 [this, path, result, options] { offerDeviations(path, result, options); });
            }
          });
  m_import->start();
}

void MainWindow::noteImportedFrom(const QString& path, const QJsonObject& result) {
  m_importedFrom = QFileInfo(path).absoluteFilePath();
  m_importedFiles = report::ImportedFile{m_importedFrom, report::importHadErrors(result)};
  // An assembly's parts (mitcad#7096).
  report::setImportedFiles(m_importedFiles, result);
  // By its kind: the file's name is in the import's own lines already.
  qInfo().noquote() << QStringLiteral("Imported from a .%1 file, errors %2")
                           .arg(QFileInfo(path).suffix().toLower(),
                                m_importedFiles.errors ? QStringLiteral("yes") : QStringLiteral("no"));
}

void MainWindow::offerDeviations(const QString& path, const QJsonObject& result, QJsonObject options) {
  if (m_import || path != m_deviationsPath) {
    return;
  }
  const QString name = QFileInfo(path).fileName();
  // The items not decided yet, and those replayed on a result kept since.
  std::vector<DeviationRow> rows;
  for (const DeviationRow& row : deviationRows(result)) {
    const bool replayed = m_deviationsRerunFrom >= 0 && row.index > m_deviationsRerunFrom;
    if (!m_deviationsDeclined.contains(row.index) || replayed) {
      rows.push_back(row);
    }
  }
  if (rows.empty()) {
    return;
  }
  const auto highlight = [this](const DeviationRow* row) {
    Selection faces;
    if (row != nullptr) {
      for (const QJsonValue& value : row->faces) {
        const QJsonObject face = value.toObject();
        const QString body = face.value(QStringLiteral("body")).toString();
        SelectionItem item;
        item.kind = SelectKind::Face;
        item.owner = body;
        item.name = face.value(QStringLiteral("face")).toString();
        item.occurrence = placingOccurrence(body.section(QLatin1Char('.'), 0, 0));
        faces.append(item);
      }
    }
    setSelection(faces);
  };
  const QSet<qint64> keep = askDeviations(this, name, rows, highlight);
  for (const DeviationRow& row : rows) {
    if (!keep.contains(row.index)) {
      m_deviationsDeclined.insert(row.index, true);
    }
  }
  if (keep.isEmpty()) {
    return;
  }
  // The items kept so far and those kept now: the import runs again with
  // them, the items after the first kept now replayed on its result.
  QJsonArray accepted = options.value(QStringLiteral("accept_deviations")).toArray();
  qint64 first = -1;
  for (const qint64 index : keep) {
    accepted.append(static_cast<double>(index));
    first = first < 0 ? index : std::min(first, index);
  }
  options.insert(QStringLiteral("accept_deviations"), accepted);
  m_deviationsRerunFrom = first;
  qInfo().noquote() << QStringLiteral("Import of %1 runs again keeping %2 items parametric").arg(logname::file(name))
                           .arg(accepted.size());
  startF3dImport(path, options);
}

// ---------------------------------------------------------------------------
// Design files of other formats into the open design (mitcad#1894)

void MainWindow::importDesignsIntoDesign(const QStringList& paths, bool linked, const QJsonValue& at) {
  if (paths.isEmpty()) {
    return;
  }
  if (m_import || m_designImport) {
    showError(tr("An import is running."));
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  auto batch = std::make_shared<DesignImportBatch>();
  batch->paths = paths;
  // Linked only into a saved design of a project with versions: the file
  // goes next to it.
  batch->linked = linked && m_project.hasHistory() && !m_filePath.isEmpty();
  batch->at = at;
  beforeCountedSteps();
  batch->depth = undoDepth();
  if (!batch->linked && !batch->copies.isValid()) {
    showError(tr("No temporary directory for the import."));
    return;
  }
  m_designImport = batch;
  qInfo().noquote() << QStringLiteral("Import into this design: %1 file(s), %2%3")
                           .arg(paths.size())
                           .arg(batch->linked ? QStringLiteral("linked") : QStringLiteral("copies"),
                                at.isObject() ? QStringLiteral(", the first at the drop point") : QString());
  importNextDesign();
}

void MainWindow::importNextDesign() {
  const std::shared_ptr<DesignImportBatch> batch = m_designImport;
  if (!batch) {
    return;
  }
  if (batch->next >= batch->paths.size()) {
    finishDesignImport(QString());
    return;
  }
  const QString path = batch->paths.at(batch->next);
  ++batch->next;
  // Its choices asked as Import's (an .iam assembly's parts with their
  // history, mitcad#507).
  startF3dImport(path, QJsonObject(), true);
}

void MainWindow::insertImportedDesign(const QString& path, const QByteArray& design, const QJsonObject& result) {
  const std::shared_ptr<DesignImportBatch> batch = m_designImport;
  if (!batch) {
    return;
  }
  // The next file once this one is in, from the event loop (the import
  // that finished is still ending).
  const auto next = qScopeGuard([this] { afterEventWhenReadable(*this, this, [this] { importNextDesign(); }); });
  const QString name = QFileInfo(path).fileName();
  const QString stem = QFileInfo(path).completeBaseName();
  // The imported design as a design file, named after the imported file,
  // as its component is: in the project next to the open design, linked
  // (another name when that one is taken), or a temporary copy.
  QString file;
  QString base;
  if (batch->linked) {
    const QDir folder = QFileInfo(editedDesignFile()).absoluteDir();
    file = folder.filePath(QStringLiteral("%1.mitcad").arg(stem));
    for (int n = 2; QFileInfo::exists(file); ++n) {
      file = folder.filePath(QStringLiteral("%1 (%2).mitcad").arg(stem).arg(n));
    }
    base = folder.absolutePath();
  } else {
    const QString folder = batch->copies.filePath(QString::number(batch->next));
    QDir().mkpath(folder);
    file = QDir(folder).filePath(QStringLiteral("%1.mitcad").arg(stem));
  }
  QSaveFile out(file);
  if (!out.open(QIODevice::WriteOnly) || out.write(design) != design.size() || !out.commit()) {
    qWarning().noquote() << QStringLiteral("Import into this design: %1 not written to %2: %3")
                                .arg(logname::file(name), logname::file(file), out.errorString());
    batch->failed << tr("%1: the imported design could not be written").arg(name);
    return;
  }
  QJsonObject command = cmd("insert_component", {{QStringLiteral("path"), file}, {QStringLiteral("link"), batch->linked}});
  // The first in an empty component grounded as the base (mitcad#5831).
  command.insert(QStringLiteral("ground_first"), true);
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  // The first where it was dropped.
  if (batch->inserted.isEmpty() && batch->at.isObject()) {
    command.insert(QStringLiteral("transform"), batch->at);
  }
  QJsonObject inserted;
  if (!runModelCommand(command, &inserted)) {
    qWarning().noquote() << QStringLiteral("Import into this design: %1 not inserted: %2")
                                .arg(logname::file(name), logname::text(m_lastError));
    batch->failed << QStringLiteral("%1: %2").arg(name, m_lastError);
    if (batch->linked) {
      QFile::remove(file); // nothing links it
    }
    return;
  }
  const QString occurrence = inserted.value(QStringLiteral("occurrence")).toString();
  const QString component = inserted.value(QStringLiteral("component")).toString();
  const QString componentName = inserted.value(QStringLiteral("name")).toString();
  // Beside what came in before it, along X, so that they do not overlap.
  placeBesideInserted(occurrence, batch->right, QStringLiteral("Import into this design"), name);
  // Its features (the history it came with) and bodies, for the log.
  int features = 0;
  try {
    const QJsonArray components = queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                      .value(QStringLiteral("components"))
                                      .toArray();
    for (const QJsonValue& value : components) {
      const QJsonObject c = value.toObject();
      if (c.value(QStringLiteral("uid")).toString() == component) {
        features = static_cast<int>(c.value(QStringLiteral("features")).toArray().size());
      }
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("components: %1").arg(logname::text(errorText(e)));
  }
  const int bodies = static_cast<int>(inserted.value(QStringLiteral("bodies")).toArray().size());
  batch->inserted << name;
  batch->reports.push_back({name, result, bodies, importMissingFiles(result, path)});
  qInfo().noquote() << QStringLiteral("Imported %1 into this design as component %2 (%3): %4 bodies, %5 features%6")
                           .arg(logname::file(name), componentName,
                                batch->linked ? QStringLiteral("linked") : QStringLiteral("copy"))
                           .arg(bodies)
                           .arg(features)
                           .arg(batch->linked ? QStringLiteral(", saved as %1")
                           .arg(logname::file(QFileInfo(file).fileName()))
                                              : QString());
}

void MainWindow::placeBesideInserted(const QString& occurrence, std::optional<double>& right, const QString& what,
                                     const QString& name) {
  // Its placed bodies' box from 10 mm past theirs (mitcad#1894; Insert
  // Component of several designs, mitcad#5090).
  double low = std::numeric_limits<double>::infinity();
  double high = -std::numeric_limits<double>::infinity();
  try {
    const QJsonArray instances = query({{QStringLiteral("query"), QStringLiteral("instances")},
                                        {QStringLiteral("properties"), true}})
                                     .toArray();
    for (const QJsonValue& value : instances) {
      const QJsonObject instance = value.toObject();
      if (!instance.value(QStringLiteral("path")).toArray().contains(QJsonValue(occurrence))) {
        continue;
      }
      const QJsonObject box = instance.value(QStringLiteral("bbox")).toObject();
      if (box.isEmpty()) {
        continue;
      }
      low = std::min(low, box.value(QStringLiteral("min")).toArray().at(0).toDouble());
      high = std::max(high, box.value(QStringLiteral("max")).toArray().at(0).toDouble());
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("%1: the box of %2 not known: %3")
                                .arg(what, logname::file(name), logname::text(errorText(e)));
  }
  if (low > high) {
    return;
  }
  if (right) {
    const double move = *right + kImportGapMm - low;
    // Along the design's X, given in the active component's coordinates
    // (its occurrence is placed there, at the identity until now).
    gp_Trsf active;
    try {
      active = activePlacement(queryObject({{QStringLiteral("query"), QStringLiteral("components")}}));
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("components: %1").arg(logname::text(errorText(e)));
    }
    const gp_Vec local = gp_Vec(move, 0.0, 0.0).Transformed(active.Inverted());
    const QJsonObject placed =
        cmd("set_occurrence_transform",
            {{QStringLiteral("occurrence"), occurrence},
             {QStringLiteral("transform"),
              QJsonObject{{QStringLiteral("translation"), QJsonArray{local.X(), local.Y(), local.Z()}}}}});
    if (runModelCommand(placed)) {
      low += move;
      high += move;
    } else {
      qWarning().noquote() << QStringLiteral("%1: %2 not moved beside the others: %3")
                                  .arg(what, logname::file(name), logname::text(m_lastError));
    }
  }
  right = right ? std::max(*right, high) : high;
}

void MainWindow::finishDesignImport(const QString& stopped, bool cancelled) {
  const std::shared_ptr<DesignImportBatch> batch = m_designImport;
  m_designImport.reset();
  if (!batch) {
    return;
  }
  if (batch->progress) {
    batch->progress->hide();
    batch->progress->deleteLater();
  }
  const auto count = static_cast<int>(batch->inserted.size());
  // The whole import one undo step.
  if (count > 0 && undoDepth() > batch->depth) {
    const QString label =
        count == 1 ? tr("Import %1").arg(batch->inserted.first()) : tr("Import %n files", nullptr, count);
    runCommand(cmd("merge_undo", {{QStringLiteral("depth"), batch->depth}, {QStringLiteral("label"), label}}));
    m_viewer->fitAll();
  }
  qInfo().noquote() << QStringLiteral("Import into this design: %1 of %2 file(s) in%3%4")
                           .arg(count)
                           .arg(batch->paths.size())
                           .arg(batch->failed.isEmpty()
                                    ? QString()
                                    : QStringLiteral("; not in: %1")
                                        .arg(logname::file(batch->failed).join(QStringLiteral("; "))),
                                stopped.isEmpty() ? QString() : QStringLiteral("; stopped: %1").arg(stopped.simplified()));
  // Its warnings as every import's (mitcad#1040): those of the files that
  // came in and the files that did not.
  QStringList warnings;
  QStringList missing;
  for (const DesignImportBatch::Report& report : batch->reports) {
    missing << report.missing;
    for (const QString& warning : resultWarnings(report.result)) {
      warnings << QStringLiteral("%1: %2").arg(report.name, warning);
    }
  }
  warnings << batch->failed;
  if (count > 0) {
    showDone(*this,
             count == 1 ? tr("Imported %1 into this design.").arg(batch->inserted.first())
                        : tr("Imported %n files into this design.", nullptr, count),
             warnings, QStringLiteral("Import into this design"), QStringList(), QJsonArray(), missing);
  }
  if (cancelled) {
    showHint(stopped);
  } else if (!stopped.isEmpty()) {
    sheetCritical(this, tr("Import"), stopped);
  } else if (count == 0 && !batch->failed.isEmpty()) {
    sheetWarning(this, tr("Import"),
                 tr("Could not import into this design:\n%1").arg(batch->failed.join(QLatin1Char('\n'))));
  }
  // Each file's import report, one after another, once the design shows
  // what came in.
  const std::vector<DesignImportBatch::Report> reports = batch->reports;
  if (!reports.empty()) {
    afterEventWhenIdle(*this, this, [this, reports] {
      for (const DesignImportBatch::Report& report : reports) {
        showImportReport(this, report.name, report.result, report.bodies);
      }
    });
  }
}

// ---------------------------------------------------------------------------
// Export

void MainWindow::exportFile(const QString& given) { exportFileOf(given, m_selection); }

// Export… of a body's or a component's context menu (mitcad#2298), in the
// Browser or the view: File › Export's dialog for the items the menu was
// opened on (the rows selected with its own, as Save as Mesh… takes them).
void MainWindow::exportItems(const Selection& items) { exportFileOf(QString(), items); }

QString MainWindow::exportBlocked(const Selection& items) const {
  return exportBodies(items).isEmpty() ? tr("There are no bodies to export") : QString();
}

// The design's print plates a 3MF file can carry (mitcad#1679), and the
// slicer Send to Slicer would write them for: the design's.
ExportPlates MainWindow::exportPlates() const {
  ExportPlates plates;
  if (printPlateCount() > 0) {
    try {
      const QJsonObject answer = queryObject({{QStringLiteral("query"), QStringLiteral("print_plates")}});
      for (const QJsonValue& value : answer.value(QStringLiteral("plates")).toArray()) {
        const QJsonObject plate = value.toObject();
        plates.plates.append(
            {plate.value(QStringLiteral("id")).toString(), plate.value(QStringLiteral("name")).toString()});
      }
    } catch (const std::exception& e) {
      qWarning().noquote()
          << QStringLiteral("Export: the print plates could not be read: %1")
                 .arg(logname::text(QString::fromUtf8(e.what())));
    }
    if (!plates.plates.isEmpty()) {
      plates.dialect = designDialect();
    }
  }
  return plates;
}

// The coordinate systems the bodies can be written in (mitcad#1775).
QVector<QPair<QString, QString>> MainWindow::exportFrames() const {
  QVector<QPair<QString, QString>> frames;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (feature.type == QStringLiteral("coordinate_system") && feature.isActive() && feature.succeeded()) {
      frames.append({feature.uid, feature.name});
    }
  }
  return frames;
}

void MainWindow::exportFileOf(const QString& given, const Selection& items) {
  QVector<QPair<QString, QString>> sketches;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (feature.isSketch() && feature.isActive()) {
      sketches.append({feature.uid, feature.name});
    }
  }
  QString sketch = given;
  if (sketch.isEmpty() && m_mode == Mode::Sketch) {
    sketch = m_sketch->uid();
  }
  if (sketch.isEmpty() && !items.isEmpty()) {
    sketch = sketchOf(items.first());
  }
  // The bodies "Selected bodies" writes: bodies, those of faces, edges and
  // vertices, and a component's where its occurrence places them
  // (mitcad#2298).
  const QStringList selected = exportBodies(items);
  const QString base = m_filePath.isEmpty() ? documentName() : QFileInfo(m_filePath).completeBaseName();
  // Named as Save As Mesh names its file (mitcad#1164): the selected body,
  // the selected component, else the design; askExport adds the extension
  // of the type it starts with (the last export's, or DXF for a sketch).
  // A sketch's context-menu Export DXF… names it after the sketch.
  const QString suggested = QDir(exportStartFolder(fileDialogDirectory()))
                                .filePath(safeFileName(given.isEmpty() ? exportName(items) : featureName(given)));
  const ExportPlates plates = exportPlates();
  const QVector<QPair<QString, QString>> frames = exportFrames();
  // The other kinds of file (mitcad#2628): a snapshot, the timeline as a
  // script, the open drawing's formats (its PDF first while it is open).
  const QVector<QPair<QString, QString>> others = otherExports();
  const QString startOther =
      drawingOpen() && !others.isEmpty() && others.first().first.startsWith(QLatin1String("drawing."))
          ? others.first().first
          : QString();
  // The bodies the design shows (mitcad#3191), as the model's `visible`
  // export writes them: each body with a shown placement, visible and,
  // while Isolate is on, in the isolation (mitcad#4280: the `instances`
  // query's `shown` lists only those, the export's own rule); without a
  // wing that is only its structure's reference (mitcad#7196).
  QSet<QString> visible;
  try {
    const QJsonArray shown =
        query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("shown"), true}})
            .toArray();
    for (const QJsonValue& value : shown) {
      if (!value.toObject().value(QStringLiteral("reference")).toBool()) {
        visible.insert(value.toObject().value(QStringLiteral("body")).toString());
      }
    }
  } catch (const std::exception& e) {
    qWarning().noquote()
        << QStringLiteral("Export: the visible bodies could not be read: %1")
               .arg(logname::text(QString::fromUtf8(e.what())));
  }
  // The design's Display States (mitcad#5547), each with the bodies it
  // shows as the model works them out without applying it: what Visible
  // bodies writes by that state.
  QVector<QPair<QString, int>> displayStates;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("display_states"))) {
      const QString name = value.toObject().value(QStringLiteral("name")).toString();
      QSet<QString> shownByState;
      const QJsonArray instances = query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")},
                                                     {QStringLiteral("display_state"), name}})
                                       .toArray();
      for (const QJsonValue& instance : instances) {
        if (!instance.toObject().value(QStringLiteral("reference")).toBool()) {
          shownByState.insert(instance.toObject().value(QStringLiteral("body")).toString());
        }
      }
      displayStates.append({name, static_cast<int>(shownByState.size())});
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Export: the display states could not be read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  // The design's annotations (mitcad#7236), for a STEP AP242 file.
  ExportAnnotations annotations;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("annotations"))) {
      const bool shownOne = value.toObject().value(QStringLiteral("visible")).toBool(true);
      ++(shownOne ? annotations.shown : annotations.hidden);
    }
  } catch (const std::exception& e) {
    qWarning().noquote()
        << QStringLiteral("Export: the annotations could not be read: %1").arg(logname::text(errorText(e)));
  }
  const std::optional<ExportChoice> choice = askExport(
      this, suggested, static_cast<int>(selected.size()), static_cast<int>(visible.size()), sketches, sketch,
      !m_snapshot.occurrences.isEmpty(), lengthUnit(), plates, frames, others, startOther, displayStates,
      annotations);
  if (!choice) {
    return;
  }
  if (!choice->other.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Export: handed to %1").arg(choice->other);
    trigger(choice->other);
    return;
  }
  rememberDialogFolder(DialogGroup::Export, choice->path);
  if (choice->format == QStringLiteral("html")) {
    // A web page (mitcad#423, web/WebPage.hpp): the visible bodies meshed
    // within the refinement's tolerances (as STL and OBJ), the viewer and
    // the design in one file; its size in the log and the status bar.
    const io::Refinement refinement = choice->refinement == QLatin1String("low")    ? io::Refinement::Low
                                      : choice->refinement == QLatin1String("high") ? io::Refinement::High
                                                                                    : io::Refinement::Medium;
    const io::MeshOptions tolerance = io::MeshOptions::from(refinement);
    web::PageOptions options;
    options.linearDeflection = tolerance.linear_deflection;
    options.angularDeflection = tolerance.angular_deflection;
    options.title = base;
    options.designFolder = documentFolder();
    options.followIsolate = true; // what the view shows (mitcad#4280)
    web::PageResult page;
    {
      const WaitCursor wait(QStringLiteral("Export web page"));
      page = web::writePage(model(), choice->path, options);
    }
    if (!page.ok) {
      qWarning().noquote() << QStringLiteral("Export of %1 failed: %2").arg(choice->path, logname::text(page.error));
      sheetCritical(this, tr("Export"), tr("Could not export:\n%1").arg(page.error));
      return;
    }
    qInfo().noquote() << QStringLiteral("Exported %1: html, %2 body(ies), %3 bytes")
                             .arg(choice->path)
                             .arg(page.bodies)
                             .arg(page.bytes);
    // Its warnings as every export's (mitcad#1040).
    showDone(*this,
             tr("Exported %1 (%n body(ies), %2).", nullptr, page.bodies)
                 .arg(QDir::toNativeSeparators(choice->path), QLocale().formattedDataSize(page.bytes)),
             page.warnings, QStringLiteral("Export"));
    return;
  }
  if (choice->format == QStringLiteral("glb") || choice->format == QStringLiteral("gltf")) {
    // A glTF file (mitcad#1826, web/GltfExport.hpp): the web page's
    // writer, the bodies (visible, or those selected) meshed within the
    // refinement's tolerances, the component tree as nested nodes.
    const io::Refinement refinement = choice->refinement == QLatin1String("low")    ? io::Refinement::Low
                                      : choice->refinement == QLatin1String("high") ? io::Refinement::High
                                                                                    : io::Refinement::Medium;
    const io::MeshOptions tolerance = io::MeshOptions::from(refinement);
    web::GltfOptions options;
    options.linearDeflection = tolerance.linear_deflection;
    options.angularDeflection = tolerance.angular_deflection;
    options.binary = choice->format == QStringLiteral("glb");
    options.title = base;
    options.designFolder = documentFolder();
    options.followIsolate = true; // what the view shows (mitcad#4280)
    if (choice->selectedOnly) {
      options.bodies = selected;
      // Only the occurrences picked (mitcad#4107).
      const QJsonObject picked = selectionExportOccurrences(items);
      for (auto body = picked.begin(); body != picked.end(); ++body) {
        QStringList paths;
        for (const QJsonValue& path : body.value().toArray()) {
          paths << path.toString();
        }
        options.occurrences.insert(body.key(), paths);
      }
    }
    web::GltfResult written;
    {
      WaitCursor wait(QStringLiteral("Export glTF"));
      options.confirmOverwrite = [this, &wait](const QStringList& files) {
        wait.release();
        return confirmExportOverwrite(this, files);
      };
      written = web::writeGltf(model(), choice->path, options);
    }
    if (written.cancelled) {
      return;
    }
    if (!written.ok) {
      qWarning().noquote() << QStringLiteral("Export of %1 failed: %2").arg(choice->path, logname::text(written.error));
      sheetCritical(this, tr("Export"), tr("Could not export:\n%1").arg(written.error));
      return;
    }
    qInfo().noquote() << QStringLiteral("Exported %1: %2, %3 body(ies), %4 triangles, %5 file(s), %6 bytes")
                             .arg(choice->path, choice->format)
                             .arg(written.bodies)
                             .arg(written.triangles)
                             .arg(written.files.size())
                             .arg(written.bytes);
    // Its warnings as every export's (mitcad#1040).
    showDone(*this,
             tr("Exported %1 (%n body(ies), %2).", nullptr, written.bodies)
                 .arg(QDir::toNativeSeparators(choice->path), QLocale().formattedDataSize(written.bytes)),
             written.warnings, QStringLiteral("Export"),
             choice->selectedOnly ? selectionLeftOut(items) : written.leftOut);
    return;
  }
  QJsonObject command;
  // A sketch's curves as wire geometry in an IGES file (mitcad#3540), in
  // the unit chosen; construction geometry left out.
  const bool sketchIges = choice->format == QStringLiteral("iges") && choice->source == QStringLiteral("sketch");
  if (choice->format == QStringLiteral("dxf")) {
    command = cmd("export_sketch", {{QStringLiteral("sketch"), choice->sketch},
                                    {QStringLiteral("path"), choice->path},
                                    {QStringLiteral("units"), choice->dxfUnit},
                                    {QStringLiteral("construction"), choice->dxfConstruction},
                                    {QStringLiteral("points"), choice->dxfPoints}});
  } else if (sketchIges) {
    command = cmd("export_sketch", {{QStringLiteral("sketch"), choice->sketch},
                                    {QStringLiteral("path"), choice->path},
                                    {QStringLiteral("units"), choice->unit}});
  } else {
    command = cmd("export", {{QStringLiteral("path"), choice->path}, {QStringLiteral("format"), choice->format}});
    // Selected bodies are added at the end, once the coordinates and the
    // plates are in the command (mitcad#4107).
    if (!choice->selectedOnly && choice->visibleOnly) {
      // Only the bodies the design shows (mitcad#3191): the hidden ones
      // left out of an STL, a 3MF or a STEP file (mitcad#7494).
      command.insert(QStringLiteral("visible"), true);
      // By a Display State, without applying it (mitcad#5547): the
      // design's display and its undo history stay as they are.
      if (!choice->displayState.isEmpty()) {
        command.insert(QStringLiteral("display_state"), choice->displayState);
        qInfo().noquote() << QStringLiteral("Export by the display state %1").arg(choice->displayState);
      }
    }
    if (choice->format == QStringLiteral("step") || choice->format == QStringLiteral("stl") ||
        choice->format == QStringLiteral("3mf")) {
      // As Export on Save keeps them in a design (mitcad#7241).
      const QJsonObject options = exportOptions(*choice);
      for (auto option = options.begin(); option != options.end(); ++option) {
        command.insert(option.key(), option.value());
      }
    }
    if (choice->format == QStringLiteral("step")) {
      // The design's annotations (mitcad#7236).
      command.insert(QStringLiteral("annotations"), choice->annotations);
      if (choice->hiddenAnnotations) {
        command.insert(QStringLiteral("hidden_annotations"), true);
      }
    }
    if (choice->format == QStringLiteral("iges")) {
      command.insert(QStringLiteral("unit"), choice->unit);
    }
    if (choice->format == QStringLiteral("obj") || choice->format == QStringLiteral("usdz") ||
        choice->format == QStringLiteral("urdf")) {
      command.insert(QStringLiteral("refinement"), choice->refinement);
    }
    if (choice->format == QStringLiteral("usdz") && !m_filePath.isEmpty()) {
      // The bodies' appearances with their textures (mitcad#123), whose
      // paths are relative to the design's folder.
      command.insert(QStringLiteral("design_folder"), QFileInfo(m_filePath).absolutePath());
    }
    if (choice->format == QStringLiteral("urdf")) {
      // The links' meshes in the colours the view shows (mitcad#2100).
      command.insert(QStringLiteral("colors"), appearanceColors(QStringList()));
      command.insert(QStringLiteral("check_existing"), true);
    }
    if (choice->format == QStringLiteral("3mf")) {
      // The parts in the colours the view shows (mitcad#13).
      command.insert(QStringLiteral("colors"), appearanceColors(choice->selectedOnly ? selected : QStringList()));
    }
    if (choice->coordinates == QStringLiteral("frame")) {
      // In a coordinate system's frame (mitcad#1775).
      command.insert(QStringLiteral("coordinates"), QJsonObject{{QStringLiteral("frame"), choice->frame}});
    } else if (!choice->coordinates.isEmpty()) {
      // Every format where the design shows the bodies, or in their
      // components' coordinates (mitcad#19).
      command.insert(QStringLiteral("coordinates"), choice->coordinates);
    }
    if (choice->selectedOnly) {
      // Selected bodies (mitcad#2298): each body only where the items were
      // picked (mitcad#4107), not at every occurrence of its component; on
      // the print bed the components picked as assembled.
      QStringList components;
      for (const SelectionItem& item : items) {
        if (item.kind == SelectKind::Component) {
          components << item.occurrence;
        }
      }
      insertSelectedBodies(command, selected, selectionExportOccurrences(items), components);
    }
  }
  QJsonObject result;
  if (!runCommand(command, &result)) {
    sheetCritical(this, tr("Export"), tr("Could not export:\n%1").arg(m_lastError));
    return;
  }
  const QJsonArray existing = result.value(QStringLiteral("existing_files")).toArray();
  if (!existing.isEmpty()) {
    const QDir folder(QFileInfo(choice->path).absolutePath());
    QStringList files;
    for (const QJsonValue& value : existing) {
      files << QDir::toNativeSeparators(folder.relativeFilePath(QFileInfo(value.toString()).absoluteFilePath()));
    }
    if (!confirmExportOverwrite(this, files)) {
      return;
    }
    command.remove(QStringLiteral("check_existing"));
    if (!runCommand(command, &result)) {
      sheetCritical(this, tr("Export"), tr("Could not export:\n%1").arg(m_lastError));
      return;
    }
  }
  QString what = choice->format == QStringLiteral("dxf")
                     ? tr("%1 entities").arg(result.value(QStringLiteral("entities")).toInt())
                 : sketchIges ? tr("%n curve(s)", nullptr, result.value(QStringLiteral("curves")).toInt())
                              : tr("%n body(ies)", nullptr,
                                   static_cast<int>(result.value(QStringLiteral("bodies")).toArray().size()));
  if (choice->format == QStringLiteral("step") || choice->format == QStringLiteral("iges")) {
    what += QStringLiteral(", ") + choice->unit;
  }
  // The annotations written as data (mitcad#7236).
  if (const QJsonObject written = result.value(QStringLiteral("annotations")).toObject(); !written.isEmpty()) {
    what += tr(", %n annotation(s)", nullptr, written.value(QStringLiteral("written")).toInt());
  }
  if (choice->format == QStringLiteral("dxf")) {
    // The unit written (mitcad#1408).
    what += tr(", in %1").arg(result.value(QStringLiteral("units")).toString(choice->dxfUnit));
    // Whether construction geometry was written (mitcad#1445).
    what += result.value(QStringLiteral("construction")).toBool(choice->dxfConstruction)
                ? tr(", construction geometry included")
                : tr(", construction geometry left out");
    // And the sketch's free-standing points (mitcad#1963).
    what += result.value(QStringLiteral("points")).toBool(choice->dxfPoints) ? tr(", points included")
                                                                             : tr(", points left out");
  }
  if (choice->format != QStringLiteral("dxf") && !choice->coordinates.isEmpty()) {
    what += choice->coordinates == QStringLiteral("frame")
                ? QStringLiteral(", in %1").arg(m_snapshot.feature(choice->frame) != nullptr
                                                    ? m_snapshot.feature(choice->frame)->name
                                                    : choice->frame)
                : QStringLiteral(", %1 coordinates").arg(choice->coordinates);
  }
  if (choice->format == QStringLiteral("usdz")) {
    // The materials, and textures written in their base colour.
    what += tr(", %n material(s)", nullptr,
               static_cast<int>(result.value(QStringLiteral("materials")).toArray().size()));
  }
  // The print plates written (mitcad#1679): a file per plate names the
  // folder of its files.
  QString shown = choice->path;
  if (choice->format == QStringLiteral("urdf")) {
    // A ROS 2 package folder (mitcad#2100): its links and joints.
    shown = result.value(QStringLiteral("folder")).toString(choice->path);
    what = tr("%n link(s)", nullptr, static_cast<int>(result.value(QStringLiteral("links")).toArray().size())) +
           QStringLiteral(", ") +
           tr("%n joint(s)", nullptr, static_cast<int>(result.value(QStringLiteral("joints")).toArray().size()));
  }
  if (!choice->plates.isEmpty()) {
    QStringList files;
    for (const QJsonValue& value : result.value(QStringLiteral("files")).toArray()) {
      files << value.toString();
    }
    const qsizetype plateCount = result.value(QStringLiteral("plates")).toArray().size();
    what = files.size() > 1
               ? tr("%n plate(s) in %1 files", nullptr, static_cast<int>(plateCount)).arg(files.size())
               : tr("%n plate(s)", nullptr, static_cast<int>(plateCount));
    if (choice->plates == QStringLiteral("file_per_plate")) {
      shown = QFileInfo(choice->path).absolutePath();
    }
    qInfo().noquote() << QStringLiteral("Exported plates %1 for %2: %3")
                             .arg(choice->plates == QStringLiteral("plate") ? choice->plate : choice->plates,
                                  choice->dialect.isEmpty() ? QStringLiteral("no slicer") : choice->dialect,
                                  logname::file(files).join(QStringLiteral(", ")));
  }
  qInfo().noquote() << QStringLiteral("Exported %1: %2, %3").arg(choice->path, choice->format, what);
  // The wings left out as their structures' references (mitcad#7196): a
  // package lists them with the other bodies it skipped.
  const QString left =
      choice->format == QStringLiteral("urdf") ? QStringLiteral("skipped") : QStringLiteral("left_out");
  const QStringList wings = choice->selectedOnly && command.contains(QStringLiteral("bodies"))
                                ? selectionLeftOut(items)
                                : leftOutWings(result.value(left).toArray());
  // Its warnings as every export's (mitcad#1040).
  showDone(*this, tr("Exported %1 (%2).").arg(QDir::toNativeSeparators(shown), what), resultWarnings(result),
           QStringLiteral("Export"), wings);
}

void MainWindow::exportSketch(const QString& sketch) {
  // The Export dialog on this sketch's DXF (mitcad#1963): its DXF unit,
  // Include construction geometry and Include points, as File › Export.
  exportFile(sketch);
}

// What the `unknown_fields` query answers: the top-level fields a newer
// MitCad wrote (mitcad#1132) and the CAM section this one could not read,
// with why (mitcad#2581).
MainWindow::FieldsNotRead MainWindow::fieldsNotRead(const QJsonObject& answer) {
  FieldsNotRead result;
  QStringList unreadable;
  for (const QJsonValue& value : answer.value(QStringLiteral("unreadable")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QString field = entry.value(QStringLiteral("field")).toString();
    unreadable << field;
    if (field == QStringLiteral("cam")) {
      result.cam = true;
      result.camReason = entry.value(QStringLiteral("reason")).toString();
    }
  }
  for (const QJsonValue& field : answer.value(QStringLiteral("fields")).toArray()) {
    if (!unreadable.contains(field.toString())) {
      result.newer << field.toString();
    }
  }
  return result;
}

// What this design's file has that this MitCad did not read: all of it, or
// with a path what saving there drops.
MainWindow::FieldsNotRead MainWindow::unknownFields(const QString& path) const {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("unknown_fields")}};
  if (!path.isEmpty()) {
    request.insert(QStringLiteral("path"), path);
  }
  try {
    return fieldsNotRead(queryObject(request));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Unknown fields not read: %1").arg(logname::text(errorText(e)));
  }
  return {};
}

namespace {

// What is wrong with a CAM section that could not be read, as a sentence of
// the user's language.
QString camReasonSentence(const QString& reason) {
  QString sentence = mitcad::modelMessage(reason).trimmed();
  if (!sentence.isEmpty()) {
    sentence[0] = sentence[0].toUpper();
    if (!sentence.endsWith(QLatin1Char('.'))) {
      sentence += QLatin1Char('.');
    }
  }
  return sentence;
}

} // namespace

void MainWindow::warnUnknownFields() {
  const FieldsNotRead fields = unknownFields(QString());
  if (fields.isEmpty()) {
    return;
  }
  const QString list = fields.newer.join(QStringLiteral(", "));
  // A warning on every surface (the status bar of Docked, the message band
  // of Floating), not a dialog: the design opens as this MitCad reads it.
  if (!fields.newer.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Unknown fields of %1 not read: %2").arg(m_filePath, logname::text(list));
  }
  if (fields.cam) {
    qInfo().noquote() << QStringLiteral("CAM of %1 not read: %2").arg(m_filePath, logname::text(fields.camReason));
  }
  if (fields.cam && !fields.newer.isEmpty()) {
    showWarning(tr("This design was written by a newer MitCad: %1 not read. Its CAM could not be read either "
                   "and was left out (machines, setups and operations). %2 Saving over the design drops them.")
                    .arg(list, camReasonSentence(fields.camReason)));
  } else if (fields.cam) {
    // Written by this MitCad, a newer one or another build: what is wrong
    // with it says which, not a guess.
    showWarning(tr("This design's CAM could not be read and was left out (machines, setups and operations). %1 "
                   "Saving over the design drops it.")
                    .arg(camReasonSentence(fields.camReason)));
  } else {
    showWarning(tr("This design was written by a newer MitCad: %1 not read. Saving over it drops them.").arg(list));
  }
}

std::optional<bool> MainWindow::askDropUnknownFields(const QString& path) {
  return askDropFieldsNotRead(unknownFields(path), path, true);
}

std::optional<bool> MainWindow::askDropFieldsNotRead(const FieldsNotRead& fields, const QString& path,
                                                      bool offerSaveAs) {
  if (fields.isEmpty()) {
    return true;
  }
  const QString name = QFileInfo(path).fileName();
  const QString list = fields.newer.join(QStringLiteral(", "));
  QStringList logged = fields.newer;
  if (fields.cam) {
    logged.prepend(QStringLiteral("cam"));
  }
  qInfo().noquote() << QStringLiteral("Save drops unknown fields: %1: %2").arg(path, logged.join(QStringLiteral(", ")));
  // An agent cannot answer a question (MCP's document_save): refused, the
  // file as it is.
  if (m_mcpRequestActive) {
    if (fields.cam && !fields.newer.isEmpty()) {
      showError(tr("%1 was written by a newer MitCad and its CAM could not be read: saving over it would drop %2 "
                   "and its CAM (machines, setups and operations). Save it in the application, which asks first, "
                   "or give another path.")
                    .arg(name, list));
    } else if (fields.cam) {
      showError(tr("The CAM of %1 could not be read: saving over it would drop its machines, setups and "
                   "operations. Save it in the application, which asks first, or give another path.")
                    .arg(name));
    } else {
      showError(tr("%1 was written by a newer MitCad: saving over it would drop %2, which this MitCad did not "
                   "read. Save it in the application, which asks first, or give another path.")
                    .arg(name, list));
    }
    return std::nullopt;
  }
  QString text;
  if (fields.cam && !fields.newer.isEmpty()) {
    text = tr("%1 was written by a newer MitCad and its CAM could not be read. Saving over it drops what this "
              "MitCad did not read: %2, and the CAM (machines, setups and operations).")
               .arg(name, list);
  } else if (fields.cam) {
    text = tr("The CAM of %1 could not be read when it was opened. Saving over it drops its machines, setups and "
              "operations.")
               .arg(name);
  } else {
    text = tr("%1 was written by a newer MitCad. Saving over it drops what this MitCad did not read: %2.")
               .arg(name, list);
  }
  QMessageBox box(QMessageBox::Warning, tr("MitCad"), text, QMessageBox::NoButton, this);
  QString informative = offerSaveAs ? tr("Cancel keeps the file as it is. Save As writes the design to a new file "
                                         "and leaves this one as it is.")
                                    : tr("Cancel keeps the file as it is.");
  if (fields.cam) {
    informative.prepend(camReasonSentence(fields.camReason) + QLatin1Char(' '));
  }
  box.setInformativeText(informative);
  QPushButton* drop = box.addButton(tr("&Save and Drop Them"), QMessageBox::DestructiveRole);
  QPushButton* another = offerSaveAs ? box.addButton(tr("Save &As…"), QMessageBox::AcceptRole) : nullptr;
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(another != nullptr ? another : cancel);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == drop) {
    qInfo().noquote() << QStringLiteral("Save drops unknown fields: save");
    return true;
  }
  if (another != nullptr && box.clickedButton() == another) {
    qInfo().noquote() << QStringLiteral("Save drops unknown fields: save as");
    return false;
  }
  qInfo().noquote() << QStringLiteral("Save drops unknown fields: cancelled");
  showHint(tr("Save canceled: %1 is as it was.").arg(name));
  return std::nullopt;
}

} // namespace mitcad
