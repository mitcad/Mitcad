// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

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
// read itself must catch ModelBusy, or the step a timer starts runs through
// dropWhenModelBusy (ModelBusyDrop.hpp), as every step of an open does
// (OpenSteps.hpp, mitcad#6763).
//
// A model error (rust::Error: a query of an item no longer there, a
// command the model refuses) is caught where it is asked for (mitcad#4158):
// every reader of a uid that may be gone catches the refusal where it asks
// (MainWindow::query's callers) or reads through MainWindow::queryOrError,
// and a command's caller catches its refusal (mitcad#4281: Save's
// mark_saved). Any other std::exception that still escapes an event
// handler is the last resort's (mitcad#4281, not on macOS for the reason
// above): logged (uncaughtErrorText), shown as a person reads it through
// setErrorShown's function (main.cpp: in the design window it came from,
// else the active one) and its event dropped, instead of ending the
// application. Debug builds stop in the terminate handler so the crash
// report records the exception and the leaking handler can be found.
class Application : public QApplication {
public:
  Application(int& argc, char** argv);

  bool notify(QObject* receiver, QEvent* event) override;

  // Whether a quit of the whole application (Qt's QEvent::Quit) is being
  // delivered: Qt closes every window in it, also those that a person did
  // not close (mitcad#6701: the Parameters window left open stays noted as
  // open).
  static bool quitting();

  // Keep the existing wheel handling of a control or panel and its inputs.
  static void keepFieldWheelHandling(QWidget& widget);

  // "Input dropped while the model computes: KeyPress Up on QLineEdit
  // input_tx": the event's type (and a key event's key), the receiver's
  // class and object name.
  static QString droppedInputText(const QObject* receiver, const QEvent* event);

  // "An error no handler caught dropped MouseButtonRelease on QToolButton
  // save: <error>": the log line of an exception the last resort caught.
  static QString uncaughtErrorText(const QObject* receiver, const QEvent* event, const QString& error);

  // Shows an error the last resort caught (its receiver, the text a person
  // reads); none: only logged.
  using ErrorShown = std::function<void(QObject* receiver, const QString& message)>;
  static void setErrorShown(ErrorShown shown);

  // Whether a dropped event stops a Debug build. The unit test disables
  // this to check how the application recovers.
  static void assertOnDroppedInput(bool on);

protected:
  bool eventFilter(QObject* receiver, QEvent* event) override;

private:
  // "KeyPress Up on QLineEdit input_tx": the event's type (and a key
  // event's key), the receiver's class and object name.
  static QString eventText(const QObject* receiver, const QEvent* event);
};

} // namespace mitcad
