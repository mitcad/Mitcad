// SPDX-License-Identifier: MIT
// The chat panel in the window (mitcad#947): View › Chat and its button, the
// panel as a card on the right edge of the Floating layout or as a dock of
// the Docked one, and what the conversation needs of the window: the
// document's undo depth and revision, merge_undo, the selection, a picture
// of the view, the live MCP listener, the agent indicator. The AppKit
// frontend shows the same panel in its Chat card (mitcad#1075).
#include "../MainWindow.hpp"

#include <algorithm>
#include <stdexcept>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QDir>
#include <QDockWidget>
#include <QEvent>
#include <QFileDialog>
#include <QFileInfo>
#include <QFrame>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeySequence>
#include <QLayout>
#include <QMenu>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QSettings>
#include <QSize>
#include <QStandardPaths>
#include <QStringList>
#include <QTabBar>
#include <QTimer>
#include <QUrl>
#include <QtLogging>

#include "../framework/ChromeStyle.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Json.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Ribbon.hpp"
#include "../framework/TitleBar.hpp"
#include "../files/Autosave.hpp"
#include "../files/StartPage.hpp"
#include "../mcp/AgentIndicator.hpp"
#include "../report/FeedbackRefine.hpp"
#include "../report/ReportCenter.hpp"
#include "../WindowManager.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "../platform/NativeDialogs.hpp"
#include "../platform/NativeMacWindow.hpp"
#endif
#include "ChatController.hpp"
#include "ChatPanel.hpp"
#include "../framework/UiSizes.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The Floating Chat card's width (mitcad#3197): 340 px until its left edge
// is dragged, then as dragged and remembered (chat/cardWidth, as the AppKit
// card's), never narrower than the panel's message field and buttons need
// (ChatPanel's 260 px and the card's margins; the AppKit card's least).
constexpr int kChatCardWidth = 340;
constexpr int kChatCardMinimumWidth = 280;
const QString kChatCardWidthKey = QStringLiteral("chat/cardWidth");

// The chat panel in the Floating card (mitcad#1590). The card is as high as
// the right column, which a short window makes lower than the panel's
// minimum; the panel then keeps its minimum height for the card's width
// and scrolls as a whole instead of being squeezed (a confirmation's text
// and buttons cut). With the room it fills the card as before.
class ChatPanelScroll : public QScrollArea {
public:
  explicit ChatPanelScroll(QWidget* panel) {
    setObjectName(QStringLiteral("chatPanelScroll"));
    setFrameShape(QFrame::NoFrame);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setWidgetResizable(false);
    setWidget(panel);
  }

  QSize sizeHint() const override { return widget() != nullptr ? widget()->sizeHint() : QScrollArea::sizeHint(); }

  QSize minimumSizeHint() const override {
    return {widget() != nullptr ? widget()->minimumSizeHint().width() : 0, 0};
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    // The panel's contents changed: its minimum may have too.
    if (watched == widget() && event->type() == QEvent::LayoutRequest) {
      place();
    }
    return QScrollArea::eventFilter(watched, event);
  }

  void resizeEvent(QResizeEvent* event) override {
    QScrollArea::resizeEvent(event);
    place();
  }

  bool viewportEvent(QEvent* event) override {
    // A scroll bar shown or hidden changes the view's width.
    if (event->type() == QEvent::Resize) {
      place();
    }
    return QScrollArea::viewportEvent(event);
  }

private:
  // The view's size, or the panel's minimum height at the view's width
  // where that is more; then its lower part in view, where its actions
  // are (the message, Sign in Again's confirmation).
  void place() {
    QWidget* panel = widget();
    if (panel == nullptr) {
      return;
    }
    const int width = viewport()->width();
    int least = std::max(panel->minimumSizeHint().height(), panel->minimumHeight());
    if (QLayout* layout = panel->layout(); layout != nullptr && layout->hasHeightForWidth()) {
      least = std::max(least, layout->minimumHeightForWidth(width));
    }
    const QSize size(width, std::max(viewport()->height(), least));
    if (panel->size() != size) {
      panel->resize(size);
      verticalScrollBar()->setValue(verticalScrollBar()->maximum());
    }
  }
};

} // namespace

void MainWindow::registerChatCommands() {
  CommandDef chat;
  chat.id = QStringLiteral("view.chat");
  chat.name = tr("Chat");
  chat.icon = QStringLiteral("assistant-chat");
  chat.kind = CommandDef::Kind::Action;
  chat.mode = CommandDef::Mode::Any;
  chat.tooltip = tr("Asks an AI agent to change the open design");
  chat.keywords = {QStringLiteral("ai"),     QStringLiteral("chat"),   QStringLiteral("claude"),
                   QStringLiteral("agent"),  QStringLiteral("prompt"), QStringLiteral("assistant"),
                   QStringLiteral("claude code"), QStringLiteral("codex"), QStringLiteral("model")};
  chat.duringCommands = true;
  chat.shortcut = QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_L);
  chat.run = [this] {
    if (m_chatContainer == nullptr) {
      showHint(tr("The chat is not in this window's layout yet."));
      return;
    }
    setChatShown(m_nativeUi ? !m_nativeChatShown : m_chatContainer->isHidden());
  };
  m_registry->add(chat);
}

mcp::ChatGate* MainWindow::chatGate() const { return m_chat; }

QList<mcp::OutgoingAgent> MainWindow::chatOutgoingAgents() const {
  QList<mcp::OutgoingAgent> outgoing;
  if (m_chat == nullptr) {
    return outgoing;
  }
  for (const agent::ChatAgent* candidate : m_chat->foundAgents()) {
    // "Claude Code (chat panel)", "Claude Code (~/.local/bin, chat panel)".
    const QString name = candidate->place().isEmpty()
                             ? tr("%1 (chat panel)").arg(candidate->name())
                             : tr("%1 (%2, chat panel)").arg(candidate->name(), candidate->place());
    outgoing.append({candidate->id(), name, m_chat->menuState(candidate), agent::ChatController::offered(candidate)});
  }
  return outgoing;
}

void MainWindow::offerChatAgent(const QString& id, bool offered) {
  if (m_chat != nullptr) {
    m_chat->setOffered(id, offered);
  }
}

bool MainWindow::chatReady() const { return m_chat != nullptr && m_chatContainer != nullptr && m_chat->ready(); }

void MainWindow::lookForChatAgent() {
  if (m_chat != nullptr && !m_chat->lookedFor() && m_chat->activity() == agent::ChatController::Activity::Idle) {
    m_chat->refreshSetup(true);
  }
}

void MainWindow::askChat(const QString& text, const QString& context, bool attachView,
                         const QList<QByteArray>& pictures) {
  if (m_chat == nullptr || m_chatContainer == nullptr) {
    showHint(tr("The chat is not in this window's layout yet."));
    return;
  }
  // Over the Start page the Floating layout shows no card: the chat's card
  // shows beside the page while it does (mitcad#2609), until the page goes.
  if (m_floating != nullptr && startPageShown()) {
    m_floating->showOnlyCards({QStringLiteral("startPage"), QStringLiteral("chatCard")});
  }
  if (m_nativeUi ? !m_nativeChatShown : m_chatContainer->isHidden()) {
    setChatShown(true);
    m_chatAskOpened = true;
  }
  // The caller's pictures, unnamed; their media type is read from their
  // data when the message goes (mitcad#3312).
  QList<agent::ChatAgent::Picture> given;
  for (const QByteArray& picture : pictures) {
    given.append(agent::ChatAgent::Picture{QStringLiteral("image/png"), picture, QString()});
  }
  // The agent's privacy notice comes before its first message, also one that
  // the panel's field did not send (mitcad#8137): Continue sends it.
  m_chatPanel->ask([this, text, context, attachView, given] {
    m_chat->send(text, false, attachView, false, context, given);
  });
}

void MainWindow::endChatAsk(const QString& form) {
  if (!m_chatAskOpened) {
    return;
  }
  m_chatAskOpened = false;
  if (m_chatContainer == nullptr || (m_nativeUi ? !m_nativeChatShown : m_chatContainer->isHidden())) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Chat: hidden with the %1 that showed it").arg(form);
  setChatShown(false);
}

QJsonObject MainWindow::mcpFeedbackRefine(const QJsonObject& arguments) {
  // The open Send Feedback form of this window, else of another window's
  // (the chat's design may be in another window than the form).
  WindowManager* manager = windowManager();
  QList<MainWindow*> windows{this};
  if (manager != nullptr) {
    for (MainWindow* window : manager->windows()) {
      if (window != nullptr && window != this) {
        windows << window;
      }
    }
  }
  for (MainWindow* window : std::as_const(windows)) {
    if (window->m_reports == nullptr || !window->m_reports->feedbackFormOpen()) {
      continue;
    }
    QString error;
    QJsonObject filled = window->m_reports->refineFeedback(arguments, &error);
    if (!error.isEmpty()) {
      throw std::runtime_error(error.toStdString());
    }
    filled.insert(QStringLiteral("document"), m_mcpDocumentId);
    return filled;
  }
  qInfo().noquote() << QStringLiteral("Feedback: AI refinement refused, no feedback form open");
  throw std::runtime_error(feedback_refine::noFormText().toStdString());
}

QRect MainWindow::chatArea() const {
  // Where the chat's panel or card is on the screen; none while it is
  // hidden or drawn natively.
  if (m_nativeUi || m_chatContainer == nullptr || m_chatContainer->isHidden() || !m_chatContainer->isVisible()) {
    return QRect();
  }
  return QRect(m_chatContainer->mapToGlobal(QPoint(0, 0)), m_chatContainer->size());
}

void MainWindow::createChat() {
  agent::ChatHost host;
  host.documentState = [this]() -> QJsonObject {
    if (modelBusy()) {
      return {};
    }
    try {
      const QJsonObject document = query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
      return {{QStringLiteral("undo_depth"), document.value(QStringLiteral("undo_depth"))},
              {QStringLiteral("revision"), document.value(QStringLiteral("revision"))},
              {QStringLiteral("sketch"), m_mode == Mode::Sketch},
              {QStringLiteral("panel"), m_mode == Mode::Command || !m_session.isNull()}};
    } catch (const std::exception&) {
      return {};
    }
  };
  host.mergeUndo = [this](int depth, const QString& label) {
    const bool merged = runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                                    {QStringLiteral("depth"), depth},
                                    {QStringLiteral("label"), label}});
    updateActions();
    return merged;
  };
  host.selection = [this]() -> QJsonArray {
    try {
      return mcpUiState().value(QStringLiteral("selection")).toArray();
    } catch (const std::exception&) {
      return {};
    }
  };
  host.viewPicture = [this]() -> QByteArray {
    try {
      // As ui_screenshot gives it to an agent.
      return mcpScreenshot({{QStringLiteral("max_size"), 1024}}).value(QStringLiteral("image_base64")).toString().toLatin1();
    } catch (const std::exception& error) {
      qInfo().noquote() << QStringLiteral("Chat: no picture of the view: %1")
                               .arg(logname::text(QString::fromUtf8(error.what())));
      return {};
    }
  };
  host.listener = [this](QString* reason) {
    if (reason != nullptr) {
      *reason = m_agentIndicator->unavailableReason();
    }
    return m_agentIndicator->listenerInstance();
  };
  host.setWorking = [this](const QString& agentName) { m_agentIndicator->setChatWorking(agentName); };
  host.whenIdle = [this](std::function<void()> call) { whenIdle(this, std::move(call)); };
  host.openUrl = [](const QString& url) { openExternalUrl(QUrl(url)); };
  // The unit of the design's lengths (mitcad#1452), the snapshot's while
  // a job computes the model.
  host.lengthUnit = [this] { return this->lengthUnit(); };
  // The conversation saved in the design file (mitcad#3289).
  host.saveConversation = [this](const QJsonObject& snapshot, QString* where, QString* error) {
    return saveConversationToModel(snapshot, where, error);
  };
  // The open comments (mitcad#1119), shortened to what the agent needs:
  // the full comment is in mitcad://comments. Only those the user
  // approved for AI assistants, as approved now (mitcad#5776).
  host.comments = [this]() -> QJsonArray {
    QJsonArray open;
    const QJsonArray comments = agentComments().value(QStringLiteral("comments")).toArray();
    for (const QJsonValue& value : comments) {
      const QJsonObject comment = value.toObject();
      if (!comment.contains(QStringLiteral("text"))) {
        continue; // waiting for review: never attached
      }
      open.append(QJsonObject{{QStringLiteral("id"), comment.value(QStringLiteral("id"))},
                              {QStringLiteral("text"), comment.value(QStringLiteral("text"))},
                              {QStringLiteral("label"), comment.value(QStringLiteral("label"))},
                              {QStringLiteral("author"), comment.value(QStringLiteral("author"))}});
    }
    return open;
  };
  // The chat's Instructions view and the review (mitcad#5776).
  host.instructions = [this] { return agentInstructionsView(); };
  host.reviewContent = [this] { showAgentContentReview(); };
  host.linkItems = [this](const QString& words) {
    return linkItems({{QStringLiteral("text"), words}, {QStringLiteral("limit"), 40}});
  };
  // The assistants connected to this window (mitcad#1297): the indicator
  // already leaves the chat's own agent out.
  host.assistants = [this]() {
    QStringList labels;
    for (const mcp::ConnectedAgent& connected : m_agentIndicator->agents()) {
      if (!connected.chat) {
        labels << connected.name;
      }
    }
    return labels;
  };
  m_chat = new agent::ChatController(std::move(host), this);
  // The Start page's Suggest with AI follows whether the agent takes a
  // message (mitcad#2609).
  const auto aiChanged = [this] {
    if (m_startPage != nullptr) {
      m_startPage->aiStateChanged();
    }
    // Send Feedback's Refine with AI too (mitcad#2626).
    if (m_reports != nullptr) {
      m_reports->aiStateChanged();
    }
  };
  connect(m_chat, &agent::ChatController::setupChanged, this, aiChanged);
  connect(m_chat, &agent::ChatController::activityChanged, this, aiChanged);
  // Refine with AI in Send Feedback (mitcad#2626): the form asks this
  // window's chat, without the 3D view (a wish is about MitCad, not the
  // design), with the form's screenshot when it goes with the report.
  if (m_reports != nullptr) {
    ReportCenter::AiHooks ai;
    ai.ready = [this] { return chatReady(); };
    ai.lookFor = [this] { lookForChatAgent(); };
    ai.ask = [this](const QString& text, const QString& context, const QByteArray& screenshot) {
      askChat(text, context, false, screenshot.isEmpty() ? QList<QByteArray>() : QList<QByteArray>{screenshot});
    };
    ai.done = [this] { endChatAsk(QStringLiteral("Send Feedback form")); };
    ai.chatArea = [this] { return chatArea(); };
    ai.design = [this] { return designOpen() ? documentName() : QString(); };
    m_reports->setAi(std::move(ai));
  }

  QAction* action = m_registry->action(QStringLiteral("view.chat"));
  if (action != nullptr) {
    action->setCheckable(true);
  }
  noteChatDocument();
  m_chatPanel = new agent::ChatPanel(*m_chat);
  connect(m_chatPanel, &agent::ChatPanel::connectAssistantRequested, this,
          [this] { trigger(QStringLiteral("help.connect_assistant")); });
  connect(m_chatPanel, &agent::ChatPanel::preferencesRequested, this,
          [this] { trigger(QStringLiteral("tools.preferences.agents")); });
  // An attached picture added to the design from its thumbnail (mitcad#3438).
  connect(m_chatPanel, &agent::ChatPanel::pictureToComment, this,
          [this](const QByteArray& bytes, const QString& name) { addChatPictureToComment(bytes, name); });
  connect(m_chatPanel, &agent::ChatPanel::pictureToImageReference, this,
          [this](const QByteArray& bytes, const QString& name) { addChatPictureAsImageReference(bytes, name); });
  if (m_nativeUi) {
    // The AppKit window's Chat card presents the panel through the bridge
    // (createNativeChat, once that window is made); its Qt widget stays
    // hidden.
    m_chatPanel->setParent(this);
    m_chatPanel->hide();
    m_chatContainer = m_chatPanel;
  } else if (chromeStyle() == ChromeStyle::Floating && m_floating != nullptr) {
    auto* card = new GlassCard;
    card->setObjectName(QStringLiteral("chatCard"));
    card->setTitle(tr("Chat"));
    // In a scroll area of its own: a short window scrolls the panel instead
    // of squeezing it (mitcad#1590).
    card->setContent(new ChatPanelScroll(m_chatPanel), QMargins(8, 4, 8, 8));
    // Its width dragged by its left edge, the edge toward the view, and
    // remembered (mitcad#3197, GitHub mitcad/Mitcad#947): the right edge
    // stays, the cube and the upper right cards move with the left one.
    card->setWidthAdjustable(kChatCardMinimumWidth, Qt::LeftEdge);
    const int remembered = QSettings().value(kChatCardWidthKey).toInt();
    if (remembered > 0) {
      qInfo().noquote() << QStringLiteral("Chat card width %1 (remembered)").arg(remembered);
    }
    connect(card, &GlassCard::widthChosen, this, [card] {
      // As the layout placed it (within the view).
      const int width = std::max(card->slot().width(), kChatCardMinimumWidth);
      QSettings().setValue(kChatCardWidthKey, width);
      qInfo().noquote() << QStringLiteral("Chat card width %1 remembered").arg(width);
    });
    // Where its width grip is, for UI tests: "Chat card edge at x,y" (main
    // window coordinates) when it moved.
    new PlaceWatcher(card, [card, logged = QString()]() mutable {
      if (!uiPlacesLogged() || !card->isVisible() || !card->isWidthAdjustable()) {
        return;
      }
      const QPoint at = GlassCard::mapToHost(card, card->widthGripCenter());
      const QString line = QStringLiteral("Chat card edge at %1,%2").arg(at.x()).arg(at.y());
      if (line != logged) {
        logged = line;
        qDebug().noquote() << line;
      }
    });
    m_floating->addCard(card, FloatingLayout::Anchor::Right,
                        {remembered > 0 ? std::max(remembered, kChatCardMinimumWidth) : kChatCardWidth, {}, 1.0, false});
    m_chatContainer = card;
  } else {
    auto* dock = new QDockWidget(tr("Chat"), this);
    dock->setObjectName(QStringLiteral("chatDock"));
    dock->setWidget(m_chatPanel);
    addDockWidget(Qt::RightDockWidgetArea, dock);
    dock->hide();
    m_chatContainer = dock;
    // Closed with the dock's own button: as View › Chat.
    connect(dock->toggleViewAction(), &QAction::toggled, this, [this](bool on) {
      QAction* chatAction = m_registry->action(QStringLiteral("view.chat"));
      if (isVisible() && chatAction != nullptr && chatAction->isChecked() != on) {
        chatAction->setChecked(on);
      }
    });
    if (m_ribbon != nullptr && action != nullptr && m_titleRow == nullptr) {
      // The macOS Docked toolbar: in the tabs' row, before the quick-access
      // group at its right end (mitcad#2082: no column of its own beside the
      // toolbar), its icon as the group's (QuickAccessGroup::setCompact).
      // The top bar of Windows and Linux has its own at its right, as in
      // the Floating layout (below).
      const int icon = qBound(uiIconSize(12), m_ribbon->tabBar()->sizeHint().height() - 12, uiIconSize(18));
      auto* button = new RibbonButton(action, icon);
      // Named for the tests of the bar's colours (mitcad#1245).
      button->setObjectName(QStringLiteral("ribbonToolbarChat"));
      m_ribbon->addTabRowEndWidget(button, true);
    }
  }
  // The AppKit frontend's View menu and toolbar button come with its window
  // (createNativeChat).
  if (!m_nativeUi) {
    addPanelEntry(action, 4); // View › Panels › Chat (mitcad#1975)
  }
  if (auto* titleBar = m_nativeUi ? nullptr : findChild<TitleBar*>()) {
    // Beside the agent indicator in the title bar row.
    auto* button = new CapsuleFrame(kCardRadius); // a top bar pill (mitcad#1990)
    button->setObjectName(QStringLiteral("titleChat"));
    auto* row = new QHBoxLayout(button);
    row->setContentsMargins(4, 2, 4, 3);
    auto* chatButton = new RibbonButton(action, uiIconSize(18));
    // Named for the UI tests (mitcad#3645): its check state beside the card's.
    chatButton->setObjectName(QStringLiteral("titleChatButton"));
    row->addWidget(chatButton);
    // Flat in the Floating row, as the bar's other icon buttons (mitcad#1990).
    button->setFlat(titleBar->isFloatingRow());
    titleBar->setChatButton(button);
  }
  // Looked for again when MitCad comes to the front: an agent installed or
  // signed in meanwhile is used without a restart.
  connect(qApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
    const bool shown = m_nativeUi ? m_nativeChatShown : m_chatContainer != nullptr && !m_chatContainer->isHidden();
    if (state == Qt::ApplicationActive && shown && m_chat->agent()->readiness() != agent::ChatAgent::Readiness::Ready) {
      m_chat->refreshSetup(true);
    }
  });
}

void MainWindow::setChatShown(bool shown) {
  if (m_chatContainer == nullptr) {
    return;
  }
  if (m_nativeUi) {
    // The AppKit Chat card (mitcad#1075): the panel's Qt widget stays
    // hidden; the card shows its native view and gives the message field
    // the keyboard.
    m_nativeChatShown = shown;
    m_chatPanel->setPresented(shown);
#ifdef MITCAD_MACOS_NATIVE_UI
    if (m_nativeWindow) {
      if (m_nativeChatForm) {
        m_nativeChatForm->refresh();
      }
      m_nativeWindow->showChat(shown);
    }
#endif
  } else {
    m_chatContainer->setVisible(shown);
    if (m_floating != nullptr) {
      m_floating->requestLayout();
    }
  }
  if (QAction* action = m_registry->action(QStringLiteral("view.chat"))) {
    action->setChecked(shown);
  }
  qInfo().noquote() << QStringLiteral("Chat %1").arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (shown && m_chatPanel != nullptr && !m_nativeUi) {
    m_chatPanel->focusInput();
  }
}

#ifdef MITCAD_MACOS_NATIVE_UI
void MainWindow::createNativeChat() {
  if (m_chatPanel == nullptr || !m_nativeWindow) {
    return;
  }
  // View › Chat, after the native window's Browser and Timeline: last, as
  // in the Qt frontend's View menu.
  if (QMenu* view = findChild<QMenu*>(QStringLiteral("viewMenu"))) {
    view->addAction(m_registry->action(QStringLiteral("view.chat")));
  }
  m_nativeChatForm = createNativeWidgetView(m_chatPanel);
  m_nativeWindow->setChatView(m_nativeChatForm ? m_nativeChatForm->nativeView() : nullptr);
  // What the hidden panel changes (rows, streamed answers, its state)
  // reaches the card on the next turn, once for a burst of changes; the
  // card then keeps the conversation's end in sight.
  auto* refresh = new QTimer(this);
  refresh->setSingleShot(true);
  refresh->setInterval(0);
  connect(refresh, &QTimer::timeout, this, [this] {
    if (m_nativeChatForm && m_nativeWindow) {
      m_nativeChatForm->refresh();
      m_nativeWindow->setChatView(m_nativeChatForm->nativeView());
    }
  });
  connect(m_chatPanel, &agent::ChatPanel::contentChanged, refresh, qOverload<>(&QTimer::start));
}
#endif

bool MainWindow::saveConversationToModel(const QJsonObject& snapshot, QString* where, QString* error) {
  if (m_filePath.isEmpty()) {
    *error = tr("Save the design first, then save its conversation with it.");
    return false;
  }
  if (!documentFreeNow()) {
    *error = tr("The design is still being computed. Save the conversation again when it is done.");
    return false;
  }
  const QByteArray json = QJsonDocument(snapshot).toJson(QJsonDocument::Compact);
  const rust::String root = find_project(rustStr(m_filePath.toUtf8()));
  if (root.empty()) {
    // A single-file design: its own file, written by Save with the design.
    const rust::String before = m_document->design_conversation();
    try {
      m_document->set_design_conversation(rustStr(json));
    } catch (const std::exception& e) {
      *error = tr("The conversation could not be saved: %1").arg(errorText(e));
      return false;
    }
    if (!save()) {
      // Canceled or failed (Save said why): the design keeps what it had.
      try {
        m_document->set_design_conversation(rust::Str(before.data(), before.size()));
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Chat: the design's saved conversation was not put back: %1")
                                    .arg(logname::text(modelText(e)));
      }
      return false;
    }
    *where = m_filePath;
    return true;
  }
  // A design in a project: a single-file copy outside it, so that no
  // project version holds the conversation.
  const QString suffix = QStringLiteral("mitcad");
  QString folder = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  if (folder.isEmpty() || !find_project(rustStr(QDir(folder).filePath(QStringLiteral("x.mitcad")).toUtf8())).empty()) {
    folder = QDir::homePath();
  }
  QString path = QDir(folder).filePath(
      tr("%1 with conversation").arg(QFileInfo(m_filePath).completeBaseName()) + QLatin1Char('.') + suffix);
  for (;;) {
    QFileDialog dialog(this, tr("Save Conversation to Model"), QFileInfo(path).absolutePath(),
                       tr("MitCad designs (*.%1)").arg(suffix));
    prepareFileDialog(&dialog);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setDefaultSuffix(suffix);
    dialog.selectFile(QFileInfo(path).fileName());
    if (execDialog(&dialog) != QDialog::Accepted || dialog.selectedFiles().isEmpty()) {
      return false;
    }
    path = dialog.selectedFiles().constFirst();
    if (find_project(rustStr(path.toUtf8())).empty()) {
      break;
    }
    sheetWarning(this, tr("Save Conversation to Model"),
                 tr("Choose a place outside projects: a design in a project never holds its conversation, so that "
                    "no project version and nothing sent from the project holds it."));
  }
  if (!documentFreeNow()) { // a job began while the dialog was open
    *error = tr("The design is still being computed. Save the conversation again when it is done.");
    return false;
  }
  try {
    m_document->save_design_copy_with_conversation(rustStr(m_filePath.toUtf8()), rustStr(path.toUtf8()),
                                                   rustStr(json));
  } catch (const std::exception& e) {
    *error = tr("Could not save %1:\n%2").arg(QDir::toNativeSeparators(path), errorText(e));
    return false;
  }
  qInfo().noquote() << QStringLiteral("Chat: a copy of the design with its conversation saved as %1")
                           .arg(QDir::toNativeSeparators(path));
  *where = path;
  return true;
}

void MainWindow::noteChatDocument() {
  if (m_chat != nullptr) {
    // The file's digest as opened or saved: a save at the same path tells
    // the chat to record the file as it is now (mitcad#3206).
    m_chat->documentChanged(m_mcpDocumentId, m_filePath,
                            m_autosave != nullptr ? m_autosave->baseDigest() : QString());
  }
}

} // namespace mitcad
