// SPDX-License-Identifier: MIT
#include "AgentContent.hpp"

#include <cstddef>
#include <exception>
#include <string>
#include <utility>

#include <QApplication>
#include <QJsonDocument>
#include <QLabel>
#include <QList>
#include <QVariant>
#include <QWidget>
#include <QtLogging>

#include "../framework/Json.hpp"

namespace mitcad::agent {

namespace {

// The title setTitleForAgents gave a window.
constexpr const char* kTitleForAgents = "mitcadTitleForAgents";

QByteArray utf8(const QString& text) { return text.toUtf8(); }

QJsonObject objectOf(const rust::String& text) { return parseObject(text); }

QByteArray compactOf(const QJsonObject& object) {
  return object.isEmpty() ? QByteArray() : QJsonDocument(object).toJson(QJsonDocument::Compact);
}

} // namespace

void setTitleForAgents(QWidget* window, const QString& title) {
  if (window != nullptr) {
    window->setProperty(kTitleForAgents, title);
  }
}

QString titleForAgents(const QWidget* window) {
  const QString given = window->property(kTitleForAgents).toString();
  return given.isEmpty() ? window->windowTitle() : given;
}

void markToolTipPrivateFromAgents(const QString& text) {
  if (text.isEmpty()) {
    return;
  }
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (QWidget* window : windows) {
    // Qt's tooltip window (a QTipLabel, not public API) is a QLabel.
    auto* label = qobject_cast<QLabel*>(window);
    if (label != nullptr && label->isVisible() && label->windowType() == Qt::ToolTip && label->text() == text) {
      label->setProperty(kPrivateToolTip, text);
    }
  }
}

AgentContent& AgentContent::instance() {
  static AgentContent* content = new AgentContent();
  return *content;
}

AgentContent::AgentContent() : m_store(new_agent_approvals(rust::Str())) {
  const QString problem = this->problem();
  if (!problem.isEmpty()) {
    qInfo().noquote() << QStringLiteral("AI assistant content: no approvals read: %1").arg(problem);
  }
}

AgentContent::~AgentContent() = default;

QJsonObject AgentContent::disclosure(const AgentDocument& document) const {
  const QByteArray handle = utf8(document.document);
  const QByteArray design = utf8(document.designSource);
  const QByteArray project = utf8(document.projectSource);
  const QByteArray projectText = utf8(document.projectInstructions);
  const QByteArray designText = utf8(document.designInstructions);
  return objectOf(m_store->disclosure(rustStr(handle), rustStr(design), rustStr(project), rustStr(projectText),
                                      rustStr(designText)));
}

QJsonArray AgentContent::reviewItems(const QJsonObject& disclosure, const QJsonObject& comments) const {
  const QByteArray d = compactOf(disclosure);
  const QByteArray c = compactOf(comments);
  const rust::String items = m_store->review_items(rustStr(d), rustStr(c));
  return QJsonDocument::fromJson(QByteArray(items.data(), qsizetype(items.size()))).array();
}

QJsonObject AgentContent::pendingCounts(const QJsonObject& disclosure, const QJsonObject& comments) {
  const QByteArray d = compactOf(disclosure);
  const QByteArray c = compactOf(comments);
  return objectOf(agent_pending_counts(rustStr(d), rustStr(c)));
}

QJsonObject AgentContent::filterComments(const QJsonObject& comments, const QJsonObject& disclosure) {
  const QByteArray c = compactOf(comments);
  const QByteArray d = compactOf(disclosure);
  return objectOf(agent_filter_comments(rustStr(c), rustStr(d)));
}

QJsonObject AgentContent::instructionsAnswer(const QJsonObject& disclosure) {
  const QByteArray d = compactOf(disclosure);
  return objectOf(agent_instructions_answer(rustStr(d)));
}

QString AgentContent::designSource(const QString& path, const QString& unsavedKey) {
  const QByteArray p = utf8(path);
  const QByteArray k = utf8(unsavedKey);
  return QString::fromStdString(std::string(agent_design_source(rustStr(p), rustStr(k))));
}

QString AgentContent::projectSource(const QString& root) {
  const QByteArray r = utf8(root);
  return QString::fromStdString(std::string(agent_project_source(rustStr(r))));
}

QString AgentContent::instructionsDigest(const QString& text) {
  const QByteArray t = utf8(text);
  return QString::fromStdString(std::string(agent_instructions_digest(rustStr(t))));
}

bool AgentContent::approve(const QString& source, const QString& item, const QString& digest, const QString& text,
                           QString* error) {
  const QByteArray s = utf8(source);
  const QByteArray i = utf8(item);
  const QByteArray d = utf8(digest);
  const QByteArray t = utf8(text);
  try {
    const bool added = m_store->approve(rustStr(s), rustStr(i), rustStr(d), rustStr(t));
    if (added) {
      qInfo().noquote() << QStringLiteral("AI assistant content: approved one item");
      emit changed();
    }
    return true;
  } catch (const std::exception& failure) {
    if (error != nullptr) {
      *error = errorText(failure);
    }
    return false;
  }
}

int AgentContent::revoke(const QString& source, const QString& item, QString* error) {
  const QByteArray s = utf8(source);
  const QByteArray i = utf8(item);
  try {
    const int revoked = int(m_store->revoke(rustStr(s), rustStr(i)));
    if (revoked > 0) {
      qInfo().noquote() << QStringLiteral("AI assistant content: %1 approval(s) revoked").arg(revoked);
      emit changed();
    }
    return revoked;
  } catch (const std::exception& failure) {
    if (error != nullptr) {
      *error = errorText(failure);
    }
    return -1;
  }
}

bool AgentContent::setDisabled(const QString& designSource, const QString& scope, bool disabled, QString* error) {
  const QByteArray s = utf8(designSource);
  const QByteArray c = utf8(scope);
  try {
    if (m_store->set_disabled(rustStr(s), rustStr(c), disabled)) {
      qInfo().noquote() << QStringLiteral("AI assistant content: the %1 instructions %2 for a design")
                               .arg(scope, disabled ? QStringLiteral("disabled") : QStringLiteral("enabled"));
      emit changed();
    }
    return true;
  } catch (const std::exception& failure) {
    if (error != nullptr) {
      *error = errorText(failure);
    }
    return false;
  }
}

bool AgentContent::disableInstructions(const QStringList& designSources, QString* error) {
  rust::Vec<rust::String> sources;
  for (const QString& source : designSources) {
    const QByteArray s = utf8(source);
    sources.push_back(rust::String(s.constData(), std::size_t(s.size())));
  }
  try {
    if (m_store->disable_instructions(std::move(sources))) {
      emit changed();
    }
    qInfo().noquote() << QStringLiteral("AI assistant content: instructions disabled for %1 design(s)")
                             .arg(designSources.size());
    return true;
  } catch (const std::exception& failure) {
    if (error != nullptr) {
      *error = errorText(failure);
    }
    return false;
  }
}

bool AgentContent::renameSource(const QString& from, const QString& to) {
  const QByteArray f = utf8(from);
  const QByteArray t = utf8(to);
  try {
    if (m_store->rename_source(rustStr(f), rustStr(t))) {
      emit changed();
      return true;
    }
  } catch (const std::exception& failure) {
    qInfo().noquote() << QStringLiteral("AI assistant content: approvals not kept on the first save: %1")
                             .arg(errorText(failure));
  }
  return false;
}

QString AgentContent::problem() const {
  const rust::String problem = m_store->problem();
  return QString::fromUtf8(problem.data(), qsizetype(problem.size()));
}

} // namespace mitcad::agent
