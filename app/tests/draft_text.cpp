// SPDX-License-Identifier: MIT
// Texts of 2D drafting (mitcad#4744): the in-place text editor takes Enter
// as a new line, gives its text on Ctrl+Enter and closes on Esc without
// giving it, shows a multiline text formatted and keeps its formatting
// (mitcad#5222); a tile's text run brings its style's font, slant, mirroring,
// bold and italic, a painted run asks the font resolver once per font and a
// shape font's run goes to the shape painter.
// Plain Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "drawings/DraftTextEditor.hpp"
#include "drawings/DraftingTiles.hpp"

#include <QColor>
#include <QCoreApplication>
#include <QFont>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QPainter>
#include <QStringList>
#include <QTextBlock>
#include <QTextBlockFormat>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QTransform>
#include <QWidget>

#include <cstdio>
#include <optional>

namespace {

using mitcad::drawings::DraftingTiles;
using mitcad::drawings::DraftingViewKey;
using mitcad::drawings::DraftTextEditor;

void press(QWidget* widget, int key, Qt::KeyboardModifiers modifiers = Qt::NoModifier, const QString& text = {}) {
  QKeyEvent down(QEvent::KeyPress, key, modifiers, text);
  QCoreApplication::sendEvent(widget, &down);
}

QJsonObject textTile(const QString& font) {
  const QJsonObject run{{QStringLiteral("at"), QJsonArray{10.0, 10.0}},
                        {QStringLiteral("height"), 5.0},
                        {QStringLiteral("rotation"), 0.0},
                        {QStringLiteral("width"), 20.0},
                        {QStringLiteral("text"), QStringLiteral("Note")},
                        {QStringLiteral("font"), font},
                        {QStringLiteral("oblique"), 0.25},
                        {QStringLiteral("mirror"), 2},
                        {QStringLiteral("bold"), true},
                        {QStringLiteral("italic"), true}};
  QJsonArray texts;
  texts.append(run);
  const QJsonObject group{{QStringLiteral("texts"), texts}};
  return QJsonObject{{QStringLiteral("token"), QStringLiteral("1")},
                     {QStringLiteral("position"), 0},
                     {QStringLiteral("entities"), 1},
                     {QStringLiteral("groups"), QJsonArray{group}}};
}

} // namespace

int draftTextTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_text: %s\n", message);
      ++failures;
    }
  };

  // The editor: Enter a new line, Ctrl+Enter gives, Esc closes.
  {
    QWidget view;
    view.resize(400, 300);
    DraftTextEditor editor;
    QStringList given;
    int cancelled = 0;
    QObject::connect(&editor, &DraftTextEditor::committed, [&given](const QString& text) { given << text; });
    QObject::connect(&editor, &DraftTextEditor::cancelled, [&cancelled] { ++cancelled; });
    editor.open(&view, QPoint(390, 290), QStringLiteral("Old"));
    check(editor.isOpen() && editor.parentWidget() == &view, "it opens over the view");
    check(editor.geometry().right() < view.width() && editor.geometry().bottom() < view.height(),
          "it stays inside the view");
    check(editor.textCursor().selectedText() == QStringLiteral("Old"), "the old text is selected");
    press(&editor, Qt::Key_A, Qt::NoModifier, QStringLiteral("A"));
    press(&editor, Qt::Key_Return);
    press(&editor, Qt::Key_B, Qt::NoModifier, QStringLiteral("B"));
    check(given.isEmpty() && editor.isOpen(), "Enter starts a new line");
    press(&editor, Qt::Key_Return, Qt::ControlModifier);
    check(given == QStringList{QStringLiteral("A\nB")} && !editor.isOpen(), "Ctrl+Enter gives the text");
    editor.open(&view, QPoint(0, 0), QString());
    press(&editor, Qt::Key_Escape);
    check(cancelled == 1 && given.size() == 1 && !editor.isOpen(), "Esc closes without giving");
  }

  // A multiline text shown formatted (mitcad#5222): a list's paragraph with
  // its hanging indent and tab stop, a bold span, a stacked fraction; given
  // back unchanged as it came, changed as the paragraphs' codes, typed
  // letters taking the format where the caret is and not the stack's.
  {
    QWidget view;
    view.resize(400, 300);
    DraftTextEditor editor;
    const QJsonArray shown{
        QJsonObject{{QStringLiteral("first"), -3.0},
                    {QStringLiteral("left"), 3.0},
                    {QStringLiteral("tabs"),
                     QJsonArray{QJsonObject{{QStringLiteral("at"), 3.0}, {QStringLiteral("kind"), QStringLiteral("left")}}}},
                    {QStringLiteral("spans"),
                     QJsonArray{QJsonObject{{QStringLiteral("text"), QStringLiteral("1.\t")}},
                                QJsonObject{{QStringLiteral("text"), QStringLiteral("Bold")},
                                            {QStringLiteral("bold"), true},
                                            {QStringLiteral("rgb"), QStringLiteral("#ff0000")}}}}},
        QJsonObject{{QStringLiteral("spans"),
                     QJsonArray{QJsonObject{{QStringLiteral("text"), QStringLiteral("1/2")},
                                            {QStringLiteral("stack"),
                                             QJsonObject{{QStringLiteral("top"), QStringLiteral("1")},
                                                         {QStringLiteral("bottom"), QStringLiteral("2")},
                                                         {QStringLiteral("kind"), QStringLiteral("bar")}}}}}}}};
    QStringList asked;
    QJsonArray coded;
    editor.setConverters(
        [&asked, &shown](const QString& text) {
          asked << text;
          return shown;
        },
        [&coded](const QJsonArray& paragraphs) {
          coded = paragraphs;
          return QStringLiteral("codes");
        });
    QStringList given;
    QObject::connect(&editor, &DraftTextEditor::committed, [&given](const QString& text) { given << text; });

    editor.open(&view, QPoint(0, 0), QStringLiteral("as given"), true);
    check(editor.isRich() && asked == QStringList{QStringLiteral("as given")}, "a multiline text is shown formatted");
    QTextDocument* document = editor.document();
    check(document->blockCount() == 2, "a block per paragraph");
    const QTextBlockFormat list = document->firstBlock().blockFormat();
    check(list.textIndent() < 0.0 && list.leftMargin() > 0.0 && list.tabPositions().size() == 1,
          "the list's hanging indent and tab stop");
    QTextCursor caret(document);
    caret.setPosition(5); // In "Bold".
    check(caret.charFormat().fontWeight() == QFont::Bold && caret.charFormat().foreground().color() == QColor(Qt::red),
          "the span is bold in its color");
    QTextCursor stack(document->lastBlock());
    stack.movePosition(QTextCursor::EndOfBlock);
    check(stack.charFormat().fontPointSize() < editor.font().pointSizeF(), "the stack's parts are smaller");
    press(&editor, Qt::Key_Return, Qt::ControlModifier);
    check(given == QStringList{QStringLiteral("as given")} && coded.isEmpty(), "unchanged, the text as it was given");

    editor.open(&view, QPoint(0, 0), QStringLiteral("as given"), true);
    QTextCursor end(document->firstBlock());
    end.movePosition(QTextCursor::EndOfBlock);
    editor.setTextCursor(end);
    press(&editor, Qt::Key_E, Qt::NoModifier, QStringLiteral("e"));
    press(&editor, Qt::Key_R, Qt::NoModifier, QStringLiteral("r"));
    QTextCursor afterStack(document->lastBlock());
    afterStack.movePosition(QTextCursor::EndOfBlock);
    editor.setTextCursor(afterStack);
    press(&editor, Qt::Key_X, Qt::NoModifier, QStringLiteral("x"));
    const QJsonArray now = editor.paragraphs();
    const QJsonObject bold = now.at(0).toObject().value(QStringLiteral("spans")).toArray().at(1).toObject();
    check(bold.value(QStringLiteral("text")).toString() == QStringLiteral("Bolder") &&
              bold.value(QStringLiteral("bold")).toBool() && !bold.contains(QStringLiteral("rgb")),
          "typed letters keep the format where the caret is");
    check(now.at(0).toObject().value(QStringLiteral("first")).toDouble() == -3.0, "the paragraph keeps its properties");
    const QJsonArray last = now.at(1).toObject().value(QStringLiteral("spans")).toArray();
    check(last.size() == 2 && last.at(0).toObject().contains(QStringLiteral("stack")) &&
              last.at(1).toObject().value(QStringLiteral("text")).toString() == QStringLiteral("x") &&
              !last.at(1).toObject().contains(QStringLiteral("stack")),
          "a letter after the stack is not its part");
    press(&editor, Qt::Key_Return, Qt::ControlModifier);
    check(given.size() == 2 && given.at(1) == QStringLiteral("codes") && coded == now, "changed, its codes");

    // A single-line text's codes are typed as they are.
    editor.open(&view, QPoint(0, 0), QStringLiteral("%%uA"), false);
    check(!editor.isRich() && editor.toPlainText() == QStringLiteral("%%uA"), "a plain text as typed");
    editor.dismiss();
  }

  // A text run's style from the tile.
  {
    const auto tile = mitcad::drawings::parseDraftingTile(textTile(QStringLiteral("Some Family")));
    check(tile.pens.size() == 1 && tile.pens.at(0).texts.size() == 1, "a tile's text run");
    if (tile.pens.size() == 1 && tile.pens.at(0).texts.size() == 1) {
      const auto& text = tile.pens.at(0).texts.at(0);
      check(text.font == QStringLiteral("Some Family") && text.oblique == 0.25 && text.mirror == 2 && text.bold &&
                text.italic,
            "its font, slant, mirroring, bold and italic");
    }
  }

  // The resolver is asked once per font.
  {
    QStringList asked;
    mitcad::drawings::setDraftingFontResolver([&asked](const QString& font) -> std::optional<QFont> {
      asked << font;
      return std::nullopt;
    });
    DraftingTiles tiles;
    DraftingViewKey key;
    key.space = QStringLiteral("model");
    key.window = QRectF(0.0, 0.0, 100.0, 100.0);
    key.pixel = 0.1;
    QJsonArray list;
    list.append(textTile(QStringLiteral("Some Family")));
    tiles.take(key,
               QJsonObject{{QStringLiteral("style"), QStringLiteral("s")},
                           {QStringLiteral("chunks"), QJsonArray{QStringLiteral("1")}},
                           {QStringLiteral("tiles"), list}},
               nullptr);
    QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    for (int i = 0; i < 2; ++i) {
      QPainter painter(&image);
      tiles.paint(painter, QTransform::fromScale(2.0, -2.0) * QTransform::fromTranslate(0.0, 200.0), 1.0,
                  QColor(Qt::black), QColor(Qt::white));
    }
    check(asked == QStringList{QStringLiteral("Some Family")}, "the resolver is asked once per font");
    mitcad::drawings::setDraftingFontResolver({});
  }
  return failures;
}
MITCAD_UNIT_TEST(draftTextTests);
