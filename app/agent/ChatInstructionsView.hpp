// SPDX-License-Identifier: MIT
#pragma once

// The chat panel's Instructions view (mitcad#5776): the project's and the
// design's instructions for the chat's design, each scope apart, with
// what the assistant gets of it (shared, waiting for review, disabled,
// none). Viewing sends nothing to the assistant and approves nothing; the
// text is shown safely (SafeMarkdownView) and the view is kept out of
// agents' pictures. Review Content… opens the review.

#include <QJsonObject>
#include <QWidget>

class QLabel;

namespace mitcad::agent {

class ChatController;
class SafeMarkdownView;

class ChatInstructionsView : public QWidget {
  Q_OBJECT

public:
  explicit ChatInstructionsView(ChatController& chat, QWidget* parent = nullptr);
  // Reads the chat's design's instructions again.
  void refresh();

private:
  struct Scope {
    QLabel* status = nullptr;
    SafeMarkdownView* text = nullptr;
  };
  void showScope(Scope& scope, const QJsonObject& entry, bool available);

  ChatController& m_chat;
  Scope m_project;
  Scope m_design;
};

} // namespace mitcad::agent
