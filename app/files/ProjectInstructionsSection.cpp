// SPDX-License-Identifier: MIT
#include "ProjectInstructionsSection.hpp"

#include <exception>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QHBoxLayout>
#include <QJsonValue>
#include <QLabel>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../agent/AgentContent.hpp"
#include "../agent/AgentContentDialogs.hpp"
#include "../agent/CloudInstructions.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "Projects.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

// The texts in the context ProjectSettings, beside the dialog's own.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(ProjectSettings)
};

// The lines the section shows of the text.
constexpr int kShownLines = 4;

// A command of the project in `root` on this thread (no network); a
// failure as {"error": {"class": "other", "message"}}.
QJsonObject command(const QString& root, const QJsonObject& command) {
  try {
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    return parseObject(project->command(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                                  {QStringLiteral("message"), errorText(e)},
                                                  {QStringLiteral("detail"), QString()}}}};
  }
}

} // namespace

ProjectInstructionsSection::ProjectInstructionsSection(QString root, Host host, QWidget* parent)
    : QGroupBox(Text::tr("Project instructions for AI assistants (saved as a version)"), parent),
      m_root(std::move(root)), m_host(std::move(host)) {
  setObjectName(QStringLiteral("projectInstructions"));
  mac::styleSection(this);
  auto* layout = new QVBoxLayout(this);
  m_summary = new QLabel;
  m_summary->setObjectName(QStringLiteral("projectInstructionsSummary"));
  m_summary->setWordWrap(true);
  // Plain text: whatever the project's text says, nothing of it runs.
  m_summary->setTextFormat(Qt::PlainText);
  layout->addWidget(m_summary);
  m_status = new QLabel;
  m_status->setWordWrap(true);
  m_status->setTextFormat(Qt::PlainText);
  layout->addWidget(m_status);
  auto* row = new QHBoxLayout;
  m_edit = new QPushButton(Text::tr("Edit Instructions…"));
  m_edit->setObjectName(QStringLiteral("projectInstructionsEdit"));
  m_edit->setToolTip(Text::tr("Writes the guidance AI assistants read for every design of the project"));
  row->addWidget(m_edit);
  row->addStretch(1);
  layout->addLayout(row);
  connect(m_edit, &QPushButton::clicked, this, [this] { edit(); });
}

void ProjectInstructionsSection::read(const QJsonObject& shared) {
  m_text = shared.value(QStringLiteral("instructions")).toString();
  if (m_text.isEmpty()) {
    m_summary->setText(Text::tr("None. Instructions apply to every design of the project: modeling conventions, "
                                "manufacturing rules, design intent and working practices."));
  } else {
    QStringList lines = m_text.split(QLatin1Char('\n'));
    const bool more = lines.size() > kShownLines;
    lines = lines.mid(0, kShownLines);
    m_summary->setText(lines.join(QLatin1Char('\n')) + (more ? QStringLiteral("\n…") : QString()));
  }
  // What assistants on this computer get of it.
  const QString source = agent::AgentContent::projectSource(m_root);
  const QJsonObject disclosure = agent::AgentContent::instance().disclosure(
      agent::AgentDocument{QStringLiteral("settings"), QStringLiteral("unsaved:project-settings"), source, m_text,
                           QString()});
  const QString status =
      agent::AgentContent::instructionsAnswer(disclosure).value(QStringLiteral("project")).toObject().value(
          QStringLiteral("status")).toString();
  m_status->setVisible(!m_text.isEmpty());
  m_status->setText(status == QStringLiteral("approved")
                        ? Text::tr("Shared with the AI assistants on this computer.")
                        : Text::tr("Not shared with AI assistants until you approve it (Review AI Assistant Content…)."));
}

void ProjectInstructionsSection::edit() {
  const std::optional<agent::InstructionsEdit> edited = agent::InstructionsEditor::edit(
      window(), Text::tr("Project Instructions"),
      Text::tr("Guidance for AI assistants that applies to every design of this project, shared with everyone in "
               "it through the project's versions."),
      m_text);
  if (!edited) {
    return;
  }
  write(edited->text, edited->share);
}

void ProjectInstructionsSection::write(const QString& text, bool share) {
  const QString author = m_host.author ? m_host.author() : QString();
  if (author.isEmpty()) {
    if (m_host.problem) {
      m_host.problem(Text::tr("A change for everyone is recorded as a version: give the project's author first."));
    }
    return;
  }
  const QJsonObject answer =
      command(m_root, {{QStringLiteral("cmd"), QStringLiteral("set_project_settings")},
                       {QStringLiteral("shared"), QJsonObject{{QStringLiteral("instructions"), text}}},
                       {QStringLiteral("author"), author}});
  if (!errorClassOf(answer).isEmpty()) {
    qInfo().noquote() << QStringLiteral("Project Settings: instructions refused: %1")
                             .arg(logname::text(errorMessageOf(answer)));
    if (m_host.problem) {
      m_host.problem(errorMessageOf(answer));
    }
    return;
  }
  if (m_host.problem) {
    m_host.problem(QString());
  }
  const QString kept =
      answer.value(QStringLiteral("shared")).toObject().value(QStringLiteral("instructions")).toString();
  // Written here: opening this text from MitCad Cloud later warns of
  // nothing (agent/CloudInstructions.hpp).
  agent::noteAuthoredHere(kept);
  if (share && !kept.isEmpty()) {
    // Approved as the project keeps it, by the user who wrote it.
    QString error;
    if (!agent::AgentContent::instance().approve(agent::AgentContent::projectSource(m_root),
                                                 QStringLiteral("instructions"),
                                                 agent::AgentContent::instructionsDigest(kept), kept, &error) &&
        m_host.problem) {
      m_host.problem(Text::tr("Could not save the approval: %1").arg(error));
    }
  }
  const QString commit = answer.value(QStringLiteral("commit")).toString();
  qInfo().noquote() << QStringLiteral("Project Settings: instructions %1%2, recorded: %3")
                           .arg(kept.isEmpty() ? QStringLiteral("cleared") : QStringLiteral("saved"),
                                share && !kept.isEmpty() ? QStringLiteral(" and shared") : QString(),
                                commit.isEmpty() ? QStringLiteral("no change") : commit.left(7));
  if (m_host.written) {
    m_host.written(commit);
  }
}

} // namespace mitcad
