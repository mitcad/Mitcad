// SPDX-License-Identifier: MIT
#include "ChatPanel.hpp"

#include <algorithm>
#include <functional>
#include <utility>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAction>
#include <QBuffer>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QCoreApplication>
#include <QDateTime>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFontMetrics>
#include <QFrame>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QInputDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeyEvent>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QListWidget>
#include <QListWidgetItem>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QMimeData>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QSize>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTextBlock>
#include <QTextCursor>
#include <QTimer>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>
#include <QWheelEvent>
#include <QtLogging>

#include "../framework/Application.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/EndFollower.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/ConnectAssistantDialog.hpp"
#include "../notebook/LinkOffer.hpp"
#include "../platform/MacDialogs.hpp"
#include "../platform/NativeDialogs.hpp"
#include "../report/ReportCenter.hpp"
#include "../view/CommentImages.hpp"
#include "AccountCheck.hpp"
#include "ChatController.hpp"
#include "ChatInstructionsView.hpp"
#include "ChatLogic.hpp"
#include "ChatReferences.hpp"
#include "ChatRowText.hpp"
#include "ChatSettings.hpp"
#include "SignInCommands.hpp"
#include "SignInTerminal.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::agent {
namespace {

constexpr int kPollMs = 3000;
constexpr int kRenderMs = 60;

// How often a missing agent is looked for: kPollMs, or a UI test's
// MITCAD_TEST_CHAT_POLL_MS (50 ms at least). The chat panel's UI test waits
// for an agent found meanwhile five times and would otherwise wait up to
// kPollMs each time (mitcad#5330).
int pollMs() {
  bool ok = false;
  const int test = qEnvironmentVariableIntValue("MITCAD_TEST_CHAT_POLL_MS", &ok);
  return ok && test >= 50 ? test : kPollMs;
}

// A wrapped text in a scroll area of its own (mitcad#1590): as high as the
// text needs at the area's width while the panel has the room, at least
// `leastLines` lines when it has not, and the rest of the text scrolls. A
// short panel then shrinks the text's view instead of cutting the text.
class TextScroll : public QScrollArea {
public:
  TextScroll(QLabel* text, int leastLines) : m_text(text), m_leastLines(leastLines) {
    setWidgetResizable(true);
    setFrameShape(QFrame::NoFrame);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setWidget(text);
  }

  QSize sizeHint() const override { return {QScrollArea::sizeHint().width(), textHeight()}; }

  QSize minimumSizeHint() const override {
    const int least = m_text->fontMetrics().lineSpacing() * m_leastLines + 2 * frameWidth();
    return {QScrollArea::minimumSizeHint().width(), std::min(textHeight(), least)};
  }

protected:
  bool event(QEvent* event) override {
    // The text changed (or its font): the layout asks for its height again.
    if (event->type() == QEvent::LayoutRequest) {
      updateGeometry();
    }
    return QScrollArea::event(event);
  }

  void resizeEvent(QResizeEvent* event) override {
    QScrollArea::resizeEvent(event);
    if (event->size().width() != event->oldSize().width()) {
      updateGeometry(); // another width wraps the text into another height
    }
  }

private:
  // The text's height at the area's whole width (no scroll bar needed then).
  int textHeight() const {
    const int frame = 2 * frameWidth();
    return m_text->heightForWidth(std::max(1, width() - frame)) + frame;
  }

  QLabel* m_text;
  int m_leastLines;
};

// Where the panel scrolls as a whole (the Floating card of a short window,
// MainWindowChat.cpp, mitcad#1590), `widget` laid out and scrolled into view.
void revealInScrollingPanel(QWidget* panel, QWidget* widget) {
  QWidget* view = panel->parentWidget();
  auto* area = qobject_cast<QScrollArea*>(view != nullptr ? view->parentWidget() : nullptr);
  if (area == nullptr || area->viewport() != view) {
    return;
  }
  QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
  area->ensureWidgetVisible(widget, 0, 0);
}

// The agent's state beside its name in the switcher's list (mitcad#1289):
// "Claude Code · signed in as someone@example.com". The item's text stays
// the name, which the closed choice shows.
constexpr int kAgentStateRole = Qt::UserRole + 1;

// Wheel and arrow navigation choose an agent only while the popup is open.
class AgentChoice : public QComboBox {
public:
  AgentChoice() { Application::keepFieldWheelHandling(*this); }

protected:
  void wheelEvent(QWheelEvent* event) override {
    if (view()->isVisible()) {
      QComboBox::wheelEvent(event);
    } else {
      event->ignore();
    }
  }

  void keyPressEvent(QKeyEvent* event) override {
    if (!view()->isVisible() && (event->key() == Qt::Key_Up || event->key() == Qt::Key_Down)) {
      if (event->modifiers() == Qt::AltModifier && event->key() == Qt::Key_Down) {
        showPopup();
      }
      event->accept();
      return;
    }
    QComboBox::keyPressEvent(event);
  }
};

class AgentChoiceDelegate : public QStyledItemDelegate {
public:
  using QStyledItemDelegate::QStyledItemDelegate;

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    const QString state = index.data(kAgentStateRole).toString();
    if (!state.isEmpty()) {
      option->text = QStringLiteral("%1 · %2").arg(option->text, state);
    }
  }
};

QLabel* wrapped(const QString& objectName) {
  auto* label = new QLabel;
  label->setObjectName(objectName);
  label->setWordWrap(true);
  label->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::LinksAccessibleByMouse);
  // A long word (a path) does not widen the panel.
  label->setMinimumWidth(1);
  return label;
}

QString role(const QJsonObject& entry) { return entry.value(QStringLiteral("role")).toString(); }

// A group's rows, indented below its head.
constexpr int kGroupIndent = 16;

// A tool call's or a group's head (mitcad#983): its text from the left on
// every platform and the error colour only while `failed`. Every head has a
// style sheet, so that every one is drawn the same way (a platform style
// centres a tool button's text, which an error-coloured head did not).
void setHeadTone(QToolButton* head, bool failed) {
  const QString tone = failed ? QStringLiteral("failed") : QStringLiteral("plain");
  if (head->property("headTone").toString() == tone) {
    return;
  }
  head->setProperty("headTone", tone);
  setErrorStyleSheet(head, failed ? QStringLiteral("color: %1;") : QStringLiteral("color: palette(button-text);"));
}

// A head that opens what is below it.
QToolButton* rowHead(const QString& objectName) {
  auto* head = new QToolButton;
  head->setObjectName(objectName);
  head->setCheckable(true);
  head->setAutoRaise(true);
  head->setArrowType(Qt::RightArrow);
  head->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  // Its text is cut, not the panel widened (the tooltip has all of it).
  head->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
  setHeadTone(head, false);
  return head;
}

// The rows of a group's calls that show in `panel` (hidden itself while
// the AppKit Chat card presents it).
int shownRows(const QWidget* calls, const QWidget* panel) {
  int shown = 0;
  const QList<QWidget*> rows = calls->findChildren<QWidget*>(QStringLiteral("chatTool"), Qt::FindDirectChildrenOnly);
  for (const QWidget* row : rows) {
    if (row->isVisibleTo(panel)) {
      ++shown;
    }
  }
  return shown;
}

// The message field. The AppKit frontend's text view gives it its keys
// first (NativeTextEditorCommands), so Enter sends and Esc stops there too.
class ChatInput : public QPlainTextEdit, public NativeTextEditorCommands {
public:
  std::function<bool(const QKeyEvent*)> keyCommand;
  // Pictures dropped or pasted (mitcad#3312): whether the data holds any,
  // and (test false) taken; anything else is the field's own as before.
  std::function<bool(const QMimeData*, bool)> pictures;
  bool nativeTextKey(QKeyEvent* event) override { return keyCommand && keyCommand(event); }
  QListWidget* nativeTextCompletions() const override { return nullptr; }
  void nativeTextComplete(int) override {}

protected:
  bool canInsertFromMimeData(const QMimeData* source) const override {
    return (pictures && pictures(source, true)) || QPlainTextEdit::canInsertFromMimeData(source);
  }
  void insertFromMimeData(const QMimeData* source) override {
    if (pictures && pictures(source, false)) {
      return;
    }
    QPlainTextEdit::insertFromMimeData(source);
  }
};

// The PNG and JPEG files (mitcad#3312) and the WebP, SVG and PDF files
// (mitcad#3550) among a drop's or a copy's local files, in their order;
// other files (CAD files, DXF) are not taken.
QStringList pictureFiles(const QMimeData* data) {
  QStringList files;
  if (data == nullptr || !data->hasUrls()) {
    return files;
  }
  const QList<QUrl> urls = data->urls();
  for (const QUrl& url : urls) {
    if (!url.isLocalFile()) {
      continue;
    }
    const QString path = url.toLocalFile();
    if (isReferenceFileName(path)) {
      files << path;
    }
  }
  return files;
}

// The clipboard's or a drop's own data of a reference (mitcad#3550): its
// media type and the name it is attached as ("pasted-1.pdf").
// A PDF or an SVG copied as such is taken even with a text beside it; a
// WebP, as other pictures, only without text.
struct ReferenceData {
  const char* format;
  const char* suffix;
  bool withText;
};
constexpr ReferenceData kReferenceData[] = {
    {"application/pdf", "pdf", true}, {"image/svg+xml", "svg", true}, {"image/webp", "webp", false}};

// The reference data `mime` carries, or nullptr.
const ReferenceData* referenceData(const QMimeData* mime) {
  for (const ReferenceData& data : kReferenceData) {
    if (mime->hasFormat(QLatin1String(data.format)) && (data.withText || !mime->hasText())) {
      return &data;
    }
  }
  return nullptr;
}

// The cursor shows that MitCad works while references are decoded or
// rendered.
class BusyCursor {
public:
  BusyCursor() { QGuiApplication::setOverrideCursor(Qt::WaitCursor); }
  ~BusyCursor() { QGuiApplication::restoreOverrideCursor(); }
  BusyCursor(const BusyCursor&) = delete;
  BusyCursor& operator=(const BusyCursor&) = delete;
};

constexpr int kThumbnailSize = 48;

} // namespace

ChatPanel::ChatPanel(ChatController& chat, QWidget* parent) : QWidget(parent), m_chat(chat) {
  setObjectName(QStringLiteral("chatPanel"));
  setMinimumWidth(260);
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(6);

  // The header: the agent (a choice once several are found), New
  // conversation and the panel's menu; below it the model.
  auto* header = new QHBoxLayout;
  header->setSpacing(4);
  m_agentName = new QLabel;
  m_agentName->setObjectName(QStringLiteral("chatAgent"));
  m_agentChoice = new AgentChoice;
  m_agentChoice->setObjectName(QStringLiteral("chatAgentChoice"));
  m_agentChoice->setToolTip(tr("Choose the agent for the next message in this conversation"));
  m_agentChoice->setItemDelegate(new AgentChoiceDelegate(m_agentChoice));
  // The AppKit popup shows the state under each name (mitcad#1358).
  m_agentChoice->setProperty("nativeItemDetailRole", kAgentStateRole);
  m_agentChoice->hide();
  m_modelChoice = new QComboBox;
  m_modelChoice->setObjectName(QStringLiteral("chatModelChoice"));
  m_modelChoice->setEditable(true);
  m_modelChoice->setInsertPolicy(QComboBox::NoInsert);
  m_modelChoice->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_modelChoice->setMinimumContentsLength(10);
  m_modelChoice->setToolTip(tr("The model the agent uses; a name can be typed"));
  m_model = new QLabel;
  m_model->setObjectName(QStringLiteral("chatModel"));
  // Quiet, not greyed (mitcad#6415), in the layout's role (mitcad#6455).
  setRoleStyleSheet(m_model, quietTextRole());
  m_model->setMinimumWidth(1);
  // The reasoning effort (mitcad#3311): Default and the agent's levels for
  // the model (Claude Code's take a typed one too); the level the agent
  // reports beside it, quiet as the model's.
  m_effortChoice = new QComboBox;
  m_effortChoice->setObjectName(QStringLiteral("chatEffortChoice"));
  m_effortChoice->setInsertPolicy(QComboBox::NoInsert);
  m_effortChoice->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_effortChoice->setMinimumContentsLength(10);
  m_effortChoice->setToolTip(tr("Higher effort can take more time and allowance and does not guarantee a better result"));
  m_effort = new QLabel;
  m_effort->setObjectName(QStringLiteral("chatEffort"));
  setRoleStyleSheet(m_effort, quietTextRole());
  m_effort->setMinimumWidth(1);
  m_new = new QToolButton;
  m_new->setObjectName(QStringLiteral("chatNew"));
  m_new->setText(tr("New Conversation"));
  m_new->setIcon(themeIcon(QStringLiteral("add")));
  m_new->setToolButtonStyle(Qt::ToolButtonIconOnly);
  m_new->setToolTip(tr("New conversation"));
  m_new->setAutoRaise(true);
  m_more = new QToolButton;
  m_more->setObjectName(QStringLiteral("chatMore"));
  m_more->setText(QStringLiteral("…"));
  m_more->setToolTip(tr("More"));
  m_more->setAutoRaise(true);
  m_more->setPopupMode(QToolButton::InstantPopup);
  auto* menu = new QMenu(m_more);
  auto* start = menu->addAction(tr("New Conversation…"), this, &ChatPanel::newConversation);
  connect(menu, &QMenu::aboutToShow, start, [this, start] { start->setEnabled(m_new->isEnabled()); });
  menu->addAction(tr("Clear History of This Design…"), this, &ChatPanel::clearDesignHistory);
  // A conversation kept for a design that was moved before MitCad could
  // follow it (mitcad#3206): a saved design, while the agent is idle.
  QAction* earlier = menu->addAction(tr("Earlier Conversations of This Design…"), this,
                                     [this] { pickConversation(true); });
  earlier->setObjectName(QStringLiteral("chatEarlierConversations"));
  connect(menu, &QMenu::aboutToShow, earlier, [this, earlier] { earlier->setEnabled(m_chat.canReopenConversation()); });
  QAction* attach = menu->addAction(tr("Attach Conversation…"), this, [this] { pickConversation(false); });
  attach->setObjectName(QStringLiteral("chatAttachConversation"));
  connect(menu, &QMenu::aboutToShow, attach, [this, attach] { attach->setEnabled(m_chat.canAttach()); });
  // The conversation saved in the design file, to take it to another
  // computer (mitcad#3289), and one such file holds that differs from the
  // one kept here.
  QAction* saveToModel =
      menu->addAction(tr("Save Conversation to Model"), this, [this] { saveConversationToModel(); });
  saveToModel->setObjectName(QStringLiteral("chatSaveConversation"));
  QAction* restoreSaved =
      menu->addAction(tr("Restore Saved Conversation…"), this, [this] { restoreSavedConversation(); });
  restoreSaved->setObjectName(QStringLiteral("chatRestoreConversation"));
  connect(menu, &QMenu::aboutToShow, saveToModel, [this, saveToModel, restoreSaved] {
    saveToModel->setEnabled(m_chat.canSaveToModel());
    restoreSaved->setEnabled(m_chat.hasSavedConversation() && m_chat.canAttach());
  });
  menu->addSeparator();
  menu->addAction(tr("Chat Preferences…"), this, [this] { emit preferencesRequested(); });
  m_more->setMenu(menu);
  header->addWidget(m_agentName);
  header->addWidget(m_agentChoice);
  header->addStretch(1);
  // The Instructions view (mitcad#5776): the design's and the project's
  // instructions with what the assistant may read of them.
  m_instructionsButton = new QToolButton;
  m_instructionsButton->setObjectName(QStringLiteral("chatInstructionsButton"));
  m_instructionsButton->setText(tr("Instructions"));
  m_instructionsButton->setToolTip(tr("Shows the instructions for AI assistants of this design and its project"));
  m_instructionsButton->setAutoRaise(true);
  m_instructionsButton->setCheckable(true);
  header->addWidget(m_instructionsButton);
  header->addWidget(m_new);
  header->addWidget(m_more);
  column->addLayout(header);
  m_instructions = new ChatInstructionsView(m_chat);
  m_instructions->hide();
  column->addWidget(m_instructions);
  connect(m_instructionsButton, &QToolButton::toggled, this, [this](bool shown) {
    if (shown) {
      m_instructions->refresh();
    }
    m_instructions->setVisible(shown);
  });
  auto* modelRow = new QHBoxLayout;
  modelRow->setSpacing(4);
  auto* modelLabel = new QLabel(tr("Model:"));
  modelLabel->setBuddy(m_modelChoice);
  modelRow->addWidget(modelLabel);
  modelRow->addWidget(m_modelChoice);
  modelRow->addWidget(m_model, 1);
  column->addLayout(modelRow);
  // Effort, under Model: hidden for an agent that offers no levels.
  m_effortRow = new QWidget;
  m_effortRow->setObjectName(QStringLiteral("chatEffortRow"));
  auto* effortLine = new QHBoxLayout(m_effortRow);
  effortLine->setContentsMargins(0, 0, 0, 0);
  effortLine->setSpacing(4);
  auto* effortLabel = new QLabel(tr("Effort:"));
  effortLabel->setBuddy(m_effortChoice);
  effortLine->addWidget(effortLabel);
  effortLine->addWidget(m_effortChoice);
  effortLine->addWidget(m_effort, 1);
  m_effortRow->hide();
  column->addWidget(m_effortRow);
  connect(m_effortChoice, &QComboBox::activated, this, [this](int) { applyEffort(); });
  connect(m_new, &QToolButton::clicked, this, &ChatPanel::newConversation);
  connect(m_agentChoice, &QComboBox::activated, this,
          [this](int index) { m_chat.chooseAgent(m_agentChoice->itemData(index).toString()); });
  connect(m_modelChoice, &QComboBox::activated, this, [this](int) { applyModel(); });
  connect(m_modelChoice->lineEdit(), &QLineEdit::editingFinished, this, [this] { applyModel(); });

  m_nextAgent = wrapped(QStringLiteral("chatNextAgent"));
  m_nextAgent->setTextFormat(Qt::PlainText);
  m_nextAgent->hide();
  column->addWidget(m_nextAgent);
  m_earlierHint = wrapped(QStringLiteral("chatEarlierConversationHint"));
  m_earlierHint->setText(tr("Reopen an earlier conversation from … › Earlier Conversations of This Design…."));
  m_earlierHint->hide();
  column->addWidget(m_earlierHint);

  // The conversation.
  m_scroll = new QScrollArea;
  m_scroll->setObjectName(QStringLiteral("chatConversation"));
  m_scroll->setWidgetResizable(true);
  m_scroll->setFrameShape(QFrame::NoFrame);
  m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  // The end in view as the answers arrive and grow (mitcad#2961).
  m_follower = new EndFollower(m_scroll->verticalScrollBar());
  m_list = new QWidget;
  m_list->setObjectName(QStringLiteral("chatList"));
  m_listLayout = new QVBoxLayout(m_list);
  m_listLayout->setContentsMargins(0, 0, 4, 0);
  m_listLayout->setSpacing(8);
  m_listLayout->addStretch(1);
  m_scroll->setWidget(m_list);
  column->addWidget(m_scroll, 1);

  m_state = new QLabel;
  m_state->setObjectName(QStringLiteral("chatState"));
  m_state->setWordWrap(true);
  m_state->setTextFormat(Qt::PlainText);
  column->addWidget(m_state);

  // A refused effort level (mitcad#3311): Continue at Default sends the
  // refused message again in the same conversation; the field's draft stays.
  m_effortOffer = new QFrame;
  m_effortOffer->setObjectName(QStringLiteral("chatEffortRefused"));
  m_effortOffer->setFrameShape(QFrame::StyledPanel);
  auto* offerColumn = new QVBoxLayout(m_effortOffer);
  m_effortOfferText = wrapped(QStringLiteral("chatEffortRefusedText"));
  m_effortOfferText->setTextFormat(Qt::PlainText);
  offerColumn->addWidget(m_effortOfferText);
  auto* offerLine = new QHBoxLayout;
  offerLine->setContentsMargins(0, 0, 0, 0);
  auto* atDefault = new QPushButton(tr("Continue at Default"));
  atDefault->setObjectName(QStringLiteral("chatEffortDefault"));
  offerLine->addWidget(atDefault);
  offerLine->addStretch(1);
  offerColumn->addLayout(offerLine);
  m_effortOffer->hide();
  column->addWidget(m_effortOffer);
  connect(atDefault, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: Continue at Default");
    m_chat.continueAtDefaultEffort();
  });

  // Claude Desktop connected while this chat cannot work (mitcad#1297): the
  // requests go there; above How to fix.
  m_desktopRow = new QWidget;
  m_desktopRow->setObjectName(QStringLiteral("chatDesktopRow"));
  auto* desktopColumn = new QVBoxLayout(m_desktopRow);
  desktopColumn->setContentsMargins(0, 0, 0, 0);
  desktopColumn->setSpacing(4);
  m_desktopHint = wrapped(QStringLiteral("chatDesktopHint"));
  m_desktopHint->setTextFormat(Qt::PlainText);
  desktopColumn->addWidget(m_desktopHint);
  auto* desktopLine = new QHBoxLayout;
  desktopLine->setContentsMargins(0, 0, 0, 0);
  m_openDesktop = new QPushButton(tr("Open Claude Desktop"));
  m_openDesktop->setObjectName(QStringLiteral("chatOpenDesktop"));
  desktopLine->addWidget(m_openDesktop);
  desktopLine->addStretch(1);
  desktopColumn->addLayout(desktopLine);
  m_desktopRow->hide();
  column->addWidget(m_desktopRow);
  connect(m_openDesktop, &QPushButton::clicked, this, [this] { m_chat.openClaudeDesktop(); });

  // The privacy notice, once per agent, before its first message.
  m_notice = new QFrame;
  m_notice->setObjectName(QStringLiteral("chatPrivacy"));
  m_notice->setFrameShape(QFrame::StyledPanel);
  auto* noticeColumn = new QVBoxLayout(m_notice);
  m_noticeText = wrapped(QStringLiteral("chatPrivacyText"));
  noticeColumn->addWidget(m_noticeText);
  // Accept and cancel in the platform's order (mitcad#3027).
  auto* noticeButtons = new QDialogButtonBox;
  auto* cancel = new QPushButton(tr("Cancel"));
  cancel->setObjectName(QStringLiteral("chatCancel"));
  auto* proceed = new QPushButton(tr("Continue"));
  proceed->setObjectName(QStringLiteral("chatContinue"));
  proceed->setDefault(true);
  noticeButtons->addButton(proceed, QDialogButtonBox::AcceptRole);
  noticeButtons->addButton(cancel, QDialogButtonBox::RejectRole);
  noticeColumn->addWidget(noticeButtons);
  m_notice->hide();
  column->addWidget(m_notice);
  connect(cancel, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: privacy notice cancelled");
    m_notice->hide();
    m_heldAsk = nullptr;
    // A request from elsewhere held no message: the field keeps its draft.
    if (!m_waiting.isEmpty()) {
      m_input->setPlainText(m_waiting);
      m_waiting.clear();
    }
    updateState();
  });
  connect(proceed, &QPushButton::clicked, this, [this] {
    m_chat.acceptPrivacyNotice();
    m_notice->hide();
    const QString text = m_waiting;
    m_waiting.clear();
    const std::function<void()> held = std::exchange(m_heldAsk, nullptr);
    send(text);
    if (held) {
      held(); // after the user's own message, which came first
    }
  });

  // The setup's one action.
  m_setupRow = new QWidget;
  auto* setupLine = new QHBoxLayout(m_setupRow);
  setupLine->setContentsMargins(0, 0, 0, 0);
  // An API agent's key, typed in place (phase 2 of mitcad#947).
  m_key = new QLineEdit;
  m_key->setObjectName(QStringLiteral("chatApiKey"));
  m_key->setEchoMode(QLineEdit::Password);
  m_key->setPlaceholderText(tr("API key"));
  m_key->hide();
  setupLine->addWidget(m_key, 1);
  m_setup = new QPushButton;
  m_setup->setObjectName(QStringLiteral("chatSetup"));
  m_secondary = new QPushButton(tr("Connect AI Assistant…"));
  m_secondary->setObjectName(QStringLiteral("chatConnectAssistant"));
  m_secondary->setFlat(true);
  // Another agent found that is ready, where this one cannot be used
  // (mitcad#1289).
  m_otherAgent = new QPushButton;
  m_otherAgent->setObjectName(QStringLiteral("chatOtherAgent"));
  m_otherAgent->setFlat(true);
  m_otherAgent->hide();
  setupLine->addWidget(m_setup);
  setupLine->addWidget(m_secondary);
  setupLine->addWidget(m_otherAgent);
  m_checkAccount = new QPushButton(tr("Check again"));
  m_checkAccount->setObjectName(QStringLiteral("chatCheckAccount"));
  m_checkAccount->hide();
  setupLine->addWidget(m_checkAccount);
  // The agent's own sign-out and sign-in in a terminal (mitcad#1585).
  m_signInAgain = new QPushButton(tr("Sign in Again…"));
  m_signInAgain->setObjectName(QStringLiteral("chatSignInAgain"));
  m_signInAgain->hide();
  setupLine->addWidget(m_signInAgain);
  setupLine->addStretch(1);
  column->addWidget(m_setupRow);
  // Sign in Again's confirmation: what will happen, before it starts.
  m_signInConfirm = new QFrame;
  m_signInConfirm->setObjectName(QStringLiteral("chatSignInAgainConfirm"));
  m_signInConfirm->setFrameShape(QFrame::StyledPanel);
  auto* confirmColumn = new QVBoxLayout(m_signInConfirm);
  m_signInConfirmText = wrapped(QStringLiteral("chatSignInAgainText"));
  m_signInConfirmText->setTextFormat(Qt::PlainText);
  // A short panel scrolls the text above the buttons instead of cutting it
  // (mitcad#1590).
  m_signInConfirmScroll = new TextScroll(m_signInConfirmText, 5);
  m_signInConfirmScroll->setObjectName(QStringLiteral("chatSignInAgainTextScroll"));
  confirmColumn->addWidget(m_signInConfirmScroll, 1);
  // Accept and cancel in the platform's order (mitcad#3027).
  auto* confirmButtons = new QDialogButtonBox;
  auto* confirmCancel = new QPushButton(tr("Cancel"));
  confirmCancel->setObjectName(QStringLiteral("chatSignInAgainCancel"));
  auto* confirmStart = new QPushButton(tr("Sign in Again"));
  confirmStart->setObjectName(QStringLiteral("chatSignInAgainStart"));
  confirmStart->setDefault(true);
  confirmButtons->addButton(confirmStart, QDialogButtonBox::AcceptRole);
  confirmButtons->addButton(confirmCancel, QDialogButtonBox::RejectRole);
  confirmColumn->addWidget(confirmButtons);
  m_signInConfirm->hide();
  column->addWidget(m_signInConfirm);
  m_accountHelp = new QFrame;
  m_accountHelp->setObjectName(QStringLiteral("chatAccountHelp"));
  m_accountHelp->setFrameShape(QFrame::StyledPanel);
  auto* helpColumn = new QVBoxLayout(m_accountHelp);
  m_accountHelpText = wrapped(QStringLiteral("chatAccountHelpText"));
  helpColumn->addWidget(m_accountHelpText);
  // The commands Sign in Again runs, to run by hand (no terminal found, or
  // one of the user's own), with Copy.
  m_signInCommandsRow = new QWidget;
  m_signInCommandsRow->setObjectName(QStringLiteral("chatSignInCommandsRow"));
  auto* commandsColumn = new QVBoxLayout(m_signInCommandsRow);
  commandsColumn->setContentsMargins(0, 0, 0, 0);
  commandsColumn->setSpacing(4);
  m_signInCaption = wrapped(QStringLiteral("chatSignInCaption"));
  m_signInCaption->setTextFormat(Qt::PlainText);
  commandsColumn->addWidget(m_signInCaption);
  m_signInCommands = wrapped(QStringLiteral("chatSignInCommands"));
  m_signInCommands->setTextFormat(Qt::PlainText);
  m_signInCommands->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  commandsColumn->addWidget(m_signInCommands);
  auto* copyLine = new QHBoxLayout;
  copyLine->setContentsMargins(0, 0, 0, 0);
  m_copyCommands = new QPushButton(tr("Copy"));
  m_copyCommands->setObjectName(QStringLiteral("chatSignInCommandsCopy"));
  copyLine->addWidget(m_copyCommands);
  copyLine->addStretch(1);
  commandsColumn->addLayout(copyLine);
  m_signInCommandsRow->hide();
  helpColumn->addWidget(m_signInCommandsRow);
  m_accountHelp->hide();
  column->addWidget(m_accountHelp);
  connect(m_checkAccount, &QPushButton::clicked, this, [this] { m_chat.checkAccount(); });
  connect(m_signInAgain, &QPushButton::clicked, this, [this] {
    const QString text = signInAgainText();
    m_signInConfirmText->setText(text);
    m_signInConfirmScroll->updateGeometry(); // the new text's height
    m_signInConfirmScroll->verticalScrollBar()->setValue(0);
    m_signInConfirm->show();
    revealInScrollingPanel(this, m_signInConfirm);
    qInfo().noquote() << QStringLiteral("Chat: Sign in Again asked: %1")
                             .arg(QString(text).replace(QLatin1Char('\n'), QStringLiteral(" | ")));
    updateState();
  });
  connect(confirmCancel, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: Sign in Again cancelled");
    m_signInConfirm->hide();
    updateState();
  });
  connect(confirmStart, &QPushButton::clicked, this, [this] {
    m_signInConfirm->hide();
    ChatAgent* agent = m_chat.agent();
    const QString heading = tr("MitCad: signing out of %1 and signing in again.").arg(agent->name());
    const QString closing = SignInTerminal::shell() == ScriptShell::WindowsCmd
                                ? tr("Done. Close this window and go back to MitCad: it checks the account again.")
                                : tr("Done. Press Enter, then go back to MitCad: it checks the account again.");
    QString error;
    if (!m_chat.signInAgain(heading, closing, &error)) {
      // How to fix shows the commands to run by hand.
      m_accountHelp->show();
    }
    updateState();
  });
  connect(m_copyCommands, &QPushButton::clicked, this, [this] {
    QGuiApplication::clipboard()->setText(m_signInCommands->text());
    qInfo().noquote() << QStringLiteral("Chat: sign-in commands copied: %1")
                             .arg(QString(m_signInCommands->text()).replace(QLatin1Char('\n'), QStringLiteral(" | ")));
  });
  connect(m_setup, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: %1").arg(m_setup->text());
    if (m_setupAction == QStringLiteral("install")) {
      m_chat.openInstallPage();
    } else if (m_setupAction == QStringLiteral("signin")) {
      m_chat.signIn();
    } else if (m_setupAction == QStringLiteral("key")) {
      const QString key = m_key->text().trimmed();
      m_key->clear();
      m_chat.setApiKey(key);
    } else if (m_setupAction == QStringLiteral("preferences")) {
      emit preferencesRequested();
    } else if (m_setupAction == QStringLiteral("check")) {
      m_chat.refreshSetup(true);
    } else if (m_setupAction == QStringLiteral("account-help")) {
      m_accountHelp->setVisible(!m_accountHelp->isVisibleTo(this));
      emit contentChanged();
    }
  });
  connect(m_secondary, &QPushButton::clicked, this, [this] { emit connectAssistantRequested(); });
  connect(m_otherAgent, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: %1").arg(m_otherAgent->text());
    m_chat.chooseAgent(m_otherAgent->property("chatAgentId").toString());
  });
  connect(m_key, &QLineEdit::returnPressed, m_setup, &QPushButton::click);

  // The message, what goes with it, Send.
  m_inputRow = new QWidget;
  auto* inputColumn = new QVBoxLayout(m_inputRow);
  inputColumn->setContentsMargins(0, 0, 0, 0);
  inputColumn->setSpacing(4);
  m_recalledAttachment = wrapped(QStringLiteral("chatRecalledAttachments"));
  m_recalledAttachment->hide();
  inputColumn->addWidget(m_recalledAttachment);
  // The attached pictures above the field (mitcad#3312): numbered
  // thumbnails in a row that scrolls sideways, and the line under them.
  m_pictureScroll = new QScrollArea;
  m_pictureScroll->setObjectName(QStringLiteral("chatPictures"));
  m_pictureScroll->setWidgetResizable(true);
  m_pictureScroll->setFrameShape(QFrame::NoFrame);
  m_pictureScroll->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  auto* pictureStrip = new QWidget;
  m_pictureRow = new QHBoxLayout(pictureStrip);
  m_pictureRow->setContentsMargins(0, 0, 0, 0);
  m_pictureRow->setSpacing(4);
  m_pictureRow->addStretch(1);
  m_pictureScroll->setWidget(pictureStrip);
  m_pictureScroll->hide();
  inputColumn->addWidget(m_pictureScroll);
  // Where the thumbnails are, for UI tests (mitcad#3438): logged again when
  // something else moves them.
  new PlaceWatcher(m_pictureScroll, [this] { logPicturePlaces(); });
  m_pictureNote = wrapped(QStringLiteral("chatPictureNote"));
  m_pictureNote->hide();
  inputColumn->addWidget(m_pictureNote);
  auto* input = new ChatInput;
  input->keyCommand = [this](const QKeyEvent* key) { return inputKey(key); };
  input->pictures = [this](const QMimeData* mime, bool test) { return takePictures(mime, test); };
  m_input = input;
  m_input->setObjectName(QStringLiteral("chatInput"));
  m_input->setPlaceholderText(tr("Describe a change to the design"));
  m_input->setTabChangesFocus(true);
  m_input->setFixedHeight(m_input->fontMetrics().lineSpacing() * 4 + 12);
  m_input->installEventFilter(this);
  inputColumn->addWidget(m_input);
  connect(m_input, &QPlainTextEdit::cursorPositionChanged, this, [this] { offerLinks(); });
  auto* controls = new QHBoxLayout;
  controls->setSpacing(4);
  m_attachSelection = new QToolButton;
  m_attachSelection->setObjectName(QStringLiteral("chatAttachSelection"));
  m_attachSelection->setText(tr("Selection"));
  m_attachSelection->setToolTip(tr("The selected items go with the message"));
  m_attachSelection->setCheckable(true);
  m_attachSelection->setChecked(true);
  // The open comments of the design go with the message (mitcad#1119).
  m_attachComments = new QToolButton;
  m_attachComments->setObjectName(QStringLiteral("chatAttachComments"));
  m_attachComments->setText(tr("To-dos"));
  m_attachComments->setToolTip(tr("The open to-dos of the design go with the message"));
  m_attachComments->setCheckable(true);
  m_attachComments->setChecked(true);
  m_attachView = new QToolButton;
  m_attachView->setObjectName(QStringLiteral("chatAttachView"));
  m_attachView->setText(tr("View"));
  m_attachView->setToolTip(tr("A picture of the view goes with the message"));
  m_attachView->setCheckable(true);
  // Pictures of the user's own (mitcad#3312).
  m_attachImage = new QToolButton;
  m_attachImage->setObjectName(QStringLiteral("chatAttachImage"));
  m_attachImage->setText(tr("Attach File…"));
  m_attachImage->setIcon(themeIcon(QStringLiteral("attach-add")));
  m_attachImage->setToolButtonStyle(Qt::ToolButtonIconOnly);
  // WebP, SVG and PDF too (mitcad#3550); which of them this build reads.
  m_attachImage->setToolTip(tr("Attach a picture, an SVG drawing or PDF pages to the message"));
  // With what the build was configured with (mitcad#5480): the tests
  // require "readable" for each configured one.
  qInfo().noquote() << referenceFormatsLine();
  m_send = new QPushButton(tr("Send"));
  m_send->setObjectName(QStringLiteral("chatSend"));
  m_send->setDefault(true);
  controls->addWidget(m_attachSelection);
  controls->addWidget(m_attachComments);
  controls->addWidget(m_attachView);
  controls->addWidget(m_attachImage);
  controls->addStretch(1);
  inputColumn->addLayout(controls);
  auto* actions = new QHBoxLayout;
  actions->setSpacing(4);
  actions->addStretch(1);
  actions->addWidget(m_send);
  m_stop = new QPushButton(tr("Stop"));
  m_stop->setObjectName(QStringLiteral("chatStop"));
  actions->addWidget(m_stop);
  m_delivery = new QToolButton;
  m_delivery->setObjectName(QStringLiteral("chatDeliveryActions"));
  m_delivery->setText(QStringLiteral("…"));
  m_delivery->setToolTip(tr("Message actions"));
  m_delivery->setAccessibleName(tr("Message actions"));
  m_delivery->setPopupMode(QToolButton::InstantPopup);
  auto* deliveryMenu = new QMenu(m_delivery);
  deliveryMenu->addAction(tr("Queue for Next Turn"), this, [this] { submit(ChatController::Delivery::Next); });
  deliveryMenu->addAction(tr("Stop and Send"), this, [this] { submit(ChatController::Delivery::Replace); });
  deliveryMenu->addAction(tr("Refresh Attachments"), this, [this] {
    QString reason;
    if (!m_recalled.isEmpty() && !m_chat.refreshWaiting(m_recalled, &reason) && !reason.isEmpty()) {
      setPictureNote(reason, true);
    }
  });
  deliveryMenu->addAction(tr("Cancel Edit"), this, [this] {
    if (!m_recalled.isEmpty()) {
      const QString id = std::exchange(m_recalled, {});
      m_chat.editWaiting(id, {}, true);
      m_input->clear();
      updateState();
    }
  });
  connect(deliveryMenu, &QMenu::aboutToShow, this, [this, deliveryMenu] {
    const auto choices = deliveryMenu->actions();
    const bool running = m_chat.activity() == ChatController::Activity::Working ||
                         m_chat.activity() == ChatController::Activity::Starting;
    choices[0]->setEnabled(running);
    choices[1]->setEnabled(running);
    choices[2]->setVisible(!m_recalled.isEmpty());
    choices[3]->setVisible(!m_recalled.isEmpty());
  });
  m_delivery->setMenu(deliveryMenu);
  actions->addWidget(m_delivery);
  inputColumn->addLayout(actions);
  // Before attached pictures go to an agent known to take none (mitcad#3312).
  m_picturesWarning = new QFrame;
  m_picturesWarning->setObjectName(QStringLiteral("chatPicturesWarning"));
  m_picturesWarning->setFrameShape(QFrame::StyledPanel);
  auto* warningColumn = new QVBoxLayout(m_picturesWarning);
  m_picturesWarningText = wrapped(QStringLiteral("chatPicturesWarningText"));
  m_picturesWarningText->setTextFormat(Qt::PlainText);
  warningColumn->addWidget(m_picturesWarningText);
  // Accept and cancel in the platform's order (mitcad#3027).
  auto* warningButtons = new QDialogButtonBox;
  auto* warningCancel = new QPushButton(tr("Cancel"));
  warningCancel->setObjectName(QStringLiteral("chatPicturesCancel"));
  auto* withoutPictures = new QPushButton(tr("Send Without Pictures"));
  withoutPictures->setObjectName(QStringLiteral("chatSendWithoutPictures"));
  withoutPictures->setDefault(true);
  warningButtons->addButton(withoutPictures, QDialogButtonBox::AcceptRole);
  warningButtons->addButton(warningCancel, QDialogButtonBox::RejectRole);
  warningColumn->addWidget(warningButtons);
  m_picturesWarning->hide();
  column->addWidget(m_picturesWarning);
  auto* waitingBox = new QWidget;
  auto* waitingLayout = new QHBoxLayout(waitingBox);
  waitingLayout->setContentsMargins(0, 0, 0, 0);
  m_waitingList = new QListWidget;
  m_waitingList->setObjectName(QStringLiteral("chatWaitingMessages"));
  m_waitingList->setAccessibleName(tr("Waiting messages"));
  m_waitingList->setWordWrap(true);
  m_waitingList->setMaximumHeight(m_waitingList->fontMetrics().lineSpacing() * 7);
  waitingLayout->addWidget(m_waitingList, 1);
  m_waitingActions = new QToolButton;
  m_waitingActions->setObjectName(QStringLiteral("chatWaitingActions"));
  m_waitingActions->setText(QStringLiteral("…"));
  m_waitingActions->setToolTip(tr("Waiting message actions"));
  m_waitingActions->setAccessibleName(tr("Waiting message actions"));
  m_waitingActions->setPopupMode(QToolButton::InstantPopup);
  waitingLayout->addWidget(m_waitingActions, 0, Qt::AlignTop);
  auto* waitingMenu = new QMenu(m_waitingActions);
  m_waitingActions->setMenu(waitingMenu);
  const auto current = [this](const auto& action) {
    if (const auto* item = m_waitingList->currentItem()) {
      const QString id = item->data(Qt::UserRole).toString();
      const QString text = item->data(Qt::UserRole + 1).toString();
      action(id, text);
    }
  };
  waitingMenu->addAction(tr("Edit…"), this, [this, current] {
    current([this](const QString& id, const QString& text) { editWaiting(id, text); });
  });
  waitingMenu->addAction(tr("Refresh Attachments"), this, [this, current] {
    current([this](const QString& id, const QString&) {
      QString reason;
      if (!m_chat.refreshWaiting(id, &reason) && !reason.isEmpty()) {
        setPictureNote(reason, true);
      }
    });
  });
  waitingMenu->addAction(tr("Delete"), this, [this, current] {
    current([this](const QString& id, const QString&) { m_chat.removeWaiting(id); });
  });
  waitingMenu->addAction(tr("Send"), this, [this, current] {
    current([this](const QString& id, const QString& text) { m_chat.submitWaiting(id, text, ChatController::Delivery::Correct); });
  });
  waitingMenu->addAction(tr("Queue for Next Turn"), this, [this, current] {
    current([this](const QString& id, const QString& text) { m_chat.submitWaiting(id, text, ChatController::Delivery::Next); });
  });
  waitingMenu->addAction(tr("Stop and Send"), this, [this, current] {
    current([this](const QString& id, const QString& text) { m_chat.submitWaiting(id, text, ChatController::Delivery::Replace); });
  });
  connect(waitingMenu, &QMenu::aboutToShow, this, [this, waitingMenu] {
    const auto* item = m_waitingList->currentItem();
    const bool editable = item != nullptr && item->data(Qt::UserRole + 2).toBool();
    const bool running = m_chat.activity() == ChatController::Activity::Working ||
                         m_chat.activity() == ChatController::Activity::Starting;
    const auto choices = waitingMenu->actions();
    for (QAction* action : choices) {
      action->setEnabled(editable);
    }
    choices[3]->setEnabled(editable && m_chat.ready());
    choices[4]->setEnabled(editable && m_chat.ready() && running);
    choices[5]->setEnabled(editable && m_chat.ready() && running);
  });
  connect(m_waitingList, &QListWidget::itemDoubleClicked, this, [this](QListWidgetItem* item) {
    editWaiting(item->data(Qt::UserRole).toString(), item->data(Qt::UserRole + 1).toString());
  });
  column->addWidget(waitingBox);
  column->addWidget(m_inputRow);
  connect(m_attachImage, &QToolButton::clicked, this, [this] { attachFiles(); });
  connect(warningCancel, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: pictures warning cancelled");
    m_picturesWarning->hide();
    m_input->setPlainText(m_waiting);
    m_waiting.clear();
    updateState();
    m_input->setFocus(Qt::OtherFocusReason);
  });
  connect(withoutPictures, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Chat: sent without pictures");
    m_picturesWarning->hide();
    const QString text = m_waiting;
    m_waiting.clear();
    send(text, false);
  });
  connect(&m_chat, &ChatController::draftReturned, this,
          [this](const QString& text, const QList<ChatAgent::Picture>& pictures) { takeBackDraft(text, pictures); });
  connect(m_send, &QPushButton::clicked, this, [this] { submit(); });
  connect(m_stop, &QPushButton::clicked, &m_chat, &ChatController::stop);
  for (QToolButton* toggle : {m_attachSelection, m_attachComments, m_attachView}) {
    connect(toggle, &QToolButton::toggled, this, [toggle](bool on) {
      qInfo().noquote() << QStringLiteral("Chat: %1 %2").arg(toggle->text(), on ? QStringLiteral("attached")
                                                                                : QStringLiteral("not attached"));
    });
  }

  m_poll = new QTimer(this);
  m_poll->setInterval(pollMs());
  connect(m_poll, &QTimer::timeout, this, [this] { m_chat.refreshSetup(false); });
  m_render = new QTimer(this);
  m_render->setSingleShot(true);
  m_render->setInterval(kRenderMs);
  connect(m_render, &QTimer::timeout, this, &ChatPanel::drawPendingRows);

  connect(&m_chat, &ChatController::setupChanged, this, &ChatPanel::updateState);
  connect(&m_chat, &ChatController::activityChanged, this, &ChatPanel::updateState);
  connect(&m_chat, &ChatController::conversationReset, this, &ChatPanel::rebuild);
  connect(&m_chat, &ChatController::entryAdded, this, [this](int index) { addRow(index); });
  connect(&m_chat, &ChatController::entryChanged, this, [this](int index) {
    if (index >= 0 && index < m_chat.entries().size() && role(m_chat.entries()[index]) == QStringLiteral("assistant")) {
      // Streamed: drawn a few times a second.
      m_dirty.insert(index);
      if (!m_render->isActive()) {
        m_render->start();
      }
    } else {
      updateRow(index);
    }
  });
  rebuild();
}

void ChatPanel::drawPendingRows() {
  m_render->stop();
  const QSet<int> dirty = std::exchange(m_dirty, {});
  for (const int index : dirty) {
    updateRow(index);
  }
}

void ChatPanel::focusInput() {
  if (m_inputRow->isVisibleTo(this)) {
    m_input->setFocus(Qt::OtherFocusReason);
  }
}

void ChatPanel::setPresented(bool presented) {
  if (m_presented == presented) {
    return;
  }
  m_presented = presented;
  if (presented) {
    opened();
  } else if (!isVisible()) {
    m_poll->stop();
  }
}

bool ChatPanel::presented() const { return isVisible() || m_presented; }

void ChatPanel::opened() {
  if (!m_checked) {
    // Opened: the agent looked for (its program, version, sign-in).
    m_checked = true;
    m_chat.refreshSetup(true);
  }
  updateState();
}

void ChatPanel::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  opened();
}

void ChatPanel::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  if (!m_presented) {
    m_poll->stop();
  }
}

bool ChatPanel::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_input) {
    if (event->type() == QEvent::ShortcutOverride) {
      const auto* key = static_cast<QKeyEvent*>(event);
      if ((key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) && (key->modifiers() & Qt::ControlModifier)) {
        event->accept();
        return true;
      }
      if (m_links != nullptr && m_links->takes(key)) {
        event->accept();
        return true;
      }
    } else if (event->type() == QEvent::FocusOut && m_links != nullptr) {
      m_links->hide();
    } else if (event->type() == QEvent::KeyPress && inputKey(static_cast<QKeyEvent*>(event))) {
      return true;
    }
  }
  return QWidget::eventFilter(watched, event);
}

void ChatPanel::offerLinks() {
  const QTextCursor cursor = m_input->textCursor();
  const QString before = cursor.block().text().left(cursor.positionInBlock());
  QString words;
  if (cursor.hasSelection() || !m_input->hasFocus() || linkBeingWritten(before, words) < 0) {
    if (m_links != nullptr) {
      m_links->hide();
    }
    return;
  }
  if (m_links == nullptr) {
    // Over the panel: the field is only a few lines high.
    m_links = new LinkOffer(this);
    m_links->setObjectName(QStringLiteral("chatLinkList"));
    m_links->taken = [this](const QJsonObject& item) { insertLink(item); };
  }
  const QRect at = m_input->cursorRect();
  m_links->offer(m_chat.linkItems(words), QRect(m_input->viewport()->mapTo(this, at.topLeft()), at.size()));
}

void ChatPanel::insertLink(const QJsonObject& item) {
  const QString name = item.value(QStringLiteral("link")).toString();
  m_chosenLinks.insert(name.toLower(), item);
  QTextCursor cursor = m_input->textCursor();
  const QString before = cursor.block().text().left(cursor.positionInBlock());
  QString words;
  if (const int start = linkBeingWritten(before, words); start >= 0) {
    cursor.movePosition(QTextCursor::PreviousCharacter, QTextCursor::KeepAnchor,
                        static_cast<int>(before.size()) - start);
  }
  cursor.insertText(QStringLiteral("[[%1]]").arg(name));
  m_input->setTextCursor(cursor);
  m_input->setFocus(Qt::OtherFocusReason);
}

QString ChatPanel::linksContext(const QString& text) const {
  const QJsonArray items = linkedItems(text, [this](const QString& name) {
    const QJsonObject chosen = m_chosenLinks.value(name.toLower());
    return chosen.isEmpty() ? m_chat.linkItems(name) : QJsonArray{chosen};
  });
  if (!items.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Chat: %1 linked item(s) with the message").arg(items.size());
  }
  return linkedContext(items);
}

bool ChatPanel::inputKey(const QKeyEvent* key) {
  if (m_links != nullptr && m_links->pressed(key)) {
    return true;
  }
  if (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) {
    if (key->modifiers() & Qt::ControlModifier) {
      submit(key->modifiers() & Qt::ShiftModifier ? ChatController::Delivery::Next : ChatController::Delivery::Replace);
      return true;
    }
    if (!(key->modifiers() & Qt::ShiftModifier)) {
      submit();
      return true;
    }
  }
  if (key->key() == Qt::Key_Up && key->modifiers() == Qt::NoModifier &&
      m_input->toPlainText().isEmpty() && m_pictures.isEmpty() && m_recalled.isEmpty()) {
    m_recalled = m_chat.recallWaiting();
    if (!m_recalled.isEmpty()) {
      for (const auto& waiting : m_chat.waitingMessages()) {
        if (waiting.id == m_recalled) {
          m_input->setPlainText(waiting.message.text);
          m_input->moveCursor(QTextCursor::End);
          break;
        }
      }
      updateState();
      return true;
    }
  }
  if (key->key() == Qt::Key_Escape) {
    if (m_chat.activity() == ChatController::Activity::Working ||
        m_chat.activity() == ChatController::Activity::Starting) {
      m_chat.stop();
      return true;
    }
  }
  return false;
}

void ChatPanel::submit(ChatController::Delivery delivery) {
  const QString text = m_input->toPlainText().trimmed();
  if (text.isEmpty() || !m_inputRow->isVisibleTo(this) || m_notice->isVisibleTo(this) ||
      m_picturesWarning->isVisibleTo(this)) {
    return;
  }
  if (!m_recalled.isEmpty()) {
    if (m_chat.submitWaiting(m_recalled, text, delivery)) {
      m_recalled.clear();
      m_input->clear();
      updateState();
    }
    return;
  }
  m_deliveryMode = delivery;
  m_input->clear();
  if (m_chat.needsPrivacyNotice()) {
    m_waiting = text;
    showPrivacyNotice();
    return;
  }
  send(text);
}

void ChatPanel::ask(std::function<void()> send) {
  if (!m_chat.needsPrivacyNotice()) {
    send();
    return;
  }
  m_heldAsk = std::move(send);
  showPrivacyNotice();
}

void ChatPanel::showPrivacyNotice() {
  m_noticeText->setText(m_chat.agent()->privacyNotice());
  m_notice->show();
  updateState();
}

void ChatPanel::send(const QString& text) { send(text, true); }

void ChatPanel::send(const QString& text, bool withPictures) {
  if (!text.isEmpty()) {
    // An agent known to take no pictures (mitcad#3312): asked first, not
    // left out silently.
    if (withPictures && !m_pictures.isEmpty() && !m_chat.agent()->takesPictures()) {
      m_waiting = text;
      m_picturesWarningText->setText(
          tr("%1 takes no pictures: the %n attached picture(s) would not reach it.", nullptr, int(m_pictures.size()))
              .arg(m_chat.agent()->name()));
      m_picturesWarning->show();
      qInfo().noquote() << QStringLiteral("Chat: pictures warning: %1")
                               .arg(logname::text(m_picturesWarningText->text()));
      revealInScrollingPanel(this, m_picturesWarning);
      updateState();
      return;
    }
    QList<ChatAgent::Picture> pictures;
    if (withPictures) {
      for (const AttachedPicture& attached : std::as_const(m_pictures)) {
        pictures.append(attached.picture);
      }
    }
    QString refused;
    if (m_chat.send(text, m_attachSelection->isChecked(), withPictures && m_attachView->isChecked(),
                    m_attachComments->isChecked(), linksContext(text), pictures, &refused, m_deliveryMode)) {
      m_chosenLinks.clear();
      // Sent or waiting to go: the pictures went with it (or were left
      // out on purpose).
      m_pictures.clear();
      updatePictures();
      setPictureNote(QString(), false);
    } else {
      // Not taken: the draft stays as it was.
      if (m_input->toPlainText().trimmed().isEmpty()) {
        m_input->setPlainText(text);
      }
      if (!refused.isEmpty()) {
        setPictureNote(refused, true);
      }
    }
  }
  updateState();
  m_input->setFocus(Qt::OtherFocusReason);
}

bool ChatPanel::takePictures(const QMimeData* mime, bool test) {
  if (!m_recalled.isEmpty()) {
    return false;
  }
  if (mime == nullptr) {
    return false;
  }
  const QStringList files = pictureFiles(mime);
  // A PDF, SVG or WebP copied as such (mitcad#3550).
  const ReferenceData* reference = files.isEmpty() ? referenceData(mime) : nullptr;
  // A picture without text (a screenshot, a copied image); a copy that
  // carries text too (a table, a web page) pastes its text as before.
  const bool picture = files.isEmpty() && reference == nullptr && mime->hasImage() && !mime->hasText();
  if (files.isEmpty() && reference == nullptr && !picture) {
    return false;
  }
  if (test) {
    return true;
  }
  setPictureNote(QString(), false);
  // A PDF file may ask which pages: taken after the drop or the paste has
  // ended, not inside it, in the order they came.
  bool pdf = reference != nullptr && qstrcmp(reference->suffix, "pdf") == 0;
  for (const QString& path : files) {
    pdf = pdf || referenceKindOfName(path) == ReferenceKind::Pdf;
  }
  if (pdf) {
    const QString name =
        reference != nullptr ? QStringLiteral("pasted-%1.%2").arg(++m_pasted).arg(QLatin1String(reference->suffix))
                             : QString();
    const QByteArray bytes = reference != nullptr ? mime->data(QLatin1String(reference->format)) : QByteArray();
    TestSync::singleShot(0, this, [this, files, name, bytes] {
      for (const QString& path : files) {
        addPictureFile(path);
      }
      if (!name.isEmpty()) {
        addReference(name, bytes);
      }
      m_input->setFocus(Qt::OtherFocusReason);
    });
    return true;
  }
  if (!files.isEmpty()) {
    for (const QString& path : files) {
      addPictureFile(path);
    }
  } else if (reference != nullptr) {
    addReference(QStringLiteral("pasted-%1.%2").arg(++m_pasted).arg(QLatin1String(reference->suffix)),
                 mime->data(QLatin1String(reference->format)));
  } else if (mime->hasFormat(QStringLiteral("image/jpeg")) || mime->hasFormat(QStringLiteral("image/png"))) {
    // The copied bytes as they are: a JPEG stays a JPEG.
    const bool jpeg = mime->hasFormat(QStringLiteral("image/jpeg"));
    const QByteArray bytes = mime->data(jpeg ? QStringLiteral("image/jpeg") : QStringLiteral("image/png"));
    addPicture(QStringLiteral("pasted-%1.%2").arg(++m_pasted).arg(jpeg ? QStringLiteral("jpg") : QStringLiteral("png")),
               bytes);
  } else {
    const QImage image = qvariant_cast<QImage>(mime->imageData());
    QByteArray bytes;
    QBuffer buffer(&bytes);
    if (!image.isNull() && buffer.open(QIODevice::WriteOnly)) {
      image.save(&buffer, "PNG");
    }
    addPicture(QStringLiteral("pasted-%1.png").arg(++m_pasted), bytes);
  }
  m_input->setFocus(Qt::OtherFocusReason);
  return true;
}

void ChatPanel::attachFiles() {
  const QStringList paths = dialogOpenFileNames(this, tr("Attach File"), QString(), referenceFileFilter());
  if (paths.isEmpty()) {
    return;
  }
  setPictureNote(QString(), false);
  for (const QString& path : paths) {
    addPictureFile(path);
  }
  m_input->setFocus(Qt::OtherFocusReason);
}

void ChatPanel::addPictureFile(const QString& path) {
  QFile file(path);
  const QString name = QFileInfo(path).fileName();
  const ReferenceKind named = referenceKindOfName(path);
  if (named != ReferenceKind::Picture) {
    // A WebP, SVG or PDF file (mitcad#3550): larger than such a file may
    // be, not read at all.
    const ReferenceLimits limits = ReferenceLimits::fromJson(ChatController::pictureLimits());
    if (file.size() > limits.fileBytes) {
      refuseReference(name, tr("The file is %1 MB; a WebP, SVG or PDF file may be at most %2 MB.")
                                .arg(QLocale().toString(double(file.size()) / double(1 << 20), 'f', 1))
                                .arg(QLocale().toString(limits.fileBytes >> 20)));
      return;
    }
    if (!file.open(QIODevice::ReadOnly)) {
      qInfo().noquote() << QStringLiteral("Chat reference refused: %1: %2")
                               .arg(logname::file(name), file.errorString());
      setPictureNote(tr("Could not read the file: %1").arg(file.errorString()), true);
      return;
    }
    addReference(name, file.readAll());
    return;
  }
  // Larger than a picture may be: not read at all.
  const qint64 most = qint64(ChatController::pictureLimits().value(QStringLiteral("picture_bytes")).toDouble());
  if (most > 0 && file.size() > most) {
    const QString problem = ChatController::pictureProblem(
        QJsonObject{{QStringLiteral("problem"), QStringLiteral("too_large")},
                    {QStringLiteral("bytes"), double(file.size())},
                    {QStringLiteral("limit"), double(most)}},
        false);
    qInfo().noquote() << QStringLiteral("Chat picture refused: %1: %2")
                             .arg(logname::file(QFileInfo(path).fileName()), logname::text(problem));
    setPictureNote(tr("Could not attach the picture. %1").arg(problem), true);
    return;
  }
  if (!file.open(QIODevice::ReadOnly)) {
    qInfo().noquote() << QStringLiteral("Chat picture refused: %1: %2")
                             .arg(logname::file(QFileInfo(path).fileName()), file.errorString());
    setPictureNote(tr("Could not read the picture's file: %1").arg(file.errorString()), true);
    return;
  }
  // What the bytes hold: a WebP named .png is converted as a WebP.
  addReference(name, file.readAll());
}

void ChatPanel::addReference(const QString& name, const QByteArray& bytes) {
  const ReferenceKind kind = referenceKind(name, bytes);
  if (kind == ReferenceKind::Picture) {
    addPicture(name, bytes);
    return;
  }
  if (kind == ReferenceKind::Other) {
    refuseReference(name, tr("Only PNG, JPEG, WebP, SVG and PDF files can be attached."));
    return;
  }
  const ReferenceLimits limits = ReferenceLimits::fromJson(ChatController::pictureLimits());
  // Data larger than such a file may be (a paste): not converted.
  if (bytes.size() > limits.fileBytes) {
    refuseReference(name, tr("The file is %1 MB; a WebP, SVG or PDF file may be at most %2 MB.")
                              .arg(QLocale().toString(double(bytes.size()) / double(1 << 20), 'f', 1))
                              .arg(QLocale().toString(limits.fileBytes >> 20)));
    return;
  }
  if (kind == ReferenceKind::Pdf) {
    addPdfPages(name, bytes);
    return;
  }
  QString problem;
  ReferencePicture picture;
  {
    const BusyCursor busy;
    picture = convertReference(name, kind, bytes, limits, &problem);
  }
  if (picture.bytes.isEmpty()) {
    refuseReference(name, problem);
    return;
  }
  qInfo().noquote() << QStringLiteral("Chat reference converted: %1, %2 x %3")
                           .arg(logname::file(name))
                           .arg(picture.size.width())
                           .arg(picture.size.height());
  addPicture(picture.name, picture.bytes);
}

void ChatPanel::addPdfPages(const QString& name, const QByteArray& bytes) {
  const ReferenceLimits limits = ReferenceLimits::fromJson(ChatController::pictureLimits());
  QString problem;
  int count = 0;
  {
    const BusyCursor busy;
    count = pdfPageCount(bytes, &problem);
  }
  if (count < 1) {
    refuseReference(name, problem);
    return;
  }
  // Room for how many more pictures (the View's picture is counted when
  // the message is sent).
  const int most = ChatController::pictureLimits().value(QStringLiteral("pictures")).toInt(10);
  const int free = std::max(0, most - int(m_pictures.size()));
  if (free == 0) {
    refuseReference(name, tr("A message may carry at most %n picture(s).", nullptr, most));
    return;
  }
  QList<int> pages{1};
  if (count > 1) {
    // Which pages: all of them where they fit, else the first.
    bool accepted = false;
    const QString initial = count <= free ? QStringLiteral("1-%1").arg(count) : QStringLiteral("1");
    const QString typed =
        dialogText(this, tr("Attach PDF Pages"),
                   tr("The PDF file has %n page(s). Pages to attach, such as 1, 3-5:", nullptr, count), initial,
                   &accepted);
    if (!accepted) {
      qInfo().noquote() << QStringLiteral("Chat PDF pages not chosen: %1").arg(logname::file(name));
      return;
    }
    const QJsonObject answer = chatRequest({{QStringLiteral("op"), QStringLiteral("reference_pages")},
                                            {QStringLiteral("text"), typed},
                                            {QStringLiteral("count"), count},
                                            {QStringLiteral("free"), free}});
    if (!answer.value(QStringLiteral("ok")).toBool()) {
      const QString why = answer.value(QStringLiteral("problem")).toString();
      if (why == QStringLiteral("no_pages")) {
        qInfo().noquote() << QStringLiteral("Chat PDF pages not chosen: %1").arg(logname::file(name));
        return;
      }
      if (why == QStringLiteral("out_of_range")) {
        problem = tr("The PDF file has no page %1; it has %n page(s).", nullptr, count)
                      .arg(answer.value(QStringLiteral("page")).toInt());
      } else if (why == QStringLiteral("too_many")) {
        problem = tr("The message has room for %n more picture(s): choose fewer pages.", nullptr, free);
      } else {
        problem = tr("Type page numbers and ranges, such as 1, 3-5.");
      }
      refuseReference(name, problem);
      return;
    }
    pages.clear();
    const QJsonArray chosen = answer.value(QStringLiteral("pages")).toArray();
    for (const QJsonValue& page : chosen) {
      pages.append(page.toInt());
    }
    qInfo().noquote() << QStringLiteral("Chat PDF pages chosen: %1, %2 of %3").arg(logname::file(name))
                             .arg(pages.size()).arg(count);
  }
  QList<ReferencePicture> pictures;
  {
    const BusyCursor busy;
    pictures = convertPdfPages(name, bytes, pages, limits, &problem);
  }
  if (pictures.isEmpty()) {
    refuseReference(name, problem);
    return;
  }
  // Each page a picture of its own, in the order chosen; one over a limit
  // stops the rest with the reason, the pages before it stay.
  for (const ReferencePicture& picture : std::as_const(pictures)) {
    qInfo().noquote() << QStringLiteral("Chat reference converted: %1, %2 x %3")
                             .arg(logname::file(picture.name))
                             .arg(picture.size.width())
                             .arg(picture.size.height());
    if (!addPicture(picture.name, picture.bytes)) {
      break;
    }
  }
}

void ChatPanel::refuseReference(const QString& name, const QString& problem) {
  qInfo().noquote() << QStringLiteral("Chat reference refused: %1: %2")
                           .arg(logname::file(name), logname::text(problem));
  setPictureNote(tr("Could not attach the file. %1").arg(problem), true);
}

bool ChatPanel::addPicture(const QString& name, const QByteArray& bytes) {
  QList<ChatAgent::Picture> pictures;
  for (const AttachedPicture& attached : std::as_const(m_pictures)) {
    pictures.append(attached.picture);
  }
  pictures.append(ChatAgent::Picture{QString(), bytes.toBase64(), name});
  QJsonArray read;
  const QString problem = bytes.isEmpty() ? ChatController::pictureProblem(QJsonObject(), false)
                                          : ChatController::checkPictures(&pictures, false, &read);
  if (!problem.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Chat picture refused: %1: %2")
                             .arg(logname::file(name), logname::text(problem));
    setPictureNote(tr("Could not attach the picture. %1").arg(problem), true);
    return false;
  }
  const QJsonObject size = read.isEmpty() ? QJsonObject() : read.last().toObject();
  AttachedPicture attached;
  attached.bytes = bytes;
  attached.picture = pictures.last();
  attached.width = size.value(QStringLiteral("width")).toInt();
  attached.height = size.value(QStringLiteral("height")).toInt();
  m_pictures.append(attached);
  qInfo().noquote() << QStringLiteral("Chat picture attached: %1 %2, %3, %4 x %5")
                           .arg(m_pictures.size())
                           .arg(logname::file(name), attached.picture.mediaType)
                           .arg(attached.width)
                           .arg(attached.height);
  updatePictures();
  return true;
}

void ChatPanel::removePicture(int index) {
  if (index < 0 || index >= m_pictures.size()) {
    return;
  }
  m_pictures.removeAt(index);
  qInfo().noquote() << QStringLiteral("Chat picture removed: %1").arg(index + 1);
  setPictureNote(QString(), false);
  updatePictures();
  m_input->setFocus(Qt::OtherFocusReason);
}

void ChatPanel::showPicture(int index) {
  if (index < 0 || index >= m_pictures.size()) {
    return;
  }
  const AttachedPicture& attached = m_pictures[index];
  qInfo().noquote() << QStringLiteral("Chat picture opened: %1").arg(index + 1);
  showCommentImage(this, attached.bytes, tr("Picture %1").arg(index + 1),
                   attached.picture.name);
}

void ChatPanel::updatePictures() {
  // The thumbnails before the stretch at the row's end.
  while (m_pictureRow->count() > 1) {
    QLayoutItem* item = m_pictureRow->takeAt(0);
    if (QWidget* widget = item->widget()) {
      widget->hide();
      widget->deleteLater();
    }
    delete item;
  }
  const QFontMetrics metrics = fontMetrics();
  for (int index = 0; index < m_pictures.size(); ++index) {
    const AttachedPicture& attached = m_pictures[index];
    auto* item = new QWidget;
    item->setObjectName(QStringLiteral("chatPictureItem"));
    auto* line = new QHBoxLayout(item);
    line->setContentsMargins(0, 0, 0, 0);
    line->setSpacing(0);
    auto* thumbnail = new QToolButton;
    thumbnail->setObjectName(QStringLiteral("chatPicture"));
    thumbnail->setAutoRaise(true);
    thumbnail->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
    thumbnail->setIconSize(QSize(kThumbnailSize, kThumbnailSize));
    thumbnail->setIcon(QIcon(QPixmap::fromImage(commentThumbnail(attached.bytes, QSize(kThumbnailSize, kThumbnailSize)))));
    // Its number, then its name as far as it fits: "image 2" means this one.
    thumbnail->setText(QStringLiteral("%1 %2").arg(index + 1).arg(
        metrics.elidedText(attached.picture.name, Qt::ElideMiddle, kThumbnailSize * 2)));
    thumbnail->setToolTip(tr("Picture %1: %2, %3 × %4 pixels")
                              .arg(index + 1)
                              .arg(attached.picture.name)
                              .arg(attached.width)
                              .arg(attached.height));
    connect(thumbnail, &QToolButton::clicked, this, [this, index] { showPicture(index); });
    // Its menu adds the picture to the design (mitcad#3438).
    thumbnail->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(thumbnail, &QToolButton::customContextMenuRequested, this, [this, index, thumbnail](const QPoint& at) {
      showPictureMenu(index, thumbnail->mapToGlobal(at));
    });
    auto* remove = new QToolButton;
    remove->setObjectName(QStringLiteral("chatPictureRemove"));
    remove->setAutoRaise(true);
    remove->setText(tr("Remove"));
    remove->setIcon(themeIcon(QStringLiteral("close")));
    remove->setToolButtonStyle(Qt::ToolButtonIconOnly);
    remove->setToolTip(tr("Remove picture %1 from the message").arg(index + 1));
    connect(remove, &QToolButton::clicked, this, [this, index] { removePicture(index); });
    line->addWidget(thumbnail);
    line->addWidget(remove, 0, Qt::AlignTop);
    m_pictureRow->insertWidget(m_pictureRow->count() - 1, item);
  }
  m_pictureScroll->setVisible(!m_pictures.isEmpty());
  if (!m_pictures.isEmpty()) {
    // As high as a thumbnail with its line, and the sideways scroll bar.
    const int strip = m_pictureScroll->widget()->sizeHint().height();
    m_pictureScroll->setFixedHeight(strip + m_pictureScroll->horizontalScrollBar()->sizeHint().height());
  }
  TestSync::singleShot(0, this, [this] { logPicturePlaces(); });
  emit contentChanged();
}

void ChatPanel::showPictureMenu(int index, const QPoint& global) {
  if (index < 0 || index >= m_pictures.size()) {
    return;
  }
  QMenu menu(this);
  menu.setObjectName(QStringLiteral("chatPictureMenu"));
  QAction* comment = menu.addAction(tr("Add To-do with Picture…"));
  comment->setObjectName(QStringLiteral("chatPictureToComment"));
  QAction* reference = menu.addAction(tr("Insert as Image Reference…"));
  reference->setObjectName(QStringLiteral("chatPictureToImageReference"));
  // A copy: the list may change while the menu is open (a refused message
  // given back), the picture whose menu it is goes.
  const AttachedPicture attached = m_pictures[index];
  QAction* chosen = execMenu(&menu, global);
  if (chosen == comment) {
    qInfo().noquote() << QStringLiteral("Chat picture to comment: %1 %2").arg(index + 1)
                             .arg(logname::file(attached.picture.name));
    // A converted reference as the picture it is ("drawing.png").
    emit pictureToComment(attached.bytes, pictureFileName(attached.picture.name, attached.bytes));
  } else if (chosen == reference) {
    qInfo().noquote()
        << QStringLiteral("Chat picture to image reference: %1 %2").arg(index + 1)
               .arg(logname::file(attached.picture.name));
    emit pictureToImageReference(attached.bytes, pictureFileName(attached.picture.name, attached.bytes));
  }
}

void ChatPanel::logPicturePlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList lines;
  if (m_pictureScroll->isVisible()) {
    // The thumbnails before the stretch at the row's end, where shown.
    for (int item = 0; item + 1 < m_pictureRow->count(); ++item) {
      QWidget* widget = m_pictureRow->itemAt(item)->widget();
      const auto* thumbnail =
          widget != nullptr ? widget->findChild<QToolButton*>(QStringLiteral("chatPicture")) : nullptr;
      if (thumbnail == nullptr || !thumbnail->isVisible()) {
        continue;
      }
      const QPoint centre = thumbnail->rect().center();
      if (!thumbnail->visibleRegion().contains(centre)) {
        continue;
      }
      const QPoint at = GlassCard::mapToHost(thumbnail, centre);
      lines << QStringLiteral("Chat picture %1 at %2,%3").arg(item + 1).arg(at.x()).arg(at.y());
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged == m_loggedPicturePlaces) {
    return;
  }
  m_loggedPicturePlaces = logged;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

void ChatPanel::setPictureNote(const QString& text, bool problem) {
  if (text.isEmpty()) {
    m_pictureNote->clear();
    m_pictureNote->hide();
    return;
  }
  m_pictureNote->setTextFormat(Qt::RichText);
  m_pictureNote->setText(noticeHtml(problem ? NoticeLevel::Warning : NoticeLevel::Information, text, palette()));
  m_pictureNote->setProperty("noticeLevel", problem ? QStringLiteral("warning") : QStringLiteral("info"));
  m_pictureNote->show();
  emit contentChanged();
}

void ChatPanel::takeBackDraft(const QString& text, const QList<ChatAgent::Picture>& pictures) {
  // The refused message first, then whatever was written since (rarely
  // anything: the refusal comes at once).
  const QString current = m_input->toPlainText().trimmed();
  m_input->setPlainText(current.isEmpty() ? text : text + QStringLiteral("\n\n") + current);
  const QList<AttachedPicture> later = std::exchange(m_pictures, {});
  setPictureNote(QString(), false);
  bool all = true;
  for (const ChatAgent::Picture& picture : pictures) {
    all = addPicture(picture.name, QByteArray::fromBase64(picture.base64)) && all;
  }
  for (const AttachedPicture& attached : later) {
    all = addPicture(attached.picture.name, attached.bytes) && all;
  }
  updatePictures();
  if (all) {
    setPictureNote(tr("The message and its pictures are back in the message field."), false);
  }
  qInfo().noquote() << QStringLiteral("Chat: the refused message is back in the message field with %1 pictures")
                           .arg(m_pictures.size());
  updateState();
}

void ChatPanel::rebuild() {
  for (QWidget* row : std::as_const(m_rows)) {
    // A tool call's row goes with its group.
    if (row != nullptr && row->parentWidget() == m_list) {
      m_listLayout->removeWidget(row);
      row->hide();
      row->deleteLater();
    }
  }
  for (const ToolGroup& group : std::as_const(m_groups)) {
    m_listLayout->removeWidget(group.widget);
    group.widget->hide();
    group.widget->deleteLater();
  }
  m_rows.clear();
  m_groups.clear();
  m_dirty.clear();
  // The groups of a whole conversation (a design's history) asked once.
  QHash<int, QJsonObject> groupOf;
  const QJsonArray groups = toolGroups(m_chat.entries());
  for (const QJsonValue& value : groups) {
    const QJsonObject group = value.toObject();
    for (int index = group.value(QStringLiteral("first")).toInt(); index <= group.value(QStringLiteral("last")).toInt();
         ++index) {
      groupOf.insert(index, group);
    }
  }
  for (int index = 0; index < m_chat.entries().size(); ++index) {
    addRow(index, groupOf.value(index));
  }
  updateState();
  followEnd();
}

QWidget* ChatPanel::makeRow(const QJsonObject& entry) {
  const QString kind = role(entry);
  if (kind == QStringLiteral("tool")) {
    // A row that opens to the call's input and result.
    auto* row = new QWidget;
    row->setObjectName(QStringLiteral("chatTool"));
    auto* rowColumn = new QVBoxLayout(row);
    rowColumn->setContentsMargins(0, 0, 0, 0);
    rowColumn->setSpacing(2);
    QToolButton* head = rowHead(QStringLiteral("chatToolHead"));
    auto* details = wrapped(QStringLiteral("chatToolDetails"));
    details->setTextFormat(Qt::PlainText);
    details->hide();
    rowColumn->addWidget(head);
    rowColumn->addWidget(details);
    connect(head, &QToolButton::toggled, row, [this, head, details](bool open) {
      head->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
      details->setVisible(open);
      emit contentChanged();
    });
    return row;
  }
  if (kind == QStringLiteral("card")) {
    // An approval: the call waits for the answer.
    auto* card = new QFrame;
    card->setObjectName(QStringLiteral("chatApproval"));
    card->setFrameShape(QFrame::StyledPanel);
    auto* cardColumn = new QVBoxLayout(card);
    cardColumn->addWidget(wrapped(QStringLiteral("chatApprovalText")));
    auto* buttons = new QWidget;
    buttons->setObjectName(QStringLiteral("chatApprovalButtons"));
    auto* line = new QHBoxLayout(buttons);
    line->setContentsMargins(0, 0, 0, 0);
    const QString id = entry.value(QStringLiteral("id")).toString();
    const struct {
      const char* name;
      const char* text;
      ChatController::Answer answer;
    } choices[] = {{"chatAllowOnce", QT_TR_NOOP("Allow once"), ChatController::Answer::Once},
                   {"chatAlwaysAllow", QT_TR_NOOP("Always allow"), ChatController::Answer::Always},
                   {"chatDeny", QT_TR_NOOP("Deny"), ChatController::Answer::Deny}};
    for (const auto& choice : choices) {
      auto* button = new QPushButton(tr(choice.text));
      button->setObjectName(QLatin1String(choice.name));
      const ChatController::Answer answer = choice.answer;
      connect(button, &QPushButton::clicked, this, [this, id, answer] { m_chat.answer(id, answer); });
      line->addWidget(button);
    }
    line->addStretch(1);
    cardColumn->addWidget(buttons);
    return card;
  }
  QLabel* label = wrapped(kind == QStringLiteral("user")        ? QStringLiteral("chatUser")
                          : kind == QStringLiteral("assistant") ? QStringLiteral("chatAnswer")
                                                                : QStringLiteral("chatNotice"));
  if (kind == QStringLiteral("assistant")) {
    label->setTextFormat(Qt::MarkdownText);
    label->setOpenExternalLinks(false);
    connect(label, &QLabel::linkActivated, this, [](const QString& link) { openExternalUrl(QUrl(link)); });
  } else {
    label->setTextFormat(Qt::PlainText);
  }
  if (kind == QStringLiteral("user")) {
    label->setStyleSheet(QStringLiteral("QLabel { background: palette(alternate-base); border-radius: 8px; "
                                        "padding: 6px 8px; }"));
  } else if (kind != QStringLiteral("assistant")) {
    setRoleStyleSheet(label, quietTextRole()); // a notice: quiet, as the model's name
  }
  return label;
}

QString ChatPanel::cardText(const QJsonObject& entry) const {
  const QString kind = entry.value(QStringLiteral("kind")).toString();
  const QString path = QDir::toNativeSeparators(entry.value(QStringLiteral("path")).toString());
  const QString agent = m_chat.agent()->name();
  if (kind == QStringLiteral("document_save")) {
    return path.isEmpty() ? tr("%1 wants to save the design.").arg(agent)
                          : tr("%1 wants to save the design as %2.").arg(agent, path);
  }
  if (kind == QStringLiteral("document_open")) {
    return tr("%1 wants to open %2 in place of this design.").arg(agent, path);
  }
  if (kind == QStringLiteral("model_export")) {
    return tr("%1 wants to export to %2.").arg(agent, path);
  }
  if (kind == QStringLiteral("insert_board")) {
    // A circuit board read from its file (mitcad#2648).
    return tr("%1 wants to insert the circuit board %2.").arg(agent, path);
  }
  if (kind == QStringLiteral("import_file")) {
    // A mesh or CAD file read into the design, by path or sent inline
    // (mitcad#4405).
    return tr("%1 wants to import %2 into the design.").arg(agent, path);
  }
  if (kind == QStringLiteral("document_new")) {
    // A new design beside this one (mitcad#1266).
    return path.isEmpty() ? tr("%1 wants to make a new design beside this one.").arg(agent)
                          : tr("%1 wants to make the new design %2 beside this one.").arg(agent, path);
  }
  if (kind == QStringLiteral("screenshot_file")) {
    return tr("%1 wants to save a picture of the view as %2.").arg(agent, path);
  }
  if (kind == QStringLiteral("render_file")) {
    // model_render with a path (mitcad#1487).
    return tr("%1 wants to save a picture of the design as %2.").arg(agent, path);
  }
  if (kind == QStringLiteral("file_command")) {
    return tr("%1 wants to run a File command.").arg(agent);
  }
  if (kind == QStringLiteral("undo_past_start")) {
    return tr("%1 wants to undo a change made before this message.").arg(agent);
  }
  if (kind == QStringLiteral("edit")) {
    return tr("%1 wants to change the design.").arg(agent);
  }
  return tr("%1 wants to use %2.").arg(agent, entry.value(QStringLiteral("tool")).toString());
}

void ChatPanel::fillRow(QWidget* row, const QJsonObject& entry) {
  const QString kind = role(entry);
  if (kind == QStringLiteral("tool")) {
    auto* head = row->findChild<QToolButton*>(QStringLiteral("chatToolHead"));
    auto* details = row->findChild<QLabel*>(QStringLiteral("chatToolDetails"));
    const QString state = entry.value(QStringLiteral("state")).toString();
    const QString summary = entry.value(QStringLiteral("summary")).toString();
    const QString mark = state == QStringLiteral("failed")  ? tr("failed")
                         : state == QStringLiteral("done") ? QString()
                                                           : tr("running");
    QString text = entry.value(QStringLiteral("name")).toString();
    if (!summary.isEmpty()) {
      text += QStringLiteral(" · ") + summary;
    }
    if (!mark.isEmpty()) {
      text += QStringLiteral(" — ") + mark;
    }
    head->setText(text);
    head->setToolTip(text);
    row->setProperty("toolState", state);
    setHeadTone(head, state == QStringLiteral("failed"));
    QStringList lines;
    const QString input = entry.value(QStringLiteral("input")).toString();
    if (!input.isEmpty()) {
      lines << tr("Input: %1").arg(input);
    }
    const QString result = entry.value(QStringLiteral("result")).toString();
    if (!result.isEmpty()) {
      lines << tr("Result: %1").arg(result);
    }
    details->setText(lines.join(QLatin1Char('\n')));
    return;
  }
  if (kind == QStringLiteral("card")) {
    auto* text = row->findChild<QLabel*>(QStringLiteral("chatApprovalText"));
    auto* buttons = row->findChild<QWidget*>(QStringLiteral("chatApprovalButtons"));
    const QString state = entry.value(QStringLiteral("state")).toString();
    QString line = cardText(entry);
    if (state == QStringLiteral("allowed")) {
      line += QLatin1Char(' ') + tr("Allowed once.");
    } else if (state == QStringLiteral("always")) {
      line += QLatin1Char(' ') + tr("Always allowed.");
    } else if (state == QStringLiteral("denied")) {
      line += QLatin1Char(' ') + tr("Denied.");
    } else if (state == QStringLiteral("gone")) {
      line += QLatin1Char(' ') + tr("No longer asked.");
    }
    text->setText(line);
    buttons->setVisible(state == QStringLiteral("open"));
    row->setProperty("cardState", state);
    return;
  }
  auto* label = static_cast<QLabel*>(row);
  const QString text = entry.value(QStringLiteral("text")).toString();
  // A notice at its level (mitcad#1040): an error or a warning with its
  // icon, word and colour; information in the notices' quiet text.
  const NoticeLevel level = noticeLevelFromModel(entry.value(QStringLiteral("level")).toString());
  if (role(entry) == QStringLiteral("notice") && isProblem(level)) {
    label->setObjectName(QStringLiteral("chatNotice"));
    label->setTextFormat(Qt::RichText);
    label->setText(noticeHtml(level, text, label->palette()));
    label->setProperty("noticeLevel", noticeLevelName(level));
    return;
  }
  // The pictures that went with a message of the user's (mitcad#3312): the
  // history keeps how many, not the pictures, and the row says so, also
  // when the design's history is opened again.
  // The delivery state on a line of its own, with real line breaks
  // (mitcad#4958): agent/ChatRowText.hpp.
  if (role(entry) == QStringLiteral("user")) {
    label->setText(userRowText(text, entry.value(QStringLiteral("pictures")).toInt(),
                               entry.value(QStringLiteral("delivery")).toString()));
    return;
  }
  label->setText(text);
}

void ChatPanel::addRow(int index, const QJsonObject& group) {
  if (index < 0 || index >= m_chat.entries().size()) {
    return;
  }
  const QJsonObject& entry = m_chat.entries()[index];
  QWidget* row = makeRow(entry);
  fillRow(row, entry);
  if (role(entry) == QStringLiteral("tool")) {
    // Into its group, after the calls before it.
    const QJsonObject holding = group.isEmpty() ? toolGroupOf(m_chat.entries(), index) : group;
    ToolGroup& into = toolGroup(holding.value(QStringLiteral("first")).toInt(index));
    into.calls->layout()->addWidget(row);
    applyGroup(holding);
  } else {
    // Before the stretch at the end.
    m_listLayout->insertWidget(m_listLayout->count() - 1, row);
  }
  while (m_rows.size() < index) {
    m_rows.append(nullptr);
  }
  if (m_rows.size() == index) {
    m_rows.append(row);
  } else {
    m_rows[index] = row;
  }
  if (role(entry) == QStringLiteral("card")) {
    qInfo().noquote() << QStringLiteral("Chat panel: approval card '%1'").arg(cardText(entry));
  }
  // A message of the user's own and an approval card go to the end; the
  // agent's rows are kept in view by the follower while the user follows
  // the end (mitcad#2961).
  if (role(entry) == QStringLiteral("user") || role(entry) == QStringLiteral("card")) {
    followEnd();
  }
  emit contentChanged();
}

void ChatPanel::updateRow(int index) {
  if (index < 0 || index >= m_rows.size() || index >= m_chat.entries().size() || m_rows[index] == nullptr) {
    return;
  }
  fillRow(m_rows[index], m_chat.entries()[index]);
  if (role(m_chat.entries()[index]) == QStringLiteral("tool")) {
    // Its group's head follows its latest call.
    applyGroup(toolGroupOf(m_chat.entries(), index));
  }
  // The row's new height reaches the scroll bar once laid out; the follower
  // keeps the end in view then (mitcad#2961).
  emit contentChanged();
}

ChatPanel::ToolGroup& ChatPanel::toolGroup(int first) {
  const auto found = m_groups.find(first);
  if (found != m_groups.end()) {
    return found.value();
  }
  ToolGroup group;
  group.widget = new QWidget;
  group.widget->setObjectName(QStringLiteral("chatToolGroup"));
  auto* groupColumn = new QVBoxLayout(group.widget);
  groupColumn->setContentsMargins(0, 0, 0, 0);
  groupColumn->setSpacing(2);
  group.head = rowHead(QStringLiteral("chatToolGroupHead"));
  // Shown once the group has a second call.
  group.head->hide();
  group.calls = new QWidget;
  group.calls->setObjectName(QStringLiteral("chatToolGroupCalls"));
  auto* callColumn = new QVBoxLayout(group.calls);
  callColumn->setContentsMargins(0, 0, 0, 0);
  callColumn->setSpacing(2);
  groupColumn->addWidget(group.head);
  groupColumn->addWidget(group.calls);
  // Before the stretch at the end.
  m_listLayout->insertWidget(m_listLayout->count() - 1, group.widget);
  QToolButton* head = group.head;
  QWidget* calls = group.calls;
  connect(head, &QToolButton::toggled, group.widget, [this, head, calls](bool open) {
    head->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
    calls->setVisible(open);
    const QString counts = head->property("toolCounts").toString();
    if (open) {
      qInfo().noquote() << QStringLiteral("Chat tool group opened: %1, %2 rows shown")
                               .arg(counts)
                               .arg(shownRows(calls, this));
    } else {
      qInfo().noquote() << QStringLiteral("Chat tool group closed: %1").arg(counts);
    }
    emit contentChanged();
  });
  return m_groups.insert(first, group).value();
}

void ChatPanel::applyGroup(const QJsonObject& group) {
  if (group.isEmpty()) {
    return;
  }
  ToolGroup& shown = toolGroup(group.value(QStringLiteral("first")).toInt());
  const int count = group.value(QStringLiteral("count")).toInt();
  const int failed = group.value(QStringLiteral("failed")).toInt();
  const QString state = group.value(QStringLiteral("state")).toString();
  const QString head = group.value(QStringLiteral("head")).toString();
  // One call is its own row; more are the group's head, closed until it
  // is opened.
  const bool single = count < 2;
  shown.head->setVisible(!single);
  shown.calls->setVisible(single || shown.head->isChecked());
  shown.calls->layout()->setContentsMargins(single ? 0 : kGroupIndent, 0, 0, 0);
  if (shown.head->text() != head) {
    shown.head->setText(head);
    shown.head->setToolTip(head);
  }
  setHeadTone(shown.head, state == QStringLiteral("failed"));
  shown.widget->setProperty("toolState", state);
  shown.widget->setProperty("toolCount", count);
  shown.widget->setProperty("toolFailed", failed);
  if (single) {
    return;
  }
  const QString counts = failed > 0 ? QStringLiteral("%1 calls, %2 failed").arg(count).arg(failed)
                                    : QStringLiteral("%1 calls").arg(count);
  shown.head->setProperty("toolCounts", counts);
  if (counts != shown.logged) {
    shown.logged = counts;
    qInfo().noquote() << QStringLiteral("Chat tool group: %1").arg(counts);
  }
}

void ChatPanel::followEnd() {
  // At the end now; the new row's height, once laid out, changes the range
  // and the follower goes to the new end.
  m_follower->follow();
}

void ChatPanel::updateChoices() {
  // The switcher: the agents found, rebuilt only when they change.
  QStringList ids;
  const QList<ChatAgent*> found = m_chat.detectedAgents();
  for (ChatAgent* candidate : found) {
    ids << candidate->id();
  }
  if (ids != m_agentItems) {
    const QSignalBlocker blockAgents(m_agentChoice);
    m_agentChoice->clear();
    for (ChatAgent* candidate : found) {
      m_agentChoice->addItem(ChatController::choiceName(candidate), candidate->id());
    }
    m_agentItems = ids;
  }
  // Each one's sign-in and account beside it (mitcad#1289), logged when
  // they change.
  QStringList labels;
  for (int index = 0; index < int(found.size()); ++index) {
    const QString state = m_chat.choiceState(found.at(index));
    const QString label = QStringLiteral("%1 · %2").arg(ChatController::choiceName(found.at(index)), state);
    m_agentChoice->setItemData(index, state, kAgentStateRole);
    m_agentChoice->setItemData(index, label, Qt::ToolTipRole);
    labels << label;
  }
  if (labels != m_agentLabels) {
    m_agentLabels = labels;
    qInfo().noquote() << QStringLiteral("Chat agents: %1").arg(labels.join(QStringLiteral(" | ")));
  }
  const int chosenAgent = m_agentChoice->findData(m_chat.agent()->id());
  if (chosenAgent >= 0 && m_agentChoice->currentIndex() != chosenAgent) {
    const QSignalBlocker blockAgents(m_agentChoice);
    m_agentChoice->setCurrentIndex(chosenAgent);
  }
  m_agentChoice->setVisible(ids.size() > 1);
  m_agentName->setVisible(ids.size() <= 1);
  const int shownAgent = m_agentChoice->currentIndex();
  m_agentChoice->setToolTip(tr("Choose the agent for the next message in this conversation") +
                            (shownAgent >= 0 && shownAgent < labels.size() ? QStringLiteral("\n") + labels.at(shownAgent)
                                                                           : QString()));

  // The models: the default, the ones the agent names, a typed name.
  const QList<ChatAgent::Model> models = m_chat.agent()->models();
  QString signature = m_chat.agent()->id();
  for (const ChatAgent::Model& model : models) {
    signature += QLatin1Char('\n') + model.id + QLatin1Char('\t') + model.name;
  }
  if (signature != m_modelItems) {
    const QSignalBlocker blockModels(m_modelChoice);
    m_modelChoice->clear();
    m_modelChoice->addItem(tr("Default model"), QString());
    for (const ChatAgent::Model& model : models) {
      m_modelChoice->addItem(model.name.isEmpty() ? model.id : model.name, model.id);
      m_modelChoice->setItemData(m_modelChoice->count() - 1, model.id, Qt::ToolTipRole);
    }
    m_modelItems = signature;
  }
  if (!m_modelChoice->lineEdit()->hasFocus()) {
    const QString chosenModel = m_chat.chosenModel();
    const QSignalBlocker blockModels(m_modelChoice);
    const int at = m_modelChoice->findData(chosenModel);
    if (at >= 0) {
      if (m_modelChoice->currentIndex() != at || m_modelChoice->currentText() != m_modelChoice->itemText(at)) {
        m_modelChoice->setCurrentIndex(at);
      }
    } else if (m_modelChoice->currentText() != chosenModel) {
      m_modelChoice->setEditText(chosenModel);
    }
  }
  updateEffortChoice();
}

void ChatPanel::updateEffortChoice() {
  const ChatAgent* agent = m_chat.agent();
  const QString model = m_chat.chosenModel();
  const QString chosen = m_chat.chosenEffort();
  const bool typed = agent->typedEffort();
  QList<ChatAgent::Effort> levels = agent->efforts(model);
  // A level kept for the model that the agent does not list (now): shown
  // as it is, so that the choice says what goes with the next message.
  const bool listed = std::any_of(levels.cbegin(), levels.cend(),
                                  [&chosen](const ChatAgent::Effort& level) { return level.id == chosen; });
  if (!chosen.isEmpty() && !listed && !typed) {
    levels.append(ChatAgent::Effort{chosen, chosen});
  }
  QString signature = agent->id() + QLatin1Char('\n') + model + (typed ? QStringLiteral("\ttyped") : QString());
  for (const ChatAgent::Effort& level : levels) {
    signature += QLatin1Char('\n') + level.id + QLatin1Char('\t') + level.name;
  }
  if (signature != m_effortItems) {
    const QSignalBlocker blockEfforts(m_effortChoice);
    const bool wasEditable = m_effortChoice->isEditable();
    m_effortChoice->clear();
    m_effortChoice->setEditable(typed);
    if (typed && !wasEditable) {
      // Validated as a typed model name is, when the agent starts.
      connect(m_effortChoice->lineEdit(), &QLineEdit::editingFinished, this, [this] { applyEffort(); });
    }
    m_effortChoice->addItem(tr("Default effort"), QString());
    for (const ChatAgent::Effort& level : levels) {
      m_effortChoice->addItem(level.name.isEmpty() ? level.id : level.name, level.id);
      m_effortChoice->setItemData(m_effortChoice->count() - 1, level.id, Qt::ToolTipRole);
    }
    m_effortItems = signature;
  }
  m_effortRow->setVisible(!levels.isEmpty() || typed || !chosen.isEmpty());
  if (m_effortChoice->isEditable() && m_effortChoice->lineEdit()->hasFocus()) {
    return;
  }
  const QSignalBlocker blockEfforts(m_effortChoice);
  const int at = m_effortChoice->findData(chosen);
  if (at >= 0) {
    if (m_effortChoice->currentIndex() != at || m_effortChoice->currentText() != m_effortChoice->itemText(at)) {
      m_effortChoice->setCurrentIndex(at);
    }
  } else if (m_effortChoice->isEditable() && m_effortChoice->currentText() != chosen) {
    m_effortChoice->setEditText(chosen);
  }
}

void ChatPanel::applyEffort() {
  const QString text = m_effortChoice->currentText().trimmed();
  QString level = text;
  const int index = m_effortChoice->currentIndex();
  if (index >= 0 && m_effortChoice->itemText(index) == text) {
    level = m_effortChoice->itemData(index).toString();
  } else {
    const int named = m_effortChoice->findText(text, Qt::MatchFixedString);
    if (named >= 0) {
      level = m_effortChoice->itemData(named).toString();
    }
  }
  m_chat.setEffort(level);
}

void ChatPanel::applyModel() {
  const QString text = m_modelChoice->currentText().trimmed();
  QString model = text;
  const int index = m_modelChoice->currentIndex();
  if (index >= 0 && m_modelChoice->itemText(index) == text) {
    model = m_modelChoice->itemData(index).toString();
  } else {
    const int named = m_modelChoice->findText(text, Qt::MatchFixedString);
    if (named >= 0) {
      model = m_modelChoice->itemData(named).toString();
    }
  }
  m_chat.setModel(model);
}

QString ChatPanel::signInAgainText() const {
  const ChatAgent* agent = m_chat.agent();
  const QString commands = commandLines(agent->signInAgainCommands(), SignInTerminal::shell());
  if (agent->id().startsWith(QStringLiteral("claude"))) {
    return tr("Sign in Again opens a terminal window that runs:\n%1\n"
              "Signing out also signs out Claude Desktop and every other Claude Code on this computer: they share one "
              "sign-in. Signing in again helps only with an account that is allowed to use Claude Code: if your "
              "organization has disabled access, signing in again with the same account does not fix it. When you are "
              "done in the terminal, MitCad checks the account again.")
        .arg(commands);
  }
  return tr("Sign in Again opens a terminal window that runs:\n%1\n"
            "Signing out also signs out the other Codex programs on this computer that use this sign-in. Signing in "
            "again helps only with an account that is allowed to use Codex: if your organization has disabled access, "
            "signing in again with the same account does not fix it. When you are done in the terminal, MitCad checks "
            "the account again.")
      .arg(commands);
}

void ChatPanel::editWaiting(const QString& id, const QString& text) {
  if (!m_chat.editWaiting(id, {}, false)) {
    return;
  }
  bool accepted = false;
  const QString edited = QInputDialog::getMultiLineText(this, tr("Edit Waiting Message"), tr("Message"), text, &accepted);
  m_chat.editWaiting(id, accepted ? edited : QString(), true);
}

void ChatPanel::updateWaiting() {
  using State = ChatController::WaitingState;
  using Delivery = ChatController::Delivery;
  const QString selected = m_waitingList->currentItem()
                             ? m_waitingList->currentItem()->data(Qt::UserRole).toString() : QString();
  bool recalled = false;
  QStringList rows;
  for (const auto& waiting : m_chat.waitingMessages()) {
    if (waiting.id == m_recalled) {
      recalled = true;
      m_recalledAttachment->setText(waiting.attachments.isEmpty() ? tr("No attachments") : waiting.attachments);
      continue;
    }
    QString state;
    switch (waiting.state) {
    case State::Waiting: state = tr("Waiting"); break;
    case State::Approval: state = tr("Waiting for approval"); break;
    case State::Paused: state = tr("Paused"); break;
    case State::Editing: state = tr("Editing"); break;
    case State::Dispatching: state = tr("Waiting for delivery confirmation"); break;
    }
    QString destination;
    switch (waiting.delivery) {
    case Delivery::Correct: destination = tr("Current turn"); break;
    case Delivery::Next: destination = tr("Next turn"); break;
    case Delivery::Replace: destination = tr("After stopping"); break;
    }
    const QString attachments = waiting.attachments.isEmpty() ? tr("No attachments") : waiting.attachments;
    rows << waiting.id << waiting.message.text << tr("%1 · %2 · %3").arg(state, destination, attachments)
         << (waiting.state == State::Dispatching || waiting.state == State::Editing ? QStringLiteral("no") : QStringLiteral("yes"));
  }
  if (!recalled) {
    m_recalled.clear();
  }
  m_recalledAttachment->setVisible(recalled);
  m_attachSelection->setEnabled(!recalled);
  m_attachComments->setEnabled(!recalled);
  m_attachView->setEnabled(!recalled);
  m_attachImage->setEnabled(!recalled);
  if (rows != m_waitingRows) {
    m_waitingList->clear();
    const int lineHeight = m_waitingList->fontMetrics().lineSpacing();
    for (qsizetype i = 0; i < rows.size(); i += 4) {
      const QString preview = rows[i + 1].simplified().left(160);
      auto* item = new QListWidgetItem(preview + QLatin1Char('\n') + rows[i + 2], m_waitingList);
      item->setToolTip(rows[i + 1]);
      item->setData(Qt::UserRole, rows[i]);
      item->setData(Qt::UserRole + 1, rows[i + 1]);
      item->setData(Qt::UserRole + 2, rows[i + 3] == QStringLiteral("yes"));
      if (rows[i] == selected) {
        m_waitingList->setCurrentItem(item);
      }
    }
    if (!m_waitingList->currentItem() && m_waitingList->count() > 0) {
      m_waitingList->setCurrentRow(0);
    }
    m_waitingList->setFixedHeight(std::min(lineHeight * 7, m_waitingList->sizeHintForRow(0) * m_waitingList->count() + 4));
    m_waitingRows = rows;
  }
  m_waitingList->parentWidget()->setVisible(!rows.isEmpty());
}

void ChatPanel::updateState() {
  ChatAgent* agent = m_chat.agent();
  const QString name = agent->name();
  m_agentName->setText(ChatController::choiceName(agent));
  updateChoices();
  m_model->setText(m_chat.model());
  m_model->setToolTip(m_chat.model().isEmpty() ? QString() : tr("The model %1 reported").arg(name));
  // Only the level the agent reported (mitcad#3311); the choice shows what
  // was asked for, which the agent may lower or its environment override.
  m_effort->setText(m_chat.reportedEffort());
  m_effort->setToolTip(m_chat.reportedEffort().isEmpty() ? QString() : tr("The effort level %1 reported").arg(name));
  const QString unavailable = m_chat.unavailable();
  const ChatAgent::Readiness readiness = agent->readiness();
  const ChatController::Activity activity = m_chat.activity();
  QString key;
  QString text;
  QString action;
  QString actionText;
  bool secondary = false;
  // The agent itself not usable (not found, too old): its setup comes before
  // a known account error, and Check again returns once it is found
  // (mitcad#1155).
  const bool unusable = agentUnusable(readiness);
  const bool accountProblem = !m_chat.accountError().isEmpty();
  if (!unavailable.isEmpty()) {
    key = QStringLiteral("unavailable");
    text = unavailable;
  } else if (m_chat.checkingAccount()) {
    key = QStringLiteral("checking-account");
    text = tr("Checking %1's sign-in and account access…").arg(name);
  } else if (accountProblem && !unusable && m_chat.signingInAgain()) {
    // Sign in Again's terminal runs (mitcad#1585): Check again follows it.
    key = QStringLiteral("signing-in-again");
    text = tr("Signing in again to %1 in a terminal: MitCad checks the account when you are done there.")
               .arg(agent->accountName());
    action = QStringLiteral("account-help");
    actionText = tr("How to fix");
  } else if (accountProblem && !unusable) {
    key = QStringLiteral("account-error");
    text = tr("%1 cannot use this account: %2").arg(name, m_chat.accountError().value(QStringLiteral("reason")).toString());
    action = QStringLiteral("account-help");
    actionText = tr("How to fix");
  } else if (m_notice->isVisibleTo(this)) {
    key = QStringLiteral("notice");
    text = tr("Read this once before the first message.");
  } else if (readiness == ChatAgent::Readiness::Ready || activity != ChatController::Activity::Idle) {
    switch (activity) {
    case ChatController::Activity::Idle:
      key = QStringLiteral("ready");
      text = m_chat.model().isEmpty() ? tr("%1 is ready.").arg(name) : tr("%1 is ready (%2).").arg(name, m_chat.model());
      break;
    case ChatController::Activity::Starting:
      key = QStringLiteral("starting");
      text = tr("Starting %1…").arg(name);
      break;
    case ChatController::Activity::Working:
      key = QStringLiteral("working");
      text = m_chat.queued() > 0 ? tr("%1 is working; %n message(s) waiting.", nullptr, m_chat.queued()).arg(name)
                                 : tr("%1 is working.").arg(name);
      break;
    case ChatController::Activity::Stopping:
      key = QStringLiteral("stopping");
      text = tr("Stopping…");
      break;
    }
  } else {
    switch (readiness) {
    case ChatAgent::Readiness::Checking:
      key = QStringLiteral("checking");
      text = tr("Looking for %1…").arg(name);
      break;
    case ChatAgent::Readiness::Missing:
      key = QStringLiteral("missing");
      secondary = agent->id().startsWith(QStringLiteral("claude")) && mcp::claudeDesktopOnComputer();
      text = !agent->readinessDetail().isEmpty() ? agent->readinessDetail()
             : secondary ? tr("The chat uses %1; Claude Desktop connects through Connect AI Assistant.").arg(name)
                         : tr("The chat uses %1, which is not installed.").arg(name);
      // Without a setup page (a custom endpoint): its address in Preferences.
      action = agent->installPage().isEmpty() ? QStringLiteral("preferences") : QStringLiteral("install");
      actionText = agent->installAction();
      break;
    case ChatAgent::Readiness::Outdated:
      key = QStringLiteral("outdated");
      text = agent->readinessDetail();
      action = QStringLiteral("install");
      actionText = tr("Update %1").arg(name);
      break;
    case ChatAgent::Readiness::SignedOut:
      key = QStringLiteral("signed-out");
      text = agent->signedOutText();
      action = agent->asksForKey() ? QStringLiteral("key") : QStringLiteral("signin");
      actionText = agent->signInAction();
      break;
    case ChatAgent::Readiness::SigningIn:
      key = QStringLiteral("signing-in");
      text = agent->readinessDetail().isEmpty()
                 ? tr("Finish signing in to %1 in your browser.").arg(agent->accountName())
                 : tr("Finish signing in to %1 in your browser: %2").arg(agent->accountName(), agent->readinessDetail());
      action = QStringLiteral("check");
      actionText = tr("Check again");
      break;
    case ChatAgent::Readiness::Ready:
      break;
    }
  }
  m_state->setText(text);
  setErrorStyleSheet(m_state, key == QStringLiteral("account-error") ? QStringLiteral("color: %1;") : QString());
  m_checkAccount->setVisible(accountCheckOffered(accountProblem, readiness, m_chat.checkingAccount()));
  m_checkAccount->setEnabled(activity == ChatController::Activity::Idle);
  // Sign in Again (mitcad#1585): beside Check again for an agent whose own
  // sign-out and sign-in MitCad knows; disabled while its terminal is open,
  // and when no terminal is found (How to fix shows the commands then).
  const QList<QStringList> commands =
      accountProblem && !unusable ? agent->signInAgainCommands() : QList<QStringList>();
  const bool offerSignIn = signInAgainOffered(accountProblem, readiness, m_chat.checkingAccount(), !commands.isEmpty());
  const QString terminal = offerSignIn ? m_chat.signInTerminal() : QString();
  const bool canSignIn = offerSignIn && activity == ChatController::Activity::Idle && !terminal.isEmpty() &&
                         !m_chat.signInAgainOpen();
  m_signInAgain->setVisible(offerSignIn);
  m_signInAgain->setEnabled(canSignIn);
  m_signInAgain->setToolTip(offerSignIn && terminal.isEmpty()
                                ? tr("No terminal program was found: How to fix shows the commands to run in one.")
                                : QString());
  m_signInAgain->setProperty("terminal", terminal);
  if (!canSignIn) {
    m_signInConfirm->hide();
  }
  const QString loggedTerminal = offerSignIn ? agent->id() + QLatin1Char('\n') + terminal : QString();
  if (loggedTerminal != m_loggedTerminal) {
    m_loggedTerminal = loggedTerminal;
    if (offerSignIn) {
      qInfo().noquote() << (terminal.isEmpty() ? QStringLiteral("Chat panel: Sign in Again offered, no terminal found")
                                               : QStringLiteral("Chat panel: Sign in Again offered (terminal %1)")
                                                     .arg(terminal));
    }
  }
  m_signInCommandsRow->setVisible(!commands.isEmpty());
  m_signInCommands->setText(commandLines(commands, SignInTerminal::shell()));
  m_signInCaption->setText(terminal.isEmpty() && offerSignIn
                               ? tr("No terminal program was found. To sign in again, run these commands in a terminal:")
                               : tr("Sign in Again… runs these commands in a terminal. To run them yourself:"));
  if (!accountProblem || unusable) {
    m_accountHelp->hide();
  }
  // Claude Desktop connected while the chat cannot work (mitcad#1297): the
  // requests are typed there; this chat needs the agent's own setup.
  QString desktop;
  if (m_chat.claudeDesktopConnected()) {
    if (key == QStringLiteral("account-error") || key == QStringLiteral("signing-in-again") ||
        key == QStringLiteral("signed-out")) {
      desktop = agent->asksForKey()
                    ? tr("Claude Desktop is connected: type your request in Claude Desktop. This chat needs %1's API key.")
                          .arg(name)
                    : tr("Claude Desktop is connected: type your request in Claude Desktop. This chat needs %1's own "
                         "sign-in.")
                          .arg(name);
    } else if (key == QStringLiteral("missing")) {
      desktop = tr("Claude Desktop is connected: type your request in Claude Desktop. This chat needs %1 installed.")
                    .arg(name);
    } else if (key == QStringLiteral("outdated")) {
      desktop = tr("Claude Desktop is connected: type your request in Claude Desktop. This chat needs a newer %1.")
                    .arg(name);
    }
  }
  m_desktopHint->setText(desktop);
  m_desktopRow->setVisible(!desktop.isEmpty());
  m_openDesktop->setEnabled(activity == ChatController::Activity::Idle);
  const QString desktopLogged = desktop.isEmpty() ? QString() : agent->id() + QLatin1Char('\n') + text;
  if (desktopLogged != m_loggedDesktop) {
    m_loggedDesktop = desktopLogged;
    if (!desktop.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Chat: Claude Desktop connected, chat unusable: %1").arg(text);
    }
  }
  // One sign-in shared by several entries (mitcad#1297): signing in again
  // fixes it for all of them.
  QStringList sharing;
  for (const ChatAgent* other : m_chat.sharingSignIn(agent)) {
    sharing << ChatController::choiceName(other);
  }
  const QString shared =
      sharing.isEmpty() || !agent->id().startsWith(QStringLiteral("claude"))
          ? QString()
          : tr("%1 shares one sign-in with %2: in a terminal, claude auth logout and then claude auth login fix it "
               "for all of them. ")
                .arg(ChatController::choiceName(agent), sharing.join(QStringLiteral(", ")));
  m_accountHelpText->setProperty("sharedSignIn", sharing.join(QStringLiteral(", ")));
  m_accountHelpText->setText(!agent->accountHelp().isEmpty() ? shared + agent->accountHelp()
      : agent->id().startsWith(QStringLiteral("claude"))
      ? shared + tr("Sign in again with an account allowed to use Claude Code: in a terminal run claude, then type /logout and /login. "
           "Alternatively set ANTHROPIC_API_KEY for MitCad and restart it, or ask your organization's administrator to enable access. "
           "For a credit or rate limit, check the account's billing or wait for the limit to reset. "
           "Then choose Check again. The check sends one short request without your design or conversation; account usage may apply. "
           "New Conversation (+) starts a fresh process with the latest sign-in.")
      : tr("Sign in again to Codex in a terminal with codex logout, then codex login, using an account allowed to use Codex. "
           "For API-key access, configure Codex's API key and restart MitCad. Ask your administrator about access, "
           "or check billing and wait for a credit or rate limit to reset. "
           "Then choose Check again. The check sends one short request without your design or conversation; account usage may apply. "
           "New Conversation (+) starts a fresh process with the latest sign-in."));
  m_setupAction = action;
  m_key->setVisible(action == QStringLiteral("key"));
  m_setup->setText(actionText);
  m_setupRow->setVisible(!action.isEmpty());
  m_secondary->setVisible(secondary);
  // This one cannot be used now and another found is ready: offered by
  // name (mitcad#1289).
  const bool unusableNow = key == QStringLiteral("signed-out") || key == QStringLiteral("account-error") ||
                           key == QStringLiteral("signing-in-again") ||
                           key == QStringLiteral("missing") || key == QStringLiteral("outdated");
  ChatAgent* other = unusableNow ? m_chat.readyAlternative() : nullptr;
  m_otherAgent->setVisible(other != nullptr);
  if (other != nullptr) {
    m_otherAgent->setText(tr("Use %1").arg(ChatController::choiceName(other)));
    m_otherAgent->setProperty("chatAgentId", other->id());
  }
  m_otherAgent->setEnabled(activity == ChatController::Activity::Idle && !m_chat.checkingAccount());
  const bool ready = unavailable.isEmpty() && !accountProblem && !m_chat.checkingAccount() && (readiness == ChatAgent::Readiness::Ready ||
                                                activity != ChatController::Activity::Idle);
  m_inputRow->setVisible(ready && !m_notice->isVisibleTo(this) && !m_picturesWarning->isVisibleTo(this));
  const bool working = activity == ChatController::Activity::Working ||
                       activity == ChatController::Activity::Starting ||
                       activity == ChatController::Activity::Stopping;
  m_stop->setVisible(working);
  m_stop->setEnabled(activity != ChatController::Activity::Stopping);
  m_delivery->setVisible(working || !m_recalled.isEmpty());
  updateWaiting();
  m_new->setEnabled(activity == ChatController::Activity::Idle && !m_chat.checkingAccount());
  const QString nextAgent = m_chat.nextAgentNotice();
  m_nextAgent->setText(nextAgent);
  m_nextAgent->setVisible(!nextAgent.isEmpty());
  m_earlierHint->setVisible(!m_chat.hasMessages() && m_chat.hasEarlierConversations());
  m_agentChoice->setEnabled(activity == ChatController::Activity::Idle && !m_chat.checkingAccount());
  m_modelChoice->setEnabled(activity == ChatController::Activity::Idle && !m_chat.checkingAccount());
  m_effortChoice->setEnabled(activity == ChatController::Activity::Idle && !m_chat.checkingAccount());
  // A refused effort level: Continue at Default, while the chat is idle.
  const QString refused = m_chat.effortRefused();
  const bool offer = !refused.isEmpty() && activity == ChatController::Activity::Idle && ready;
  if (offer) {
    m_effortOfferText->setText(tr("%1 did not accept the effort level %2.").arg(name, refused));
  }
  if (offer != m_effortOffer->isVisibleTo(this)) {
    m_effortOffer->setVisible(offer);
    qInfo().noquote() << QStringLiteral("Chat panel: Continue at Default %1").arg(offer ? QStringLiteral("offered") : QStringLiteral("gone"));
  }
  // A missing agent is looked for while the panel shows: installed, it is
  // used without a restart.
  if (readiness == ChatAgent::Readiness::Missing && presented()) {
    if (!m_poll->isActive()) {
      m_poll->start();
    }
  } else {
    m_poll->stop();
  }
  setProperty("chatState", key);
  // Logged per agent: a newly chosen one's state is said even when it equals
  // the previous agent's. The others are checked when the panel opens
  // (mitcad#1289), so the chosen one's state may be known before the choice.
  if (key != m_loggedState || agent->id() != m_loggedAgent) {
    m_loggedState = key;
    m_loggedAgent = agent->id();
    qInfo().noquote() << QStringLiteral("Chat panel: %1").arg(key);
  }
  emit contentChanged();
}

void ChatPanel::newConversation() {
  ChatSettings settings = ChatSettings::load();
  bool stopAsking = false;
  if (settings.askBeforeNewConversation && m_chat.hasMessages()) {
    QMessageBox box(QMessageBox::Question, tr("New Conversation"),
                    settings.history && m_chat.canAttach()
                        ? tr("Start a new conversation? You can reopen this one from … › Earlier Conversations of This Design….")
                        : tr("Start a new conversation? The current messages will be cleared from the chat panel."),
                    QMessageBox::Yes | QMessageBox::Cancel, this);
    box.setObjectName(QStringLiteral("chatNewConversationConfirm"));
    box.button(QMessageBox::Yes)->setText(tr("Start New Conversation"));
    box.setDefaultButton(QMessageBox::Cancel);
    box.setEscapeButton(QMessageBox::Cancel);
    box.button(QMessageBox::Cancel)->setFocus(Qt::OtherFocusReason);
    auto* choice = new QCheckBox(tr("Don't ask again"));
    choice->setObjectName(QStringLiteral("chatNewConversationDoNotAsk"));
    box.setCheckBox(choice);
    prepareModal(&box);
    if (execDialog(&box) != QMessageBox::Yes) {
      return;
    }
    stopAsking = choice->isChecked();
  }
  if (!m_chat.newConversation()) {
    sheetCritical(this, tr("New Conversation"), tr("The chat history could not be saved. Your conversation is still open."));
    return;
  }
  if (stopAsking) {
    settings.askBeforeNewConversation = false;
    settings.save();
  }
}

void ChatPanel::clearDesignHistory() {
  if (sheetQuestion(this, tr("Clear History of This Design"),
                    tr("Clear all locally stored conversations for this design? This cannot be undone. "
                       "A conversation saved in the design file stays there."),
                    QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) == QMessageBox::Yes &&
      !m_chat.clearHistory(false)) {
    sheetCritical(this, tr("Clear History of This Design"), tr("The chat history could not be cleared."));
  }
}

void ChatPanel::pickConversation(bool earlier) {
  if (earlier ? !m_chat.canReopenConversation() : !m_chat.canAttach()) {
    return;
  }
  const QList<ChatController::StoredConversation> stored =
      earlier ? m_chat.earlierConversations() : m_chat.storedConversations();
  qInfo().noquote() << QStringLiteral("Chat attach: %1 stored conversations listed").arg(stored.size());
  const QLocale locale;
  // A stored time (ISO 8601, UTC) in the user's local time; the file's
  // last change when the entries have none.
  const auto when = [&locale](const QString& stamp, const QDateTime& fallback) {
    QDateTime time = QDateTime::fromString(stamp, Qt::ISODate);
    if (!time.isValid()) {
      time = fallback;
    }
    return time.isValid() ? locale.toString(time.toLocalTime(), QLocale::ShortFormat) : QString();
  };
  const auto placeText = [](const ChatController::StoredConversation& conversation) {
    const QString former = QDir::toNativeSeparators(conversation.formerPath);
    if (conversation.place == QStringLiteral("moved")) {
      return tr("Its design is no longer at %1.").arg(former);
    }
    if (conversation.place == QStringLiteral("unreachable")) {
      return tr("Its design was at %1, a place that cannot be checked now.").arg(former);
    }
    if (conversation.place == QStringLiteral("changed")) {
      return tr("Its design was at %1, where another file is now.").arg(former);
    }
    if (conversation.place == QStringLiteral("this")) {
      return tr("Kept for this design under another path.");
    }
    if (conversation.place == QStringLiteral("detached")) {
      return former.isEmpty() ? tr("Set aside by an earlier attach.")
                              : tr("Set aside from %1 by an earlier attach.").arg(former);
    }
    return tr("Kept by an earlier MitCad, which did not record its design's place.");
  };

  QDialog dialog(this);
  dialog.setObjectName(earlier ? QStringLiteral("chatEarlierDialog") : QStringLiteral("chatAttachDialog"));
  const QString title = earlier ? tr("Earlier Conversations of This Design") : tr("Attach Conversation");
  dialog.setWindowTitle(title);
  auto* layout = new QVBoxLayout(&dialog);
  auto* intro = new QLabel(earlier
                               ? tr("Choose an earlier conversation to reopen.")
                               : stored.isEmpty()
                                     ? tr("No other conversations are kept on this computer.")
                                     : tr("Conversations kept on this computer whose design is not in its recorded place. "
                                          "The one you attach becomes the conversation of this design."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* list = new QListWidget;
  list->setObjectName(earlier ? QStringLiteral("chatEarlierList") : QStringLiteral("chatAttachList"));
  list->setWordWrap(true);
  list->setTextElideMode(Qt::ElideMiddle);
  for (const ChatController::StoredConversation& conversation : stored) {
    const QString last = when(conversation.last, conversation.written);
    QString head = tr("%n message(s), last %1", nullptr, conversation.count).arg(last);
    if (conversation.suggested) {
      head = tr("May be this design's · %1").arg(head);
    }
    const QString detail =
        earlier ? tr("%1 from you, %2 from the agent").arg(conversation.userCount).arg(conversation.assistantCount)
                : placeText(conversation);
    auto* item = new QListWidgetItem(head + QLatin1Char('\n') + detail, list);
    item->setData(Qt::UserRole, conversation.key);
  }
  list->setVisible(!stored.isEmpty());
  layout->addWidget(list, 1);
  auto* preview = new QLabel;
  preview->setObjectName(earlier ? QStringLiteral("chatEarlierPreview") : QStringLiteral("chatAttachPreview"));
  preview->setTextFormat(Qt::PlainText);
  preview->setWordWrap(true);
  preview->setTextInteractionFlags(Qt::TextSelectableByMouse);
  preview->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  preview->setMinimumHeight(fontMetrics().lineSpacing() * 7);
  preview->setVisible(!stored.isEmpty());
  layout->addWidget(preview);
  auto* buttons = new QDialogButtonBox;
  QPushButton* attach = buttons->addButton(earlier ? tr("&Reopen") : tr("&Attach"), QDialogButtonBox::AcceptRole);
  attach->setObjectName(earlier ? QStringLiteral("chatReopen") : QStringLiteral("chatAttach"));
  buttons->addButton(QDialogButtonBox::Cancel);
  mac::styleDialogButtons(buttons, attach, true);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  // The preview: when the conversation ran, and its first messages.
  const auto showPreview = [&, list, preview, attach] {
    const int row = list->currentRow();
    attach->setEnabled(row >= 0 && row < stored.size());
    if (row < 0 || row >= stored.size()) {
      preview->clear();
      return;
    }
    const ChatController::StoredConversation& conversation = stored[row];
    QStringList lines;
    lines << tr("From %1 to %2").arg(when(conversation.first, conversation.written),
                                      when(conversation.last, conversation.written));
    for (const QJsonObject& message : conversation.messages) {
      const QString text = message.value(QStringLiteral("text")).toString();
      lines << (message.value(QStringLiteral("role")).toString() == QStringLiteral("user") ? tr("You: %1")
                                                                                            : tr("Agent: %1"))
                   .arg(text);
    }
    if (conversation.count > conversation.messages.size()) {
      lines << tr("%n more message(s).", nullptr, conversation.count - int(conversation.messages.size()));
    }
    preview->setText(lines.join(QLatin1Char('\n')));
  };
  connect(list, &QListWidget::currentRowChanged, &dialog, showPreview);
  if (!stored.isEmpty()) {
    list->setCurrentRow(0);
  }
  showPreview();
  dialog.resize(qMax(dialog.sizeHint().width(), 480), qMax(dialog.sizeHint().height(), 420));
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Chat attach: canceled");
    return;
  }
  const int row = list->currentRow();
  if (row < 0 || row >= stored.size()) {
    return;
  }
  if (earlier) {
    if (!m_chat.reopenConversation(stored[row].key)) {
      sheetCritical(this, title, tr("The conversation could not be reopened. Your current conversation is still open."));
    }
    return;
  }
  // Never over the design's own conversation without a word: it is set
  // aside, and the question says so.
  if (m_chat.hasConversation() &&
      sheetQuestion(this, tr("Attach Conversation"),
                    tr("This design already has a conversation. It is set aside as a detached conversation, which "
                       "Attach Conversation… lists, and the chosen one is shown instead. Attach it?"),
                    QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
    qInfo().noquote() << QStringLiteral("Chat attach: canceled, the design's own conversation kept");
    return;
  }
  if (!m_chat.attachConversation(stored[row].key)) {
    sheetCritical(this, tr("Attach Conversation"),
                  tr("Could not attach the conversation: its file in MitCad's chat folder could not be moved."));
    return;
  }
  qInfo().noquote() << QStringLiteral("Chat attach: a stored conversation attached (%1)").arg(stored[row].place);
}

void ChatPanel::saveConversationToModel() {
  if (!m_chat.canSaveToModel()) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Chat save to model: asked");
  // Who can read it, said before anything is written.
  if (sheetQuestion(this, tr("Save Conversation to Model"),
                    tr("The conversation since the last New Conversation is saved in the design file in readable "
                       "form, with the time and the agent of each message: anyone who has the file can read it. "
                       "Sign-ins, keys, account settings and the agents' own session files are not saved. A design "
                       "in a project is saved as a copy outside the project, so that no project version holds "
                       "the conversation. Save it?"),
                    QMessageBox::Save | QMessageBox::Cancel, QMessageBox::Save) != QMessageBox::Save) {
    qInfo().noquote() << QStringLiteral("Chat save to model: canceled");
    return;
  }
  QString where;
  QString error;
  if (!m_chat.saveToModel(&where, &error)) {
    if (!error.isEmpty()) {
      sheetCritical(this, tr("Save Conversation to Model"), error);
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Chat save to model: saved");
}

void ChatPanel::restoreSavedConversation() {
  if (!m_chat.hasSavedConversation() || !m_chat.canAttach()) {
    return;
  }
  const ChatController::SavedConversation saved = m_chat.savedConversation();
  qInfo().noquote() << QStringLiteral("Chat restore: a saved conversation of %1 message(s) previewed").arg(saved.count);
  const QLocale locale;
  const auto when = [&locale](const QString& stamp) {
    const QDateTime time = QDateTime::fromString(stamp, Qt::ISODate);
    return time.isValid() ? locale.toString(time.toLocalTime(), QLocale::ShortFormat) : tr("an unknown time");
  };
  // The preview: when it was saved and ran, and its first messages; read
  // here, nothing sent.
  QStringList lines;
  lines << tr("This design holds a conversation saved with it on %1, %n message(s) from %2 to %3.", nullptr,
              saved.count)
               .arg(when(saved.saved), when(saved.first), when(saved.last));
  for (const QJsonObject& message : saved.messages) {
    const QString text = message.value(QStringLiteral("text")).toString();
    lines << (message.value(QStringLiteral("role")).toString() == QStringLiteral("user") ? tr("You: %1")
                                                                                          : tr("Agent: %1"))
                 .arg(text);
  }
  if (saved.count > saved.messages.size()) {
    lines << tr("%n more message(s).", nullptr, saved.count - int(saved.messages.size()));
  }
  lines << QString()
        << tr("Restoring it shows it in place of the conversation kept on this computer for this design, which is "
              "set aside: Attach Conversation… lists it. Nothing is sent now. Your next message starts a new session "
              "of %1, which gets the restored conversation as context. Restore it?")
               .arg(ChatController::choiceName(m_chat.agent()));
  if (sheetQuestion(this, tr("Restore Saved Conversation"), lines.join(QLatin1Char('\n')),
                    QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
    qInfo().noquote() << QStringLiteral("Chat restore: canceled, the conversation kept here stays");
    return;
  }
  if (!m_chat.restoreSavedConversation()) {
    sheetCritical(this, tr("Restore Saved Conversation"),
                  tr("Could not restore the conversation: MitCad's chat folder could not be written."));
    return;
  }
  qInfo().noquote() << QStringLiteral("Chat restore: restored");
}

} // namespace mitcad::agent
