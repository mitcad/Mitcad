// SPDX-License-Identifier: MIT
// The Design sketch editor on the drawing sheet (mitcad#5845, app/COMMANDS.md
// "Drawing sketches: the Design sketch editor on the sheet"): a drawing
// sketch opened on the sheet (the Drawings card's double-click, Drawing
// Sketch) is edited by a sketch controller of the sheet's
// (DrawingSketchEditor.hpp), with the Sketch tab on the ribbon and the
// Sketch Palette beside the sheet; the window's sketch commands go to it,
// and one with a panel takes the palette's place (mitcad#6318).
#include <algorithm>

#include <QDebug>
#include <QFrame>
#include <QPainter>
#include <QScrollArea>
#include <QSet>
#include <QVBoxLayout>

#include "../MainWindow.hpp"
#include "../commands/Commands.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Ribbon.hpp"
#include "../framework/TestSync.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchPalette.hpp"
#include "DrawingSketchEditor.hpp"
#include "DrawingWorkspace.hpp"

namespace mitcad {

bool MainWindow::sheetSketchCommand(const QString& id) {
  // What a drawing sketch keeps (lines, circles and arcs with their
  // constraints and dimensions; the model's `drawing_sketch` commands,
  // mitcad#5837): the tools that make and edit them, the constraints, the
  // dimensions, and Finish Sketch and Cancel Sketch.
  static const QSet<QString> taken{
      QStringLiteral("sketch.line"),
      QStringLiteral("sketch.line_midpoint"),
      QStringLiteral("sketch.point"),
      QStringLiteral("sketch.rectangle"),
      QStringLiteral("sketch.rectangle_3pt"),
      QStringLiteral("sketch.rectangle_center"),
      QStringLiteral("sketch.circle"),
      QStringLiteral("sketch.circle_2pt"),
      QStringLiteral("sketch.circle_3pt"),
      QStringLiteral("sketch.circle_2tangent"),
      QStringLiteral("sketch.circle_3tangent"),
      QStringLiteral("sketch.arc"),
      QStringLiteral("sketch.arc_center"),
      QStringLiteral("sketch.arc_tangent"),
      QStringLiteral("sketch.polygon"),
      QStringLiteral("sketch.polygon_inscribed"),
      QStringLiteral("sketch.polygon_edge"),
      QStringLiteral("sketch.slot"),
      QStringLiteral("sketch.slot_overall"),
      QStringLiteral("sketch.slot_center"),
      QStringLiteral("sketch.slot_arc"),
      QStringLiteral("sketch.slot_arc_center"),
      QStringLiteral("sketch.dimension"),
      QStringLiteral("sketch.trim"),
      QStringLiteral("sketch.extend"),
      QStringLiteral("sketch.extend_to_meet"),
      QStringLiteral("sketch.break"),
      // The commands with a panel whose result it keeps (mitcad#6318).
      QStringLiteral("sketch.offset"),
      QStringLiteral("sketch.mirror"),
      QStringLiteral("sketch.fillet"),
      QStringLiteral("sketch.chamfer"),
      QStringLiteral("sketch.move"),
      QStringLiteral("sketch.scale"),
      QStringLiteral("sketch.project"),
      QStringLiteral("sketch.equal_spacing"),
      QStringLiteral("sketch.equal_spacing_dimension"),
      QStringLiteral("sketch.edit_equal_spacing"),
      QStringLiteral("sketch.auto_constrain"),
      QStringLiteral("sketch.join_open_ends"),
      QStringLiteral("sketch.close_with_line"),
      QStringLiteral("sketch.remove_duplicates"),
      QStringLiteral("sketch.merge_regions"),
      QStringLiteral("sketch.fit_lines_and_arcs"),
      QStringLiteral("sketch.check"),
      QStringLiteral("sketch.clean_up"),
      QStringLiteral("sketch.construction"),
      QStringLiteral("sketch.delete"),
      QStringLiteral("sketch.show_unconstrained"),
      QStringLiteral("sketch.toggle_annotations"),
      QStringLiteral("sketch.finish"),
      QStringLiteral("sketch.cancel"),
  };
  return taken.contains(id) || id.startsWith(QStringLiteral("sketch.constraint."));
}

bool MainWindow::sheetSketchOpen() const { return m_sheetSketch != nullptr && m_sheetSketch->isActive(); }

bool MainWindow::sheetSketchHeld() const {
  return sheetSketchOpen() && m_sheetSketch->controller().holdingGeometry();
}

bool MainWindow::sheetSketchDragStep() const {
  return sheetSketchOpen() && m_sheetSketch->controller().refreshingHeldDrag();
}

bool MainWindow::sheetSketchKey(const QKeySequence& key) const {
  if (!sheetSketchOpen()) {
    return false;
  }
  const auto& commands = m_registry->commands();
  return std::any_of(commands.begin(), commands.end(), [this, &key](const auto& def) {
    return def->mode == CommandDef::Mode::Sketch && sheetSketchCommand(def->id) &&
           m_registry->effectiveShortcuts(def->id).contains(key) && isAvailable(*def);
  });
}

void MainWindow::openSheetSketch(const QString& drawing, int view, int sketch) {
  if (m_drawingWorkspace == nullptr || m_drawingWorkspace->sheetWidget() == nullptr || m_sketch == nullptr ||
      m_registry == nullptr) {
    return;
  }
  // A 2D or 3D sketch of the design is not open beside it: the drawing is
  // open only while the window is idle.
  if (m_mode == Mode::Sketch) {
    return;
  }
  if (m_sheetSketch == nullptr) {
    m_sheetSketch = new drawings::DrawingSketchEditor(*m_drawingWorkspace->sheetWidget(), *this, *m_registry);
    // The tools' cursor badges as the window's controller has them.
    m_sheetSketch->controller().setToolIcons(m_sketch->toolIcons());
    // The tool on shows checked on the Sketch tab and the palette, as the
    // window's controller has it (mitcad#6318).
    connect(&m_sheetSketch->controller(), &sketch::SketchController::toolChanged, this,
            [this](const QString& name) {
              markSketchTool(name);
              // It takes the sheet from the drawing's own sketch tool
              // (mitcad#6816).
              if (!name.isEmpty() && m_drawingWorkspace != nullptr) {
                m_drawingWorkspace->endSketchTool();
              }
            });
    m_sheetSketch->view().setBackgroundDark(
        [this] { return m_drawingWorkspace != nullptr && m_drawingWorkspace->sheetPaperDark(); });
    // A command's panel over the sketch (mitcad#6318).
    drawings::SheetCommandCalls calls;
    calls.takes = [this](const SelectionItem& item) { return m_session && m_session->activeAccepts(item); };
    calls.takesKind = [this](SelectKind kind) { return m_session && m_session->activeTakes(kind); };
    calls.picks = [this] { return sheetCommandPicks(); };
    calls.ok = [this] { confirm(); };
    calls.cancel = [this] { cancel(); };
    calls.sheet = [this] { return m_drawingWorkspace != nullptr ? m_drawingWorkspace->sheet() : 0; };
    m_sheetSketch->setCommandCalls(std::move(calls));
    // The Sketch Palette of the sheet's controller, in the column beside
    // the sheet; Finish Sketch under its rows, in sight however long they
    // are.
    m_sheetPalette = new sketch::SketchPalette(m_sheetSketch->controller(), *m_registry, sketchConstraintCommands());
    auto* scroll = new QScrollArea;
    scroll->setObjectName(QStringLiteral("drawingSketchPaletteScroll"));
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);
    scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    QWidget* finish = m_sheetPalette->takeFinish();
    scroll->setWidget(m_sheetPalette);
    m_sheetPaletteScroll = scroll;
    m_sheetPaletteFinish = finish;
    if (QWidget* column = m_drawingWorkspace->sketchPaletteColumn()) {
      if (QLayout* layout = column->layout()) {
        layout->addWidget(scroll);
        if (finish != nullptr) {
          layout->addWidget(finish);
          finish->show();
        }
      }
      column->setMinimumWidth(m_sheetPalette->minimumSizeHint().width() + 16);
    }
  }
  m_sheetSketch->open(drawing, view, sketch);
  if (!m_sheetSketch->isActive()) {
    updateActions(); // the drawing's sketch tools need the open sketch alone
    return;
  }
  // The window's sketch commands go to the sheet's controller.
  m_sketch->routeCommandsTo(&m_sheetSketch->controller());
  m_drawingWorkspace->setSketchEditor(true, [this](QPainter& painter) {
    if (m_sheetSketch != nullptr) {
      m_sheetSketch->paint(painter);
    }
  });
  // The Sketch tab alone (mitcad#6208), with a drawing sketch's own tools at
  // the end of its Modify group (mitcad#6869).
  if (m_ribbon != nullptr) {
    m_ribbon->setDuring(QStringLiteral("sheet_sketch"), true);
    m_ribbon->setSketchMode(true);
  }
  if (m_sheetPalette != nullptr) {
    m_sheetPalette->show();
  }
  updateActions();
  qDebug().noquote() << QStringLiteral("Drawing sketch editor: Sketch tab and Sketch Palette shown for %1")
                            .arg(m_drawingWorkspace->openSketchName());
  TestSync::singleShot(300, this, [this] {
    if (sheetSketchOpen() && m_ribbon != nullptr) {
      m_ribbon->logLayout();
    }
    if (sheetSketchOpen() && m_sheetPalette != nullptr) {
      m_sheetPalette->logLayout();
    }
  });
}

void MainWindow::closeSheetSketch() {
  // A command's panel over the sketch ends first, as its Cancel ends it: its
  // preview is taken back (mitcad#6318).
  if (m_commandOnSheet && m_session) {
    qDebug().noquote() << QStringLiteral("%1 canceled: the drawing sketch closes").arg(m_session->def().name);
    m_session->cancel();
  }
  const bool open = sheetSketchOpen();
  if (m_sheetSketch != nullptr) {
    m_sheetSketch->close();
  }
  if (open) {
    markSketchTool(QString());
  }
  if (m_sketch != nullptr) {
    m_sketch->routeCommandsTo(nullptr);
  }
  if (m_drawingWorkspace != nullptr) {
    m_drawingWorkspace->setSketchEditor(false);
  }
  // The Sketch tab goes, unless a sketch of the design is open.
  if (m_ribbon != nullptr && m_mode != Mode::Sketch) {
    m_ribbon->setSketchMode(false);
  }
  if (m_ribbon != nullptr) {
    m_ribbon->setDuring(QStringLiteral("sheet_sketch"), false);
  }
  if (open) {
    updateActions();
    qDebug().noquote() << QStringLiteral("Drawing sketch editor: Sketch tab and Sketch Palette closed");
  }
}

void MainWindow::followSheetSketch() {
  if (!sheetSketchOpen()) {
    return;
  }
  // The drawing went (closed, undone away): its edit ends with it.
  if (!drawingOpen() || m_drawingWorkspace->openSketchView() <= 0) {
    closeSheetSketch();
    return;
  }
  m_sheetSketch->reload();
}

void MainWindow::finishSheetSketchFor(const QJsonArray& commands) {
  if (m_drawingWorkspace != nullptr && m_drawingWorkspace->openSketchView() > 0 && !m_commandOnSheet &&
      canChangeModel()) {
    m_drawingWorkspace->beforeCommands(commands);
  }
}

void MainWindow::beforeCountedSteps() {
  if (m_drawingWorkspace != nullptr && !m_commandOnSheet && canChangeModel()) {
    m_drawingWorkspace->leaveOpenSketch(QStringLiteral("a step of several commands"));
  }
}

void MainWindow::beginSheetCommand() {
  // The panel's picks are the sheet's clicks now, not the drawing's own
  // sketch tool's (mitcad#6816).
  m_drawingWorkspace->endSketchTool();
  m_commandOnSheet = true;
  m_sheetSketch->beginCommand();
}

void MainWindow::showSheetCommandPage(QWidget* page, const QWidget* panel) {
  QWidget* column = m_drawingWorkspace->sketchPaletteColumn();
  auto* layout = column != nullptr ? qobject_cast<QBoxLayout*>(column->layout()) : nullptr;
  if (layout == nullptr) {
    return;
  }
  if (m_sheetPaletteScroll != nullptr) {
    m_sheetPaletteScroll->hide();
  }
  if (m_sheetPaletteFinish != nullptr) {
    m_sheetPaletteFinish->hide();
  }
  layout->addWidget(page, 1);
  page->show();
  // As wide as the panel's rows need, never narrower than the palette was.
  column->setMinimumWidth(std::max(m_sheetPalette->minimumSizeHint().width(), panel->minimumSizeHint().width()) + 16);
  qDebug().noquote() << QStringLiteral("Drawing sketch editor: %1 beside the sheet")
                            .arg(m_session ? m_session->def().name : QString());
}

void MainWindow::endSheetCommand() {
  m_commandOnSheet = false;
  if (m_sheetSketch != nullptr) {
    m_sheetSketch->endCommand();
  }
  // The panel's page is deleted with the command; the palette is back.
  if (m_panelScroll != nullptr) {
    m_panelScroll->hide();
  }
  if (m_sheetPaletteScroll != nullptr) {
    m_sheetPaletteScroll->show();
  }
  if (m_sheetPaletteFinish != nullptr) {
    m_sheetPaletteFinish->show();
  }
  QWidget* column = m_drawingWorkspace != nullptr ? m_drawingWorkspace->sketchPaletteColumn() : nullptr;
  if (column != nullptr && m_sheetPalette != nullptr) {
    column->setMinimumWidth(m_sheetPalette->minimumSizeHint().width() + 16);
  }
}

sketch::SketchController* MainWindow::commandSketch() const {
  return m_commandOnSheet && m_sheetSketch != nullptr ? &m_sheetSketch->controller() : m_sketch;
}

Selection MainWindow::sheetCommandPicks() const {
  Selection picks;
  if (!m_commandOnSheet || !m_session || !sheetSketchOpen()) {
    return picks;
  }
  const sketch::SketchController& edited = m_sheetSketch->controller();
  for (const InputDef& input : m_session->def().inputs) {
    if (input.type != InputDef::Type::Selection || (input.visible && !input.visible(m_session->state()))) {
      continue;
    }
    for (const SelectionItem& item : m_session->state().items(input.id)) {
      const bool there = edited.model().curve(item.name) != nullptr || edited.model().point(item.name) != nullptr;
      if (item.owner == edited.uid() && there && !picks.contains(item)) {
        picks.append(item);
      }
    }
  }
  return picks;
}

void MainWindow::releaseSheetSketch() {
  // As a child of the sheet, the editor ended in the sheet's teardown, after
  // the window's own members: its controller's leave() reached the window
  // (closeMessageSource) and its filter took the sheet's last Enter and
  // Leave. The palette and its Finish and Cancel buttons hold the
  // controller, so they go first.
  if (m_sketch != nullptr) {
    m_sketch->routeCommandsTo(nullptr);
  }
  if (m_sheetPalette != nullptr) {
    delete m_sheetPalette->takeFinish();
    delete m_sheetPalette;
    m_sheetPalette = nullptr;
  }
  if (m_sheetSketch != nullptr) {
    // The checked tool button is the window's, which goes.
    m_sheetSketch->controller().disconnect(this);
  }
  m_commandOnSheet = false;
  delete m_sheetSketch;
  m_sheetSketch = nullptr;
}

} // namespace mitcad
