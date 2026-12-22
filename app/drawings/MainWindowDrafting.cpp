// SPDX-License-Identifier: MIT
// The Model tab's ribbon (mitcad#5348, app/COMMANDS.md "2D drafting: the
// Model tab's ribbon"): the 2D drafting commands as commands of the window
// (drafting.*), on the ribbon's DRAFTING tab, which takes the DRAWING tab's
// place while the drawing's Model tab shows its model space; each starts
// its drafting command on the command line as the command typed does. The
// Layers group's Current Layer lists the drawing's layers and makes the one
// chosen current.
#include "../MainWindow.hpp"

#include <QAction>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QMenu>
#include <QStringList>
#include <QtLogging>

#include "../framework/CommandRegistry.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Ribbon.hpp"
#include "../framework/RibbonLabels.hpp"
#include "DrawingWorkspace.hpp"

namespace mitcad {

namespace {

// A drafting command of the DRAFTING tab: the command line's command (its
// id, as typed), its name, icon and tooltip, and its classic alias (empty:
// none), which the command search also finds it by.
struct DraftingCommand {
  const char* command;
  const char* name;
  const char* icon;
  const char* tooltip;
  const char* alias;
};

// The tooltips name the command's alias as typed on the command line
// (core/drafting/src/command/registry.rs, ALIASES).
const DraftingCommand kDraftingCommands[] = {
    // Draw.
    {"line", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Line"), "line",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws straight segments from point to point (alias L)"), "l"},
    {"polyline", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Polyline"), "polyline",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws one entity of straight and arc segments (alias PL)"), "pl"},
    {"rectangle", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Rectangle"), "rectangle",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a rectangle by two corners (alias REC)"), "rec"},
    {"circle", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Circle"), "circle",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a circle by its center and radius, or by points (alias C)"), "c"},
    {"arc", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Arc"), "arc-3pt",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws an arc through three points, or from its center (alias A)"), "a"},
    {"spline", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Spline"), "spline-fit",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a smooth curve through points (alias SPL)"), "spl"},
    {"hatch", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Hatch"), "drawing-hatch",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Fills closed areas with a pattern (alias H)"), "h"},
    {"text", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Text"), "drawing-text",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Writes texts of one line each (alias DT)"), "dt"},
    {"mtext", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Multiline Text"), "text",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Writes a text of several lines in a frame (alias T)"), "t"},
    // Modify.
    {"move", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Move"), "move",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Moves entities from a base point to a second point (alias M)"), "m"},
    {"copy", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Copy"), "copy",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Copies entities from a base point to other points (alias CO)"), "co"},
    {"rotate", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Rotate"), "rotate",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Turns entities about a base point (alias RO)"), "ro"},
    {"scale", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Scale"), "sketch-scale",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Scales entities about a base point (alias SC)"), "sc"},
    {"mirror", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Mirror"), "mirror",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Mirrors entities across a line (alias MI)"), "mi"},
    {"trim", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Trim"), "trim",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Cuts an entity off where other entities cross it (alias TR)"), "tr"},
    {"extend", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Extend"), "extend",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Lengthens an entity to meet another (alias EX)"), "ex"},
    {"offset", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Offset"), "offset-curve",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws an entity again at a distance beside it (alias O)"), "o"},
    {"fillet", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Fillet"), "sketch-fillet",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Rounds the corner between two entities (alias F)"), "f"},
    {"erase", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Erase"), "delete",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Erases entities (alias E)"), "e"},
    // Annotate.
    {"dim_linear", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Linear Dimension"), "dimension",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions a horizontal or vertical distance (alias DLI)"), "dli"},
    {"dim_aligned", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Aligned Dimension"), "dim-aligned",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions a distance along the line it measures (alias DAL)"), "dal"},
    {"dim_angular", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Angular Dimension"), "dim-angular",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions the angle between two lines or of an arc (alias DAN)"), "dan"},
    {"dim_radius", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Radius Dimension"), "dim-radius",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions the radius of a circle or an arc (alias DRA)"), "dra"},
    {"dim_diameter", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Diameter Dimension"), "dim-diameter",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions the diameter of a circle or an arc (alias DDI)"), "ddi"},
    {"dim_arc", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Arc Length Dimension"), "dim-arc",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions the length along an arc (alias DAR)"), "dar"},
    {"dim_ordinate", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Ordinate Dimension"), "drawing-ordinate",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions a point's distance from the origin along an axis (alias DOR)"),
     "dor"},
    {"dim_baseline", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Baseline Dimension"), "drawing-baseline",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions further points from the last dimension's start (alias DBA)"),
     "dba"},
    {"dim_continue", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Continue Dimension"), "dim-continue",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Dimensions on from the last dimension's end (alias DCO)"), "dco"},
    {"leader", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Leader"), "drawing-note",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws an arrow on a line to a text (alias LE)"), "le"},
    {"mleader", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Multileader"), "drawing-note",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a leader of the multileader style, its text in place (alias MLD)"),
     "mld"},
    {"table", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Table"), "drafting-table",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a table of rows and columns and fills its cells (alias TB)"), "tb"},
    // Layers.
    {"layer", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Layer"), "layers",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Makes, sets and lists the drawing's layers by its options (alias LA)"),
     "la"},
    {"layoff", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Turn Layer Off"), "eye-off",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Turns off the layers of the entities picked"), ""},
    {"layfrz", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Freeze Layer"), "layer-freeze",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Freezes the layers of the entities picked"), ""},
    {"laylck", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Lock Layer"), "layer-lock",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Locks the layers of the entities picked"), ""},
    {"layulk", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Unlock Layer"), "layer-unlock",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Unlocks the layer of the entity picked"), ""},
    {"laycur", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Change to Current Layer"), "layer-to-current",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Moves the entities picked to the current layer"), ""},
    {"laymrg", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Merge Layers"), "layer-merge",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Moves the entities of picked layers to another layer"), ""},
    {"laydel", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Delete Layer"), "layer-delete",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Deletes the layer of the entity picked with its entities"), ""},
    {"laythw", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Thaw All Layers"), "layer-thaw",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Thaws every frozen layer"), ""},
    {"layon", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Turn All Layers On"), "eye",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Turns on every layer that is off"), ""},
    // Blocks (Write Block… is the DRAWING tab's drawing.write_block, here
    // a second place).
    {"insert", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Insert Block"), "insert-block",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Places a block of the drawing or a drawing file (alias I)"), "i"},
    {"block", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Create Block"), "create-block",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Makes a block of entities by a name and a base point (alias B)"), "b"},
};

// The label under a button whose command's name is long: a word or two of
// the name (docs/ui-conventions.md, "The toolbar panel").
QString draftingShortLabel(const QString& command) {
  if (command == QLatin1String("dim_linear")) {
    return QCoreApplication::translate("RibbonLabel", "Dimension");
  }
  if (command == QLatin1String("insert")) {
    return QCoreApplication::translate("RibbonLabel", "Insert");
  }
  // Create Block under the Blocks group's caption.
  if (command == QLatin1String("block")) {
    return QCoreApplication::translate("RibbonLabel", "Create");
  }
  // Names whole in English but not in every language (mitcad#5618, the
  // ribbon labels' test): a word of each that the languages say whole,
  // the layer tools' without "layer" under the Layers group's caption.
  struct Short {
    const char* command;
    const char* label;
  };
  static const Short kShort[] = {
      {"mtext", QT_TRANSLATE_NOOP("RibbonLabel", "Multiline")},
      {"mleader", QT_TRANSLATE_NOOP("RibbonLabel", "Multileader")},
      {"leader", QT_TRANSLATE_NOOP("RibbonLabel", "Leader")},
      {"fillet", QT_TRANSLATE_NOOP("RibbonLabel", "Fillet")},
      {"mirror", QT_TRANSLATE_NOOP("RibbonLabel", "Mirror")},
      {"layoff", QT_TRANSLATE_NOOP("RibbonLabel", "Layer Off")},
      {"layfrz", QT_TRANSLATE_NOOP("RibbonLabel", "Freeze")},
      {"laylck", QT_TRANSLATE_NOOP("RibbonLabel", "Lock")},
      {"layulk", QT_TRANSLATE_NOOP("RibbonLabel", "Unlock")},
      {"laymrg", QT_TRANSLATE_NOOP("RibbonLabel", "Merge")},
      {"laydel", QT_TRANSLATE_NOOP("RibbonLabel", "Delete")},
      {"laythw", QT_TRANSLATE_NOOP("RibbonLabel", "Thaw All")},
  };
  for (const Short& entry : kShort) {
    if (command == QLatin1String(entry.command)) {
      return QCoreApplication::translate("RibbonLabel", entry.label);
    }
  }
  return QString();
}

} // namespace

void MainWindow::registerDraftingCommands() {
  for (const DraftingCommand& entry : kDraftingCommands) {
    const QString command = QString::fromLatin1(entry.command);
    CommandDef def;
    def.id = QStringLiteral("drafting.") + command;
    def.name = tr(entry.name);
    def.icon = QString::fromLatin1(entry.icon);
    def.tooltip = tr(entry.tooltip);
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.shortLabel = draftingShortLabel(command);
    // The command search finds it by its command word and its alias too.
    def.keywords = {command, QStringLiteral("drafting"), QStringLiteral("2d")};
    if (entry.alias[0] != '\0') {
      def.keywords.append(QString::fromLatin1(entry.alias));
    }
    def.enabled = [this] { return drawingOpen() && !m_drawingWorkspace->isCutSheet(); };
    def.run = [this, command] {
      if (!drawingOpen()) {
        return;
      }
      // Insert opens its chooser of the drawing's blocks and files'
      // (mitcad#5810); the typed I keeps its Block name prompt.
      if (command == QLatin1String("insert")) {
        m_drawingWorkspace->startInsertBlock();
      } else {
        m_drawingWorkspace->startDraftCommand(command);
      }
    };
    m_registry->add(def);
  }
  // The model space on a sheet (mitcad#5584, app/COMMANDS.md "2D drafting:
  // the model space on a sheet"): Plot to Sheet in the DRAFTING tab's
  // Output group while the Model tab shows the model space, Model Space
  // View in the DRAWING tab's Create group while a sheet is shown; each a
  // command of the command line as typed (plottosheet, modelspaceview).
  {
    CommandDef plot;
    plot.id = QStringLiteral("drafting.plot_to_sheet");
    plot.name = tr("Plot to Sheet");
    plot.icon = QStringLiteral("plot-to-sheet");
    // Under the Output group's caption (mitcad#5618: the name is not whole
    // in every language).
    plot.shortLabel = QCoreApplication::translate("RibbonLabel", "To Sheet");
    plot.tooltip = tr("Puts an area of the model space on a sheet as a model space view (alias PTS)");
    plot.kind = CommandDef::Kind::Action;
    plot.mode = CommandDef::Mode::Model;
    plot.keywords = {QStringLiteral("plottosheet"), QStringLiteral("pts"), QStringLiteral("viewport"),
                     QStringLiteral("layout"), QStringLiteral("drafting"), QStringLiteral("2d")};
    plot.enabled = [this] {
      return drawingOpen() && !m_drawingWorkspace->isCutSheet() && m_drawingWorkspace->modelTabShown();
    };
    plot.disabledReason = [this] {
      if (drawingOpen() && !m_drawingWorkspace->modelTabShown()) {
        return tr("it works on the Model tab");
      }
      return QString();
    };
    plot.run = [this] {
      if (drawingOpen()) {
        m_drawingWorkspace->startPlotToSheet();
      }
    };
    m_registry->add(plot);
    CommandDef view;
    view.id = QStringLiteral("drawing.model_space_view");
    view.name = tr("Model Space View");
    view.icon = QStringLiteral("model-space-view");
    view.tooltip = tr("Shows the drawing's model space in a frame drawn on the sheet (alias MSV)");
    view.kind = CommandDef::Kind::Action;
    view.mode = CommandDef::Mode::Model;
    view.keywords = {QStringLiteral("modelspaceview"), QStringLiteral("msv"), QStringLiteral("viewport"),
                     QStringLiteral("mview"), QStringLiteral("drafting"), QStringLiteral("2d")};
    view.enabled = [this] {
      return drawingOpen() && !m_drawingWorkspace->isCutSheet() && !m_drawingWorkspace->modelTabShown();
    };
    view.disabledReason = [this] {
      if (drawingOpen() && m_drawingWorkspace->modelTabShown()) {
        return tr("it works on a sheet, not on the Model tab");
      }
      return QString();
    };
    view.run = [this] {
      if (drawingOpen()) {
        m_drawingWorkspace->startModelSpaceView();
      }
    };
    m_registry->add(view);
  }
}

void MainWindow::addDraftingRibbonExtras() {
  // The Layers group's Current Layer: the drawing's layers in its menu,
  // the current one checked, a frozen one not offered (it cannot be made
  // current); the one chosen made current.
  auto* menu = new QMenu(this);
  menu->setObjectName(QStringLiteral("draftingCurrentLayerMenu"));
  auto* current = new QAction(themeIcon(QStringLiteral("layer-current")), tr("Current Layer"), this);
  current->setObjectName(QStringLiteral("draftingCurrentLayer"));
  current->setToolTip(tr("Current Layer: the layer new entities are drawn on"));
  // Its label under the Layers group's caption, whole in every language
  // (mitcad#5618).
  current->setProperty(kRibbonActionShortLabel, QCoreApplication::translate("RibbonLabel", "Current"));
  current->setMenu(menu);
  // An icon button with ˅, as a choice on the ribbon is.
  current->setProperty("ribbonMenuArrow", true);
  connect(menu, &QMenu::aboutToShow, this, [this, menu] {
    menu->clear();
    if (!drawingOpen()) {
      return;
    }
    QStringList logged;
    for (const QJsonValue& value : m_drawingWorkspace->draftLayers()) {
      const QJsonObject layer = value.toObject();
      const QString name = layer.value(QStringLiteral("name")).toString();
      const QString handle = layer.value(QStringLiteral("handle")).toString();
      QString shown = name;
      QAction* row = menu->addAction(shown.replace(QLatin1Char('&'), QStringLiteral("&&")));
      row->setCheckable(true);
      row->setChecked(layer.value(QStringLiteral("current")).toBool());
      row->setEnabled(!layer.value(QStringLiteral("frozen")).toBool());
      connect(row, &QAction::triggered, this, [this, handle] {
        if (drawingOpen()) {
          m_drawingWorkspace->makeDraftLayerCurrent(handle);
        }
      });
      logged << (row->isChecked() ? QStringLiteral("%1 (current)").arg(name) : name);
    }
    qDebug().noquote() << QStringLiteral("Drafting current layer menu: %1").arg(logged.join(QStringLiteral(", ")));
  });
  m_ribbon->addGroupExtras(QStringLiteral("drafting.layers"), {current}, {current});
}

void MainWindow::followDraftingSpace() {
  // The DRAFTING tab while the Model tab is shown, the DRAWING tab on a
  // sheet (mitcad#5348).
  if (m_ribbon != nullptr && drawingOpen()) {
    m_ribbon->setDrawingMode(true, m_drawingWorkspace->isCutSheet(), m_drawingWorkspace->modelSpaceShown());
  }
}

} // namespace mitcad
