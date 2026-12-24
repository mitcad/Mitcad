// SPDX-License-Identifier: MIT
// The drafting command line's history shown (mitcad#5239, app/COMMANDS.md
// "2D drafting: the command history shown"): the session's prompts and
// answers that DraftCommandLine keeps, as a read-only text panel over the
// lower left of the drawing area, right above the command line, in both
// layouts. Nothing of it shows until F2 or the button at the end of the
// command line's field opens it; it lies over the drawing, so that opening
// it moves nothing.
//
// Open it has the keys: the arrows and Shift select, Copy and Select All
// work as in any text, a character typed goes on to the command line's
// field, and Esc or F2 closes it and gives the keys back to where they
// were. It stays open while commands run, each input's lines added at the
// end. Its lines are the command line's (one per design window).
#pragma once

#include <QFrame>
#include <QList>
#include <QPointer>
#include <QString>
#include <QStringList>

class QPlainTextEdit;
class QToolButton;

namespace mitcad {

class DraftCommandLine;

class DraftCommandHistory : public QFrame {
  Q_OBJECT
public:
  // `areas`: the drawing areas over which it opens, the first one not
  // hidden (the sheet or the Model tab's); `edge`: the room kept to the
  // area's edges; `parent`: a widget all of them are in. Takes F2 while
  // the command line's field or one of the areas has the keys.
  DraftCommandHistory(DraftCommandLine* line, const QList<QWidget*>& areas, int edge, QWidget* parent);

  bool isOpen() const { return !isHidden(); }
  // `by`: what asked for it (F2, button, Esc, …), for the log.
  void setOpen(bool open, const QString& by);
  // The text shown, its lines parted by line breaks.
  QString shownText() const;
  QPlainTextEdit* text() const { return text_; }
  QToolButton* closeButton() const { return close_; }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void append(const QStringList& lines);
  // Over the lower left of the drawing area shown.
  void place();
  // A key press or its shortcut offer; whether it was the panel's.
  bool takeKey(QObject* watched, QEvent* event);

  DraftCommandLine* line_;
  QList<QPointer<QWidget>> areas_;
  int edge_;
  QPlainTextEdit* text_ = nullptr;
  QToolButton* close_ = nullptr;
  // What had the keys when it opened.
  QPointer<QWidget> returnTo_;
};

} // namespace mitcad
