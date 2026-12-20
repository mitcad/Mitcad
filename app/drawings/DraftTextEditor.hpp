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
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QTextEdit>

#include <functional>

class QFocusEvent;
class QKeyEvent;
class QTextCharFormat;

namespace mitcad::drawings {

class DraftTextEditor : public QTextEdit {
  Q_OBJECT
public:
  // A multiline text's codes as the editor's paragraphs, and back.
  using ToParagraphs = std::function<QJsonArray(const QString& text)>;
  using ToCodes = std::function<QString(const QJsonArray& paragraphs)>;

  explicit DraftTextEditor(QWidget* parent = nullptr);

  void setConverters(ToParagraphs toParagraphs, ToCodes toCodes);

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

signals:
  // The text given (Ctrl+Enter or the focus gone elsewhere): a formatted
  // one as its codes.
  void committed(const QString& text);
  // Closed with Esc.
  void cancelled();

protected:
  void keyPressEvent(QKeyEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;

private:
  void commit();
  void showParagraphs(const QJsonArray& list);
  QTextCharFormat spanFormat(const QJsonObject& span) const;
  // The height of a text's capitals in the editor, in pixels: what the
  // paragraphs' lengths (in heights of the text) are measured in.
  double unit() const;

  ToParagraphs m_toParagraphs;
  ToCodes m_toCodes;
  QString m_given;
  bool m_open = false;
  bool m_rich = false;
};

} // namespace mitcad::drawings
