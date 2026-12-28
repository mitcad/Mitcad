// SPDX-License-Identifier: MIT
#include "CodexAgent.hpp"

#include <memory>
#include <utility>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSettings>
#include <QTimer>
#include <QtLogging>

#include "../mcp/AssistantSetup.hpp"
#include "../mcp/LogNames.hpp"
#include "ChatLogic.hpp"
#include "ChatSettings.hpp"

namespace mitcad::agent {
namespace {

constexpr int kProbeMs = 20000;
// The settings key of the models Codex offered last ("id\tname" each).
const char* const kModelsKey = "chat/models/codex";

// The most of the user's Codex configuration read for its MCP servers
// (mitcad#5208).
constexpr qint64 kMaxUserConfig = 1024 * 1024;

// The user's Codex configuration (CODEX_HOME's config.toml, the one Codex
// reads): the chat's thread turns off the MCP servers it names
// (mitcad#5208). Empty when there is none or it is too large.
QString userCodexConfiguration() {
  QFile file(mcp::codexConfigurationPath());
  if (!file.open(QIODevice::ReadOnly) || file.size() > kMaxUserConfig) {
    return {};
  }
  return QString::fromUtf8(file.read(kMaxUserConfig));
}

} // namespace

CodexAgent::CodexAgent(QObject* parent)
    : ProgramAgent({QStringLiteral("Codex"), QStringLiteral("Codex"), QStringLiteral("turn")}, parent) {
  // The models it offered last, before it runs again; with their effort
  // levels and whether it is the default model (mitcad#3311), when kept.
  for (const QString& entry : QSettings().value(QLatin1String(kModelsKey)).toStringList()) {
    const QStringList parts = entry.split(QLatin1Char('\t'));
    if (!parts.isEmpty() && !parts.first().isEmpty()) {
      m_models.append(Model{parts.first(), parts.size() > 1 ? parts.at(1) : parts.first()});
      if (parts.size() > 3) {
        if (parts.at(2) == QStringLiteral("1")) {
          m_defaultModel = parts.first();
        }
        m_efforts.insert(parts.first(), parts.at(3).split(QLatin1Char(','), Qt::SkipEmptyParts));
      }
    }
  }
}

QList<ChatAgent::Effort> CodexAgent::efforts(const QString& model) const {
  // Codex's own names, unchanged (low, medium, high, xhigh, ...).
  QList<Effort> found;
  for (const QString& level : m_efforts.value(model.isEmpty() ? m_defaultModel : model)) {
    found.append(Effort{level, level});
  }
  return found;
}

CodexAgent::~CodexAgent() {
  if (m_signIn != nullptr) {
    m_signIn->disconnect(this);
  }
}

QString CodexAgent::findProgram(QString* reason) const {
  const QString program = mcp::assistantExecutable(QStringLiteral("codex"));
  if (program.isEmpty()) {
    return QString();
  }
#ifdef Q_OS_WIN
  // An npm installation's launcher script: its arguments would go through
  // cmd.exe's own quoting. The native program its package carries is
  // started instead, when it is there.
  const QFileInfo found(program);
  const QString suffix = found.suffix().toLower();
  if (suffix == QStringLiteral("cmd") || suffix == QStringLiteral("bat") || suffix == QStringLiteral("ps1")) {
    const QDir package(found.dir().filePath(QStringLiteral("node_modules/@openai/codex/vendor")));
    for (const QString& target : {QStringLiteral("x86_64-pc-windows-msvc"), QStringLiteral("aarch64-pc-windows-msvc")}) {
      for (const QString& name : {QStringLiteral("codex/codex.exe"), QStringLiteral("codex.exe")}) {
        const QFileInfo native(package.filePath(target + QLatin1Char('/') + name));
        if (native.isFile() && native.isExecutable()) {
          return native.canonicalFilePath();
        }
      }
    }
    if (reason != nullptr) {
      *reason = tr("Only an npm launcher of Codex (%1) was found, without its native program.").arg(found.fileName());
    }
    return QString();
  }
#else
  Q_UNUSED(reason);
#endif
  return program;
}

bool CodexAgent::installedNow() const { return !findProgram(nullptr).isEmpty(); }

QString CodexAgent::signedOutText() const {
  return tr("Codex is not signed in: sign in here, or run codex logout, then codex login in a terminal.");
}

QList<QStringList> CodexAgent::signInAgainCommands() const {
  // The executable the chat runs (the one checked last), else the one it
  // would find now.
  const QString program = QDir::toNativeSeparators(m_program.isEmpty() ? findProgram(nullptr) : m_program);
  if (program.isEmpty()) {
    return {};
  }
  return {{program, QStringLiteral("logout")}, {program, QStringLiteral("login")}};
}

void CodexAgent::setReadiness(Readiness readiness, const QString& detail) {
  if (readiness == m_readiness && detail == m_detail) {
    return;
  }
  m_readiness = readiness;
  m_detail = detail;
  emit readinessChanged();
}

void CodexAgent::probe(const QStringList& arguments, std::function<void(int code, const QByteArray& output)> done) {
  auto* process = new QProcess(this);
  process->setProgram(m_program);
  process->setArguments(arguments);
  // `codex login status` may say it on either channel.
  process->setProcessChannelMode(QProcess::MergedChannels);
  process->setStandardInputFile(QProcess::nullDevice());
  const QString folder = agentWorkDirectory();
  if (!folder.isEmpty() && QDir().mkpath(folder)) {
    process->setWorkingDirectory(folder);
  }
  const int generation = m_generation;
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
  connect(process, &QProcess::errorOccurred, this, [finish](QProcess::ProcessError failure) {
    if (failure == QProcess::FailedToStart) {
      finish(-1);
    }
  });
  QTimer::singleShot(kProbeMs, process, [process] { process->kill(); });
  process->start();
}

void CodexAgent::check() {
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
    const QJsonObject version = chatRequest(
        {{QStringLiteral("op"), QStringLiteral("codex_version")}, {QStringLiteral("output"), QString::fromUtf8(output)}});
    if (code != 0 || version.value(QStringLiteral("version")).isNull()) {
      qInfo().noquote() << QStringLiteral("Chat: Codex at %1 did not tell its version (exit %2)")
                               .arg(QDir::toNativeSeparators(m_program))
                               .arg(code);
      setReadiness(Readiness::Missing, tr("Codex at %1 did not start.").arg(QDir::toNativeSeparators(m_program)));
      return;
    }
    const QString found = version.value(QStringLiteral("version")).toString();
    if (!version.value(QStringLiteral("ok")).toBool()) {
      qInfo().noquote() << QStringLiteral("Chat: Codex %1 is older than %2")
                               .arg(found, version.value(QStringLiteral("minimum")).toString());
      setReadiness(Readiness::Outdated, tr("Codex %1 is older than %2, which the chat needs.")
                                            .arg(found, version.value(QStringLiteral("minimum")).toString()));
      return;
    }
    probe({QStringLiteral("login"), QStringLiteral("status")}, [this, found](int status, const QByteArray& answer) {
      const QJsonObject auth = chatRequest({{QStringLiteral("op"), QStringLiteral("codex_auth")},
                                            {QStringLiteral("exit_code"), status},
                                            {QStringLiteral("output"), QString::fromUtf8(answer)}});
      const bool signedIn = auth.value(QStringLiteral("signed_in")).toBool();
      qInfo().noquote() << QStringLiteral("Chat: Codex %1 found, %2")
                               .arg(found, signedIn ? QStringLiteral("signed in") : QStringLiteral("not signed in"));
      if (signedIn) {
        setReadiness(Readiness::Ready, found);
      } else if (m_signIn == nullptr) {
        setReadiness(Readiness::SignedOut);
      }
    });
  });
}

void CodexAgent::signIn() {
  if (m_program.isEmpty() || m_signIn != nullptr) {
    return;
  }
  // Codex's own sign-in: it opens the browser and keeps what it gets.
  m_signIn = new QProcess(this);
  m_signIn->setProgram(m_program);
  m_signIn->setArguments({QStringLiteral("login")});
  m_signIn->setProcessChannelMode(QProcess::MergedChannels);
  m_signIn->setStandardInputFile(QProcess::nullDevice());
  const QString folder = agentWorkDirectory();
  if (!folder.isEmpty() && QDir().mkpath(folder)) {
    m_signIn->setWorkingDirectory(folder);
  }
  connect(m_signIn, &QProcess::readyReadStandardOutput, this, [this] {
    // The address it asks the user to open, in case the browser did not
    // open: shown in the panel (not its local callback address).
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
    qInfo().noquote() << QStringLiteral("Chat: Codex's sign-in ended");
    setReadiness(Readiness::Checking);
    check();
  };
  connect(m_signIn, &QProcess::finished, this, ended);
  connect(m_signIn, &QProcess::errorOccurred, this, [ended](QProcess::ProcessError failure) {
    if (failure == QProcess::FailedToStart) {
      ended();
    }
  });
  qInfo().noquote() << QStringLiteral("Chat: Codex's sign-in started");
  setReadiness(Readiness::SigningIn);
  m_signIn->start();
}

bool CodexAgent::tell(const QJsonObject& request, QString* error) {
  return control(request, tr("Codex is not running."), error);
}

bool CodexAgent::start(const Start& start, QString* error) {
  if (running()) {
    return true;
  }
  if (m_program.isEmpty()) {
    m_program = findProgram(error);
    if (m_program.isEmpty()) {
      return false;
    }
  }
  const QString folder = workFolder(error);
  if (folder.isEmpty()) {
    return false;
  }
  const QJsonObject command = chatRequest({{QStringLiteral("op"), QStringLiteral("codex_arguments")}});
  QStringList arguments;
  for (const QJsonValue& argument : command.value(QStringLiteral("arguments")).toArray()) {
    arguments << argument.toString();
  }
  if (!startProgram("codex", m_program, arguments, folder,
                    start.resume ? QStringLiteral("Chat: Codex started (resuming thread %1)").arg(start.session)
                                 : QStringLiteral("Chat: Codex started (new thread)"),
                    error)) {
    return false;
  }
  // The handshake and the thread: written once the process reads.
  const bool started = tell({{QStringLiteral("op"), QStringLiteral("start")},
                             {QStringLiteral("session"), start.session},
                             {QStringLiteral("resume"), start.resume},
                             {QStringLiteral("bridge"), start.bridge},
                             {QStringLiteral("instance"), start.instance},
                             {QStringLiteral("chat"), start.chat},
                             {QStringLiteral("model"), start.model},
                             {QStringLiteral("handoff"), start.handoff},
                             // Its MCP servers stay out of the thread (mitcad#5208).
                             {QStringLiteral("codex_config"), userCodexConfiguration()},
                             {QStringLiteral("cwd"), QDir::toNativeSeparators(folder)}},
                            error);
  if (!started) {
    dropProgram();
    return false;
  }
  return true;
}

bool CodexAgent::send(const Message& message, QString* error) {
  return submit(QStringLiteral("message"), QString(), message, error);
}

bool CodexAgent::steer(const QString& id, const Message& message) {
  return submit(QStringLiteral("steer"), id, message, nullptr);
}

bool CodexAgent::submit(const QString& op, const QString& id, const Message& message, QString* error) {
  if (!running()) {
    if (error != nullptr) {
      *error = tr("Codex is not running.");
    }
    return false;
  }
  return tell({{QStringLiteral("op"), op},
               {QStringLiteral("id"), id},
               {QStringLiteral("text"), message.text},
               {QStringLiteral("context"), message.context},
               {QStringLiteral("handoff"), message.handoff},
               {QStringLiteral("images"), picturesOf(message)},
               {QStringLiteral("effort"), message.effort},
               {QStringLiteral("restore_effort"), message.restoreEffort}},
              error);
}

void CodexAgent::setModels(const QJsonArray& listed) {
  QList<Model> found;
  QHash<QString, QStringList> efforts;
  QString defaultModel;
  QStringList kept;
  for (const QJsonValue& value : listed) {
    const QJsonObject model = value.toObject();
    const QString identifier = model.value(QStringLiteral("id")).toString();
    const QString label = model.value(QStringLiteral("name")).toString(identifier);
    if (identifier.isEmpty()) {
      continue;
    }
    found.append(Model{identifier, label});
    QStringList levels;
    for (const QJsonValue& level : model.value(QStringLiteral("efforts")).toArray()) {
      if (!level.toString().isEmpty()) {
        levels << level.toString();
      }
    }
    efforts.insert(identifier, levels);
    const bool isDefault = model.value(QStringLiteral("default")).toBool();
    if (isDefault) {
      defaultModel = identifier;
    }
    // "id\tname\tdefault\tlevels": the levels are names without commas.
    kept << QStringList{identifier, label, isDefault ? QStringLiteral("1") : QStringLiteral("0"),
                        levels.join(QLatin1Char(','))}
                .join(QLatin1Char('\t'));
  }
  QSettings().setValue(QLatin1String(kModelsKey), kept);
  qInfo().noquote() << QStringLiteral("Chat: Codex offers %1 model(s)").arg(found.size());
  m_models = found;
  m_efforts = efforts;
  m_defaultModel = defaultModel;
  emit modelsChanged();
}

void CodexAgent::handle(const QJsonArray& events) {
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
    if (kind == QStringLiteral("turn_end")) {
      m_stopTimer->stop();
      m_stopping = false;
    }
    emit panelEvent(item);
  }
}

void CodexAgent::stop() {
  if (!running()) {
    return;
  }
  m_stopping = true;
  qInfo().noquote() << QStringLiteral("Chat: stopping Codex (turn/interrupt)");
  m_stopTimer->start(kStopMs);
  QString error;
  if (!tell({{QStringLiteral("op"), QStringLiteral("interrupt")}}, &error)) {
    qInfo().noquote() << QStringLiteral("Chat: Codex's turn could not be interrupted (%1); ending it")
                             .arg(logname::text(error));
    emit panelEvent({{QStringLiteral("kind"), QStringLiteral("status")},
                     {QStringLiteral("subtype"), QStringLiteral("interrupt_failed")}});
    m_process->kill();
  }
}

} // namespace mitcad::agent
