// SPDX-License-Identifier: MIT
// The 2D drafting command line in the Drawing workspace (mitcad#4735,
// app/COMMANDS.md "2D drafting: the command line in a drawing"):
// DraftCommandLine under the sheet, its inputs run as the model's
// drafting_command_line on the current sheet's paper space, each response
// logged for the UI tests; the user's alias file read into the design's
// command line (drafting_aliases) and its commands with their aliases
// given to the line's completion, and the user's hatch pattern file
// (drafting_hatch_patterns, mitcad#4746); the snaps on the sheet and on the
// Model tab's drawing area while a command asks for a point (mitcad#4738,
// DraftSnap.hpp). The Model tab and the drafting view (mitcad#4737,
// app/COMMANDS.md "2D drafting: the Model tab and the drafting view"): the
// model space's drawing area, the sheet's drafting tiles, the command
// line's pointer, clicks, Zoom and Pan. Measure, inquiry and the
// clipboard (mitcad#4750, app/COMMANDS.md "2D drafting: measure, inquiry
// and the clipboard"): the reports' rows over the line, the copies' clips
// on the system clipboard. The command history shown over the drawing area
// (mitcad#5239, DraftCommandHistory.hpp).
#include "DrawingWorkspace.hpp"

#include <exception>
#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QApplication>
#include <QDebug>
#include <QDir>
#include <QElapsedTimer>
#include <QEvent>
#include <QHBoxLayout>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QTabBar>
#include <QTransform>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QStringList>
#include <QLineEdit>
#include <QStandardPaths>
#include <QVBoxLayout>
#include <QClipboard>
#include <QCryptographicHash>
#include <QGuiApplication>
#include <QMimeData>

#include "../browser/DocumentHost.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/ResultRows.hpp"
#include "../mcp/LogNames.hpp"
#include "../sketch/SketchClipboard.hpp"
#include "../view/SelectionLook.hpp"
#include "DraftBackground.hpp"
#include "DraftCommandHistory.hpp"
#include "DraftCommandLine.hpp"
#include "DraftImages.hpp"
#include "DraftSnap.hpp"
#include "DraftSnapToggles.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"
#include "ViewName.hpp"
#include "ViewportPlacing.hpp"

namespace mitcad::drawings {
namespace {

// The user's drafting alias file: `MITCAD_DRAFTING_ALIASES` when it is set
// (the UI tests' own), else `drafting-aliases.txt` in the application's
// settings folder. A file that is not there gives the classic aliases.
QString draftAliasPath() {
  const QString given = qEnvironmentVariable("MITCAD_DRAFTING_ALIASES");
  if (!given.isEmpty()) {
    return given;
  }
  return QDir(QStandardPaths::writableLocation(QStandardPaths::AppConfigLocation))
      .filePath(QStringLiteral("drafting-aliases.txt"));
}

// The user's hatch pattern file (mitcad#4746): `MITCAD_DRAFTING_PATTERNS`
// when it is set (the UI tests' own), else `drafting-patterns.pat` in the
// application's settings folder, beside the alias file. Its patterns are
// found before MitCad's own of the same name; a file that is not there
// leaves MitCad's own alone.
QString draftPatternPath() {
  const QString given = qEnvironmentVariable("MITCAD_DRAFTING_PATTERNS");
  if (!given.isEmpty()) {
    return given;
  }
  return QDir(QStandardPaths::writableLocation(QStandardPaths::AppConfigLocation))
      .filePath(QStringLiteral("drafting-patterns.pat"));
}

QString compactJson(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

QString clipHash(const QByteArray& bytes) {
  return QString::fromLatin1(QCryptographicHash::hash(bytes, QCryptographicHash::Sha1).toHex());
}

// A report's rows as the result card shows them: the name and the value
// in the drawing's formats, the main one larger.
std::vector<Inspection::Value> reportValues(const QJsonArray& rows) {
  std::vector<Inspection::Value> values;
  for (const QJsonValue& entry : rows) {
    const QJsonObject row = entry.toObject();
    Inspection::Value value;
    value.name = row.value(QStringLiteral("name")).toString();
    value.value = row.value(QStringLiteral("shown")).toString();
    value.main = row.value(QStringLiteral("main")).toBool();
    values.push_back(std::move(value));
  }
  return values;
}

// Calls `taken` when the watched widget takes the keys.
class FocusHook : public QObject {
public:
  FocusHook(QWidget* widget, std::function<void()> taken) : QObject(widget), taken_(std::move(taken)) {
    widget->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::FocusIn) {
      taken_();
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<void()> taken_;
};

// The drafting tiles of a sheet asked at this pixel (sheet millimetres):
// fine enough for the sheet zoomed in far, so that its zoom asks nothing.
constexpr double kSheetPixel = 0.05;

// A sheet's model space viewports and the details of them (mitcad#6960):
// their view ids.
QList<int> modelSpaceViews(const QJsonObject& sheet) {
  QList<int> ids;
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    if (showsModelSpace(view)) {
      ids << view.value(QStringLiteral("id")).toInt();
    }
  }
  return ids;
}

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// The drafting command line's input from the sheet (mitcad#4737): while a
// drafting command asks for a selection or one entity (mitcad#4742), the
// sheet's left clicks and drags are its (a point's click is the snaps',
// DrawingSheetView::DraftHooks, mitcad#4738): a press let go within the
// click distance a click, past it a window (mitcad#4739); and the
// pointer's place goes to it; otherwise the sheet has its clicks.
class SheetDraftHook : public QObject {
public:
  SheetDraftHook(DrawingSheetView* sheet, std::function<bool()> asks,
                 std::function<void(QPointF, double, Qt::KeyboardModifiers)> click,
                 std::function<void(QPointF, QPointF, Qt::KeyboardModifiers)> band,
                 std::function<void(std::optional<QPointF>)> pointer)
      : QObject(sheet), sheet_(sheet), asks_(std::move(asks)), click_(std::move(click)), band_(std::move(band)),
        pointer_(std::move(pointer)) {
    sheet->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == sheet_) {
      switch (event->type()) {
      case QEvent::MouseMove:
        pointer_(sheet_->toSheet(static_cast<QMouseEvent*>(event)->position()));
        break;
      case QEvent::Leave:
        pointer_(std::nullopt);
        break;
      case QEvent::MouseButtonPress:
      case QEvent::MouseButtonRelease:
      case QEvent::MouseButtonDblClick: {
        const auto* mouse = static_cast<QMouseEvent*>(event);
        if (mouse->button() == Qt::LeftButton && asks_()) {
          if (event->type() == QEvent::MouseButtonPress) {
            pressed_ = mouse->position();
            modifiers_ = mouse->modifiers();
          } else if (event->type() == QEvent::MouseButtonRelease && pressed_) {
            const QPointF from = *pressed_;
            pressed_.reset();
            const Qt::KeyboardModifiers modifiers = modifiers_ | mouse->modifiers();
            if ((mouse->position() - from).manhattanLength() >= QApplication::startDragDistance()) {
              band_(sheet_->toSheet(from), sheet_->toSheet(mouse->position()), modifiers);
            } else {
              click_(sheet_->toSheet(from), 1.0 / sheet_->pixelsPerMillimetre(), modifiers);
            }
          }
          return true;
        }
        break;
      }
      default:
        break;
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  DrawingSheetView* sheet_;
  std::function<bool()> asks_;
  std::function<void(QPointF, double, Qt::KeyboardModifiers)> click_;
  std::function<void(QPointF, QPointF, Qt::KeyboardModifiers)> band_;
  std::function<void(std::optional<QPointF>)> pointer_;
  // A left press at a selection prompt (widget pixels) and its keys.
  std::optional<QPointF> pressed_;
  Qt::KeyboardModifiers modifiers_;
};

} // namespace

void DrawingWorkspace::setUpDraftCommandLine(QVBoxLayout* column) {
  m_draftLine = new DraftCommandLine(this);
  column->addWidget(m_draftLine);
  m_draftLine->setBackend([this](const QJsonObject& input) { return draftInput(input); });
  m_draftLine->setWaits([this](std::function<void()> give) { return draftInputWaits(std::move(give)); });
  // The window's Undo and Redo keys, the user's own too (mitcad#6791).
  m_draftLine->setHistoryKeys([this](bool undo) {
    return m_host.commandKeys(undo ? QStringLiteral("edit.undo") : QStringLiteral("edit.redo"));
  });
  // The alias file read when the line first takes the keys, after the
  // focus change is done (the model command may wait for a job).
  new FocusHook(m_draftLine->field(), [this] {
    if (!m_draftAliasesRead) {
      afterEvent([this] { readDraftAliases(); });
    }
  });
  // Its place logged again when it moves (the window resized).
  new PlaceWatcher(m_draftLine, [this] { logButtons(); });
  // A response's view change (Zoom, Pan) on what is shown (mitcad#4737).
  // The room the strip takes when a command first asks (mitcad#5381):
  // the sheet's fit and the Model tab's zooms leave it free until then,
  // so that the drawing held in place as it is taken is not covered.
  const auto passStripRoom = [this] {
    const int room = m_draftLine->roomAhead();
    m_sheetView->setRoomBelow(room);
    if (m_draftCanvas != nullptr) {
      m_draftCanvas->setRoomBelow(room);
    }
  };
  passStripRoom();
  connect(m_draftLine, &DraftCommandLine::responded, this, [this, passStripRoom](const QJsonObject& response) {
    passStripRoom();
    draftResponded(response);
  });
  // The strip under the drawing area taking or giving back its lines
  // (mitcad#5381, the first command): the sheet and the Model tab's
  // drawing keep their place on the screen, only the area's bottom edge
  // moves. Each takes it at its next resizes, hidden ones too.
  connect(m_draftLine, &DraftCommandLine::stripResizing, this, [this] {
    m_sheetView->holdPlaceOnNextResize();
    if (m_draftCanvas != nullptr) {
      m_draftCanvas->holdPlaceOnNextResize();
    }
  });
  // U, Undo and Redo typed (mitcad#5228): the window's undo stack.
  connect(m_draftLine, &DraftCommandLine::undoAsked, this, &DrawingWorkspace::draftUndoAsked);
  connect(m_draftLine, &DraftCommandLine::redoAsked, this, &DrawingWorkspace::draftRedoAsked);
  // What is typed in the model space's drawing area goes on to the line.
  if (m_draftCanvas != nullptr) {
    m_draftCanvas->setKeyTarget(m_draftLine->field());
  }
  // On a sheet while a command runs (mitcad#7747).
  if (m_sheetView != nullptr) {
    m_sheetView->setDraftKeyTarget(m_draftLine->field());
  }
  setUpDraftSnaps();
  setUpDraftSnapToggles(column);
  // The Object snap menu (mitcad#7755, DrawingWorkspaceSnapMenu.cpp).
  setUpDraftSnapMenu();
  // Selection and grips (mitcad#4739, DrawingWorkspaceSelect.cpp).
  setUpDraftSelection();
  // Texts in place (mitcad#4744, DrawingWorkspaceText.cpp).
  setUpDraftText();
  setUpDraftReport(column);
  setUpDraftHistory();
  // Plot to Sheet, Model Space View and a model space view's editing on
  // the sheet (mitcad#5584, DrawingWorkspacePlotToSheet.cpp).
  setUpPlotToSheet();
  // The Quick Select and Image Adjust dialogs (mitcad#5453,
  // DrawingWorkspaceSelectDialogs.cpp).
  setUpDraftDialogs();
}

bool DrawingWorkspace::draftAsksPoint() const {
  // A point, or a length or an angle from the step's base point, asked by
  // a running command.
  const QString ask = m_draftLine->ask();
  return isOpen() && !m_draftLine->runningCommand().isEmpty() &&
         (ask == QLatin1String("point") || ask == QLatin1String("distance") || ask == QLatin1String("angle"));
}

void DrawingWorkspace::setUpDraftSnaps() {
  // The live previews (mitcad#5542) take each answer of the command line
  // before the snaps ask again for its step.
  setUpDraftPreviews();
  // One snapper on the sheet's paper space while a sheet is shown, one on
  // the model space while the Model tab shows it (mitcad#4737).
  const auto make = [this](bool onSheet) {
    auto* snapper = new DraftSnapper(this);
    snapper->setQuery([this, onSheet](const QPointF& at, double aperture, std::optional<double> time) {
      return draftSnapQuery(at, aperture, time, onSheet);
    });
    snapper->setActive([this, onSheet] {
      return m_modelShown != onSheet && (draftAsksPoint() || m_symbolBasePicked);
    });
    snapper->setGive([this](const QPointF& at) {
      // Export as Symbol's base point, else the running command's point.
      if (!giveSymbolBase(at)) {
        m_draftLine->givePoint(at);
      }
    });
    // An object clicked at a point step that takes one too (mitcad#5562).
    snapper->setGivePick([this](const QString& handle, const QPointF& at) { m_draftLine->givePick(handle, at); });
    snapper->setPointer([this](std::optional<QPointF> at) { m_draftLine->setPointer(at); });
    // The marker's variant by the background drawn (mitcad#5227).
    snapper->setDarkBackground([this, onSheet] { return draftBackgroundDark(onSheet); });
    // Each answer of the command line: the snap asked again for its next
    // step (its base point, an override typed), or cleared when no point
    // is asked.
    connect(m_draftLine, &DraftCommandLine::responded, snapper, [snapper] { snapper->refresh(); });
    // The live preview follows where a click would land (mitcad#5542).
    followDraftSnap(snapper, onSheet);
    return snapper;
  };
  m_draftSnapper = make(true);
  m_canvasSnapper = make(false);
  if (m_sheetView != nullptr) {
    m_draftSnapper->setView(m_sheetView);
    DrawingSheetView::DraftHooks hooks;
    // Shift or Alt held: free of every snap, as the sheet's own tools
    // (mitcad#7453).
    hooks.move = [this](const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers) {
      m_draftFree = DrawingSheetView::dragsFreely(modifiers);
      return m_draftSnapper->move(at, mmPerPixel);
    };
    hooks.press = [this](const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers) {
      m_draftFree = DrawingSheetView::dragsFreely(modifiers);
      return draftSnapPress(m_draftSnapper, at, mmPerPixel, true);
    };
    hooks.leave = [this] { m_draftSnapper->leave(); };
    // Esc by a right click, Enter, and the paper space's entities picked
    // with no command running (mitcad#7453, DrawingWorkspaceSheetSelect.cpp).
    hooks.running = [this] { return isOpen() && !m_modelShown && !m_draftLine->runningCommand().isEmpty(); };
    hooks.key = [this](QKeyEvent* event) { return sheetDraftKey(event); };
    hooks.take = [this](const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers) {
      return sheetDraftTake(at, mmPerPixel, modifiers);
    };
    hooks.drag = [this](const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers) {
      sheetDraftDragged(at, mmPerPixel, modifiers);
    };
    hooks.drop = [this](const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers, bool moved) {
      sheetDraftDropped(at, mmPerPixel, modifiers, moved);
    };
    hooks.hover = [this](const std::optional<QPointF>& at, double mmPerPixel) {
      return sheetDraftHover(at, mmPerPixel);
    };
    hooks.menu = [this](const QPointF& at, double mmPerPixel) { return sheetDraftMenu(at, mmPerPixel); };
    hooks.erase = [this] { return sheetDraftErase(); };
    connect(m_sheetView, &DrawingSheetView::dragCancelled, this, [this] { sheetDraftDragCancelled(); });
    hooks.paint = [this](QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) {
      // What of the paper space is selected and hovered, under the rest.
      paintSheetSelection(painter, toWidget);
      // The paper space's constraints (mitcad#4753) over the sheet's
      // picture, never into it (nor into a print), under the snap.
      paintSheetConstraintMarks(painter, toWidget);
      // An open drawing sketch's overlays (mitcad#5832).
      paintSketchOverlay(painter, toWidget);
      paintDraftPreview(painter, toWidget, true);
      // A model space view placed or edited (mitcad#5584).
      paintPlotPreview(painter, toWidget, true);
      // A linked leader's or an offset's first point to the pointer
      // (mitcad#5816).
      paintLinkPreview(painter, toWidget);
      paintLinkTarget(painter, toWidget);
      paintViewportEditing(painter, toWidget);
      paintDraftMark(painter, toWidget, true);
      m_draftSnapper->paint(painter, toWidget);
    };
    m_sheetView->setDraftHooks(std::move(hooks));
  }
  if (m_draftCanvas != nullptr) {
    m_canvasSnapper->setView(m_draftCanvas);
    DraftingCanvas::SnapHooks hooks;
    hooks.move = [this](const QPointF& at, double unitsPerPixel) { return m_canvasSnapper->move(at, unitsPerPixel); };
    hooks.press = [this](const QPointF& at, double unitsPerPixel) {
      return draftSnapPress(m_canvasSnapper, at, unitsPerPixel, false);
    };
    hooks.leave = [this] { m_canvasSnapper->leave(); };
    hooks.paint = [this](QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) {
      paintDraftPreview(painter, toWidget, false);
      // Plot to Sheet's area (mitcad#5584).
      paintPlotPreview(painter, toWidget, false);
      paintDraftMark(painter, toWidget, false);
      m_canvasSnapper->paint(painter, toWidget);
    };
    m_draftCanvas->setSnapHooks(std::move(hooks));
  }
  // The point a step marks (mitcad#5221), with each answer.
  connect(m_draftLine, &DraftCommandLine::responded, this,
          [this](const QJsonObject& response) { takeDraftMark(response); });
}

void DrawingWorkspace::takeDraftMark(const QJsonObject& response) {
  std::optional<QPointF> mark;
  const QJsonArray at = response.value(QStringLiteral("prompt")).toObject().value(QStringLiteral("mark")).toArray();
  if (at.size() == 2) {
    mark = QPointF(at.at(0).toDouble(), at.at(1).toDouble());
  }
  if (mark == m_draftMark) {
    return;
  }
  m_draftMark = mark;
  if (mark) {
    qDebug().noquote() << QStringLiteral("Drafting mark at %1,%2").arg(mark->x()).arg(mark->y());
  }
  if (m_sheetView != nullptr) {
    m_sheetView->update();
  }
  if (m_draftCanvas != nullptr) {
    m_draftCanvas->update();
  }
}

void DrawingWorkspace::paintDraftMark(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                                      bool onSheet) const {
  if (!m_draftMark || m_modelShown == onSheet) {
    return;
  }
  // A square about the point as a grip's, its outline in the hover color.
  constexpr double half = 5.0;
  const QPointF c = toWidget(*m_draftMark);
  QPen pen(hoverColor(), 2.0);
  pen.setCosmetic(true);
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setPen(pen);
  painter.setBrush(Qt::NoBrush);
  painter.drawRect(QRectF(c.x() - half, c.y() - half, 2.0 * half, 2.0 * half));
  painter.restore();
}

void DrawingWorkspace::setUpDraftSnapToggles(QVBoxLayout* column) {
  // Under the command line, in both layouts; their keys while the sheet,
  // the Model tab's drawing area or the command line has the keys.
  m_snapToggles = new DraftSnapToggles(this);
  column->addWidget(m_snapToggles);
  // Clear of the window's edges as the bar above (mitcad#5347): the view
  // margin of the Floating layout (docs/ui-conventions.md, Spacing), also
  // under the toggles, where the window ends; the bar's own 6 px in the
  // Docked one, where the status bar is under them.
  const bool floating = chromeStyle() == ChromeStyle::Floating;
  const int edge = floating ? FloatingLayout::kMargin : 6;
  m_draftLine->layout()->setContentsMargins(edge, 0, edge, 0);
  m_snapToggles->layout()->setContentsMargins(edge, 0, edge, floating ? edge : 0);
  m_snapToggles->takeKeysOf(m_draftLine->field());
  m_snapToggles->takeKeysOf(m_sheetView);
  m_snapToggles->takeKeysOf(m_draftCanvas);
  connect(m_snapToggles, &DraftSnapToggles::turnAsked, this, [this](const QString& key, bool on, const QString& by) {
    // After the key's or the click's handling: the model command may wait
    // for a job.
    afterEvent([this, key, on, by] { turnDraftSnap(key, on, by); });
  });
  // Their places logged again when they move (the window resized).
  new PlaceWatcher(m_snapToggles, [this] { logButtons(); });
}

void DrawingWorkspace::turnDraftSnap(const QString& key, bool on, const QString& by) {
  qDebug().noquote() << QStringLiteral("Drafting snap toggle %1: %2 %3")
                            .arg(by, key, on ? QStringLiteral("on") : QStringLiteral("off"));
  QJsonObject result;
  if (!isOpen() || m_cutSheet ||
      !run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_snap_settings")},
                       {QStringLiteral("drawing"), m_drawing},
                       {key, on}},
           &result)) {
    // Refused (said in the status bar): the toggles as the drawing has them.
    m_snapToggles->setSettings(m_answer.value(QStringLiteral("drafting_snaps")).toObject());
    return;
  }
  showDraftSnapSettings(result.value(QStringLiteral("snaps")).toObject());
  // The snap at the pointer asked again with the new settings.
  m_draftSnapper->refresh();
  m_canvasSnapper->refresh();
}

void DrawingWorkspace::showDraftSnapSettings(const QJsonObject& snaps) {
  if (m_snapToggles == nullptr || snaps.isEmpty()) {
    return;
  }
  m_snapToggles->setSettings(snaps);
  // For the UI tests: the toggles as they show, when that changes.
  const QString state = m_snapToggles->stateText();
  if (state != m_loggedSnapToggles) {
    m_loggedSnapToggles = state;
    qDebug().noquote() << QStringLiteral("Drafting snap toggles: %1").arg(state);
  }
}

QJsonObject DrawingWorkspace::draftSnapQuery(const QPointF& at, double aperture, std::optional<double> time,
                                             bool onSheet) {
  if (!isOpen()) {
    return {};
  }
  // The sheet's paper space, or the model space without a sheet.
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_snap")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("aperture"), aperture}};
  if (onSheet) {
    query.insert(QStringLiteral("sheet"), m_sheet);
    // The views' points and the drawing's Snap to Grid too, Shift or Alt
    // free of them; what a drag moves does not snap to where it was
    // (mitcad#7453).
    if (draftSnapsOnViews()) {
      query.insert(QStringLiteral("sheet_snaps"), true);
      if (m_draftFree) {
        query.insert(QStringLiteral("free"), true);
      }
      if (!m_sheetMoving.isEmpty()) {
        query.insert(QStringLiteral("except"), QJsonArray::fromStringList(m_sheetMoving));
      }
    }
  }
  // The Object snap menu's choices for this drawing (mitcad#7755).
  if (!m_draftSnapChanges.isEmpty()) {
    query.insert(QStringLiteral("running_changes"), m_draftSnapChanges);
  }
  if (time) {
    query.insert(QStringLiteral("time"), *time);
  }
  try {
    return readModel().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drafting snap not asked: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return {};
  }
}

bool DrawingWorkspace::draftInputWaits(std::function<void()> give) {
  const bool waits = m_draftTurn.waits(m_host, this, [this, drawing = m_drawing, give = std::move(give)] {
    // Not into another drawing shown meanwhile.
    if (isOpen() && m_drawing == drawing) {
      qInfo().noquote() << QStringLiteral("Drafting input goes on: the model is idle");
      give();
    }
  });
  if (waits) {
    qInfo().noquote() << QStringLiteral("Drafting input waits until the model is idle");
  }
  return waits;
}

bool DrawingWorkspace::draftSnapPress(DraftSnapper* snapper, QPointF at, double pixel, bool onSheet) {
  // The click waits, not only the point it gives: its snap is the model's
  // answer too. By then the step may ask for something else than a point.
  if (draftAsksPoint() && draftInputWaits([this, snapper, at, pixel, onSheet, freely = m_draftFree] {
        m_draftFree = freely; // as clicked
        if (!snapper->press(at, pixel)) {
          draftPoint(at, pixel, onSheet);
        }
      })) {
    return true;
  }
  return snapper->press(at, pixel);
}

QJsonObject DrawingWorkspace::draftInput(const QJsonObject& input) {
  if (!isOpen()) {
    return QJsonObject{{QStringLiteral("message"), tr("Open a drawing to type drafting commands.")}};
  }
  if (!m_draftAliasesRead) {
    readDraftAliases();
  }
  // Quick Select, Image Adjust and PDF Adjust typed alone (mitcad#5453):
  // their dialogs; with a dash before the name, the model's steps.
  if (const QJsonObject dialog = draftDialogInput(input); !dialog.isEmpty()) {
    return dialog;
  }
  // Plot to Sheet and Model Space View (mitcad#5584): the app's own
  // commands on the line, their steps answered here.
  if (plotTakes(input)) {
    return plotInput(input);
  }
  // Linked Leader, View Offset, Place by Point and Edit Link
  // (mitcad#5816): the app's own commands on the line too.
  if (linkTakes(input)) {
    return linkInput(input);
  }
  // In the model space while the Model tab shows it, else in the sheet's
  // paper space (mitcad#4737).
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_command_line")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("input"), input}};
  if (!m_modelShown) {
    command.insert(QStringLiteral("sheet"), m_sheet);
  }
  // A clip copied in another design, for PasteClip (mitcad#4750).
  const QJsonValue clip = draftClipToGive();
  if (clip.isObject()) {
    command.insert(QStringLiteral("clipboard"), clip);
  }
  // The design's folder (empty while it is not saved): External References
  // and Attach External Reference read drawing files from it (mitcad#4755).
  command.insert(QStringLiteral("base"), m_host.documentFolder());
  setDraftingImageFolder(m_host.documentFolder());
  // The drawing files open in tabs with changes not saved, which Edit
  // Reference refuses (mitcad#5215).
  if (m_unsavedDrawingFiles) {
    const QStringList unsaved = m_unsavedDrawingFiles();
    if (!unsaved.isEmpty()) {
      command.insert(QStringLiteral("unsaved"), QJsonArray::fromStringList(unsaved));
    }
  }
  // The window shown, which View's Save saves (mitcad#5226).
  if (const QJsonArray shown = draftShownWindow(); !shown.isEmpty()) {
    command.insert(QStringLiteral("shown"), shown);
  }
  QJsonObject result;
  QElapsedTimer clock;
  clock.start();
  if (!run(command, &result)) {
    // Refused by the model (shown in the status bar) or cancelled: the
    // line shows it as a refusal, the step it asked for gone.
    const QString why = m_host.lastCancelled() ? QString() : mitcad::modelMessage(m_host.lastError());
    return QJsonObject{{QStringLiteral("message"), why}};
  }
  // How long the model took to answer the input, the scene's refresh after
  // it included (mitcad#5315: Quick Select and Select Similar on a large
  // model space within the UI tests' frame limit), logged before the
  // answer so that a test waiting for the answer finds it.
  qDebug().noquote() << QStringLiteral("Drafting command answered in %1 ms").arg(clock.elapsed());
  qDebug().noquote() << QStringLiteral("Drafting command line: %1").arg(compactJson(result));
  return result;
}

void DrawingWorkspace::readDraftAliases() {
  if (m_draftAliasesRead || !isOpen() || !m_host.canChangeModel()) {
    return;
  }
  m_draftAliasesRead = true;
  const QString path = draftAliasPath();
  QString text;
  QFile file(path);
  if (file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    text = QString::fromUtf8(file.readAll());
  }
  QJsonObject result;
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_aliases")},
                            {QStringLiteral("text"), text}};
  if (!m_host.runModelCommand(command, &result)) {
    m_draftAliasesRead = false;
    return;
  }
  // Completion's names: each command's name and its aliases, as typed.
  QStringList names;
  for (const QJsonValue& value : result.value(QStringLiteral("commands")).toArray()) {
    const QJsonObject entry = value.toObject();
    names << entry.value(QStringLiteral("name")).toString();
    for (const QJsonValue& alias : entry.value(QStringLiteral("aliases")).toArray()) {
      names << alias.toString().toUpper();
    }
  }
  // The app's own (mitcad#5584, DrawingWorkspacePlotToSheet.cpp).
  names << QStringLiteral("Plot to Sheet") << QStringLiteral("PTS") << QStringLiteral("Model Space View")
        << QStringLiteral("MSV");
  m_draftLine->setCommandNames(names);
  qDebug().noquote() << QStringLiteral("Drafting commands: %1").arg(names.join(QStringLiteral(", ")));
  // A line of the file that could not be read: said in the status bar,
  // each logged.
  const QJsonArray problems = result.value(QStringLiteral("problems")).toArray();
  for (const QJsonValue& problem : problems) {
    qDebug().noquote() << QStringLiteral("Drafting alias file %1: %2").arg(path, logname::text(problem.toString()));
  }
  // The user's hatch patterns (mitcad#4746), read with the aliases.
  const QString patternPath = draftPatternPath();
  QFile patternFile(patternPath);
  QJsonArray patternProblems;
  if (patternFile.open(QIODevice::ReadOnly | QIODevice::Text)) {
    QJsonObject patterns;
    const QJsonObject patternCommand{{QStringLiteral("cmd"), QStringLiteral("drafting_hatch_patterns")},
                                     {QStringLiteral("text"), QString::fromUtf8(patternFile.readAll())}};
    if (m_host.runModelCommand(patternCommand, &patterns)) {
      patternProblems = patterns.value(QStringLiteral("problems")).toArray();
      QStringList user;
      for (const QJsonValue& name : patterns.value(QStringLiteral("user")).toArray()) {
        user << name.toString();
      }
      qDebug().noquote() << QStringLiteral("Drafting hatch patterns: %1").arg(user.join(QStringLiteral(", ")));
    }
  }
  for (const QJsonValue& problem : patternProblems) {
    qDebug().noquote() << QStringLiteral("Drafting pattern file %1: %2")
                              .arg(patternPath, logname::text(problem.toString()));
  }
  if (!problems.isEmpty()) {
    setStatus(mitcad::modelMessage(problems.first().toString()), true);
  } else if (!patternProblems.isEmpty()) {
    setStatus(mitcad::modelMessage(patternProblems.first().toString()), true);
  }
}

void DrawingWorkspace::setUpModelTab() {
  // The sheet tab bar's first tab, as established drafting programs have it
  // (owner's decisions of 14.12.2026), its data no sheet's: a press on it
  // shows the model space and is kept from the bar, so that it is never
  // dragged (eventFilter); the sheets' tabs follow it (showSheet).
  const bool updating = m_updatingTabs;
  m_updatingTabs = true;
  m_tabs->insertTab(kModelTab, tr("Model"));
  m_tabs->setTabData(kModelTab, kModelTabData);
  m_tabs->setTabToolTip(kModelTab, tr("Shows the drawing's model space"));
  m_updatingTabs = updating;
}

void DrawingWorkspace::setUpDraftCanvas(QHBoxLayout* body) {
  // The images of the drafting tiles painted from their files' pyramids,
  // relative paths against the design's folder (mitcad#5219).
  installDraftingImages();
  setDraftingImageFolder(m_host.documentFolder());
  m_draftCanvas = new DraftingCanvas;
  m_draftCanvas->hide();
  body->addWidget(m_draftCanvas, 1);
  m_draftCanvas->setAsk([this](const QJsonObject& query) {
    // Painted in the wait of a job (mitcad#6114): what it shows stays, and
    // it asks again once the model is idle.
    if (m_host.modelHeld()) {
      if (!m_draftRedrawWaits) {
        m_draftRedrawWaits = true;
        m_host.whenIdle(this, [this] {
          m_draftRedrawWaits = false;
          if (isOpen() && m_modelShown) {
            m_draftCanvas->refresh();
          }
        });
      }
      return QJsonObject();
    }
    return draftingQuery(query);
  });
  m_draftCanvas->setAfterEvent([this](std::function<void()> call) { afterEvent(std::move(call)); });
  connect(m_draftCanvas, &DraftingCanvas::pointerMoved, this, [this](QPointF at) { m_draftLine->setPointer(at); });
  connect(m_draftCanvas, &DraftingCanvas::pointerLeft, this, [this] { m_draftLine->setPointer(std::nullopt); });
  connect(m_draftCanvas, &DraftingCanvas::clicked, this,
          [this](QPointF at, double pixel) { draftPoint(at, pixel, false); });
  // Esc ends the running command; with none running it clears the
  // selection (mitcad#4739), as the command line's Esc does.
  connect(m_draftCanvas, &DraftingCanvas::escapePressed, this, [this] {
    if (!endSymbolBase()) {
      m_draftLine->cancel();
    }
  });
  // The sheet's clicks while a drafting command asks for a selection or
  // one entity (a point's are the snaps', setUpDraftSnaps) and its
  // pointer.
  new SheetDraftHook(
      m_sheetView,
      [this] {
        const QString ask = m_draftLine->ask();
        return !m_draftLine->runningCommand().isEmpty() &&
               (ask == QLatin1String("selection") || ask == QLatin1String("entity"));
      },
      // A click at a selection prompt selects (mitcad#4739); at a step
      // that asks for one entity it picks one (mitcad#4742).
      [this](QPointF at, double pixel, Qt::KeyboardModifiers modifiers) {
        if (m_draftLine->ask() == QLatin1String("selection")) {
          draftSelectAt(at, pixel, modifiers, true);
        } else {
          draftPoint(at, pixel, true);
        }
      },
      [this](QPointF from, QPointF to, Qt::KeyboardModifiers modifiers) {
        if (m_draftLine->ask() == QLatin1String("selection")) {
          draftSelectBand(from, to, modifiers, true);
        }
      },
      [this](std::optional<QPointF> at) {
        if (!m_modelShown) {
          m_draftLine->setPointer(at);
          // An entity step's live preview (mitcad#5542).
          draftPreviewPointer(at, true);
        }
      });
  m_sheetView->setDraftingOverlay([this](QPainter& painter, const QTransform& toWidget, double pixelsPerMillimetre) {
    paintSheetDrafting(painter, toWidget, pixelsPerMillimetre);
  });
  // The backgrounds of Preferences › Display (mitcad#5227).
  setUpDraftBackgrounds();
  // The constraints' marks on both (mitcad#4753).
  setUpDraftConstraints();
  // An open drawing sketch's editing overlays (mitcad#5832): asked first.
  setUpSketchOverlay();
}

QWidget* DrawingWorkspace::drawingArea() const {
  if (m_modelShown && m_draftCanvas != nullptr) {
    return m_draftCanvas;
  }
  return m_sheetView;
}

void DrawingWorkspace::showModelSpace(bool shown) {
  if (m_draftCanvas == nullptr || shown == m_modelShown) {
    return;
  }
  // An open drawing sketch is its sheet's, and only its tools show on the
  // ribbon (mitcad#6208): the Model tab finishes it, as closing does.
  if (shown) {
    leaveOpenSketch(QStringLiteral("the Model tab"));
  }
  m_modelShown = shown;
  // Sketch Mode (mitcad#5926) is the Model tab's: a sheet ends it.
  if (!shown && m_draftSketchMode) {
    m_draftSketchMode = false;
    qDebug().noquote() << QStringLiteral("Drafting Sketch Mode: off");
  }
  // A sheet's tool on (Base View, on at once after Create Drawing; a tool
  // chosen on the sheet) ends: its clicks are the hidden sheet's, and the
  // model space's clicks went to no command (mitcad#5346).
  if (shown && m_tool != nullptr) {
    setTool(nullptr);
  }
  // Its tab current, or the sheet's again.
  {
    const bool updating = m_updatingTabs;
    m_updatingTabs = true;
    m_tabs->setCurrentIndex(shown ? kModelTab : m_sheet + kFirstSheetTab);
    m_updatingTabs = updating;
  }
  if (shown) {
    m_draftCanvas->setDrawing(m_drawing);
    m_draftCanvas->setGrid(m_snapGrid, m_gridStep);
    // One space's selection at a time (mitcad#7453).
    dropSheetSelection();
    m_sheetView->hide();
    m_draftCanvas->show();
    m_draftCanvas->setFocus(Qt::OtherFocusReason);
    qDebug().noquote() << QStringLiteral("Drawing model space shown: %1").arg(m_drawing);
    // The panel shows its selection's Properties (mitcad#5217).
    draftPanelFollowsSelection();
  } else {
    m_draftCanvas->hide();
    m_sheetView->show();
    qDebug().noquote() << QStringLiteral("Drawing model space left for sheet %1").arg(m_sheet + 1);
    // The panel shows the sheet's own rows again, not the Model tab's
    // (mitcad#5347).
    afterEvent([this] {
      if (isOpen() && !m_modelShown) {
        fillPanel();
      }
    });
  }
  // The ribbon's sheet-only tools disabled on the Model tab (mitcad#5346).
  emit modelTabChanged(shown);
  // The ribbon's DRAFTING tab or the sheet's again (mitcad#5348).
  emit modelSpaceChanged(shown);
}

void DrawingWorkspace::startModelSpaceCommand(const QStringList& inputs, const QString& tool) {
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  qDebug().noquote() << QStringLiteral("Drawing tool %1 runs %2 in the model space").arg(tool, inputs.value(0));
  for (const QString& input : inputs) {
    m_draftLine->giveText(input);
  }
  if (m_draftCanvas != nullptr) {
    m_draftCanvas->setFocus(Qt::OtherFocusReason);
  }
}

void DrawingWorkspace::endDraftCommandForStep() {
  // The app's own commands on the line (Plot to Sheet, Linked Leader, …)
  // keep their steps: a changed drawing does not end them.
  if (!isOpen() || m_draftLine == nullptr || m_draftLine->runningCommand().isEmpty() || m_plot.active ||
      m_link.tool != LinkTool::None) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drafting command ended by Undo or Redo: %1").arg(m_draftLine->runningCommand());
  m_draftLine->cancel();
}

QJsonObject DrawingWorkspace::draftingQuery(const QJsonObject& query) const {
  try {
    return readModel().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drafting view refused: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return QJsonObject();
  }
}

void DrawingWorkspace::showSheetDrafting(const QJsonObject& sheet) {
  // The same sheet as it was, with drafting tiles over it: its items are
  // as they were, only its tiles may have changed (a drafting edit).
  const QString key = sheetKey();
  const bool drafting = m_paperTiles.tileCount() > 0 || !m_viewportTiles.isEmpty();
  if (drafting && key == m_shownSheetKey && sheet == m_shownSheet) {
    m_sheetView->sheetUnchanged();
  } else {
    m_sheetView->setSheet(sheet);
    m_shownSheet = sheet;
    m_shownSheetKey = key;
  }
  refreshDrafting(sheet);
}

void DrawingWorkspace::refreshDrafting(const QJsonObject& sheet) {
  if (m_modelShown) {
    m_draftCanvas->setGrid(m_snapGrid, m_gridStep);
    m_draftCanvas->refresh();
  }
  // The sheet's paper space and its model space viewports, each at the
  // sheet's pixel; only the tiles of the chunks an edit touched come.
  bool changed = false;
  const QString paperSpace = QStringLiteral("sheet %1").arg(m_sheet);
  const double w = sheet.value(QStringLiteral("width")).toDouble(297.0);
  const double h = sheet.value(QStringLiteral("height")).toDouble(210.0);
  const auto ask = [this, &changed](DraftingTiles& tiles, const DraftingViewKey& key, QJsonObject query) {
    query.insert(QStringLiteral("known"), tiles.known(key));
    QJsonObject answer = draftingQuery(query);
    if (answer.isEmpty()) {
      return;
    }
    int fresh = 0;
    const int before = tiles.tileCount();
    // A UCS changed alone repaints too: its icon (mitcad#4902).
    const DraftingUcs ucsBefore = tiles.ucs();
    if (!tiles.take(key, answer, &fresh)) {
      query.remove(QStringLiteral("known"));
      answer = draftingQuery(query);
      if (answer.isEmpty() || !tiles.take(key, answer, &fresh)) {
        return;
      }
    }
    changed = changed || fresh > 0 || tiles.tileCount() != before || tiles.ucs() != ucsBefore;
  };
  // What the paper space draws of its constraints (mitcad#4753): drawn
  // over the sheet's picture, so a change of them alone repaints the
  // sheet, not its picture.
  const QJsonObject marksBefore = m_paperTiles.constraints();
  {
    DraftingViewKey key;
    key.space = paperSpace;
    // The paper and as much again round it.
    key.window = QRectF(-w, -h, 3.0 * w, 3.0 * h);
    key.pixel = kSheetPixel;
    ask(m_paperTiles, key,
        QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_view")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("window"), QJsonArray{QJsonArray{key.window.left(), key.window.top()},
                                                           QJsonArray{key.window.right(), key.window.bottom()}}},
                    {QStringLiteral("pixel"), key.pixel}});
  }
  if (m_paperTiles.constraints() != marksBefore) {
    m_sheetView->update();
  }
  m_sheetMarks = parseDraftConstraintMarks(m_paperTiles.constraints());
  draftConstraintsUnmet(m_sheetMarks.unmet, true);
  const QList<int> views = modelSpaceViews(sheet);
  for (auto it = m_viewportTiles.begin(); it != m_viewportTiles.end();) {
    if (views.contains(it.key())) {
      ++it;
    } else {
      it = m_viewportTiles.erase(it);
      changed = true;
    }
  }
  for (const int id : views) {
    DraftingTiles& tiles = m_viewportTiles[id];
    // The pixel in the model space's units: the sheet's over the
    // viewport's scale (sheet millimetres per unit), as last answered.
    const double scale = tiles.viewport().value(QStringLiteral("scale")).toDouble(1.0);
    DraftingViewKey key;
    key.space = QStringLiteral("view %1 %2").arg(m_sheet).arg(id);
    key.pixel = kSheetPixel / (scale > 0.0 ? scale : 1.0);
    ask(tiles, key,
        QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_view")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), id},
                    {QStringLiteral("pixel"), key.pixel}});
  }
  if (changed) {
    int tiles = m_paperTiles.tileCount();
    for (const DraftingTiles& t : std::as_const(m_viewportTiles)) {
      tiles += t.tileCount();
    }
    qDebug().noquote() << QStringLiteral("Drawing sheet drafting: %1 tiles, %2 viewports").arg(tiles).arg(views.size());
    m_sheetView->draftingChanged();
  }
  // The paper space's selection as the change left it, or another sheet's
  // (mitcad#7453): asked for the sheet shown now, which lets the other's go.
  dropSheetHover();
  if (m_sheetSelection.count > 0) {
    sheetSelectionChanged();
  }
}

void DrawingWorkspace::paintSheetDrafting(QPainter& painter, const QTransform& toWidget,
                                          double pixelsPerMillimetre) const {
  // On the paper (white, or the color chosen in Preferences, mitcad#5227):
  // the ink following it, wipeouts in its color.
  const QColor paper = m_sheetView->paperColor();
  const QColor ink = draftInk(paper);
  m_paperTiles.paint(painter, toWidget, pixelsPerMillimetre, ink, paper);
  for (auto it = m_viewportTiles.cbegin(); it != m_viewportTiles.cend(); ++it) {
    const DraftingTiles& tiles = it.value();
    const QJsonObject viewport = tiles.viewport();
    const QJsonArray window = viewport.value(QStringLiteral("window")).toArray();
    const double scale = viewport.value(QStringLiteral("scale")).toDouble();
    if (window.size() != 2 || !(scale > 0.0)) {
      continue;
    }
    ViewportPlacement placement;
    placement.window = QRectF(pointOf(window.at(0)), pointOf(window.at(1))).normalized();
    placement.scale = scale; // sheet millimetres per unit
    placement.place = pointOf(viewport.value(QStringLiteral("place")));
    // Turned as the view is (mitcad#6837).
    placement.rotation = viewport.value(QStringLiteral("rotation")).toDouble();
    const QTransform toSheet = viewportTransform(placement, scale);
    const QTransform toDevice = toSheet * toWidget;
    // Clipped to its window, a detail to its circle (mitcad#6960).
    QPainterPath clip;
    if (viewport.contains(QStringLiteral("circle"))) {
      clip.addEllipse(placement.window);
    } else {
      clip.addRect(placement.window);
    }
    painter.save();
    painter.setClipPath(toDevice.map(clip), Qt::IntersectClip);
    // Panned or zoomed inside the view (mitcad#5584): the model moved in its
    // frame as the pointer and the wheel move it, until it is sent.
    tiles.paint(painter, toSheet * insideShown(it.key()) * toWidget, pixelsPerMillimetre, ink, paper);
    painter.restore();
  }
  // The paper space's UCS icon when its UCS is not the world's
  // (mitcad#4902): a sheet in the world's coordinates looks as it did.
  const DraftingUcs& ucs = m_paperTiles.ucs();
  if (!ucs.world) {
    const QRectF paperRect(0.0, 0.0, m_shownSheet.value(QStringLiteral("width")).toDouble(297.0),
                           m_shownSheet.value(QStringLiteral("height")).toDouble(210.0));
    const std::optional<DraftingUcsIcon> icon = draftingUcsIcon(ucs, toWidget, toWidget.mapRect(paperRect));
    if (icon) {
      paintDraftingUcsIcon(painter, *icon, ink);
    }
  }
}

void DrawingWorkspace::takeDraftOpen(const QJsonObject& response) {
  const QString file = response.value(QStringLiteral("open")).toString();
  if (file.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drafting Open Reference asked: %1").arg(QDir::toNativeSeparators(file));
  emit openReferenceRequested(file);
}

void DrawingWorkspace::draftResponded(const QJsonObject& response) {
  showDraftReport(response);
  takeDraftClip(response);
  takeDraftPlot(response);
  // Write Block started by the Drawing tab's entry (mitcad#5223).
  writeBlockAsked(response);
  symbolAsked(response); // Add Symbol's search (mitcad#6225)
  takeDraftRecover(response);
  takeDraftOpen(response);
  // On a sheet (mitcad#7453): a drag's command that ended leaves what it
  // moved selected; what the pointer was over may have changed; the views'
  // points a new command's clicks snap to worked out ahead.
  if (m_draftLine->runningCommand().isEmpty()) {
    sheetDraftCommandEnded();
  }
  dropSheetHover();
  prepareDraftSnaps();
  const QJsonObject change = response.value(QStringLiteral("view")).toObject();
  if (change.isEmpty()) {
    return;
  }
  const QString kind = change.value(QStringLiteral("change")).toString();
  qDebug().noquote() << QStringLiteral("Drafting view change: %1 on the %2")
                            .arg(kind, m_modelShown ? QStringLiteral("model space") : QStringLiteral("sheet"));
  // A named view restored (mitcad#5226): on its own space, switching to it.
  if (kind == QLatin1String("restore")) {
    const QRectF window(pointOf(change.value(QStringLiteral("min"))), pointOf(change.value(QStringLiteral("max"))));
    const bool paper = change.contains(QStringLiteral("paper"));
    const int sheet = paper ? change.value(QStringLiteral("sheet")).toInt(-2) : -1;
    if (sheet == -2) {
      // A sheet's view whose sheet is gone: nothing to show it on.
      setStatus(tr("The sheet of that view is not in the drawing."), true);
      return;
    }
    restoreNamedView(change.value(QStringLiteral("name")).toString(), sheet, window);
    return;
  }
  if (m_modelShown) {
    m_draftCanvas->applyViewChange(change);
    return;
  }
  // On the sheet: its millimetres.
  if (kind == QLatin1String("extents")) {
    m_sheetView->fit();
  } else if (kind == QLatin1String("window")) {
    m_sheetView->showSheetWindow(
        QRectF(pointOf(change.value(QStringLiteral("min"))), pointOf(change.value(QStringLiteral("max")))));
  } else if (kind == QLatin1String("scale")) {
    m_sheetView->zoomAboutMiddle(change.value(QStringLiteral("factor")).toDouble(1.0));
  } else if (kind == QLatin1String("pan")) {
    m_sheetView->panSheetBy(pointOf(change.value(QStringLiteral("by"))));
  }
  m_sheetView->update();
}

void DrawingWorkspace::draftPoint(QPointF at, double pixel, bool onSheet) {
  if (m_draftLine->runningCommand().isEmpty() ||
      draftInputWaits([this, at, pixel, onSheet] { draftPoint(at, pixel, onSheet); })) {
    return;
  }
  const QString ask = m_draftLine->ask();
  if (ask == QLatin1String("selection") || ask == QLatin1String("entity")) {
    if (ask == QLatin1String("selection")) {
      // The entity under the click added to the selection, which Enter
      // gives (mitcad#4739).
      draftSelectAt(at, pixel, Qt::NoModifier, onSheet);
      return;
    }
    // For a step that asks for one entity: the entity under the click,
    // within a few pixels, and where it was picked (mitcad#4742; a click
    // on nothing gives nothing). A step that takes some types only (a
    // line, an arc, a polyline's segment) gets the nearest of those, not
    // a dimension over the side meant (mitcad#5351).
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_pick")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                      {QStringLiteral("tolerance"), 5.0 * pixel}};
    if (onSheet) {
      query.insert(QStringLiteral("sheet"), m_sheet);
    }
    const QStringList types = m_draftLine->pickTypes();
    if (!types.isEmpty()) {
      query.insert(QStringLiteral("types"), QJsonArray::fromStringList(types));
    }
    const QJsonObject picked = draftingQuery(query).value(QStringLiteral("entity")).toObject();
    const QString handle = picked.value(QStringLiteral("handle")).toString();
    if (handle.isEmpty()) {
      if (onSheet) {
        tellModelLine(at);
      }
      return;
    }
    m_draftLine->givePick(handle, at);
    return;
  }
  m_draftLine->givePoint(at);
}

void DrawingWorkspace::setUpDraftReport(QVBoxLayout* column) {
  // Over the command line, hidden until a measure or List reports.
  m_draftReport = new ResultRows(QStringLiteral("Drafting"), this);
  m_draftReport->setObjectName(QStringLiteral("draftReport"));
  column->insertWidget(column->indexOf(m_draftLine), m_draftReport);
}

void DrawingWorkspace::setUpDraftHistory() {
  // Its left edge on the command line's: the strip's edge
  // (setUpDraftSnapToggles) in either layout.
  const int edge = chromeStyle() == ChromeStyle::Floating ? FloatingLayout::kMargin : 6;
  m_draftHistory = new DraftCommandHistory(m_draftLine, {m_sheetView, m_draftCanvas}, edge, this);
}

void DrawingWorkspace::showDraftReport(const QJsonObject& response) {
  if (m_draftReport == nullptr) {
    return;
  }
  const QString command = response.value(QStringLiteral("command")).toString();
  const QJsonObject report = response.value(QStringLiteral("report")).toObject();
  if (report.isEmpty()) {
    // Another command started: the last report goes.
    if (!command.isEmpty() && command != m_draftReportCommand && !m_draftReport->isEmpty()) {
      m_draftReport->set(Inspection());
      m_draftReportCommand.clear();
    }
    return;
  }
  Inspection result;
  result.values = reportValues(report.value(QStringLiteral("rows")).toArray());
  for (const QJsonValue& entry : report.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = entry.toObject();
    Inspection::Group shown;
    shown.title = group.value(QStringLiteral("title")).toString();
    shown.values = reportValues(group.value(QStringLiteral("rows")).toArray());
    result.groups.push_back(std::move(shown));
  }
  m_draftReport->set(result);
  // Measure goes on measuring: its next report replaces this one.
  m_draftReportCommand = command.isEmpty() ? report.value(QStringLiteral("kind")).toString() : command;
}

void DrawingWorkspace::takeDraftClip(const QJsonObject& response) {
  const QJsonObject clip = response.value(QStringLiteral("clipboard")).toObject();
  if (clip.isEmpty()) {
    return;
  }
  const QByteArray bytes = QJsonDocument(clip).toJson(QJsonDocument::Compact);
  // On the system clipboard (application/x-mitcad-drafting, mitcad#4750),
  // which a sketch's Paste takes too (mitcad#4754).
  mitcad::sketch::putDraftingClip(bytes);
  // The design's command line holds it already.
  m_draftClipGiven = clipHash(bytes);
  qDebug().noquote() << QStringLiteral("Drafting clip copied: %1 entities")
                            .arg(clip.value(QStringLiteral("entities")).toArray().size());
}

QJsonValue DrawingWorkspace::draftClipToGive() {
  QByteArray bytes = mitcad::sketch::draftingClipOnClipboard();
  // A sketch's copy (mitcad#4754): its curves, points and texts as the
  // drafting clip the model made with it.
  const bool fromSketch = bytes.isEmpty();
  if (fromSketch) {
    bytes = mitcad::sketch::draftingClipOfFragment(mitcad::sketch::sketchFragmentOnClipboard());
  }
  if (bytes.isEmpty()) {
    return QJsonValue();
  }
  const QString hash = clipHash(bytes);
  if (hash == m_draftClipGiven) {
    return QJsonValue();
  }
  const QJsonDocument clip = QJsonDocument::fromJson(bytes);
  if (!clip.isObject()) {
    return QJsonValue();
  }
  m_draftClipGiven = hash;
  qDebug().noquote() << QStringLiteral("Drafting clip given%1: %2 entities")
                            .arg(fromSketch ? QStringLiteral(" from a sketch") : QString())
                            .arg(clip.object().value(QStringLiteral("entities")).toArray().size());
  return clip.object();
}

} // namespace mitcad::drawings
