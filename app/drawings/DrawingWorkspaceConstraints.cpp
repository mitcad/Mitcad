// SPDX-License-Identifier: MIT
// The constraints of 2D drafting on the canvas (mitcad#4753, app/COMMANDS.md
// "2D drafting: constraints", docs/ui-conventions.md "Drafting
// constraints"): the geometric constraints' symbols, the dynamic
// dimensional constraints and the fully constrained and conflicting ones,
// as the model's drafting_view gives them (DraftConstraintMarks.hpp), drawn
// on the Model tab (DraftingCanvas) and over a sheet's paper space at a
// fixed size on the screen, never plotted. A click on a symbol or a value
// picks its constraint, Delete deletes it (drafting_delete_constraints),
// Esc lets it go; a double-click on a value edits its expression in place
// (drafting_edit_constraint), as a sketch's driving dimension is. When
// groups of the constraints shown stop holding (an edit or a parameter
// change they cannot follow), the status line says so. Logs (for the UI
// tests): "Drafting sheet constraints: <what is drawn>" and "Drafting sheet
// constraint symbol <kind> at <x>,<y>" / "... value <name> at <x>,<y>" (in
// the window) on a sheet as DraftingCanvas logs them on the Model tab,
// "Drafting constraint picked: <kind> <handle>" and "Drafting constraints
// unmet: <n> in the <space>".
#include "DrawingWorkspace.hpp"

#include <functional>
#include <optional>
#include <utility>

#include <QDebug>
#include <QEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QStringList>

#include "../framework/Diagnostics.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {
namespace {

// The sheet's presses, moves, double-clicks and keys on the constraints'
// marks of its paper space: each callback says whether it took the event
// (the sheet then gets neither it nor the release that follows).
class SheetMarkHook : public QObject {
public:
  SheetMarkHook(QWidget* sheet, std::function<bool(QPointF)> press, std::function<void(QPointF)> move,
                std::function<bool(QPointF)> doubleClick, std::function<bool(int)> key)
      : QObject(sheet), sheet_(sheet), press_(std::move(press)), move_(std::move(move)),
        doubleClick_(std::move(doubleClick)), key_(std::move(key)) {
    sheet->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched != sheet_) {
      return QObject::eventFilter(watched, event);
    }
    switch (event->type()) {
    case QEvent::MouseMove:
      move_(static_cast<QMouseEvent*>(event)->position());
      break;
    case QEvent::MouseButtonPress: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (mouse->button() == Qt::LeftButton && press_(mouse->position())) {
        swallowRelease_ = true;
        return true;
      }
      break;
    }
    case QEvent::MouseButtonDblClick: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (mouse->button() == Qt::LeftButton && doubleClick_(mouse->position())) {
        swallowRelease_ = true;
        return true;
      }
      break;
    }
    case QEvent::MouseButtonRelease:
      if (swallowRelease_ && static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton) {
        swallowRelease_ = false;
        return true;
      }
      break;
    case QEvent::KeyPress: {
      const auto* key = static_cast<QKeyEvent*>(event);
      if ((key->modifiers() == Qt::NoModifier || key->modifiers() == Qt::KeypadModifier) && key_(key->key())) {
        return true;
      }
      break;
    }
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QWidget* sheet_;
  std::function<bool(QPointF)> press_;
  std::function<void(QPointF)> move_;
  std::function<bool(QPointF)> doubleClick_;
  std::function<bool(int)> key_;
  bool swallowRelease_ = false;
};

} // namespace

void DrawingWorkspace::setUpDraftConstraints() {
  if (m_draftCanvas != nullptr) {
    connect(m_draftCanvas, &DraftingCanvas::constraintDeleteRequested, this,
            [this](const QString& constraint) { deleteDraftConstraint(constraint, false); });
    connect(m_draftCanvas, &DraftingCanvas::constraintEditRequested, this,
            [this](const QString& constraint, const QString& expression) {
              editDraftConstraint(constraint, expression, false);
            });
    // After the paint that asked: the status line is not set while the
    // canvas paints.
    connect(
        m_draftCanvas, &DraftingCanvas::constraintsUnmet, this,
        [this](int unmet) { draftConstraintsUnmet(unmet, false); }, Qt::QueuedConnection);
  }
  if (m_sheetView == nullptr) {
    return;
  }
  new SheetMarkHook(
      m_sheetView,
      [this](QPointF at) {
        // A point asked for is the snap's (mitcad#4738).
        if (m_modelShown || draftAsksPoint()) {
          return false;
        }
        const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_sheetMarkHits, at);
        if (!hit) {
          // Elsewhere the pick goes, and the sheet has the press.
          if (!m_sheetMarkPicked.isEmpty()) {
            m_sheetMarkPicked.clear();
            m_sheetView->update();
          }
          return false;
        }
        m_sheetMarkPicked = hit->constraint;
        qDebug().noquote() << QStringLiteral("Drafting constraint picked: %1 %2").arg(hit->kind, hit->constraint);
        m_sheetView->setFocus(Qt::MouseFocusReason);
        m_sheetView->update();
        return true;
      },
      [this](QPointF at) {
        if (m_modelShown) {
          return;
        }
        const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_sheetMarkHits, at);
        const QString hovered = hit ? hit->constraint : QString();
        if (hovered != m_sheetMarkHovered) {
          m_sheetMarkHovered = hovered;
          m_sheetView->update();
        }
      },
      [this](QPointF at) {
        if (m_modelShown) {
          return false;
        }
        const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_sheetMarkHits, at);
        if (!hit || !hit->dynamic) {
          return false;
        }
        const QString constraint = hit->constraint;
        DraftingCanvas::openConstraintEditor(m_sheetView, *hit, [this, constraint](const QString& expression) {
          m_sheetView->setFocus(Qt::OtherFocusReason);
          editDraftConstraint(constraint, expression, true);
        });
        return true;
      },
      [this](int key) {
        if (m_modelShown || m_sheetMarkPicked.isEmpty()) {
          return false;
        }
        if (key == Qt::Key_Delete || key == Qt::Key_Backspace) {
          const QString constraint = m_sheetMarkPicked;
          m_sheetMarkPicked.clear();
          deleteDraftConstraint(constraint, true);
          return true;
        }
        if (key == Qt::Key_Escape) {
          m_sheetMarkPicked.clear();
          m_sheetView->update();
          return true;
        }
        return false;
      });
}

void DrawingWorkspace::deleteDraftConstraint(const QString& constraint, bool onSheet) {
  if (!isOpen()) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_delete_constraints")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("constraints"), QJsonArray{constraint}}};
  if (onSheet) {
    command.insert(QStringLiteral("sheet"), m_sheet);
  }
  runDraftCommand(command);
}

void DrawingWorkspace::editDraftConstraint(const QString& constraint, const QString& expression, bool onSheet) {
  if (!isOpen()) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_constraint")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("constraint"), constraint},
                      {QStringLiteral("expression"), expression}};
  if (onSheet) {
    command.insert(QStringLiteral("sheet"), m_sheet);
  }
  runDraftCommand(command);
}

void DrawingWorkspace::draftConstraintsUnmet(int unmet, bool onSheet) {
  int& last = onSheet ? m_unmetSheet : m_unmetModel;
  if (unmet > last) {
    // Said once as it happens, not again while it stays so.
    qDebug().noquote() << QStringLiteral("Drafting constraints unmet: %1 in the %2")
                              .arg(unmet)
                              .arg(onSheet ? QStringLiteral("paper space") : QStringLiteral("model space"));
    setStatus(unmet == 1 ? tr("A group of constraints does not hold: its constraints are marked as conflicting.")
                         : tr("%1 groups of constraints do not hold: their constraints are marked as conflicting.")
                               .arg(unmet),
              true);
  }
  last = unmet;
}

void DrawingWorkspace::paintSheetConstraintMarks(QPainter& painter,
                                                 const std::function<QPointF(const QPointF&)>& toWidget) const {
  if (m_modelShown) {
    return;
  }
  // The look of the paper drawn: light on the white paper in either theme,
  // dark on a dark paper chosen in Preferences (mitcad#5227).
  const DraftConstraintPlaced placed =
      placeDraftConstraintMarks(&painter, m_sheetMarks, toWidget, QRectF(m_sheetView->rect()),
                                DraftingCanvas::constraintLook(draftBackgroundDark(true)), m_sheetMarkPicked,
                                m_sheetMarkHovered, nullptr);
  m_sheetMarkHits = placed.hits;
  if (!m_sheetMarks.present) {
    m_loggedSheetMarks.clear();
    m_loggedSheetMarkPlaces.clear();
    return;
  }
  if (placed.text != m_loggedSheetMarks) {
    m_loggedSheetMarks = placed.text;
    qDebug().noquote() << QStringLiteral("Drafting sheet constraints: %1").arg(placed.text);
  }
  if (!uiPlacesLogged()) {
    return;
  }
  // Each mark's place in the window, for the UI tests' clicks.
  QStringList places;
  for (const DraftConstraintHit& hit : placed.hits) {
    const QPoint at = m_sheetView->mapTo(m_sheetView->window(), hit.box.center().toPoint());
    places << (hit.dynamic ? QStringLiteral("Drafting sheet constraint value %1 at %2,%3").arg(hit.name)
                           : QStringLiteral("Drafting sheet constraint symbol %1 at %2,%3").arg(hit.kind))
                  .arg(at.x())
                  .arg(at.y());
  }
  const QString joined = places.join(QLatin1Char('\n'));
  if (joined != m_loggedSheetMarkPlaces) {
    m_loggedSheetMarkPlaces = joined;
    for (const QString& line : std::as_const(places)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad::drawings
