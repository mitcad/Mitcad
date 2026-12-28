// SPDX-License-Identifier: MIT
// AI assistant content in the window (mitcad#5776): File › Design
// Instructions… and File › Review AI Assistant Content…, the notice of
// instructions and comments waiting for the user's review, what MCP and
// the chat may disclose of this design (agentDisclosure, given to every
// live connection by app/mcp/LiveServer.cpp), the chat's Instructions
// view, a comment shared while it is written, and Open Without AI
// Instructions. The rules are core/mcp/src/agent_content.rs's; the store
// is AgentContent's.
#include "../MainWindow.hpp"

#include <exception>
#include <optional>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QStringList>
#include <QTimer>
#include <QUuid>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/DocumentSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/MessageBand.hpp"
#include "../mcp/LogNames.hpp"
#include "AgentContent.hpp"
#include "AgentContentDialogs.hpp"
#include "CloudInstructions.hpp"
#include "ChatController.hpp"

namespace mitcad {

namespace {

// The message band's source of the notice.
QString noticeSource() { return QStringLiteral("agent-content"); }

// Instructions as the model keeps them (normalized_instructions): line
// ends as \n, the trailing white space dropped, empty when only white
// space.
QString keptInstructions(QString text) {
  text.replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
  text.replace(QLatin1Char('\r'), QLatin1Char('\n'));
  while (!text.isEmpty() && text.back().isSpace()) {
    text.chop(1);
  }
  return text.trimmed().isEmpty() ? QString() : text;
}

} // namespace

void MainWindow::registerAgentContentCommands() {
  m_agentUnsavedKey = QUuid::createUuid().toString(QUuid::WithoutBraces);
  CommandDef instructions;
  instructions.id = QStringLiteral("file.design_instructions");
  instructions.name = tr("Design Instructions…");
  instructions.icon = QStringLiteral("assistant-chat");
  instructions.kind = CommandDef::Kind::Action;
  instructions.mode = CommandDef::Mode::Any;
  instructions.tooltip = tr("Writes the design's instructions for AI assistants, kept in the design file");
  instructions.keywords = {QStringLiteral("ai"), QStringLiteral("agent"), QStringLiteral("assistant"),
                           QStringLiteral("instructions"), QStringLiteral("guidance"), QStringLiteral("conventions")};
  instructions.run = [this] { editDesignInstructions(); };
  m_registry->add(instructions);
  CommandDef review;
  review.id = QStringLiteral("file.review_ai_content");
  review.name = tr("Review AI Assistant Content…");
  review.icon = QStringLiteral("assistant-chat");
  review.kind = CommandDef::Kind::Action;
  review.mode = CommandDef::Mode::Any;
  review.tooltip = tr("Shows what AI assistants may read of the design, to approve or revoke it");
  review.keywords = {QStringLiteral("ai"), QStringLiteral("agent"), QStringLiteral("assistant"),
                     QStringLiteral("approve"), QStringLiteral("revoke"), QStringLiteral("share"),
                     QStringLiteral("comments"), QStringLiteral("instructions")};
  review.duringCommands = true;
  review.run = [this] { showAgentContentReview(); };
  m_registry->add(review);
  // The design changes (a comment, an edit, a save, another design) and
  // approvals change: what waits for review is looked at again.
  const auto schedule = [this](bool force) {
    if (force) {
      m_agentSnapshot.clear();
    }
    if (m_agentRefreshQueued) {
      return;
    }
    m_agentRefreshQueued = true;
    QTimer::singleShot(250, this, [this] {
      m_agentRefreshQueued = false;
      refreshAgentContent();
    });
  };
  connect(&documentSession(), &DocumentSession::changed, this, [schedule] { schedule(false); });
  connect(&agent::AgentContent::instance(), &agent::AgentContent::changed, this, [schedule] { schedule(true); });
}

QString MainWindow::agentProjectInstructions() {
  const QString root = projectFolder();
  if (root.isEmpty()) {
    m_agentProjectRoot.clear();
    m_agentProjectText.clear();
    m_agentProjectStamp = -1;
    return {};
  }
  // The shared settings' marker: read again when it changed (an edit in
  // Project Settings, a synchronized version).
  const QFileInfo marker(QDir(root).filePath(QStringLiteral(".mitcad/project.json")));
  const qint64 stamp = marker.exists() ? marker.lastModified().toMSecsSinceEpoch() ^ marker.size() : 0;
  if (root == m_agentProjectRoot && stamp == m_agentProjectStamp) {
    return m_agentProjectText;
  }
  m_agentProjectRoot = root;
  m_agentProjectStamp = stamp;
  m_agentProjectText.clear();
  QFile file(marker.filePath());
  if (file.open(QIODevice::ReadOnly)) {
    const QJsonObject settings = QJsonDocument::fromJson(file.read(4 << 20)).object();
    m_agentProjectText = keptInstructions(settings.value(QStringLiteral("instructions")).toString());
  }
  return m_agentProjectText;
}

QJsonObject MainWindow::agentCommentsAnswer() {
  if (modelBusy()) {
    return {};
  }
  try {
    return query({{QStringLiteral("query"), QStringLiteral("comments")}}).toObject();
  } catch (const std::exception& error) {
    qInfo().noquote() << QStringLiteral("AI assistant content: no comments: %1")
                             .arg(logname::text(QString::fromUtf8(error.what())));
    return {};
  }
}

QByteArray MainWindow::agentCommentImage(const QString& comment, const QString& image) {
  if (modelBusy()) {
    return {};
  }
  try {
    const QJsonObject answer = query({{QStringLiteral("query"), QStringLiteral("comment_attachment")},
                                      {QStringLiteral("comment"), comment},
                                      {QStringLiteral("id"), image}})
                                   .toObject();
    return QByteArray::fromBase64(answer.value(QStringLiteral("data")).toString().toLatin1());
  } catch (const std::exception& error) {
    qInfo().noquote() << QStringLiteral("AI assistant content: an image not read: %1")
                             .arg(logname::text(QString::fromUtf8(error.what())));
    return {};
  }
}

QJsonObject MainWindow::agentDisclosure() {
  if (!modelBusy()) {
    try {
      m_agentDesignText =
          query({{QStringLiteral("query"), QStringLiteral("design_instructions")}}).toObject().value(QStringLiteral("text")).toString();
    } catch (const std::exception& error) {
      qInfo().noquote() << QStringLiteral("AI assistant content: no design instructions: %1")
                               .arg(logname::text(QString::fromUtf8(error.what())));
    }
  }
  agent::AgentDocument document;
  document.document = m_mcpDocumentId;
  // A design without a file: a source of this document alone, never one
  // another design (a later New in this window) gets.
  document.designSource =
      agent::AgentContent::designSource(m_filePath, m_agentUnsavedKey + QLatin1Char('/') + m_mcpDocumentId);
  const QString root = projectFolder();
  document.projectSource = root.isEmpty() ? QString() : agent::AgentContent::projectSource(root);
  document.projectInstructions = agentProjectInstructions();
  document.designInstructions = m_agentDesignText;
  return agent::AgentContent::instance().disclosure(document);
}

QJsonObject MainWindow::agentComments() {
  if (modelBusy()) {
    return {};
  }
  QJsonObject open;
  try {
    open = query({{QStringLiteral("query"), QStringLiteral("comments")}, {QStringLiteral("status"), QStringLiteral("open")}})
               .toObject();
  } catch (const std::exception& error) {
    qInfo().noquote() << QStringLiteral("AI assistant content: no comments: %1")
                             .arg(logname::text(QString::fromUtf8(error.what())));
    return {};
  }
  open.insert(QStringLiteral("document"), m_mcpDocumentId);
  return agent::AgentContent::filterComments(open, agentDisclosure());
}

void MainWindow::refreshAgentContent(bool force) {
  if (force) {
    // An approval changed: the next look is a whole one, whenever it runs.
    m_agentSnapshot.clear();
  }
  const QString projectText = agentProjectInstructions();
  const QByteArray snapshot = QJsonDocument(documentSession().snapshot().document).toJson(QJsonDocument::Compact) +
                              m_filePath.toUtf8() + projectText.toUtf8();
  if (!m_agentSnapshot.isEmpty() && snapshot == m_agentSnapshot) {
    return;
  }
  if (modelBusy()) {
    // Looked at again once the design is computed.
    if (!m_agentRefreshQueued) {
      m_agentRefreshQueued = true;
      QTimer::singleShot(500, this, [this] {
        m_agentRefreshQueued = false;
        refreshAgentContent();
      });
    }
    return;
  }
  m_agentSnapshot = snapshot;
  const QJsonObject disclosure = agentDisclosure();
  const QString source = disclosure.value(QStringLiteral("design_source")).toString();
  if (source != m_agentDesignSource) {
    // The first save of a design written here keeps what the user approved
    // while writing it; another design, a copy or Save As of a saved one
    // keeps nothing.
    const QString unsaved = agent::AgentContent::designSource(
        QString(), m_agentUnsavedKey + QLatin1Char('/') + m_mcpDocumentId);
    if (m_agentDesignSource == unsaved && !m_filePath.isEmpty()) {
      agent::AgentContent::instance().renameSource(unsaved, source);
    }
    m_agentDesignSource = source;
  }
  const QJsonObject comments = agentCommentsAnswer();
  const QJsonObject counts = agent::AgentContent::pendingCounts(disclosure, comments);
  const int total = counts.value(QStringLiteral("total")).toInt();
  const QString key = source + QLatin1Char('\n') + QString::fromUtf8(QJsonDocument(counts).toJson(QJsonDocument::Compact));
  if (total == 0) {
    if (!m_agentNoticeKey.isEmpty() && m_messages != nullptr) {
      m_messages->closeSource(noticeSource());
    }
    m_agentNoticeKey.clear();
  } else if (key != m_agentNoticeKey && m_messages != nullptr) {
    // Once per state of what waits: Ignore keeps it away until that
    // changes.
    m_agentNoticeKey = key;
    QStringList parts;
    if (counts.value(QStringLiteral("project_instructions")).toInt() > 0) {
      parts << tr("the project's instructions");
    }
    if (counts.value(QStringLiteral("design_instructions")).toInt() > 0) {
      parts << tr("the design's instructions");
    }
    if (const int n = counts.value(QStringLiteral("comments")).toInt(); n > 0) {
      parts << tr("%n comment(s)", nullptr, n);
    }
    if (const int n = counts.value(QStringLiteral("replies")).toInt(); n > 0) {
      parts << tr("%n reply(ies)", nullptr, n);
    }
    if (const int n = counts.value(QStringLiteral("resolutions")).toInt(); n > 0) {
      parts << tr("%n resolution(s)", nullptr, n);
    }
    // The images of those comments and replies, approved with their text
    // (mitcad#6100).
    if (const int n = counts.value(QStringLiteral("images")).toInt(); n > 0) {
      parts << tr("%n image(s)", nullptr, n);
    }
    // The list after a colon: the sentence is the same for one item and for
    // several.
    const QString text = tr("AI assistant content waiting for your review: %1. AI assistants read none of it until "
                            "you approve it.")
                             .arg(parts.join(QStringLiteral(", ")));
    qInfo().noquote() << QStringLiteral("AI assistant content: %1 item(s) waiting for review").arg(total);
    m_messages->postAction(text, NoticeLevel::Information, tr("Review Content…"),
                           [this] { showAgentContentReview(); }, noticeSource(),
                           tr("Shows each item to approve it for AI assistants, or not"),
                           MessageButton{tr("Ignore"), [this] { m_messages->closeSource(noticeSource()); },
                                         tr("Hides this notice until something else waits for review")});
  }
  if (m_agentReview) {
    static_cast<agent::AgentContentReview*>(m_agentReview.data())->refresh();
  }
  if (m_chat != nullptr) {
    m_chat->noteInstructionsChanged();
  }
}

void MainWindow::editDesignInstructions() {
  if (modelBusy()) {
    showHint(tr("The design is being computed; open Design Instructions again when it is done."));
    return;
  }
  QString text;
  try {
    text = query({{QStringLiteral("query"), QStringLiteral("design_instructions")}})
               .toObject()
               .value(QStringLiteral("text"))
               .toString();
  } catch (const std::exception& error) {
    showError(tr("Could not read the design's instructions: %1").arg(errorText(error)));
    return;
  }
  const std::optional<agent::InstructionsEdit> edit = agent::InstructionsEditor::edit(
      this, tr("Design Instructions"),
      tr("Guidance for AI assistants that goes with this design file, as a supplement to the project's instructions: "
         "modeling conventions, design intent, working practices."),
      text);
  if (!edit) {
    return;
  }
  try {
    command({{QStringLiteral("cmd"), QStringLiteral("set_design_instructions")}, {QStringLiteral("text"), edit->text}});
  } catch (const std::exception& error) {
    showError(tr("Could not save the design's instructions: %1").arg(errorText(error)));
    return;
  } catch (...) {
    showError(tr("Could not save the design's instructions."));
    return;
  }
  qInfo().noquote() << QStringLiteral("Design instructions %1")
                           .arg(edit->text.trimmed().isEmpty() ? QStringLiteral("cleared") : QStringLiteral("saved"));
  // Written here: opening this text from MitCad Cloud later warns of
  // nothing (CloudInstructions.hpp).
  agent::noteAuthoredHere(edit->text);
  if (edit->share && !edit->text.trimmed().isEmpty()) {
    // Approved as the design keeps it, by the user who wrote it.
    const QJsonObject disclosure = agentDisclosure();
    const QString kept = disclosure.value(QStringLiteral("design_instructions")).toString();
    QString error;
    if (!agent::AgentContent::instance().approve(disclosure.value(QStringLiteral("design_source")).toString(),
                                                 QStringLiteral("instructions"),
                                                 agent::AgentContent::instructionsDigest(kept), kept, &error)) {
      showError(tr("Could not save the approval: %1").arg(error));
    }
  }
  refreshAgentContent(true);
}

void MainWindow::showAgentContentReview() {
  if (m_agentReview) {
    m_agentReview->raise();
    m_agentReview->activateWindow();
    return;
  }
  auto* review = new agent::AgentContentReview(
      this,
      [this] {
        agent::AgentContentReview::State state;
        state.title = m_filePath.isEmpty() ? tr("This design") : QFileInfo(m_filePath).completeBaseName();
        state.disclosure = agentDisclosure();
        state.comments = agentCommentsAnswer();
        return state;
      },
      [this](const QString& comment, const QString& image) { return agentCommentImage(comment, image); });
  m_agentReview = review;
  qInfo().noquote() << QStringLiteral("AI assistant content: review opened");
  review->show();
}

QJsonObject MainWindow::agentInstructionsView() {
  const QJsonObject disclosure = agentDisclosure();
  const QJsonObject answer = agent::AgentContent::instructionsAnswer(disclosure);
  QJsonObject view;
  // The full text for the user's own eyes; `status` what assistants get.
  for (const char* scope : {"project", "design"}) {
    QJsonObject entry = answer.value(QLatin1String(scope)).toObject();
    entry.insert(QStringLiteral("text"), disclosure.value(QLatin1String(scope) + QStringLiteral("_instructions")).toString());
    view.insert(QLatin1String(scope), entry);
  }
  view.insert(QStringLiteral("in_project"), !projectFolder().isEmpty());
  return view;
}

bool MainWindow::shareOwnComment(const QString& item) {
  const QJsonObject disclosure = agentDisclosure();
  const QJsonArray items = agent::AgentContent::instance().reviewItems(disclosure, agentCommentsAnswer());
  for (const QJsonValue& value : items) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("item")).toString() != item) {
      continue;
    }
    QString error;
    if (!agent::AgentContent::instance().approve(entry.value(QStringLiteral("source")).toString(), item,
                                                 entry.value(QStringLiteral("sha256")).toString(),
                                                 entry.value(QStringLiteral("text")).toString(), &error)) {
      showError(tr("Could not save the approval: %1").arg(error));
      return false;
    }
    return true;
  }
  showWarning(tr("Not shared with AI assistants. It waits for your review."));
  return false;
}

bool MainWindow::confirmCloudInstructions(const QString& root, const QString& design) {
  if (root.isEmpty()) {
    return true;
  }
  const agent::FoundInstructions found = agent::instructionsAt(root, design);
  if (found.empty() || agent::knownHere(root, found)) {
    return true;
  }
  // What Open Without AI Instructions disables (mitcad#6100): the design
  // that opens, or each design of a project that opens, never one open now.
  QStringList open;
  bool someOpen = false;
  if (WindowManager* manager = WindowManager::instance()) {
    const QString folder = QFileInfo(root).canonicalFilePath() + QLatin1Char('/');
    for (const MainWindow* window : manager->windows()) {
      const QString file = window->documentFilePath();
      if (!file.isEmpty()) {
        open << file;
        someOpen = someOpen || QFileInfo(file).canonicalFilePath().startsWith(folder);
      }
    }
  }
  const QString name = design.isEmpty() ? QFileInfo(root).fileName() : QFileInfo(design).completeBaseName();
  switch (agent::askCloudOpen(this, name, agent::withoutScopeText(design, someOpen), found)) {
  case agent::CloudOpenChoice::Cancel:
    return false;
  case agent::CloudOpenChoice::Open:
    // Still withheld until approved in the review: the warning only
    // decides whether they are kept out altogether.
    return true;
  case agent::CloudOpenChoice::OpenWithoutInstructions:
    break;
  }
  QStringList sources;
  for (const QString& path : agent::designsWithoutInstructions(root, design, open)) {
    sources << agent::AgentContent::designSource(path, QString());
  }
  QString error;
  if (!agent::AgentContent::instance().disableInstructions(sources, &error)) {
    showError(tr("Could not keep the instructions from AI assistants: %1").arg(error));
    return false;
  }
  return true;
}

} // namespace mitcad
