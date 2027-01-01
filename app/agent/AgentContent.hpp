// SPDX-License-Identifier: MIT
#pragma once

// AI assistant content (mitcad#5776): the user's local approvals of the
// project's and the design's instructions and of the comments, replies,
// resolutions and images, and what each open document may disclose to an
// AI assistant (MCP, the chat). The rules and the store are Rust's
// (core/mcp/src/agent_content.rs, core/ffi/src/agent_content.rs); this is
// the application's one copy of the store, shared by every window.
//
// Only a person approves: the review (AgentContentReview), the
// instructions editors and the comment editor's Share with AI assistants.
// Nothing an agent can reach (MCP tools, ui_command, ui_dialog, ui_click)
// calls approve() or setDisabled().

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QString>
#include <QStringList>

#include "PrivateMark.hpp"
#include "mitcad_bridge/lib.h"

class QWidget;

namespace mitcad {
namespace agent {

// What one open document has of AI assistant content.
struct AgentDocument {
  QString document;       // the MCP handle (MainWindow::mcpDocumentId)
  QString designSource;   // AgentContent::designSource
  QString projectSource;  // empty: the design is in no project
  QString projectInstructions;
  QString designInstructions;
};

// A window whose title is not for agents, such as one with the name of a
// comment's image (mitcad#6272): what an agent gets in its place.
void setTitleForAgents(QWidget* window, const QString& title);
// The window's title as an agent gets it: the one set above, else its own.
QString titleForAgents(const QWidget* window);

class AgentContent : public QObject {
  Q_OBJECT

public:
  static AgentContent& instance();
  ~AgentContent() override;

  // A document's disclosure, as LiveMcpSession::set_mcp_disclosure takes
  // it in its "documents".
  QJsonObject disclosure(const AgentDocument& document) const;
  // Every piece of the document's content for the review, with its
  // status (`approved`, `pending`, `changed`, `disabled`); `notebook` is
  // the `notebook_pieces` answer.
  QJsonArray reviewItems(const QJsonObject& disclosure, const QJsonObject& comments,
                         const QJsonObject& notebook = {}) const;

  static QJsonObject pendingCounts(const QJsonObject& disclosure, const QJsonObject& comments,
                                   const QJsonObject& notebook);
  // Share what I write with AI assistants (mitcad#8137): of the review
  // after a save of the user's (reviewItems) what they wrote themselves,
  // given the review before it.
  static QJsonArray ownItems(const QJsonArray& before, const QJsonArray& after);
  // What of a review waits for the user on a page (empty: none) and on
  // these to-dos, which Plan and Run show first.
  static QJsonArray waitingOn(const QJsonArray& items, const QJsonObject& notebook, const QString& page,
                              const QStringList& todos);
  // Whether everything of a notebook_pieces answer is approved; why an
  // agent's export of a drawing that shows it is refused while it is not.
  static bool allApproved(const QJsonObject& notebook, const QJsonObject& disclosure);
  static QString drawingWithheld();
  // A comments answer with what is not approved withheld.
  static QJsonObject filterComments(const QJsonObject& comments, const QJsonObject& disclosure);
  // The agent_instructions answer of a disclosure.
  static QJsonObject instructionsAnswer(const QJsonObject& disclosure);
  // A design's source: its file, or `unsavedKey` for one without a file.
  static QString designSource(const QString& path, const QString& unsavedKey);
  static QString projectSource(const QString& root);
  static QString instructionsDigest(const QString& text);

  // A person's approval of one item of a source with this content; saved
  // at once. False with `error` when it could not be saved.
  bool approve(const QString& source, const QString& item, const QString& digest, const QString& text,
               QString* error = nullptr);
  // Revokes an item's approval, or all of the source's when `item` is
  // empty; how many, -1 with `error` when it could not be saved.
  int revoke(const QString& source, const QString& item, QString* error = nullptr);
  // Open Without AI Instructions, or enabled again in the review.
  bool setDisabled(const QString& designSource, const QString& scope, bool disabled, QString* error = nullptr);
  // Open Without AI Instructions (mitcad#6100): the project's and the
  // design's instructions disabled for each of these designs, saved once;
  // no other design is affected.
  bool disableInstructions(const QStringList& designSources, QString* error = nullptr);
  // A design's first save keeps what was approved while it was written.
  bool renameSource(const QString& from, const QString& to);
  // Why the store could not be read or written last; empty when it could.
  QString problem() const;

signals:
  // An approval, a revocation or a scope disabled or enabled: every
  // window and connection checks what it discloses again.
  void changed();

private:
  AgentContent();
  rust::Box<AgentApprovals> m_store;
};

} // namespace agent
} // namespace mitcad
