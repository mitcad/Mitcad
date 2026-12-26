// SPDX-License-Identifier: MIT
// The keyboard over the Model tab's drawing area (mitcad#6765): Shift, Caps
// Lock or Ctrl pressed alone in a field open over it (the in-place text
// editor, a constraint's expression) is of no use to the field and goes up
// to the drawing area, which must leave the keyboard with the field; the
// capitals typed next show there, not in the command line's field. A key
// pressed over the drawing area itself still goes on to the command line.
// Plain Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "drawings/DraftConstraintMarks.hpp"
#include "drawings/DraftTextEditor.hpp"
#include "drawings/DraftingCanvas.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeyEvent>
#include <QLineEdit>
#include <QPoint>
#include <QPointer>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QWidget>

#include <cstdio>

namespace {

using mitcad::drawings::DraftConstraintHit;
using mitcad::drawings::DraftingCanvas;
using mitcad::drawings::DraftTextEditor;

// A key as the platforms give it: to the widget of the window that has the
// keyboard, then up through its parents while none takes it.
void press(const QWidget& window, int key, Qt::KeyboardModifiers modifiers = Qt::NoModifier,
           const QString& text = {}) {
  if (QWidget* receiver = window.focusWidget()) {
    QKeyEvent down(QEvent::KeyPress, key, modifiers, text);
    QCoreApplication::sendEvent(receiver, &down);
  }
}

// "AB": A with Shift held, B with Caps Lock on (no modifier in its event).
void typeCapitals(const QWidget& window) {
  press(window, Qt::Key_Shift, Qt::ShiftModifier);
  press(window, Qt::Key_A, Qt::ShiftModifier, QStringLiteral("A"));
  press(window, Qt::Key_CapsLock);
  press(window, Qt::Key_B, Qt::NoModifier, QStringLiteral("B"));
}

} // namespace

int draftFieldKeysTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_field_keys: %s\n", message);
      ++failures;
    }
  };

  QWidget window;
  window.resize(600, 440);
  DraftingCanvas canvas(&window);
  canvas.setAsk([](const QJsonObject&) { return QJsonObject(); });
  canvas.setGeometry(0, 0, 600, 400);
  QLineEdit line(&window);
  line.setGeometry(0, 400, 600, 40);
  canvas.setKeyTarget(&line);
  window.show();

  // The in-place editor, a text shown plain and one shown formatted.
  DraftTextEditor editor;
  editor.setConverters(
      [](const QString& text) {
        QJsonArray spans;
        spans.append(QJsonObject{{QStringLiteral("text"), text}});
        QJsonArray paragraphs;
        paragraphs.append(QJsonObject{{QStringLiteral("spans"), spans}});
        return paragraphs;
      },
      [](const QJsonArray& paragraphs) {
        QString text;
        const QJsonArray spans = paragraphs.at(0).toObject().value(QStringLiteral("spans")).toArray();
        for (const QJsonValue& span : spans) {
          text += span.toObject().value(QStringLiteral("text")).toString();
        }
        return text;
      });
  QStringList given;
  QObject::connect(&editor, &DraftTextEditor::committed, [&given](const QString& text) { given << text; });
  for (const bool rich : {false, true}) {
    given.clear();
    editor.open(&canvas, QPoint(20, 200), QString(), rich);
    check(editor.isRich() == rich && window.focusWidget() == &editor, "the editor opens with the keyboard");
    typeCapitals(window);
    check(window.focusWidget() == &editor, "Shift and Caps Lock alone leave the keyboard in the editor");
    check(editor.toPlainText() == QStringLiteral("AB"), "the capitals show in the editor as they are typed");
    check(line.text().isEmpty(), "and not in the command line's field");
    press(window, Qt::Key_Control, Qt::ControlModifier);
    press(window, Qt::Key_Return, Qt::ControlModifier);
    check(given == QStringList{QStringLiteral("AB")} && !editor.isOpen(), "Ctrl+Enter gives the text");
  }

  // A constraint's expression, which closes when the keyboard leaves it.
  {
    DraftConstraintHit hit;
    hit.name = QStringLiteral("d1");
    hit.expression = QStringLiteral("80");
    hit.box = QRectF(100.0, 100.0, 60.0, 20.0);
    const QPointer<QLineEdit> value = DraftingCanvas::openConstraintEditor(&canvas, hit, {});
    typeCapitals(window);
    check(!value.isNull() && value->isVisible() && window.focusWidget() == value.data() &&
              value->text() == QStringLiteral("AB"),
          "a constraint's expression keeps the keyboard and shows the capitals");
    check(line.text().isEmpty(), "none of them in the command line's field");
    if (!value.isNull()) {
      value->close();
    }
  }

  // Over the drawing area itself: on to the command line, as before.
  canvas.setFocus(Qt::OtherFocusReason);
  check(window.focusWidget() == &canvas, "the drawing area takes the keyboard");
  typeCapitals(window);
  check(window.focusWidget() == &line && line.text() == QStringLiteral("AB"),
        "what is typed over the drawing goes to the command line's field");
  return failures;
}
MITCAD_UNIT_TEST(draftFieldKeysTests);
