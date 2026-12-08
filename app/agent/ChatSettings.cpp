// SPDX-License-Identifier: MIT
#include "ChatSettings.hpp"

#include <QDir>
#include <QSettings>
#include <QStandardPaths>
#include <QUrl>

namespace mitcad::agent {
namespace {

QString alwaysKey(const QString& agent) { return QStringLiteral("chat/always/") + agent; }

QString folderFrom(const char* variable, QStandardPaths::StandardLocation location, const QString& name) {
  const QString given = qEnvironmentVariable(variable);
  if (!given.isEmpty()) {
    return QDir::cleanPath(QDir(given).absolutePath());
  }
  const QString data = QStandardPaths::writableLocation(location);
  // Never relative to the working directory, which may be a project's.
  return data.isEmpty() ? QString() : QDir(data).filePath(name);
}

} // namespace

QString approvalModeKey(ApprovalMode mode) {
  switch (mode) {
  case ApprovalMode::Ask: return QStringLiteral("ask");
  case ApprovalMode::ModelEdits: return QStringLiteral("model");
  case ApprovalMode::Everything: return QStringLiteral("all");
  }
  return QStringLiteral("model");
}

ApprovalMode approvalModeFromKey(const QString& key) {
  if (key == QStringLiteral("ask")) {
    return ApprovalMode::Ask;
  }
  if (key == QStringLiteral("all")) {
    return ApprovalMode::Everything;
  }
  return ApprovalMode::ModelEdits;
}

ChatSettings ChatSettings::load() {
  const QSettings settings;
  ChatSettings chosen;
  chosen.agent = settings.value(QStringLiteral("chat/agent"), chosen.agent).toString();
  chosen.approvals = approvalModeFromKey(settings.value(QStringLiteral("chat/approvals")).toString());
  chosen.history = settings.value(QStringLiteral("chat/history"), true).toBool();
  chosen.askBeforeNewConversation = settings.value(QStringLiteral("chat/askBeforeNewConversation"), true).toBool();
  return chosen;
}

void ChatSettings::save() const {
  QSettings settings;
  settings.setValue(QStringLiteral("chat/agent"), agent);
  settings.setValue(QStringLiteral("chat/approvals"), approvalModeKey(approvals));
  settings.setValue(QStringLiteral("chat/history"), history);
  settings.setValue(QStringLiteral("chat/askBeforeNewConversation"), askBeforeNewConversation);
}

QStringList alwaysAllowed(const QString& agent) {
  return QSettings().value(alwaysKey(agent)).toStringList();
}

void allowAlways(const QString& agent, const QString& kind) {
  QSettings settings;
  QStringList kinds = settings.value(alwaysKey(agent)).toStringList();
  if (!kinds.contains(kind)) {
    kinds << kind;
    settings.setValue(alwaysKey(agent), kinds);
  }
}

bool anyAlwaysAllowed() {
  QSettings settings;
  settings.beginGroup(QStringLiteral("chat/always"));
  const QStringList agents = settings.childKeys();
  for (const QString& agent : agents) {
    if (!settings.value(agent).toStringList().isEmpty()) {
      return true;
    }
  }
  return false;
}

void resetAlwaysAllowed() {
  QSettings settings;
  settings.remove(QStringLiteral("chat/always"));
}

QString chatModel(const QString& agent) {
  return QSettings().value(QStringLiteral("chat/model/") + agent).toString();
}

void setChatModel(const QString& agent, const QString& model) {
  QSettings settings;
  if (model.isEmpty()) {
    settings.remove(QStringLiteral("chat/model/") + agent);
  } else {
    settings.setValue(QStringLiteral("chat/model/") + agent, model);
  }
}

namespace {

// A model's name may hold "/", which the settings read as a group.
QString effortKey(const QString& agent, const QString& model) {
  const QString name = model.isEmpty() ? QStringLiteral("~default") : QString::fromLatin1(QUrl::toPercentEncoding(model));
  return QStringLiteral("chat/effort/%1/%2").arg(agent, name);
}

} // namespace

QString chatEffort(const QString& agent, const QString& model) {
  return QSettings().value(effortKey(agent, model)).toString();
}

void setChatEffort(const QString& agent, const QString& model, const QString& effort) {
  QSettings settings;
  if (effort.isEmpty()) {
    settings.remove(effortKey(agent, model));
  } else {
    settings.setValue(effortKey(agent, model), effort);
  }
}

bool privacyNoticeShown(const QString& agent) {
  return QSettings().value(QStringLiteral("chat/notice/") + agent, false).toBool();
}

void setPrivacyNoticeShown(const QString& agent) {
  QSettings().setValue(QStringLiteral("chat/notice/") + agent, true);
}

QString chatDataDirectory() {
  return folderFrom("MITCAD_CHAT_DIR", QStandardPaths::AppDataLocation, QStringLiteral("chat"));
}

QString agentWorkDirectory() {
  return folderFrom("MITCAD_CHAT_AGENT_DIR", QStandardPaths::AppLocalDataLocation, QStringLiteral("chat-agent"));
}

bool apiAgentEnabled(const QString& agent) {
  return QSettings().value(QStringLiteral("chat/api/%1/enabled").arg(agent), false).toBool();
}

void setApiAgentEnabled(const QString& agent, bool enabled) {
  QSettings().setValue(QStringLiteral("chat/api/%1/enabled").arg(agent), enabled);
}

QString apiAgentUrl(const QString& agent, const QString& preset) {
  const QString url = QSettings().value(QStringLiteral("chat/api/%1/url").arg(agent)).toString().trimmed();
  return url.isEmpty() ? preset : url;
}

void setApiAgentUrl(const QString& agent, const QString& url) {
  QSettings settings;
  if (url.trimmed().isEmpty()) {
    settings.remove(QStringLiteral("chat/api/%1/url").arg(agent));
  } else {
    settings.setValue(QStringLiteral("chat/api/%1/url").arg(agent), url.trimmed());
  }
}

int apiRequestTimeout() {
  bool ok = false;
  const int seconds = QSettings().value(QStringLiteral("chat/api/timeout"), kDefaultApiTimeout).toInt(&ok);
  return ok ? qBound(10, seconds, 3600) : kDefaultApiTimeout;
}

void setApiRequestTimeout(int seconds) {
  QSettings().setValue(QStringLiteral("chat/api/timeout"), qBound(10, seconds, 3600));
}

QString apiSessionDirectory() {
  const QString chat = chatDataDirectory();
  return chat.isEmpty() ? QString() : QDir(chat).filePath(QStringLiteral("api-sessions"));
}

bool customAgentEnabled() { return QSettings().value(QStringLiteral("chat/acp/enabled"), false).toBool(); }

void setCustomAgentEnabled(bool enabled) { QSettings().setValue(QStringLiteral("chat/acp/enabled"), enabled); }

QString customAgentCommand() { return QSettings().value(QStringLiteral("chat/acp/command")).toString().trimmed(); }

void setCustomAgentCommand(const QString& command) {
  QSettings settings;
  if (command.trimmed().isEmpty()) {
    settings.remove(QStringLiteral("chat/acp/command"));
  } else {
    settings.setValue(QStringLiteral("chat/acp/command"), command.trimmed());
  }
}

QString customAgentArguments() { return QSettings().value(QStringLiteral("chat/acp/arguments")).toString().trimmed(); }

void setCustomAgentArguments(const QString& arguments) {
  QSettings settings;
  if (arguments.trimmed().isEmpty()) {
    settings.remove(QStringLiteral("chat/acp/arguments"));
  } else {
    settings.setValue(QStringLiteral("chat/acp/arguments"), arguments.trimmed());
  }
}

void resetAgentConnections() {
  QSettings settings;
  settings.remove(QStringLiteral("chat/api"));
  settings.remove(QStringLiteral("chat/acp"));
}

bool chatAgentOffered(const QString& agent) {
  return !QSettings().value(QStringLiteral("chat/off")).toStringList().contains(agent);
}

bool setChatAgentOffered(const QString& agent, bool offered) {
  QSettings settings;
  QStringList off = settings.value(QStringLiteral("chat/off")).toStringList();
  if (offered == !off.contains(agent) || agent.isEmpty()) {
    return false;
  }
  if (offered) {
    off.removeAll(agent);
  } else {
    off << agent;
  }
  if (off.isEmpty()) {
    settings.remove(QStringLiteral("chat/off"));
  } else {
    settings.setValue(QStringLiteral("chat/off"), off);
  }
  emit ChatNotifier::instance().offeredChanged();
  return true;
}

ChatNotifier& ChatNotifier::instance() {
  static ChatNotifier notifier;
  return notifier;
}

} // namespace mitcad::agent
