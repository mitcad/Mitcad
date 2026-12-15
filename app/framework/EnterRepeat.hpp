// SPDX-License-Identifier: MIT
#pragma once

#include <QKeySequence>
#include <QObject>
#include <QPointer>
#include <QString>

class QAction;
class QEvent;
class QWidget;

namespace mitcad {

// Enter repeats the last command (mitcad#1620, app/COMMANDS.md "Enter
// repeats the last command"): only while the widget with the keyboard
// focus does not take Enter itself. These do: a text or number field (a
// rename's editor too), a drop-down list, a list or tree (the Projects
// panel opens a design on Enter, the browser and the timeline), and a
// button. The 3D view, the window and no focus at all do not. Plain Qt
// Widgets.
bool focusTakesEnter(const QWidget* focus);

// The key a user gave the command Repeat in Keyboard Shortcuts (mitcad#2052;
// it has none by default). Installed on the application, it watches the
// keys offered as shortcuts (QEvent::ShortcutOverride) to the widget with
// the focus:
// - one of the action's keys, while the action is enabled, reaches a
//   widget that takes Enter (focusTakesEnter) as an ordinary key press, as
//   though the widget had asked for it: Space bound to Repeat still toggles
//   a focused check box, presses a button, types in a field. The action
//   stays enabled meanwhile, so that Command Search, whose own field has
//   the focus, lists Repeat as available.
// - elsewhere in `window` (the 3D view) the key is kept for takeKey(), so
//   that the run that follows can name it (`Repeat Extrude (Space)`).
class RepeatKeyFilter : public QObject {
public:
  RepeatKeyFilter(QAction* action, QWidget* window);
  ~RepeatKeyFilter() override;

  // The key that triggered the action, taken once; empty when it ran
  // otherwise (Command Search, a menu, MCP).
  QKeySequence takeKey();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  QPointer<QAction> m_action;
  QPointer<QWidget> m_window;
  QKeySequence m_key;
};

// Repeat follows the environment shown (mitcad#4632, GitHub
// mitcad/Mitcad#1487): the 3D view, a sketch and an open drawing each have
// their own last command, which Repeat starts there.
enum class RepeatEnvironment {
  None,    // the start is no environment's last command
  Model,   // the 3D view's (MainWindow::m_lastCommand)
  Sketch,  // a sketch's (m_lastSketchCommand, mitcad#2659)
  Drawing, // an open drawing's (m_lastDrawingCommand)
};

// Whether a command started by the user (a ribbon button, a menu, a key,
// the command search, Recent Commands) can be a last command to repeat:
// not a view or navigation command (view.*), a file command (file.*, and a
// tab's exports), a window, help or tools command (window.*, help.*,
// tools.*: Command Search, Recent Commands, Keyboard Shortcuts,
// Preferences, the libraries), Undo, Redo, Repeat itself, a selection
// command, one that ends the environment (Finish Sketch, Close Drawing,
// Finish Edit in Place) or a drawing's setting (Snap to Grid).
bool repeatRemembers(const QString& id);

// A start as MainWindow::trigger sees it, for repeatEnvironmentOf.
struct RepeatStart {
  QString id;
  bool drawingOpen = false;    // a drawing covers the 3D view
  bool drawingCommand = false; // a command of the DRAWING or CUT SHEET tab
  bool leavesDrawing = false;  // it leads back to the 3D view first
  bool sketchEditing = false;  // a 2D or 3D sketch is edited
  bool sketchCommand = false;  // a command of the sketch (CommandDef::Mode::Sketch)
};

// Whose last command a start becomes. In an open drawing only its own
// tools, never a model command (one that leaves the drawing first is the
// 3D view's); in a sketch nothing here: the sketch keeps its own rule
// (tools and the SKETCH tab's panels, MainWindow::rememberSketchCommand)
// and a model feature started from it (Extrude) is the 3D view's by its
// panel (rememberStartedCommand); otherwise the 3D view's.
RepeatEnvironment repeatEnvironmentOf(const RepeatStart& start);

} // namespace mitcad
