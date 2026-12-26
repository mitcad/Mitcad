// SPDX-License-Identifier: MIT
#pragma once

// An agent of the chat that is a program of the user's own (mitcad#6469):
// Claude Code, Codex and a custom command. What the three share is here:
// one process per conversation, started in the chat's working folder, its
// output read line by line into the chat logic's stream (ChatStream), the
// end of its error output kept for the panel, a turn that does not stop in
// time ended with its process, and the conversation's end. Their protocols
// (what is written to the program, what its events mean, how a turn is
// stopped) and their setup are their own classes'.
//
// The end (shutdown()): the program's input is closed, which ends it, and
// it has 3 s to do so by itself, also when this object is deleted at once
// (a closed window): meanwhile it is the application's, and MitCad that
// quits waits for what is left of that time (mitcad#5208).

#include <optional>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonObject>
#include <QProcess>
#include <QString>
#include <QStringList>

#include "ChatAgent.hpp"
#include "mitcad_bridge/lib.h"

class QTimer;

namespace mitcad::agent {

class ProgramAgent : public ChatAgent {
  Q_OBJECT

public:
  // Ends a conversation still running at once; shutdown() before it gives
  // the program its time.
  ~ProgramAgent() override;

  bool running() const override;
  void shutdown() override;

protected:
  // How the log names the program and what it works on.
  struct Words {
    QString program; // within a line: "Codex", "the custom command"
    QString first;   // at its beginning: "Codex", "Custom command"
    QString turn;    // "turn", "prompt"
  };

  // How long a turn that was asked to stop has before its process ends.
  static constexpr int kStopMs = 5000;

  ProgramAgent(Words words, QObject* parent);

  // The stream's events of one line of the program, in order.
  virtual void handle(const QJsonArray& events) = 0;
  // The process ended with its conversation (what it wrote last was read;
  // running() is false): before exited() is emitted.
  virtual void ending() {}

  // The chat's working folder, made when needed; "" with `error` when it
  // cannot be.
  static QString workFolder(QString* error);
  // Starts `program` in `folder` with a new chat stream of the kind
  // `stream` ("claude", "codex", "acp"), `note` logged just before; false
  // with `error` when there is no such stream. A program that does not
  // start is told by exited().
  bool startProgram(const char* stream, const QString& program, const QStringList& arguments, const QString& folder,
                    const QString& note, QString* error);
  // The program just started is not to be used: its first lines could not
  // be made.
  void dropProgram();
  // A control of the stream (start, message, interrupt), its events
  // handled; false with `error` when the stream refused it, or with
  // `notRunning` when no conversation runs.
  bool control(const QJsonObject& request, const QString& notRunning, QString* error);
  // The events every stream with controls has: a line to write to the
  // program, and the end of a conversation that cannot go on. False for
  // another one, which is the caller's.
  bool carryOut(const QJsonObject& event);

  // A process that is no longer needed: ended, and deleted once it is.
  static void discard(QProcess* process);
  // The last lines of an error output, as one line.
  static QString lastLines(const QByteArray& errors);
  // `errors` with `more` after them, only its end kept.
  static void keepErrors(QByteArray& errors, const QByteArray& more);
  // A message's pictures as the chat logic takes them.
  static QJsonArray picturesOf(const Message& message);

  QProcess* m_process = nullptr;
  std::optional<rust::Box<ChatStream>> m_stream;
  bool m_stopping = false;
  QTimer* m_stopTimer = nullptr;

private:
  void readOutput();
  void processEnded(int code);

  Words m_words;
  QByteArray m_pending; // the output after the last newline
  QByteArray m_errors;  // the end of the error output
};

} // namespace mitcad::agent
