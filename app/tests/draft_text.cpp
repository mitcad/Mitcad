// SPDX-License-Identifier: MIT
// Texts of 2D drafting (mitcad#4744): the in-place text editor takes Enter
// as a new line, gives its text on Ctrl+Enter and closes on Esc without
// giving it, shows a multiline text formatted and keeps its formatting
// (mitcad#5222), its toolbar's controls and formatting keys change what is
// selected (mitcad#5248) and its buttons stand 4 px apart (mitcad#6390); a
// tile's text run brings its style's font, slant, mirroring, bold and
// italic, a painted run asks the font resolver once per font and a shape
// font's run goes to the shape painter.
// Plain Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "drawings/DraftTextEditor.hpp"
#include "drawings/DraftTextToolbar.hpp"
#include "drawings/DraftingTiles.hpp"

#include <QAction>
#include <QColor>
#include <QComboBox>
#include <QCoreApplication>
#include <QFont>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeyEvent>
#include <QList>
#include <QMenu>
#include <QPainter>
#include <QPoint>
#include <QRect>
#include <QStringList>
#include <QTextBlock>
#include <QTextBlockFormat>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QToolButton>
#include <QTransform>
#include <QVariant>
#include <QWidget>

#include <cstdio>
#include <optional>
#include <utility>

namespace {

using mitcad::drawings::DraftingTiles;
using mitcad::drawings::DraftingViewKey;
using mitcad::drawings::DraftTextEditor;

void press(QWidget* widget, int key, Qt::KeyboardModifiers modifiers = Qt::NoModifier, const QString& text = {}) {
  QKeyEvent down(QEvent::KeyPress, key, modifiers, text);
  QCoreApplication::sendEvent(widget, &down);
}

// An editor's paragraphs from plain lines, a paragraph each, as the model
// gives them.
QJsonArray linesAsParagraphs(const QString& text) {
  QJsonArray out;
  for (const QString& line : text.split(QLatin1Char('\n'))) {
    QJsonArray spans;
    spans.append(QJsonObject{{QStringLiteral("text"), line}});
    out.append(QJsonObject{{QStringLiteral("spans"), spans}});
  }
  return out;
}

// The letters `from` up to `to` of the document selected.
void selectLetters(DraftTextEditor& editor, int from, int to) {
  QTextCursor cursor(editor.document());
  cursor.setPosition(from);
  cursor.setPosition(to, QTextCursor::KeepAnchor);
  editor.setTextCursor(cursor);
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

  // The formatting toolbar and keys (mitcad#5248), each on a selection.
  {
    QWidget view;
    view.resize(900, 400);
    DraftTextEditor editor;
    editor.setConverters(linesAsParagraphs, [](const QJsonArray&) { return QStringLiteral("codes"); });
    // A Color choice as the drawing panel's: an index color by its number.
    editor.setColors({[] {
                        auto* combo = new QComboBox;
                        combo->addItem(QStringLiteral("Red"), QStringLiteral("#ff0000"));
                        return combo;
                      },
                      [](QComboBox* combo, const QJsonValue& color, const QString&) {
                        combo->setCurrentIndex(color.isString() ? combo->findData(color.toString()) : -1);
                      },
                      [](const QString& key, QWidget*, const QJsonValue&) { return QJsonValue(key); }});
    editor.open(&view, QPoint(0, 0), QStringLiteral("one"), false);
    check(editor.toolbar() == nullptr, "no toolbar over a text of codes");
    editor.dismiss();

    const auto reopen = [&editor, &view](const QString& text) {
      editor.dismiss();
      editor.open(&view, QPoint(0, 0), text, true);
    };
    reopen(QStringLiteral("one two"));
    auto* bar = editor.toolbar();
    check(bar != nullptr && !bar->isHidden() && bar->parentWidget() == &view, "the toolbar comes with the text");
    if (bar == nullptr) {
      return failures;
    }
    check(bar->geometry().bottom() < editor.geometry().top() && view.rect().contains(bar->geometry()) &&
              view.rect().contains(editor.geometry()),
          "it stands above the text, both inside the view");
    const auto button = [bar](const char* name) { return bar->findChild<QToolButton*>(QString::fromLatin1(name)); };
    const auto field = [bar](const char* name) { return bar->findChild<QComboBox*>(QString::fromLatin1(name)); };
    const auto choose = [&button](const char* name, const QVariant& data) {
      for (QAction* action : button(name)->menu()->actions()) {
        if (action->data() == data) {
          action->trigger();
        }
      }
    };
    const auto pick = [&field](const char* name, const QVariant& data) {
      QComboBox* combo = field(name);
      const int index = combo->findData(data);
      combo->setCurrentIndex(index);
      emit combo->activated(index);
    };
    // A paragraph and the span with `text` in it.
    const auto paragraph = [&editor](int at) { return editor.paragraphs().at(at).toObject(); };
    const auto span = [&paragraph](const QString& text, int at = 0) {
      for (const QJsonValue& value : paragraph(at).value(QStringLiteral("spans")).toArray()) {
        if (value.toObject().value(QStringLiteral("text")).toString() == text) {
          return value.toObject();
        }
      }
      return QJsonObject();
    };
    const QString two = QStringLiteral("two");

    const QList<std::pair<const char*, QString>> toggles = {{"draftTextBold", QStringLiteral("bold")},
                                                            {"draftTextItalic", QStringLiteral("italic")},
                                                            {"draftTextUnderline", QStringLiteral("underline")},
                                                            {"draftTextOverline", QStringLiteral("overline")},
                                                            {"draftTextStrike", QStringLiteral("strike")}};
    for (const auto& [name, key] : toggles) {
      reopen(QStringLiteral("one two"));
      selectLetters(editor, 4, 7);
      check(!button(name)->isChecked(), "a format the letters do not have is off");
      button(name)->click();
      check(span(two).value(key).toBool() && !span(QStringLiteral("one ")).isEmpty() &&
                !span(QStringLiteral("one ")).contains(key),
            "a format turned on for the selected letters only");
      check(button(name)->isChecked() && editor.textCursor().selectedText() == two, "it shows on, the letters kept");
      selectLetters(editor, 0, 7);
      check(!button(name)->isChecked(), "letters that differ show it off");
      selectLetters(editor, 4, 7);
      button(name)->click();
      check(!span(QStringLiteral("one two")).isEmpty(), "and off again");
    }

    // The keys, which a command's shortcut does not get.
    const QList<std::pair<Qt::Key, QString>> keys = {{Qt::Key_B, QStringLiteral("bold")},
                                                     {Qt::Key_I, QStringLiteral("italic")},
                                                     {Qt::Key_U, QStringLiteral("underline")}};
    for (const auto& [key, format] : keys) {
      reopen(QStringLiteral("one two"));
      selectLetters(editor, 4, 7);
      QKeyEvent asked(QEvent::ShortcutOverride, key, Qt::ControlModifier);
      asked.ignore();
      QCoreApplication::sendEvent(&editor, &asked);
      check(asked.isAccepted(), "the text takes its formatting keys");
      press(&editor, key, Qt::ControlModifier);
      check(span(two).value(format).toBool(), "a key formats the selected letters");
    }
    // Without a selection: what is typed next.
    reopen(QStringLiteral("one"));
    selectLetters(editor, 3, 3);
    press(&editor, Qt::Key_B, Qt::ControlModifier);
    press(&editor, Qt::Key_X, Qt::NoModifier, QStringLiteral("x"));
    check(span(QStringLiteral("x")).value(QStringLiteral("bold")).toBool() && !span(QStringLiteral("one")).isEmpty(),
          "a key formats what is typed next");

    // Font, height and color.
    reopen(QStringLiteral("one two"));
    selectLetters(editor, 4, 7);
    field("draftTextFont")->addItem(QStringLiteral("Some Family"), QStringLiteral("Some Family"));
    pick("draftTextFont", QStringLiteral("Some Family"));
    pick("draftTextHeight", 1.5);
    pick("draftTextColor", QStringLiteral("#ff0000"));
    check(span(two).value(QStringLiteral("font")).toString() == QStringLiteral("Some Family") &&
              span(two).value(QStringLiteral("height")).toDouble() == 1.5 &&
              span(two).value(QStringLiteral("color")).toString() == QStringLiteral("#ff0000") &&
              !span(two).contains(QStringLiteral("rgb")),
          "the selected letters' font, height and color");
    check(field("draftTextHeight")->currentData().toDouble() == 1.5 &&
              field("draftTextColor")->currentData().toString() == QStringLiteral("#ff0000"),
          "the fields show them");
    selectLetters(editor, 0, 7);
    check(field("draftTextHeight")->currentIndex() < 0 && field("draftTextFont")->currentIndex() < 0,
          "letters that differ show none");
    pick("draftTextFont", QString());
    pick("draftTextHeight", 1.0);
    pick("draftTextColor", QStringLiteral("own"));
    check(!span(QStringLiteral("one two")).isEmpty() && span(QStringLiteral("one two")).size() == 1,
          "back to the text's own");

    // A stack of each kind, and plain letters again.
    const QList<std::pair<QString, QString>> stacks = {{QStringLiteral("1/2"), QStringLiteral("bar")},
                                                       {QStringLiteral("1#2"), QStringLiteral("diagonal")},
                                                       {QStringLiteral("1^2"), QStringLiteral("tolerance")}};
    for (const auto& [letters, kind] : stacks) {
      reopen(QStringLiteral("a ") + letters);
      selectLetters(editor, 2, 5);
      button("draftTextStack")->click();
      const QJsonObject stack = span(letters).value(QStringLiteral("stack")).toObject();
      check(stack.value(QStringLiteral("top")).toString() == QStringLiteral("1") &&
                stack.value(QStringLiteral("bottom")).toString() == QStringLiteral("2") &&
                stack.value(QStringLiteral("kind")).toString() == kind,
            "the selected letters stacked");
      // Bold on a part of a stack takes it whole.
      selectLetters(editor, 2, 3);
      press(&editor, Qt::Key_B, Qt::ControlModifier);
      check(span(letters).contains(QStringLiteral("stack")) && span(letters).value(QStringLiteral("bold")).toBool(),
            "a stack is formatted whole");
      selectLetters(editor, 5, 5);
      check(button("draftTextStack")->isChecked(), "the caret at a stack shows it");
      button("draftTextStack")->click();
      check(!span(letters).isEmpty() && !span(letters).contains(QStringLiteral("stack")), "plain letters again");
    }
    reopen(two);
    check(!button("draftTextStack")->isEnabled(), "letters without a separator make no stack");

    // Paragraphs: the selected ones only.
    const QString align = QStringLiteral("align");
    const QList<std::pair<const char*, QString>> aligns = {{"draftTextAlignLeft", QStringLiteral("left")},
                                                           {"draftTextAlignCenter", QStringLiteral("center")},
                                                           {"draftTextAlignRight", QStringLiteral("right")}};
    for (const auto& [name, to] : aligns) {
      reopen(QStringLiteral("one\ntwo\nthree"));
      selectLetters(editor, 1, 5);
      button(name)->click();
      check(paragraph(0).value(align).toString() == to && paragraph(1).value(align).toString() == to &&
                !paragraph(2).contains(align) && button(name)->isChecked(),
            "the selected paragraphs' alignment");
      button(name)->click();
      check(!paragraph(0).contains(align) && !button(name)->isChecked(), "the text's own alignment again");
    }
    selectLetters(editor, 0, 7);
    choose("draftTextLineSpacing", 1.5);
    const QJsonObject spacing = paragraph(1).value(QStringLiteral("spacing")).toObject();
    check(spacing.value(QStringLiteral("factor")).toDouble() == 1.5 &&
              spacing.value(QStringLiteral("style")).toString() == QStringLiteral("at_least") &&
              !paragraph(2).contains(QStringLiteral("spacing")),
          "the selected paragraphs' line spacing");
    choose("draftTextLineSpacing", 0.0);
    check(!paragraph(1).contains(QStringLiteral("spacing")), "the text's own line spacing again");

    // Lists.
    using List = DraftTextEditor::List;
    const auto lines = [&editor] { return editor.toPlainText(); };
    choose("draftTextList", static_cast<int>(List::Numbers));
    check(lines() == QStringLiteral("1.\tone\n2.\ttwo\nthree"), "the selected paragraphs numbered");
    check(paragraph(0).value(QStringLiteral("first")).toDouble() == -3.0 &&
              paragraph(0).value(QStringLiteral("left")).toDouble() == 3.0 &&
              paragraph(0).value(QStringLiteral("tabs")).toArray().size() == 1 && button("draftTextList")->isChecked(),
          "their numbers hang left of them");
    selectLetters(editor, static_cast<int>(lines().size()), static_cast<int>(lines().size()));
    choose("draftTextList", static_cast<int>(List::Numbers));
    check(lines().endsWith(QStringLiteral("\n3.\tthree")), "the numbers go on from the paragraph before");
    press(&editor, Qt::Key_Return);
    check(lines().endsWith(QStringLiteral("\n3.\tthree\n4.\t")), "Enter starts the next item");
    press(&editor, Qt::Key_Return);
    check(lines().endsWith(QStringLiteral("\n3.\tthree\n")) && !paragraph(3).contains(QStringLiteral("first")) &&
              !paragraph(3).contains(QStringLiteral("left")) && !paragraph(3).contains(QStringLiteral("tabs")),
          "Enter on an empty item ends the list");
    selectLetters(editor, 0, 12);
    choose("draftTextList", static_cast<int>(List::Letters));
    check(lines().startsWith(QStringLiteral("a)\tone\nb)\ttwo\n3.")), "letters in the numbers' place");
    selectLetters(editor, 0, 12);
    choose("draftTextList", static_cast<int>(List::Bullets));
    check(lines().startsWith(QStringLiteral("%1\tone\n%1\ttwo\n3.").arg(QChar(0x2022))), "bullets in their place");
    selectLetters(editor, 0, 10);
    choose("draftTextList", static_cast<int>(List::None));
    check(lines().startsWith(QStringLiteral("one\ntwo\n3.")) && !paragraph(0).contains(QStringLiteral("left")),
          "no list again");

    // A symbol where the caret is.
    reopen(QStringLiteral("90"));
    selectLetters(editor, 2, 2);
    choose("draftTextSymbol", QString(QChar(0x00B0)));
    check(lines() == QStringLiteral("90%1").arg(QChar(0x00B0)), "a sign inserted");

    // Given with its formats, the toolbar gone with the text.
    QStringList given;
    QObject::connect(&editor, &DraftTextEditor::committed, [&given](const QString& text) { given << text; });
    reopen(two);
    button("draftTextBold")->click();
    check(given.isEmpty() && editor.isOpen(), "a control leaves the text open");
    press(&editor, Qt::Key_Return, Qt::ControlModifier);
    check(given == QStringList{QStringLiteral("codes")} && bar->isHidden(), "formatting alone changes the codes");
  }

  // The toolbar's layout (mitcad#6390), in a view that is shown: the buttons
  // of a group stand 4 px apart, in one line and wrapped by the groups in a
  // view too narrow for it.
  {
    QWidget view;
    view.resize(900, 400);
    view.show();
    DraftTextEditor editor;
    editor.setConverters(linesAsParagraphs, [](const QJsonArray&) { return QStringLiteral("codes"); });
    const QList<QList<const char*>> groups = {
        {"draftTextBold", "draftTextItalic", "draftTextUnderline", "draftTextOverline", "draftTextStrike",
         "draftTextStack"},
        {"draftTextAlignLeft", "draftTextAlignCenter", "draftTextAlignRight", "draftTextList", "draftTextLineSpacing",
         "draftTextSymbol"}};
    // Opens a text and checks the toolbar's places; how far the paragraphs'
    // group stands below the letters' one.
    const auto drop = [&check, &view, &editor, &groups] {
      editor.dismiss();
      editor.open(&view, QPoint(0, 0), QStringLiteral("one"), true);
      QCoreApplication::sendPostedEvents();
      const auto* bar = editor.toolbar();
      if (bar == nullptr) {
        check(false, "the toolbar comes with the text");
        return 0;
      }
      check(bar->geometry().bottom() < editor.geometry().top() && view.rect().contains(bar->geometry()) &&
                view.rect().contains(editor.geometry()),
            "the toolbar stands above the text, both inside the view");
      QList<int> tops;
      for (const QList<const char*>& names : groups) {
        const QToolButton* before = nullptr;
        for (const char* name : names) {
          const auto* button = bar->findChild<QToolButton*>(QString::fromLatin1(name));
          if (button == nullptr) {
            check(false, "the toolbar has its buttons");
            return 0;
          }
          check(bar->rect().contains(QRect(button->mapTo(bar, QPoint(0, 0)), button->size())),
                "a button inside the toolbar");
          if (before == nullptr) {
            tops << button->mapTo(bar, QPoint(0, 0)).y();
          } else {
            const int gap = button->geometry().left() - before->geometry().right() - 1;
            if (gap != 4) {
              std::fprintf(stderr, "%s stands %d px after the button before it\n", name, gap);
            }
            check(gap == 4 && button->y() == before->y(), "two buttons of a group 4 px apart on one line");
          }
          before = button;
        }
      }
      return tops.at(1) - tops.at(0);
    };
    check(drop() == 0, "one line in a wide view");
    if (editor.toolbar() != nullptr) {
      view.resize(editor.toolbar()->width() - 1, 400);
      check(drop() > 0, "a group that does not fit goes to a line of its own");
    }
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
