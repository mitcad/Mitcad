// SPDX-License-Identifier: MIT
// The in-place text editor of 2D drafting (mitcad#4744, docs/ui-conventions.md
// "Drafting texts"): a frameless multi-line field over the drawing area at
// the text it writes or edits, opened when a drafting command asks for a
// multiline text, a multileader's or a leader's text, or Edit Text's new
// text (also by a double-click on a text). Enter starts a new line;
// Ctrl+Enter (Cmd+Return on macOS) or a click elsewhere gives the text to
// the command; Esc closes it without giving it, ending the command.
//
// A multiline text's (the command's prompt says `rich`, mitcad#5222) is
// shown as it is drawn, not as its codes: its paragraphs with their
// alignment, indents, tab stops and spacing, its spans in their fonts,
// heights, colors and lines, its stacks as their parts; what is typed takes
// the formatting where the caret is, and the text is given back as codes
// (the queries drafting_mtext_format and drafting_mtext_codes, given as
// converters). Formatting codes (\L, {\fArial|b1;…}) are still typed as
// they are; a single-line text's are typed as codes only.
//
// Over a multiline text stands the formatting toolbar (mitcad#5248,
// DraftTextToolbar.hpp); its controls, and Ctrl+B, Ctrl+I and Ctrl+U (Cmd
// on macOS) for bold, italic and underline, change the selected letters or
// paragraphs through the members below, without a selection the letters
// typed next and the caret's paragraph.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPointer>
#include <QString>
#include <QTextEdit>

#include <functional>

#include "DraftTextToolbar.hpp"

class QEvent;
class QFocusEvent;
class QKeyEvent;
class QTextBlock;
class QTextBlockFormat;
class QTextCharFormat;

namespace mitcad::drawings {

class DraftTextEditor : public QTextEdit {
  Q_OBJECT
public:
  // A multiline text's codes as the editor's paragraphs, and back.
  using ToParagraphs = std::function<QJsonArray(const QString& text)>;
  using ToCodes = std::function<QString(const QJsonArray& paragraphs)>;

  // A paragraph's marker before its first tab: a bullet, `1.` or `a)`.
  enum class List { None, Bullets, Numbers, Letters };

  explicit DraftTextEditor(QWidget* parent = nullptr);
  ~DraftTextEditor() override;

  void setConverters(ToParagraphs toParagraphs, ToCodes toCodes);
  // The toolbar's Color choice; set before the first text is opened.
  void setColors(DraftTextColors colors);

  // Shows it over `parent` with its top left corner at `at` (the parent's
  // pixels), holding `text` all selected, and takes the keys. A `rich`
  // text (a multiline text's codes) is shown formatted when the converters
  // are set.
  void open(QWidget* parent, const QPoint& at, const QString& text, bool rich = false);
  // Closes it without giving its text.
  void dismiss();
  bool isOpen() const { return m_open; }
  // Whether the open text is shown formatted.
  bool isRich() const { return m_rich; }
  // The text's paragraphs as the model takes them (drafting_mtext_codes),
  // with what was typed.
  QJsonArray paragraphs() const;
  // The formatting toolbar, made with the first formatted text; shown while
  // one is open.
  DraftTextToolbar* toolbar() const { return m_toolbar; }

  // The formats (without the letters) of the selected letters, else of what
  // is typed next: never empty.
  QList<QJsonObject> selectedSpans() const;
  // The properties of the selected paragraphs, else of the caret's.
  QList<QJsonObject> selectedParagraphs() const;
  // Turns `key` (bold, italic, underline, overline, strike) off where all
  // the selected letters have it, else on.
  void toggleSpan(const QString& key);
  // A font of their own; empty for the text style's.
  void setSpanFont(const QString& family);
  // Their height over the text's.
  void setSpanHeight(double factor);
  // Their color as the model has it (an index or "#rrggbb"); undefined for
  // the text's.
  void setSpanColor(const QJsonValue& color);
  // The selected letters around their first /, # or ^ made a stack, or the
  // selected stacks (the caret's) plain letters again.
  bool canStack() const;
  bool isStacked() const;
  void toggleStack();
  // The selected paragraphs' alignment (left, center, right); the text's
  // own again where all have it already.
  void setParagraphAlign(const QString& align);
  // Their line spacing's factor; 0 for the text's own.
  void setLineSpacing(double factor);
  // Their markers, with a hanging indent; numbers and letters go on from
  // the paragraph before them.
  void setList(List list);
  // The selected paragraphs' markers; None when they differ.
  List list() const;
  // Letters in place of the selection, in the format there.
  void insertLetters(const QString& letters);

signals:
  // The text given (Ctrl+Enter or the focus gone elsewhere): a formatted
  // one as its codes.
  void committed(const QString& text);
  // Closed with Esc.
  void cancelled();
  // A member above changed a format.
  void formattingChanged();

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;

private:
  // Letters of one format, from `from` up to `to` in the document.
  struct Piece {
    int from = 0;
    int to = 0;
    QJsonObject span;
  };

  void commit();
  void showParagraphs(const QJsonArray& list);
  void showToolbar(QWidget* parent, QPoint& at, const QSize& size);
  QTextCharFormat spanFormat(const QJsonObject& span) const;
  QTextBlockFormat blockFormat(const QJsonObject& paragraph) const;
  // The selected letters' pieces; a stack is one piece, never cut. Without
  // a selection the stack around the caret (with `ends` also one starting or
  // ending there), else none.
  QList<Piece> selectedPieces(bool ends = false) const;
  void changePieces(const QList<Piece>& pieces, const std::function<void(QJsonObject&)>& change);
  void changeSpans(const std::function<void(QJsonObject&)>& change);
  QList<QTextBlock> selectedBlocks() const;
  void changeParagraphs(const std::function<void(QJsonObject&)>& change);
  // Enter in a list: the next item, or the list's end on an empty one.
  bool continueList();
  // The height of a text's capitals in the editor, in pixels: what the
  // paragraphs' lengths (in heights of the text) are measured in.
  double unit() const;

  ToParagraphs m_toParagraphs;
  ToCodes m_toCodes;
  DraftTextColors m_colors;
  QPointer<DraftTextToolbar> m_toolbar;
  QString m_given;
  bool m_open = false;
  bool m_rich = false;
};

} // namespace mitcad::drawings
