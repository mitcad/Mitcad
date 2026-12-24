// SPDX-License-Identifier: MIT
// DrawingWorkspace's texts of 2D drafting (mitcad#4744, app/COMMANDS.md
// "2D drafting: texts, multileaders and tables"): the in-place text editor
// where a drafting command asks for a multi-line text, and Edit Text
// started by a double-click on a drafting text, multileader or table.
#include "DrawingWorkspace.hpp"

#include <functional>
#include <utility>

#include <QDebug>
#include <QEvent>
#include <QJsonArray>
#include <QJsonValue>
#include <QMouseEvent>
#include <QStringList>

#include "DraftChoices.hpp"
#include "DraftCommandLine.hpp"
#include "DraftFonts.hpp"
#include "DraftTextEditor.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {
namespace {

// The commands whose text the in-place editor takes: multi-line texts and
// Edit Text's new text. Text (single-line) and a table's cells are typed
// on the command line.
bool editorTakes(const QString& command) {
  return command == QLatin1String("mtext") || command == QLatin1String("mleader") ||
         command == QLatin1String("leader") || command == QLatin1String("text_edit");
}

// The drafting entities Edit Text edits.
bool editable(const QString& type) {
  return type == QLatin1String("TEXT") || type == QLatin1String("MTEXT") || type == QLatin1String("MULTILEADER") ||
         type == QLatin1String("ACAD_TABLE");
}

// A view's left presses (where the editor opens) and its double-clicks
// (Edit Text on the text under them; the view's own when there is none).
class DraftTextHook : public QObject {
public:
  DraftTextHook(QWidget* view, std::function<void(QPoint)> pressed, std::function<bool(QPoint)> doubleClicked)
      : QObject(view), view_(view), pressed_(std::move(pressed)), doubleClicked_(std::move(doubleClicked)) {
    view->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == view_ &&
        (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonDblClick)) {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (mouse->button() == Qt::LeftButton) {
        const QPoint at = mouse->position().toPoint();
        pressed_(at);
        if (event->type() == QEvent::MouseButtonDblClick && doubleClicked_(at)) {
          return true;
        }
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QWidget* view_;
  std::function<void(QPoint)> pressed_;
  std::function<bool(QPoint)> doubleClicked_;
};

} // namespace

void DrawingWorkspace::setUpDraftText() {
  installDraftingFonts();
  m_draftTextEditor = new DraftTextEditor(m_sheetView);
  // A multiline text shown formatted: its codes as paragraphs and back
  // (mitcad#5222).
  m_draftTextEditor->setConverters(
      [this](const QString& text) {
        const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_mtext_format")},
                                {QStringLiteral("text"), text}};
        return draftingQuery(query).value(QStringLiteral("paragraphs")).toArray();
      },
      [this](const QJsonArray& paragraphs) {
        const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_mtext_codes")},
                                {QStringLiteral("paragraphs"), paragraphs}};
        return draftingQuery(query).value(QStringLiteral("text")).toString();
      });
  // The formatting toolbar's Color is the drawing panel's (mitcad#5248).
  m_draftTextEditor->setColors({[] { return colorChoice(QJsonValue(), QString(), true); }, showColor, chosenColor});
  connect(m_draftLine, &DraftCommandLine::responded, this,
          [this](const QJsonObject& response) { draftTextAsked(response); });
  connect(m_draftTextEditor, &DraftTextEditor::committed, this, [this](const QString& text) { giveDraftText(text); });
  connect(m_draftTextEditor, &DraftTextEditor::cancelled, this, [this] {
    if (!m_draftLine->runningCommand().isEmpty()) {
      m_draftLine->cancel();
    }
  });
  const auto pressed = [this](QPoint at) { m_draftTextAt = at; };
  new DraftTextHook(m_sheetView, pressed, [this](QPoint at) {
    return editDraftTextAt(m_sheetView->toSheet(QPointF(at)), 1.0 / m_sheetView->pixelsPerMillimetre(), true);
  });
  if (m_draftCanvas != nullptr) {
    new DraftTextHook(m_draftCanvas, pressed, [this](QPoint at) {
      const double scale = m_draftCanvas->pixelsPerUnit();
      return editDraftTextAt(m_draftCanvas->toSpace(QPointF(at)), scale > 0.0 ? 1.0 / scale : 1.0, false);
    });
  }
}

void DrawingWorkspace::draftTextAsked(const QJsonObject& response) {
  const QString command = response.value(QStringLiteral("command")).toString();
  const QJsonObject prompt = response.value(QStringLiteral("prompt")).toObject();
  const bool asks = editorTakes(command) && prompt.value(QStringLiteral("ask")).toString() == QLatin1String("text");
  if (!asks) {
    m_draftTextEditor->dismiss();
    return;
  }
  if (m_draftTextEditor->isOpen() || m_givingDraftText) {
    return;
  }
  QWidget* view = m_modelShown && m_draftCanvas != nullptr ? static_cast<QWidget*>(m_draftCanvas)
                                                            : static_cast<QWidget*>(m_sheetView);
  m_draftTextEditor->open(view, m_draftTextAt, prompt.value(QStringLiteral("default")).toString(),
                          prompt.value(QStringLiteral("rich")).toBool());
}

void DrawingWorkspace::giveDraftText(const QString& text) {
  if (m_draftLine->runningCommand().isEmpty()) {
    return;
  }
  m_givingDraftText = true;
  m_draftLine->giveText(text);
  // Multiline Text takes paragraphs until an empty one: the editor's text
  // is all of them.
  if (m_draftLine->runningCommand() == QLatin1String("mtext") && m_draftLine->ask() == QLatin1String("text")) {
    m_draftLine->giveText(QString());
  }
  m_givingDraftText = false;
  // A refusal asks again: the editor opens again with the text.
  if (!m_draftLine->message().isEmpty() && editorTakes(m_draftLine->runningCommand()) &&
      m_draftLine->ask() == QLatin1String("text")) {
    QWidget* view = m_modelShown && m_draftCanvas != nullptr ? static_cast<QWidget*>(m_draftCanvas)
                                                              : static_cast<QWidget*>(m_sheetView);
    m_draftTextEditor->open(view, m_draftTextAt, text, m_draftTextEditor->isRich());
  }
}

bool DrawingWorkspace::editDraftTextAt(QPointF at, double pixel, bool onSheet) {
  if (!isOpen() || !m_draftLine->runningCommand().isEmpty() || onSheet == m_modelShown) {
    return false;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("tolerance"), 5.0 * pixel}};
  if (onSheet) {
    query.insert(QStringLiteral("sheet"), m_sheet);
  }
  const QJsonObject picked = draftingQuery(query).value(QStringLiteral("entity")).toObject();
  const QString handle = picked.value(QStringLiteral("handle")).toString();
  const QString type = picked.value(QStringLiteral("type")).toString();
  if (handle.isEmpty() || !editable(type)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drafting text double-clicked: %1").arg(type);
  m_draftLine->giveText(QStringLiteral("text_edit"));
  m_draftLine->giveSelection({handle});
  if (type == QLatin1String("ACAD_TABLE")) {
    m_draftLine->givePoint(at);
  }
  return true;
}

} // namespace mitcad::drawings
