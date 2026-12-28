// SPDX-License-Identifier: MIT
#include "ProgramAgent.hpp"

#include <cstddef>
#include <exception>
#include <string>
#include <utility>

#include <QCoreApplication>
#include <QDeadlineTimer>
#include <QDir>
#include <QJsonDocument>
#include <QTimer>
#include <QtLogging>

#include "../framework/ShutdownSteps.hpp"
#include "../mcp/LogNames.hpp"
#include "ChatSettings.hpp"

namespace mitcad::agent {
namespace {

// The longest output line read: a tool result with a picture of the view
// is a few megabytes.
constexpr qsizetype kMaxLine = 32 * 1024 * 1024;
// The end of the error output kept for the panel.
constexpr qsizetype kErrorTail = 4096;
// How long a program whose input ended has to end itself.
constexpr int kEndMs = 3000;

QJsonArray eventsOf(const std::string& text) {
  const QJsonDocument document = QJsonDocument::fromJson(QByteArray::fromStdString(text));
  if (document.isArray()) {
    return document.array();
  }
  // A refused control: {"error": ...} as one event.
  QJsonArray events;
  events.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("refused")},
                            {QStringLiteral("text"), document.object().value(QStringLiteral("error")).toString()}});
  return events;
}

// A program whose input was closed, given its time to end after its agent
// is gone (mitcad#5208): a window closed with an idle chat deletes the
// agent at once, and a QProcess deleted while its process runs kills it
// ("QProcess: Destroyed while process ... is still running"). While MitCad
// runs on, the application owns it until it ends or is ended after kEndMs;
// MitCad quitting meanwhile waits for what is left of that time. While
// MitCad quits (its windows go after the event loop), it is waited for
// here.
void letEnd(QProcess* process) {
  QCoreApplication* const application = QCoreApplication::instance();
  if (application == nullptr || mitcad::shutdown::running()) {
    if (!process->waitForFinished(kEndMs)) {
      process->kill();
      process->waitForFinished(1000);
    }
    process->setParent(nullptr);
    delete process;
    return;
  }
  QDeadlineTimer deadline(kEndMs);
  process->setParent(application);
  QObject::connect(process, &QProcess::finished, process, &QObject::deleteLater);
  QTimer::singleShot(kEndMs, process, [process] {
    if (process->state() != QProcess::NotRunning) {
      process->kill();
    }
  });
  QObject::connect(application, &QCoreApplication::aboutToQuit, process, [process, deadline] {
    if (process->state() != QProcess::NotRunning &&
        !process->waitForFinished(static_cast<int>(qMax<qint64>(deadline.remainingTime(), 0)))) {
      process->kill();
      process->waitForFinished(1000);
    }
  });
}

} // namespace

ProgramAgent::ProgramAgent(Words words, QObject* parent) : ChatAgent(parent), m_words(std::move(words)) {
  m_stopTimer = new QTimer(this);
  m_stopTimer->setSingleShot(true);
  connect(m_stopTimer, &QTimer::timeout, this, [this] {
    if (running()) {
      qInfo().noquote() << QStringLiteral("Chat: %1 did not stop its %2 in %3 ms; ending it")
                               .arg(m_words.program, m_words.turn)
                               .arg(kStopMs);
      emit panelEvent({{QStringLiteral("kind"), QStringLiteral("status")},
                       {QStringLiteral("subtype"), QStringLiteral("interrupt_failed")}});
      m_process->kill();
    }
  });
}

ProgramAgent::~ProgramAgent() {
  if (m_process != nullptr) {
    m_process->disconnect(this);
    m_process->kill();
    m_process->waitForFinished(1000);
  }
}

bool ProgramAgent::running() const { return m_process != nullptr && m_process->state() != QProcess::NotRunning; }

QString ProgramAgent::workFolder(QString* error) {
  const QString folder = agentWorkDirectory();
  if (folder.isEmpty() || !QDir().mkpath(folder)) {
    if (error != nullptr) {
      *error = tr("The chat's working folder could not be made.");
    }
    return QString();
  }
  return folder;
}

bool ProgramAgent::startProgram(const char* stream, const QString& program, const QStringList& arguments,
                                const QString& folder, const QString& note, QString* error) {
  try {
    m_stream.emplace(new_chat_stream(stream));
  } catch (const std::exception& failure) {
    if (error != nullptr) {
      *error = QString::fromUtf8(failure.what());
    }
    return false;
  }
  m_pending.clear();
  m_errors.clear();
  m_stopping = false;
  m_process = new QProcess(this);
  m_process->setProgram(program);
  m_process->setArguments(arguments);
  m_process->setWorkingDirectory(folder);
  m_process->setProcessChannelMode(QProcess::SeparateChannels);
  QProcess* process = m_process;
  connect(process, &QProcess::readyReadStandardOutput, this, [this, process] {
    if (process == m_process) {
      readOutput();
    }
  });
  connect(process, &QProcess::readyReadStandardError, this, [this, process] {
    if (process == m_process) {
      keepErrors(m_errors, m_process->readAllStandardError());
    }
  });
  connect(process, &QProcess::finished, this, [this, process](int code, QProcess::ExitStatus status) {
    if (process == m_process) {
      processEnded(status == QProcess::NormalExit ? code : -1);
    }
  });
  connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError failure) {
    if (process == m_process && failure == QProcess::FailedToStart) {
      m_errors = m_process->errorString().toUtf8();
      processEnded(-1);
    }
  });
  qInfo().noquote() << note;
  m_process->start();
  return true;
}

void ProgramAgent::dropProgram() {
  QProcess* process = m_process;
  m_process = nullptr;
  m_stream.reset();
  if (process != nullptr) {
    process->disconnect(this);
    discard(process);
  }
}

bool ProgramAgent::control(const QJsonObject& request, const QString& notRunning, QString* error) {
  if (!m_stream) {
    if (error != nullptr) {
      *error = notRunning;
    }
    return false;
  }
  const QByteArray text = QJsonDocument(request).toJson(QJsonDocument::Compact);
  const std::string answer((*m_stream)->control(rust::Str(text.constData(), static_cast<std::size_t>(text.size()))));
  const QJsonArray events = eventsOf(answer);
  if (events.size() == 1 && events.at(0).toObject().value(QStringLiteral("kind")).toString() == QStringLiteral("refused")) {
    if (error != nullptr) {
      *error = events.at(0).toObject().value(QStringLiteral("text")).toString();
    }
    return false;
  }
  handle(events);
  return true;
}

bool ProgramAgent::carryOut(const QJsonObject& event) {
  const QString kind = event.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("write")) {
    const QByteArray line = event.value(QStringLiteral("line")).toString().toUtf8();
    if (m_process->write(line) != line.size()) {
      qWarning().noquote() << QStringLiteral("Chat: a line could not be given to %1").arg(m_words.program);
      const QString id = event.value(QStringLiteral("steeringId")).toString();
      if (!id.isEmpty()) {
        emit panelEvent({{QStringLiteral("kind"), QStringLiteral("steering")},
                         {QStringLiteral("id"), id},
                         {QStringLiteral("state"), QStringLiteral("uncertain")}});
      }
    }
    return true;
  }
  if (kind == QStringLiteral("end")) {
    // The conversation cannot go on: the process ends with this reason.
    const QString text = event.value(QStringLiteral("text")).toString();
    qInfo().noquote() << QStringLiteral("Chat: %1's conversation cannot go on: %2")
                             .arg(m_words.program, logname::text(text));
    m_errors = text.toUtf8();
    m_process->closeWriteChannel();
    m_process->kill();
    return true;
  }
  return false;
}

void ProgramAgent::discard(QProcess* process) {
  if (process->state() == QProcess::NotRunning) {
    process->deleteLater();
    return;
  }
  QObject::connect(process, &QProcess::finished, process, &QObject::deleteLater);
  process->closeWriteChannel();
  process->kill();
}

QString ProgramAgent::lastLines(const QByteArray& errors) {
  QStringList lines = QString::fromUtf8(errors).split(QLatin1Char('\n'), Qt::SkipEmptyParts);
  while (lines.size() > 3) {
    lines.removeFirst();
  }
  return lines.join(QLatin1Char(' ')).simplified();
}

void ProgramAgent::keepErrors(QByteArray& errors, const QByteArray& more) {
  errors += more;
  if (errors.size() > kErrorTail) {
    errors = errors.right(kErrorTail);
  }
}

QJsonArray ProgramAgent::picturesOf(const Message& message) {
  QJsonArray pictures;
  for (const Picture& picture : message.pictures) {
    pictures.append(QJsonObject{{QStringLiteral("media_type"), picture.mediaType},
                                {QStringLiteral("data"), QString::fromLatin1(picture.base64)}});
  }
  return pictures;
}

void ProgramAgent::readOutput() {
  QProcess* const reading = m_process;
  m_pending += reading->readAllStandardOutput();
  qsizetype from = 0;
  for (qsizetype newline = m_pending.indexOf('\n'); newline >= 0; newline = m_pending.indexOf('\n', from)) {
    const qsizetype length = newline - from;
    if (length <= kMaxLine) {
      // Any bytes that are no UTF-8 replaced: the stream reads text.
      const QByteArray line = QString::fromUtf8(m_pending.constData() + from, length).toUtf8();
      const std::string events((*m_stream)->feed_line(rust::Str(line.constData(), static_cast<std::size_t>(line.size()))));
      handle(eventsOf(events));
      if (m_process != reading) {
        return; // the conversation was ended meanwhile
      }
    } else {
      qWarning().noquote() << QStringLiteral("Chat: an output line of %1 of %2 bytes was skipped")
                                  .arg(m_words.program)
                                  .arg(length);
    }
    from = newline + 1;
  }
  m_pending.remove(0, from);
  if (m_pending.size() > kMaxLine) {
    qWarning().noquote() << QStringLiteral("Chat: an output line of %1 over %2 bytes was skipped")
                                .arg(m_words.program)
                                .arg(kMaxLine);
    m_pending.clear();
  }
}

void ProgramAgent::processEnded(int code) {
  QProcess* process = m_process;
  if (process == nullptr) {
    return;
  }
  m_stopTimer->stop();
  if (process->bytesAvailable() > 0) {
    readOutput();
    if (m_process != process) {
      return; // the conversation was ended meanwhile
    }
  }
  ending();
  const bool stopped = m_stopping;
  const QString errors = lastLines(m_errors);
  m_process = nullptr;
  m_stream.reset();
  m_stopping = false;
  process->deleteLater();
  qInfo().noquote() << QStringLiteral("Chat: %1 ended (exit %2%3)%4")
                           .arg(m_words.first)
                           .arg(code)
                           .arg(stopped ? QStringLiteral(", stopped") : QString())
                           .arg(errors.isEmpty() ? QString() : QStringLiteral(": ") + logname::text(errors));
  emit exited(code, errors, stopped);
}

void ProgramAgent::shutdown() {
  if (m_process == nullptr) {
    return;
  }
  QProcess* process = m_process;
  m_process = nullptr;
  m_stream.reset();
  m_stopTimer->stop();
  process->disconnect(this);
  if (process->state() == QProcess::NotRunning) {
    process->deleteLater();
    return;
  }
  // The end of its input ends the program; one that does not end soon is
  // ended, also when this agent is deleted meanwhile (mitcad#5208).
  process->closeWriteChannel();
  letEnd(process);
  qInfo().noquote() << QStringLiteral("Chat: %1's conversation closed").arg(m_words.program);
}

} // namespace mitcad::agent
