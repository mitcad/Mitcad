// SPDX-License-Identifier: MIT
#pragma once

#include <QApplication>
#include <QString>

class QEvent;
class QObject;
class QWidget;

namespace mitcad {

// The application object (main.cpp; test_app's too). Its notify() is the
// safety net of mitcad#1360: an event handler (an event filter, a widget's
// own handler, a timer, a queued call) that reads the document while a job
// computes it gets ModelBusy (MainWindow::idleDocument), and an exception
// out of an event handler ended the application. Such a ModelBusy is
// caught where the event is delivered, logged as droppedInputText() says
// and the event dropped: the input is lost, the application goes on. A
// close dropped so keeps its window open. Debug builds assert as well
// (assertOnDroppedInput), so that a path that reads the document during a
// job is found and made to wait (whenIdle) or to use what the window read
// before (app/COMMANDS.md, "Background computation"). Not on macOS, where
// Qt is built without exception support and a throw inside its event
// delivery terminates before it reaches notify() (mitcad#1382): there the
// read itself must catch ModelBusy.
//
// A query the model refuses (rust::Error: an item no longer there) has no
// such net (mitcad#4158): it could not cover macOS for the same reason,
// and a dropped event would hide a wrong result instead of saying it.
// Every reader of a uid that may be gone catches the refusal where it asks
// (MainWindow::query's callers) or reads through MainWindow::queryOrError.
class Application : public QApplication {
public:
  Application(int& argc, char** argv);

  bool notify(QObject* receiver, QEvent* event) override;

  // Keep the existing wheel handling of a control or panel and its inputs.
  static void keepFieldWheelHandling(QWidget& widget);

  // "Input dropped while the model computes: KeyPress Up on QLineEdit
  // input_tx": the event's type (and a key event's key), the receiver's
  // class and object name.
  static QString droppedInputText(const QObject* receiver, const QEvent* event);

  // Whether a dropped event asserts in a Debug build (by default it does);
  // the unit test that drops one on purpose turns it off.
  static void assertOnDroppedInput(bool on);

protected:
  bool eventFilter(QObject* receiver, QEvent* event) override;
};

} // namespace mitcad
