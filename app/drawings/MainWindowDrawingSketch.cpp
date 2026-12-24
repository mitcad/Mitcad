// SPDX-License-Identifier: MIT
// The Design sketch editor on the drawing sheet (mitcad#5845, app/COMMANDS.md
// "Drawing sketches: the Design sketch editor on the sheet"): a drawing
// sketch opened on the sheet (the Drawings card's double-click, Drawing
// Sketch) is edited by a sketch controller of the sheet's
// (DrawingSketchEditor.hpp), with the Sketch tab on the ribbon and the
// Sketch Palette beside the sheet; the window's sketch commands go to it.
#include <QDebug>
#include <QFrame>
#include <QPainter>
#include <QScrollArea>
#include <QSet>
#include <QVBoxLayout>

#include "../MainWindow.hpp"
#include "../commands/Commands.hpp"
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
    m_sheetSketch->view().setBackgroundDark(
        [this] { return m_drawingWorkspace != nullptr && m_drawingWorkspace->sheetPaperDark(); });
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
    return;
  }
  // The window's sketch commands go to the sheet's controller.
  m_sketch->routeCommandsTo(&m_sheetSketch->controller());
  m_drawingWorkspace->setSketchEditor(true, [this](QPainter& painter) {
    if (m_sheetSketch != nullptr) {
      m_sheetSketch->paint(painter);
    }
  });
  // The Sketch tab beside the Drawing tab, shown.
  if (m_ribbon != nullptr) {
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
  const bool open = sheetSketchOpen();
  if (m_sheetSketch != nullptr) {
    m_sheetSketch->close();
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
  delete m_sheetSketch;
  m_sheetSketch = nullptr;
}

} // namespace mitcad
