// SPDX-License-Identifier: MIT
#pragma once

// The windows of AI assistant content (mitcad#5776): a Markdown view that
// runs nothing and loads nothing, the editor of Project and Design
// Instructions with Share with AI assistants, and the review of what an
// assistant may read (Review Content). Every one is kept out of agents'
// pictures (AgentContent.hpp, kPrivateFromAgents) and is never opened by
// ui_command or ui_dialog (app/mcp/UiCommandList.cpp).

#include <functional>
#include <optional>

#include <QByteArray>
#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QTextBrowser>
#include <QUrl>
#include <QVariant>

class QEvent;
class QLabel;
class QListWidget;
class QListWidgetItem;
class QPushButton;
class QScrollArea;

namespace mitcad::agent {

// Markdown shown as text: no HTML, no links followed, no image or other
// resource loaded (an image's address shows nothing), nothing run.
class SafeMarkdownView : public QTextBrowser {
  Q_OBJECT

public:
  explicit SafeMarkdownView(QWidget* parent = nullptr);
  void setMarkdownText(const QString& text);

protected:
  bool event(QEvent* event) override;
  QVariant loadResource(int type, const QUrl& name) override;
};

// What the editor of instructions gives back.
struct InstructionsEdit {
  QString text;   // empty: cleared
  bool share = false; // Share with AI assistants: approved as saved
};

class InstructionsEditor : public QDialog {
  Q_OBJECT

public:
  // `title`: Project Instructions or Design Instructions; `intro` what
  // they apply to. Nothing when the user cancels.
  static std::optional<InstructionsEdit> edit(QWidget* parent, const QString& title, const QString& intro,
                                              const QString& text);

private:
  InstructionsEditor(QWidget* parent, const QString& title, const QString& intro, const QString& text);
};

// The review of a document's AI assistant content: each piece with what
// it says (the Markdown shown safely), its status, what changed since the
// last approval; approve the checked pieces, revoke, enable instructions
// disabled for the document. A comment's or a reply's images are shown
// with its text (mitcad#6100), read from the design only; one is approved
// with its images only after they were shown here. Not modal: the design
// stays editable.
class AgentContentReview : public QDialog {
  Q_OBJECT

public:
  struct State {
    QString title;          // the design's name
    QJsonObject disclosure; // AgentContent::disclosure
    QJsonObject comments;   // the comments query's answer, every status
    QJsonObject notebook;   // the notebook_pieces query's answer
  };
  // The bytes of an image (`A2`) of a comment (`C1`) or of its replies, as
  // the design holds them, or with no comment of a picture of the Notebook
  // (`F3`); empty when they cannot be read.
  using ImageBytes = std::function<QByteArray(const QString& comment, const QString& image)>;
  AgentContentReview(QWidget* parent, std::function<State()> state, ImageBytes imageBytes);
  // The label of a status (approved, pending, changed, disabled, none) as
  // the review and the chat show it.
  static QString statusText(const QString& status);
  // Reads the document's content again (it changed, or an approval did).
  void refresh();

private:
  void showItem();
  // The item's images as thumbnails that open them whole; whether every
  // one could be shown as the design lists it (its SHA-256).
  bool showImages(const QJsonObject& item);
  QByteArray checkedImage(const QString& comment, const QJsonObject& image);
  void approveChecked();
  void revokeChecked();
  void enableInstructions();
  QJsonArray checkedItems() const;

  std::function<State()> m_state;
  ImageBytes m_imageBytes;
  QHash<QString, QByteArray> m_images; // SHA-256 -> bytes that have it
  QSet<QString> m_seen;                // digests of items whose images were shown
  State m_current;
  QJsonArray m_items;
  QLabel* m_summary = nullptr;
  QListWidget* m_list = nullptr;
  QLabel* m_detail = nullptr;
  SafeMarkdownView* m_text = nullptr;
  QScrollArea* m_imageArea = nullptr;
  QLabel* m_beforeLabel = nullptr;
  SafeMarkdownView* m_before = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_approve = nullptr;
  QPushButton* m_revoke = nullptr;
  QPushButton* m_enable = nullptr;
};


} // namespace mitcad::agent
