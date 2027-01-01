// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <vector>

#include <QFrame>
#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>
#include <QTimer>

class QLabel;
class QLineEdit;
class QPushButton;

namespace mitcad {

// Where the field may stand in the view's coordinates: `free`, the part that
// no panel floats over (OcctViewer::uncoveredArea), or the whole view where
// the panels leave no wide one; the panels and cards themselves
// (OcctViewer::coveredRects), which would cover the field and take its
// clicks; and the orientation cube.
struct QuickTodoRoom {
  QRect free;
  std::vector<QRect> cards;
  QRect cube;
};

// Where a field of `size` stands for a place clicked at `anchor` of a view:
// right of it and a little below, so that the place stays in sight; on the
// other side where it would leave the free part, and always within it. Where
// a card lies there, the nearest place clear of the cards.
QRect quickTodoPlace(const QPoint& anchor, const QSize& size, const QuickTodoRoom& room);

// Add To-do's quick entry (mitcad#8137): one line over the 3D view at the
// thing selected. Enter adds the to-do there, More… opens the full panel with
// what is written, Esc ends. The owner (MainWindowComments.cpp) decides what
// each does and moves the field to the next place clicked; what is typed
// stays in it meanwhile.
//
// Its text is kept from agents, as Add To-do's panel keeps it. For UI tests
// it logs "To-do field at x,y: <what it is on>" (its line edit's middle, in
// the window's coordinates), "To-do field waits for a pick", "To-do field
// More at x,y" and "To-do field hidden".
class QuickTodo : public QFrame {
public:
  explicit QuickTodo(QWidget* view);

  // Shows the field for a place clicked at `anchor` (the view's
  // coordinates), in `room` as quickTodoPlace; `on` says in words what
  // the to-do is about.
  void openAt(const QPoint& anchor, const QString& on, const QuickTodoRoom& room);
  // Shows it without its line at the top of the free part, saying `what` to
  // click: More… is there for a to-do on the whole design.
  void waitForPick(const QString& what, const QuickTodoRoom& room);
  // The cards over the view changed: moves it where one now lies over it.
  void keepClear(const QuickTodoRoom& room);
  // Whether it takes a to-do's text now.
  bool writing() const;
  void closeField();
  QString text() const;
  void setText(const QString& text);

  // An agent just did something in this window: for a moment Share takes no
  // press, as a command panel's third button (mitcad#7113).
  void noteAgentChange();
  bool agentJustChanged() const { return m_agentHold.isActive(); }

  std::function<void()> accepted;
  std::function<void()> more;
  std::function<void()> cancelled;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void place(const QuickTodoRoom& room);
  void logPlace();

  QLabel* m_on = nullptr;
  QLineEdit* m_text = nullptr;
  QPushButton* m_more = nullptr;
  QTimer m_agentHold;
  QString m_logged;
  std::optional<QPoint> m_anchor; // the place clicked; none while it waits for a pick
};

} // namespace mitcad
