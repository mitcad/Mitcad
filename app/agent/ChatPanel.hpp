// SPDX-License-Identifier: MIT
#pragma once

// The chat panel (mitcad#947), Qt on every platform: a card on the right
// edge of the Floating layout, a dock in the Docked one (MainWindowChat.cpp
// places it). From the top:
//
//   Claude Code (a choice of the agents found) [New conversation] [...]
//   Model: [Default model ▾] reported model                the header
//   Effort: [Default effort ▾] reported level   (mitcad#3311; agents with levels)
//   the conversation: your messages, the answers (Markdown, streamed),
//     the tool calls as rows that open to their input and result (failed
//     ones marked), approval cards (Allow once, Always allow, Deny),
//     notices; calls that follow each other are one group row
//     (mitcad#983): "3 calls (1 failed) · the latest call", which opens
//     to their rows; the agent's text, a card or a notice starts the next
//     group (core/mcp/src/chat/groups.rs)
//   one state line
//   the setup's one action (Install Claude Code, Sign in to Claude, ...)
//   or the message field with Selection and View (what goes with the
//   message), with waiting messages above it and Send and Stop below
//
// Enter sends or corrects, Shift+Enter starts a new line, Esc stops. Before the first message to an
// agent, one notice says what goes to the agent's service.
//
// For UI tests the panel's "chatState" property and the log line "Chat
// panel: <state>" give its state (unavailable, checking, missing,
// outdated, signed-out, signing-in, ready, starting, working, stopping,
// notice, account-error, checking-account, signing-in-again); its controls
// have object names (chatInput, chatSend,
// chatAttachSelection, chatAttachComments, chatAttachView, chatSetup,
// chatNew, chatAllowOnce,
// chatAlwaysAllow, chatDeny, chatContinue, chatAgentChoice,
// chatModelChoice, chatEffortChoice, chatEffort, chatEffortRefused,
// chatEffortDefault, chatToolGroupHead, chatCheckAccount, chatSignInAgain,
// chatSignInAgainConfirm, chatSignInAgainStart, chatSignInAgainCancel,
// chatSignInCommands, chatSignInCommandsCopy; Attach Conversation's
// chatAttachDialog, chatAttachList, chatAttachPreview, chatAttach,
// mitcad#3206); the log lines "Chat tool group: 3
// calls, 1 failed" (when a group's counts change) and "Chat tool group
// opened: 3 calls, 1 failed, 3 rows shown" ("closed") follow the groups.
//
// The agent choice lists the agents found on this computer (and the chosen
// one); choosing another keeps the current conversation. The model choice
// offers the agent's default, the models it names (Codex's once it ran) and
// any name typed in; it is kept per agent. The effort choice (mitcad#3311)
// offers Default effort and the agent's levels for the chosen model
// (Claude Code's take a typed level too); it is kept per agent and model,
// and a refused level shows Continue at Default.
//
// The AppKit frontend shows the same panel in its Chat card through the
// presenter bridge (mitcad#1075, MainWindowChat.cpp): its Qt widget stays
// hidden, setPresented says when the card shows it, and contentChanged
// tells the card to read its rows and state again. The message field's
// keys (Enter, Esc) reach it from the AppKit text view too.
//
// The conversation keeps its end in view while it is followed (mitcad#2961,
// framework/EndFollower.hpp): a reply's start and its streamed text as they
// arrive. Scrolling back holds the place; back at the end, it follows
// again; a message of the user's own goes to the end.
//
// Links (mitcad#8137): `@` or `[[` in the message offers the design's
// items (chatLinkList, notebook/LinkOffer); each one the message names goes
// with it by its reference, a page to be read as information.
//
// Pictures for the message (mitcad#3312): PNG and JPEG pictures dropped or
// pasted on the message field, or chosen with Attach File… (the icon
// button beside View, chatAttachImage), wait above the field as
// numbered thumbnails (chatPicture; a click enlarges it, chatPictureRemove
// removes it) until Send, in their fixed order; attaching sends nothing and
// changes nothing in the design. A picture over a limit
// (core/mcp/src/chat/pictures.rs) is refused with the limit named in the
// line under them (chatPictureNote), and so is a message whose pictures
// pass one at Send; the draft stays. An agent known to take no pictures
// asks first (chatPicturesWarning: Send Without Pictures, Cancel). A message
// with attached pictures that the agent's service refused before any answer
// comes back to the field with them. Log lines: "Chat picture attached: 1
// photo.jpg, image/jpeg, 640 x 480", "Chat picture refused: <why>", "Chat
// picture removed: 1", "Chat picture opened: 1".
//
// A thumbnail's context menu (mitcad#3438) adds its picture to the design:
// Add To-do with Picture… (pictureToComment: Add To-do's panel with the
// picture among its images) and Insert as Image Reference…
// (pictureToImageReference: Image Reference's panel with the picture as its
// Image); the window starts the command, whose OK is its one undo step.
// Nothing is added without that OK, and the picture stays attached to the
// message. Log lines: "Chat picture 1 at x,y" (where each thumbnail is, in
// the window's coordinates, when it moved), "Chat picture to comment: 1
// photo.jpg", "Chat picture to image reference: 1 photo.jpg".
//
// References that are no PNG or JPEG pictures (mitcad#3550): a WebP photo,
// an SVG drawing and pages of a PDF file, dropped, pasted (copied files, or
// the clipboard's image/webp, image/svg+xml or application/pdf data) or
// chosen with Attach File… (the same button, renamed from Attach Image…),
// are decoded or rendered into PNG or JPEG pictures
// (agent/ChatReferences.hpp) within the limits of
// core/mcp/src/chat/references.rs, applied before anything is decoded. A
// PDF file of more than one page asks which pages (Attach PDF Pages: "1,
// 3-5", read by the op reference_pages); each page is a picture of its
// own named "datasheet.pdf page 3". What cannot be read or does not fit
// is refused with the reason in chatPictureNote; the draft and the
// pictures attached before stay. Log lines: "Chat reference converted:
// drawing.svg, 2263 x 1600", "Chat reference refused: <name>: <why>",
// "Chat PDF pages chosen: datasheet.pdf, 2 of 5".

#include <functional>

#include <QByteArray>
#include <QHash>
#include <QJsonObject>
#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "ChatController.hpp"

class QComboBox;
class QHBoxLayout;
class QMimeData;
class QFrame;
class QKeyEvent;
class QLabel;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QScrollArea;
class QTimer;
class QToolButton;
class QVBoxLayout;

namespace mitcad {
class EndFollower;
class LinkOffer;
}

namespace mitcad::agent {

class ChatInstructionsView;

class ChatPanel : public QWidget {
  Q_OBJECT

public:
  explicit ChatPanel(ChatController& chat, QWidget* parent = nullptr);

  // The message field gets the keyboard (the panel was opened).
  void focusInput();
  // A request that MitCad itself makes (MainWindow::askChat): `send` runs at
  // once, or after Continue when the agent's privacy notice comes first
  // (mitcad#8137). Cancel drops it.
  void ask(std::function<void()> send);
  // Shown or hidden by another frontend while this widget stays hidden (the
  // AppKit Chat card): as the panel's own show and hide.
  void setPresented(bool presented);
  // The streamed answers' rows that wait for the render timer drawn now,
  // as the timer draws them a moment later (the test driver's chat-rows,
  // mitcad#6038, reads them so without a pause of its own).
  void drawPendingRows();

signals:
  // Connect AI Assistant (Claude Desktop, which the chat does not use).
  void connectAssistantRequested();
  // Preferences › AI Assistants.
  void preferencesRequested();
  // Its rows, their texts or its state changed: a frontend that presents
  // the hidden panel elsewhere reads it again.
  void contentChanged();
  // An attached picture to add to the design (mitcad#3438): its file's
  // bytes and its name, from its thumbnail's menu.
  void pictureToComment(const QByteArray& bytes, const QString& name);
  void pictureToImageReference(const QByteArray& bytes, const QString& name);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void showEvent(QShowEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  // A group row of tool calls (mitcad#983): its head (hidden while it has
  // one call) and the calls' rows below it.
  struct ToolGroup {
    QWidget* widget = nullptr;
    QToolButton* head = nullptr;
    QWidget* calls = nullptr;
    QString logged; // the counts last logged
  };

  // Shown: the agent looked for once, the state brought up to date.
  void opened();
  // Shown by Qt or presented elsewhere.
  bool presented() const;
  // The message field's own keys: Enter sends, Esc stops; true when taken.
  bool inputKey(const QKeyEvent* key);
  void showPrivacyNotice();
  void rebuild();
  // `group`: the tool call's group when known (tool_groups), else asked.
  void addRow(int index, const QJsonObject& group = QJsonObject());
  void updateRow(int index);
  // The group row that starts at entry `first`, made at the end of the
  // conversation when it is new.
  ToolGroup& toolGroup(int first);
  // A group's head, its rows shown or not, its log line.
  void applyGroup(const QJsonObject& group);
  void fillRow(QWidget* row, const QJsonObject& entry);
  QWidget* makeRow(const QJsonObject& entry);
  void updateState();
  void submit(ChatController::Delivery delivery = ChatController::Delivery::Correct);
  // A link to an item of the design being written in the message
  // (mitcad#8137): what fits it is offered, and the one chosen written as
  // [[name]]; Send gives the agent what the message links to.
  void offerLinks();
  void insertLink(const QJsonObject& item);
  QString linksContext(const QString& text) const;
  void updateWaiting();
  void editWaiting(const QString& id, const QString& text);
  void send(const QString& text);
  // `withPictures`: the attached pictures and the View's go with it (false:
  // Send Without Pictures).
  void send(const QString& text, bool withPictures);

  // A picture attached to the message (mitcad#3312): its file's bytes, what
  // goes to the agent (its media type read from the data, its name) and its
  // size in pixels.
  struct AttachedPicture {
    QByteArray bytes;
    ChatAgent::Picture picture;
    int width = 0;
    int height = 0;
  };
  // Pictures dropped or pasted on the message field: whether `data` holds
  // any (PNG, JPEG, WebP, SVG or PDF files, SVG or PDF data, or a picture
  // without text), and with `test` false they are attached.
  bool takePictures(const QMimeData* mime, bool test);
  void attachFiles(); // Attach File…
  void addPictureFile(const QString& path);
  // A file's or the clipboard's bytes named `name` attached as what they
  // hold (mitcad#3550): a PNG or JPEG as it is, a WebP or SVG as the
  // picture made from it, a PDF file's chosen pages each as a picture.
  void addReference(const QString& name, const QByteArray& bytes);
  void addPdfPages(const QString& name, const QByteArray& bytes);
  // Why a reference `name` was not attached, logged and in the note.
  void refuseReference(const QString& name, const QString& problem);
  // Attaches `bytes` as the picture `name` when it passes the limits with
  // the ones before it; else the note under the pictures says why.
  bool addPicture(const QString& name, const QByteArray& bytes);
  void removePicture(int index);
  void showPicture(int index);
  // A thumbnail's context menu at `global` (mitcad#3438): the picture to
  // the design as a comment's image or an image reference.
  void showPictureMenu(int index, const QPoint& global);
  // "Chat picture 1 at x,y" for each thumbnail shown, when they moved.
  void logPicturePlaces();
  // The thumbnails again, in their order.
  void updatePictures();
  // The line under the pictures; `problem`: a warning, else information.
  void setPictureNote(const QString& text, bool problem);
  // A refused message given back (ChatController::draftReturned).
  void takeBackDraft(const QString& text, const QList<ChatAgent::Picture>& pictures);
  // Goes to the conversation's end and follows it from now on (a message
  // of the user's own); otherwise the follower keeps the end in view as
  // long as the user has not scrolled back.
  void followEnd();
  QString cardText(const QJsonObject& entry) const;
  // The switcher's agents and the model choice's items, when they changed.
  void updateChoices();
  void applyModel();
  // The effort choice's items for the agent and its model (mitcad#3311).
  void updateEffortChoice();
  void applyEffort();
  // Sign in Again's confirmation for the chosen agent (mitcad#1585).
  QString signInAgainText() const;
  // Attach Conversation… (mitcad#3206): the stored conversations no design
  // holds in its recorded place, each with its preview; the chosen one
  // becomes the open design's (its own set aside after a question).
  void pickConversation(bool earlier);
  void newConversation();
  void clearDesignHistory();
  // Save Conversation to Model (mitcad#3289): the question that says that
  // anyone with the file can read the conversation, then the save.
  void saveConversationToModel();
  // Restore Saved Conversation… (mitcad#3289): the conversation saved in
  // the design's file previewed, and restored after a question in place
  // of the one kept on this computer, which is set aside.
  void restoreSavedConversation();

  ChatController& m_chat;
  QLabel* m_agentName = nullptr;
  QLabel* m_nextAgent = nullptr;
  QLabel* m_earlierHint = nullptr;
  QComboBox* m_agentChoice = nullptr;
  QComboBox* m_modelChoice = nullptr;
  QLabel* m_model = nullptr;
  QStringList m_agentItems; // the switcher's agent ids as shown
  QStringList m_agentLabels; // their names and states, as last logged
  QString m_modelItems;     // the model choice's items as shown (agent, ids)
  // Effort (mitcad#3311): its row, the choice, the reported level and the
  // choice's items as shown (agent, model, ids); Continue at Default after
  // a refused level.
  QWidget* m_effortRow = nullptr;
  QComboBox* m_effortChoice = nullptr;
  QLabel* m_effort = nullptr;
  QString m_effortItems;
  QFrame* m_effortOffer = nullptr;
  QLabel* m_effortOfferText = nullptr;
  QToolButton* m_new = nullptr;
  QToolButton* m_more = nullptr;
  // The Instructions view (mitcad#5776): shown above the conversation
  // while its header button is checked.
  QToolButton* m_instructionsButton = nullptr;
  ChatInstructionsView* m_instructions = nullptr;

  QScrollArea* m_scroll = nullptr;
  EndFollower* m_follower = nullptr; // keeps the conversation's end in view
  QWidget* m_list = nullptr;
  QVBoxLayout* m_listLayout = nullptr;
  QList<QWidget*> m_rows; // a tool call's row sits in its group's widget
  QHash<int, ToolGroup> m_groups; // by the index of their first call

  QLabel* m_state = nullptr;
  // Claude Desktop is connected while the chat cannot work (mitcad#1297):
  // the line that points to it, and Open Claude Desktop.
  QWidget* m_desktopRow = nullptr;
  QLabel* m_desktopHint = nullptr;
  QPushButton* m_openDesktop = nullptr;
  QString m_loggedDesktop; // the state the Claude Desktop line was last logged for
  QFrame* m_notice = nullptr; // the privacy notice before the first message
  QLabel* m_noticeText = nullptr;
  QWidget* m_setupRow = nullptr;
  QPushButton* m_setup = nullptr;
  QLineEdit* m_key = nullptr; // an API agent's key (ChatAgent::asksForKey)
  QPushButton* m_secondary = nullptr;
  QPushButton* m_otherAgent = nullptr; // Use <another agent> (mitcad#1289)
  QPushButton* m_checkAccount = nullptr;
  QFrame* m_accountHelp = nullptr;
  QLabel* m_accountHelpText = nullptr;
  // Sign in Again (mitcad#1585): the button beside Check again, its
  // confirmation, and in How to fix the commands it runs with Copy.
  QPushButton* m_signInAgain = nullptr;
  QFrame* m_signInConfirm = nullptr;
  QLabel* m_signInConfirmText = nullptr;
  QScrollArea* m_signInConfirmScroll = nullptr; // the text's own scroll area (mitcad#1590)
  QWidget* m_signInCommandsRow = nullptr;
  QLabel* m_signInCaption = nullptr;
  QLabel* m_signInCommands = nullptr;
  QPushButton* m_copyCommands = nullptr;
  QString m_loggedTerminal; // the terminal Sign in Again was last logged with
  QWidget* m_inputRow = nullptr;
  QPlainTextEdit* m_input = nullptr;
  LinkOffer* m_links = nullptr;
  QHash<QString, QJsonObject> m_chosenLinks; // by name in lower case
  QToolButton* m_attachSelection = nullptr;
  QToolButton* m_attachComments = nullptr; // the open comments (mitcad#1119)
  QToolButton* m_attachView = nullptr;
  QPushButton* m_send = nullptr;
  QPushButton* m_stop = nullptr;
  QToolButton* m_delivery = nullptr;
  QListWidget* m_waitingList = nullptr;
  QToolButton* m_waitingActions = nullptr;
  QLabel* m_recalledAttachment = nullptr;
  QString m_recalled;
  QStringList m_waitingRows;
  ChatController::Delivery m_deliveryMode = ChatController::Delivery::Correct;
  // The attached pictures (mitcad#3312): Attach File…, the thumbnails'
  // scroll area and row, the line under them, the warning before they go
  // to an agent that takes none.
  QToolButton* m_attachImage = nullptr;
  QScrollArea* m_pictureScroll = nullptr;
  QHBoxLayout* m_pictureRow = nullptr;
  QLabel* m_pictureNote = nullptr;
  QFrame* m_picturesWarning = nullptr;
  QLabel* m_picturesWarningText = nullptr;
  QList<AttachedPicture> m_pictures;
  int m_pasted = 0; // pasted pictures named so far
  QString m_loggedPicturePlaces; // the thumbnails' places as last logged (mitcad#3438)

  QTimer* m_poll = nullptr;   // a missing agent looked for again
  QTimer* m_render = nullptr; // streamed answers drawn a few times a second
  QSet<int> m_dirty;
  QString m_waiting; // the message held by the privacy notice or the pictures warning
  std::function<void()> m_heldAsk; // ask()'s request held by the privacy notice
  QString m_setupAction;
  QString m_loggedState;
  QString m_loggedAgent; // the agent whose state m_loggedState is
  bool m_checked = false; // the agent was looked for since the panel opened
  bool m_presented = false; // shown by another frontend (setPresented)
};

} // namespace mitcad::agent
