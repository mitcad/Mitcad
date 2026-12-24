// SPDX-License-Identifier: MIT
#include "ChatInstructionsView.hpp"

#include <QHBoxLayout>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "AgentContent.hpp"
#include "AgentContentDialogs.hpp"
#include "ChatController.hpp"

namespace mitcad::agent {

ChatInstructionsView::ChatInstructionsView(ChatController& chat, QWidget* parent) : QWidget(parent), m_chat(chat) {
  setObjectName(QStringLiteral("chatInstructions"));
  // The text may not be approved for agents: no picture of it.
  markPrivateFromAgents(this);
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  auto* note = new QLabel(tr("What this design's instructions say, and what the assistant may read of them. "
                             "Viewing them here does not send or approve them."));
  note->setWordWrap(true);
  note->setTextFormat(Qt::PlainText);
  layout->addWidget(note);
  const auto addScope = [layout](const QString& title, const QString& objectName, Scope& scope) {
    auto* row = new QHBoxLayout;
    auto* name = new QLabel(title);
    name->setTextFormat(Qt::PlainText);
    scope.status = new QLabel;
    scope.status->setTextFormat(Qt::PlainText);
    scope.status->setObjectName(objectName + QStringLiteral("Status"));
    row->addWidget(name);
    row->addStretch(1);
    row->addWidget(scope.status);
    layout->addLayout(row);
    scope.text = new SafeMarkdownView;
    scope.text->setMaximumHeight(160);
    scope.text->setObjectName(objectName + QStringLiteral("Text"));
    layout->addWidget(scope.text);
  };
  addScope(tr("Project instructions"), QStringLiteral("chatInstructionsProject"), m_project);
  addScope(tr("Design instructions"), QStringLiteral("chatInstructionsDesign"), m_design);
  auto* review = new QPushButton(tr("Review Content…"));
  review->setObjectName(QStringLiteral("chatReviewContent"));
  review->setToolTip(tr("Approves or revokes what AI assistants may read of this design"));
  connect(review, &QPushButton::clicked, this, [this] { m_chat.reviewContent(); });
  auto* buttons = new QHBoxLayout;
  buttons->addStretch(1);
  buttons->addWidget(review);
  layout->addLayout(buttons);
  connect(&m_chat, &ChatController::instructionsChanged, this, [this] {
    if (isVisible()) {
      refresh();
    }
  });
}

void ChatInstructionsView::showScope(Scope& scope, const QJsonObject& entry, bool available) {
  const QString text = entry.value(QStringLiteral("text")).toString();
  if (!available) {
    scope.status->setText(tr("The design is in no project"));
  } else {
    // What the assistant gets: the status MCP answers with.
    scope.status->setText(AgentContentReview::statusText(entry.value(QStringLiteral("status")).toString()));
  }
  scope.text->setVisible(!text.isEmpty());
  scope.text->setMarkdownText(text);
}

void ChatInstructionsView::refresh() {
  const QJsonObject view = m_chat.instructionsView();
  showScope(m_project, view.value(QStringLiteral("project")).toObject(), view.value(QStringLiteral("in_project")).toBool());
  showScope(m_design, view.value(QStringLiteral("design")).toObject(), true);
  const auto status = [&view](const QString& scope) {
    return view.value(scope).toObject().value(QStringLiteral("status")).toString();
  };
  qInfo().noquote() << QStringLiteral("AI assistant content: the chat shows the instructions: project %1, design %2")
                           .arg(status(QStringLiteral("project")), status(QStringLiteral("design")));
}

} // namespace mitcad::agent
