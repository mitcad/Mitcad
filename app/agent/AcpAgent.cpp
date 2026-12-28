// SPDX-License-Identifier: MIT
#include "AcpAgent.hpp"

#include <algorithm>
#include <memory>

#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QTimer>
#include <QtLogging>

#include "../mcp/AssistantSetup.hpp"
#include "../mcp/LogNames.hpp"
#include "ChatLogic.hpp"
#include "ChatSettings.hpp"

namespace mitcad::agent {
namespace {

// The most a command may write before it answers the handshake.
constexpr qsizetype kMaxHandshake = 1024 * 1024;
constexpr int kHandshakeMs = 20000;
// The models the agent offered last ("id\tname" each), and the command
// line they belong to.
const char* const kModelsKey = "chat/models/acp";
const char* const kModelsCommandKey = "chat/models/acp-command";
// The effort levels of its thought_level option, as it told them last
// ("id\tname" each; mitcad#3311), for the same command line.
const char* const kEffortsKey = "chat/models/acp-efforts";

QString commandLine() { return customAgentCommand() + QLatin1Char('\n') + customAgentArguments(); }

} // namespace

AcpAgent::AcpAgent(QObject* parent)
    : ProgramAgent({QStringLiteral("the custom command"), QStringLiteral("Custom command"), QStringLiteral("prompt")},
                   parent) {
  // The models it offered last, before it runs again: only for the same
  // command line.
  const QSettings settings;
  if (settings.value(QLatin1String(kModelsCommandKey)).toString() == commandLine()) {
    for (const QString& entry : settings.value(QLatin1String(kModelsKey)).toStringList()) {
      const QStringList parts = entry.split(QLatin1Char('\t'));
      if (!parts.isEmpty() && !parts.first().isEmpty()) {
        m_models.append(Model{parts.first(), parts.size() > 1 ? parts.at(1) : parts.first()});
      }
    }
    // Its effort levels likewise (mitcad#3311).
    for (const QString& entry : settings.value(QLatin1String(kEffortsKey)).toStringList()) {
      const QStringList parts = entry.split(QLatin1Char('\t'));
      if (!parts.isEmpty() && !parts.first().isEmpty()) {
        m_efforts.append(Effort{parts.first(), parts.size() > 1 ? parts.at(1) : parts.first()});
      }
    }
  }
}

AcpAgent::~AcpAgent() {
  if (m_probe != nullptr) {
    m_probe->disconnect(this);
    m_probe->kill();
    m_probe->waitForFinished(1000);
  }
}

AcpAgent::Command AcpAgent::command() const {
  Command found;
  const QString given = customAgentCommand();
  if (given.isEmpty()) {
    found.reason = tr("No command is set for the custom agent: set it in Preferences.");
    return found;
  }
  const QJsonObject split = chatRequest({{QStringLiteral("op"), QStringLiteral("acp_command")},
                                         {QStringLiteral("command"), given},
                                         {QStringLiteral("arguments"), customAgentArguments()}});
  if (split.contains(QStringLiteral("error"))) {
    found.reason = tr("The custom command cannot be used: %1.").arg(split.value(QStringLiteral("error")).toString());
    return found;
  }
  const QString written = split.value(QStringLiteral("program")).toString();
  QString program;
  if (written.contains(QLatin1Char('/')) || written.contains(QLatin1Char('\\'))) {
    // A path: used as it is.
    const QFileInfo file(QDir::cleanPath(QDir::fromNativeSeparators(written)));
    if (file.isFile() && file.isExecutable()) {
      program = file.absoluteFilePath();
    }
  } else {
    // A name: looked for as an assistant's program is (PATH and the usual
    // folders of a user's installations).
    program = mcp::assistantExecutable(written);
  }
  if (program.isEmpty()) {
    found.reason = tr("The custom command %1 was not found.").arg(QDir::toNativeSeparators(written));
    return found;
  }
#ifdef Q_OS_WIN
  // A launcher script's arguments would go through cmd.exe's own quoting;
  // the command must be the agent's program itself.
  const QString suffix = QFileInfo(program).suffix().toLower();
  if (suffix == QStringLiteral("cmd") || suffix == QStringLiteral("bat") || suffix == QStringLiteral("ps1")) {
    found.reason = tr("The custom command %1 is a launcher script; set the agent's program itself.")
                       .arg(QDir::toNativeSeparators(program));
    return found;
  }
#endif
  found.program = program;
  for (const QJsonValue& argument : split.value(QStringLiteral("arguments")).toArray()) {
    found.arguments << argument.toString();
  }
  return found;
}

QString AcpAgent::signature(const Command& found) {
  const QFileInfo file(found.program);
  return QStringList{found.program, found.arguments.join(QLatin1Char('\n')),
                     file.lastModified().toString(Qt::ISODateWithMs), QString::number(file.size())}
      .join(QLatin1Char('\n'));
}

bool AcpAgent::installedNow() const {
  if (!customAgentEnabled()) {
    return false;
  }
  const Command found = command();
  return !found.program.isEmpty() && signature(found) != m_failed;
}

void AcpAgent::setReadiness(Readiness readiness, const QString& detail) {
  if (readiness == m_readiness && detail == m_detail) {
    return;
  }
  m_readiness = readiness;
  m_detail = detail;
  emit readinessChanged();
}

void AcpAgent::check() {
  ++m_generation;
  if (m_probe != nullptr) {
    QProcess* previous = m_probe;
    m_probe = nullptr;
    previous->disconnect(this);
    discard(previous);
  }
  const Command found = command();
  if (found.program.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Chat: the custom command cannot start: %1").arg(logname::text(found.reason));
    setReadiness(Readiness::Missing, found.reason);
    return;
  }
  const QString key = signature(found);
  if (key == m_passed && m_readiness == Readiness::Ready) {
    return;
  }
  setReadiness(Readiness::Checking);
  probe(found, key);
}

void AcpAgent::probe(const Command& found, const QString& key) {
  auto* process = new QProcess(this);
  m_probe = process;
  process->setProgram(found.program);
  process->setArguments(found.arguments);
  process->setProcessChannelMode(QProcess::SeparateChannels);
  const QString folder = agentWorkDirectory();
  if (!folder.isEmpty() && QDir().mkpath(folder)) {
    process->setWorkingDirectory(folder);
  }
  const QString program = found.program;
  // The state line names the command as it was set.
  const QString shown = customAgentCommand();
  const auto output = std::make_shared<QByteArray>();
  const auto errors = std::make_shared<QByteArray>();
  connect(process, &QProcess::readyReadStandardOutput, this, [this, process, key, program, shown, output] {
    *output += process->readAllStandardOutput();
    if (output->size() > kMaxHandshake) {
      finishProbe(process, key, program, shown, false, tr("it wrote more than %1 bytes without answering").arg(kMaxHandshake));
      return;
    }
    const QJsonObject answer = chatRequest({{QStringLiteral("op"), QStringLiteral("acp_handshake_answer")},
                                            {QStringLiteral("output"), QString::fromUtf8(*output)}});
    const QString state = answer.value(QStringLiteral("state")).toString();
    if (state == QStringLiteral("ok")) {
      // Whether it takes pictures (mitcad#3312), for the panel's warning.
      if (process == m_probe) {
        m_takesPictures = answer.value(QStringLiteral("images")).toBool();
      }
      finishProbe(process, key, program, shown, true, answer.value(QStringLiteral("agent")).toString());
    } else if (state == QStringLiteral("failed")) {
      finishProbe(process, key, program, shown, false, answer.value(QStringLiteral("reason")).toString());
    }
  });
  connect(process, &QProcess::readyReadStandardError, this, [process, errors] {
    keepErrors(*errors, process->readAllStandardError());
  });
  connect(process, &QProcess::finished, this, [this, process, key, program, shown, errors](int code, QProcess::ExitStatus) {
    const QString tail = lastLines(*errors);
    finishProbe(process, key, program, shown, false,
                tail.isEmpty() ? tr("it ended (exit status %1)").arg(code)
                               : tr("it ended (exit status %1): %2").arg(code).arg(tail));
  });
  connect(process, &QProcess::errorOccurred, this, [this, process, key, program, shown](QProcess::ProcessError failure) {
    if (failure == QProcess::FailedToStart) {
      finishProbe(process, key, program, shown, false, process->errorString());
    }
  });
  QTimer::singleShot(kHandshakeMs, process, [this, process, key, program, shown] {
    finishProbe(process, key, program, shown, false, tr("no answer in %1 s").arg(kHandshakeMs / 1000));
  });
  qInfo().noquote() << QStringLiteral("Chat: the custom command %1 asked for the Agent Client Protocol handshake")
                           .arg(QDir::toNativeSeparators(program));
  process->start();
  const QByteArray line =
      chatRequest({{QStringLiteral("op"), QStringLiteral("acp_handshake")}}).value(QStringLiteral("line")).toString().toUtf8();
  process->write(line);
}

void AcpAgent::finishProbe(QProcess* process, const QString& key, const QString& program, const QString& shown, bool ok,
                           const QString& text) {
  if (process != m_probe) {
    return;
  }
  m_probe = nullptr;
  process->disconnect(this);
  discard(process);
  if (ok) {
    m_passed = key;
    m_failed.clear();
    qInfo().noquote() << QStringLiteral("Chat: the custom command %1 answered the Agent Client Protocol handshake (%2)")
                             .arg(QDir::toNativeSeparators(program), text);
    setReadiness(Readiness::Ready, text);
    return;
  }
  m_failed = key;
  m_passed.clear();
  qInfo().noquote() << QStringLiteral("Chat: the custom command %1 did not answer the Agent Client Protocol handshake: %2")
                           .arg(QDir::toNativeSeparators(program), logname::text(text));
  setReadiness(Readiness::Missing, tr("%1 did not answer the Agent Client Protocol handshake: %2.").arg(shown, text));
}

QString AcpAgent::privacyNotice() const {
  const QString given = customAgentCommand();
  return tr("What you write here, the selection, the open comments, pictures of the view and the pictures you attach go "
            "to the custom command %1, and to wherever it sends them. The agent changes this design through MitCad's "
            "tools.")
      .arg(given.isEmpty() ? name() : given);
}

QString AcpAgent::accountHelp() const {
  return tr("Sign in again with the custom command's own tools, in a terminal, using an account allowed to use it; "
            "MitCad does not sign in for it. Ask your administrator about access, or check billing and wait for a credit "
            "or rate limit to reset. Then choose Check again. The check sends one short request without your design or "
            "conversation; account usage may apply. New Conversation (+) starts a fresh process.");
}

bool AcpAgent::tell(const QJsonObject& request, QString* error) {
  return control(request, tr("The custom command is not running."), error);
}

bool AcpAgent::start(const Start& start, QString* error) {
  if (running()) {
    return true;
  }
  const Command found = command();
  if (found.program.isEmpty()) {
    if (error != nullptr) {
      *error = found.reason;
    }
    return false;
  }
  const QString folder = workFolder(error);
  if (folder.isEmpty()) {
    return false;
  }
  if (!startProgram("acp", found.program, found.arguments, folder,
                    start.resume ? QStringLiteral("Chat: Custom command started (resuming session %1)").arg(start.session)
                                 : QStringLiteral("Chat: Custom command started (new session)"),
                    error)) {
    return false;
  }
  // The handshake and the session: written once the process reads.
  const bool started = tell({{QStringLiteral("op"), QStringLiteral("start")},
                             {QStringLiteral("session"), start.session},
                             {QStringLiteral("resume"), start.resume},
                             {QStringLiteral("bridge"), start.bridge},
                             {QStringLiteral("instance"), start.instance},
                             {QStringLiteral("chat"), start.chat},
                             {QStringLiteral("model"), start.model},
                             {QStringLiteral("handoff"), start.handoff},
                             {QStringLiteral("cwd"), QDir::toNativeSeparators(folder)}},
                            error);
  if (!started) {
    dropProgram();
    return false;
  }
  return true;
}

bool AcpAgent::send(const Message& message, QString* error) {
  return submit(QStringLiteral("message"), QString(), message, error);
}

bool AcpAgent::steer(const QString& id, const Message& message) {
  return submit(QStringLiteral("steer"), id, message, nullptr);
}

bool AcpAgent::submit(const QString& op, const QString& id, const Message& message, QString* error) {
  if (!running()) {
    if (error != nullptr) {
      *error = tr("The custom command is not running.");
    }
    return false;
  }
  return tell({{QStringLiteral("op"), op},
               {QStringLiteral("id"), id},
               {QStringLiteral("text"), message.text},
               {QStringLiteral("context"), message.context},
               {QStringLiteral("handoff"), message.handoff},
               {QStringLiteral("images"), picturesOf(message)},
               {QStringLiteral("effort"), message.effort}},
              error);
}

void AcpAgent::setModels(const QJsonArray& listed) {
  QList<Model> found;
  QStringList kept;
  for (const QJsonValue& value : listed) {
    const QJsonObject model = value.toObject();
    const QString identifier = model.value(QStringLiteral("id")).toString();
    const QString label = model.value(QStringLiteral("name")).toString(identifier);
    if (identifier.isEmpty()) {
      continue;
    }
    found.append(Model{identifier, label});
    kept << identifier + QLatin1Char('\t') + label;
  }
  QSettings settings;
  settings.setValue(QLatin1String(kModelsKey), kept);
  settings.setValue(QLatin1String(kModelsCommandKey), commandLine());
  qInfo().noquote() << QStringLiteral("Chat: the custom command offers %1 model(s)").arg(found.size());
  m_models = found;
  emit modelsChanged();
}

void AcpAgent::setEfforts(const QJsonArray& listed) {
  QList<Effort> found;
  QStringList kept;
  for (const QJsonValue& value : listed) {
    const QJsonObject level = value.toObject();
    const QString identifier = level.value(QStringLiteral("id")).toString();
    const QString label = level.value(QStringLiteral("name")).toString(identifier);
    if (identifier.isEmpty()) {
      continue;
    }
    found.append(Effort{identifier, label});
    kept << identifier + QLatin1Char('\t') + label;
  }
  QSettings settings;
  settings.setValue(QLatin1String(kEffortsKey), kept);
  settings.setValue(QLatin1String(kModelsCommandKey), commandLine());
  const bool changed = found.size() != m_efforts.size() ||
                       !std::equal(found.cbegin(), found.cend(), m_efforts.cbegin(), [](const Effort& a, const Effort& b) {
                         return a.id == b.id && a.name == b.name;
                       });
  m_efforts = found;
  if (changed) {
    qInfo().noquote() << QStringLiteral("Chat: the custom command offers %1 effort level(s)").arg(found.size());
    emit modelsChanged();
  }
}

void AcpAgent::handle(const QJsonArray& events) {
  QProcess* const reading = m_process;
  for (const QJsonValue& value : events) {
    if (m_process != reading || m_process == nullptr) {
      return; // the conversation was ended meanwhile
    }
    const QJsonObject item = value.toObject();
    const QString kind = item.value(QStringLiteral("kind")).toString();
    if (carryOut(item)) {
      continue;
    }
    if (kind == QStringLiteral("models")) {
      setModels(item.value(QStringLiteral("models")).toArray());
      continue;
    }
    if (kind == QStringLiteral("efforts")) {
      // Its levels kept here; the level it reports goes to the panel.
      setEfforts(item.value(QStringLiteral("efforts")).toArray());
    }
    if (kind == QStringLiteral("turn_end")) {
      m_stopTimer->stop();
      m_stopping = false;
    }
    if (kind == QStringLiteral("init") && item.contains(QStringLiteral("images"))) {
      m_takesPictures = item.value(QStringLiteral("images")).toBool();
    }
    emit panelEvent(item);
  }
}

void AcpAgent::stop() {
  if (!running()) {
    return;
  }
  m_stopping = true;
  qInfo().noquote() << QStringLiteral("Chat: stopping the custom command (session/cancel)");
  m_stopTimer->start(kStopMs);
  QString error;
  if (!tell({{QStringLiteral("op"), QStringLiteral("interrupt")}}, &error)) {
    qInfo().noquote() << QStringLiteral("Chat: the custom command's prompt could not be cancelled (%1); ending it")
                             .arg(logname::text(error));
    emit panelEvent({{QStringLiteral("kind"), QStringLiteral("status")},
                     {QStringLiteral("subtype"), QStringLiteral("interrupt_failed")}});
    m_process->kill();
  }
}

} // namespace mitcad::agent
