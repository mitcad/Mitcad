// SPDX-License-Identifier: MIT
// 2D drafting selection and grips in the Drawing workspace (mitcad#4739,
// app/COMMANDS.md "2D drafting: selection and grips",
// docs/ui-conventions.md "Drafting selection"): in the Model tab's drawing
// area a click, a drag's window (from left to right) or crossing (from right
// to left) and Tab (the next of the entities under the last click) select
// through the model's drafting_select by the click rule of the preference
// (DraftSelection.hpp), with no command running or at a command's selection
// prompt, where they add whatever the rule (Enter gives the selection). The
// selection's highlight and grips are drawn from drafting_selection, asked
// again after each change and when the view leaves the window it was asked
// for; a press on a grip with no command running starts Grip Edit there.
// On a sheet, clicks and windows select at a selection prompt; with no
// command running DrawingWorkspaceSheetSelect.cpp (mitcad#7453). Delete (and
// Backspace) with no command running and nothing typed on the command line
// erases the selection by the Erase command (mitcad#6791). Logs (for
// the UI tests): "Drafting selection: <n> selected by <how>…" after each
// drafting_select, "Drafting selection shown: <n> selected, <g> grips,
// <d> drawn" when what is drawn changes, "Drafting selection asked in
// <ms> ms, <n> selected" each time the highlight and grips are asked
// (mitcad#5315), "Drafting grip edit at <x>,<y> (<kind>)" when a grip is
// pressed, "Drafting Delete: <n> selected" when Delete is the selection's.
#include "DrawingWorkspace.hpp"

#include "../browser/DocumentHost.hpp"

#include <utility>

#include <QDebug>
#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonValue>

#include "DraftBackground.hpp"
#include "DraftCommandLine.hpp"
#include "DraftingCanvas.hpp"

namespace mitcad::drawings {
namespace {

// How far a click reaches, in pixels: the entities within it are under it.
constexpr double kPickPixels = 5.0;
// How far a grip reaches beyond its square, in pixels.
constexpr double kGripSlackPixels = 2.0;

QString number(double value) { return QString::number(value, 'g', 10); }

} // namespace

void DrawingWorkspace::setUpDraftSelection() {
  if (m_draftCanvas == nullptr || m_draftLine == nullptr) {
    return;
  }
  DraftingCanvas::SelectHooks hooks;
  hooks.press = [this](const QPointF& at, double unitsPerPixel) { return draftGripPress(at, unitsPerPixel); };
  hooks.click = [this](const QPointF& at, double unitsPerPixel, Qt::KeyboardModifiers modifiers) {
    if (draftSelects()) {
      draftSelectAt(at, unitsPerPixel, modifiers, false);
    } else {
      // A step that asks for no point and no selection: as before.
      draftPoint(at, unitsPerPixel, false);
    }
  };
  hooks.band = [this](const QPointF& from, const QPointF& to, Qt::KeyboardModifiers modifiers) {
    if (draftSelects()) {
      draftSelectBand(from, to, modifiers, false);
    }
  };
  hooks.cycle = [this] { return draftCycle(); };
  hooks.erase = [this] { return m_draftLine->askErase(); };
  hooks.paint = [this](QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) {
    paintModelSelection(painter, toWidget);
  };
  m_draftCanvas->setSelectHooks(std::move(hooks));
  connect(m_draftCanvas, &DraftingCanvas::pointerMoved, this, [this](QPointF at) { draftGripHover(at); });
  // Each answer of the command line: a command took the selection, Grip
  // Edit moved what is selected, an edit changed it.
  connect(m_draftLine, &DraftCommandLine::responded, this, [this] { draftSelectionChanged(); });
  // Delete in the drawing area or in the empty field (mitcad#6791).
  connect(m_draftLine, &DraftCommandLine::eraseAsked, this, [this] { eraseDraftSelection(); });
}

void DrawingWorkspace::eraseDraftSelection() {
  // On a sheet not while one of its tools or the title block editor is on.
  if (!isOpen() || m_cutSheet || !m_draftLine->runningCommand().isEmpty() ||
      (!m_modelShown && (m_tool != nullptr || m_blockEditor)) || draftInputWaits([this] { eraseDraftSelection(); })) {
    return;
  }
  // Asked now: what is drawn follows a change later. With nothing selected
  // Erase would ask for a selection, so it is not started.
  const DraftSelectSpace space{m_drawing, m_modelShown ? std::nullopt : std::optional<int>(m_sheet)};
  const int count = DraftSelectionState::fromAnswer(draftingQuery(draftSelectionQuery(space, QRectF(), 0.0))).count;
  qDebug().noquote() << QStringLiteral("Drafting Delete: %1 selected").arg(count);
  if (count == 0) {
    return;
  }
  m_draftClick.reset();
  // Erase takes the selection at once (noun-verb): one undo step.
  m_draftLine->giveText(QStringLiteral("erase"));
}

bool DrawingWorkspace::draftSelects() const {
  if (!isOpen() || m_draftLine == nullptr) {
    return false;
  }
  return m_draftLine->runningCommand().isEmpty() || m_draftLine->ask() == QLatin1String("selection");
}

bool DrawingWorkspace::draftSelect(const QJsonObject& command, QJsonObject* answer) {
  QJsonObject result;
  if (!run(command, &result)) {
    return false;
  }
  const QString how = command.value(QStringLiteral("how")).toString();
  const int count = result.value(QStringLiteral("count")).toInt();
  QString line = QStringLiteral("Drafting selection: %1 selected by %2").arg(count).arg(how);
  if (how == QLatin1String("window")) {
    line += QStringLiteral(", %1 found %2")
                .arg(result.value(QStringLiteral("kind")).toString())
                .arg(result.value(QStringLiteral("found")).toInt());
  } else if (how == QLatin1String("click")) {
    const QString picked = result.value(QStringLiteral("picked")).toString();
    line += picked.isEmpty() ? QStringLiteral(", nothing under it")
                             : QStringLiteral(", picked %1 of %2 under it")
                                   .arg(picked)
                                   .arg(result.value(QStringLiteral("under")).toInt());
  }
  if (result.value(QStringLiteral("selecting")).toBool()) {
    line += QStringLiteral(", for the command");
  }
  qDebug().noquote() << line;
  m_draftLine->showSelectedCount(count);
  draftSelectionChanged();
  if (answer != nullptr) {
    *answer = result;
  }
  return true;
}

void DrawingWorkspace::draftSelectAt(QPointF at, double pixel, Qt::KeyboardModifiers modifiers, bool onSheet) {
  if (!isOpen() || draftInputWaits([this, at, pixel, modifiers, onSheet] {
        draftSelectAt(at, pixel, modifiers, onSheet);
      })) {
    return;
  }
  const DraftSelectSpace space{m_drawing, onSheet ? std::optional<int>(m_sheet) : std::nullopt};
  const double tolerance = kPickPixels * pixel;
  QJsonObject answer;
  if (!draftSelect(draftSelectClickCommand(space, at, tolerance, 0, QString(), modifiers, classicDraftSelection()),
                   &answer)) {
    m_draftClick.reset();
    return;
  }
  DraftClick click;
  click.at = at;
  click.tolerance = tolerance;
  click.picked = answer.value(QStringLiteral("picked")).toString();
  click.under = answer.value(QStringLiteral("under")).toInt();
  click.modifiers = modifiers;
  click.onSheet = onSheet;
  m_draftClick = click;
  if (onSheet && click.picked.isEmpty()) {
    tellModelLine(at);
  }
}

void DrawingWorkspace::draftSelectBand(QPointF from, QPointF to, Qt::KeyboardModifiers modifiers, bool onSheet) {
  m_draftClick.reset();
  if (!isOpen() || draftInputWaits([this, from, to, modifiers, onSheet] {
        draftSelectBand(from, to, modifiers, onSheet);
      })) {
    return;
  }
  const DraftSelectSpace space{m_drawing, onSheet ? std::optional<int>(m_sheet) : std::nullopt};
  draftSelect(draftSelectWindowCommand(space, from, to, modifiers, classicDraftSelection()), nullptr);
}

bool DrawingWorkspace::draftCycle() {
  // Tab after a click on several overlapping entities: the next of them
  // in the place of the one the click took.
  if (!m_draftClick || m_draftClick->under < 2 || m_draftClick->picked.isEmpty() || !draftSelects()) {
    return false;
  }
  DraftClick& click = *m_draftClick;
  const int next = (click.cycle + 1) % click.under;
  const DraftSelectSpace space{m_drawing, click.onSheet ? std::optional<int>(m_sheet) : std::nullopt};
  QJsonObject answer;
  if (!draftSelect(draftSelectClickCommand(space, click.at, click.tolerance, next, click.picked, click.modifiers,
                                           classicDraftSelection()),
                   &answer)) {
    m_draftClick.reset();
    return true;
  }
  // draftSelect may have dropped the click (a refused one); it is kept
  // here.
  if (m_draftClick) {
    m_draftClick->cycle = next;
    m_draftClick->picked = answer.value(QStringLiteral("picked")).toString();
  }
  return true;
}

bool DrawingWorkspace::draftGripPress(QPointF at, double pixel) {
  if (!isOpen() || !m_modelShown || m_draftLine == nullptr || !m_draftLine->runningCommand().isEmpty() ||
      m_draftSelection.grips.isEmpty() || m_draftSelectionDrawing != m_drawing) {
    return false;
  }
  const std::optional<int> nearest =
      draftGripNear(m_draftSelection.grips, at, (kGripPixels / 2.0 + kGripSlackPixels) * pixel);
  if (!nearest) {
    return false;
  }
  if (draftInputWaits([this, at, pixel] { draftGripPress(at, pixel); })) {
    return true;
  }
  const DraftGrip grip = m_draftSelection.grips.at(*nearest);
  qDebug().noquote()
      << QStringLiteral("Drafting grip edit at %1,%2 (%3)").arg(number(grip.at.x()), number(grip.at.y()), grip.kind);
  m_draftClick.reset();
  // Grip Edit takes the selection at once (noun-verb), then the hot grip.
  m_draftLine->showResponse(draftInput(QJsonObject{{QStringLiteral("input"), QStringLiteral("text")},
                                                   {QStringLiteral("text"), QStringLiteral("grip_edit")}}));
  if (m_draftLine->runningCommand() == QLatin1String("grip_edit") && m_draftLine->ask() == QLatin1String("point")) {
    m_draftLine->givePoint(grip.at);
  }
  return true;
}

void DrawingWorkspace::draftGripHover(QPointF at) {
  std::optional<int> nearest;
  if (m_modelShown && !m_draftSelection.grips.isEmpty() && m_draftLine != nullptr &&
      m_draftLine->runningCommand().isEmpty()) {
    const double pixel = 1.0 / m_draftCanvas->pixelsPerUnit();
    nearest = draftGripNear(m_draftSelection.grips, at, (kGripPixels / 2.0 + kGripSlackPixels) * pixel);
  }
  if (nearest != m_draftHotGrip) {
    m_draftHotGrip = nearest;
    m_draftCanvas->update();
  }
}

void DrawingWorkspace::draftSelectionChanged() {
  m_draftSelectionStale = true;
  if (m_modelShown && m_draftCanvas != nullptr) {
    // Asked again at once, not only when the drawing area next paints
    // (paintModelSelection): the paint that follows draws the new
    // selection, not the one before it (mitcad#5347: the highlight and
    // grips lagged one change behind).
    if (!m_draftSelectionPending) {
      m_draftSelectionPending = true;
      afterEvent([this] {
        m_draftSelectionPending = false;
        refreshDraftSelection();
      });
    }
    m_draftCanvas->update();
  }
  // A sheet's (mitcad#7453, DrawingWorkspaceSheetSelect.cpp).
  sheetSelectionChanged();
  draftPanelFollowsSelection();
}

void DrawingWorkspace::draftPanelFollowsSelection() {
  // The panel shows the Model tab's selection's Properties (mitcad#5217):
  // built again once after a click, a window, Quick Select or Esc, not
  // while a command asks for input (its steps keep the panel as it is).
  if (!m_modelShown || m_draftPanelPending || m_draftLine == nullptr) {
    return;
  }
  m_draftPanelPending = true;
  afterEvent([this] {
    m_draftPanelPending = false;
    if (isOpen() && m_modelShown && m_tool == nullptr && m_draftLine->runningCommand().isEmpty()) {
      fillPanel();
    }
  });
}

void DrawingWorkspace::refreshDraftSelection() {
  if (m_host.modelBusy()) {
    // Queued while a job computes the model (a command line's answer run as
    // a job, whose wait runs the events): asked once the job is done, not
    // read from under it (mitcad#5993).
    m_draftSelectionStale = true;
    if (!m_draftSelectionPending) {
      m_draftSelectionPending = true;
      m_host.whenIdle(this, [this] {
        m_draftSelectionPending = false;
        refreshDraftSelection();
      });
    }
    return;
  }
  m_draftSelectionStale = false;
  if (!isOpen() || !m_modelShown || m_draftCanvas == nullptr) {
    return;
  }
  // The window shown and as much again round it, so that a pan within it
  // asks nothing.
  const QRectF shown = m_draftCanvas->shownWindow();
  const double pixel = 1.0 / m_draftCanvas->pixelsPerUnit();
  const QRectF window = shown.adjusted(-shown.width(), -shown.height(), shown.width(), shown.height());
  m_draftSelectionDrawing = m_drawing;
  m_draftSelectionWindow = window;
  m_draftSelectionPixel = pixel;
  QElapsedTimer clock;
  clock.start();
  const QJsonObject answer =
      draftingQuery(draftSelectionQuery(DraftSelectSpace{m_drawing, std::nullopt}, window, pixel));
  m_draftSelection = DraftSelectionState::fromAnswer(answer);
  // The highlight's query and its reading timed (mitcad#5315): a large
  // selection is shown within the UI tests' frame limit.
  qDebug().noquote() << QStringLiteral("Drafting selection asked in %1 ms, %2 selected")
                            .arg(clock.elapsed())
                            .arg(m_draftSelection.count);
  if (m_draftHotGrip && *m_draftHotGrip >= m_draftSelection.grips.size()) {
    m_draftHotGrip.reset();
  }
  const QString shownLine = QStringLiteral("Drafting selection shown: %1 selected, %2 grips, %3 drawn%4")
                                .arg(m_draftSelection.count)
                                .arg(m_draftSelection.grips.size())
                                .arg(m_draftSelection.drawn)
                                .arg(m_draftSelection.more ? QStringLiteral(", more not drawn") : QString());
  if (shownLine != m_loggedDraftSelection) {
    m_loggedDraftSelection = shownLine;
    qDebug().noquote() << shownLine;
  }
  m_draftCanvas->update();
}

void DrawingWorkspace::paintModelSelection(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) {
  if (!isOpen() || !m_modelShown) {
    return;
  }
  // Asked again after a change, for another drawing, or when the view
  // left the window it was asked for or zoomed past a power of two.
  const QRectF shown = m_draftCanvas->shownWindow();
  const double pixel = 1.0 / m_draftCanvas->pixelsPerUnit();
  const bool moved = m_draftSelection.count > 0 && shown.isValid() &&
                     (!m_draftSelectionWindow.contains(shown) || pixel < m_draftSelectionPixel / 2.0 ||
                      pixel > m_draftSelectionPixel * 2.0);
  if ((m_draftSelectionStale || m_draftSelectionDrawing != m_drawing || moved) && !m_draftSelectionPending) {
    m_draftSelectionPending = true;
    afterEvent([this] {
      m_draftSelectionPending = false;
      refreshDraftSelection();
    });
  }
  if (m_draftSelectionDrawing != m_drawing) {
    return;
  }
  // The roles' variants by the background drawn (mitcad#5227).
  const DraftMarkColors marks = draftMarkColors(m_draftCanvas->backgroundShown());
  paintDraftSelection(painter, m_draftSelection, toWidget, marks.select, marks.hover, m_draftHotGrip);
}

} // namespace mitcad::drawings
