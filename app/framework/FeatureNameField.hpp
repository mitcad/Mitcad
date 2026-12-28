// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QLineEdit>
#include <QObject>
#include <QSize>
#include <QString>

#include "FeatureName.hpp"

class QBoxLayout;
class QEvent;
class QFocusEvent;
class QHBoxLayout;
class QKeyEvent;
class QWidget;

namespace mitcad {

// The field in a command panel's and a Sketch Palette's title row that
// names the feature or the sketch (mitcad#6699, GitHub mitcad/Mitcad#1925;
// app/command-notes/feature-name-in-panel.md). It shows a FeatureName
// and reports what is typed (QLineEdit::textEdited, nameTyped); it keeps no
// state of its own. A plain field, so that its background and text are the
// theme's.
//
// It never gets the keyboard by itself: only a click, the Tab key and the
// panel's own Tab order (setFocus) give it. Qt passes the keyboard on to the
// next widget that Tab reaches whenever the one that has it is hidden (a
// list's rows made again after Add Point, a drop-down's list closed), and
// the field in the title row is the first of them; so Tab reaches it only
// while a press of Tab is handled (eventFilter).
class FeatureNameField : public QLineEdit {
  Q_OBJECT

public:
  // Whose Enter and Esc are: the panel's OK and Cancel, or the field's own
  // (a sketch has neither): Enter keeps what was typed, Esc puts back what
  // the field showed when it got the keyboard, and both leave the field.
  enum class Keys { Panel, Own };
  explicit FeatureNameField(Keys keys, QWidget* parent = nullptr);

  // Shows the name, or hides the field without one; disabled and empty while
  // the panel's inputs make several features. Text being typed is not
  // touched while it is the text shown already.
  void showName(const FeatureName& name);
  // Its tooltip and accessible name, for the native form's field too.
  static QString tooltipOf(const FeatureName& name);
  static QString accessibleNameOf(const FeatureName& name);

  QSize sizeHint() const override;
  // Wide enough to read a default name (Extrude10); a row with less room
  // gives the field a line of its own (TitleRowField). The layout itself
  // does not hold the field to it (QSizePolicy::Ignored), so that it never
  // widens the panel.
  QSize minimumSizeHint() const override;

signals:
  // The text the user gave: typed, or put back by Esc.
  void nameTyped(const QString& text);
  // Enter or Esc in a field with its own keys: the view gets the keyboard.
  void left();

protected:
  // The application's Tab presses (above).
  bool eventFilter(QObject* watched, QEvent* event) override;
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;

private:
  int widthOf(const QString& text) const;

  Keys m_keys;
  QString m_before; // shown when the field got the keyboard
};

// What a Sketch Palette's name field shows and calls (the main window's
// state, MainWindowSketchName.cpp): the open sketch's name, what was typed,
// and Enter or Esc in the field. Unset (a drawing's sketch, which has no
// name in the design): the palette's title says the name as before.
struct SketchNaming {
  std::function<FeatureName()> name;
  std::function<void(const QString&)> typed;
  std::function<void()> left;
};

// Places the name field in a title row, right after the title, while the row
// has room for it there, else on a line of its own under the row
// (mitcad#6699: a narrow panel, a long command name, a larger text). `row`
// is a row of `column`, both laid out in `host`; the field and the title are
// children of `host`. The title has `titleStretch` while the field is not
// beside it, as it had without a field; the field shares what the others
// leave by `fieldStretch`.
//
// In a scroll area the room is the one left beside its vertical scroll bar,
// shown or not: the bar comes and goes with the panel's rows, and the field
// would change its line with it, moving every row under the user's pointer.
class TitleRowField : public QObject {
public:
  TitleRowField(QWidget* host, QHBoxLayout* row, QBoxLayout* column, QWidget* title, int titleStretch, QWidget* field,
                int fieldStretch = 1);

  // Places the field for the host's width (settledWidth); also done whenever the host
  // is resized or something in it asks for another size.
  void place();
  bool beside() const { return m_beside; }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void stretchTitle(int stretch);
  int settledWidth() const;

  QWidget* m_host;
  QHBoxLayout* m_row;
  QBoxLayout* m_column;
  QWidget* m_title;
  int m_titleStretch;
  int m_stretch; // the title's now
  QWidget* m_field;
  int m_fieldStretch;
  bool m_beside = true;
};

} // namespace mitcad
