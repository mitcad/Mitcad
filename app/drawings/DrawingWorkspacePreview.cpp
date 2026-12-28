// SPDX-License-Identifier: MIT
// Live previews of the 2D drafting commands (mitcad#5542, DraftPreview.hpp,
// app/COMMANDS.md "2D drafting: live previews"): one previewer on the
// sheet's paper space and one on the Model tab's model space, as the snaps
// have one each. A step that takes a point (or a distance or an angle from
// its base) follows the snapped pointer, each snap answer handing it on; a
// step that takes one entity (Trim's object, a dimension's line) follows
// the pointer over the drawing area, the entity a click there would pick
// asked for as the click asks for it (DrawingWorkspace::draftPoint).
#include "DrawingWorkspace.hpp"

#include <exception>
#include <functional>
#include <optional>

#include <QColor>
#include <QDebug>
#include <QJsonArray>
#include <QPainter>
#include <QRectF>
#include <QStringList>

#include "../browser/DocumentHost.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/SelectionLook.hpp"
#include "DraftCommandLine.hpp"
#include "DraftPreview.hpp"
#include "DraftSnap.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::setUpDraftPreviews() {
  const auto make = [this](bool onSheet) {
    auto* previewer = new DraftPreviewer(this);
    previewer->setQuery(
        [this, onSheet](const QPointF& at, double pixel) { return draftPreviewQuery(at, pixel, onSheet); });
    // Only on the area the command runs in: the sheet's paper space while a
    // sheet is shown, the model space while the Model tab shows it.
    previewer->setActive([this, onSheet] { return isOpen() && m_modelShown != onSheet; });
    previewer->setBackground([this, onSheet] {
      if (onSheet) {
        return m_sheetView != nullptr ? m_sheetView->paperColor() : QColor(Qt::white);
      }
      return m_draftCanvas != nullptr ? m_draftCanvas->backgroundShown() : QColor(Qt::white);
    });
    previewer->setView(onSheet ? static_cast<QWidget*>(m_sheetView) : static_cast<QWidget*>(m_draftCanvas));
    // The object a click would pick in the hover's color (mitcad#5562).
    previewer->setPickColor([] { return hoverColor(); });
    // Each answer of the command line is a new step, told before the snap
    // is asked again for it (setUpDraftSnaps connects after this).
    connect(m_draftLine, &DraftCommandLine::responded, previewer,
            [previewer](const QJsonObject& response) { previewer->takeResponse(response); });
    return previewer;
  };
  m_draftPreviewer = make(true);
  m_canvasPreviewer = make(false);
  // An entity step follows the Model tab's pointer as it moves.
  if (m_draftCanvas != nullptr) {
    connect(m_draftCanvas, &DraftingCanvas::pointerMoved, this,
            [this](QPointF at) { draftPreviewPointer(at, false); });
    connect(m_draftCanvas, &DraftingCanvas::pointerLeft, this,
            [this] { draftPreviewPointer(std::nullopt, false); });
  }
}

void DrawingWorkspace::followDraftSnap(DraftSnapper* snapper, bool onSheet) {
  DraftPreviewer* previewer = onSheet ? m_draftPreviewer : m_canvasPreviewer;
  if (previewer == nullptr) {
    return;
  }
  // Where a click would land, after each snap answer, while a point (or a
  // distance or an angle from the base) is asked; the snap cleared, the
  // preview goes with it.
  snapper->setSnapped([this, previewer, onSheet](std::optional<QPointF> at, double pixel) {
    // Plot to Sheet's and Model Space View's previews (mitcad#5584) follow
    // the same point.
    if (m_plot.active) {
      plotPointer(at, onSheet);
      return;
    }
    // Linked Leader's and the others' (mitcad#5816), on the sheet; the
    // Model tab's snap, cleared at each step, says nothing of them.
    if (m_link.tool != LinkTool::None) {
      if (onSheet) {
        linkPointer(at);
      }
      return;
    }
    if (!at) {
      if (m_draftLine->ask() != QLatin1String("entity")) {
        previewer->pointAt(std::nullopt, pixel, false);
      }
      return;
    }
    if (draftAsksPoint()) {
      previewer->pointAt(at, pixel, true);
    }
  });
}

void DrawingWorkspace::draftPreviewPointer(std::optional<QPointF> at, bool onSheet) {
  DraftPreviewer* previewer = onSheet ? m_draftPreviewer : m_canvasPreviewer;
  if (previewer == nullptr || m_draftLine == nullptr || m_modelShown == onSheet) {
    return;
  }
  // Only an entity step: a point's preview follows the snap.
  if (m_draftLine->runningCommand().isEmpty() || m_draftLine->ask() != QLatin1String("entity")) {
    return;
  }
  double pixel = 1.0;
  if (onSheet && m_sheetView != nullptr && m_sheetView->pixelsPerMillimetre() > 0.0) {
    pixel = 1.0 / m_sheetView->pixelsPerMillimetre();
  } else if (!onSheet && m_draftCanvas != nullptr && m_draftCanvas->pixelsPerUnit() > 0.0) {
    pixel = 1.0 / m_draftCanvas->pixelsPerUnit();
  }
  previewer->pointAt(at, pixel, false);
}

QJsonObject DrawingWorkspace::draftPreviewQuery(const QPointF& at, double pixel, bool onSheet) {
  // The app's own commands (mitcad#5584) draw their own previews.
  if (!isOpen() || m_draftLine == nullptr || m_draftLine->runningCommand().isEmpty() || m_plot.active) {
    return {};
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_preview")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  // Drawn as the area draws: the window it shows and as much again round
  // it (what lies outside is counted, not drawn), at its pixel.
  QRectF shown;
  double drawn = 0.0;
  int height = 0;
  if (onSheet) {
    query.insert(QStringLiteral("sheet"), m_sheet);
    if (m_sheetView != nullptr && m_sheetView->pixelsPerMillimetre() > 0.0) {
      shown = QRectF(m_sheetView->toSheet(QPointF(0.0, 0.0)),
                     m_sheetView->toSheet(QPointF(m_sheetView->width(), m_sheetView->height())))
                  .normalized();
      drawn = 1.0 / m_sheetView->pixelsPerMillimetre();
      height = m_sheetView->height();
    }
  } else if (m_draftCanvas != nullptr && m_draftCanvas->pixelsPerUnit() > 0.0) {
    shown = m_draftCanvas->shownWindow();
    drawn = 1.0 / m_draftCanvas->pixelsPerUnit();
    height = m_draftCanvas->height();
  }
  if (!(drawn > 0.0) || shown.isEmpty()) {
    return {};
  }
  const QRectF window = shown.adjusted(-shown.width(), -shown.height(), shown.width(), shown.height());
  query.insert(QStringLiteral("window"), QJsonArray{QJsonArray{window.left(), window.top()},
                                                    QJsonArray{window.right(), window.bottom()}});
  query.insert(QStringLiteral("pixel"), drawn);
  query.insert(QStringLiteral("view_height"), drawn * height);
  if (m_draftLine->ask() == QLatin1String("point")) {
    // A point step that takes an object too (mitcad#5562): the object the
    // snap says a click here takes, unless Shift is held.
    const DraftSnapper* snapper = onSheet ? m_draftSnapper : m_canvasSnapper;
    const QString object = snapper != nullptr ? snapper->object() : QString();
    if (!object.isEmpty()) {
      query.insert(QStringLiteral("handle"), object);
    }
  } else if (m_draftLine->ask() == QLatin1String("entity")) {
    // The entity a click here would pick (as draftPoint asks): nothing
    // under the pointer, nothing to preview.
    QJsonObject pick{{QStringLiteral("query"), QStringLiteral("drafting_pick")},
                     {QStringLiteral("drawing"), m_drawing},
                     {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                     {QStringLiteral("tolerance"), 5.0 * pixel}};
    if (onSheet) {
      pick.insert(QStringLiteral("sheet"), m_sheet);
    }
    const QStringList types = m_draftLine->pickTypes();
    if (!types.isEmpty()) {
      pick.insert(QStringLiteral("types"), QJsonArray::fromStringList(types));
    }
    const QString handle =
        draftingQuery(pick).value(QStringLiteral("entity")).toObject().value(QStringLiteral("handle")).toString();
    if (handle.isEmpty()) {
      return {};
    }
    query.insert(QStringLiteral("handle"), handle);
  }
  try {
    return readModel().queryObject(query);
  } catch (const std::exception& e) {
    // An older model without the query, or a drawing gone: no preview,
    // the command goes on.
    qDebug().noquote() << QStringLiteral("Drafting preview not asked: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
    return {};
  }
}

void DrawingWorkspace::paintDraftPreview(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                                         bool onSheet) const {
  const DraftPreviewer* previewer = onSheet ? m_draftPreviewer : m_canvasPreviewer;
  if (previewer != nullptr) {
    previewer->paint(painter, toWidget);
  }
}

} // namespace mitcad::drawings
