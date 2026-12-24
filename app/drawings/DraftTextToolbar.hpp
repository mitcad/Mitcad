// SPDX-License-Identifier: MIT
// The formatting toolbar of 2D drafting's in-place text editor (mitcad#5248,
// app/COMMANDS.md "2D drafting: the text editor's formatting toolbar"): a
// card above the multiline text being written or edited. Its controls
// change the selected letters or, without a selection, what is typed next
// (font, height, color, bold, italic, underline, overline, strikethrough,
// a stack) and the selected paragraphs (alignment, list, line spacing), and
// Symbol inserts a sign. They show the format where the caret is.
//
// The editor keeps the keyboard when a control is clicked; Tab in the
// editor goes on to the controls, and Esc there back to the text.
#pragma once

#include <functional>

#include <QHash>
#include <QJsonValue>
#include <QList>
#include <QPointer>
#include <QString>

#include "../framework/GlassCard.hpp"

class QComboBox;
class QEvent;
class QKeyEvent;
class QMenu;
class QToolButton;

namespace mitcad::drawings {

class DraftTextEditor;

// The drawing panel's Color choice (DraftChoices.hpp), given by the
// workspace: made, showing a color, and the color of a chosen item
// (undefined when its dialog was cancelled).
struct DraftTextColors {
  std::function<QComboBox*()> make;
  std::function<void(QComboBox* combo, const QJsonValue& color, const QString& rgb)> show;
  std::function<QJsonValue(const QString& key, QWidget* parent, const QJsonValue& before)> ask;
};

class DraftTextToolbar : public GlassCard {
  Q_OBJECT
public:
  // Without `colors` it has no Color choice.
  DraftTextToolbar(DraftTextEditor* editor, DraftTextColors colors, QWidget* parent);

  // Its size in a view `available` pixels wide: one line where it fits,
  // else wrapped.
  QSize sizeWithin(int available) const;
  // Shows the format where the editor's caret is.
  void refresh();
  // Logs where its buttons are, for the UI tests.
  void logPlaces() const;

signals:
  // The keyboard left one of its controls by a click outside the toolbar
  // and the editor.
  void left();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  QWidget* addGroup();
  QToolButton* addButton(QWidget* group, const char* name, const char* icon, const QString& text, const QString& tip);
  // A button that turns a span's `key` on and off.
  void addToggle(QWidget* group, const QString& key, const char* name, const char* icon, const QString& text,
                 const QString& tip);
  QMenu* addMenu(QToolButton* button);
  void addField(QWidget* group, QComboBox* combo, const char* name, const QString& text, const QString& tip);
  void addTextGroup();
  void addLetterGroup();
  void addParagraphGroup();
  void styleButtons();
  void showFont(const QJsonValue& font, bool mixed);
  void showHeight(double factor, bool fixed, bool mixed);

  DraftTextEditor* m_editor;
  DraftTextColors m_colors;
  QWidget* m_content = nullptr;
  QComboBox* m_font = nullptr;
  QComboBox* m_height = nullptr;
  QComboBox* m_color = nullptr;
  QHash<QString, QToolButton*> m_toggles; // by the span's key
  QHash<QString, QToolButton*> m_aligns;  // by the paragraph's alignment
  QToolButton* m_stack = nullptr;
  QToolButton* m_list = nullptr;
  QList<QToolButton*> m_buttons;
  QList<QWidget*> m_controls; // in Tab order
};

} // namespace mitcad::drawings
