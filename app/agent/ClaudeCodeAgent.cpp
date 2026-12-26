// SPDX-License-Identifier: MIT
#include "ClaudeCodeAgent.hpp"

#include <memory>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QRegularExpression>
#include <QSaveFile>
#include <QTimer>
#include <QUuid>
#include <QtLogging>

#ifndef Q_OS_WIN
#include <csignal>
#include <sys/types.h>
#endif

#include "../mcp/AssistantSetup.hpp"
#include "ChatLogic.hpp"
#include "ChatSettings.hpp"

namespace mitcad::agent {
namespace {

constexpr int kProbeMs = 20000;

} // namespace

ClaudeCodeAgent::ClaudeCodeAgent(QObject* parent) : ClaudeCodeAgent(QString(), QStringLiteral("claude"), QString(), parent) {}

ClaudeCodeAgent::ClaudeCodeAgent(const QString& program, const QString& id, const QString& place, QObject* parent)
    : ProgramAgent({QStringLiteral("Claude Code"), QStringLiteral("Claude Code"), QStringLiteral("turn")}, parent),
      m_id(id), m_fixed(program), m_place(place) {}

ClaudeCodeAgent::~ClaudeCodeAgent() {
  if (m_signIn != nullptr) {
    m_signIn->disconnect(this);
  }
}

QString ClaudeCodeAgent::findProgram(QString* reason) const {
  // Another one found keeps its own executable while it is there.
  QString program;
  if (m_fixed.isEmpty()) {
    program = mcp::assistantExecutable(QStringLiteral("claude"));
  } else if (QFileInfo(m_fixed).isExecutable()) {
    program = m_fixed;
  }
  if (program.isEmpty()) {
    return QString();
  }
#ifdef Q_OS_WIN
  // An npm installation's launcher script: its arguments would go through
  // cmd.exe's own quoting. Only the native program is started.
  const QString suffix = QFileInfo(program).suffix().toLower();
  if (suffix == QStringLiteral("cmd") || suffix == QStringLiteral("bat") || suffix == QStringLiteral("ps1")) {
    if (reason != nullptr) {
      *reason = tr("Only an npm launcher of Claude Code (%1) was found; the chat needs Claude Code's native "
                   "installation.")
                    .arg(QFileInfo(program).fileName());
    }
    return QString();
  }
#else
  Q_UNUSED(reason);
#endif
  return program;
}

bool ClaudeCodeAgent::installedNow() const { return !findProgram(nullptr).isEmpty(); }

QString ClaudeCodeAgent::signedOutText() const {
  return tr("Claude Code is not signed in: sign in here, or run claude in a terminal and type /login.");
}

QList<QStringList> ClaudeCodeAgent::signInAgainCommands() const {
  // The executable the chat runs (the one checked last), else the one it
  // would find now.
  const QString program = QDir::toNativeSeparators(m_program.isEmpty() ? findProgram(nullptr) : m_program);
  if (program.isEmpty()) {
    return {};
  }
  return {{program, QStringLiteral("auth"), QStringLiteral("logout")},
          {program, QStringLiteral("auth"), QStringLiteral("login")}};
}

QString ClaudeCodeAgent::signInFolder() const {
  // Started with MitCad's own environment: every Claude Code the chat runs
  // signs in with the same folder, whichever program it is (mitcad#1297).
  return mcp::claudeConfigurationFolder(qEnvironmentVariable("CLAUDE_CONFIG_DIR"), QDir::homePath());
}

QList<ChatAgent::Model> ClaudeCodeAgent::models() const {
  QList<Model> found;
  const QJsonObject answer = chatRequest({{QStringLiteral("op"), QStringLiteral("claude_models")}});
  for (const QJsonValue& value : answer.value(QStringLiteral("models")).toArray()) {
    const QJsonObject model = value.toObject();
    found.append(Model{model.value(QStringLiteral("id")).toString(), model.value(QStringLiteral("name")).toString()});
  }
  return found;
}

QList<ChatAgent::Effort> ClaudeCodeAgent::efforts(const QString& model) const {
  Q_UNUSED(model); // the same levels for every model; Claude Code checks them
  QList<Effort> found;
  const QJsonObject answer = chatRequest({{QStringLiteral("op"), QStringLiteral("claude_efforts")}});
  for (const QJsonValue& value : answer.value(QStringLiteral("efforts")).toArray()) {
    const QJsonObject level = value.toObject();
    found.append(Effort{level.value(QStringLiteral("id")).toString(), level.value(QStringLiteral("name")).toString()});
  }
  return found;
}

void ClaudeCodeAgent::setReadiness(Readiness readiness, const QString& detail) {
  if (readiness == m_readiness && detail == m_detail) {
    return;
  }
  m_readiness = readiness;
  m_detail = detail;
  emit readinessChanged();
}

void ClaudeCodeAgent::probe(const QStringList& arguments, std::function<void(int code, const QByteArray& output)> done) {
  auto* process = new QProcess(this);
  process->setProgram(m_program);
  process->setArguments(arguments);
  process->setProcessChannelMode(QProcess::SeparateChannels);
  process->setStandardInputFile(QProcess::nullDevice());
  const QString folder = agentWorkDirectory();
  if (!folder.isEmpty() && QDir().mkpath(folder)) {
    process->setWorkingDirectory(folder);
  }
  const int generation = m_generation;
  // Once, whichever comes first: the end or a failure to start.
  const auto handled = std::make_shared<bool>(false);
  const auto finish = [this, process, generation, done, handled](int code) {
    if (*handled) {
      return;
    }
    *handled = true;
    const QByteArray output = code < 0 ? QByteArray() : process->readAllStandardOutput();
    process->deleteLater();
    if (generation == m_generation) {
      done(code, output);
    }
  };
  connect(process, &QProcess::finished, this, [finish](int code, QProcess::ExitStatus status) {
    finish(status == QProcess::NormalExit ? code : -1);
  });
  connect(process, &QProcess::errorOccurred, this, [finish](QProcess::ProcessError error) {
    if (error == QProcess::FailedToStart) {
      finish(-1);
    }
  });
  QTimer::singleShot(kProbeMs, process, [process] { process->kill(); });
  process->start();
}

void ClaudeCodeAgent::check() {
  ++m_generation;
  QString reason;
  m_program = findProgram(&reason);
  if (m_program.isEmpty()) {
    setReadiness(Readiness::Missing, reason);
    return;
  }
  if (m_readiness != Readiness::SigningIn) {
    setReadiness(Readiness::Checking);
  }
  probe({QStringLiteral("--version")}, [this](int code, const QByteArray& output) {
    const QJsonObject version =
        chatRequest({{QStringLiteral("op"), QStringLiteral("claude_version")},
                     {QStringLiteral("output"), QString::fromUtf8(output)}});
    if (code != 0 || version.value(QStringLiteral("version")).isNull()) {
      qInfo().noquote() << QStringLiteral("Chat: Claude Code at %1 did not tell its version (exit %2)")
                               .arg(QDir::toNativeSeparators(m_program))
                               .arg(code);
      setReadiness(Readiness::Missing, tr("Claude Code at %1 did not start.").arg(QDir::toNativeSeparators(m_program)));
      return;
    }
    const QString found = version.value(QStringLiteral("version")).toString();
    if (!version.value(QStringLiteral("ok")).toBool()) {
      qInfo().noquote() << QStringLiteral("Chat: Claude Code %1 is older than %2")
                               .arg(found, version.value(QStringLiteral("minimum")).toString());
      setReadiness(Readiness::Outdated, tr("Claude Code %1 is older than %2, which the chat needs.")
                                            .arg(found, version.value(QStringLiteral("minimum")).toString()));
      return;
    }
    probe({QStringLiteral("auth"), QStringLiteral("status")}, [this, found](int status, const QByteArray& answer) {
      const QJsonObject auth = chatRequest({{QStringLiteral("op"), QStringLiteral("claude_auth")},
                                            {QStringLiteral("exit_code"), status},
                                            {QStringLiteral("output"), QString::fromUtf8(answer)}});
      const bool signedIn = auth.value(QStringLiteral("signed_in")).toBool();
      // The account it names, shown in the agent choice (mitcad#1289).
      m_account = signedIn ? auth.value(QStringLiteral("account")).toString() : QString();
      m_subscription = signedIn ? auth.value(QStringLiteral("subscription")).toString() : QString();
      qInfo().noquote() << QStringLiteral("Chat: Claude Code %1 found%2, %3")
                               .arg(found,
                                    m_place.isEmpty() ? QString() : QStringLiteral(" in %1").arg(m_place),
                                    signedIn ? QStringLiteral("signed in") : QStringLiteral("not signed in"));
      if (signedIn) {
        setReadiness(Readiness::Ready, found);
      } else if (m_signIn == nullptr) {
        setReadiness(Readiness::SignedOut);
      }
    });
  });
}

void ClaudeCodeAgent::signIn() {
  if (m_program.isEmpty() || m_signIn != nullptr) {
    return;
  }
  // Claude Code's own sign-in: it opens the browser and keeps what it gets.
  m_signIn = new QProcess(this);
  m_signIn->setProgram(m_program);
  m_signIn->setArguments({QStringLiteral("auth"), QStringLiteral("login")});
  m_signIn->setProcessChannelMode(QProcess::MergedChannels);
  m_signIn->setStandardInputFile(QProcess::nullDevice());
  const QString folder = agentWorkDirectory();
  if (!folder.isEmpty() && QDir().mkpath(folder)) {
    m_signIn->setWorkingDirectory(folder);
  }
  connect(m_signIn, &QProcess::readyReadStandardOutput, this, [this] {
    // The address it asks the user to open, in case the browser did not
    // open: shown in the panel.
    static const QRegularExpression address(QStringLiteral("https://[^\\s\"'<>]+"));
    const QString text = QString::fromUtf8(m_signIn->readAllStandardOutput());
    const QRegularExpressionMatch match = address.match(text);
    if (match.hasMatch()) {
      setReadiness(Readiness::SigningIn, match.captured(0));
    }
  });
  const auto ended = [this] {
    if (m_signIn == nullptr) {
      return;
    }
    m_signIn->deleteLater();
    m_signIn = nullptr;
    qInfo().noquote() << QStringLiteral("Chat: Claude Code's sign-in ended");
    setReadiness(Readiness::Checking);
    check();
  };
  connect(m_signIn, &QProcess::finished, this, ended);
  connect(m_signIn, &QProcess::errorOccurred, this, [ended](QProcess::ProcessError error) {
    if (error == QProcess::FailedToStart) {
      ended();
    }
  });
  qInfo().noquote() << QStringLiteral("Chat: Claude Code's sign-in started");
  setReadiness(Readiness::SigningIn);
  m_signIn->start();
}

bool ClaudeCodeAgent::start(const Start& start, QString* error) {
  if (running()) {
    return true;
  }
  if (m_program.isEmpty()) {
    m_program = findProgram(error);
    if (m_program.isEmpty()) {
      return false;
    }
  }
  const QString data = chatDataDirectory();
  const QString guidanceFile = QDir(data).absoluteFilePath(QStringLiteral("modeling-guidance.md"));
  const QJsonObject answer = chatRequest({{QStringLiteral("op"), QStringLiteral("claude_arguments")},
                                         {QStringLiteral("guidance_file"), guidanceFile},
                                         {QStringLiteral("session"), start.session},
                                         {QStringLiteral("resume"), start.resume},
                                         {QStringLiteral("bridge"), start.bridge},
                                         {QStringLiteral("instance"), start.instance},
                                         {QStringLiteral("chat"), start.chat},
                                         {QStringLiteral("model"), start.model},
                                         {QStringLiteral("effort"), start.effort}});
  if (answer.contains(QStringLiteral("error"))) {
    if (error != nullptr) {
      *error = answer.value(QStringLiteral("error")).toString();
    }
    return false;
  }
  QStringList arguments;
  for (const QJsonValue& argument : answer.value(QStringLiteral("arguments")).toArray()) {
    arguments << argument.toString();
  }
  const QString folder = workFolder(error);
  if (folder.isEmpty()) {
    return false;
  }
  const QByteArray guidance = answer.value(QStringLiteral("guidance")).toString().toUtf8();
  QSaveFile instructions(guidanceFile);
  if (data.isEmpty() || !QDir().mkpath(data) || guidance.isEmpty() || !instructions.open(QIODevice::WriteOnly) ||
      instructions.write(guidance) != guidance.size() || !instructions.commit()) {
    if (error != nullptr) {
      *error = tr("The chat's instructions could not be written.");
    }
    return false;
  }
  m_steeringSupported = false;
  m_interruptReceipts = false;
  m_pendingSteering.clear();
  m_interrupt.clear();
  m_stoppedTurn = {};
  return startProgram("claude", m_program, arguments, folder,
                      QStringLiteral("Chat: Claude Code started (%1 session %2)")
                          .arg(start.resume ? QStringLiteral("resuming") : QStringLiteral("new"), start.session),
                      error);
}

bool ClaudeCodeAgent::send(const Message& message, QString* error) {
  return submit(message, {}, error);
}

bool ClaudeCodeAgent::steer(const QString& id, const Message& message) {
  if (!running() || !m_steeringSupported || !m_pendingSteering.isEmpty() || m_stopping) {
    return false;
  }
  m_pendingSteering = id;
  QString error;
  if (!submit(message, id, &error)) {
    confirmSteering(QStringLiteral("uncertain"), error);
  }
  return true;
}

bool ClaudeCodeAgent::submit(const Message& message, const QString& id, QString* error) {
  if (!running()) {
    if (error != nullptr) {
      *error = tr("Claude Code is not running.");
    }
    return false;
  }
  const QJsonObject answer = chatRequest({{QStringLiteral("op"), QStringLiteral("claude_message")},
                                         {QStringLiteral("text"), message.text},
                                         {QStringLiteral("steering_id"), id},
                                         {QStringLiteral("context"), message.context},
                                         {QStringLiteral("handoff"), message.handoff},
                                         {QStringLiteral("images"), picturesOf(message)}});
  if (answer.contains(QStringLiteral("error"))) {
    if (error != nullptr) {
      *error = answer.value(QStringLiteral("error")).toString();
    }
    return false;
  }
  const QByteArray line = answer.value(QStringLiteral("line")).toString().toUtf8();
  if (m_process->write(line) != line.size()) {
    if (error != nullptr) {
      *error = tr("The message could not be given to Claude Code.");
    }
    return false;
  }
  return true;
}

void ClaudeCodeAgent::handle(const QJsonArray& events) {
  QProcess* const reading = m_process;
  for (const QJsonValue& value : events) {
    handleOutput(value.toObject());
    if (m_process != reading) {
      return; // the conversation was ended meanwhile
    }
  }
}

void ClaudeCodeAgent::confirmSteering(const QString& state, const QString& text) {
  if (m_pendingSteering.isEmpty()) {
    return;
  }
  const QString id = std::exchange(m_pendingSteering, {});
  emit panelEvent({{QStringLiteral("kind"), QStringLiteral("steering")}, {QStringLiteral("id"), id},
                   {QStringLiteral("state"), state}, {QStringLiteral("text"), text}});
}

void ClaudeCodeAgent::finishStop() {
  if (m_stoppedTurn.isEmpty() || !m_interrupt.isEmpty()) {
    return;
  }
  m_stopTimer->stop();
  m_stopping = false;
  const QJsonObject turn = std::exchange(m_stoppedTurn, {});
  emit panelEvent(turn);
}

void ClaudeCodeAgent::handleOutput(const QJsonObject& item) {
  const QString kind = item.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("init")) {
    const QJsonArray capabilities = item.value(QStringLiteral("capabilities")).toArray();
    m_interruptReceipts = capabilities.contains(QStringLiteral("interrupt_receipt_v1")) &&
                          capabilities.contains(QStringLiteral("interrupt_cancel_queued_v1"));
    m_steeringSupported = m_interruptReceipts && capabilities.contains(QStringLiteral("msg_lifecycle_v1"));
  } else if (kind == QStringLiteral("steering")) {
    if (item.value(QStringLiteral("id")).toString() == m_pendingSteering) {
      confirmSteering(QStringLiteral("accepted"));
    }
    return;
  } else if (kind == QStringLiteral("interrupt_receipt")) {
    if (m_interrupt.isEmpty() || item.value(QStringLiteral("id")).toString() != m_interrupt) {
      return;
    }
    m_interrupt.clear();
    const QJsonArray cancelled = item.value(QStringLiteral("cancelled")).toArray();
    const QJsonArray stillQueued = item.value(QStringLiteral("still_queued")).toArray();
    if (cancelled.contains(m_pendingSteering) && !stillQueued.contains(m_pendingSteering)) {
      confirmSteering(QStringLiteral("paused"));
    } else if (!m_pendingSteering.isEmpty()) {
      confirmSteering(QStringLiteral("uncertain"), tr("Claude Code did not confirm cancellation of the correction."));
      emit panelEvent({{QStringLiteral("kind"), QStringLiteral("status")},
                       {QStringLiteral("subtype"), QStringLiteral("interrupt_failed")}});
      m_process->kill();
      return;
    }
    if (!item.value(QStringLiteral("success")).toBool() && m_stoppedTurn.isEmpty()) {
      emit panelEvent({{QStringLiteral("kind"), QStringLiteral("status")},
                       {QStringLiteral("subtype"), QStringLiteral("interrupt_failed")}});
    }
    finishStop();
    return;
  } else if (kind == QStringLiteral("turn_end") && m_stopping) {
    m_stoppedTurn = item;
    finishStop();
    return;
  }
  emit panelEvent(item);
}

void ClaudeCodeAgent::ending() {
  if (!m_interrupt.isEmpty()) {
    emit panelEvent({{QStringLiteral("kind"), QStringLiteral("status")},
                     {QStringLiteral("subtype"), QStringLiteral("interrupt_failed")}});
  }
  confirmSteering(QStringLiteral("uncertain"), tr("Claude Code ended before confirming the correction."));
}

void ClaudeCodeAgent::stop() {
  if (!running()) {
    return;
  }
  m_stopping = true;
  if (m_interruptReceipts) {
    m_interrupt = QUuid::createUuid().toString(QUuid::WithoutBraces);
    const QJsonObject interrupt{{QStringLiteral("type"), QStringLiteral("control_request")},
                                {QStringLiteral("request_id"), m_interrupt},
                                {QStringLiteral("request"), QJsonObject{
                                    {QStringLiteral("subtype"), QStringLiteral("interrupt")},
                                    {QStringLiteral("cancel_queued"), true}}}};
    QByteArray line = QJsonDocument(interrupt).toJson(QJsonDocument::Compact);
    line += '\n';
    m_stopTimer->start(kStopMs);
    if (m_process->write(line) != line.size()) {
      m_process->kill();
    }
    return;
  }
#ifdef Q_OS_WIN
  // No console Ctrl+C reaches a program started without a console of its
  // own: the process ends, and the next message resumes its session.
  qInfo().noquote() << QStringLiteral("Chat: stopping Claude Code (ending the process)");
  m_process->kill();
#else
  // SIGINT ends Claude Code's running turn.
  qInfo().noquote() << QStringLiteral("Chat: stopping Claude Code (SIGINT)");
  ::kill(static_cast<pid_t>(m_process->processId()), SIGINT);
  m_stopTimer->start(kStopMs);
#endif
}

} // namespace mitcad::agent
